use crate::model::WaterVolume3DProps;
use bbe_renderer::CpuMesh;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum WaterPreset {
    Tropical,
    Ocean,
    Pool,
    Swamp,
    Arctic,
}

impl WaterPreset {
    pub fn all() -> [Self; 5] {
        [
            Self::Tropical,
            Self::Ocean,
            Self::Pool,
            Self::Swamp,
            Self::Arctic,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Tropical => "Tropical",
            Self::Ocean => "Ocean",
            Self::Pool => "Pool",
            Self::Swamp => "Swamp",
            Self::Arctic => "Arctic",
        }
    }

    pub fn apply(self, props: &mut WaterVolume3DProps) {
        match self {
            Self::Tropical => {
                props.shallow_color = [0.14, 0.72, 0.78];
                props.deep_color = [0.02, 0.20, 0.36];
                props.clarity = 0.72;
                props.wave_height = 0.14;
                props.wave_speed = 1.1;
            }
            Self::Ocean => {
                props.shallow_color = [0.08, 0.38, 0.52];
                props.deep_color = [0.01, 0.08, 0.20];
                props.clarity = 0.42;
                props.wave_height = 0.36;
                props.wave_speed = 1.45;
            }
            Self::Pool => {
                props.shallow_color = [0.22, 0.80, 0.94];
                props.deep_color = [0.06, 0.46, 0.72];
                props.clarity = 0.86;
                props.wave_height = 0.04;
                props.wave_speed = 0.75;
            }
            Self::Swamp => {
                props.shallow_color = [0.22, 0.34, 0.18];
                props.deep_color = [0.07, 0.13, 0.06];
                props.clarity = 0.18;
                props.wave_height = 0.03;
                props.wave_speed = 0.45;
            }
            Self::Arctic => {
                props.shallow_color = [0.45, 0.74, 0.84];
                props.deep_color = [0.05, 0.16, 0.26];
                props.clarity = 0.58;
                props.wave_height = 0.20;
                props.wave_speed = 0.9;
            }
        }
    }
}

pub fn water_props_hash(props: &WaterVolume3DProps) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mix = |h: &mut u64, v: f32| {
        let bits = if v.is_finite() {
            (v * 1000.0).round() as i64 as u64
        } else {
            0
        };
        *h ^= bits;
        *h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    for v in props.size {
        mix(&mut h, v);
    }
    for v in props.shallow_color {
        mix(&mut h, v);
    }
    for v in props.deep_color {
        mix(&mut h, v);
    }
    mix(&mut h, props.clarity);
    h
}

pub fn water_mesh_key(node_id: u32, props: &WaterVolume3DProps) -> String {
    let h = water_props_hash(props);
    format!("procedural://water/{node_id}#{h:016x}")
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
    ]
}

pub fn build_water_cpu_mesh(props: &WaterVolume3DProps) -> (CpuMesh, [f32; 3], [f32; 3]) {
    let sx = props.size[0].abs().max(0.5);
    let sy = props.size[1].abs().max(0.1);
    let sz = props.size[2].abs().max(0.5);
    let hx = sx * 0.5;
    let hy = sy * 0.5;
    let hz = sz * 0.5;

    let grid = 33usize;
    let inv = 1.0 / (grid - 1) as f32;
    let top_verts = grid * grid;
    let side_verts = 4 * 4;
    let mut positions = Vec::with_capacity(top_verts + side_verts);
    let mut normals = Vec::with_capacity(top_verts + side_verts);
    let mut uvs = Vec::with_capacity(top_verts + side_verts);
    let mut colors = Vec::with_capacity(top_verts + side_verts);
    let mut indices = Vec::with_capacity((grid - 1) * (grid - 1) * 6 + 24);

    for rz in 0..grid {
        let v = rz as f32 * inv;
        let wz = (v - 0.5) * sz;
        for rx in 0..grid {
            let u = rx as f32 * inv;
            let wx = (u - 0.5) * sx;
            let edge_dist = u.min(1.0 - u).min(v.min(1.0 - v));
            let depth_t = (edge_dist / 0.22).clamp(0.0, 1.0);
            let col = lerp3(props.shallow_color, props.deep_color, depth_t);
            positions.push([wx, hy, wz]);
            normals.push([0.0, 1.0, 0.0]);
            uvs.push([u * (sx * 0.25).max(1.0), v * (sz * 0.25).max(1.0)]);
            colors.push(col);
        }
    }

    for rz in 0..(grid - 1) {
        for rx in 0..(grid - 1) {
            let i00 = (rz * grid + rx) as u32;
            let i10 = (rz * grid + rx + 1) as u32;
            let i01 = ((rz + 1) * grid + rx) as u32;
            let i11 = ((rz + 1) * grid + rx + 1) as u32;
            indices.push(i00);
            indices.push(i01);
            indices.push(i10);
            indices.push(i10);
            indices.push(i01);
            indices.push(i11);
        }
    }

    let side_top_col = lerp3(props.shallow_color, props.deep_color, 0.35);
    let side_bot_col = props.deep_color;
    let sides: [([f32; 3], [f32; 3], [f32; 3], [f32; 3], [f32; 3]); 4] = [
        ([-hx, hy, hz], [hx, hy, hz], [hx, -hy, hz], [-hx, -hy, hz], [0.0, 0.0, 1.0]),
        ([hx, hy, -hz], [-hx, hy, -hz], [-hx, -hy, -hz], [hx, -hy, -hz], [0.0, 0.0, -1.0]),
        ([hx, hy, hz], [hx, hy, -hz], [hx, -hy, -hz], [hx, -hy, hz], [1.0, 0.0, 0.0]),
        ([-hx, hy, -hz], [-hx, hy, hz], [-hx, -hy, hz], [-hx, -hy, -hz], [-1.0, 0.0, 0.0]),
    ];
    for (p0, p1, p2, p3, n) in sides {
        let base = positions.len() as u32;
        positions.extend_from_slice(&[p0, p1, p2, p3]);
        normals.extend_from_slice(&[n, n, n, n]);
        uvs.extend_from_slice(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]);
        colors.extend_from_slice(&[side_top_col, side_top_col, side_bot_col, side_bot_col]);
        indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    let wave_pad = props.wave_height.abs().min(3.0);
    let bmin = [-hx, -hy, -hz];
    let bmax = [hx, hy + wave_pad, hz];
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
    fn water_mesh_and_presets_build_valid_volume() {
        let mut props = WaterVolume3DProps::default();
        WaterPreset::Ocean.apply(&mut props);
        let h1 = water_props_hash(&props);
        let (mesh, bmin, bmax) = build_water_cpu_mesh(&props);
        assert_eq!(mesh.positions.len(), 33 * 33 + 16);
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        assert_eq!(mesh.colors.len(), mesh.positions.len());
        assert_eq!(mesh.indices.len(), 32 * 32 * 6 + 24);
        assert!(bmax[1] > bmin[1]);

        WaterPreset::Tropical.apply(&mut props);
        assert_ne!(h1, water_props_hash(&props));
    }
}
