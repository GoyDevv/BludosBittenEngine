use crate::model::{Spline3DProps, SplineProfile};
use glam::Vec3;
use bbe_renderer::CpuMesh;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SplinePreset {
    SCurve,
    CircleLoop,
    RampBridge,
    Spiral,
    TrackOval,
}

impl SplinePreset {
    pub fn all() -> [Self; 5] {
        [
            Self::SCurve,
            Self::CircleLoop,
            Self::RampBridge,
            Self::Spiral,
            Self::TrackOval,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::SCurve => "S-Curve",
            Self::CircleLoop => "Loop",
            Self::RampBridge => "Bridge",
            Self::Spiral => "Spiral",
            Self::TrackOval => "Oval",
        }
    }

    pub fn apply(self, props: &mut Spline3DProps) {
        match self {
            Self::SCurve => {
                props.closed = false;
                props.points = vec![
                    [-8.0, 0.0, -4.0],
                    [-3.0, 0.0, 4.0],
                    [3.0, 0.0, -4.0],
                    [8.0, 0.0, 4.0],
                ];
            }
            Self::CircleLoop => {
                props.closed = true;
                let n = 8usize;
                let r = 7.0_f32;
                props.points = (0..n)
                    .map(|i| {
                        let a = (i as f32 / n as f32) * std::f32::consts::TAU;
                        [a.cos() * r, 0.0, a.sin() * r]
                    })
                    .collect();
            }
            Self::RampBridge => {
                props.closed = false;
                props.points = vec![
                    [-10.0, 0.0, 0.0],
                    [-4.0, 2.2, 0.0],
                    [0.0, 3.2, 0.0],
                    [4.0, 2.2, 0.0],
                    [10.0, 0.0, 0.0],
                ];
            }
            Self::Spiral => {
                props.closed = false;
                let n = 10usize;
                props.points = (0..n)
                    .map(|i| {
                        let t = i as f32 / (n - 1) as f32;
                        let a = t * std::f32::consts::TAU * 1.5;
                        let r = 5.5 - t * 2.0;
                        [a.cos() * r, t * 7.0, a.sin() * r]
                    })
                    .collect();
            }
            Self::TrackOval => {
                props.closed = true;
                props.points = vec![
                    [-8.0, 0.0, -5.0],
                    [0.0, 0.0, -6.0],
                    [8.0, 0.0, -5.0],
                    [11.0, 0.0, 0.0],
                    [8.0, 0.0, 5.0],
                    [0.0, 0.0, 6.0],
                    [-8.0, 0.0, 5.0],
                    [-11.0, 0.0, 0.0],
                ];
            }
        }
    }
}

pub fn spline_props_hash(props: &Spline3DProps) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix_u64 = |h: &mut u64, v: u64| {
        *h ^= v;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let mix_f32 = |h: &mut u64, v: f32| {
        let bits = if v.is_finite() {
            (v * 1000.0).round() as i64 as u64
        } else {
            0
        };
        mix_u64(h, bits);
    };
    mix_u64(&mut h, u64::from(props.closed));
    mix_f32(&mut h, props.tension);
    mix_u64(&mut h, u64::from(props.subdivisions));
    mix_u64(&mut h, props.profile as u64);
    mix_f32(&mut h, props.width);
    mix_f32(&mut h, props.thickness);
    for c in props.color {
        mix_f32(&mut h, c);
    }
    mix_u64(&mut h, props.points.len() as u64);
    for p in &props.points {
        mix_f32(&mut h, p[0]);
        mix_f32(&mut h, p[1]);
        mix_f32(&mut h, p[2]);
    }
    h
}

pub fn spline_mesh_key(node_id: u32, props: &Spline3DProps) -> String {
    let h = spline_props_hash(props);
    format!("procedural://spline/{node_id}#{h:016x}")
}

fn catmull_rom_point(p0: Vec3, p1: Vec3, p2: Vec3, p3: Vec3, t: f32, tension: f32) -> Vec3 {
    let s = (1.0 - tension.clamp(0.0, 1.0)) * 0.5;
    let t2 = t * t;
    let t3 = t2 * t;
    let m1 = (p2 - p0) * s;
    let m2 = (p3 - p1) * s;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    p1 * h00 + m1 * h10 + p2 * h01 + m2 * h11
}

pub fn sample_spline_points(props: &Spline3DProps) -> Vec<Vec3> {
    let n = props.points.len();
    if n < 2 {
        return props.points.iter().map(|&p| Vec3::from_array(p)).collect();
    }
    let pts: Vec<Vec3> = props.points.iter().map(|&p| Vec3::from_array(p)).collect();
    let seg_steps = props.subdivisions.clamp(2, 48) as usize;
    let seg_count = if props.closed { n } else { n - 1 };
    let mut out = Vec::with_capacity(seg_count * seg_steps + 1);

    for seg in 0..seg_count {
        let (p0, p1, p2, p3) = if props.closed {
            (
                pts[(seg + n - 1) % n],
                pts[seg % n],
                pts[(seg + 1) % n],
                pts[(seg + 2) % n],
            )
        } else {
            (
                pts[seg.saturating_sub(1)],
                pts[seg],
                pts[(seg + 1).min(n - 1)],
                pts[(seg + 2).min(n - 1)],
            )
        };
        for step in 0..seg_steps {
            let t = step as f32 / seg_steps as f32;
            out.push(catmull_rom_point(p0, p1, p2, p3, t, props.tension));
        }
    }
    if props.closed {
        if let Some(&first) = out.first() {
            out.push(first);
        }
    } else if let Some(&last) = pts.last() {
        out.push(last);
    }
    out
}

pub fn spline_arc_length(props: &Spline3DProps) -> f32 {
    let samples = sample_spline_points(props);
    samples
        .windows(2)
        .map(|w| w[0].distance(w[1]))
        .sum::<f32>()
}

struct ProfilePoint {
    x: f32,
    y: f32,
    nx: f32,
    ny: f32,
    u: f32,
    tint: f32,
}

fn build_profile(profile: SplineProfile, width: f32, thickness: f32) -> Vec<ProfilePoint> {
    let hw = (width.abs().max(0.05)) * 0.5;
    let ht = (thickness.abs().max(0.02)) * 0.5;
    match profile {
        SplineProfile::Ribbon => vec![
            ProfilePoint { x: -hw, y: 0.0, nx: 0.0, ny: 1.0, u: 0.0, tint: 0.92 },
            ProfilePoint { x: 0.0, y: 0.0, nx: 0.0, ny: 1.0, u: 0.5, tint: 1.05 },
            ProfilePoint { x: hw, y: 0.0, nx: 0.0, ny: 1.0, u: 1.0, tint: 0.92 },
        ],
        SplineProfile::Road => {
            let curb = (hw * 0.14).clamp(0.06, 0.35);
            let curb_h = ht * 0.65;
            vec![
                ProfilePoint { x: -hw, y: -ht, nx: 0.0, ny: -1.0, u: 0.0, tint: 0.55 },
                ProfilePoint { x: -hw, y: ht + curb_h, nx: -1.0, ny: 0.2, u: 0.05, tint: 0.82 },
                ProfilePoint { x: -hw + curb, y: ht + curb_h, nx: 0.0, ny: 1.0, u: 0.12, tint: 0.95 },
                ProfilePoint { x: -hw + curb, y: ht, nx: 0.3, ny: 0.95, u: 0.18, tint: 0.78 },
                ProfilePoint { x: 0.0, y: ht, nx: 0.0, ny: 1.0, u: 0.5, tint: 1.08 },
                ProfilePoint { x: hw - curb, y: ht, nx: -0.3, ny: 0.95, u: 0.82, tint: 0.78 },
                ProfilePoint { x: hw - curb, y: ht + curb_h, nx: 0.0, ny: 1.0, u: 0.88, tint: 0.95 },
                ProfilePoint { x: hw, y: ht + curb_h, nx: 1.0, ny: 0.2, u: 0.95, tint: 0.82 },
                ProfilePoint { x: hw, y: -ht, nx: 0.0, ny: -1.0, u: 1.0, tint: 0.55 },
                ProfilePoint { x: -hw, y: -ht, nx: 0.0, ny: -1.0, u: 0.0, tint: 0.55 },
            ]
        }
        SplineProfile::Tube => {
            let sides = 10usize;
            let r = hw.max(0.05);
            (0..=sides)
                .map(|i| {
                    let frac = i as f32 / sides as f32;
                    let a = frac * std::f32::consts::TAU;
                    let ca = a.cos();
                    let sa = a.sin();
                    ProfilePoint {
                        x: ca * r,
                        y: sa * r,
                        nx: ca,
                        ny: sa,
                        u: frac,
                        tint: 0.85 + 0.15 * sa.max(0.0),
                    }
                })
                .collect()
        }
        SplineProfile::Wall => {
            let wall_h = (thickness.abs().max(0.4)) * 2.5;
            let wall_hw = (width.abs().max(0.1)) * 0.25;
            vec![
                ProfilePoint { x: -wall_hw, y: 0.0, nx: -1.0, ny: 0.0, u: 0.0, tint: 0.75 },
                ProfilePoint { x: -wall_hw, y: wall_h, nx: -0.6, ny: 0.8, u: 0.3, tint: 1.0 },
                ProfilePoint { x: wall_hw, y: wall_h, nx: 0.6, ny: 0.8, u: 0.7, tint: 1.0 },
                ProfilePoint { x: wall_hw, y: 0.0, nx: 1.0, ny: 0.0, u: 1.0, tint: 0.75 },
                ProfilePoint { x: -wall_hw, y: 0.0, nx: 0.0, ny: -1.0, u: 0.0, tint: 0.6 },
            ]
        }
        SplineProfile::Rail => {
            let rh = ht.max(0.08);
            let rw = hw * 0.45;
            vec![
                ProfilePoint { x: -rw * 0.7, y: -rh, nx: -0.5, ny: -0.86, u: 0.0, tint: 0.7 },
                ProfilePoint { x: -rw, y: rh * 0.4, nx: -1.0, ny: 0.0, u: 0.25, tint: 0.9 },
                ProfilePoint { x: -rw * 0.5, y: rh, nx: -0.3, ny: 0.95, u: 0.4, tint: 1.1 },
                ProfilePoint { x: rw * 0.5, y: rh, nx: 0.3, ny: 0.95, u: 0.6, tint: 1.1 },
                ProfilePoint { x: rw, y: rh * 0.4, nx: 1.0, ny: 0.0, u: 0.75, tint: 0.9 },
                ProfilePoint { x: rw * 0.7, y: -rh, nx: 0.5, ny: -0.86, u: 1.0, tint: 0.7 },
                ProfilePoint { x: -rw * 0.7, y: -rh, nx: 0.0, ny: -1.0, u: 0.0, tint: 0.7 },
            ]
        }
    }
}

pub fn build_spline_cpu_mesh(props: &Spline3DProps) -> (CpuMesh, [f32; 3], [f32; 3]) {
    let samples = sample_spline_points(props);
    if samples.len() < 2 {
        return (CpuMesh::default(), [-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]);
    }
    let profile = build_profile(props.profile, props.width, props.thickness);
    let ring_len = profile.len();
    let sample_count = samples.len();

    let mut positions = Vec::with_capacity(sample_count * ring_len);
    let mut normals = Vec::with_capacity(sample_count * ring_len);
    let mut uvs = Vec::with_capacity(sample_count * ring_len);
    let mut colors = Vec::with_capacity(sample_count * ring_len);
    let mut indices = Vec::with_capacity((sample_count - 1) * (ring_len - 1) * 6);

    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    let mut arc_v = 0.0_f32;
    let mut prev_right = Vec3::X;

    for i in 0..sample_count {
        let p = samples[i];
        if i > 0 {
            arc_v += samples[i - 1].distance(p);
        }
        let tangent = if i == 0 {
            if props.closed && sample_count > 2 {
                samples[1] - samples[sample_count - 2]
            } else {
                samples[1] - samples[0]
            }
        } else if i == sample_count - 1 {
            if props.closed && sample_count > 2 {
                samples[1] - samples[sample_count - 2]
            } else {
                samples[i] - samples[i - 1]
            }
        } else {
            samples[i + 1] - samples[i - 1]
        };
        let fwd = tangent.normalize_or_zero();
        let fwd = if fwd.length_squared() > 1e-6 {
            fwd
        } else {
            Vec3::Z
        };

        let world_up = if fwd.y.abs() > 0.94 { Vec3::Z } else { Vec3::Y };
        let right = if i == 0 {
            let r0 = world_up.cross(fwd).normalize_or_zero();
            if r0.length_squared() > 1e-6 { r0 } else { Vec3::X }
        } else {
            let transported = (prev_right - fwd * prev_right.dot(fwd)).normalize_or_zero();
            if transported.length_squared() > 1e-6 {
                transported
            } else {
                let r_fb = world_up.cross(fwd).normalize_or_zero();
                if r_fb.length_squared() > 1e-6 { r_fb } else { prev_right }
            }
        };
        prev_right = right;
        let up = fwd.cross(right).normalize_or_zero();

        for pp in &profile {
            let wp = p + right * pp.x + up * pp.y;
            let wn = (right * pp.nx + up * pp.ny).normalize_or_zero();
            let wn = if wn.length_squared() > 1e-6 {
                wn
            } else {
                up
            };
            bmin[0] = bmin[0].min(wp.x);
            bmin[1] = bmin[1].min(wp.y);
            bmin[2] = bmin[2].min(wp.z);
            bmax[0] = bmax[0].max(wp.x);
            bmax[1] = bmax[1].max(wp.y);
            bmax[2] = bmax[2].max(wp.z);

            positions.push(wp.to_array());
            normals.push(wn.to_array());
            uvs.push([pp.u, arc_v * 0.25]);
            colors.push([
                (props.color[0] * pp.tint).clamp(0.0, 1.0),
                (props.color[1] * pp.tint).clamp(0.0, 1.0),
                (props.color[2] * pp.tint).clamp(0.0, 1.0),
            ]);
        }
    }

    let flip_winding = !matches!(props.profile, SplineProfile::Tube);
    for i in 0..(sample_count - 1) {
        let row0 = (i * ring_len) as u32;
        let row1 = ((i + 1) * ring_len) as u32;
        for j in 0..(ring_len - 1) {
            let a = row0 + j as u32;
            let b = row0 + (j + 1) as u32;
            let c = row1 + j as u32;
            let d = row1 + (j + 1) as u32;
            if flip_winding {
                indices.push(a);
                indices.push(c);
                indices.push(b);
                indices.push(b);
                indices.push(c);
                indices.push(d);
            } else {
                indices.push(a);
                indices.push(b);
                indices.push(c);
                indices.push(b);
                indices.push(d);
                indices.push(c);
            }
        }
    }

    if !bmin[0].is_finite() {
        bmin = [-0.5, -0.5, -0.5];
        bmax = [0.5, 0.5, 0.5];
    }
    let mesh = CpuMesh {
        positions,
        normals,
        uvs,
        colors,
        indices,
        ..CpuMesh::default()
    };
    (mesh, bmin, bmax)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spline_profiles_and_presets_generate_valid_meshes() {
        for preset in SplinePreset::all() {
            for profile in SplineProfile::all() {
                let mut props = Spline3DProps::default();
                preset.apply(&mut props);
                props.profile = profile;
                let (mesh, bmin, bmax) = build_spline_cpu_mesh(&props);
                assert!(!mesh.positions.is_empty());
                assert_eq!(mesh.positions.len(), mesh.normals.len());
                assert_eq!(mesh.positions.len(), mesh.uvs.len());
                assert_eq!(mesh.positions.len(), mesh.colors.len());
                assert!(!mesh.indices.is_empty());
                assert!(bmax[0] >= bmin[0] && bmax[1] >= bmin[1] && bmax[2] >= bmin[2]);
                assert!(spline_arc_length(&props) > 1.0);
            }
        }
    }

    #[test]
    fn spline_profiles_align_triangle_winding_with_vertex_normals() {
        for profile in [
            SplineProfile::Ribbon,
            SplineProfile::Road,
            SplineProfile::Tube,
            SplineProfile::Wall,
            SplineProfile::Rail,
        ] {
            let mut props = Spline3DProps::default();
            props.profile = profile;
            props.width = 1.0;
            props.points = vec![
                [0.0, 0.0, 0.0],
                [0.0, 0.0, 5.0],
                [3.0, 1.0, 10.0],
                [6.0, 0.0, 15.0],
            ];
            let (mesh, _, _) = build_spline_cpu_mesh(&props);
            assert!(!mesh.indices.is_empty());
            let mut aligned = 0usize;
            let mut total = 0usize;
            for tri in mesh.indices.chunks_exact(3) {
                let i0 = tri[0] as usize;
                let i1 = tri[1] as usize;
                let i2 = tri[2] as usize;
                let p0 = Vec3::from_array(mesh.positions[i0]);
                let p1 = Vec3::from_array(mesh.positions[i1]);
                let p2 = Vec3::from_array(mesh.positions[i2]);
                let geo_n = (p1 - p0).cross(p2 - p0);
                if geo_n.length_squared() < 1e-10 {
                    continue;
                }
                let avg_vn = Vec3::from_array(mesh.normals[i0])
                    + Vec3::from_array(mesh.normals[i1])
                    + Vec3::from_array(mesh.normals[i2]);
                if geo_n.dot(avg_vn) > 0.0 {
                    aligned += 1;
                }
                total += 1;
            }
            assert!(total > 0);
            assert_eq!(aligned, total, "profile {profile:?} had inverted triangles");
        }
    }
}
