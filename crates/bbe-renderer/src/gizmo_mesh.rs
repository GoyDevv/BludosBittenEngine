use bbe_core::Vec3;
use std::f32::consts::TAU;

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct GizmoVertex {
    pub position: [f32; 3],
    pub color: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct GizmoUniform {
    pub view_proj: [[f32; 4]; 4],
}

pub const GIZMO_WGSL: &str = r#"
struct GizmoUniform {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> gizmo: GizmoUniform;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec3<f32>,
};

@vertex
fn vs_gizmo(
    @location(0) pos: vec3<f32>,
    @location(1) color: vec3<f32>,
) -> VsOut {
    var out: VsOut;
    out.clip_pos = gizmo.view_proj * vec4<f32>(pos, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_gizmo(in: VsOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color, 1.0);
}
"#;

const COLOR_X: [f32; 3] = [1.0, 0.25, 0.25];
const COLOR_Y: [f32; 3] = [0.25, 0.95, 0.30];
const COLOR_Z: [f32; 3] = [0.25, 0.55, 1.0];
const COLOR_ACTIVE: [f32; 3] = [1.0, 0.90, 0.20];
const COLOR_CENTER: [f32; 3] = [0.92, 0.92, 0.95];

fn axis_color(axis_id: u32, active_axis: u32) -> [f32; 3] {
    if active_axis == axis_id {
        return COLOR_ACTIVE;
    }
    match axis_id {
        1 => COLOR_X,
        2 => COLOR_Y,
        _ => COLOR_Z,
    }
}

fn axis_basis(axis_id: u32) -> (Vec3, Vec3, Vec3) {
    match axis_id {
        1 => (Vec3::X, Vec3::Y, Vec3::Z),
        2 => (Vec3::Y, Vec3::Z, Vec3::X),
        _ => (Vec3::Z, Vec3::X, Vec3::Y),
    }
}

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
    color: [f32; 3],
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
        });
        verts.push(GizmoVertex {
            position: p1.to_array(),
            color,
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
    color: [f32; 3],
) {
    let tip_idx = verts.len() as u32;
    verts.push(GizmoVertex {
        position: (origin + axis * tip_dist).to_array(),
        color,
    });
    let center_idx = verts.len() as u32;
    verts.push(GizmoVertex {
        position: (origin + axis * base_dist).to_array(),
        color,
    });
    let ring_base = verts.len() as u32;
    for i in 0..segments {
        let angle = (i as f32 / segments as f32) * TAU;
        let radial = (t0 * angle.cos() + t1 * angle.sin()) * radius;
        let p = origin + axis * base_dist + radial;
        verts.push(GizmoVertex {
            position: p.to_array(),
            color,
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

fn push_cube(
    verts: &mut Vec<GizmoVertex>,
    indices: &mut Vec<u32>,
    center: Vec3,
    half: f32,
    color: [f32; 3],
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
            position: (center + c).to_array(),
            color,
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
    color: [f32; 3],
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

pub fn build_translate_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let mut verts = Vec::with_capacity(256);
    let mut indices = Vec::with_capacity(768);

    push_cube(&mut verts, &mut indices, orig, 0.045 * s, COLOR_CENTER);
    for axis_id in 1..=3 {
        let (axis, t0, t1) = axis_basis(axis_id);
        let color = axis_color(axis_id, active_axis);
        push_cylinder(
            &mut verts,
            &mut indices,
            orig,
            axis,
            t0,
            t1,
            0.0,
            0.76 * s,
            0.024 * s,
            10,
            color,
        );
        push_cone(
            &mut verts,
            &mut indices,
            orig,
            axis,
            t0,
            t1,
            0.76 * s,
            1.0 * s,
            0.075 * s,
            12,
            color,
        );
    }

    (verts, indices)
}

pub fn build_rotate_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let mut verts = Vec::with_capacity(1024);
    let mut indices = Vec::with_capacity(6144);

    for axis_id in 1..=3 {
        let (normal, t0, t1) = axis_basis(axis_id);
        let color = axis_color(axis_id, active_axis);
        push_torus_ring(
            &mut verts,
            &mut indices,
            orig,
            normal,
            t0,
            t1,
            0.85 * s,
            0.026 * s,
            36,
            8,
            color,
        );
    }

    (verts, indices)
}

pub fn build_scale_gizmo(
    origin: [f32; 3],
    scale: f32,
    active_axis: u32,
) -> (Vec<GizmoVertex>, Vec<u32>) {
    let s = scale.max(1e-3);
    let orig = Vec3::from_array(origin);
    let mut verts = Vec::with_capacity(256);
    let mut indices = Vec::with_capacity(768);

    push_cube(&mut verts, &mut indices, orig, 0.045 * s, COLOR_CENTER);
    for axis_id in 1..=3 {
        let (axis, t0, t1) = axis_basis(axis_id);
        let color = axis_color(axis_id, active_axis);
        push_cylinder(
            &mut verts,
            &mut indices,
            orig,
            axis,
            t0,
            t1,
            0.0,
            0.84 * s,
            0.024 * s,
            10,
            color,
        );
        push_cube(&mut verts, &mut indices, orig + axis * (0.91 * s), 0.068 * s, color);
    }

    (verts, indices)
}

#[cfg(test)]
mod tests {
    use super::{
        COLOR_ACTIVE, GIZMO_WGSL, build_rotate_gizmo, build_scale_gizmo, build_translate_gizmo,
    };
    use crate::compile_wgsl;

    #[test]
    fn naga_compiles_gizmo_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(GIZMO_WGSL, "vs_gizmo", "fs_gizmo").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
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
    }
}
