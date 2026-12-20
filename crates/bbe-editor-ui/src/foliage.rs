use crate::model::{FoliageStyle, NodeKind, SceneDocument, Terrain3DProps, TerrainFoliageProps};
use bbe_renderer::CpuMesh;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

pub const FOLIAGE_OBJECT_ID_BIT: u64 = 0x4000_0000_0000_0000;

pub fn foliage_object_id(terrain_node_id: u32) -> u64 {
    (terrain_node_id as u64) | FOLIAGE_OBJECT_ID_BIT
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum FoliagePreset {
    LushMeadow,
    TallSavanna,
    ForestFloor,
    AlpineShrubs,
}

impl FoliagePreset {
    pub const ALL: [Self; 4] = [
        Self::LushMeadow,
        Self::TallSavanna,
        Self::ForestFloor,
        Self::AlpineShrubs,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::LushMeadow => "Meadow",
            Self::TallSavanna => "Savanna",
            Self::ForestFloor => "Forest",
            Self::AlpineShrubs => "Alpine",
        }
    }

    pub fn apply(self, f: &mut TerrainFoliageProps) {
        f.enabled = true;
        match self {
            Self::LushMeadow => {
                f.style = FoliageStyle::MeadowWildflowers;
                f.density = 900;
                f.scale = 0.85;
                f.scale_jitter = 0.45;
                f.max_slope_deg = 32.0;
                f.min_height = 0.14;
                f.max_height = 0.72;
                f.wind_sway = 0.65;
                f.subsurface = 0.58;
                f.color_tint = [0.34, 0.64, 0.24];
            }
            Self::TallSavanna => {
                f.style = FoliageStyle::GrassTufts;
                f.density = 1200;
                f.scale = 1.25;
                f.scale_jitter = 0.5;
                f.max_slope_deg = 28.0;
                f.min_height = 0.08;
                f.max_height = 0.65;
                f.wind_sway = 0.95;
                f.subsurface = 0.62;
                f.color_tint = [0.68, 0.62, 0.24];
            }
            Self::ForestFloor => {
                f.style = FoliageStyle::FernClusters;
                f.density = 700;
                f.scale = 1.15;
                f.scale_jitter = 0.4;
                f.max_slope_deg = 38.0;
                f.min_height = 0.12;
                f.max_height = 0.78;
                f.wind_sway = 0.48;
                f.subsurface = 0.68;
                f.color_tint = [0.22, 0.52, 0.22];
            }
            Self::AlpineShrubs => {
                f.style = FoliageStyle::ShrubBushes;
                f.density = 420;
                f.scale = 1.35;
                f.scale_jitter = 0.55;
                f.max_slope_deg = 40.0;
                f.min_height = 0.22;
                f.max_height = 0.82;
                f.wind_sway = 0.35;
                f.subsurface = 0.42;
                f.color_tint = [0.26, 0.46, 0.28];
            }
        }
    }
}

pub fn scene_wind_multiplier(scene: &SceneDocument) -> (f32, usize) {
    let mut sum_mult = 0.0_f32;
    let mut count = 0usize;
    for node in &scene.nodes {
        if node.kind == NodeKind::WindZone3D && scene.is_effectively_visible(node.id) {
            let strength = node.wind_zone.strength.clamp(0.0, 40.0);
            let turb = node.wind_zone.turbulence.clamp(0.0, 4.0);
            let m = (strength / 4.0) * (1.0 + turb * 0.35);
            sum_mult += m;
            count += 1;
        }
    }
    if count == 0 {
        (1.0, 0)
    } else {
        ((sum_mult / count as f32).clamp(0.15, 3.0), count)
    }
}

pub fn effective_scene_wind_sway(scene: &SceneDocument, base_sway: f32) -> f32 {
    if base_sway <= 1e-4 {
        return 0.0;
    }
    let (mult, _) = scene_wind_multiplier(scene);
    (base_sway * mult).clamp(0.0, 2.0)
}

pub fn foliage_mesh_key(node_id: u32, terrain: &Terrain3DProps) -> String {
    let mut h = DefaultHasher::new();
    terrain.sculpt_revision.hash(&mut h);
    terrain.size_x.to_bits().hash(&mut h);
    terrain.size_z.to_bits().hash(&mut h);
    terrain.max_height.to_bits().hash(&mut h);
    terrain.resolution.hash(&mut h);
    let f = &terrain.foliage;
    f.enabled.hash(&mut h);
    (f.style as u8).hash(&mut h);
    f.density.hash(&mut h);
    f.scale.to_bits().hash(&mut h);
    f.scale_jitter.to_bits().hash(&mut h);
    f.max_slope_deg.to_bits().hash(&mut h);
    f.min_height.to_bits().hash(&mut h);
    f.max_height.to_bits().hash(&mut h);
    f.seed.hash(&mut h);
    for c in f.color_tint {
        c.to_bits().hash(&mut h);
    }
    format!("procedural://foliage/{node_id}#{:016x}", h.finish())
}

fn hash_u32(mut x: u32) -> f32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x & 0x00FF_FFFF) as f32 / 16_777_215.0
}

pub fn sample_scene_ground_height_and_normal(
    scene: &SceneDocument,
    x: f32,
    z: f32,
) -> (f32, [f32; 3]) {
    let mut best_y = 0.0f32;
    let mut best_n = [0.0f32, 1.0, 0.0];
    let mut hit_terrain = false;
    for node in &scene.nodes {
        if node.kind != NodeKind::Terrain3D || !scene.is_effectively_visible(node.id) {
            continue;
        }
        let world = scene.world_transform(node.id);
        let sx = (node.terrain.size_x.max(1.0) * world.scale[0].abs().max(0.01)).max(0.1);
        let sz = (node.terrain.size_z.max(1.0) * world.scale[2].abs().max(0.01)).max(0.1);
        let sy = world.scale[1].abs().max(0.01);
        let u = (x - world.position[0]) / sx + 0.5;
        let v = (z - world.position[2]) / sz + 0.5;
        if (0.0..=1.0).contains(&u) && (0.0..=1.0).contains(&v) {
            let (_, local_y, n) = sample_terrain_height_and_normal(&node.terrain, u, v);
            let wy = world.position[1] + local_y * sy;
            if !hit_terrain || wy > best_y {
                best_y = wy;
                best_n = n;
                hit_terrain = true;
            }
        }
    }
    (best_y, best_n)
}

pub fn sample_terrain_height_and_normal(
    terrain: &Terrain3DProps,
    u: f32,
    v: f32,
) -> (f32, f32, [f32; 3]) {
    let res = crate::terrain::terrain_grid_res(terrain.resolution);
    let expected = res * res;
    if terrain.heights.len() < expected || res < 2 {
        return (0.0, 0.0, [0.0, 1.0, 0.0]);
    }
    let gx = (u.clamp(0.0, 1.0) * (res - 1) as f32).clamp(0.0, (res - 1) as f32);
    let gz = (v.clamp(0.0, 1.0) * (res - 1) as f32).clamp(0.0, (res - 1) as f32);
    let x0 = (gx.floor() as usize).min(res - 2);
    let z0 = (gz.floor() as usize).min(res - 2);
    let fx = gx - x0 as f32;
    let fz = gz - z0 as f32;

    let h00 = terrain.heights[z0 * res + x0];
    let h10 = terrain.heights[z0 * res + (x0 + 1)];
    let h01 = terrain.heights[(z0 + 1) * res + x0];
    let h11 = terrain.heights[(z0 + 1) * res + (x0 + 1)];

    let hx0 = h00 + (h10 - h00) * fx;
    let hx1 = h01 + (h11 - h01) * fx;
    let h_norm = (hx0 + (hx1 - hx0) * fz).clamp(0.0, 1.0);
    let max_h = terrain.max_height.max(0.01);
    let world_y = h_norm * max_h;

    let cell_x = (terrain.size_x.max(1.0)) / (res - 1) as f32;
    let cell_z = (terrain.size_z.max(1.0)) / (res - 1) as f32;
    let dhdx = ((h10 - h00) * (1.0 - fz) + (h11 - h01) * fz) * max_h / cell_x;
    let dhdz = ((h01 - h00) * (1.0 - fx) + (h11 - h10) * fx) * max_h / cell_z;
    let inv_len = 1.0 / (dhdx * dhdx + 1.0 + dhdz * dhdz).sqrt().max(1e-6);
    let normal = [-dhdx * inv_len, inv_len, -dhdz * inv_len];
    (h_norm, world_y, normal)
}

#[allow(clippy::too_many_arguments)]
fn push_curved_blade(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 3]>,
    indices: &mut Vec<u32>,
    origin: [f32; 3],
    yaw: f32,
    width: f32,
    height: f32,
    lean: f32,
    base_col: [f32; 3],
    tip_col: [f32; 3],
) {
    let base_idx = positions.len() as u32;
    let cy = yaw.cos();
    let sy = yaw.sin();
    let rx = cy;
    let rz = sy;
    let fx = -sy;
    let fz = cy;

    let hw0 = width * 0.5;
    let hw1 = width * 0.32;
    let mid_col = [
        base_col[0] * 0.45 + tip_col[0] * 0.55,
        base_col[1] * 0.45 + tip_col[1] * 0.55,
        base_col[2] * 0.45 + tip_col[2] * 0.55,
    ];
    let n_root = [fx * 0.25, 0.96, fz * 0.25];
    let n_tip = [fx * 0.45, 0.89, fz * 0.45];

    positions.push([origin[0] - rx * hw0, origin[1], origin[2] - rz * hw0]);
    positions.push([origin[0] + rx * hw0, origin[1], origin[2] + rz * hw0]);
    positions.push([
        origin[0] - rx * hw1 + fx * (lean * 0.35),
        origin[1] + height * 0.52,
        origin[2] - rz * hw1 + fz * (lean * 0.35),
    ]);
    positions.push([
        origin[0] + rx * hw1 + fx * (lean * 0.35),
        origin[1] + height * 0.52,
        origin[2] + rz * hw1 + fz * (lean * 0.35),
    ]);
    positions.push([
        origin[0] + fx * lean,
        origin[1] + height,
        origin[2] + fz * lean,
    ]);

    normals.push(n_root);
    normals.push(n_root);
    normals.push(n_root);
    normals.push(n_root);
    normals.push(n_tip);

    uvs.push([0.0, 0.0]);
    uvs.push([1.0, 0.0]);
    uvs.push([0.15, 0.52]);
    uvs.push([0.85, 0.52]);
    uvs.push([0.5, 1.0]);

    colors.push(base_col);
    colors.push(base_col);
    colors.push(mid_col);
    colors.push(mid_col);
    colors.push(tip_col);

    indices.extend_from_slice(&[
        base_idx,
        base_idx + 1,
        base_idx + 2,
        base_idx + 1,
        base_idx + 3,
        base_idx + 2,
        base_idx + 2,
        base_idx + 3,
        base_idx + 4,
    ]);
}

#[allow(clippy::too_many_arguments)]
fn push_leaf_card(
    positions: &mut Vec<[f32; 3]>,
    normals: &mut Vec<[f32; 3]>,
    uvs: &mut Vec<[f32; 2]>,
    colors: &mut Vec<[f32; 3]>,
    indices: &mut Vec<u32>,
    origin: [f32; 3],
    yaw: f32,
    width: f32,
    height: f32,
    y_offset: f32,
    base_col: [f32; 3],
    tip_col: [f32; 3],
) {
    let base_idx = positions.len() as u32;
    let rx = yaw.cos() * (width * 0.5);
    let rz = yaw.sin() * (width * 0.5);
    let n_up = [0.0, 1.0, 0.0];
    let y0 = origin[1] + y_offset;
    let y1 = y0 + height;

    positions.push([origin[0] - rx, y0, origin[2] - rz]);
    positions.push([origin[0] + rx, y0, origin[2] + rz]);
    positions.push([origin[0] + rx * 0.72, y1, origin[2] + rz * 0.72]);
    positions.push([origin[0] - rx * 0.72, y1, origin[2] - rz * 0.72]);

    for _ in 0..4 {
        normals.push(n_up);
    }
    let uv_base = (y_offset / (y_offset + height).max(0.01)).clamp(0.0, 0.65);
    uvs.push([0.0, uv_base]);
    uvs.push([1.0, uv_base]);
    uvs.push([1.0, 1.0]);
    uvs.push([0.0, 1.0]);

    colors.push(base_col);
    colors.push(base_col);
    colors.push(tip_col);
    colors.push(tip_col);

    indices.extend_from_slice(&[
        base_idx,
        base_idx + 1,
        base_idx + 2,
        base_idx,
        base_idx + 2,
        base_idx + 3,
    ]);
}

pub fn build_foliage_cpu_mesh(terrain: &Terrain3DProps) -> (CpuMesh, [f32; 3], [f32; 3]) {
    let f = &terrain.foliage;
    if !f.enabled || f.density == 0 {
        return (CpuMesh::default(), [0.0; 3], [0.0; 3]);
    }
    let target_clusters = f.density.clamp(1, 2400) as usize;
    let side = (target_clusters as f32).sqrt().ceil().max(1.0) as usize;
    let size_x = terrain.size_x.max(1.0);
    let size_z = terrain.size_z.max(1.0);
    let half_x = size_x * 0.5;
    let half_z = size_z * 0.5;
    let min_cos_slope = f.max_slope_deg.clamp(1.0, 89.0).to_radians().cos();
    let min_h = f.min_height.clamp(0.0, 1.0);
    let max_h = f.max_height.clamp(min_h + 0.01, 1.0);
    let base_scale = f.scale.clamp(0.15, 5.0);
    let jitter = f.scale_jitter.clamp(0.0, 0.85);
    let tint = f.color_tint;

    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(target_clusters * 12);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(target_clusters * 12);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(target_clusters * 12);
    let mut colors: Vec<[f32; 3]> = Vec::with_capacity(target_clusters * 12);
    let mut indices: Vec<u32> = Vec::with_capacity(target_clusters * 18);

    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    let mut emitted = 0usize;

    for gz in 0..side {
        for gx in 0..side {
            if emitted >= target_clusters {
                break;
            }
            let cell_id = (gz * side + gx) as u32;
            let s0 = cell_id.wrapping_mul(73_856_093) ^ f.seed.wrapping_mul(19_349_663);
            let jx = hash_u32(s0.wrapping_add(1));
            let jz = hash_u32(s0.wrapping_add(2));
            let u = ((gx as f32 + jx) / side as f32).clamp(0.01, 0.99);
            let v = ((gz as f32 + jz) / side as f32).clamp(0.01, 0.99);
            let (h_norm, wy, normal) = sample_terrain_height_and_normal(terrain, u, v);
            if h_norm < min_h || h_norm > max_h || normal[1] < min_cos_slope {
                continue;
            }
            let wx = (u - 0.5) * size_x;
            let wz = (v - 0.5) * size_z;
            let origin = [wx.clamp(-half_x, half_x), wy - 0.03, wz.clamp(-half_z, half_z)];

            let r_scale = 1.0 + (hash_u32(s0.wrapping_add(3)) * 2.0 - 1.0) * jitter;
            let sc = (base_scale * r_scale).max(0.1);
            let yaw0 = hash_u32(s0.wrapping_add(4)) * std::f32::consts::TAU;
            let shade = 0.82 + hash_u32(s0.wrapping_add(5)) * 0.34;
            let base_col = [
                (tint[0] * 0.42 * shade).clamp(0.02, 1.0),
                (tint[1] * 0.48 * shade).clamp(0.02, 1.0),
                (tint[2] * 0.38 * shade).clamp(0.02, 1.0),
            ];
            let tip_col = [
                (tint[0] * 1.12 * shade).clamp(0.04, 1.0),
                (tint[1] * 1.18 * shade).clamp(0.04, 1.0),
                (tint[2] * 0.96 * shade).clamp(0.04, 1.0),
            ];

            match f.style {
                FoliageStyle::GrassTufts => {
                    for b in 0..3 {
                        let byaw = yaw0 + (b as f32) * 2.094_395;
                        let bh = (0.55 + hash_u32(s0.wrapping_add(10 + b)) * 0.35) * sc;
                        let bw = 0.14 * sc;
                        let lean = (0.12 + hash_u32(s0.wrapping_add(20 + b)) * 0.18) * sc;
                        push_curved_blade(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                            origin,
                            byaw,
                            bw,
                            bh,
                            lean,
                            base_col,
                            tip_col,
                        );
                    }
                }
                FoliageStyle::MeadowWildflowers => {
                    for b in 0..2 {
                        let byaw = yaw0 + (b as f32) * 1.85;
                        push_curved_blade(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                            origin,
                            byaw,
                            0.13 * sc,
                            0.62 * sc,
                            0.16 * sc,
                            base_col,
                            tip_col,
                        );
                    }
                    let flower_pick = hash_u32(s0.wrapping_add(31));
                    let petal_col = if flower_pick < 0.35 {
                        [0.98, 0.84, 0.24]
                    } else if flower_pick < 0.7 {
                        [0.92, 0.42, 0.62]
                    } else {
                        [0.64, 0.56, 0.96]
                    };
                    push_curved_blade(
                        &mut positions,
                        &mut normals,
                        &mut uvs,
                        &mut colors,
                        &mut indices,
                        origin,
                        yaw0 + 0.7,
                        0.18 * sc,
                        0.78 * sc,
                        0.14 * sc,
                        base_col,
                        petal_col,
                    );
                }
                FoliageStyle::FernClusters => {
                    for b in 0..5 {
                        let byaw = yaw0 + (b as f32) * 1.256_637;
                        push_curved_blade(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                            origin,
                            byaw,
                            0.28 * sc,
                            0.52 * sc,
                            0.44 * sc,
                            base_col,
                            tip_col,
                        );
                    }
                }
                FoliageStyle::ShrubBushes => {
                    for b in 0..3 {
                        let byaw = yaw0 + (b as f32) * 1.047_198;
                        push_leaf_card(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                            origin,
                            byaw,
                            0.95 * sc,
                            0.85 * sc,
                            0.0,
                            base_col,
                            tip_col,
                        );
                    }
                }
                FoliageStyle::ForestCanopy => {
                    let trunk_col = [0.28, 0.20, 0.13];
                    push_leaf_card(
                        &mut positions,
                        &mut normals,
                        &mut uvs,
                        &mut colors,
                        &mut indices,
                        origin,
                        yaw0,
                        0.28 * sc,
                        1.45 * sc,
                        0.0,
                        trunk_col,
                        [0.34, 0.24, 0.16],
                    );
                    push_leaf_card(
                        &mut positions,
                        &mut normals,
                        &mut uvs,
                        &mut colors,
                        &mut indices,
                        origin,
                        yaw0 + 1.5708,
                        0.28 * sc,
                        1.45 * sc,
                        0.0,
                        trunk_col,
                        [0.34, 0.24, 0.16],
                    );
                    for b in 0..3 {
                        let byaw = yaw0 + (b as f32) * 1.047_198;
                        push_leaf_card(
                            &mut positions,
                            &mut normals,
                            &mut uvs,
                            &mut colors,
                            &mut indices,
                            origin,
                            byaw,
                            1.85 * sc,
                            1.65 * sc,
                            1.1 * sc,
                            base_col,
                            tip_col,
                        );
                    }
                }
            }
            emitted += 1;
        }
    }

    if positions.is_empty() {
        return (CpuMesh::default(), [0.0; 3], [0.0; 3]);
    }
    for p in &positions {
        for i in 0..3 {
            bmin[i] = bmin[i].min(p[i]);
            bmax[i] = bmax[i].max(p[i]);
        }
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
    use crate::terrain::generate_terrain_heights;

    #[test]
    fn foliage_presets_and_styles_generate_grounded_meshes() {
        let mut terrain = Terrain3DProps::default();
        generate_terrain_heights(&mut terrain);
        for preset in FoliagePreset::ALL {
            preset.apply(&mut terrain.foliage);
            terrain.foliage.density = 64;
            let (mesh, bmin, bmax) = build_foliage_cpu_mesh(&terrain);
            assert!(!mesh.positions.is_empty());
            assert_eq!(mesh.positions.len(), mesh.normals.len());
            assert_eq!(mesh.positions.len(), mesh.uvs.len());
            assert_eq!(mesh.positions.len(), mesh.colors.len());
            assert!(!mesh.indices.is_empty());
            assert!(bmax[1] > bmin[1]);
            assert!(mesh.uvs.iter().any(|uv| uv[1] <= 0.01));
            assert!(mesh.uvs.iter().any(|uv| uv[1] >= 0.99));
        }

        terrain.foliage.style = FoliageStyle::ForestCanopy;
        let (canopy, _, _) = build_foliage_cpu_mesh(&terrain);
        assert!(!canopy.positions.is_empty());
    }

    #[test]
    fn foliage_respects_wind_zone_and_height_filters() {
        let mut scene = SceneDocument::from_template("WindTest", "3D");
        assert_eq!(scene_wind_multiplier(&scene), (1.0, 0));
        let wid = scene.add_node(NodeKind::WindZone3D, None);
        if let Some(w) = scene.node_by_id_mut(wid) {
            w.wind_zone.strength = 8.0;
            w.wind_zone.turbulence = 0.0;
        }
        let (mult, count) = scene_wind_multiplier(&scene);
        assert_eq!(count, 1);
        assert!((mult - 2.0).abs() < 1e-4);
        assert!((effective_scene_wind_sway(&scene, 0.5) - 1.0).abs() < 1e-4);

        let mut flat = Terrain3DProps::default();
        flat.foliage.enabled = true;
        flat.foliage.density = 36;
        flat.foliage.min_height = 0.5;
        let (empty_mesh, _, _) = build_foliage_cpu_mesh(&flat);
        assert!(empty_mesh.positions.is_empty());
    }
}
