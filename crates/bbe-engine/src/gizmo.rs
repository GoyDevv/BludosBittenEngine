use bbe_core::{Mat4, Vec3, Vec4};

#[repr(u32)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum GizmoMode {
    Translate = 0,
    Rotate = 1,
    Scale = 2,
}

impl GizmoMode {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::Rotate,
            2 => Self::Scale,
            _ => Self::Translate,
        }
    }
}

#[repr(u32)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum GizmoAxis {
    None = 0,
    X = 1,
    Y = 2,
    Z = 3,
}

impl GizmoAxis {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::X,
            2 => Self::Y,
            3 => Self::Z,
            _ => Self::None,
        }
    }

    pub fn unit_vec(self) -> Option<Vec3> {
        match self {
            Self::None => None,
            Self::X => Some(Vec3::X),
            Self::Y => Some(Vec3::Y),
            Self::Z => Some(Vec3::Z),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CameraRay {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PickableNode {
    pub id: u64,
    pub position: [f32; 3],
    pub half_extents: [f32; 3],
}

pub fn camera_ray_from_norm(
    norm_x: f32,
    norm_y: f32,
    inv_view_proj: [[f32; 4]; 4],
) -> CameraRay {
    let ndc_x = norm_x * 2.0 - 1.0;
    let ndc_y = 1.0 - norm_y * 2.0;
    let inv = Mat4::from_cols_array_2d(&inv_view_proj);

    let near_h = inv * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
    let far_h = inv * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);

    let near_w = if near_h.w.abs() > 1e-7 { near_h.w } else { 1.0 };
    let far_w = if far_h.w.abs() > 1e-7 { far_h.w } else { 1.0 };

    let near_p = Vec3::new(near_h.x / near_w, near_h.y / near_w, near_h.z / near_w);
    let far_p = Vec3::new(far_h.x / far_w, far_h.y / far_w, far_h.z / far_w);
    let dir = (far_p - near_p).normalize_or_zero();

    CameraRay {
        origin: near_p.to_array(),
        dir: dir.to_array(),
    }
}

fn ray_segment_closest_distance(
    ray_o: Vec3,
    ray_d: Vec3,
    seg_a: Vec3,
    seg_b: Vec3,
) -> (f32, f32) {
    let u = ray_d;
    let v = seg_b - seg_a;
    let w = ray_o - seg_a;

    let a = u.dot(u);
    let b = u.dot(v);
    let c = v.dot(v);
    let d = u.dot(w);
    let e = v.dot(w);
    let denom = a * c - b * b;

    let mut s_seg = if denom.abs() > 1e-8 {
        (a * e - b * d) / denom
    } else if c > 1e-8 {
        e / c
    } else {
        0.0
    };

    s_seg = s_seg.clamp(0.0, 1.0);
    let mut t_ray = if a > 1e-8 {
        ((seg_a + v * s_seg) - ray_o).dot(u) / a
    } else {
        0.0
    };
    if t_ray < 0.0 {
        t_ray = 0.0;
        s_seg = if c > 1e-8 {
            ((ray_o - seg_a).dot(v) / c).clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    let closest_ray = ray_o + u * t_ray;
    let closest_seg = seg_a + v * s_seg;
    ((closest_ray - closest_seg).length(), t_ray)
}

fn ray_plane_intersect(ray_o: Vec3, ray_d: Vec3, plane_p: Vec3, plane_n: Vec3) -> Option<(f32, Vec3)> {
    let denom = ray_d.dot(plane_n);
    if denom.abs() <= 1e-6 {
        return None;
    }
    let t = (plane_p - ray_o).dot(plane_n) / denom;
    if t <= 0.0 {
        return None;
    }
    Some((t, ray_o + ray_d * t))
}

pub fn pick_gizmo_axis(
    ray: CameraRay,
    origin: [f32; 3],
    gizmo_scale: f32,
    mode: GizmoMode,
) -> GizmoAxis {
    if gizmo_scale <= 1e-6 {
        return GizmoAxis::None;
    }
    let ray_o = Vec3::from_array(ray.origin);
    let ray_d = Vec3::from_array(ray.dir).normalize_or_zero();
    if ray_d.length_squared() <= 1e-8 {
        return GizmoAxis::None;
    }
    let orig = Vec3::from_array(origin);
    let axes = [
        (GizmoAxis::X, Vec3::X),
        (GizmoAxis::Y, Vec3::Y),
        (GizmoAxis::Z, Vec3::Z),
    ];

    match mode {
        GizmoMode::Translate | GizmoMode::Scale => {
            let hit_radius = 0.24 * gizmo_scale;
            let mut best_axis = GizmoAxis::None;
            let mut best_dist = f32::INFINITY;
            let mut best_t = f32::INFINITY;

            for (axis, dir) in axes {
                let seg_end = orig + dir * gizmo_scale;
                let (dist, t) = ray_segment_closest_distance(ray_o, ray_d, orig, seg_end);
                if dist <= hit_radius && (dist < best_dist - 1e-5 || ((dist - best_dist).abs() <= 1e-5 && t < best_t)) {
                    best_dist = dist;
                    best_t = t;
                    best_axis = axis;
                }
            }
            best_axis
        }
        GizmoMode::Rotate => {
            let ring_radius = 0.85 * gizmo_scale;
            let tolerance = 0.24 * gizmo_scale;
            let mut best_axis = GizmoAxis::None;
            let mut best_t = f32::INFINITY;

            for (axis, normal) in axes {
                if let Some((t, hit)) = ray_plane_intersect(ray_o, ray_d, orig, normal) {
                    let radial = (hit - orig).length();
                    if (radial - ring_radius).abs() <= tolerance && t < best_t {
                        best_t = t;
                        best_axis = axis;
                    }
                }
            }
            best_axis
        }
    }
}

fn ray_aabb_intersect(ray_o: Vec3, ray_d: Vec3, center: Vec3, half_extents: Vec3) -> Option<f32> {
    let bmin = center - half_extents;
    let bmax = center + half_extents;

    let o = ray_o.to_array();
    let d = ray_d.to_array();
    let mn = bmin.to_array();
    let mx = bmax.to_array();

    let mut tmin = f32::NEG_INFINITY;
    let mut tmax = f32::INFINITY;

    for i in 0..3 {
        if d[i].abs() < 1e-8 {
            if o[i] < mn[i] || o[i] > mx[i] {
                return None;
            }
        } else {
            let inv_d = 1.0 / d[i];
            let mut t1 = (mn[i] - o[i]) * inv_d;
            let mut t2 = (mx[i] - o[i]) * inv_d;
            if t1 > t2 {
                core::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }

    if tmax <= 0.0 {
        return None;
    }
    let t_hit = if tmin > 0.0 { tmin } else { tmax };
    if t_hit > 0.0 { Some(t_hit) } else { None }
}

pub fn pick_scene_node(ray: CameraRay, nodes: &[PickableNode]) -> Option<u64> {
    let ray_o = Vec3::from_array(ray.origin);
    let ray_d = Vec3::from_array(ray.dir).normalize_or_zero();
    if ray_d.length_squared() <= 1e-8 {
        return None;
    }

    let mut best_id = None;
    let mut best_t = f32::INFINITY;

    for node in nodes {
        let center = Vec3::from_array(node.position);
        let half = Vec3::from_array(node.half_extents).abs();
        if let Some(t) = ray_aabb_intersect(ray_o, ray_d, center, half) {
            if t < best_t {
                best_t = t;
                best_id = Some(node.id);
            }
        }
    }
    best_id
}

fn best_axis_plane_normal(axis_vec: Vec3, ray_dir: Vec3) -> Vec3 {
    let perp = ray_dir - axis_vec * ray_dir.dot(axis_vec);
    if perp.length_squared() > 1e-8 {
        perp.normalize()
    } else if axis_vec.y.abs() < 0.9 {
        axis_vec.cross(Vec3::Y).normalize()
    } else {
        axis_vec.cross(Vec3::X).normalize()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn drag_gizmo(
    axis: GizmoAxis,
    mode: GizmoMode,
    prev_ray: CameraRay,
    curr_ray: CameraRay,
    origin: [f32; 3],
    current_pos: [f32; 3],
    current_rot_deg: [f32; 3],
    current_scale: [f32; 3],
) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let Some(axis_vec) = axis.unit_vec() else {
        return (current_pos, current_rot_deg, current_scale);
    };

    let prev_o = Vec3::from_array(prev_ray.origin);
    let prev_d = Vec3::from_array(prev_ray.dir).normalize_or_zero();
    let curr_o = Vec3::from_array(curr_ray.origin);
    let curr_d = Vec3::from_array(curr_ray.dir).normalize_or_zero();
    let orig = Vec3::from_array(origin);

    let mut pos = current_pos;
    let mut rot = current_rot_deg;
    let mut scale = current_scale;

    match mode {
        GizmoMode::Translate => {
            let plane_n = best_axis_plane_normal(axis_vec, curr_d);
            if let (Some((_, p0)), Some((_, p1))) = (
                ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                ray_plane_intersect(curr_o, curr_d, orig, plane_n),
            ) {
                let delta = (p1 - p0).dot(axis_vec);
                let next = Vec3::from_array(pos) + axis_vec * delta;
                pos = next.to_array();
            }
        }
        GizmoMode::Scale => {
            let plane_n = best_axis_plane_normal(axis_vec, curr_d);
            if let (Some((_, p0)), Some((_, p1))) = (
                ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                ray_plane_intersect(curr_o, curr_d, orig, plane_n),
            ) {
                let delta = (p1 - p0).dot(axis_vec);
                match axis {
                    GizmoAxis::X => scale[0] = (scale[0] + delta).max(0.05),
                    GizmoAxis::Y => scale[1] = (scale[1] + delta).max(0.05),
                    GizmoAxis::Z => scale[2] = (scale[2] + delta).max(0.05),
                    GizmoAxis::None => {}
                }
            }
        }
        GizmoMode::Rotate => {
            if let (Some((_, p0)), Some((_, p1))) = (
                ray_plane_intersect(prev_o, prev_d, orig, axis_vec),
                ray_plane_intersect(curr_o, curr_d, orig, axis_vec),
            ) {
                let v0 = (p0 - orig).normalize_or_zero();
                let v1 = (p1 - orig).normalize_or_zero();
                if v0.length_squared() > 1e-6 && v1.length_squared() > 1e-6 {
                    let sin_a = axis_vec.dot(v0.cross(v1));
                    let cos_a = v0.dot(v1);
                    let delta_deg = sin_a.atan2(cos_a).to_degrees();
                    match axis {
                        GizmoAxis::X => rot[0] += delta_deg,
                        GizmoAxis::Y => rot[1] += delta_deg,
                        GizmoAxis::Z => rot[2] += delta_deg,
                        GizmoAxis::None => {}
                    }
                }
            }
        }
    }

    (pos, rot, scale)
}

#[cfg(test)]
mod tests {
    use super::{
        CameraRay, GizmoAxis, GizmoMode, PickableNode, camera_ray_from_norm, drag_gizmo,
        pick_gizmo_axis, pick_scene_node,
    };
    use bbe_core::{Mat4, Vec3};

    fn test_inv_view_proj(eye: Vec3, target: Vec3) -> [[f32; 4]; 4] {
        let view = Mat4::look_at_rh(eye, target, Vec3::Y);
        let proj = Mat4::perspective_rh(45.0_f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        (proj * view).inverse().to_cols_array_2d()
    }

    fn ray_toward(eye: Vec3, target: Vec3) -> CameraRay {
        let dir = (target - eye).normalize();
        CameraRay {
            origin: eye.to_array(),
            dir: dir.to_array(),
        }
    }

    #[test]
    fn camera_ray_from_norm_unprojects_center_and_quadrants() {
        let eye = Vec3::new(0.0, 0.0, 5.0);
        let target = Vec3::ZERO;
        let inv_vp = test_inv_view_proj(eye, target);

        let center = camera_ray_from_norm(0.5, 0.5, inv_vp);
        assert!(center.dir[0].abs() < 1e-4);
        assert!(center.dir[1].abs() < 1e-4);
        assert!(center.dir[2] < -0.999);

        let top_right = camera_ray_from_norm(0.85, 0.15, inv_vp);
        assert!(top_right.dir[0] > 0.1);
        assert!(top_right.dir[1] > 0.1);
        assert!(top_right.dir[2] < 0.0);

        let bottom_left = camera_ray_from_norm(0.15, 0.85, inv_vp);
        assert!(bottom_left.dir[0] < -0.1);
        assert!(bottom_left.dir[1] < -0.1);
        assert!(bottom_left.dir[2] < 0.0);
    }

    #[test]
    fn pick_gizmo_axis_hits_translate_xyz_and_rotate_xyz() {
        let origin = [0.0, 0.0, 0.0];
        let eye = Vec3::new(4.0, 4.0, 4.0);

        let hit_x = pick_gizmo_axis(
            ray_toward(eye, Vec3::new(0.65, 0.0, 0.0)),
            origin,
            1.0,
            GizmoMode::Translate,
        );
        let hit_y = pick_gizmo_axis(
            ray_toward(eye, Vec3::new(0.0, 0.65, 0.0)),
            origin,
            1.0,
            GizmoMode::Translate,
        );
        let hit_z = pick_gizmo_axis(
            ray_toward(eye, Vec3::new(0.0, 0.0, 0.65)),
            origin,
            1.0,
            GizmoMode::Translate,
        );
        let miss = pick_gizmo_axis(
            ray_toward(eye, Vec3::new(2.0, 2.0, 0.0)),
            origin,
            1.0,
            GizmoMode::Translate,
        );

        assert_eq!(hit_x, GizmoAxis::X);
        assert_eq!(hit_y, GizmoAxis::Y);
        assert_eq!(hit_z, GizmoAxis::Z);
        assert_eq!(miss, GizmoAxis::None);

        let rot_x = pick_gizmo_axis(
            ray_toward(Vec3::new(5.0, 0.0, 0.0), Vec3::new(0.0, 0.85, 0.0)),
            origin,
            1.0,
            GizmoMode::Rotate,
        );
        let rot_y = pick_gizmo_axis(
            ray_toward(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.85, 0.0, 0.0)),
            origin,
            1.0,
            GizmoMode::Rotate,
        );
        let rot_z = pick_gizmo_axis(
            ray_toward(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.85, 0.0)),
            origin,
            1.0,
            GizmoMode::Rotate,
        );
        let rot_miss = pick_gizmo_axis(
            ray_toward(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, 0.0)),
            origin,
            1.0,
            GizmoMode::Rotate,
        );

        assert_eq!(rot_x, GizmoAxis::X);
        assert_eq!(rot_y, GizmoAxis::Y);
        assert_eq!(rot_z, GizmoAxis::Z);
        assert_eq!(rot_miss, GizmoAxis::None);
    }

    #[test]
    fn pick_scene_node_returns_closest_hit_and_none_on_empty_space() {
        let nodes = [
            PickableNode {
                id: 10,
                position: [0.0, 0.0, -3.0],
                half_extents: [0.5, 0.5, 0.5],
            },
            PickableNode {
                id: 20,
                position: [0.0, 0.0, 0.0],
                half_extents: [0.5, 0.5, 0.5],
            },
        ];

        let hit_ray = ray_toward(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO);
        assert_eq!(pick_scene_node(hit_ray, &nodes), Some(20));

        let miss_ray = ray_toward(Vec3::new(0.0, 0.0, 5.0), Vec3::new(5.0, 5.0, 0.0));
        assert_eq!(pick_scene_node(miss_ray, &nodes), None);
    }

    #[test]
    fn drag_gizmo_computes_accurate_translate_rotate_and_scale_deltas() {
        let eye_z = Vec3::new(0.0, 0.0, 5.0);
        let prev_t = ray_toward(eye_z, Vec3::new(0.0, 0.0, 0.0));
        let curr_t = ray_toward(eye_z, Vec3::new(1.5, 0.0, 0.0));
        let (pos, rot, scale) = drag_gizmo(
            GizmoAxis::X,
            GizmoMode::Translate,
            prev_t,
            curr_t,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!((pos[0] - 1.5).abs() < 1e-3);
        assert!(pos[1].abs() < 1e-4);
        assert!(pos[2].abs() < 1e-4);
        assert_eq!(rot, [0.0, 0.0, 0.0]);
        assert_eq!(scale, [1.0, 1.0, 1.0]);

        let prev_s = ray_toward(eye_z, Vec3::new(0.0, 0.0, 0.0));
        let curr_s = ray_toward(eye_z, Vec3::new(0.0, -2.0, 0.0));
        let (_, _, clamped_scale) = drag_gizmo(
            GizmoAxis::Y,
            GizmoMode::Scale,
            prev_s,
            curr_s,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!((clamped_scale[1] - 0.05).abs() < 1e-5);

        let prev_r = ray_toward(eye_z, Vec3::new(1.0, 0.0, 0.0));
        let curr_r = ray_toward(eye_z, Vec3::new(0.0, 1.0, 0.0));
        let (_, next_rot, _) = drag_gizmo(
            GizmoAxis::Z,
            GizmoMode::Rotate,
            prev_r,
            curr_r,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!((next_rot[2] - 90.0).abs() < 1e-3);
    }
}
