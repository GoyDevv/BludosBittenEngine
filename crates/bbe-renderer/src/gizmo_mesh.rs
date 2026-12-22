use crate::mesh::euler_deg_to_quat_yxz;
use bbe_core::{Quat, Vec3};
use std::f32::consts::TAU;

pub const GIZMO_AXIS_NONE: u32 = 0;
pub const GIZMO_AXIS_X: u32 = 1;
pub const GIZMO_AXIS_Y: u32 = 2;
pub const GIZMO_AXIS_Z: u32 = 3;
pub const GIZMO_AXIS_XY: u32 = 4;
pub const GIZMO_AXIS_XZ: u32 = 5;
pub const GIZMO_AXIS_YZ: u32 = 6;
pub const GIZMO_AXIS_ALL: u32 = 7;

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GizmoVertex {
    pub position: [f32; 3],
    pub color: [f32; 4],
    pub axis_id: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct GizmoUniform {
    pub view_proj: [[f32; 4]; 4],
    pub ring_alphas: [f32; 4],
    pub view_dir_and_mode: [f32; 4],
    pub origin_and_pad: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct GizmoPushConstants {
    pub pre_transform: [f32; 4],
}

pub const GIZMO_WGSL: &str = r#"
struct GizmoUniform {
    view_proj: mat4x4<f32>,
    ring_alphas: vec4<f32>,
    view_dir_and_mode: vec4<f32>,
    origin_and_pad: vec4<f32>,
};

struct GizmoPush {
    pre_transform: vec4<f32>,
};

var<immediate> pc: GizmoPush;

@group(0) @binding(0)
var<uniform> gizmo: GizmoUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) local_pos: vec3<f32>,
    @location(2) axis_id: f32,
};

@vertex
fn vs_gizmo(
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
    @location(2) axis_id: f32,
) -> VsOut {
    var out: VsOut;
    let clip = gizmo.view_proj * vec4<f32>(pos, 1.0);
    let rot_xy = vec2<f32>(
        dot(pc.pre_transform.xy, clip.xy),
        dot(pc.pre_transform.zw, clip.xy),
    );
    out.clip_pos = vec4<f32>(rot_xy, clip.z, clip.w);
    out.color = color;
    out.local_pos = pos - gizmo.origin_and_pad.xyz;
    out.axis_id = axis_id;
    return out;
}

@fragment
fn fs_gizmo(in: VsOut) -> @location(0) vec4<f32> {
    let axis_idx = u32(clamp(in.axis_id + 0.5, 0.0, 3.0));
    var ring_alpha = gizmo.ring_alphas.w;
    if (axis_idx == 0u) {
        ring_alpha = gizmo.ring_alphas.x;
    } else if (axis_idx == 1u) {
        ring_alpha = gizmo.ring_alphas.y;
    } else if (axis_idx == 2u) {
        ring_alpha = gizmo.ring_alphas.z;
    }
    var alpha = in.color.a * ring_alpha;
    if (gizmo.view_dir_and_mode.w > 0.5) {
        let lp_len = length(in.local_pos);
        if (lp_len > 1e-5) {
            let nd = dot(in.local_pos / lp_len, gizmo.view_dir_and_mode.xyz);
            if (nd < 0.0) {
                alpha = alpha * 0.40;
            }
        }
    }
    if (alpha < 0.02) {
        discard;
    }
    return vec4<f32>(in.color.rgb, alpha);
}
"#;

const COLOR_X: [f32; 4] = [1.0, 0.25, 0.25, 1.0];
const COLOR_Y: [f32; 4] = [0.25, 0.95, 0.30, 1.0];
const COLOR_Z: [f32; 4] = [0.25, 0.55, 1.0, 1.0];
const COLOR_ACTIVE: [f32; 4] = [1.0, 0.90, 0.20, 1.0];
const COLOR_CENTER: [f32; 4] = [0.92, 0.92, 0.95, 1.0];
const COLOR_PLANE_XY: [f32; 4] = [0.25, 0.55, 1.0, 0.42];
const COLOR_PLANE_XZ: [f32; 4] = [0.25, 0.95, 0.30, 0.42];
const COLOR_PLANE_YZ: [f32; 4] = [1.0, 0.25, 0.25, 0.42];
const COLOR_PLANE_ACTIVE: [f32; 4] = [1.0, 0.90, 0.20, 0.82];

fn axis_shader_id(axis_id: u32) -> f32 {
    match axis_id {
        GIZMO_AXIS_X => 0.0,
        GIZMO_AXIS_Y => 1.0,
        GIZMO_AXIS_Z => 2.0,
        _ => 3.0,
    }
}

fn axis_color(axis_id: u32, active_axis: u32) -> [f32; 4] {
    if active_axis == axis_id {
        return COLOR_ACTIVE;
    }
    match axis_id {
        GIZMO_AXIS_X => COLOR_X,
        GIZMO_AXIS_Y => COLOR_Y,
        _ => COLOR_Z,
    }
}

fn plane_color(plane_axis_id: u32, active_axis: u32) -> [f32; 4] {
    if active_axis == plane_axis_id {
        return COLOR_PLANE_ACTIVE;
    }
    match plane_axis_id {
        GIZMO_AXIS_XY => COLOR_PLANE_XY,
        GIZMO_AXIS_XZ => COLOR_PLANE_XZ,
        _ => COLOR_PLANE_YZ,
    }
}

fn axis_basis(axis_id: u32, rot: Quat) -> (Vec3, Vec3, Vec3) {
    let (a, t0, t1) = match axis_id {
        GIZMO_AXIS_X => (Vec3::X, Vec3::Y, Vec3::Z),
        GIZMO_AXIS_Y => (Vec3::Y, Vec3::Z, Vec3::X),
        _ => (Vec3::Z, Vec3::X, Vec3::Y),
    };
    (rot * a, rot * t0, rot * t1)
}

#[allow(clippy::too_many_arguments)]
fn push_cylinder(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    origin: Vec3,
    axis: Vec3,
    t0: Vec3,
    t1: Vec3,
    start: f32,
    end: f32,
    radius: f32,
    segments: u32,
    color: [f32; 4],
    axis_id: f32,
) {
    let base = verts.len() as u32;
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * TAU;
        let radial = (t0 * angle.cos() + t1 * angle.sin()) * radius;
        let p0 = origin + axis * start + radial;
        let p1 = origin + axis * end + radial;
        verts.push(GizmoVertex {
            position: p0.to_array(),
            color,
            axis_id,
        });
        verts.push(GizmoVertex {
            position: p1.to_array(),
            color,
            axis_id,
        });
    }
    for i in 0..segments {
        let next = (i + 1) % segments;
        let i0 = base + i * 2;
        let i1 = i0 + 1;
        let i2 = base + next * 2;
        let i3 = i2 + 1;
        indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_cone(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    origin: Vec3,
    axis: Vec3,
    t0: Vec3,
    t1: Vec3,
    base_dist: f32,
    tip_dist: f32,
    radius: f32,
    segments: u32,
    color: [f32; 4],
    axis_id: f32,
) {
    let tip_idx = verts.len() as u32;
    verts.push(GizmoVertex {
        position: (origin + axis * tip_dist).to_array(),
        color,
        axis_id,
    });
    let center_idx = verts.len() as u32;
    verts.push(GizmoVertex {
        position: (origin + axis * base_dist).to_array(),
        color,
        axis_id,
    });
    let ring_base = verts.len() as u32;
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * TAU;
        let radial = (t0 * angle.cos() + t1 * angle.sin()) * radius;
        let p = origin + axis * base_dist + radial;
        verts.push(GizmoVertex {
            position: p.to_array(),
            color,
            axis_id,
        });
    }
    for i in 0..segments {
        let next = (i + 1) % segments;
        let r0 = ring_base + i;
        let r1 = ring_base + next;
        indices.extend_from_slice(&[r0, r1, tip_idx]);
        indices.extend_from_slice(&[center_idx, r1, r0]);
    }
}

fn push_oriented_cube(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    rot: Quat,
    half: f32,
    color: [f32; 4],
    axis_id: f32,
) {
    let base = verts.len() as u32;
    let corners = [
        Vec3::new(-half, -half, -half),
        Vec3::new(half, -half, -half),
        Vec3::new(half, half, -half),
        Vec3::new(-half, half, -half),
        Vec3::new(-half, -half, half),
        Vec3::new(half, -half, half),
        Vec3::new(half, half, half),
        Vec3::new(-half, half, half),
    ];
    for c in corners {
        verts.push(GizmoVertex {
            position: (center + rot * c).to_array(),
            color,
            axis_id,
        });
    }
    let tris: [[u32; 3]; 12] = [
        [4, 5, 6],
        [4, 6, 7],
        [1, 0, 3],
        [1, 3, 2],
        [5, 1, 2],
        [5, 2, 6],
        [0, 4, 7],
        [0, 7, 3],
        [7, 6, 2],
        [7, 2, 3],
        [0, 1, 5],
        [0, 5, 4],
    ];
    for t in tris {
        indices.extend_from_slice(&[base + t[0], base + t[1], base + t[2]]);
    }
}

#[allow(clippy::too_many_arguments)]
fn push_plane_quad(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    origin: Vec3,
    u_axis: Vec3,
    v_axis: Vec3,
    inner: f32,
    outer: f32,
    color: [f32; 4],
    axis_id: f32,
) {
    let base = verts.len() as u32;
    let p0 = origin + u_axis * inner + v_axis * inner;
    let p1 = origin + u_axis * outer + v_axis * inner;
    let p2 = origin + u_axis * outer + v_axis * outer;
    let p3 = origin + u_axis * inner + v_axis * outer;
    for p in [p0, p1, p2, p3] {
        verts.push(GizmoVertex {
            position: p.to_array(),
            color,
            axis_id,
        });
    }
    indices.extend_from_slice(&[
        base,
        base + 1,
        base + 2,
        base,
        base + 2,
        base + 3,
        base,
        base + 2,
        base + 1,
        base,
        base + 3,
        base + 2,
    ]);
}

#[allow(clippy::too_many_arguments)]
fn push_torus_ring(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    origin: Vec3,
    normal: Vec3,
    t0: Vec3,
    t1: Vec3,
    major_r: f32,
    minor_r: f32,
    major_segs: u32,
    minor_segs: u32,
    color: [f32; 4],
    axis_id: f32,
) {
    let base = verts.len() as u32;
    for i in 0..major_segs {
        let phi = (i as f32 / major_segs as f32) * TAU;
        let radial_dir = t0 * phi.cos() + t1 * phi.sin();
        let ring_center = origin + radial_dir * major_r;
        for j in 0..minor_segs {
            let theta = (j as f32 / minor_segs as f32) * TAU;
            let offset = radial_dir * (minor_r * theta.cos()) + normal * (minor_r * theta.sin());
            verts.push(GizmoVertex {
                position: (ring_center + offset).to_array(),
                color,
                axis_id,
            });
        }
    }
    for i in 0..major_segs {
        let next_i = (i + 1) % major_segs;
        for j in 0..minor_segs {
            let next_j = (j + 1) % minor_segs;
            let a = base + i * minor_segs + j;
            let b = base + next_i * minor_segs + j;
            let c = base + next_i * minor_segs + next_j;
            let d = base + i * minor_segs + next_j;
            indices.extend_from_slice(&[a, b, c, a, c, d]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn push_sphere(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    radius: f32,
    rings: u32,
    sectors: u32,
    color: [f32; 4],
    axis_id: f32,
) {
    let base = verts.len() as u32;
    let pi = std::f32::consts::PI;
    for r in 0..=rings {
        let v = r as f32 / rings as f32;
        let phi = v * pi;
        let sin_p = phi.sin();
        let cos_p = phi.cos();
        for s_idx in 0..sectors {
            let u = s_idx as f32 / sectors as f32;
            let theta = u * TAU;
            let dir = Vec3::new(sin_p * theta.cos(), cos_p, sin_p * theta.sin());
            verts.push(GizmoVertex {
                position: (center + dir * radius).to_array(),
                color,
                axis_id,
            });
        }
    }
    for r in 0..rings {
        for s_idx in 0..sectors {
            let next_s = (s_idx + 1) % sectors;
            let a = base + r * sectors + s_idx;
            let b = base + r * sectors + next_s;
            let c = base + (r + 1) * sectors + next_s;
            let d = base + (r + 1) * sectors + s_idx;
            indices.extend_from_slice(&[a, b, d, b, c, d]);
        }
    }
}

pub fn build_translate_gizmo_oriented(
    origin: [f32; 3],
    rotation_deg: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let rot = euler_deg_to_quat_yxz(rotation_deg);
    let mut verts = Vec::with_capacity(640);
    let mut indices = Vec::with_capacity(1792);

    push_sphere(
        &mut verts,
        &mut indices,
        orig,
        0.058 * s,
        6,
        10,
        [0.14, 0.16, 0.22, 1.0],
        3.0,
    );
    for axis_id in 1..=3 {
        let (axis, t0, t1) = axis_basis(axis_id, rot);
        let color = axis_color(axis_id, active_axis);
        let shader_axis = axis_shader_id(axis_id);
        for sign in [1.0_f32, -1.0_f32] {
            let dir = axis * sign;
            let (bt0, bt1) = if sign > 0.0 { (t0, t1) } else { (t1, t0) };
            push_cylinder(
                &mut verts,
                &mut indices,
                orig,
                dir,
                bt0,
                bt1,
                0.072 * s,
                0.86 * s,
                0.032 * s,
                10,
                color,
                shader_axis,
            );
            push_cone(
                &mut verts,
                &mut indices,
                orig,
                dir,
                bt0,
                bt1,
                0.86 * s,
                1.12 * s,
                0.084 * s,
                12,
                color,
                shader_axis,
            );
        }
    }

    let ax = rot * Vec3::X;
    let ay = rot * Vec3::Y;
    let az = rot * Vec3::Z;
    let plane_inner = 0.26 * s;
    let plane_outer = 0.54 * s;
    let planes = [
        (GIZMO_AXIS_XY, ax, ay),
        (GIZMO_AXIS_XZ, ax, az),
        (GIZMO_AXIS_YZ, ay, az),
    ];
    for (plane_axis_id, u_axis, v_axis) in planes {
        push_plane_quad(
            &mut verts,
            &mut indices,
            orig,
            u_axis,
            v_axis,
            plane_inner,
            plane_outer,
            plane_color(plane_axis_id, active_axis),
            axis_shader_id(plane_axis_id),
        );
    }

    (verts, indices)
}

pub fn build_translate_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    build_translate_gizmo_oriented(origin, [0.0, 0.0, 0.0], scale, active_axis)
}

pub fn build_rotate_gizmo_oriented(
    origin: [f32; 3],
    rotation_deg: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let rot = euler_deg_to_quat_yxz(rotation_deg);
    let mut verts = Vec::with_capacity(2048);
    let mut indices = Vec::with_capacity(10240);

    for axis_id in 1..=3 {
        let (normal, t0, t1) = axis_basis(axis_id, rot);
        let color = axis_color(axis_id, active_axis);
        let shader_axis = axis_shader_id(axis_id);
        push_torus_ring(
            &mut verts,
            &mut indices,
            orig,
            normal,
            t0,
            t1,
            0.90 * s,
            0.030 * s,
            48,
            8,
            color,
            shader_axis,
        );
        for sign in [1.0_f32, -1.0_f32] {
            push_sphere(
                &mut verts,
                &mut indices,
                orig + normal * (sign * 1.08 * s),
                0.072 * s,
                7,
                12,
                color,
                shader_axis,
            );
        }
    }

    (verts, indices)
}

pub fn build_rotate_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    build_rotate_gizmo_oriented(origin, [0.0, 0.0, 0.0], scale, active_axis)
}

pub fn build_scale_gizmo_oriented(
    origin: [f32; 3],
    rotation_deg: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let rot = euler_deg_to_quat_yxz(rotation_deg);
    let mut verts = Vec::with_capacity(560);
    let mut indices = Vec::with_capacity(1640);

    let center_color = if active_axis == GIZMO_AXIS_ALL {
        COLOR_ACTIVE
    } else {
        COLOR_CENTER
    };
    push_oriented_cube(
        &mut verts,
        &mut indices,
        orig,
        rot,
        0.068 * s,
        center_color,
        3.0,
    );
    for axis_id in 1..=3 {
        let (axis, t0, t1) = axis_basis(axis_id, rot);
        let color = axis_color(axis_id, active_axis);
        let shader_axis = axis_shader_id(axis_id);
        for sign in [1.0_f32, -1.0_f32] {
            let dir = axis * sign;
            let (bt0, bt1) = if sign > 0.0 { (t0, t1) } else { (t1, t0) };
            push_cylinder(
                &mut verts,
                &mut indices,
                orig,
                dir,
                bt0,
                bt1,
                0.078 * s,
                0.88 * s,
                0.032 * s,
                10,
                color,
                shader_axis,
            );
            push_oriented_cube(
                &mut verts,
                &mut indices,
                orig + dir * (0.98 * s),
                rot,
                0.072 * s,
                color,
                shader_axis,
            );
        }
    }

    (verts, indices)
}

pub fn build_scale_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    build_scale_gizmo_oriented(origin, [0.0, 0.0, 0.0], scale, active_axis)
}

#[cfg(test)]
mod tests {
    use super::{
        COLOR_ACTIVE, COLOR_PLANE_ACTIVE, COLOR_PLANE_XY, COLOR_PLANE_XZ, COLOR_PLANE_YZ,
        GIZMO_AXIS_ALL, GIZMO_AXIS_NONE, GIZMO_AXIS_XY, GIZMO_AXIS_XZ, GIZMO_AXIS_YZ, GIZMO_WGSL,
        GizmoPushConstants, GizmoVertex, build_rotate_gizmo, build_rotate_gizmo_oriented,
        build_scale_gizmo,
        build_scale_gizmo_oriented, build_translate_gizmo, build_translate_gizmo_oriented,
    };
    use crate::compile_wgsl;

    #[test]
    fn naga_compiles_gizmo_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(GIZMO_WGSL, "vs_gizmo", "fs_gizmo").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
        assert_eq!(std::mem::size_of::<GizmoVertex>(), 32);
        assert_eq!(std::mem::size_of::<GizmoPushConstants>(), 16);
    }

    #[test]
    fn procedural_gizmo_builders_produce_valid_triangle_meshes() {
        let builders = [
            build_translate_gizmo([1.0, 2.0, 3.0], 1.2, 1),
            build_rotate_gizmo([0.0, 1.0, 0.0], 1.0, 2),
            build_scale_gizmo([-1.0, 0.5, 2.0], 0.8, 3),
        ];

        for (verts, indices) in builders {
            assert!(!verts.is_empty());
            assert!(!indices.is_empty());
            assert_eq!(indices.len() % 3, 0);
            let max_idx = indices.iter().copied().max().unwrap() as usize;
            assert!(max_idx < verts.len());
            assert!(verts.iter().any(|v| v.color == COLOR_ACTIVE));
        }

        let (t_verts, t_idx) =
            build_translate_gizmo_oriented([0.0, 0.0, 0.0], [0.0, 45.0, 0.0], 1.0, 1);
        assert!(!t_idx.is_empty());
        assert!(t_verts.iter().any(|v| v.position[0] > 0.5));
        assert!(t_verts.iter().any(|v| v.position[0] < -0.5));

        let (s_verts, _) =
            build_scale_gizmo_oriented([0.0, 0.0, 0.0], [0.0, 30.0, 0.0], 1.0, GIZMO_AXIS_ALL);
        assert!(s_verts.iter().any(|v| v.color == COLOR_ACTIVE));

        let (r_verts, r_idx) =
            build_rotate_gizmo_oriented([0.0, 0.0, 0.0], [15.0, 45.0, 0.0], 1.0, 2);
        assert!(!r_verts.is_empty());
        assert!(!r_idx.is_empty());
        assert!(r_verts.iter().any(|v| (v.axis_id - 0.0).abs() < 1e-6));
        assert!(r_verts.iter().any(|v| (v.axis_id - 1.0).abs() < 1e-6));
        assert!(r_verts.iter().any(|v| (v.axis_id - 2.0).abs() < 1e-6));
    }

    #[test]
    fn translate_gizmo_includes_all_three_plane_quads_and_highlights_active_plane() {
        let (verts, indices) = build_translate_gizmo([0.0, 0.0, 0.0], 1.0, GIZMO_AXIS_NONE);
        assert_eq!(indices.len() % 3, 0);
        let xy_verts: Vec<&GizmoVertex> = verts
            .iter()
            .filter(|v| v.color == COLOR_PLANE_XY)
            .collect();
        let xz_verts: Vec<&GizmoVertex> = verts
            .iter()
            .filter(|v| v.color == COLOR_PLANE_XZ)
            .collect();
        let yz_verts: Vec<&GizmoVertex> = verts
            .iter()
            .filter(|v| v.color == COLOR_PLANE_YZ)
            .collect();
        assert_eq!(xy_verts.len(), 4);
        assert_eq!(xz_verts.len(), 4);
        assert_eq!(yz_verts.len(), 4);
        for v in &xy_verts {
            assert!(v.position[0] >= 0.259 && v.position[0] <= 0.541);
            assert!(v.position[1] >= 0.259 && v.position[1] <= 0.541);
            assert!(v.position[2].abs() < 1e-5);
        }
        for v in &xz_verts {
            assert!(v.position[0] >= 0.259 && v.position[0] <= 0.541);
            assert!(v.position[1].abs() < 1e-5);
            assert!(v.position[2] >= 0.259 && v.position[2] <= 0.541);
        }
        for v in &yz_verts {
            assert!(v.position[0].abs() < 1e-5);
            assert!(v.position[1] >= 0.259 && v.position[1] <= 0.541);
            assert!(v.position[2] >= 0.259 && v.position[2] <= 0.541);
        }

        for active_plane in [GIZMO_AXIS_XY, GIZMO_AXIS_XZ, GIZMO_AXIS_YZ] {
            let (p_verts, _) = build_translate_gizmo([0.0, 0.0, 0.0], 1.0, active_plane);
            let active_count = p_verts
                .iter()
                .filter(|v| v.color == COLOR_PLANE_ACTIVE)
                .count();
            assert_eq!(active_count, 4);
        }
    }

    #[test]
    fn gizmo_sphere_triangles_have_outward_ccw_winding() {
        let mut verts = Vec::new();
        let mut indices = Vec::new();
        let center = bbe_core::Vec3::new(1.0, 2.0, 3.0);
        super::push_sphere(&mut verts, &mut indices, center, 0.5, 6, 12, [1.0, 0.0, 0.0, 1.0], 1.0);
        assert!(!indices.is_empty());
        let mut outward = 0usize;
        let mut total = 0usize;
        for tri in indices.chunks_exact(3) {
            let p0 = bbe_core::Vec3::from_array(verts[tri[0] as usize].position);
            let p1 = bbe_core::Vec3::from_array(verts[tri[1] as usize].position);
            let p2 = bbe_core::Vec3::from_array(verts[tri[2] as usize].position);
            let n = (p1 - p0).cross(p2 - p0);
            if n.length_squared() < 1e-10 {
                continue;
            }
            let centroid = (p0 + p1 + p2) / 3.0;
            if n.dot(centroid - center) > 0.0 {
                outward += 1;
            }
            total += 1;
        }
        assert!(total > 0);
        assert_eq!(outward, total);
    }
}
