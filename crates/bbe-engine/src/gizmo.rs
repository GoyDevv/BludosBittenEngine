pub use bbe_core::{Mat4, Quat, Vec3, Vec4};
use std::f32::consts::TAU;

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

    pub fn from_wire_u32(v: u32) -> Option<Self> {
        match v {
            1 => Some(Self::Translate),
            2 => Some(Self::Rotate),
            3 => Some(Self::Scale),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GizmoSpace {
    World,
    Local,
}

#[repr(u32)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum GizmoAxis {
    None = 0,
    X = 1,
    Y = 2,
    Z = 3,
    XY = 4,
    XZ = 5,
    YZ = 6,
    All = 7,
    NegX = 8,
    NegY = 9,
    NegZ = 10,
}

impl GizmoAxis {
    pub fn from_u32(value: u32) -> Self {
        match value {
            1 => Self::X,
            2 => Self::Y,
            3 => Self::Z,
            4 => Self::XY,
            5 => Self::XZ,
            6 => Self::YZ,
            7 => Self::All,
            8 => Self::NegX,
            9 => Self::NegY,
            10 => Self::NegZ,
            _ => Self::None,
        }
    }

    pub fn unit_vec(self) -> Option<Vec3> {
        match self {
            Self::X => Some(Vec3::X),
            Self::Y => Some(Vec3::Y),
            Self::Z => Some(Vec3::Z),
            Self::NegX => Some(-Vec3::X),
            Self::NegY => Some(-Vec3::Y),
            Self::NegZ => Some(-Vec3::Z),
            Self::None | Self::XY | Self::XZ | Self::YZ | Self::All => None,
        }
    }

    pub fn neg_counterpart(self) -> Self {
        match self {
            Self::X => Self::NegX,
            Self::Y => Self::NegY,
            Self::Z => Self::NegZ,
            Self::NegX => Self::X,
            Self::NegY => Self::Y,
            Self::NegZ => Self::Z,
            other => other,
        }
    }

    pub fn component_index(self) -> Option<usize> {
        match self {
            Self::X | Self::NegX => Some(0),
            Self::Y | Self::NegY => Some(1),
            Self::Z | Self::NegZ => Some(2),
            _ => None,
        }
    }

    pub fn is_plane(self) -> bool {
        matches!(self, Self::XY | Self::XZ | Self::YZ)
    }

    pub fn plane_normal(self) -> Option<Vec3> {
        match self {
            Self::XY => Some(Vec3::Z),
            Self::XZ => Some(Vec3::Y),
            Self::YZ => Some(Vec3::X),
            _ => None,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct CameraRay {
    pub origin: [f32; 3],
    pub dir: [f32; 3],
}

pub type Ray3 = CameraRay;

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PickableNode {
    pub id: u64,
    pub position: [f32; 3],
    pub half_extents: [f32; 3],
}

pub fn euler_yxz_deg_to_quat(rot_deg: [f32; 3]) -> Quat {
    (Quat::from_rotation_y(rot_deg[1].to_radians())
        * Quat::from_rotation_x(rot_deg[0].to_radians())
        * Quat::from_rotation_z(rot_deg[2].to_radians()))
    .normalize()
}

pub fn quat_to_euler_yxz_deg(q: Quat) -> [f32; 3] {
    let n = q.normalize();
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

pub fn world_delta_to_local(
    world_delta: [f32; 3],
    parent_world_rot_deg: [f32; 3],
    parent_world_scale: [f32; 3],
) -> [f32; 3] {
    let inv_rot = euler_yxz_deg_to_quat(parent_world_rot_deg).conjugate();
    let unrotated = inv_rot * Vec3::from_array(world_delta);
    let sx = if parent_world_scale[0].abs() > 1e-6 {
        parent_world_scale[0]
    } else {
        1.0
    };
    let sy = if parent_world_scale[1].abs() > 1e-6 {
        parent_world_scale[1]
    } else {
        1.0
    };
    let sz = if parent_world_scale[2].abs() > 1e-6 {
        parent_world_scale[2]
    } else {
        1.0
    };
    [unrotated.x / sx, unrotated.y / sy, unrotated.z / sz]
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

fn ring_basis_oriented(axis: GizmoAxis, basis_rot: Quat) -> (Vec3, Vec3) {
    let (u, v) = match axis {
        GizmoAxis::X => (Vec3::Y, Vec3::Z),
        GizmoAxis::Y => (Vec3::Z, Vec3::X),
        _ => (Vec3::X, Vec3::Y),
    };
    (basis_rot * u, basis_rot * v)
}

pub fn compute_gizmo_scale(dist: f32, fov_deg: f32) -> f32 {
    let fov_factor =
        (fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan() / (30.0_f32.to_radians()).tan();
    (dist * fov_factor * 0.175).clamp(0.22, 7.5)
}

pub fn pick_gizmo_axis(
    ray: CameraRay,
    origin: [f32; 3],
    gizmo_scale: f32,
    mode: GizmoMode,
) -> GizmoAxis {
    pick_gizmo_axis_oriented(ray, origin, [0.0, 0.0, 0.0], gizmo_scale, mode)
}

pub fn pick_gizmo_axis_oriented(
    ray: CameraRay,
    origin: [f32; 3],
    gizmo_rot_deg: [f32; 3],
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
    let basis_rot = euler_yxz_deg_to_quat(gizmo_rot_deg);
    let ax = basis_rot * Vec3::X;
    let ay = basis_rot * Vec3::Y;
    let az = basis_rot * Vec3::Z;
    let axes = [
        (GizmoAxis::X, ax),
        (GizmoAxis::Y, ay),
        (GizmoAxis::Z, az),
    ];

    match mode {
        GizmoMode::Translate => {
            let hit_radius = 0.30 * gizmo_scale;
            let mut best_axis = GizmoAxis::None;
            let mut best_dist = f32::INFINITY;
            let mut best_t = f32::INFINITY;

            for (axis, dir) in axes {
                for sign in [1.0_f32, -1.0_f32] {
                    let seg_start = orig + dir * (sign * 0.14 * gizmo_scale);
                    let seg_end = orig + dir * (sign * 1.12 * gizmo_scale);
                    let (dist, t) = ray_segment_closest_distance(ray_o, ray_d, seg_start, seg_end);
                    if dist <= hit_radius
                        && (dist < best_dist - 1e-5
                            || ((dist - best_dist).abs() <= 1e-5 && t < best_t))
                    {
                        best_dist = dist;
                        best_t = t;
                        best_axis = axis;
                    }
                }
            }

            let plane_min = 0.26 * gizmo_scale;
            let plane_max = 0.54 * gizmo_scale;
            let planes = [
                (GizmoAxis::XY, ax, ay, az),
                (GizmoAxis::XZ, ax, az, ay),
                (GizmoAxis::YZ, ay, az, ax),
            ];
            let mut best_plane = GizmoAxis::None;
            let mut best_plane_t = f32::INFINITY;
            for (plane_axis, u_dir, v_dir, normal) in planes {
                if let Some((t, hit_p)) = ray_plane_intersect(ray_o, ray_d, orig, normal) {
                    let rel = hit_p - orig;
                    let u_coord = rel.dot(u_dir);
                    let v_coord = rel.dot(v_dir);
                    if u_coord >= plane_min
                        && u_coord <= plane_max
                        && v_coord >= plane_min
                        && v_coord <= plane_max
                        && t < best_plane_t
                    {
                        best_plane_t = t;
                        best_plane = plane_axis;
                    }
                }
            }

            if best_plane != GizmoAxis::None && (best_axis == GizmoAxis::None || best_plane_t < best_t) {
                best_plane
            } else {
                best_axis
            }
        }
        GizmoMode::Scale => {
            let inv_rot = basis_rot.conjugate();
            let local_o = inv_rot * (ray_o - orig);
            let local_d = (inv_rot * ray_d).normalize_or_zero();
            let center_half = Vec3::splat(0.24 * gizmo_scale);
            let center_t = ray_aabb_intersect(local_o, local_d, Vec3::ZERO, center_half);

            let hit_radius = 0.30 * gizmo_scale;
            let mut best_axis = GizmoAxis::None;
            let mut best_dist = f32::INFINITY;
            let mut best_t = f32::INFINITY;

            for (axis, dir) in axes {
                for sign in [1.0_f32, -1.0_f32] {
                    let seg_start = orig + dir * (sign * 0.16 * gizmo_scale);
                    let seg_end = orig + dir * (sign * 1.08 * gizmo_scale);
                    let (dist, t) = ray_segment_closest_distance(ray_o, ray_d, seg_start, seg_end);
                    if dist <= hit_radius
                        && (dist < best_dist - 1e-5
                            || ((dist - best_dist).abs() <= 1e-5 && t < best_t))
                    {
                        best_dist = dist;
                        best_t = t;
                        best_axis = if sign < 0.0 {
                            axis.neg_counterpart()
                        } else {
                            axis
                        };
                    }
                }
            }

            if let Some(ct) = center_t {
                if best_axis == GizmoAxis::None || ct <= best_t + 0.05 * gizmo_scale {
                    return GizmoAxis::All;
                }
            }
            best_axis
        }
        GizmoMode::Rotate => {
            const RING_SEGMENTS: u32 = 32;
            let ring_radius = 0.90 * gizmo_scale;
            let hit_radius = 0.28 * gizmo_scale;
            let view_dir = (orig - ray_o).normalize_or_zero();
            let mut best_axis = GizmoAxis::None;
            let mut best_score = f32::INFINITY;
            let mut best_t = f32::INFINITY;

            for (axis, normal) in axes {
                if view_dir.dot(normal).abs() < 0.14 {
                    continue;
                }
                let (t0, t1) = ring_basis_oriented(axis, basis_rot);
                let mut ring_min_dist = f32::INFINITY;
                let mut ring_min_t = f32::INFINITY;

                for i in 0..RING_SEGMENTS {
                    let a0 = (i as f32 / RING_SEGMENTS as f32) * TAU;
                    let a1 = ((i + 1) as f32 / RING_SEGMENTS as f32) * TAU;
                    let p0 = orig + (t0 * a0.cos() + t1 * a0.sin()) * ring_radius;
                    let p1 = orig + (t0 * a1.cos() + t1 * a1.sin()) * ring_radius;
                    let (dist, t) = ray_segment_closest_distance(ray_o, ray_d, p0, p1);
                    if dist < ring_min_dist - 1e-5
                        || ((dist - ring_min_dist).abs() <= 1e-5 && t < ring_min_t)
                    {
                        ring_min_dist = dist;
                        ring_min_t = t;
                    }
                }

                if ring_min_dist <= hit_radius {
                    let face_bias = (1.0 - ray_d.dot(normal).abs()) * 0.04 * gizmo_scale;
                    let score = ring_min_dist + face_bias;
                    if score < best_score - 1e-5
                        || ((score - best_score).abs() <= 1e-5 && ring_min_t < best_t)
                    {
                        best_score = score;
                        best_t = ring_min_t;
                        best_axis = axis;
                    }
                }
            }
            if best_axis == GizmoAxis::None {
                let dot_hit_radius = 0.15 * gizmo_scale;
                for (axis, normal) in axes {
                    let align = view_dir.dot(normal).abs();
                    if align < 0.14 || align > 0.92 {
                        continue;
                    }
                    for sign in [1.0_f32, -1.0_f32] {
                        let dot_center = orig + normal * (sign * 1.08 * gizmo_scale);
                        let (dist, t) =
                            ray_segment_closest_distance(ray_o, ray_d, dot_center, dot_center);
                        if dist <= dot_hit_radius
                            && (dist < best_score - 1e-5
                                || ((dist - best_score).abs() <= 1e-5 && t < best_t))
                        {
                            best_score = dist;
                            best_t = t;
                            best_axis = axis;
                        }
                    }
                }
            }
            best_axis
        }
    }
}

fn ray_aabb_minmax_intersect(ray_o: Vec3, ray_d: Vec3, bmin: Vec3, bmax: Vec3) -> Option<f32> {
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

fn ray_aabb_intersect(ray_o: Vec3, ray_d: Vec3, center: Vec3, half_extents: Vec3) -> Option<f32> {
    ray_aabb_minmax_intersect(ray_o, ray_d, center - half_extents, center + half_extents)
}

fn ray_to_object_local(
    ray: Ray3,
    world_pos: [f32; 3],
    world_rot_deg: [f32; 3],
    world_scale: [f32; 3],
) -> Option<(Vec3, Vec3)> {
    let ray_o = Vec3::from_array(ray.origin);
    let ray_d = Vec3::from_array(ray.dir).normalize_or_zero();
    if ray_d.length_squared() <= 1e-8 {
        return None;
    }
    let pos = Vec3::from_array(world_pos);
    let inv_rot = euler_yxz_deg_to_quat(world_rot_deg).conjugate();
    let sx = if world_scale[0].abs() > 1e-6 {
        world_scale[0]
    } else {
        1e-6_f32.copysign(world_scale[0])
    };
    let sy = if world_scale[1].abs() > 1e-6 {
        world_scale[1]
    } else {
        1e-6_f32.copysign(world_scale[1])
    };
    let sz = if world_scale[2].abs() > 1e-6 {
        world_scale[2]
    } else {
        1e-6_f32.copysign(world_scale[2])
    };
    let inv_scale = Vec3::new(1.0 / sx, 1.0 / sy, 1.0 / sz);
    let local_o = (inv_rot * (ray_o - pos)) * inv_scale;
    let local_d = (inv_rot * ray_d) * inv_scale;
    Some((local_o, local_d))
}

pub fn pick_node_aabb_oriented(
    ray: Ray3,
    world_pos: [f32; 3],
    world_rot_deg: [f32; 3],
    world_scale: [f32; 3],
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
) -> Option<f32> {
    let (local_o, local_d) = ray_to_object_local(ray, world_pos, world_rot_deg, world_scale)?;
    let a = Vec3::from_array(bounds_min);
    let b = Vec3::from_array(bounds_max);
    let bmin = a.min(b);
    let bmax = a.max(b);
    ray_aabb_minmax_intersect(local_o, local_d, bmin, bmax)
}

pub fn pick_mesh_triangles(
    ray: Ray3,
    world_pos: [f32; 3],
    world_rot_deg: [f32; 3],
    world_scale: [f32; 3],
    positions: &[[f32; 3]],
    indices: &[u32],
) -> Option<f32> {
    if positions.is_empty() || indices.len() < 3 {
        return None;
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for p in positions {
        let v = Vec3::from_array(*p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    if !bmin.x.is_finite() || !bmax.x.is_finite() {
        return None;
    }
    pick_mesh_triangles_with_bounds(
        ray,
        world_pos,
        world_rot_deg,
        world_scale,
        positions,
        indices,
        bmin.to_array(),
        bmax.to_array(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn pick_mesh_triangles_with_bounds(
    ray: Ray3,
    world_pos: [f32; 3],
    world_rot_deg: [f32; 3],
    world_scale: [f32; 3],
    positions: &[[f32; 3]],
    indices: &[u32],
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
) -> Option<f32> {
    if positions.is_empty() || indices.len() < 3 {
        return None;
    }
    let a = Vec3::from_array(bounds_min);
    let b = Vec3::from_array(bounds_max);
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let bmin = a.min(b);
    let bmax = a.max(b);
    let (local_o, local_d) = ray_to_object_local(ray, world_pos, world_rot_deg, world_scale)?;
    ray_aabb_minmax_intersect(local_o, local_d, bmin, bmax)?;

    let mut best_t = f32::INFINITY;
    for tri in indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
            continue;
        }
        let v0 = Vec3::from_array(positions[i0]);
        let v1 = Vec3::from_array(positions[i1]);
        let v2 = Vec3::from_array(positions[i2]);

        let e1 = v1 - v0;
        let e2 = v2 - v0;
        let h = local_d.cross(e2);
        let det = e1.dot(h);
        if det.abs() <= 1e-8 {
            continue;
        }
        let f = 1.0 / det;
        let s = local_o - v0;
        let u = f * s.dot(h);
        if !(0.0..=1.0).contains(&u) {
            continue;
        }
        let q = s.cross(e1);
        let v = f * local_d.dot(q);
        if v < 0.0 || u + v > 1.0 {
            continue;
        }
        let t = f * e2.dot(q);
        if t > 1e-6 && t < best_t {
            best_t = t;
        }
    }

    if best_t.is_finite() { Some(best_t) } else { None }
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

pub fn pick_node_obb(
    ray: CameraRay,
    nodes: &[PickableNode],
    rotations_deg: &[[f32; 3]],
) -> Option<u64> {
    let ray_o = Vec3::from_array(ray.origin);
    let ray_d = Vec3::from_array(ray.dir).normalize_or_zero();
    if ray_d.length_squared() <= 1e-8 {
        return None;
    }

    let mut best_id = None;
    let mut best_t = f32::INFINITY;

    for (idx, node) in nodes.iter().enumerate() {
        let center = Vec3::from_array(node.position);
        let half = Vec3::from_array(node.half_extents).abs();
        let rot_deg = rotations_deg.get(idx).copied().unwrap_or([0.0, 0.0, 0.0]);
        let rot = euler_yxz_deg_to_quat(rot_deg);
        let inv_rot = rot.conjugate();
        let local_o = inv_rot * (ray_o - center);
        let local_d = (inv_rot * ray_d).normalize_or_zero();
        if let Some(t) = ray_aabb_intersect(local_o, local_d, Vec3::ZERO, half) {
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
    drag_gizmo_oriented(
        axis,
        mode,
        prev_ray,
        curr_ray,
        origin,
        current_pos,
        current_rot_deg,
        current_scale,
        [0.0, 0.0, 0.0],
    )
}

#[allow(clippy::too_many_arguments)]
pub fn drag_gizmo_oriented(
    axis: GizmoAxis,
    mode: GizmoMode,
    prev_ray: CameraRay,
    curr_ray: CameraRay,
    origin: [f32; 3],
    current_pos: [f32; 3],
    current_rot_deg: [f32; 3],
    current_scale: [f32; 3],
    gizmo_rot_deg: [f32; 3],
) -> ([f32; 3], [f32; 3], [f32; 3]) {
    if axis == GizmoAxis::None {
        return (current_pos, current_rot_deg, current_scale);
    }

    let prev_o = Vec3::from_array(prev_ray.origin);
    let prev_d = Vec3::from_array(prev_ray.dir).normalize_or_zero();
    let curr_o = Vec3::from_array(curr_ray.origin);
    let curr_d = Vec3::from_array(curr_ray.dir).normalize_or_zero();
    let orig = Vec3::from_array(origin);
    let basis_rot = euler_yxz_deg_to_quat(gizmo_rot_deg);
    let is_local = gizmo_rot_deg[0].abs() > 1e-5
        || gizmo_rot_deg[1].abs() > 1e-5
        || gizmo_rot_deg[2].abs() > 1e-5;

    let mut pos = current_pos;
    let mut rot = current_rot_deg;
    let mut scale = current_scale;

    match mode {
        GizmoMode::Translate => {
            if let Some(unit) = axis.unit_vec() {
                let axis_vec = (basis_rot * unit).normalize_or_zero();
                let plane_n = best_axis_plane_normal(axis_vec, curr_d);
                if let (Some((_, p0)), Some((_, p1))) = (
                    ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                    ray_plane_intersect(curr_o, curr_d, orig, plane_n),
                ) {
                    let delta = (p1 - p0).dot(axis_vec);
                    let next = Vec3::from_array(pos) + axis_vec * delta;
                    pos = next.to_array();
                }
            } else if let Some(local_normal) = axis.plane_normal() {
                let plane_n = (basis_rot * local_normal).normalize_or_zero();
                if let (Some((_, p0)), Some((_, p1))) = (
                    ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                    ray_plane_intersect(curr_o, curr_d, orig, plane_n),
                ) {
                    let raw = p1 - p0;
                    let planar = raw - plane_n * raw.dot(plane_n);
                    let next = Vec3::from_array(pos) + planar;
                    pos = next.to_array();
                }
            }
        }
        GizmoMode::Scale => {
            if axis == GizmoAxis::All {
                let plane_n = -curr_d;
                if let (Some((_, p0)), Some((_, p1))) = (
                    ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                    ray_plane_intersect(curr_o, curr_d, orig, plane_n),
                ) {
                    let ref_up = if plane_n.y.abs() < 0.95 { Vec3::Y } else { Vec3::X };
                    let cam_right = ref_up.cross(plane_n).normalize_or_zero();
                    let cam_up = plane_n.cross(cam_right).normalize_or_zero();
                    let diag = (cam_right + cam_up).normalize_or_zero();
                    let delta = (p1 - p0).dot(diag);
                    let factor = (1.0 + delta).max(0.01);
                    scale[0] = (scale[0] * factor).max(0.01);
                    scale[1] = (scale[1] * factor).max(0.01);
                    scale[2] = (scale[2] * factor).max(0.01);
                }
            } else if let (Some(unit), Some(comp)) = (axis.unit_vec(), axis.component_index()) {
                // Roblox Studio-style independent per-side scaling:
                // Pulling any of the 6 side handles (+X/-X/+Y/-Y/+Z/-Z) grows or shrinks
                // only that face while keeping the opposite face locked in world space.
                let axis_vec = (basis_rot * unit).normalize_or_zero();
                let plane_n = best_axis_plane_normal(axis_vec, curr_d);
                if let (Some((_, p0)), Some((_, p1))) = (
                    ray_plane_intersect(prev_o, prev_d, orig, plane_n),
                    ray_plane_intersect(curr_o, curr_d, orig, plane_n),
                ) {
                    let delta = (p1 - p0).dot(axis_vec);
                    let old_s = scale[comp];
                    let new_s = (old_s + delta).max(0.05);
                    let actual_delta = new_s - old_s;
                    scale[comp] = new_s;
                    let next_pos = Vec3::from_array(pos) + axis_vec * (actual_delta * 0.5);
                    pos = next_pos.to_array();
                }
            }
        }
        GizmoMode::Rotate => {
            let Some(unit) = axis.unit_vec() else {
                return (pos, rot, scale);
            };
            let axis_vec = (basis_rot * unit).normalize_or_zero();
            let grazing = prev_d.dot(axis_vec).abs() < 0.15 || curr_d.dot(axis_vec).abs() < 0.15;
            let mut delta_deg = 0.0_f32;
            let mut computed = false;

            if !grazing {
                if let (Some((_, p0)), Some((_, p1))) = (
                    ray_plane_intersect(prev_o, prev_d, orig, axis_vec),
                    ray_plane_intersect(curr_o, curr_d, orig, axis_vec),
                ) {
                    let v0 = (p0 - orig).normalize_or_zero();
                    let v1 = (p1 - orig).normalize_or_zero();
                    if v0.length_squared() > 1e-6 && v1.length_squared() > 1e-6 {
                        let sin_a = axis_vec.dot(v0.cross(v1));
                        let cos_a = v0.dot(v1);
                        delta_deg = sin_a.atan2(cos_a).to_degrees();
                        computed = true;
                    }
                }
            }

            if !computed {
                let tangent = axis_vec.cross(curr_d).normalize_or_zero();
                if tangent.length_squared() > 1e-6 {
                    let t0 = (orig - prev_o).dot(prev_d).max(0.1);
                    let t1 = (orig - curr_o).dot(curr_d).max(0.1);
                    let p0 = prev_o + prev_d * t0;
                    let p1 = curr_o + curr_d * t1;
                    let dist = (orig - curr_o).length().max(0.5);
                    let ring_r = compute_gizmo_scale(dist, 60.0) * 0.90;
                    let world_delta = (p1 - p0).dot(tangent);
                    delta_deg = (world_delta / ring_r.max(0.25)).to_degrees();
                }
            }

            if delta_deg.is_finite() {
                if is_local {
                    let cur_q = euler_yxz_deg_to_quat(rot);
                    let delta_q = Quat::from_axis_angle(axis_vec, delta_deg.to_radians());
                    rot = quat_to_euler_yxz_deg((delta_q * cur_q).normalize());
                } else {
                    match axis {
                        GizmoAxis::X => rot[0] += delta_deg,
                        GizmoAxis::Y => rot[1] += delta_deg,
                        GizmoAxis::Z => rot[2] += delta_deg,
                        _ => {}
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
        CameraRay, GizmoAxis, GizmoMode, GizmoSpace, PickableNode, camera_ray_from_norm,
        compute_gizmo_scale, drag_gizmo, drag_gizmo_oriented, euler_yxz_deg_to_quat,
        pick_gizmo_axis, pick_gizmo_axis_oriented, pick_mesh_triangles,
        pick_mesh_triangles_with_bounds, pick_node_aabb_oriented, pick_node_obb, pick_scene_node,
        quat_to_euler_yxz_deg, world_delta_to_local,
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
    fn gizmo_mode_from_wire_u32_maps_canonical_ids() {
        assert_eq!(GizmoMode::from_wire_u32(0), None);
        assert_eq!(GizmoMode::from_wire_u32(1), Some(GizmoMode::Translate));
        assert_eq!(GizmoMode::from_wire_u32(2), Some(GizmoMode::Rotate));
        assert_eq!(GizmoMode::from_wire_u32(3), Some(GizmoMode::Scale));
        assert_eq!(GizmoMode::from_wire_u32(4), None);
        assert_eq!(GizmoMode::from_wire_u32(u32::MAX), None);
        assert_ne!(GizmoSpace::World, GizmoSpace::Local);
        assert_eq!(GizmoAxis::from_u32(4), GizmoAxis::XY);
        assert_eq!(GizmoAxis::from_u32(5), GizmoAxis::XZ);
        assert_eq!(GizmoAxis::from_u32(6), GizmoAxis::YZ);
        assert_eq!(GizmoAxis::from_u32(7), GizmoAxis::All);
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
    fn pick_gizmo_axis_hits_translate_xyz_planes_scale_center_and_rotate_xyz() {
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
        let hit_xy = pick_gizmo_axis(
            ray_toward(Vec3::new(0.35, 0.35, 5.0), Vec3::new(0.35, 0.35, 0.0)),
            origin,
            1.0,
            GizmoMode::Translate,
        );
        let hit_xz = pick_gizmo_axis(
            ray_toward(Vec3::new(0.35, 5.0, 0.35), Vec3::new(0.35, 0.0, 0.35)),
            origin,
            1.0,
            GizmoMode::Translate,
        );
        let hit_yz = pick_gizmo_axis(
            ray_toward(Vec3::new(5.0, 0.35, 0.35), Vec3::new(0.0, 0.35, 0.35)),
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
        assert_eq!(hit_xy, GizmoAxis::XY);
        assert_eq!(hit_xz, GizmoAxis::XZ);
        assert_eq!(hit_yz, GizmoAxis::YZ);
        assert_eq!(miss, GizmoAxis::None);

        let hit_scale_all = pick_gizmo_axis(
            ray_toward(eye, Vec3::ZERO),
            origin,
            1.0,
            GizmoMode::Scale,
        );
        assert_eq!(hit_scale_all, GizmoAxis::All);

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
            ray_toward(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.4, 0.4, 0.0)),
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
    fn pick_and_drag_rotate_ring_works_at_grazing_angles_without_45_cap() {
        let origin = [0.0, 0.0, 0.0];
        let eye_low_y = Vec3::new(0.0, 0.85, 5.0);
        let target_on_y_ring = Vec3::new(0.636, 0.0, 0.636);
        let picked = pick_gizmo_axis(
            ray_toward(eye_low_y, target_on_y_ring),
            origin,
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(picked, GizmoAxis::Y);

        let eye_edge_y = Vec3::new(0.0, 0.0, 5.0);

        let prev_r = ray_toward(eye_edge_y, Vec3::new(-0.5, 0.0, 0.0));
        let curr_r = ray_toward(eye_edge_y, Vec3::new(0.5, 0.0, 0.0));
        let (_, next_rot, _) = drag_gizmo(
            GizmoAxis::Y,
            GizmoMode::Rotate,
            prev_r,
            curr_r,
            origin,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!(next_rot[1].is_finite());
        assert!(
            next_rot[1].abs() > 45.0,
            "expected continuous rotation beyond 45 deg at grazing angle, got {}",
            next_rot[1]
        );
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
    fn pick_node_obb_uses_yxz_euler_order() {
        let nodes = [PickableNode {
            id: 77,
            position: [0.0, 0.0, 0.0],
            half_extents: [2.0, 0.25, 0.25],
        }];
        let rots = [[30.0, 90.0, 0.0]];
        let expected_tip = euler_yxz_deg_to_quat(rots[0]) * Vec3::new(1.5, 0.0, 0.0);
        let hit_ray = ray_toward(expected_tip + Vec3::new(0.0, 5.0, 0.0), expected_tip);
        assert_eq!(pick_node_obb(hit_ray, &nodes, &rots), Some(77));

        let miss_ray = ray_toward(Vec3::new(1.5, 5.0, 0.0), Vec3::new(1.5, 0.0, 0.0));
        assert_eq!(pick_node_obb(miss_ray, &nodes, &rots), None);
    }

    #[test]
    fn pick_mesh_triangles_and_oriented_aabb_distinguish_holes_and_geometry() {
        let positions = vec![
            [-1.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 2.0, 0.0],
        ];
        let indices = vec![0, 1, 2];
        let world_pos = [2.0, 1.0, -3.0];
        let world_rot = [0.0, 45.0, 0.0];
        let world_scale = [2.0, 2.0, 2.0];

        let rot_q = euler_yxz_deg_to_quat(world_rot);
        let world_center = Vec3::from_array(world_pos)
            + rot_q * (Vec3::new(0.0, 0.6, 0.0) * Vec3::from_array(world_scale));
        let hit_ray = ray_toward(world_center + Vec3::new(0.0, 0.0, 6.0), world_center);
        let t_aabb = pick_node_aabb_oriented(
            hit_ray,
            world_pos,
            world_rot,
            world_scale,
            [-1.0, 0.0, -0.05],
            [1.0, 2.0, 0.05],
        );
        let t_tri = pick_mesh_triangles(
            hit_ray,
            world_pos,
            world_rot,
            world_scale,
            &positions,
            &indices,
        );
        assert!(t_aabb.is_some());
        assert!(t_tri.is_some());
        assert!((t_tri.unwrap() - 6.0).abs() < 1e-3);

        let corner_empty = Vec3::from_array(world_pos)
            + rot_q * (Vec3::new(0.9, 1.9, 0.0) * Vec3::from_array(world_scale));
        let miss_tri_ray = ray_toward(corner_empty + Vec3::new(0.0, 0.0, 6.0), corner_empty);
        assert!(
            pick_mesh_triangles(
                miss_tri_ray,
                world_pos,
                world_rot,
                world_scale,
                &positions,
                &indices
            )
            .is_none()
        );
    }

    #[test]
    fn world_delta_to_local_inverts_parent_rotation_and_scale() {
        let parent_rot = [0.0, 90.0, 0.0];
        let parent_scale = [2.0, 4.0, 0.5];
        let world_delta = [0.0, 8.0, -2.0];
        let local = world_delta_to_local(world_delta, parent_rot, parent_scale);
        assert!((local[0] - 1.0).abs() < 1e-4, "got {local:?}");
        assert!((local[1] - 2.0).abs() < 1e-4, "got {local:?}");
        assert!(local[2].abs() < 1e-4, "got {local:?}");

        let round_trip = euler_yxz_deg_to_quat([25.0, -40.0, 15.0]);
        let deg = quat_to_euler_yxz_deg(round_trip);
        assert!((deg[0] - 25.0).abs() < 1e-3);
        assert!((deg[1] - (-40.0)).abs() < 1e-3);
        assert!((deg[2] - 15.0).abs() < 1e-3);
    }

    #[test]
    fn drag_gizmo_computes_accurate_translate_planar_rotate_and_proportional_scale() {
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

        let curr_xy = ray_toward(eye_z, Vec3::new(1.2, -0.8, 0.0));
        let (pos_xy, _, _) = drag_gizmo(
            GizmoAxis::XY,
            GizmoMode::Translate,
            prev_t,
            curr_xy,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!((pos_xy[0] - 1.2).abs() < 1e-3);
        assert!((pos_xy[1] - (-0.8)).abs() < 1e-3);
        assert!(pos_xy[2].abs() < 1e-4);

        let prev_s = ray_toward(eye_z, Vec3::new(0.0, 0.0, 0.0));
        let curr_s = ray_toward(eye_z, Vec3::new(0.0, -2.0, 0.0));
        let (clamped_pos, _, clamped_scale) = drag_gizmo(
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
        // Opposite (-Y) face stays pinned at -0.5: clamped_pos.y - clamped_scale.y * 0.5 == -0.5
        assert!((clamped_pos[1] - clamped_scale[1] * 0.5 - (-0.5)).abs() < 1e-4);

        // Pulling +Y handle up by +0.5 grows Y from 4.0 -> 4.5 and shifts center by +0.25
        // so the bottom (-Y) face remains locked at -2.0.
        let curr_s_up = ray_toward(eye_z, Vec3::new(0.0, 0.5, 0.0));
        let (up_pos, _, prop_scale) = drag_gizmo(
            GizmoAxis::Y,
            GizmoMode::Scale,
            prev_s,
            curr_s_up,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 4.0, 1.0],
        );
        assert!((prop_scale[1] - 4.5).abs() < 1e-3);
        assert!((up_pos[1] - 0.25).abs() < 1e-3);
        assert!((up_pos[1] - prop_scale[1] * 0.5 - (-2.0)).abs() < 1e-3);

        // Pulling -X (red negative) handle outward to -1.5 must GROW X (not invert!)
        // and keep the +X face locked at +0.5.
        let prev_neg_x = ray_toward(eye_z, Vec3::new(-0.5, 0.0, 0.0));
        let curr_neg_x = ray_toward(eye_z, Vec3::new(-1.5, 0.0, 0.0));
        let (neg_x_pos, _, neg_x_scale) = drag_gizmo(
            GizmoAxis::NegX,
            GizmoMode::Scale,
            prev_neg_x,
            curr_neg_x,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
        );
        assert!((neg_x_scale[0] - 2.0).abs() < 1e-3, "pulling -X outward must grow X: {:?}", neg_x_scale);
        assert!((neg_x_pos[0] - (-0.5)).abs() < 1e-3, "center must shift -0.5: {:?}", neg_x_pos);
        assert!((neg_x_pos[0] + neg_x_scale[0] * 0.5 - 0.5).abs() < 1e-3, "+X face must stay locked");

        // Picking the -X scale handle returns GizmoAxis::NegX, and +X returns GizmoAxis::X
        let pick_neg_x = pick_gizmo_axis(
            ray_toward(eye_z, Vec3::new(-0.7, 0.0, 0.0)),
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Scale,
        );
        let pick_pos_x = pick_gizmo_axis(
            ray_toward(eye_z, Vec3::new(0.7, 0.0, 0.0)),
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Scale,
        );
        assert_eq!(pick_neg_x, GizmoAxis::NegX);
        assert_eq!(pick_pos_x, GizmoAxis::X);

        let curr_all = ray_toward(eye_z, Vec3::new(0.5, 0.5, 0.0));
        let (_, _, all_scale) = drag_gizmo(
            GizmoAxis::All,
            GizmoMode::Scale,
            prev_s,
            curr_all,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 2.0],
        );
        assert!(all_scale[0] > 2.5);
        assert!((all_scale[0] - all_scale[1]).abs() < 1e-5);
        assert!((all_scale[1] - all_scale[2]).abs() < 1e-5);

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

        let local_picked = pick_gizmo_axis_oriented(
            ray_toward(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 0.0, -0.65)),
            [0.0, 0.0, 0.0],
            [0.0, 90.0, 0.0],
            1.0,
            GizmoMode::Translate,
        );
        assert_eq!(local_picked, GizmoAxis::X);

        let (local_pos, _, _) = drag_gizmo_oriented(
            GizmoAxis::X,
            GizmoMode::Translate,
            ray_toward(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 0.0, 0.0)),
            ray_toward(Vec3::new(0.0, 5.0, 0.0), Vec3::new(0.0, 0.0, -2.0)),
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [0.0, 90.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.0, 90.0, 0.0],
        );
        assert!(local_pos[0].abs() < 1e-3);
        assert!((local_pos[2] - (-2.0)).abs() < 1e-3);
    }

    #[test]
    fn compute_gizmo_scale_clamps_and_wider_touch_radius_hits() {
        let near_s = compute_gizmo_scale(0.1, 60.0);
        let mid_s = compute_gizmo_scale(10.0, 60.0);
        let far_s = compute_gizmo_scale(1000.0, 60.0);
        assert!((near_s - 0.22).abs() < 1e-5);
        assert!((mid_s - 1.75).abs() < 1e-4);
        assert!((far_s - 7.5).abs() < 1e-5);

        let hit_wide = pick_gizmo_axis(
            ray_toward(Vec3::new(0.6, 0.19, 5.0), Vec3::new(0.6, 0.19, 0.0)),
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Translate,
        );
        assert_eq!(hit_wide, GizmoAxis::X);

        let positions = vec![[-1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 2.0, 0.0]];
        let indices = vec![0, 1, 2];
        let ray = ray_toward(Vec3::new(0.0, 0.5, 4.0), Vec3::new(0.0, 0.5, 0.0));
        let t = pick_mesh_triangles_with_bounds(
            ray,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            &positions,
            &indices,
            [-1.0, 0.0, -0.01],
            [1.0, 2.0, 0.01],
        );
        assert!(t.is_some());
        assert!((t.unwrap() - 4.0).abs() < 1e-3);
    }

    #[test]
    fn pick_gizmo_axis_oriented_skips_edge_on_rotate_rings() {
        let origin = [0.0, 0.0, 0.0];
        let eye_z = Vec3::new(0.0, 0.0, 5.0);

        let skipped_edge_xy = pick_gizmo_axis_oriented(
            ray_toward(eye_z, Vec3::new(0.0, 0.0, 0.90)),
            origin,
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(skipped_edge_xy, GizmoAxis::None);

        let z_unblocked_by_edge_y = pick_gizmo_axis_oriented(
            ray_toward(eye_z, Vec3::new(0.90, 0.0, 0.0)),
            origin,
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(z_unblocked_by_edge_y, GizmoAxis::Z);

        let aligned_outer_z = pick_gizmo_axis_oriented(
            ray_toward(eye_z, Vec3::new(0.0, 1.11, 0.0)),
            origin,
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(aligned_outer_z, GizmoAxis::Z);

        let eye_below_threshold = Vec3::new(0.0, 0.5, 5.0);
        let skipped_shallow_y = pick_gizmo_axis_oriented(
            ray_toward(eye_below_threshold, Vec3::new(0.0, 0.0, 0.90)),
            origin,
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(skipped_shallow_y, GizmoAxis::None);

        let eye_above_threshold = Vec3::new(0.0, 1.05, 5.0);
        let picked_visible_y = pick_gizmo_axis_oriented(
            ray_toward(eye_above_threshold, Vec3::new(0.0, 0.0, 0.90)),
            origin,
            [0.0, 0.0, 0.0],
            1.0,
            GizmoMode::Rotate,
        );
        assert_eq!(picked_visible_y, GizmoAxis::Y);
    }

    #[test]
    fn studio_gizmo_scale_and_forgiving_mobile_pick_radius() {
        assert!((compute_gizmo_scale(0.5, 60.0) - 0.22).abs() < 1e-5);
        assert!((compute_gizmo_scale(5.0, 60.0) - 0.875).abs() < 1e-4);
        assert!((compute_gizmo_scale(20.0, 60.0) - 3.5).abs() < 1e-4);
        assert!((compute_gizmo_scale(80.0, 60.0) - 7.5).abs() < 1e-5);

        let scale = compute_gizmo_scale(5.0, 60.0);
        let hit_axis = pick_gizmo_axis(
            ray_toward(Vec3::new(0.5 * scale, 0.23 * scale, 5.0), Vec3::new(0.5 * scale, 0.23 * scale, 0.0)),
            [0.0, 0.0, 0.0],
            scale,
            GizmoMode::Translate,
        );
        assert_eq!(hit_axis, GizmoAxis::X);

        let hit_ring = pick_gizmo_axis(
            ray_toward(Vec3::new(0.0, 1.12 * scale, 5.0), Vec3::new(0.0, 1.12 * scale, 0.0)),
            [0.0, 0.0, 0.0],
            scale,
            GizmoMode::Rotate,
        );
        assert_eq!(hit_ring, GizmoAxis::Z);
    }
}
