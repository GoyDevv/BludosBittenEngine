pub use glam::{Affine3A, Mat3, Mat4, Quat, Vec2, Vec3, Vec4};

pub fn euler_yxz_deg_to_quat(deg: [f32; 3]) -> Quat {
    (Quat::from_rotation_y(deg[1].to_radians())
        * Quat::from_rotation_x(deg[0].to_radians())
        * Quat::from_rotation_z(deg[2].to_radians()))
    .normalize()
}

pub fn quat_to_euler_yxz_deg(q: Quat) -> [f32; 3] {
    let n = if q.length_squared() > 1e-12 {
        q.normalize()
    } else {
        Quat::IDENTITY
    };
    let r12 = 2.0 * (n.y * n.z - n.w * n.x);
    let rx = (-r12).clamp(-1.0, 1.0).asin();
    let cos_x = rx.cos();
    let (ry, rz) = if cos_x.abs() > 1e-5 {
        let r02 = 2.0 * (n.x * n.z + n.w * n.y);
        let r22 = 1.0 - 2.0 * (n.x * n.x + n.y * n.y);
        let r10 = 2.0 * (n.x * n.y + n.w * n.z);
        let r11 = 1.0 - 2.0 * (n.x * n.x + n.z * n.z);
        (r02.atan2(r22), r10.atan2(r11))
    } else {
        let r20 = 2.0 * (n.x * n.z - n.w * n.y);
        let r00 = 1.0 - 2.0 * (n.y * n.y + n.z * n.z);
        ((-r20).atan2(r00), 0.0)
    };
    [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()]
}

pub fn decompose_mat4_trs_yxz_deg(m: Mat4) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let translation = [m.w_axis.x, m.w_axis.y, m.w_axis.z];
    let mut c0 = m.x_axis.truncate();
    let c1 = m.y_axis.truncate();
    let c2 = m.z_axis.truncate();
    let det = Mat3::from_cols(c0, c1, c2).determinant();
    let neg_det = det < 0.0;
    if neg_det {
        c0 = -c0;
    }
    let sx_mag = c0.length();
    let r0 = if sx_mag > 1e-8 { c0 / sx_mag } else { Vec3::X };
    let c1_orth = c1 - r0 * c1.dot(r0);
    let sy_orth = c1_orth.length();
    let r1 = if sy_orth > 1e-8 {
        c1_orth / sy_orth
    } else {
        let fallback = if r0.x.abs() < 0.9 { Vec3::X } else { Vec3::Y };
        let f = (fallback - r0 * fallback.dot(r0)).normalize_or_zero();
        if f.length_squared() > 1e-8 {
            f
        } else {
            Vec3::Y
        }
    };
    let c2_orth = c2 - r0 * c2.dot(r0) - r1 * c2.dot(r1);
    let sz_orth = c2_orth.length();
    let mut r2 = if sz_orth > 1e-8 {
        c2_orth / sz_orth
    } else {
        r0.cross(r1).normalize_or_zero()
    };
    let mut neg_z = false;
    if r0.cross(r1).dot(r2) < 0.0 {
        r2 = -r2;
        neg_z = true;
    }
    let rot_q = Quat::from_mat3(&Mat3::from_cols(r0, r1, r2)).normalize();
    let rotation_deg = quat_to_euler_yxz_deg(rot_q);
    let sx = if sx_mag > 1e-8 {
        if neg_det { -sx_mag } else { sx_mag }
    } else {
        0.0
    };
    let c1_len = c1.length();
    let sy = if c1_len > 1e-8 {
        if sy_orth > 1e-8 { sy_orth } else { c1_len }
    } else {
        0.0
    };
    let c2_len = c2.length();
    let sz = if c2_len > 1e-8 {
        let mag = if sz_orth > 1e-8 { sz_orth } else { c2_len };
        if neg_z { -mag } else { mag }
    } else {
        0.0
    };
    (translation, rotation_deg, [sx, sy, sz])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_quat_equiv(a: Quat, b: Quat, tol: f32) {
        let dot = a.normalize().dot(b.normalize()).abs();
        assert!(
            dot >= 1.0 - tol,
            "quaternions differ: a={a:?}, b={b:?}, |dot|={dot}"
        );
    }

    #[test]
    fn euler_yxz_round_trip_general_angles() {
        let samples = [
            [0.0, 0.0, 0.0],
            [35.0, -70.0, 15.0],
            [-45.0, 120.0, -85.0],
            [80.0, -175.0, 170.0],
            [-80.0, 42.5, -133.25],
        ];
        for deg in samples {
            let q = euler_yxz_deg_to_quat(deg);
            let recovered = quat_to_euler_yxz_deg(q);
            for i in 0..3 {
                assert!(
                    (recovered[i] - deg[i]).abs() < 1e-3,
                    "axis {i} mismatch for {deg:?}: got {recovered:?}"
                );
            }
            let q2 = euler_yxz_deg_to_quat(recovered);
            assert_quat_equiv(q, q2, 1e-5);
        }
    }

    #[test]
    fn euler_yxz_gimbal_lock_plus_minus_90_x_is_stable() {
        let gimbal_cases = [
            [90.0, 0.0, 0.0],
            [90.0, 37.0, 19.0],
            [90.0, -140.0, 65.0],
            [-90.0, 0.0, 0.0],
            [-90.0, 52.0, -28.0],
            [-90.0, -110.0, -155.0],
        ];
        for deg in gimbal_cases {
            let q = euler_yxz_deg_to_quat(deg);
            let recovered = quat_to_euler_yxz_deg(q);
            assert!(recovered.iter().all(|v| v.is_finite()));
            assert!(
                (recovered[0] - deg[0]).abs() < 1e-2,
                "pitch mismatch at gimbal lock for {deg:?}: got {recovered:?}"
            );
            let q2 = euler_yxz_deg_to_quat(recovered);
            assert_quat_equiv(q, q2, 1e-5);
        }
    }

    #[test]
    fn decompose_mat4_trs_yxz_deg_round_trips_trs() {
        let t = Vec3::new(3.5, -2.25, 8.0);
        let r_deg = [25.0, -60.0, 40.0];
        let s = Vec3::new(1.5, 2.0, 0.75);
        let q = euler_yxz_deg_to_quat(r_deg);
        let m = Mat4::from_scale_rotation_translation(s, q, t);

        let (out_t, out_r, out_s) = decompose_mat4_trs_yxz_deg(m);
        assert!((Vec3::from(out_t) - t).length() < 1e-4);
        assert!((Vec3::from(out_s) - s).length() < 1e-4);
        assert_quat_equiv(q, euler_yxz_deg_to_quat(out_r), 1e-5);
    }
}
