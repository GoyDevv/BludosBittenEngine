use crate::model::{NavigationRegion3DProps, NodeKind, SceneDocument};
use bbe_engine::{NavBakeConfig, NavMesh, NavObstacleBox};
use bbe_renderer::CpuMesh;

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum NavPreset {
    Standard,
    TightCorridor,
    SteepHills,
    OpenField,
}

impl NavPreset {
    pub fn all() -> [Self; 4] {
        [
            Self::Standard,
            Self::TightCorridor,
            Self::SteepHills,
            Self::OpenField,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::TightCorridor => "Corridor",
            Self::SteepHills => "Hills",
            Self::OpenField => "Open Field",
        }
    }

    pub fn apply(self, props: &mut NavigationRegion3DProps) {
        match self {
            Self::Standard => {
                props.agent_radius = 0.4;
                props.agent_height = 1.8;
                props.max_slope_deg = 45.0;
                props.max_climb = 0.4;
                props.cell_size = 0.5;
            }
            Self::TightCorridor => {
                props.agent_radius = 0.25;
                props.agent_height = 1.6;
                props.max_slope_deg = 40.0;
                props.max_climb = 0.3;
                props.cell_size = 0.25;
            }
            Self::SteepHills => {
                props.agent_radius = 0.45;
                props.agent_height = 1.8;
                props.max_slope_deg = 58.0;
                props.max_climb = 0.75;
                props.cell_size = 0.5;
            }
            Self::OpenField => {
                props.agent_radius = 0.5;
                props.agent_height = 1.9;
                props.max_slope_deg = 45.0;
                props.max_climb = 0.45;
                props.cell_size = 1.0;
            }
        }
        props.bake_revision = props.bake_revision.wrapping_add(1);
    }
}

pub fn navmesh_props_hash(props: &NavigationRegion3DProps, world_pos: [f32; 3]) -> u64 {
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
    for v in props.bounds_size {
        mix(&mut h, v);
    }
    for v in world_pos {
        mix(&mut h, v);
    }
    mix(&mut h, props.agent_radius);
    mix(&mut h, props.agent_height);
    mix(&mut h, props.max_slope_deg);
    mix(&mut h, props.max_climb);
    mix(&mut h, props.cell_size);
    h ^= props.bake_revision as u64;
    h = h.wrapping_mul(0x0000_0100_0000_01b3);
    h
}

pub fn navmesh_overlay_key(node_id: u32, props: &NavigationRegion3DProps, world_pos: [f32; 3]) -> String {
    format!(
        "procedural://navmesh/{node_id}#{:016x}",
        navmesh_props_hash(props, world_pos)
    )
}

struct TerrainSampleCache {
    origin: [f32; 3],
    size_x: f32,
    size_z: f32,
    max_height: f32,
    res: usize,
    heights: Vec<f32>,
}

impl TerrainSampleCache {
    fn sample(&self, wx: f32, wz: f32) -> Option<(f32, [f32; 3])> {
        let half_x = self.size_x * 0.5;
        let half_z = self.size_z * 0.5;
        let lx = wx - self.origin[0];
        let lz = wz - self.origin[2];
        if lx < -half_x || lx > half_x || lz < -half_z || lz > half_z {
            return None;
        }
        let u = ((lx + half_x) / self.size_x.max(1e-4)).clamp(0.0, 1.0);
        let v = ((lz + half_z) / self.size_z.max(1e-4)).clamp(0.0, 1.0);
        let max_i = self.res.saturating_sub(1);
        let fx = u * max_i as f32;
        let fz = v * max_i as f32;
        let x0 = (fx.floor() as usize).min(max_i);
        let z0 = (fz.floor() as usize).min(max_i);
        let x1 = (x0 + 1).min(max_i);
        let z1 = (z0 + 1).min(max_i);
        let tx = fx - x0 as f32;
        let tz = fz - z0 as f32;

        let h00 = self.heights[z0 * self.res + x0];
        let h10 = self.heights[z0 * self.res + x1];
        let h01 = self.heights[z1 * self.res + x0];
        let h11 = self.heights[z1 * self.res + x1];
        let h0 = h00 + (h10 - h00) * tx;
        let h1 = h01 + (h11 - h01) * tx;
        let h = self.origin[1] + (h0 + (h1 - h0) * tz) * self.max_height;

        let step_x = self.size_x / (max_i.max(1) as f32);
        let step_z = self.size_z / (max_i.max(1) as f32);
        let dh_dx = ((h10 - h00) * (1.0 - tz) + (h11 - h01) * tz) * self.max_height / step_x.max(1e-4);
        let dh_dz = ((h01 - h00) * (1.0 - tx) + (h11 - h10) * tx) * self.max_height / step_z.max(1e-4);
        let n = glam::Vec3::new(-dh_dx, 1.0, -dh_dz).normalize_or_zero();
        Some((h, n.to_array()))
    }
}

pub fn bake_scene_navmesh(scene: &SceneDocument, nav_node_id: u32) -> Option<NavMesh> {
    let nav_node = scene.node_by_id(nav_node_id)?;
    let wt = scene.world_transform(nav_node_id);
    let props = &nav_node.navigation_region;

    let mut terrains: Vec<TerrainSampleCache> = Vec::new();
    let mut obstacles: Vec<NavObstacleBox> = Vec::new();

    for n in &scene.nodes {
        if !n.visible || n.id == nav_node_id {
            continue;
        }
        let nwt = scene.world_transform(n.id);
        match n.kind {
            NodeKind::Terrain3D => {
                let res = crate::terrain::terrain_grid_res(n.terrain.resolution);
                let heights = crate::terrain::ensure_terrain_heights(&n.terrain);
                if heights.len() == res * res {
                    terrains.push(TerrainSampleCache {
                        origin: nwt.position,
                        size_x: n.terrain.size_x.abs().max(1.0) * nwt.scale[0].abs().max(0.01),
                        size_z: n.terrain.size_z.abs().max(1.0) * nwt.scale[2].abs().max(0.01),
                        max_height: n.terrain.max_height.abs().max(0.1) * nwt.scale[1].abs().max(0.01),
                        res,
                        heights,
                    });
                }
            }
            NodeKind::WaterVolume3D => {
                obstacles.push(NavObstacleBox {
                    center: nwt.position,
                    half_extents: [
                        n.water_volume.size[0].abs() * 0.5 * nwt.scale[0].abs().max(0.01),
                        n.water_volume.size[1].abs() * 0.5 * nwt.scale[1].abs().max(0.01),
                        n.water_volume.size[2].abs() * 0.5 * nwt.scale[2].abs().max(0.01),
                    ],
                    is_water: true,
                });
            }
            NodeKind::Mesh3D => {
                let hx = 0.5 * nwt.scale[0].abs().max(0.05);
                let hy = 0.5 * nwt.scale[1].abs().max(0.05);
                let hz = 0.5 * nwt.scale[2].abs().max(0.05);
                let is_large_floor =
                    hx > 4.0 && hz > 4.0 && hy < 0.35 && nwt.position[1] <= wt.position[1] + 0.1;
                if !is_large_floor {
                    obstacles.push(NavObstacleBox {
                        center: nwt.position,
                        half_extents: [hx, hy, hz],
                        is_water: false,
                    });
                }
            }
            _ => {}
        }
    }

    let config = NavBakeConfig {
        origin: wt.position,
        bounds_size: props.bounds_size,
        cell_size: props.cell_size,
        agent_radius: props.agent_radius,
        agent_height: props.agent_height,
        max_slope_deg: props.max_slope_deg,
        max_climb: props.max_climb,
    };

    let base_y = wt.position[1] - props.bounds_size[1].abs() * 0.5;
    let fallback_y = if base_y <= 0.0 && wt.position[1] + props.bounds_size[1].abs() * 0.5 >= 0.0 {
        0.0
    } else {
        wt.position[1]
    };

    Some(NavMesh::bake(config, &obstacles, |wx, wz| {
        let mut best: Option<(f32, [f32; 3])> = None;
        for t in &terrains {
            if let Some((h, n)) = t.sample(wx, wz)
                && best.is_none_or(|(bh, _)| h > bh)
            {
                best = Some((h, n));
            }
        }
        best.unwrap_or((fallback_y, [0.0, 1.0, 0.0]))
    }))
}

pub fn build_navmesh_overlay_mesh(
    scene: &SceneDocument,
    nav_node_id: u32,
) -> (CpuMesh, [f32; 3], [f32; 3]) {
    let Some(nav) = bake_scene_navmesh(scene, nav_node_id) else {
        return empty_overlay_mesh();
    };
    let origin = nav.origin;
    let cap = nav.walkable_count * 4;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(cap);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(cap);
    let mut uvs: Vec<[f32; 2]> = Vec::with_capacity(cap);
    let mut colors: Vec<[f32; 3]> = Vec::with_capacity(cap);
    let mut indices: Vec<u32> = Vec::with_capacity(nav.walkable_count * 6);
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];

    let inset = nav.cell_size * 0.46;
    let lift = 0.08_f32;
    let col = [0.18, 0.86, 0.96];
    for r in 0..nav.rows {
        for c in 0..nav.cols {
            let idx = r * nav.cols + c;
            if !nav.walkable[idx] {
                continue;
            }
            let center = nav.cell_center(c, r);
            let lx = center.x - origin[0];
            let ly = center.y - origin[1] + lift;
            let lz = center.z - origin[2];

            let base_v = positions.len() as u32;
            let corners = [
                [lx - inset, ly, lz - inset],
                [lx + inset, ly, lz - inset],
                [lx + inset, ly, lz + inset],
                [lx - inset, ly, lz + inset],
            ];
            let quad_uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
            for (p, uv) in corners.iter().zip(quad_uvs.iter()) {
                for a in 0..3 {
                    bmin[a] = bmin[a].min(p[a]);
                    bmax[a] = bmax[a].max(p[a]);
                }
                positions.push(*p);
                normals.push([0.0, 1.0, 0.0]);
                uvs.push(*uv);
                colors.push(col);
            }
            indices.extend_from_slice(&[
                base_v,
                base_v + 2,
                base_v + 1,
                base_v,
                base_v + 3,
                base_v + 2,
            ]);
        }
    }

    if positions.is_empty() {
        return empty_overlay_mesh();
    }

    (
        CpuMesh {
            positions,
            normals,
            uvs,
            colors,
            indices,
            ..CpuMesh::default()
        },
        bmin,
        bmax,
    )
}

fn empty_overlay_mesh() -> (CpuMesh, [f32; 3], [f32; 3]) {
    let mesh = CpuMesh {
        positions: vec![[-0.01, 0.0, -0.01], [0.01, 0.0, -0.01], [0.0, 0.0, 0.01]],
        normals: vec![[0.0, 1.0, 0.0]; 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.5, 1.0]],
        colors: vec![[0.18, 0.86, 0.96]; 3],
        indices: vec![0, 2, 1],
        ..CpuMesh::default()
    };
    (mesh, [-0.01, -0.01, -0.01], [0.01, 0.01, 0.01])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_navmesh_bakes_and_builds_overlay_mesh() {
        let mut scene = SceneDocument::default_3d();
        let nav_id = scene.add_node(NodeKind::NavigationRegion3D, None);
        if let Some(n) = scene.node_by_id_mut(nav_id) {
            n.navigation_region.bounds_size = [10.0, 4.0, 10.0];
            n.navigation_region.cell_size = 1.0;
        }
        let nav = bake_scene_navmesh(&scene, nav_id).expect("navmesh must bake");
        assert!(nav.walkable_count > 0);
        let (mesh, bmin, bmax) = build_navmesh_overlay_mesh(&scene, nav_id);
        assert_eq!(mesh.positions.len(), nav.walkable_count * 4);
        assert_eq!(mesh.indices.len(), nav.walkable_count * 6);
        assert!(bmax[0] > bmin[0]);
    }
}
