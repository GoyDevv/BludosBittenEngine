use bbe_core::Vec3;
use std::f32::consts::PI;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const SH_L1_C0: f32 = 0.282_094_8;
const SH_L1_C1: f32 = 0.488_602_52;
const LAMBERT_A0: f32 = PI;
const LAMBERT_A1: f32 = 2.0 * PI / 3.0;

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum SdfPrimitiveKind {
    Box { half_extents: Vec3 },
    Sphere { radius: f32 },
    Cylinder { radius: f32, half_height: f32 },
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SdfMaterial {
    pub albedo: Vec3,
    pub roughness: f32,
    pub metallic: f32,
    pub emissive: Vec3,
}

impl SdfMaterial {
    pub fn diffuse(albedo: Vec3, roughness: f32) -> Self {
        Self {
            albedo,
            roughness: roughness.clamp(0.04, 1.0),
            metallic: 0.0,
            emissive: Vec3::ZERO,
        }
    }

    pub fn metallic(albedo: Vec3, roughness: f32, metallic: f32) -> Self {
        Self {
            albedo,
            roughness: roughness.clamp(0.04, 1.0),
            metallic: metallic.clamp(0.0, 1.0),
            emissive: Vec3::ZERO,
        }
    }

    pub fn emissive(emissive: Vec3) -> Self {
        Self {
            albedo: Vec3::ZERO,
            roughness: 1.0,
            metallic: 0.0,
            emissive,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SdfObject {
    pub center: Vec3,
    pub kind: SdfPrimitiveKind,
    pub material: SdfMaterial,
}

impl SdfObject {
    pub fn signed_distance(&self, p: Vec3) -> f32 {
        let local = p - self.center;
        match self.kind {
            SdfPrimitiveKind::Box { half_extents } => {
                let q = local.abs() - half_extents;
                let outside = q.max(Vec3::ZERO).length();
                let inside = q.x.max(q.y.max(q.z)).min(0.0);
                outside + inside
            }
            SdfPrimitiveKind::Sphere { radius } => local.length() - radius,
            SdfPrimitiveKind::Cylinder {
                radius,
                half_height,
            } => {
                let radial = (local.x * local.x + local.z * local.z).sqrt() - radius;
                let vertical = local.y.abs() - half_height;
                let outside = radial.max(0.0).hypot(vertical.max(0.0));
                let inside = radial.max(vertical).min(0.0);
                outside + inside
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct SdfLight {
    pub position: Vec3,
    pub color: Vec3,
    pub range: f32,
    pub direction: Vec3,
    pub spot_cos_outer: f32,
}

#[derive(Clone, Debug)]
pub struct SdfTriangleMesh {
    pub vertices: Vec<Vec3>,
    pub indices: Vec<[u32; 3]>,
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub material: SdfMaterial,
}

fn point_triangle_dist_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (p - a).length_squared();
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (p - b).length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-12);
        let q = a + ab * v;
        return (p - q).length_squared();
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return (p - c).length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-12);
        let q = a + ac * w;
        return (p - q).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12);
        let q = b + (c - b) * w;
        return (p - q).length_squared();
    }
    let denom = 1.0 / (va + vb + vc).max(1e-12);
    let v = vb * denom;
    let w = vc * denom;
    let q = a + ab * v + ac * w;
    (p - q).length_squared()
}

pub fn evaluate_scene_sdf(objects: &[SdfObject], p: Vec3) -> (f32, Option<usize>) {
    let mut best_d = f32::MAX;
    let mut best_idx = None;
    for (i, obj) in objects.iter().enumerate() {
        let d = obj.signed_distance(p);
        if d < best_d {
            best_d = d;
            best_idx = Some(i);
        }
    }
    (best_d, best_idx)
}

pub fn evaluate_scene_normal(objects: &[SdfObject], p: Vec3, eps: f32) -> Vec3 {
    let k0 = Vec3::new(1.0, -1.0, -1.0);
    let k1 = Vec3::new(-1.0, -1.0, 1.0);
    let k2 = Vec3::new(-1.0, 1.0, -1.0);
    let k3 = Vec3::new(1.0, 1.0, 1.0);
    let d0 = evaluate_scene_sdf(objects, p + k0 * eps).0;
    let d1 = evaluate_scene_sdf(objects, p + k1 * eps).0;
    let d2 = evaluate_scene_sdf(objects, p + k2 * eps).0;
    let d3 = evaluate_scene_sdf(objects, p + k3 * eps).0;
    (k0 * d0 + k1 * d1 + k2 * d2 + k3 * d3).normalize_or_zero()
}

pub fn evaluate_sky_gradient(
    dir: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    sky_zenith: Vec3,
    sky_horizon: Vec3,
) -> Vec3 {
    let d = dir.normalize_or_zero();
    let s = sun_dir.normalize_or_zero();
    let up = d.y.clamp(0.0, 1.0);
    let horizon_mix = (1.0 - up).powf(2.2);
    let mut sky = sky_zenith.lerp(sky_horizon, horizon_mix);
    if d.y < 0.0 {
        let ground_fade = (-d.y).clamp(0.0, 1.0);
        sky = sky.lerp(sky_horizon * 0.28, ground_fade);
    }
    let sun_dot = d.dot(s).max(0.0);
    let sun_glow = sun_dot.powf(24.0) * 0.30 + sun_dot.powf(256.0) * 1.25;
    sky + sun_color * sun_glow
}

fn trace_scene_sun_visibility(
    objects: &[SdfObject],
    origin: Vec3,
    sun_dir: Vec3,
    max_dist: f32,
    steps: u32,
) -> f32 {
    let mut t = 0.03_f32;
    let mut vis = 1.0_f32;
    let mut ph = 1e10_f32;
    let w = 0.032_f32;
    for _ in 0..steps {
        let p = origin + sun_dir * t;
        let h = evaluate_scene_sdf(objects, p).0;
        if h < 0.001 {
            return 0.0;
        }
        let y = (h * h) / (2.0 * ph);
        let d = (h * h - y * y).max(0.0).sqrt();
        vis = vis.min(d / (w * (t - y).max(1e-4)));
        ph = h;
        t += h.clamp(0.02, 0.40);
        if t >= max_dist {
            break;
        }
    }
    vis.clamp(0.0, 1.0)
}

#[derive(Clone, Debug)]
pub struct SdfgiVoxelGrid {
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub dims: [u32; 3],
    pub max_encoded_distance: f32,
    pub distances: Vec<f32>,
    pub albedos: Vec<Vec3>,
    pub emissives: Vec<Vec3>,
    pub metallics: Vec<f32>,
    pub direct_radiance: Vec<Vec3>,
    pub total_radiance: Vec<Vec3>,
}

impl SdfgiVoxelGrid {
    #[allow(clippy::too_many_arguments)]
    pub fn build_from_objects(
        bounds_min: Vec3,
        bounds_max: Vec3,
        dims: [u32; 3],
        objects: &[SdfObject],
        sun_dir: Vec3,
        sun_color: Vec3,
        sky_zenith: Vec3,
        sky_horizon: Vec3,
    ) -> Self {
        Self::build_from_scene(
            bounds_min,
            bounds_max,
            dims,
            objects,
            &[],
            &[],
            sun_dir,
            sun_color,
            sky_zenith,
            sky_horizon,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_from_scene(
        bounds_min: Vec3,
        bounds_max: Vec3,
        dims: [u32; 3],
        objects: &[SdfObject],
        triangle_meshes: &[SdfTriangleMesh],
        local_lights: &[SdfLight],
        sun_dir: Vec3,
        sun_color: Vec3,
        _sky_zenith: Vec3,
        _sky_horizon: Vec3,
    ) -> Self {
        assert!(dims[0] >= 2 && dims[1] >= 2 && dims[2] >= 2);
        let nx = dims[0] as usize;
        let ny = dims[1] as usize;
        let nz = dims[2] as usize;
        let count = nx * ny * nz;
        let extent = bounds_max - bounds_min;
        let cell_size = Vec3::new(
            extent.x / dims[0] as f32,
            extent.y / dims[1] as f32,
            extent.z / dims[2] as f32,
        );
        let cell_diag = cell_size.length();
        let max_encoded_distance = (cell_diag * 8.0).max(1.0);
        let sun_n = sun_dir.normalize_or_zero();
        let max_shadow_dist = extent.length();
        let surface_band = cell_diag * 1.15;
        let shell_thickness = (cell_diag * 0.38).max(cell_size.max_element() * 0.55);

        let mut mesh_dist = vec![f32::MAX; count];
        let mut mesh_normal = vec![Vec3::ZERO; count];
        let mut mesh_albedo = vec![Vec3::ZERO; count];
        let mut mesh_emissive = vec![Vec3::ZERO; count];
        let mut mesh_emissive_splat = vec![Vec3::ZERO; count];
        let mut mesh_metallic = vec![0.0_f32; count];
        let mut any_mesh_voxel = false;

        if !triangle_meshes.is_empty() {
            let tri_band = cell_diag * 2.5;
            let inv_cell = Vec3::new(
                1.0 / cell_size.x.max(1e-6),
                1.0 / cell_size.y.max(1e-6),
                1.0 / cell_size.z.max(1e-6),
            );
            for mesh in triangle_meshes {
                if mesh.bounds_max.x + tri_band < bounds_min.x
                    || mesh.bounds_min.x - tri_band > bounds_max.x
                    || mesh.bounds_max.y + tri_band < bounds_min.y
                    || mesh.bounds_min.y - tri_band > bounds_max.y
                    || mesh.bounds_max.z + tri_band < bounds_min.z
                    || mesh.bounds_min.z - tri_band > bounds_max.z
                {
                    continue;
                }
                let v_len = mesh.vertices.len();
                for &[i0, i1, i2] in &mesh.indices {
                    let (u0, u1, u2) = (i0 as usize, i1 as usize, i2 as usize);
                    if u0 >= v_len || u1 >= v_len || u2 >= v_len {
                        continue;
                    }
                    let a = mesh.vertices[u0];
                    let b = mesh.vertices[u1];
                    let c = mesh.vertices[u2];
                    let face_n = (b - a).cross(c - a).normalize_or_zero();
                    if face_n.length_squared() < 1e-8 {
                        continue;
                    }
                    let tri_min = a.min(b).min(c) - Vec3::splat(tri_band);
                    let tri_max = a.max(b).max(c) + Vec3::splat(tri_band);
                    if tri_max.x < bounds_min.x
                        || tri_min.x > bounds_max.x
                        || tri_max.y < bounds_min.y
                        || tri_min.y > bounds_max.y
                        || tri_max.z < bounds_min.z
                        || tri_min.z > bounds_max.z
                    {
                        continue;
                    }
                    let ix0 = (((tri_min.x - bounds_min.x) * inv_cell.x).floor() as isize)
                        .clamp(0, nx as isize - 1) as usize;
                    let ix1 = (((tri_max.x - bounds_min.x) * inv_cell.x).floor() as isize)
                        .clamp(0, nx as isize - 1) as usize;
                    let iy0 = (((tri_min.y - bounds_min.y) * inv_cell.y).floor() as isize)
                        .clamp(0, ny as isize - 1) as usize;
                    let iy1 = (((tri_max.y - bounds_min.y) * inv_cell.y).floor() as isize)
                        .clamp(0, ny as isize - 1) as usize;
                    let iz0 = (((tri_min.z - bounds_min.z) * inv_cell.z).floor() as isize)
                        .clamp(0, nz as isize - 1) as usize;
                    let iz1 = (((tri_max.z - bounds_min.z) * inv_cell.z).floor() as isize)
                        .clamp(0, nz as isize - 1) as usize;

                    for iz in iz0..=iz1 {
                        let pz = bounds_min.z + (iz as f32 + 0.5) * cell_size.z;
                        for iy in iy0..=iy1 {
                            let py = bounds_min.y + (iy as f32 + 0.5) * cell_size.y;
                            let row_base = (iz * ny + iy) * nx;
                            for ix in ix0..=ix1 {
                                let px = bounds_min.x + (ix as f32 + 0.5) * cell_size.x;
                                let p = Vec3::new(px, py, pz);
                                let d = point_triangle_dist_sq(p, a, b, c).sqrt();
                                let idx = row_base + ix;
                                if mesh.material.emissive.length_squared() > 1e-6 && d <= cell_diag * 0.95 {
                                    let falloff = if d <= cell_diag * 0.55 {
                                        1.0
                                    } else {
                                        (1.0 - (d - cell_diag * 0.55) / (cell_diag * 0.40).max(1e-4)).clamp(0.0, 1.0)
                                    };
                                    mesh_emissive_splat[idx] =
                                        mesh_emissive_splat[idx].max(mesh.material.emissive * falloff);
                                }
                                if d < mesh_dist[idx] {
                                    mesh_dist[idx] = d;
                                    let signed_side = (p - a).dot(face_n);
                                    mesh_normal[idx] = if signed_side < -1e-4 { -face_n } else { face_n };
                                    mesh_albedo[idx] = mesh.material.albedo;
                                    mesh_emissive[idx] = mesh.material.emissive;
                                    mesh_metallic[idx] = mesh.material.metallic;
                                    any_mesh_voxel = true;
                                }
                            }
                        }
                    }
                }
            }

            if any_mesh_voxel {
                let dx = cell_size.x;
                let dy = cell_size.y;
                let dz = cell_size.z;
                let dxy = (dx * dx + dy * dy).sqrt();
                let dxz = (dx * dx + dz * dz).sqrt();
                let dyz = (dy * dy + dz * dz).sqrt();
                let dxyz = cell_diag;

                let fwd_offsets: [(isize, isize, isize, f32); 13] = [
                    (-1, 0, 0, dx),
                    (0, -1, 0, dy),
                    (0, 0, -1, dz),
                    (-1, -1, 0, dxy),
                    (1, -1, 0, dxy),
                    (-1, 0, -1, dxz),
                    (1, 0, -1, dxz),
                    (0, -1, -1, dyz),
                    (0, 1, -1, dyz),
                    (-1, -1, -1, dxyz),
                    (1, -1, -1, dxyz),
                    (-1, 1, -1, dxyz),
                    (1, 1, -1, dxyz),
                ];

                for iz in 0..nz {
                    for iy in 0..ny {
                        for ix in 0..nx {
                            let idx = (iz * ny + iy) * nx + ix;
                            let mut best = mesh_dist[idx];
                            for &(ox, oy, oz, step) in &fwd_offsets {
                                let nx_i = ix as isize + ox;
                                let ny_i = iy as isize + oy;
                                let nz_i = iz as isize + oz;
                                if nx_i >= 0
                                    && nx_i < nx as isize
                                    && ny_i >= 0
                                    && ny_i < ny as isize
                                    && nz_i >= 0
                                    && nz_i < nz as isize
                                {
                                    let n_idx = ((nz_i as usize) * ny + (ny_i as usize)) * nx
                                        + (nx_i as usize);
                                    let nd = mesh_dist[n_idx];
                                    if nd < f32::MAX * 0.5 {
                                        let cand = nd + step;
                                        if cand < best {
                                            best = cand;
                                        }
                                    }
                                }
                            }
                            mesh_dist[idx] = best;
                        }
                    }
                }

                let bwd_offsets: [(isize, isize, isize, f32); 13] = [
                    (1, 0, 0, dx),
                    (0, 1, 0, dy),
                    (0, 0, 1, dz),
                    (1, 1, 0, dxy),
                    (-1, 1, 0, dxy),
                    (1, 0, 1, dxz),
                    (-1, 0, 1, dxz),
                    (0, 1, 1, dyz),
                    (0, -1, 1, dyz),
                    (1, 1, 1, dxyz),
                    (-1, 1, 1, dxyz),
                    (1, -1, 1, dxyz),
                    (-1, -1, 1, dxyz),
                ];

                for iz in (0..nz).rev() {
                    for iy in (0..ny).rev() {
                        for ix in (0..nx).rev() {
                            let idx = (iz * ny + iy) * nx + ix;
                            let mut best = mesh_dist[idx];
                            for &(ox, oy, oz, step) in &bwd_offsets {
                                let nx_i = ix as isize + ox;
                                let ny_i = iy as isize + oy;
                                let nz_i = iz as isize + oz;
                                if nx_i >= 0
                                    && nx_i < nx as isize
                                    && ny_i >= 0
                                    && ny_i < ny as isize
                                    && nz_i >= 0
                                    && nz_i < nz as isize
                                {
                                    let n_idx = ((nz_i as usize) * ny + (ny_i as usize)) * nx
                                        + (nx_i as usize);
                                    let nd = mesh_dist[n_idx];
                                    if nd < f32::MAX * 0.5 {
                                        let cand = nd + step;
                                        if cand < best {
                                            best = cand;
                                        }
                                    }
                                }
                            }
                            mesh_dist[idx] = best;
                        }
                    }
                }
            }
        }

        let mut distances = vec![max_encoded_distance; count];
        let mut albedos = vec![Vec3::ZERO; count];
        let mut emissives = vec![Vec3::ZERO; count];
        let mut metallics = vec![0.0_f32; count];
        let mut surface_normals = vec![Vec3::ZERO; count];
        let mut has_surface = vec![false; count];

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = (iz * ny + iy) * nx + ix;
                    let p = Vec3::new(
                        bounds_min.x + (ix as f32 + 0.5) * cell_size.x,
                        bounds_min.y + (iy as f32 + 0.5) * cell_size.y,
                        bounds_min.z + (iz as f32 + 0.5) * cell_size.z,
                    );
                    let (obj_dist, nearest) = evaluate_scene_sdf(objects, p);
                    let tri_d_eff = if any_mesh_voxel && mesh_dist[idx] < f32::MAX * 0.5 {
                        mesh_dist[idx] - shell_thickness
                    } else {
                        f32::MAX
                    };

                    if tri_d_eff < obj_dist {
                        distances[idx] = tri_d_eff;
                        albedos[idx] = mesh_albedo[idx];
                        emissives[idx] = mesh_emissive[idx].max(mesh_emissive_splat[idx]);
                        metallics[idx] = mesh_metallic[idx];
                        if tri_d_eff.abs() <= surface_band || emissives[idx].length_squared() > 1e-6 {
                            surface_normals[idx] = mesh_normal[idx];
                            has_surface[idx] = true;
                        }
                    } else if let Some(obj_idx) = nearest {
                        let mat = objects[obj_idx].material;
                        distances[idx] = obj_dist;
                        albedos[idx] = mat.albedo;
                        emissives[idx] = mat.emissive.max(mesh_emissive_splat[idx]);
                        metallics[idx] = mat.metallic;
                        if obj_dist.abs() <= surface_band || emissives[idx].length_squared() > 1e-6 {
                            surface_normals[idx] =
                                evaluate_scene_normal(objects, p, (cell_diag * 0.12).max(0.008));
                            has_surface[idx] = true;
                        }
                    }
                }
            }
        }

        let mut grid = Self {
            bounds_min,
            bounds_max,
            dims,
            max_encoded_distance,
            distances,
            albedos,
            emissives,
            metallics,
            direct_radiance: vec![Vec3::ZERO; count],
            total_radiance: vec![Vec3::ZERO; count],
        };

        let min_v = cell_size.min_element().max(0.06);
        let shadow_bias = (min_v * 0.55).max(0.03);

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = (iz * ny + iy) * nx + ix;
                    if !has_surface[idx] {
                        continue;
                    }
                    let dist = grid.distances[idx];
                    let p = Vec3::new(
                        bounds_min.x + (ix as f32 + 0.5) * cell_size.x,
                        bounds_min.y + (iy as f32 + 0.5) * cell_size.y,
                        bounds_min.z + (iz as f32 + 0.5) * cell_size.z,
                    );
                    let mut n = surface_normals[idx];
                    if n.length_squared() < 1e-4 {
                        n = grid.sample_gradient(p);
                    }
                    let surface_p = p - n * dist;
                    let diffuse_albedo = grid.albedos[idx] * (1.0 - grid.metallics[idx]);

                    let ndotl = n.dot(sun_n).max(0.0);
                    let sun_vis = if ndotl > 0.001 {
                        if any_mesh_voxel {
                            grid.trace_sdf_shadow(
                                surface_p + n * shadow_bias,
                                sun_n,
                                max_shadow_dist,
                                24,
                            )
                        } else {
                            trace_scene_sun_visibility(
                                objects,
                                surface_p + n * 0.03,
                                sun_n,
                                max_shadow_dist,
                                24,
                            )
                        }
                    } else {
                        0.0
                    };
                    let mut rad =
                        diffuse_albedo * sun_color * (ndotl * sun_vis * (0.92 / PI))
                            + grid.emissives[idx];

                    for light in local_lights {
                        let range = light.range.max(0.01);
                        let to_light = light.position - surface_p;
                        let dist_sq = to_light.length_squared();
                        if dist_sq >= range * range {
                            continue;
                        }
                        let l_dist = dist_sq.sqrt().max(1e-4);
                        let l_dir = to_light / l_dist;
                        let ndotl_l = n.dot(l_dir).max(0.0);
                        if ndotl_l <= 0.001 {
                            continue;
                        }
                        let spot_atten = if light.spot_cos_outer <= -0.99 {
                            1.0
                        } else {
                            let light_fwd = light.direction.normalize_or_zero();
                            let cos_angle = (-l_dir).dot(light_fwd);
                            let cos_outer = light.spot_cos_outer.clamp(-0.99, 0.999);
                            let cos_inner = (cos_outer + (1.0 - cos_outer) * 0.25).min(1.0);
                            let t = ((cos_angle - cos_outer) / (cos_inner - cos_outer).max(1e-4))
                                .clamp(0.0, 1.0);
                            t * t * (3.0 - 2.0 * t)
                        };
                        if spot_atten <= 0.001 {
                            continue;
                        }
                        let ratio = (l_dist / range).clamp(0.0, 1.0);
                        let r2 = ratio * ratio;
                        let window = (1.0 - r2 * r2).max(0.0);
                        let atten = (window * window) / (dist_sq + 0.15);
                        let shadow_dist = (l_dist - min_v * 0.5).max(0.0);
                        let light_vis = if shadow_dist > min_v * 0.4 {
                            grid.trace_sdf_shadow(
                                surface_p + n * shadow_bias,
                                l_dir,
                                shadow_dist,
                                14,
                            )
                        } else {
                            1.0
                        };
                        rad += diffuse_albedo
                            * light.color
                            * (ndotl_l * atten * spot_atten * light_vis * (0.95 / PI));
                    }

                    grid.direct_radiance[idx] = rad;
                }
            }
        }

        grid.total_radiance = grid.direct_radiance.clone();
        grid
    }

    pub fn trace_sdf_shadow(&self, origin: Vec3, dir: Vec3, max_dist: f32, max_steps: u32) -> f32 {
        let min_v = self.voxel_size().min_element().max(0.06);
        let mut t = min_v * 0.5;
        let mut vis = 1.0_f32;
        let k = 6.0_f32;
        for _ in 0..max_steps {
            if t >= max_dist {
                break;
            }
            let p = origin + dir * t;
            if !self.contains(p) {
                break;
            }
            let d = self.sample_distance(p);
            if d < 0.001 {
                return 0.0;
            }
            vis = vis.min((k * d / t).clamp(0.0, 1.0));
            t += d.max(min_v * 0.35);
        }
        vis.clamp(0.0, 1.0)
    }

    pub fn voxel_size(&self) -> Vec3 {
        let extent = self.bounds_max - self.bounds_min;
        Vec3::new(
            extent.x / self.dims[0] as f32,
            extent.y / self.dims[1] as f32,
            extent.z / self.dims[2] as f32,
        )
    }

    pub fn voxel_center(&self, ix: usize, iy: usize, iz: usize) -> Vec3 {
        let vs = self.voxel_size();
        Vec3::new(
            self.bounds_min.x + (ix as f32 + 0.5) * vs.x,
            self.bounds_min.y + (iy as f32 + 0.5) * vs.y,
            self.bounds_min.z + (iz as f32 + 0.5) * vs.z,
        )
    }

    pub fn pack_sdf_r8_snorm(&self) -> Vec<i8> {
        let inv = 1.0 / self.max_encoded_distance.max(1e-4);
        self.distances
            .iter()
            .map(|&d| ((d * inv).clamp(-1.0, 1.0) * 127.0).round() as i8)
            .collect()
    }

    pub fn pack_radiance_rgba8(&self) -> Vec<[u8; 4]> {
        self.total_radiance
            .iter()
            .map(|&r| {
                let max_c = r.x.max(r.y.max(r.z));
                if max_c <= 1e-6 {
                    return [0, 0, 0, 0];
                }
                let scale = max_c.min(16.0);
                let a_norm = (scale / 16.0).clamp(0.0, 1.0).sqrt();
                let alpha_u8 = (a_norm * 255.0).round().clamp(0.0, 255.0) as u8;
                if alpha_u8 == 0 {
                    return [0, 0, 0, 0];
                }
                let decoded_scale = (alpha_u8 as f32 / 255.0).powi(2) * 16.0;
                let inv = 1.0 / decoded_scale.max(1e-7);
                [
                    ((r.x * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((r.y * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((r.z * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    alpha_u8,
                ]
            })
            .collect()
    }

    pub fn gpu_memory_bytes(&self) -> usize {
        self.distances.len() * (1 + 4)
    }

    #[inline]
    fn idx(&self, ix: usize, iy: usize, iz: usize) -> usize {
        let nx = self.dims[0] as usize;
        let ny = self.dims[1] as usize;
        (iz * ny + iy) * nx + ix
    }

    pub fn contains(&self, pos: Vec3) -> bool {
        pos.x >= self.bounds_min.x
            && pos.x <= self.bounds_max.x
            && pos.y >= self.bounds_min.y
            && pos.y <= self.bounds_max.y
            && pos.z >= self.bounds_min.z
            && pos.z <= self.bounds_max.z
    }

    fn trilinear_coords(&self, pos: Vec3) -> ([usize; 2], [usize; 2], [usize; 2], Vec3) {
        let extent = (self.bounds_max - self.bounds_min).max(Vec3::splat(1e-5));
        let uvw = ((pos - self.bounds_min) / extent).clamp(Vec3::ZERO, Vec3::ONE);
        let fx = (uvw.x * self.dims[0] as f32 - 0.5).clamp(0.0, (self.dims[0] - 1) as f32);
        let fy = (uvw.y * self.dims[1] as f32 - 0.5).clamp(0.0, (self.dims[1] - 1) as f32);
        let fz = (uvw.z * self.dims[2] as f32 - 0.5).clamp(0.0, (self.dims[2] - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(self.dims[0] as usize - 1);
        let y1 = (y0 + 1).min(self.dims[1] as usize - 1);
        let z1 = (z0 + 1).min(self.dims[2] as usize - 1);
        let t = Vec3::new(fx - x0 as f32, fy - y0 as f32, fz - z0 as f32);
        ([x0, x1], [y0, y1], [z0, z1], t)
    }

    pub fn sample_distance(&self, pos: Vec3) -> f32 {
        let clamped = pos.clamp(self.bounds_min, self.bounds_max);
        let outside_dist = (pos - clamped).length();
        let ([x0, x1], [y0, y1], [z0, z1], t) = self.trilinear_coords(clamped);

        let c000 = self.distances[self.idx(x0, y0, z0)];
        let c100 = self.distances[self.idx(x1, y0, z0)];
        let c010 = self.distances[self.idx(x0, y1, z0)];
        let c110 = self.distances[self.idx(x1, y1, z0)];
        let c001 = self.distances[self.idx(x0, y0, z1)];
        let c101 = self.distances[self.idx(x1, y0, z1)];
        let c011 = self.distances[self.idx(x0, y1, z1)];
        let c111 = self.distances[self.idx(x1, y1, z1)];

        let c00 = c000 + (c100 - c000) * t.x;
        let c10 = c010 + (c110 - c010) * t.x;
        let c01 = c001 + (c101 - c001) * t.x;
        let c11 = c011 + (c111 - c011) * t.x;

        let c0 = c00 + (c10 - c00) * t.y;
        let c1 = c01 + (c11 - c01) * t.y;
        (c0 + (c1 - c0) * t.z) + outside_dist
    }

    pub fn sample_radiance(&self, pos: Vec3) -> Vec3 {
        let clamped = pos.clamp(self.bounds_min, self.bounds_max);
        let ([x0, x1], [y0, y1], [z0, z1], t) = self.trilinear_coords(clamped);

        let c000 = self.total_radiance[self.idx(x0, y0, z0)];
        let c100 = self.total_radiance[self.idx(x1, y0, z0)];
        let c010 = self.total_radiance[self.idx(x0, y1, z0)];
        let c110 = self.total_radiance[self.idx(x1, y1, z0)];
        let c001 = self.total_radiance[self.idx(x0, y0, z1)];
        let c101 = self.total_radiance[self.idx(x1, y0, z1)];
        let c011 = self.total_radiance[self.idx(x0, y1, z1)];
        let c111 = self.total_radiance[self.idx(x1, y1, z1)];

        let c00 = c000.lerp(c100, t.x);
        let c10 = c010.lerp(c110, t.x);
        let c01 = c001.lerp(c101, t.x);
        let c11 = c011.lerp(c111, t.x);

        let c0 = c00.lerp(c10, t.y);
        let c1 = c01.lerp(c11, t.y);
        c0.lerp(c1, t.z)
    }

    pub fn sample_gradient(&self, pos: Vec3) -> Vec3 {
        let vs = self.voxel_size();
        let ex = Vec3::new(vs.x * 0.5, 0.0, 0.0);
        let ey = Vec3::new(0.0, vs.y * 0.5, 0.0);
        let ez = Vec3::new(0.0, 0.0, vs.z * 0.5);
        let gx = self.sample_distance(pos + ex) - self.sample_distance(pos - ex);
        let gy = self.sample_distance(pos + ey) - self.sample_distance(pos - ey);
        let gz = self.sample_distance(pos + ez) - self.sample_distance(pos - ez);
        Vec3::new(gx, gy, gz).normalize_or_zero()
    }

    pub fn compute_sdf_ao(&self, pos: Vec3, normal: Vec3) -> f32 {
        let n = normal.normalize_or_zero();
        let min_v = self.voxel_size().min_element().max(0.06);
        let steps = [min_v * 0.45, min_v * 0.95, min_v * 1.65, min_v * 2.55];
        let weights = [0.44_f32, 0.28, 0.17, 0.11];
        let mut occlusion = 0.0_f32;
        for i in 0..4 {
            let t = steps[i];
            let d = self.sample_distance(pos + n * t);
            let gap = ((t - d) / t).clamp(0.0, 1.0);
            occlusion += weights[i] * gap * gap;
        }
        (1.0 - occlusion * 0.76).clamp(0.28, 1.0)
    }

    pub fn trace_cone_with_alpha(
        &self,
        origin: Vec3,
        dir: Vec3,
        cone_tan: f32,
        max_dist: f32,
        max_steps: u32,
    ) -> (Vec3, f32) {
        let (rad, alpha, _) =
            self.trace_cone_with_escape(origin, dir, cone_tan, max_dist, max_steps);
        (rad, alpha)
    }

    fn trace_cone_with_escape(
        &self,
        origin: Vec3,
        dir: Vec3,
        cone_tan: f32,
        max_dist: f32,
        max_steps: u32,
    ) -> (Vec3, f32, bool) {
        let d_norm = dir.normalize_or_zero();
        let min_voxel = self.voxel_size().min_element().max(0.06);
        let mut t = min_voxel * 0.45;
        let mut accum_rad = Vec3::ZERO;
        let mut accum_alpha = 0.0_f32;
        let mut escaped = false;

        for _ in 0..max_steps {
            if accum_alpha > 0.97 {
                break;
            }
            if t > max_dist {
                escaped = true;
                break;
            }
            let p = origin + d_norm * t;
            if !self.contains(p) {
                escaped = true;
                break;
            }
            let dist = self.sample_distance(p);
            let cone_r = (t * cone_tan).max(min_voxel * 0.26);

            if dist < cone_r {
                let coverage = ((cone_r - dist) / cone_r.max(1e-4)).clamp(0.0, 1.0);
                let pullback = (min_voxel * 0.25 + (-dist).max(0.0)).min(cone_r + min_voxel * 0.5);
                let sample_pos = p - d_norm * pullback;
                let rad = self.sample_radiance(sample_pos);
                let contrib = (1.0 - accum_alpha) * coverage;
                accum_rad += rad * contrib;
                accum_alpha += contrib;
                if dist <= 0.0 {
                    accum_alpha = 1.0;
                    break;
                }
            }

            let step = dist.max(min_voxel * 0.45);
            t += step;
        }

        (accum_rad, accum_alpha.clamp(0.0, 1.0), escaped)
    }

    pub fn trace_cone<F>(
        &self,
        origin: Vec3,
        dir: Vec3,
        cone_tan: f32,
        max_dist: f32,
        max_steps: u32,
        sky_fn: &F,
    ) -> Vec3
    where
        F: Fn(Vec3) -> Vec3,
    {
        let d_norm = dir.normalize_or_zero();
        let (mut accum_rad, accum_alpha, escaped) =
            self.trace_cone_with_escape(origin, d_norm, cone_tan, max_dist, max_steps);
        if escaped && accum_alpha < 0.99 {
            accum_rad += sky_fn(d_norm) * (1.0 - accum_alpha);
        }
        accum_rad
    }
}

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct SdfgiShL1 {
    pub c0: Vec3,
    pub cx: Vec3,
    pub cy: Vec3,
    pub cz: Vec3,
}

impl SdfgiShL1 {
    pub fn zero() -> Self {
        Self::default()
    }

    pub fn add_sample(&mut self, dir: Vec3, radiance: Vec3, solid_angle: f32) {
        let d = dir.normalize_or_zero();
        let w = radiance * solid_angle;
        self.c0 += w * SH_L1_C0;
        self.cx += w * (SH_L1_C1 * d.x);
        self.cy += w * (SH_L1_C1 * d.y);
        self.cz += w * (SH_L1_C1 * d.z);
    }

    pub fn evaluate_irradiance(&self, normal: Vec3) -> Vec3 {
        let n = normal.normalize_or_zero();
        let dc = self.c0 * (LAMBERT_A0 * SH_L1_C0);
        let linear = (self.cx * n.x + self.cy * n.y + self.cz * n.z) * (LAMBERT_A1 * SH_L1_C1);
        (dc + linear).max(Vec3::ZERO)
    }

    pub fn evaluate_radiance(&self, dir: Vec3) -> Vec3 {
        let d = dir.normalize_or_zero();
        let val = self.c0 * SH_L1_C0 + (self.cx * d.x + self.cy * d.y + self.cz * d.z) * SH_L1_C1;
        val.max(Vec3::ZERO)
    }
}


#[derive(Copy, Clone, Debug)]
struct RayHit {
    t: f32,
    pos: Vec3,
    normal: Vec3,
    front_face: bool,
    material: SdfMaterial,
}

#[derive(Copy, Clone, Debug)]
struct RayTri {
    v0: Vec3,
    e1: Vec3,
    e2: Vec3,
    normal: Vec3,
    centroid: Vec3,
    aabb_min: Vec3,
    aabb_max: Vec3,
    material: SdfMaterial,
}

#[derive(Copy, Clone, Debug)]
struct TriBvhNode {
    aabb_min: Vec3,
    aabb_max: Vec3,
    left_first: u32,
    count: u32,
}

struct SceneRaytracer<'a> {
    objects: &'a [SdfObject],
    tris: Vec<RayTri>,
    tri_indices: Vec<u32>,
    nodes: Vec<TriBvhNode>,
}

fn ray_aabb_hit(origin: Vec3, inv_dir: Vec3, bmin: Vec3, bmax: Vec3, t_min: f32, t_max: f32) -> f32 {
    let t0 = (bmin - origin) * inv_dir;
    let t1 = (bmax - origin) * inv_dir;
    let tsmall = t0.min(t1);
    let tbig = t0.max(t1);
    let tmin = tsmall.x.max(tsmall.y.max(tsmall.z)).max(t_min);
    let tmax = tbig.x.min(tbig.y.min(tbig.z)).min(t_max);
    if tmax >= tmin { tmin } else { f32::INFINITY }
}

fn intersect_sdf_object(obj: &SdfObject, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> Option<RayHit> {
    let local_o = origin - obj.center;
    match obj.kind {
        SdfPrimitiveKind::Box { half_extents } => {
            let inv_d = Vec3::new(
                if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e8_f32.copysign(dir.x) },
                if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e8_f32.copysign(dir.y) },
                if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e8_f32.copysign(dir.z) },
            );
            let t0 = (-half_extents - local_o) * inv_d;
            let t1 = (half_extents - local_o) * inv_d;
            let tsmall = t0.min(t1);
            let tbig = t0.max(t1);
            let t_enter = tsmall.x.max(tsmall.y.max(tsmall.z));
            let t_exit = tbig.x.min(tbig.y.min(tbig.z));
            if t_exit < t_enter || t_exit < t_min {
                return None;
            }
            let (t, front_face) = if t_enter >= t_min {
                (t_enter, true)
            } else {
                (t_exit, false)
            };
            if t > t_max {
                return None;
            }
            let hit_local = local_o + dir * t;
            let rel = (hit_local / half_extents.max(Vec3::splat(1e-5))).abs();
            let raw_n = if rel.x >= rel.y && rel.x >= rel.z {
                Vec3::new(hit_local.x.signum(), 0.0, 0.0)
            } else if rel.y >= rel.z {
                Vec3::new(0.0, hit_local.y.signum(), 0.0)
            } else {
                Vec3::new(0.0, 0.0, hit_local.z.signum())
            };
            let normal = if front_face { raw_n } else { -raw_n };
            Some(RayHit {
                t,
                pos: origin + dir * t,
                normal,
                front_face,
                material: obj.material,
            })
        }
        SdfPrimitiveKind::Sphere { radius } => {
            let b = local_o.dot(dir);
            let c = local_o.length_squared() - radius * radius;
            let disc = b * b - c;
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            let t0 = -b - s;
            let t1 = -b + s;
            let (t, front_face) = if t0 >= t_min {
                (t0, true)
            } else if t1 >= t_min {
                (t1, false)
            } else {
                return None;
            };
            if t > t_max {
                return None;
            }
            let hit_local = local_o + dir * t;
            let raw_n = hit_local.normalize_or_zero();
            let normal = if front_face { raw_n } else { -raw_n };
            Some(RayHit {
                t,
                pos: origin + dir * t,
                normal,
                front_face,
                material: obj.material,
            })
        }
        SdfPrimitiveKind::Cylinder { radius, half_height } => {
            let mut best_t = t_max;
            let mut best_n = Vec3::Y;
            let mut best_front = true;
            let mut found = false;
            let a = dir.x * dir.x + dir.z * dir.z;
            if a > 1e-8 {
                let b = local_o.x * dir.x + local_o.z * dir.z;
                let c = local_o.x * local_o.x + local_o.z * local_o.z - radius * radius;
                let disc = b * b - a * c;
                if disc >= 0.0 {
                    let s = disc.sqrt();
                    for &(cand, is_front) in &[((-b - s) / a, true), ((-b + s) / a, false)] {
                        if cand >= t_min && cand < best_t {
                            let y = local_o.y + dir.y * cand;
                            if y.abs() <= half_height {
                                best_t = cand;
                                let hx = local_o.x + dir.x * cand;
                                let hz = local_o.z + dir.z * cand;
                                let rn = Vec3::new(hx, 0.0, hz).normalize_or_zero();
                                best_n = if is_front { rn } else { -rn };
                                best_front = is_front;
                                found = true;
                            }
                        }
                    }
                }
            }
            if dir.y.abs() > 1e-8 {
                for &cap_y in &[half_height, -half_height] {
                    let cand = (cap_y - local_o.y) / dir.y;
                    if cand >= t_min && cand < best_t {
                        let hx = local_o.x + dir.x * cand;
                        let hz = local_o.z + dir.z * cand;
                        if hx * hx + hz * hz <= radius * radius {
                            best_t = cand;
                            let rn = Vec3::new(0.0, cap_y.signum(), 0.0);
                            let is_front = rn.dot(dir) < 0.0;
                            best_n = if is_front { rn } else { -rn };
                            best_front = is_front;
                            found = true;
                        }
                    }
                }
            }
            if found {
                Some(RayHit {
                    t: best_t,
                    pos: origin + dir * best_t,
                    normal: best_n,
                    front_face: best_front,
                    material: obj.material,
                })
            } else {
                None
            }
        }
    }
}

impl<'a> SceneRaytracer<'a> {
    fn build(objects: &'a [SdfObject], triangle_meshes: &[SdfTriangleMesh]) -> Self {
        let total_tris: usize = triangle_meshes.iter().map(|m| m.indices.len()).sum();
        let mut tris = Vec::with_capacity(total_tris);
        for mesh in triangle_meshes {
            for &[i0, i1, i2] in &mesh.indices {
                let (Some(&v0), Some(&v1), Some(&v2)) = (
                    mesh.vertices.get(i0 as usize),
                    mesh.vertices.get(i1 as usize),
                    mesh.vertices.get(i2 as usize),
                ) else {
                    continue;
                };
                let e1 = v1 - v0;
                let e2 = v2 - v0;
                let cross = e1.cross(e2);
                let len_sq = cross.length_squared();
                if !len_sq.is_finite() || len_sq <= 1e-12 {
                    continue;
                }
                let normal = cross / len_sq.sqrt();
                let aabb_min = v0.min(v1).min(v2);
                let aabb_max = v0.max(v1).max(v2);
                let centroid = (v0 + v1 + v2) * (1.0 / 3.0);
                tris.push(RayTri {
                    v0,
                    e1,
                    e2,
                    normal,
                    centroid,
                    aabb_min,
                    aabb_max,
                    material: mesh.material,
                });
            }
        }
        let tri_count = tris.len();
        let mut tri_indices: Vec<u32> = (0..tri_count as u32).collect();
        let mut nodes = Vec::with_capacity((tri_count * 2).max(1));
        if tri_count > 0 {
            nodes.push(TriBvhNode {
                aabb_min: Vec3::splat(f32::INFINITY),
                aabb_max: Vec3::splat(f32::NEG_INFINITY),
                left_first: 0,
                count: tri_count as u32,
            });
            Self::build_node(&tris, &mut tri_indices, &mut nodes, 0);
        }
        Self {
            objects,
            tris,
            tri_indices,
            nodes,
        }
    }

    fn build_node(tris: &[RayTri], indices: &mut [u32], nodes: &mut Vec<TriBvhNode>, node_idx: usize) {
        let first = nodes[node_idx].left_first as usize;
        let count = nodes[node_idx].count as usize;
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        let mut cmin = Vec3::splat(f32::INFINITY);
        let mut cmax = Vec3::splat(f32::NEG_INFINITY);
        for &ti in &indices[first..first + count] {
            let tri = &tris[ti as usize];
            bmin = bmin.min(tri.aabb_min);
            bmax = bmax.max(tri.aabb_max);
            cmin = cmin.min(tri.centroid);
            cmax = cmax.max(tri.centroid);
        }
        nodes[node_idx].aabb_min = bmin;
        nodes[node_idx].aabb_max = bmax;
        if count <= 4 {
            return;
        }
        let cext = cmax - cmin;
        let axis = if cext.x >= cext.y && cext.x >= cext.z {
            0
        } else if cext.y >= cext.z {
            1
        } else {
            2
        };
        let axis_ext = match axis {
            0 => cext.x,
            1 => cext.y,
            _ => cext.z,
        };
        if axis_ext <= 1e-6 {
            return;
        }
        let mid = first + count / 2;
        indices[first..first + count].select_nth_unstable_by(mid - first, |&a, &b| {
            let ca = match axis {
                0 => tris[a as usize].centroid.x,
                1 => tris[a as usize].centroid.y,
                _ => tris[a as usize].centroid.z,
            };
            let cb = match axis {
                0 => tris[b as usize].centroid.x,
                1 => tris[b as usize].centroid.y,
                _ => tris[b as usize].centroid.z,
            };
            ca.total_cmp(&cb)
        });
        let left_count = mid - first;
        let right_count = count - left_count;
        if left_count == 0 || right_count == 0 {
            return;
        }
        let left_idx = nodes.len();
        nodes.push(TriBvhNode {
            aabb_min: Vec3::splat(f32::INFINITY),
            aabb_max: Vec3::splat(f32::NEG_INFINITY),
            left_first: first as u32,
            count: left_count as u32,
        });
        nodes.push(TriBvhNode {
            aabb_min: Vec3::splat(f32::INFINITY),
            aabb_max: Vec3::splat(f32::NEG_INFINITY),
            left_first: mid as u32,
            count: right_count as u32,
        });
        nodes[node_idx].left_first = left_idx as u32;
        nodes[node_idx].count = 0;
        Self::build_node(tris, indices, nodes, left_idx);
        Self::build_node(tris, indices, nodes, left_idx + 1);
    }

    fn trace_ray(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> Option<RayHit> {
        let mut best: Option<RayHit> = None;
        let mut closest = t_max;
        for obj in self.objects {
            if let Some(hit) = intersect_sdf_object(obj, origin, dir, t_min, closest) {
                closest = hit.t;
                best = Some(hit);
            }
        }
        if self.nodes.is_empty() {
            return best;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e8_f32.copysign(dir.x) },
            if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e8_f32.copysign(dir.y) },
            if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e8_f32.copysign(dir.z) },
        );
        if ray_aabb_hit(origin, inv_dir, self.nodes[0].aabb_min, self.nodes[0].aabb_max, t_min, closest).is_infinite() {
            return best;
        }
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let ni = stack[sp] as usize;
            let node = self.nodes[ni];
            if node.count > 0 {
                let start = node.left_first as usize;
                let end = start + node.count as usize;
                for &ti in &self.tri_indices[start..end] {
                    let tri = &self.tris[ti as usize];
                    let pvec = dir.cross(tri.e2);
                    let det = tri.e1.dot(pvec);
                    if det.abs() <= 1e-8 {
                        continue;
                    }
                    let inv_det = 1.0 / det;
                    let tvec = origin - tri.v0;
                    let u = tvec.dot(pvec) * inv_det;
                    if u < 0.0 || u > 1.0 {
                        continue;
                    }
                    let qvec = tvec.cross(tri.e1);
                    let v = dir.dot(qvec) * inv_det;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = tri.e2.dot(qvec) * inv_det;
                    if t >= t_min && t < closest {
                        closest = t;
                        let front_face = tri.normal.dot(dir) < 0.0;
                        let normal = if front_face { tri.normal } else { -tri.normal };
                        best = Some(RayHit {
                            t,
                            pos: origin + dir * t,
                            normal,
                            front_face,
                            material: tri.material,
                        });
                    }
                }
            } else {
                let left = node.left_first as usize;
                let right = left + 1;
                let dl = ray_aabb_hit(origin, inv_dir, self.nodes[left].aabb_min, self.nodes[left].aabb_max, t_min, closest);
                let dr = ray_aabb_hit(origin, inv_dir, self.nodes[right].aabb_min, self.nodes[right].aabb_max, t_min, closest);
                if dl <= dr {
                    if dr.is_finite() && sp < 64 {
                        stack[sp] = right as u32;
                        sp += 1;
                    }
                    if dl.is_finite() && sp < 64 {
                        stack[sp] = left as u32;
                        sp += 1;
                    }
                } else {
                    if dl.is_finite() && sp < 64 {
                        stack[sp] = left as u32;
                        sp += 1;
                    }
                    if dr.is_finite() && sp < 64 {
                        stack[sp] = right as u32;
                        sp += 1;
                    }
                }
            }
        }
        best
    }

    fn is_occluded(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> bool {
        if t_max <= t_min {
            return false;
        }
        for obj in self.objects {
            if intersect_sdf_object(obj, origin, dir, t_min, t_max).is_some() {
                return true;
            }
        }
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = Vec3::new(
            if dir.x.abs() > 1e-8 { 1.0 / dir.x } else { 1e8_f32.copysign(dir.x) },
            if dir.y.abs() > 1e-8 { 1.0 / dir.y } else { 1e8_f32.copysign(dir.y) },
            if dir.z.abs() > 1e-8 { 1.0 / dir.z } else { 1e8_f32.copysign(dir.z) },
        );
        if ray_aabb_hit(origin, inv_dir, self.nodes[0].aabb_min, self.nodes[0].aabb_max, t_min, t_max).is_infinite() {
            return false;
        }
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let ni = stack[sp] as usize;
            let node = self.nodes[ni];
            if node.count > 0 {
                let start = node.left_first as usize;
                let end = start + node.count as usize;
                for &ti in &self.tri_indices[start..end] {
                    let tri = &self.tris[ti as usize];
                    let pvec = dir.cross(tri.e2);
                    let det = tri.e1.dot(pvec);
                    if det.abs() <= 1e-8 {
                        continue;
                    }
                    let inv_det = 1.0 / det;
                    let tvec = origin - tri.v0;
                    let u = tvec.dot(pvec) * inv_det;
                    if u < 0.0 || u > 1.0 {
                        continue;
                    }
                    let qvec = tvec.cross(tri.e1);
                    let v = dir.dot(qvec) * inv_det;
                    if v < 0.0 || u + v > 1.0 {
                        continue;
                    }
                    let t = tri.e2.dot(qvec) * inv_det;
                    if t >= t_min && t < t_max {
                        return true;
                    }
                }
            } else {
                let left = node.left_first as usize;
                let right = left + 1;
                if ray_aabb_hit(origin, inv_dir, self.nodes[left].aabb_min, self.nodes[left].aabb_max, t_min, t_max).is_finite() && sp < 64 {
                    stack[sp] = left as u32;
                    sp += 1;
                }
                if ray_aabb_hit(origin, inv_dir, self.nodes[right].aabb_min, self.nodes[right].aabb_max, t_min, t_max).is_finite() && sp < 64 {
                    stack[sp] = right as u32;
                    sp += 1;
                }
            }
        }
        false
    }
}

#[derive(Clone, Debug)]
pub struct SdfgiProbeGrid {
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub dims: [u32; 3],
    pub probes: Vec<SdfgiShL1>,
    pub probe_positions: Vec<Vec3>,
    pub probe_offsets: Vec<Vec3>,
    pub probe_validity: Vec<f32>,
    pub probe_mean_dist: Vec<f32>,
    pub probe_mean_dist_sq: Vec<f32>,
    pub probe_min_dist: Vec<f32>,
    pub probe_sky_vis: Vec<f32>,
}

impl SdfgiProbeGrid {
    pub fn new(bounds_min: Vec3, bounds_max: Vec3, dims: [u32; 3]) -> Self {
        assert!(dims[0] >= 2 && dims[1] >= 2 && dims[2] >= 2);
        let count = (dims[0] * dims[1] * dims[2]) as usize;
        let mut probe_positions = Vec::with_capacity(count);
        let extent = bounds_max - bounds_min;
        let step = Vec3::new(
            extent.x / (dims[0] - 1) as f32,
            extent.y / (dims[1] - 1) as f32,
            extent.z / (dims[2] - 1) as f32,
        );
        for iz in 0..dims[2] {
            for iy in 0..dims[1] {
                for ix in 0..dims[0] {
                    probe_positions.push(Vec3::new(
                        bounds_min.x + ix as f32 * step.x,
                        bounds_min.y + iy as f32 * step.y,
                        bounds_min.z + iz as f32 * step.z,
                    ));
                }
            }
        }
        let max_d = extent.length().max(1.0);
        Self {
            bounds_min,
            bounds_max,
            dims,
            probes: vec![SdfgiShL1::zero(); count],
            probe_positions,
            probe_offsets: vec![Vec3::ZERO; count],
            probe_validity: vec![1.0; count],
            probe_mean_dist: vec![max_d; count],
            probe_mean_dist_sq: vec![max_d * max_d; count],
            probe_min_dist: vec![max_d; count],
            probe_sky_vis: vec![1.0; count],
        }
    }

    pub fn gpu_memory_bytes(&self) -> usize {
        self.probes.len() * 24
    }

    pub fn probe_spacing(&self) -> Vec3 {
        let extent = self.bounds_max - self.bounds_min;
        Vec3::new(
            extent.x / (self.dims[0] - 1) as f32,
            extent.y / (self.dims[1] - 1) as f32,
            extent.z / (self.dims[2] - 1) as f32,
        )
    }

    #[inline]
    fn idx(&self, ix: usize, iy: usize, iz: usize) -> usize {
        let nx = self.dims[0] as usize;
        let ny = self.dims[1] as usize;
        (iz * ny + iy) * nx + ix
    }

    pub fn bake_bounces<F>(
        &mut self,
        voxels: &mut SdfgiVoxelGrid,
        bounces: u32,
        rays_per_probe: u32,
        bake_cone_steps: u32,
        sky_fn: &F,
    ) where
        F: Fn(Vec3) -> Vec3,
    {
        let bounces = bounces.max(1);
        let rays = rays_per_probe.max(12);
        let cone_steps = bake_cone_steps.max(8);
        let solid_angle = (4.0 * PI) / rays as f32;
        let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
        let cone_tan = (4.0 * PI / rays as f32).sqrt() * 0.55;
        let max_dist = (voxels.bounds_max - voxels.bounds_min).length();
        let vs = voxels.voxel_size();
        let cell_diag = vs.length();
        let surface_band = cell_diag * 1.85;
        let min_voxel = vs.min_element().max(0.06);

        let mut dirs = Vec::with_capacity(rays as usize);
        for i in 0..rays {
            let y = 1.0 - (2.0 * (i as f32 + 0.5)) / rays as f32;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let theta = golden_angle * i as f32;
            dirs.push(Vec3::new(theta.cos() * r, y, theta.sin() * r));
        }

        let probe_count = self.probes.len();
        let mut adjusted_positions = self.probe_positions.clone();
        for i in 0..probe_count {
            let mut p = self.probe_positions[i];
            let d = voxels.sample_distance(p);
            if d < min_voxel * 0.45 {
                let grad = voxels.sample_gradient(p);
                if grad.length_squared() > 0.01 && d > -cell_diag * 1.35 {
                    p += grad * (min_voxel * 0.55 - d);
                }
            }
            let d_after = voxels.sample_distance(p);
            adjusted_positions[i] = p;
            self.probe_validity[i] = if d_after < -min_voxel * 0.12 {
                0.0
            } else {
                1.0
            };
        }
        self.probe_positions = adjusted_positions;

        let nx = voxels.dims[0] as usize;
        let ny = voxels.dims[1] as usize;
        let nz = voxels.dims[2] as usize;

        for bounce in 0..bounces {
            if bounce > 0 {
                for iz in 0..nz {
                    for iy in 0..ny {
                        for ix in 0..nx {
                            let idx = (iz * ny + iy) * nx + ix;
                            let dist = voxels.distances[idx];
                            if dist.abs() <= surface_band {
                                let p = voxels.voxel_center(ix, iy, iz);
                                let n = voxels.sample_gradient(p);
                                if n.length_squared() > 0.01 {
                                    let surface_p = p - n * dist;
                                    let irrad = self.sample_irradiance(surface_p, n, voxels);
                                    let diffuse_albedo =
                                        voxels.albedos[idx] * (1.0 - voxels.metallics[idx]);
                                    voxels.total_radiance[idx] =
                                        voxels.direct_radiance[idx]
                                            + diffuse_albedo * (irrad * (0.90 / PI));
                                }
                            }
                        }
                    }
                }
            }

            let mut next_probes = vec![SdfgiShL1::zero(); probe_count];
            for i in 0..probe_count {
                if self.probe_validity[i] <= 0.0 {
                    continue;
                }
                let origin = self.probe_positions[i];
                let mut sh = SdfgiShL1::zero();
                for &dir in &dirs {
                    let rad = voxels.trace_cone(origin, dir, cone_tan, max_dist, cone_steps, sky_fn);
                    sh.add_sample(dir, rad, solid_angle);
                }
                next_probes[i] = sh;
            }
            self.probes = next_probes;
        }
    }


    fn sample_ddgi_sh_chebyshev(
        &self,
        pos: Vec3,
        normal: Vec3,
        bleed_reduction: f32,
        raytracer: Option<&SceneRaytracer>,
        voxels: Option<&SdfgiVoxelGrid>,
    ) -> SdfgiShL1 {
        let n = normal.normalize_or_zero();
        let spacing = self.probe_spacing();
        let biased = pos + n * (spacing.min_element() * 0.22).min(0.28);
        let extent = (self.bounds_max - self.bounds_min).max(Vec3::splat(1e-5));
        let uvw = ((biased - self.bounds_min) / extent).clamp(Vec3::ZERO, Vec3::ONE);
        let fx = uvw.x * (self.dims[0] - 1) as f32;
        let fy = uvw.y * (self.dims[1] - 1) as f32;
        let fz = uvw.z * (self.dims[2] - 1) as f32;

        let x0 = (fx.floor() as usize).min(self.dims[0] as usize - 1);
        let y0 = (fy.floor() as usize).min(self.dims[1] as usize - 1);
        let z0 = (fz.floor() as usize).min(self.dims[2] as usize - 1);
        let x1 = (x0 + 1).min(self.dims[0] as usize - 1);
        let y1 = (y0 + 1).min(self.dims[1] as usize - 1);
        let z1 = (z0 + 1).min(self.dims[2] as usize - 1);

        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        let tz = (fz - z0 as f32).clamp(0.0, 1.0);

        let xs = [x0, x1];
        let ys = [y0, y1];
        let zs = [z0, z1];
        let wx = [1.0 - tx, tx];
        let wy = [1.0 - ty, ty];
        let wz = [1.0 - tz, tz];

        let mut acc_c0 = Vec3::ZERO;
        let mut acc_cx = Vec3::ZERO;
        let mut acc_cy = Vec3::ZERO;
        let mut acc_cz = Vec3::ZERO;
        let mut w_sum = 0.0_f32;

        let mut fb_c0 = Vec3::ZERO;
        let mut fb_cx = Vec3::ZERO;
        let mut fb_cy = Vec3::ZERO;
        let mut fb_cz = Vec3::ZERO;
        let mut fb_w = 0.0_f32;

        for iz in 0..2 {
            for iy in 0..2 {
                for ix in 0..2 {
                    let p_idx = self.idx(xs[ix], ys[iy], zs[iz]);
                    let val = self.probe_validity[p_idx];
                    if val <= 0.01 {
                        continue;
                    }
                    let tri = wx[ix] * wy[iy] * wz[iz];
                    let q = self.probe_positions[p_idx];
                    let to_p = q - pos;
                    let dist = to_p.length();
                    let dir_p = if dist > 1e-4 { to_p / dist } else { n };
                    let wrap = (0.5 * (dir_p.dot(n) + 1.0)).clamp(0.0001, 1.0);
                    let w_back = wrap * wrap + 0.05;

                    let dist_b = (q - biased).length();
                    let mean_d = self.probe_mean_dist[p_idx];
                    let mean_d2 = self.probe_mean_dist_sq[p_idx];
                    let mut w_vis = 1.0_f32;
                    if dist_b > mean_d {
                        let variance = (mean_d2 - mean_d * mean_d).abs();
                        let diff = dist_b - mean_d;
                        let cheb = variance / (variance + diff * diff).max(1e-5);
                        w_vis = (cheb * cheb * cheb).max(0.0);
                    }
                    w_vis = 1.0 + (w_vis - 1.0) * bleed_reduction.clamp(0.0, 1.0);
                    if bleed_reduction > 0.01 && dist_b > 0.08 {
                        if let Some(rt) = raytracer {
                            let dir_b = (q - biased) / dist_b;
                            if rt.is_occluded(biased, dir_b, 0.0, (dist_b - 0.03).max(0.0)) {
                                w_vis = 0.0;
                            }
                        } else if let Some(vox) = voxels {
                            let d1 = vox.sample_distance(biased.lerp(q, 0.35));
                            let d2 = vox.sample_distance(biased.lerp(q, 0.65));
                            let seg_d = d1.min(d2);
                            let t = ((seg_d + 0.06) / 0.08).clamp(0.0, 1.0);
                            let wall_vis = t * t * (3.0 - 2.0 * t);
                            w_vis *= wall_vis;
                        }
                    }

                    let mut w = tri * w_back * w_vis * val;
                    let thr = 0.2_f32;
                    if w < thr {
                        w = w * (w * w) / (thr * thr);
                    }
                    let sh = self.probes[p_idx];
                    acc_c0 += sh.c0 * w;
                    acc_cx += sh.cx * w;
                    acc_cy += sh.cy * w;
                    acc_cz += sh.cz * w;
                    w_sum += w;

                    let fw = tri * val;
                    fb_c0 += sh.c0 * fw;
                    fb_cx += sh.cx * fw;
                    fb_cy += sh.cy * fw;
                    fb_cz += sh.cz * fw;
                    fb_w += fw;
                }
            }
        }
        if w_sum > 1e-5 {
            let inv = 1.0 / w_sum;
            SdfgiShL1 {
                c0: acc_c0 * inv,
                cx: acc_cx * inv,
                cy: acc_cy * inv,
                cz: acc_cz * inv,
            }
        } else if fb_w > 1e-5 {
            let inv = 1.0 / fb_w;
            SdfgiShL1 {
                c0: fb_c0 * inv,
                cx: fb_cx * inv,
                cy: fb_cy * inv,
                cz: fb_cz * inv,
            }
        } else {
            SdfgiShL1::zero()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn bake_raytraced_ddgi<F>(
        &mut self,
        raytracer: &SceneRaytracer<'_>,
        local_lights: &[SdfLight],
        sun_dir: Vec3,
        sun_color: Vec3,
        bounces: u32,
        rays_per_probe: u32,
        sky_bounce: f32,
        emissive_boost: f32,
        probe_relocation: bool,
        bleed_reduction: f32,
        sky_fn: &F,
    ) where
        F: Fn(Vec3) -> Vec3,
    {
        let bounces = bounces.clamp(1, 4);
        let rays = rays_per_probe.clamp(16, 256);
        let solid_angle = (4.0 * PI) / rays as f32;
        let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
        let max_dist = (self.bounds_max - self.bounds_min).length().max(2.0);
        let spacing = self.probe_spacing();
        let max_reloc = spacing * 0.45;
        let min_clearance = (spacing.min_element() * 0.18).min(0.24);
        let max_vis_d = (spacing.length() * 1.5).max(1.0);
        let sun_n = sun_dir.normalize_or_zero();
        let has_sun = sun_n.length_squared() > 0.5 && sun_color.length_squared() > 1e-6;

        let mut reloc_dirs = [Vec3::Y; 16];
        for i in 0..16 {
            let y = 1.0 - (2.0 * (i as f32 + 0.5)) / 16.0;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let theta = golden_angle * i as f32;
            reloc_dirs[i] = Vec3::new(theta.cos() * r, y, theta.sin() * r);
        }

        let probe_count = self.probes.len();
        let base_positions = self.probe_positions.clone();
        let solid_trap_dist = (spacing.min_element() * 0.42).min(0.45);
        for i in 0..probe_count {
            let base = base_positions[i];
            let mut offset = Vec3::ZERO;
            let inside_prim = raytracer
                .objects
                .iter()
                .any(|o| o.signed_distance(base) < -0.02);
            let mut back_hits = 0u32;
            let mut closest_back_t = f32::INFINITY;
            let mut closest_back_dir = Vec3::ZERO;
            let mut closest_front_t = f32::INFINITY;
            let mut closest_front_dir = Vec3::ZERO;
            for &d in &reloc_dirs {
                if let Some(hit) = raytracer.trace_ray(base, d, 0.002, max_vis_d) {
                    if !hit.front_face {
                        back_hits += 1;
                        if hit.t < closest_back_t {
                            closest_back_t = hit.t;
                            closest_back_dir = d;
                        }
                    } else if hit.t < closest_front_t {
                        closest_front_t = hit.t;
                        closest_front_dir = d;
                    }
                }
            }
            let trapped_solid = inside_prim || (back_hits >= 11 && closest_back_t < solid_trap_dist);
            if probe_relocation {
                if trapped_solid && closest_back_t.is_finite() {
                    let push = closest_back_dir * (closest_back_t + 0.14);
                    offset = push.clamp(-max_reloc, max_reloc);
                } else if closest_front_t < min_clearance && closest_front_t.is_finite() {
                    let push = -closest_front_dir * (min_clearance - closest_front_t);
                    offset = push.clamp(-max_reloc, max_reloc);
                }
            }
            let relocated = base + offset;
            let still_inside_prim = raytracer
                .objects
                .iter()
                .any(|o| o.signed_distance(relocated) < -0.02);
            let mut still_trapped = still_inside_prim;
            if !still_trapped && trapped_solid {
                let mut final_back = 0u32;
                let mut min_bt = f32::INFINITY;
                for &d in &reloc_dirs {
                    if let Some(hit) = raytracer.trace_ray(relocated, d, 0.002, max_vis_d) {
                        if !hit.front_face {
                            final_back += 1;
                            if hit.t < min_bt {
                                min_bt = hit.t;
                            }
                        }
                    }
                }
                if final_back >= 11 && min_bt < solid_trap_dist {
                    still_trapped = true;
                }
            }
            self.probe_offsets[i] = offset;
            self.probe_positions[i] = relocated;
            self.probe_validity[i] = if still_trapped { 0.0 } else { 1.0 };
        }

        let nx = self.dims[0] as usize;
        let ny = self.dims[1] as usize;
        let nz = self.dims[2] as usize;
        let mut roof_map = vec![-1.0e4_f32; nx * nz];
        for iz in 0..nz {
            for ix in 0..nx {
                let rx = self.bounds_min.x + ix as f32 * spacing.x;
                let rz = self.bounds_min.z + iz as f32 * spacing.z;
                let top_y = self.bounds_max.y + 4.0;
                if let Some(hit) = raytracer.trace_ray(
                    Vec3::new(rx, top_y, rz),
                    Vec3::NEG_Y,
                    0.01,
                    (top_y - self.bounds_min.y) + 4.0,
                ) {
                    roof_map[iz * nx + ix] = hit.pos.y;
                }
            }
        }
        let face_ofs: [(isize, isize, isize); 6] = [
            (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0), (0, 0, 1), (0, 0, -1),
        ];
        let diag_ofs: [(isize, isize, isize); 12] = [
            (1, 1, 0), (1, -1, 0), (-1, 1, 0), (-1, -1, 0),
            (1, 0, 1), (1, 0, -1), (-1, 0, 1), (-1, 0, -1),
            (0, 1, 1), (0, 1, -1), (0, -1, 1), (0, -1, -1),
        ];

        for bounce in 0..bounces {
            let mut next_probes = vec![SdfgiShL1::zero(); probe_count];
            for i in 0..probe_count {
                if self.probe_validity[i] <= 0.01 {
                    continue;
                }
                let origin = self.probe_positions[i];
                let mut h = (i as u32)
                    .wrapping_mul(747796405)
                    .wrapping_add(2891336453)
                    .wrapping_add((bounce as u32).wrapping_mul(1664525));
                h = ((h >> ((h >> 28).wrapping_add(4))) ^ h).wrapping_mul(277803737);
                let h1 = (h ^ (h >> 22)) as f32 * (1.0 / 4294967296.0);
                let h2_raw = h.wrapping_mul(747796405).wrapping_add(1013904223);
                let h2 = (h2_raw ^ (h2_raw >> 16)) as f32 * (1.0 / 4294967296.0);
                let phi_jitter = h1 * 2.0 * PI;
                let z_jitter = h2;

                let mut sh = SdfgiShL1::zero();
                let mut sum_d = 0.0_f32;
                let mut sum_d2 = 0.0_f32;
                let mut min_d = max_vis_d;
                let mut sky_hits = 0u32;
                for r_idx in 0..rays {
                    let y = 1.0 - (2.0 * (r_idx as f32 + z_jitter)) / rays as f32;
                    let rad_xy = (1.0 - y * y).max(0.0).sqrt();
                    let theta = golden_angle * r_idx as f32 + phi_jitter;
                    let dir = Vec3::new(theta.cos() * rad_xy, y, theta.sin() * rad_xy);
                    if let Some(hit) = raytracer.trace_ray(origin, dir, 0.01, max_dist) {
                        let d_clamped = hit.t.min(max_vis_d);
                        sum_d += d_clamped;
                        sum_d2 += d_clamped * d_clamped;
                        if hit.t < min_d {
                            min_d = hit.t;
                        }
                        let diff_albedo = hit.material.albedo * (1.0 - hit.material.metallic);
                        let mut rad = hit.material.emissive * emissive_boost.max(0.0);
                        let shadow_origin = hit.pos + hit.normal * 0.03;
                        if has_sun {
                            let ndl = hit.normal.dot(sun_n);
                            if ndl > 0.0 && !raytracer.is_occluded(shadow_origin, sun_n, 0.0, max_dist) {
                                rad += diff_albedo * (sun_color * (ndl / PI));
                            }
                        }
                        for light in local_lights {
                            let to_l = light.position - hit.pos;
                            let dist_sq = to_l.length_squared();
                            let range_sq = light.range * light.range;
                            if dist_sq <= 1e-6 || dist_sq >= range_sq {
                                continue;
                            }
                            let dist = dist_sq.sqrt();
                            let l_dir = to_l / dist;
                            let ndl = hit.normal.dot(l_dir);
                            if ndl <= 0.0 {
                                continue;
                            }
                            let mut spot = 1.0_f32;
                            if light.spot_cos_outer > -0.5 {
                                let cos_t = (-l_dir).dot(light.direction);
                                if cos_t <= light.spot_cos_outer {
                                    continue;
                                }
                                let cos_inner = (light.spot_cos_outer + 0.12).min(0.999);
                                let t_s = ((cos_t - light.spot_cos_outer) / (cos_inner - light.spot_cos_outer).max(1e-4)).clamp(0.0, 1.0);
                                spot = t_s * t_s * (3.0 - 2.0 * t_s);
                            }
                            if raytracer.is_occluded(shadow_origin, l_dir, 0.0, (dist - 0.04).max(0.0)) {
                                continue;
                            }
                            let r2 = dist_sq / range_sq;
                            let w = (1.0 - r2 * r2).max(0.0);
                            let atten = ((w * w) / (dist_sq + 1.0)) * spot;
                            rad += diff_albedo * (light.color * (atten * ndl / PI));
                        }
                        if bounce > 0 {
                            let prev_irrad = self
                                .sample_ddgi_sh_chebyshev(hit.pos, hit.normal, bleed_reduction, Some(raytracer), None)
                                .evaluate_irradiance(hit.normal);
                            rad += diff_albedo * (prev_irrad * (0.90 / PI));
                        }
                        sh.add_sample(dir, rad.max(Vec3::ZERO), solid_angle);
                    } else {
                        sky_hits += 1;
                        sum_d += max_vis_d;
                        sum_d2 += max_vis_d * max_vis_d;
                        let sky_rad = sky_fn(dir) * sky_bounce.max(0.0);
                        sh.add_sample(dir, sky_rad.max(Vec3::ZERO), solid_angle);
                    }
                }
                next_probes[i] = sh;
                if bounce == 0 {
                    let inv_r = 1.0 / rays as f32;
                    self.probe_mean_dist[i] = sum_d * inv_r;
                    self.probe_mean_dist_sq[i] = sum_d2 * inv_r;
                    self.probe_min_dist[i] = min_d;
                    self.probe_sky_vis[i] = sky_hits as f32 * inv_r;
                }
            }
            self.probes = next_probes;

            if bounce + 1 < bounces {
                let prev_after_bounce = self.probes.clone();
                for iz in 0..nz {
                    for iy in 0..ny {
                        for ix in 0..nx {
                            let idx = (iz * ny + iy) * nx + ix;
                            if self.probe_validity[idx] > 0.25 {
                                continue;
                            }
                            let mut in_sh = SdfgiShL1::zero();
                            let mut out_sh = SdfgiShL1::zero();
                            let mut n_in = 0.0_f32;
                            let mut n_out = 0.0_f32;
                            for &(dx, dy, dz) in &face_ofs {
                                let nx_i = ix as isize + dx;
                                let ny_i = iy as isize + dy;
                                let nz_i = iz as isize + dz;
                                if nx_i < 0 || nx_i >= nx as isize || ny_i < 0 || ny_i >= ny as isize || nz_i < 0 || nz_i >= nz as isize {
                                    continue;
                                }
                                let nidx = ((nz_i as usize) * ny + (ny_i as usize)) * nx + (nx_i as usize);
                                if self.probe_validity[nidx] <= 0.25 {
                                    continue;
                                }
                                let p_n = self.probe_positions[nidx];
                                let roof_n = roof_map[(nz_i as usize) * nx + (nx_i as usize)];
                                let nsh = prev_after_bounce[nidx];
                                if p_n.y < roof_n - 0.1 {
                                    in_sh.c0 += nsh.c0;
                                    in_sh.cx += nsh.cx;
                                    in_sh.cy += nsh.cy;
                                    in_sh.cz += nsh.cz;
                                    n_in += 1.0;
                                } else {
                                    out_sh.c0 += nsh.c0;
                                    out_sh.cx += nsh.cx;
                                    out_sh.cy += nsh.cy;
                                    out_sh.cz += nsh.cz;
                                    n_out += 1.0;
                                }
                            }
                            if n_in == 0.0 {
                                for &(dx, dy, dz) in &diag_ofs {
                                    let nx_i = ix as isize + dx;
                                    let ny_i = iy as isize + dy;
                                    let nz_i = iz as isize + dz;
                                    if nx_i < 0 || nx_i >= nx as isize || ny_i < 0 || ny_i >= ny as isize || nz_i < 0 || nz_i >= nz as isize {
                                        continue;
                                    }
                                    let nidx = ((nz_i as usize) * ny + (ny_i as usize)) * nx + (nx_i as usize);
                                    if self.probe_validity[nidx] <= 0.25 {
                                        continue;
                                    }
                                    let p_n = self.probe_positions[nidx];
                                    let roof_n = roof_map[(nz_i as usize) * nx + (nx_i as usize)];
                                    if p_n.y < roof_n - 0.1 {
                                        let nsh = prev_after_bounce[nidx];
                                        in_sh.c0 += nsh.c0;
                                        in_sh.cx += nsh.cx;
                                        in_sh.cy += nsh.cy;
                                        in_sh.cz += nsh.cz;
                                        n_in += 1.0;
                                    }
                                }
                            }
                            if n_in > 0.0 {
                                let inv = 1.0 / n_in;
                                self.probes[idx] = SdfgiShL1 {
                                    c0: in_sh.c0 * inv,
                                    cx: in_sh.cx * inv,
                                    cy: in_sh.cy * inv,
                                    cz: in_sh.cz * inv,
                                };
                            } else if n_out > 0.0 {
                                let inv = 1.0 / n_out;
                                self.probes[idx] = SdfgiShL1 {
                                    c0: out_sh.c0 * inv,
                                    cx: out_sh.cx * inv,
                                    cy: out_sh.cy * inv,
                                    cz: out_sh.cz * inv,
                                };
                            }
                        }
                    }
                }
            }
        }

        let raw_probes = self.probes.clone();
        let dw = 0.35_f32;
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = (iz * ny + iy) * nx + ix;
                    if self.probe_validity[idx] <= 0.25 {
                        continue;
                    }
                    let p_a = self.probe_positions[idx];
                    let mut acc_c0 = raw_probes[idx].c0;
                    let mut acc_cx = raw_probes[idx].cx;
                    let mut acc_cy = raw_probes[idx].cy;
                    let mut acc_cz = raw_probes[idx].cz;
                    let mut sw = 1.0_f32;
                    for &(dx, dy, dz) in &face_ofs {
                        let nx_i = ix as isize + dx;
                        let ny_i = iy as isize + dy;
                        let nz_i = iz as isize + dz;
                        if nx_i < 0 || nx_i >= nx as isize || ny_i < 0 || ny_i >= ny as isize || nz_i < 0 || nz_i >= nz as isize {
                            continue;
                        }
                        let nidx = ((nz_i as usize) * ny + (ny_i as usize)) * nx + (nx_i as usize);
                        if self.probe_validity[nidx] <= 0.25 {
                            continue;
                        }
                        let p_b = self.probe_positions[nidx];
                        let delta = p_b - p_a;
                        let dist = delta.length();
                        if dist > 1e-3 && raytracer.is_occluded(p_a, delta / dist, 0.02, (dist - 0.02).max(0.0)) {
                            continue;
                        }
                        let nsh = raw_probes[nidx];
                        acc_c0 += nsh.c0 * dw;
                        acc_cx += nsh.cx * dw;
                        acc_cy += nsh.cy * dw;
                        acc_cz += nsh.cz * dw;
                        sw += dw;
                    }
                    let inv = 1.0 / sw;
                    self.probes[idx] = SdfgiShL1 {
                        c0: acc_c0 * inv,
                        cx: acc_cx * inv,
                        cy: acc_cy * inv,
                        cz: acc_cz * inv,
                    };
                }
            }
        }

        let denoised_probes = self.probes.clone();
        let orig_validity = self.probe_validity.clone();
        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = (iz * ny + iy) * nx + ix;
                    if orig_validity[idx] > 0.25 {
                        continue;
                    }
                    let mut in_sh = SdfgiShL1::zero();
                    let mut out_sh = SdfgiShL1::zero();
                    let mut n_in = 0.0_f32;
                    let mut n_out = 0.0_f32;
                    for &(dx, dy, dz) in &face_ofs {
                        let nx_i = ix as isize + dx;
                        let ny_i = iy as isize + dy;
                        let nz_i = iz as isize + dz;
                        if nx_i < 0 || nx_i >= nx as isize || ny_i < 0 || ny_i >= ny as isize || nz_i < 0 || nz_i >= nz as isize {
                            continue;
                        }
                        let nidx = ((nz_i as usize) * ny + (ny_i as usize)) * nx + (nx_i as usize);
                        if orig_validity[nidx] <= 0.25 {
                            continue;
                        }
                        let p_n = self.probe_positions[nidx];
                        let roof_n = roof_map[(nz_i as usize) * nx + (nx_i as usize)];
                        let nsh = denoised_probes[nidx];
                        if p_n.y < roof_n - 0.1 {
                            in_sh.c0 += nsh.c0;
                            in_sh.cx += nsh.cx;
                            in_sh.cy += nsh.cy;
                            in_sh.cz += nsh.cz;
                            n_in += 1.0;
                        } else {
                            out_sh.c0 += nsh.c0;
                            out_sh.cx += nsh.cx;
                            out_sh.cy += nsh.cy;
                            out_sh.cz += nsh.cz;
                            n_out += 1.0;
                        }
                    }
                    if n_in == 0.0 {
                        for &(dx, dy, dz) in &diag_ofs {
                            let nx_i = ix as isize + dx;
                            let ny_i = iy as isize + dy;
                            let nz_i = iz as isize + dz;
                            if nx_i < 0 || nx_i >= nx as isize || ny_i < 0 || ny_i >= ny as isize || nz_i < 0 || nz_i >= nz as isize {
                                continue;
                            }
                            let nidx = ((nz_i as usize) * ny + (ny_i as usize)) * nx + (nx_i as usize);
                            if orig_validity[nidx] <= 0.25 {
                                continue;
                            }
                            let p_n = self.probe_positions[nidx];
                            let roof_n = roof_map[(nz_i as usize) * nx + (nx_i as usize)];
                            if p_n.y < roof_n - 0.1 {
                                let nsh = denoised_probes[nidx];
                                in_sh.c0 += nsh.c0;
                                in_sh.cx += nsh.cx;
                                in_sh.cy += nsh.cy;
                                in_sh.cz += nsh.cz;
                                n_in += 1.0;
                            }
                        }
                    }
                    if n_in > 0.0 {
                        let inv = 1.0 / n_in;
                        self.probes[idx] = SdfgiShL1 {
                            c0: in_sh.c0 * inv,
                            cx: in_sh.cx * inv,
                            cy: in_sh.cy * inv,
                            cz: in_sh.cz * inv,
                        };
                        self.probe_validity[idx] = 1.0;
                    } else if n_out > 0.0 {
                        let inv = 1.0 / n_out;
                        self.probes[idx] = SdfgiShL1 {
                            c0: out_sh.c0 * inv,
                            cx: out_sh.cx * inv,
                            cy: out_sh.cy * inv,
                            cz: out_sh.cz * inv,
                        };
                        self.probe_validity[idx] = 1.0;
                    }
                }
            }
        }
    }

    pub fn sample_sh_blended(&self, pos: Vec3, normal: Vec3, voxels: &SdfgiVoxelGrid) -> SdfgiShL1 {
        let n = normal.normalize_or_zero();
        let spacing = self.probe_spacing();
        let max_bias = spacing.min_element() * 0.16;
        let d_ahead = voxels.sample_distance(pos + n * max_bias);
        let safe_bias = if d_ahead < 0.0 {
            let d_near = voxels.sample_distance(pos + n * 0.04);
            if d_near > 0.0 { 0.04 } else { 0.015 }
        } else {
            max_bias
        };
        let biased = pos + n * safe_bias;

        let extent = (self.bounds_max - self.bounds_min).max(Vec3::splat(1e-5));
        let uvw = ((biased - self.bounds_min) / extent).clamp(Vec3::ZERO, Vec3::ONE);
        let fx = uvw.x * (self.dims[0] - 1) as f32;
        let fy = uvw.y * (self.dims[1] - 1) as f32;
        let fz = uvw.z * (self.dims[2] - 1) as f32;

        let x0 = (fx.floor() as usize).min(self.dims[0] as usize - 1);
        let y0 = (fy.floor() as usize).min(self.dims[1] as usize - 1);
        let z0 = (fz.floor() as usize).min(self.dims[2] as usize - 1);
        let x1 = (x0 + 1).min(self.dims[0] as usize - 1);
        let y1 = (y0 + 1).min(self.dims[1] as usize - 1);
        let z1 = (z0 + 1).min(self.dims[2] as usize - 1);

        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        let tz = (fz - z0 as f32).clamp(0.0, 1.0);

        let xs = [x0, x1];
        let ys = [y0, y1];
        let zs = [z0, z1];
        let wx = [1.0 - tx, tx];
        let wy = [1.0 - ty, ty];
        let wz = [1.0 - tz, tz];

        let mut acc_c0 = Vec3::ZERO;
        let mut acc_cx = Vec3::ZERO;
        let mut acc_cy = Vec3::ZERO;
        let mut acc_cz = Vec3::ZERO;
        let mut weight_sum = 0.0_f32;

        let mut fb_c0 = Vec3::ZERO;
        let mut fb_cx = Vec3::ZERO;
        let mut fb_cy = Vec3::ZERO;
        let mut fb_cz = Vec3::ZERO;
        let mut fb_weight = 0.0_f32;

        let vis_scale = spacing.min_element() * 0.25;

        for iz in 0..2 {
            for iy in 0..2 {
                for ix in 0..2 {
                    let p_idx = self.idx(xs[ix], ys[iy], zs[iz]);
                    let validity = self.probe_validity[p_idx];
                    if validity <= 0.0 {
                        continue;
                    }
                    let trilinear = wx[ix] * wy[iy] * wz[iz];
                    let probe_pos = self.probe_positions[p_idx];
                    let to_probe = probe_pos - pos;
                    let dist = to_probe.length();
                    let dir_to_probe = if dist > 1e-4 { to_probe / dist } else { n };

                    let wrap = ((dir_to_probe.dot(n) + 1.0) * 0.5).clamp(0.08, 1.0);
                    let backface_w = wrap * wrap;

                    let m1 = voxels.sample_distance(biased.lerp(probe_pos, 0.35));
                    let m2 = voxels.sample_distance(biased.lerp(probe_pos, 0.68));
                    let min_m = m1.min(m2);
                    let vis_w = if min_m < -0.02 {
                        0.02
                    } else {
                        ((min_m + 0.02) / vis_scale.max(0.05)).clamp(0.15, 1.0)
                    };

                    let sh = self.probes[p_idx];
                    let w = trilinear * backface_w * vis_w * validity;
                    acc_c0 += sh.c0 * w;
                    acc_cx += sh.cx * w;
                    acc_cy += sh.cy * w;
                    acc_cz += sh.cz * w;
                    weight_sum += w;

                    let fw = trilinear * validity;
                    fb_c0 += sh.c0 * fw;
                    fb_cx += sh.cx * fw;
                    fb_cy += sh.cy * fw;
                    fb_cz += sh.cz * fw;
                    fb_weight += fw;
                }
            }
        }

        if weight_sum > 1e-5 {
            let inv = 1.0 / weight_sum;
            SdfgiShL1 {
                c0: acc_c0 * inv,
                cx: acc_cx * inv,
                cy: acc_cy * inv,
                cz: acc_cz * inv,
            }
        } else if fb_weight > 1e-5 {
            let inv = 1.0 / fb_weight;
            SdfgiShL1 {
                c0: fb_c0 * inv,
                cx: fb_cx * inv,
                cy: fb_cy * inv,
                cz: fb_cz * inv,
            }
        } else {
            SdfgiShL1::zero()
        }
    }

    pub fn sample_irradiance(&self, pos: Vec3, normal: Vec3, voxels: &SdfgiVoxelGrid) -> Vec3 {
        self.sample_ddgi_sh_chebyshev(pos, normal, 0.90, None, Some(voxels))
            .evaluate_irradiance(normal)
    }
}

#[derive(Clone, Debug)]
pub struct SdfgiVolume {
    pub voxels: SdfgiVoxelGrid,
    pub probes: SdfgiProbeGrid,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub sky_zenith: Vec3,
    pub sky_horizon: Vec3,
}

impl SdfgiVolume {
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        bounds_min: Vec3,
        bounds_max: Vec3,
        voxel_dims: [u32; 3],
        probe_dims: [u32; 3],
        objects: &[SdfObject],
        sun_dir: Vec3,
        sun_color: Vec3,
        sky_zenith: Vec3,
        sky_horizon: Vec3,
        bounces: u32,
        rays_per_probe: u32,
    ) -> Self {
        Self::build_with_meshes_and_lights(
            bounds_min,
            bounds_max,
            voxel_dims,
            probe_dims,
            objects,
            &[],
            &[],
            sun_dir,
            sun_color,
            sky_zenith,
            sky_horizon,
            bounces,
            rays_per_probe,
            22,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_with_meshes_and_lights(
        bounds_min: Vec3,
        bounds_max: Vec3,
        voxel_dims: [u32; 3],
        probe_dims: [u32; 3],
        objects: &[SdfObject],
        triangle_meshes: &[SdfTriangleMesh],
        local_lights: &[SdfLight],
        sun_dir: Vec3,
        sun_color: Vec3,
        sky_zenith: Vec3,
        sky_horizon: Vec3,
        bounces: u32,
        rays_per_probe: u32,
        bake_cone_steps: u32,
    ) -> Self {
        let defaults = LiveSdfgiParams::default();
        Self::build_with_meshes_and_lights_configured(
            bounds_min,
            bounds_max,
            voxel_dims,
            probe_dims,
            objects,
            triangle_meshes,
            local_lights,
            sun_dir,
            sun_color,
            sky_zenith,
            sky_horizon,
            bounces,
            rays_per_probe,
            bake_cone_steps,
            &defaults,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn build_with_meshes_and_lights_configured(
        bounds_min: Vec3,
        bounds_max: Vec3,
        voxel_dims: [u32; 3],
        probe_dims: [u32; 3],
        objects: &[SdfObject],
        triangle_meshes: &[SdfTriangleMesh],
        local_lights: &[SdfLight],
        sun_dir: Vec3,
        sun_color: Vec3,
        sky_zenith: Vec3,
        sky_horizon: Vec3,
        bounces: u32,
        rays_per_probe: u32,
        _bake_cone_steps: u32,
        params: &LiveSdfgiParams,
    ) -> Self {
        let voxels = SdfgiVoxelGrid::build_from_scene(
            bounds_min,
            bounds_max,
            voxel_dims,
            objects,
            triangle_meshes,
            local_lights,
            sun_dir,
            sun_color,
            sky_zenith,
            sky_horizon,
        );
        let mut probes = SdfgiProbeGrid::new(bounds_min, bounds_max, probe_dims);
        let sun_n = sun_dir.normalize_or_zero();
        let sky_fn = |dir: Vec3| {
            evaluate_sky_gradient(dir, sun_n, sun_color, sky_zenith, sky_horizon)
        };
        let raytracer = SceneRaytracer::build(objects, triangle_meshes);
        probes.bake_raytraced_ddgi(
            &raytracer,
            local_lights,
            sun_n,
            sun_color,
            bounces,
            rays_per_probe,
            params.sky_bounce,
            params.emissive_boost,
            params.probe_relocation,
            params.bleed_reduction,
            &sky_fn,
        );
        Self {
            voxels,
            probes,
            sun_dir: sun_n,
            sun_color,
            sky_zenith,
            sky_horizon,
        }
    }

    pub fn compute_ao(&self, pos: Vec3, normal: Vec3) -> f32 {
        self.voxels.compute_sdf_ao(pos, normal)
    }

    pub fn sample_diffuse_gi(&self, pos: Vec3, normal: Vec3) -> Vec3 {
        let n = normal.normalize_or_zero();
        let irrad = self.probes.sample_irradiance(pos, n, &self.voxels);
        let ao = self.voxels.compute_sdf_ao(pos, n);
        (irrad * ao).max(Vec3::ZERO)
    }

    pub fn sample_specular_gi(
        &self,
        pos: Vec3,
        normal: Vec3,
        view_dir: Vec3,
        roughness: f32,
    ) -> Vec3 {
        let n = normal.normalize_or_zero();
        let v = view_dir.normalize_or_zero();
        let refl = (-v - n * 2.0 * (-v).dot(n)).normalize_or_zero();
        let rough = roughness.clamp(0.04, 1.0);
        let cone_tan = (rough * rough * 1.10).max(0.025);
        let max_dist = (self.voxels.bounds_max - self.voxels.bounds_min).length();
        let origin = pos + n * (self.voxels.voxel_size().min_element() * 0.45);
        let sky_fn = |dir: Vec3| {
            evaluate_sky_gradient(
                dir,
                self.sun_dir,
                self.sun_color,
                self.sky_zenith,
                self.sky_horizon,
            )
        };
        let cone_rad = self
            .voxels
            .trace_cone(origin, refl, cone_tan, max_dist, 24, &sky_fn);
        let diffuse_fallback = self.probes.sample_irradiance(pos, refl, &self.voxels) / PI;
        let rough_blend = ((rough - 0.55) / 0.45).clamp(0.0, 1.0);
        cone_rad.lerp(diffuse_fallback, rough_blend * 0.60)
    }

    pub fn gpu_memory_bytes(&self) -> usize {
        self.voxels.gpu_memory_bytes() + self.probes.gpu_memory_bytes()
    }

    pub fn pack_probes_atlas_rgba16f(&self) -> Vec<u16> {
        let nx = self.probes.dims[0] as usize;
        let ny = self.probes.dims[1] as usize;
        let nz = self.probes.dims[2] as usize;
        let count = nx * ny * nz;
        let mut filled = self.probes.probes.clone();
        let mut valid: Vec<f32> = self.probes.probe_validity.clone();

        for _pass in 0..3 {
            let prev_sh = filled.clone();
            let prev_v = valid.clone();
            let mut changed = false;
            for iz in 0..nz {
                for iy in 0..ny {
                    for ix in 0..nx {
                        let idx = (iz * ny + iy) * nx + ix;
                        if prev_v[idx] > 0.25 {
                            continue;
                        }
                        let p_dst = self.probes.probe_positions[idx];
                        let d_dst = self.voxels.sample_distance(p_dst);
                        let grad_dst = self.voxels.sample_gradient(p_dst);
                        let grad_valid = grad_dst.length_squared() > 1e-4;
                        let min_voxel = self.voxels.voxel_size().min_element().max(0.06);
                        let mut acc_c0 = Vec3::ZERO;
                        let mut acc_cx = Vec3::ZERO;
                        let mut acc_cy = Vec3::ZERO;
                        let mut acc_cz = Vec3::ZERO;
                        let mut wsum = 0.0_f32;
                        for dz in -1_isize..=1 {
                            let nz_i = iz as isize + dz;
                            if nz_i < 0 || nz_i >= nz as isize {
                                continue;
                            }
                            for dy in -1_isize..=1 {
                                let ny_i = iy as isize + dy;
                                if ny_i < 0 || ny_i >= ny as isize {
                                    continue;
                                }
                                for dx in -1_isize..=1 {
                                    let nx_i = ix as isize + dx;
                                    if nx_i < 0 || nx_i >= nx as isize {
                                        continue;
                                    }
                                    if dx == 0 && dy == 0 && dz == 0 {
                                        continue;
                                    }
                                    let n_idx = ((nz_i as usize) * ny + (ny_i as usize)) * nx
                                        + (nx_i as usize);
                                    let nv = prev_v[n_idx];
                                    if nv <= 0.25 {
                                        continue;
                                    }
                                    let p_src = self.probes.probe_positions[n_idx];
                                    if grad_valid && (p_src - p_dst).dot(grad_dst) < 0.0 {
                                        continue;
                                    }
                                    if d_dst >= -min_voxel * 0.25 {
                                        let mid = (p_dst + p_src) * 0.5;
                                        if self.voxels.sample_distance(mid) < -0.02 {
                                            continue;
                                        }
                                    }
                                    let manhattan = dx.abs() + dy.abs() + dz.abs();
                                    let w = if manhattan == 1 { 1.0 } else { 0.35 } * nv;
                                    let nsh = prev_sh[n_idx];
                                    acc_c0 += nsh.c0 * w;
                                    acc_cx += nsh.cx * w;
                                    acc_cy += nsh.cy * w;
                                    acc_cz += nsh.cz * w;
                                    wsum += w;
                                }
                            }
                        }
                        if wsum > 1e-4 {
                            let inv = 1.0 / wsum;
                            filled[idx] = SdfgiShL1 {
                                c0: acc_c0 * inv,
                                cx: acc_cx * inv,
                                cy: acc_cy * inv,
                                cz: acc_cz * inv,
                            };
                            valid[idx] = 1.0;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }

        let k0 = (LAMBERT_A0 * SH_L1_C0) / PI;
        let k1 = (LAMBERT_A1 * SH_L1_C1) / PI;
        let mut out = Vec::with_capacity(count * 3 * 4);
        for band in 0..3 {
            for iz in 0..nz {
                for iy in 0..ny {
                    for ix in 0..nx {
                        let idx = (iz * ny + iy) * nx + ix;
                        let sh = filled[idx];
                        let (a, bx, by, bz) = match band {
                            0 => (sh.c0.x * k0, sh.cx.x * k1, sh.cy.x * k1, sh.cz.x * k1),
                            1 => (sh.c0.y * k0, sh.cx.y * k1, sh.cy.y * k1, sh.cz.y * k1),
                            _ => (sh.c0.z * k0, sh.cx.z * k1, sh.cy.z * k1, sh.cz.z * k1),
                        };
                        out.push(f32_to_f16_bits(a));
                        out.push(f32_to_f16_bits(bx));
                        out.push(f32_to_f16_bits(by));
                        out.push(f32_to_f16_bits(bz));
                    }
                }
            }
        }
        out
    }

    pub fn build_gpu_uniform(&self, params: &LiveSdfgiParams) -> SdfgiGpuUniform {
        let min_voxel = self.voxels.voxel_size().min_element().max(0.06);
        let probe_bias = (self.probes.probe_spacing().min_element() * 0.16).max(0.03);
        let max_trace_dist = (self.voxels.bounds_max - self.voxels.bounds_min).length();
        let max_cone_steps = params.effective_cone_steps();
        SdfgiGpuUniform {
            bounds_min: [
                self.voxels.bounds_min.x,
                self.voxels.bounds_min.y,
                self.voxels.bounds_min.z,
                self.voxels.max_encoded_distance,
            ],
            bounds_max: [
                self.voxels.bounds_max.x,
                self.voxels.bounds_max.y,
                self.voxels.bounds_max.z,
                min_voxel,
            ],
            params0: [
                if params.enabled { 1.0 } else { 0.0 },
                params.intensity.max(0.0),
                params.ao_strength.clamp(0.0, 1.5),
                self.probes.dims[2] as f32,
            ],
            params1: [
                if params.glossy_reflections { 1.0 } else { 0.0 },
                params.roughness_cutoff.clamp(0.04, 1.0),
                max_cone_steps as f32,
                probe_bias,
            ],
            sky_zenith: [
                self.sky_zenith.x,
                self.sky_zenith.y,
                self.sky_zenith.z,
                max_trace_dist,
            ],
            sky_horizon: [
                self.sky_horizon.x,
                self.sky_horizon.y,
                self.sky_horizon.z,
                0.0,
            ],
            params2: [
                params.normal_bias.clamp(0.0, 1.0),
                params.view_bias.clamp(0.0, 1.0),
                params.bleed_reduction.clamp(0.0, 1.0),
                if params.probe_relocation { 1.0 } else { 0.0 },
            ],
        }
    }
}

pub fn f32_to_f16_bits(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;
    if exp == 255 {
        if mant != 0 {
            return sign | 0x7E00 | ((mant >> 13) as u16).max(1);
        }
        return sign | 0x7C00;
    }
    let unbiased = exp - 127;
    if unbiased > 15 {
        return sign | 0x7C00;
    }
    if unbiased < -14 {
        if unbiased < -24 {
            return sign;
        }
        let full_mant = mant | 0x0080_0000;
        let shift = (-14 - unbiased) as u32 + 13;
        let half_mant = full_mant >> shift;
        let round_bit = 1u32 << (shift - 1);
        let remainder = full_mant & ((1u32 << shift) - 1);
        let rounded = if remainder > round_bit || (remainder == round_bit && (half_mant & 1) != 0) {
            half_mant + 1
        } else {
            half_mant
        };
        return sign | (rounded as u16);
    }
    let h_exp = ((unbiased + 15) as u16) << 10;
    let h_mant = (mant >> 13) as u16;
    let remainder = mant & 0x1FFF;
    let mut out = sign | h_exp | h_mant;
    if remainder > 0x1000 || (remainder == 0x1000 && (h_mant & 1) != 0) {
        out = out.wrapping_add(1);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveSdfgiParams {
    pub enabled: bool,
    pub preset: u32,
    pub intensity: f32,
    pub ao_strength: f32,
    pub bounces: u32,
    pub voxel_resolution: u32,
    pub probe_density: u32,
    pub glossy_reflections: bool,
    pub roughness_cutoff: f32,
    pub volume_extent: f32,
    pub update_interval_ms: u32,
    pub rays_per_probe: u32,
    pub normal_bias: f32,
    pub view_bias: f32,
    pub bleed_reduction: f32,
    pub sky_bounce: f32,
    pub emissive_boost: f32,
    pub probe_relocation: bool,
    pub glossy_steps: u32,
}

impl Default for LiveSdfgiParams {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: 2,
            intensity: 1.0,
            ao_strength: 0.35,
            bounces: 2,
            voxel_resolution: 32,
            probe_density: 8,
            glossy_reflections: false,
            roughness_cutoff: 0.35,
            volume_extent: 28.0,
            update_interval_ms: 200,
            rays_per_probe: 0,
            normal_bias: 0.25,
            view_bias: 0.15,
            bleed_reduction: 0.85,
            sky_bounce: 1.0,
            emissive_boost: 1.25,
            probe_relocation: true,
            glossy_steps: 0,
        }
    }
}

impl LiveSdfgiParams {
    pub fn from_preset(preset: u32) -> Self {
        match preset {
            0 => Self {
                enabled: true,
                preset: 0,
                bounces: 2,
                voxel_resolution: 24,
                probe_density: 6,
                ao_strength: 0.45,
                glossy_reflections: false,
                roughness_cutoff: 0.25,
                volume_extent: 16.0,
                update_interval_ms: 280,
                ..Self::default()
            },
            1 => Self {
                enabled: true,
                preset: 1,
                bounces: 2,
                voxel_resolution: 28,
                probe_density: 8,
                ao_strength: 0.48,
                glossy_reflections: false,
                roughness_cutoff: 0.30,
                volume_extent: 18.0,
                update_interval_ms: 240,
                ..Self::default()
            },
            2 => Self {
                enabled: true,
                preset: 2,
                bounces: 2,
                voxel_resolution: 32,
                probe_density: 8,
                ao_strength: 0.50,
                glossy_reflections: false,
                roughness_cutoff: 0.35,
                update_interval_ms: 200,
                ..Self::default()
            },
            3 => Self {
                enabled: true,
                preset: 3,
                bounces: 2,
                voxel_resolution: 40,
                probe_density: 10,
                ao_strength: 0.56,
                glossy_reflections: true,
                roughness_cutoff: 0.35,
                update_interval_ms: 160,
                ..Self::default()
            },
            4 => Self {
                enabled: true,
                preset: 4,
                bounces: 3,
                voxel_resolution: 48,
                probe_density: 12,
                ao_strength: 0.60,
                glossy_reflections: true,
                roughness_cutoff: 0.40,
                update_interval_ms: 120,
                ..Self::default()
            },
            5 => Self {
                enabled: true,
                preset: 5,
                bounces: 3,
                voxel_resolution: 64,
                probe_density: 16,
                ao_strength: 0.65,
                glossy_reflections: true,
                roughness_cutoff: 0.45,
                update_interval_ms: 80,
                ..Self::default()
            },
            6 => Self {
                enabled: true,
                preset: 6,
                bounces: 3,
                voxel_resolution: 80,
                probe_density: 16,
                ao_strength: 0.72,
                glossy_reflections: true,
                roughness_cutoff: 0.48,
                update_interval_ms: 66,
                ..Self::default()
            },
            7 => Self {
                enabled: true,
                preset: 7,
                bounces: 4,
                voxel_resolution: 96,
                probe_density: 20,
                ao_strength: 0.78,
                glossy_reflections: true,
                roughness_cutoff: 0.50,
                update_interval_ms: 50,
                ..Self::default()
            },
            _ => Self {
                enabled: true,
                preset: 8,
                ..Self::default()
            },
        }
    }

    pub fn effective_voxel_dims(&self) -> [u32; 3] {
        let xz = self.voxel_resolution.clamp(12, 128);
        let y = ((xz * 3) / 4).clamp(10, 96);
        [xz, y, xz]
    }

    pub fn effective_probe_dims(&self) -> [u32; 3] {
        let xz = self.probe_density.clamp(4, 24);
        let y = ((xz * 3) / 4).clamp(4, 18);
        [xz, y, xz]
    }

    pub fn effective_rays_per_probe(&self) -> u32 {
        if self.rays_per_probe >= 16 {
            return self.rays_per_probe.clamp(16, 256);
        }
        match self.preset {
            0 => 24,
            1 => 32,
            2 => 40,
            3 => 48,
            4 => 64,
            5 => 80,
            6 => 112,
            7 => 160,
            _ => 48,
        }
    }

    pub fn effective_cone_steps(&self) -> u32 {
        if !self.glossy_reflections {
            return 0;
        }
        if self.glossy_steps > 0 {
            return self.glossy_steps.clamp(1, 16);
        }
        match self.preset {
            0 => 0,
            1 => 0,
            2 => 0,
            3 => 4,
            4 => 6,
            5 => 8,
            6 => 10,
            7 => 12,
            _ => 8,
        }
    }

    pub fn effective_bake_cone_steps(&self) -> u32 {
        match self.preset {
            0 => 16,
            1 => 18,
            2 => 20,
            3 => 22,
            4 => 24,
            5 => 28,
            6 => 34,
            7 => 42,
            _ => 22,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct SdfgiGpuUniform {
    pub bounds_min: [f32; 4],
    pub bounds_max: [f32; 4],
    pub params0: [f32; 4],
    pub params1: [f32; 4],
    pub sky_zenith: [f32; 4],
    pub sky_horizon: [f32; 4],
    pub params2: [f32; 4],
}

impl SdfgiGpuUniform {
    pub fn disabled() -> Self {
        Self {
            bounds_min: [-8.0, -4.0, -8.0, 1.0],
            bounds_max: [8.0, 8.0, 8.0, 0.5],
            params0: [0.0, 1.0, 0.35, 2.0],
            params1: [0.0, 0.40, 6.0, 0.15],
            sky_zenith: [0.2, 0.4, 0.8, 16.0],
            sky_horizon: [0.7, 0.8, 0.9, 0.0],
            params2: [0.25, 0.15, 0.85, 1.0],
        }
    }

    pub fn with_live_params(mut self, params: &LiveSdfgiParams) -> Self {
        self.params0[0] = if params.enabled { 1.0 } else { 0.0 };
        self.params0[1] = params.intensity.max(0.0);
        self.params0[2] = params.ao_strength.clamp(0.0, 1.5);
        self.params1[0] = if params.glossy_reflections { 1.0 } else { 0.0 };
        self.params1[1] = params.roughness_cutoff.clamp(0.04, 1.0);
        self.params1[2] = params.effective_cone_steps() as f32;
        self.params2 = [
            params.normal_bias.clamp(0.0, 1.0),
            params.view_bias.clamp(0.0, 1.0),
            params.bleed_reduction.clamp(0.0, 1.0),
            if params.probe_relocation { 1.0 } else { 0.0 },
        ];
        self
    }

    pub fn with_live_gi_and_sdf(
        mut self,
        gi: &LiveSdfgiParams,
        sdf: &crate::sdf::LiveSdfParams,
        gi_fade: f32,
        sdf_fade: f32,
    ) -> Self {
        let gf = if gi.enabled { gi_fade.clamp(0.0, 1.0) } else { 0.0 };
        let sf = if sdf.enabled { sdf_fade.clamp(0.0, 1.0) } else { 0.0 };
        self.params0[0] = gf;
        self.params0[1] = gi.intensity.max(0.0);
        let ao_str = if sdf.enabled {
            sdf.ao_strength * sf
        } else if gi.enabled {
            gi.ao_strength * gf
        } else {
            0.0
        };
        self.params0[2] = ao_str.clamp(0.0, 1.5);
        if sdf.enabled && sdf.glossy_reflections && sf > 0.01 {
            self.params1[0] = 1.0;
            self.params1[1] = sdf.roughness_cutoff.clamp(0.04, 1.0);
            self.params1[2] = sdf.effective_trace_steps() as f32;
        } else if gi.enabled && gi.glossy_reflections && gf > 0.01 {
            self.params1[0] = 1.0;
            self.params1[1] = gi.roughness_cutoff.clamp(0.04, 1.0);
            self.params1[2] = gi.effective_cone_steps() as f32;
        } else {
            self.params1[0] = 0.0;
            self.params1[1] = sdf.roughness_cutoff.clamp(0.04, 1.0);
            self.params1[2] = 0.0;
        }
        self.params1[3] = if sdf.enabled && sdf.contact_shadows {
            (sdf.contact_shadow_strength * sf).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.params2 = [
            gi.normal_bias.clamp(0.0, 1.0),
            gi.view_bias.clamp(0.0, 1.0),
            gi.bleed_reduction.clamp(0.0, 1.0),
            if gi.probe_relocation { 1.0 } else { 0.0 },
        ];
        self
    }

    pub fn with_temporal(&self, fade_weight: f32, probe_blend_t: f32) -> Self {
        let mut out = *self;
        out.params0[0] = fade_weight.clamp(0.0, 1.0);
        out.sky_horizon[3] = probe_blend_t.clamp(0.0, 1.0);
        out
    }
}

impl Default for SdfgiGpuUniform {
    fn default() -> Self {
        Self::disabled()
    }
}

#[derive(Clone, Debug)]
pub struct SdfgiBakeRequest {
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub voxel_dims: [u32; 3],
    pub probe_dims: [u32; 3],
    pub objects: Vec<SdfObject>,
    pub triangle_meshes: Vec<SdfTriangleMesh>,
    pub local_lights: Vec<SdfLight>,
    pub sun_dir: Vec3,
    pub sun_color: Vec3,
    pub sky_zenith: Vec3,
    pub sky_horizon: Vec3,
    pub bounces: u32,
    pub rays_per_probe: u32,
    pub bake_cone_steps: u32,
    pub params: LiveSdfgiParams,
}

#[derive(Clone, Debug)]
pub struct SdfgiGpuUpload {
    pub key: u64,
    pub sdf_r8: Vec<i8>,
    pub radiance_rgba8: Vec<[u8; 4]>,
    pub probe_atlas_rgba16f: Vec<u16>,
    pub voxel_dims: [u32; 3],
    pub probe_dims: [u32; 3],
    pub uniform: SdfgiGpuUniform,
}

struct BakerShared {
    pending: Option<(u64, SdfgiBakeRequest, Instant)>,
    ready: Option<SdfgiGpuUpload>,
    shutdown: bool,
}

pub struct AsyncSdfgiBaker {
    shared: Arc<(Mutex<BakerShared>, Condvar)>,
    worker: Option<JoinHandle<()>>,
    last_submitted_key: Option<u64>,
    has_baked_once: bool,
}

impl AsyncSdfgiBaker {
    pub fn new() -> Self {
        let shared = Arc::new((
            Mutex::new(BakerShared {
                pending: None,
                ready: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("bbe-sdfgi-baker".to_string())
            .spawn(move || {
                #[cfg(any(target_os = "linux", target_os = "android"))]
                {
                    unsafe extern "C" {
                        fn nice(inc: i32) -> i32;
                    }
                    unsafe {
                        let _ = nice(10);
                    }
                }
                let (lock, cvar) = &*worker_shared;
                loop {
                    let (key, req) = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                        loop {
                            if guard.shutdown {
                                return;
                            }
                            if let Some((_, _, ready_at)) = guard.pending {
                                let now = Instant::now();
                                if now < ready_at {
                                    let wait_dur = ready_at.saturating_duration_since(now);
                                    guard = match cvar.wait_timeout(guard, wait_dur) {
                                        Ok((g, _)) => g,
                                        Err(poisoned) => poisoned.into_inner().0,
                                    };
                                    continue;
                                }
                                let (k, r, _) = guard.pending.take().unwrap();
                                break (k, r);
                            }
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(poisoned) => poisoned.into_inner(),
                            };
                        }
                    };

                    let bake_steps = if req.bake_cone_steps == 0 {
                        req.params.effective_bake_cone_steps()
                    } else {
                        req.bake_cone_steps.max(8)
                    };
                    let volume = SdfgiVolume::build_with_meshes_and_lights_configured(
                        req.bounds_min,
                        req.bounds_max,
                        req.voxel_dims,
                        req.probe_dims,
                        &req.objects,
                        &req.triangle_meshes,
                        &req.local_lights,
                        req.sun_dir,
                        req.sun_color,
                        req.sky_zenith,
                        req.sky_horizon,
                        req.bounces.clamp(1, 4),
                        req.rays_per_probe.max(16),
                        bake_steps,
                        &req.params,
                    );
                    let upload = SdfgiGpuUpload {
                        key,
                        sdf_r8: volume.voxels.pack_sdf_r8_snorm(),
                        radiance_rgba8: volume.voxels.pack_radiance_rgba8(),
                        probe_atlas_rgba16f: volume.pack_probes_atlas_rgba16f(),
                        voxel_dims: req.voxel_dims,
                        probe_dims: req.probe_dims,
                        uniform: volume.build_gpu_uniform(&req.params),
                    };

                    let mut guard = match lock.lock() {
                        Ok(g) => g,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    if guard.shutdown {
                        return;
                    }
                    guard.ready = Some(upload);
                }
            })
            .ok();

        Self {
            shared,
            worker,
            last_submitted_key: None,
            has_baked_once: false,
        }
    }

    pub fn last_submitted_key(&self) -> Option<u64> {
        self.last_submitted_key
    }

    pub fn request_bake(&mut self, key: u64, request: SdfgiBakeRequest, debounce_ms: u32) {
        if self.last_submitted_key == Some(key) {
            return;
        }
        self.last_submitted_key = Some(key);
        let ready_at = if self.has_baked_once && debounce_ms > 0 {
            Instant::now() + Duration::from_millis(debounce_ms as u64)
        } else {
            Instant::now()
        };
        let (lock, cvar) = &*self.shared;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.pending = Some((key, request, ready_at));
        cvar.notify_one();
    }

    pub fn poll_ready(&mut self) -> Option<SdfgiGpuUpload> {
        let (lock, _) = &*self.shared;
        if let Ok(mut guard) = lock.try_lock() {
            if let Some(upload) = guard.ready.take() {
                self.has_baked_once = true;
                return Some(upload);
            }
        }
        None
    }
}

impl Default for AsyncSdfgiBaker {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AsyncSdfgiBaker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        {
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.shutdown = true;
            guard.pending = None;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

pub const SDFGI_SAMPLE_WGSL: &str = r#"
struct SdfgiUniform {
    bounds_min: vec4<f32>,
    bounds_max: vec4<f32>,
    voxel_meta: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
};

@group(0) @binding(0) var<uniform> sdfgi: SdfgiUniform;
@group(0) @binding(1) var sdf_tex: texture_3d<f32>;
@group(0) @binding(2) var radiance_tex: texture_3d<f32>;
@group(0) @binding(3) var probe_c0_tex: texture_3d<f32>;
@group(0) @binding(4) var probe_cx_tex: texture_3d<f32>;
@group(0) @binding(5) var probe_cy_tex: texture_3d<f32>;
@group(0) @binding(6) var probe_cz_tex: texture_3d<f32>;
@group(0) @binding(7) var sdfgi_sampler: sampler;

fn sdfgi_world_to_uvw(world_pos: vec3<f32>) -> vec3<f32> {
    let extent = max(sdfgi.bounds_max.xyz - sdfgi.bounds_min.xyz, vec3<f32>(0.0001));
    return clamp((world_pos - sdfgi.bounds_min.xyz) / extent, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sdfgi_sample_distance(world_pos: vec3<f32>) -> f32 {
    let uvw = sdfgi_world_to_uvw(world_pos);
    let snorm_d = textureSampleLevel(sdf_tex, sdfgi_sampler, uvw, 0.0).r;
    return snorm_d * sdfgi.voxel_meta.x;
}

fn sdfgi_sample_radiance(world_pos: vec3<f32>) -> vec3<f32> {
    let uvw = sdfgi_world_to_uvw(world_pos);
    let packed = textureSampleLevel(radiance_tex, sdfgi_sampler, uvw, 0.0);
    return packed.rgb * (packed.a * packed.a * 16.0);
}

fn sdfgi_sample_ao(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let min_v = max(sdfgi.voxel_meta.y, 0.06);
    var occlusion: f32 = 0.0;
    let t0 = min_v * 0.45;
    let g0 = clamp((t0 - sdfgi_sample_distance(world_pos + normal * t0)) / t0, 0.0, 1.0);
    occlusion = occlusion + 0.44 * g0 * g0;
    let t1 = min_v * 0.95;
    let g1 = clamp((t1 - sdfgi_sample_distance(world_pos + normal * t1)) / t1, 0.0, 1.0);
    occlusion = occlusion + 0.28 * g1 * g1;
    let t2 = min_v * 1.65;
    let g2 = clamp((t2 - sdfgi_sample_distance(world_pos + normal * t2)) / t2, 0.0, 1.0);
    occlusion = occlusion + 0.17 * g2 * g2;
    let t3 = min_v * 2.55;
    let g3 = clamp((t3 - sdfgi_sample_distance(world_pos + normal * t3)) / t3, 0.0, 1.0);
    occlusion = occlusion + 0.11 * g3 * g3;
    return clamp(1.0 - occlusion * 0.58, 0.48, 1.0);
}

fn sdfgi_sample_diffuse(world_pos: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let max_bias = sdfgi.voxel_meta.z;
    let d_ahead = sdfgi_sample_distance(world_pos + n * max_bias);
    var safe_bias: f32 = max_bias;
    if (d_ahead < 0.0) {
        safe_bias = 0.03;
    }
    let biased = world_pos + n * safe_bias;
    let uvw = sdfgi_world_to_uvw(biased);
    let c0 = textureSampleLevel(probe_c0_tex, sdfgi_sampler, uvw, 0.0).rgb;
    let cx = textureSampleLevel(probe_cx_tex, sdfgi_sampler, uvw, 0.0).rgb;
    let cy = textureSampleLevel(probe_cy_tex, sdfgi_sampler, uvw, 0.0).rgb;
    let cz = textureSampleLevel(probe_cz_tex, sdfgi_sampler, uvw, 0.0).rgb;
    let dc = c0 * 0.8862269;
    let linear = (cx * n.x + cy * n.y + cz * n.z) * 1.0233267;
    let irrad = max(dc + linear, vec3<f32>(0.0));
    let ao = sdfgi_sample_ao(world_pos, n);
    return irrad * ao;
}

fn sdfgi_sample_specular(
    world_pos: vec3<f32>,
    normal: vec3<f32>,
    view_dir: vec3<f32>,
    roughness: f32,
) -> vec3<f32> {
    let n = normalize(normal);
    let refl = reflect(-normalize(view_dir), n);
    let rough = clamp(roughness, 0.04, 1.0);
    let cone_tan = max(rough * rough * 1.10, 0.025);
    let min_step = max(sdfgi.voxel_meta.y, 0.06);
    var t: f32 = min_step * 0.55;
    var accum_rad: vec3<f32> = vec3<f32>(0.0);
    var accum_alpha: f32 = 0.0;
    let max_dist = sdfgi.voxel_meta.w;
    for (var step: i32 = 0; step < 12; step = step + 1) {
        if (t > max_dist || accum_alpha > 0.96) {
            break;
        }
        let p = world_pos + n * (min_step * 0.45) + refl * t;
        let dist = sdfgi_sample_distance(p);
        let cone_r = max(t * cone_tan, min_step * 0.28);
        if (dist < cone_r) {
            let coverage = clamp((cone_r - dist) / (cone_r * 1.85), 0.0, 1.0);
            let rad = sdfgi_sample_radiance(p);
            let contrib = (1.0 - accum_alpha) * coverage;
            accum_rad = accum_rad + rad * contrib;
            accum_alpha = accum_alpha + contrib;
        }
        t = t + max(max(dist, cone_r * 0.55), min_step * 0.35);
    }
    let up = clamp(refl.y, 0.0, 1.0);
    let sky = mix(sdfgi.sky_zenith.rgb, sdfgi.sky_horizon.rgb, pow(1.0 - up, 2.2));
    return accum_rad + sky * (1.0 - accum_alpha);
}

struct FsIn {
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) view_dir: vec3<f32>,
    @location(3) roughness: f32,
};

@fragment
fn fs_sdfgi_eval(in_v: FsIn) -> @location(0) vec4<f32> {
    let diff = sdfgi_sample_diffuse(in_v.world_pos, in_v.world_normal);
    let spec = sdfgi_sample_specular(in_v.world_pos, in_v.world_normal, in_v.view_dir, in_v.roughness);
    return vec4<f32>(diff + spec * 0.25, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use naga::front::wgsl;
    use naga::valid::{Capabilities, ValidationFlags, Validator};

    fn build_cornell_test_objects() -> Vec<SdfObject> {
        vec![
            SdfObject {
                center: Vec3::new(0.0, -0.25, 0.0),
                kind: SdfPrimitiveKind::Box {
                    half_extents: Vec3::new(3.0, 0.25, 3.0),
                },
                material: SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
            },
            SdfObject {
                center: Vec3::new(-2.75, 2.0, 0.0),
                kind: SdfPrimitiveKind::Box {
                    half_extents: Vec3::new(0.25, 2.0, 3.0),
                },
                material: SdfMaterial::diffuse(Vec3::new(0.92, 0.12, 0.08), 0.85),
            },
            SdfObject {
                center: Vec3::new(0.0, 2.0, -2.75),
                kind: SdfPrimitiveKind::Box {
                    half_extents: Vec3::new(3.0, 2.0, 0.25),
                },
                material: SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
            },
        ]
    }

    #[test]
    fn sdf_primitives_distance_accuracy() {
        let sphere = SdfObject {
            center: Vec3::new(1.0, 2.0, 3.0),
            kind: SdfPrimitiveKind::Sphere { radius: 1.5 },
            material: SdfMaterial::diffuse(Vec3::ONE, 0.5),
        };
        assert!((sphere.signed_distance(Vec3::new(2.5, 2.0, 3.0))).abs() < 1e-5);
        assert!((sphere.signed_distance(Vec3::new(1.0, 2.0, 3.0)) + 1.5).abs() < 1e-5);

        let box_obj = SdfObject {
            center: Vec3::ZERO,
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(1.0, 2.0, 3.0),
            },
            material: SdfMaterial::diffuse(Vec3::ONE, 0.5),
        };
        assert!((box_obj.signed_distance(Vec3::new(1.0, 0.0, 0.0))).abs() < 1e-5);
        assert!((box_obj.signed_distance(Vec3::new(2.0, 0.0, 0.0)) - 1.0).abs() < 1e-5);
        assert!((box_obj.signed_distance(Vec3::ZERO) + 1.0).abs() < 1e-5);

        let cyl = SdfObject {
            center: Vec3::ZERO,
            kind: SdfPrimitiveKind::Cylinder {
                radius: 1.0,
                half_height: 2.0,
            },
            material: SdfMaterial::diffuse(Vec3::ONE, 0.5),
        };
        assert!((cyl.signed_distance(Vec3::new(1.0, 0.0, 0.0))).abs() < 1e-5);
        assert!((cyl.signed_distance(Vec3::new(0.0, 2.0, 0.0))).abs() < 1e-5);
        assert!((cyl.signed_distance(Vec3::ZERO) + 1.0).abs() < 1e-5);
    }

    #[test]
    fn sdf_ao_darkens_corners_vs_open_space() {
        let objects = build_cornell_test_objects();
        let grid = SdfgiVoxelGrid::build_from_objects(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [24, 18, 24],
            &objects,
            Vec3::new(0.6, 0.8, 0.3).normalize(),
            Vec3::new(4.0, 3.8, 3.4),
            Vec3::new(0.3, 0.5, 0.9),
            Vec3::new(0.8, 0.85, 0.95),
        );
        let ao_corner = grid.compute_sdf_ao(Vec3::new(-2.45, 0.05, -2.45), Vec3::Y);
        let ao_open = grid.compute_sdf_ao(Vec3::new(1.2, 0.05, 1.2), Vec3::Y);
        assert!(
            ao_corner < ao_open - 0.05,
            "expected corner AO ({ao_corner}) < open AO ({ao_open})"
        );
    }

    #[test]
    fn color_bleeding_red_wall_shifts_floor_red_over_blue() {
        let objects = build_cornell_test_objects();
        let volume = SdfgiVolume::build(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [24, 18, 24],
            [8, 6, 8],
            &objects,
            Vec3::new(0.75, 0.65, 0.25).normalize(),
            Vec3::new(8.0, 7.6, 7.2),
            Vec3::new(0.1, 0.12, 0.16),
            Vec3::new(0.14, 0.15, 0.18),
            2,
            64,
        );
        let irrad = volume.sample_diffuse_gi(Vec3::new(-2.0, 0.05, 0.0), Vec3::Y);
        assert!(
            irrad.x > irrad.z * 1.15,
            "expected red bounce (r={}, b={})",
            irrad.x,
            irrad.z
        );
    }

    #[test]
    fn multi_bounce_increases_indirect_energy() {
        let objects = build_cornell_test_objects();
        let sun_dir = Vec3::new(0.75, 0.65, 0.25).normalize();
        let sun_color = Vec3::new(7.0, 6.8, 6.4);
        let sky_z = Vec3::new(0.05, 0.06, 0.08);
        let sky_h = Vec3::new(0.08, 0.09, 0.11);

        let one_bounce = SdfgiVolume::build(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [20, 16, 20],
            [6, 5, 6],
            &objects,
            sun_dir,
            sun_color,
            sky_z,
            sky_h,
            1,
            48,
        );
        let two_bounce = SdfgiVolume::build(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [20, 16, 20],
            [6, 5, 6],
            &objects,
            sun_dir,
            sun_color,
            sky_z,
            sky_h,
            2,
            48,
        );
        let e1 = one_bounce.sample_diffuse_gi(Vec3::new(-1.5, 0.05, -1.5), Vec3::Y);
        let e2 = two_bounce.sample_diffuse_gi(Vec3::new(-1.5, 0.05, -1.5), Vec3::Y);
        let sum1 = e1.x + e1.y + e1.z;
        let sum2 = e2.x + e2.y + e2.z;
        assert!(
            sum2 > sum1,
            "expected 2-bounce energy ({sum2}) > 1-bounce energy ({sum1})"
        );
    }

    #[test]
    fn gpu_memory_footprint_under_256kb() {
        let objects = build_cornell_test_objects();
        let volume = SdfgiVolume::build(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [32, 24, 32],
            [8, 6, 8],
            &objects,
            Vec3::new(0.6, 0.8, 0.3).normalize(),
            Vec3::new(5.0, 4.8, 4.2),
            Vec3::new(0.2, 0.4, 0.8),
            Vec3::new(0.7, 0.8, 0.9),
            1,
            24,
        );
        let bytes = volume.gpu_memory_bytes();
        assert!(
            bytes < 256 * 1024,
            "expected GPU memory < 256 KB, got {} bytes",
            bytes
        );
        assert_eq!(volume.voxels.pack_sdf_r8_snorm().len(), 32 * 24 * 32);
        assert_eq!(volume.voxels.pack_radiance_rgba8().len(), 32 * 24 * 32);
    }

    #[test]
    fn sdfgi_sample_wgsl_validates_with_naga() {
        let module = wgsl::parse_str(SDFGI_SAMPLE_WGSL).expect("SDFGI_SAMPLE_WGSL parse failed");
        let mut validator = Validator::new(ValidationFlags::all(), Capabilities::empty());
        validator
            .validate(&module)
            .expect("SDFGI_SAMPLE_WGSL validation failed");
    }

    #[test]
    fn f32_to_f16_bits_matches_ieee754_reference() {
        assert_eq!(f32_to_f16_bits(0.0), 0x0000);
        assert_eq!(f32_to_f16_bits(-0.0), 0x8000);
        assert_eq!(f32_to_f16_bits(1.0), 0x3C00);
        assert_eq!(f32_to_f16_bits(-1.0), 0xBC00);
        assert_eq!(f32_to_f16_bits(0.5), 0x3800);
        assert_eq!(f32_to_f16_bits(2.0), 0x4000);
        assert_eq!(f32_to_f16_bits(65504.0), 0x7BFF);
        assert_eq!(f32_to_f16_bits(f32::INFINITY), 0x7C00);
        assert_eq!(f32_to_f16_bits(f32::NEG_INFINITY), 0xFC00);
        assert_ne!(f32_to_f16_bits(f32::NAN) & 0x03FF, 0);
        assert_eq!(f32_to_f16_bits(f32::NAN) & 0x7C00, 0x7C00);
    }

    #[test]
    fn pack_probes_atlas_rgba16f_dimensions_and_bands() {
        let objects = build_cornell_test_objects();
        let mut volume = SdfgiVolume::build(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.0, 3.0),
            [12, 10, 12],
            [4, 3, 5],
            &objects,
            Vec3::new(0.6, 0.8, 0.3).normalize(),
            Vec3::new(4.0, 3.8, 3.4),
            Vec3::new(0.2, 0.4, 0.8),
            Vec3::new(0.7, 0.8, 0.9),
            1,
            16,
        );
        let target_idx = (2 * 3 + 1) * 4 + 3;
        volume.probes.probes[target_idx] = SdfgiShL1 {
            c0: Vec3::new(1.0, 0.5, 2.0),
            cx: Vec3::new(-1.0, 0.0, 0.5),
            cy: Vec3::new(0.0, 2.0, -0.5),
            cz: Vec3::new(0.5, -1.0, 1.0),
        };
        volume.probes.probe_validity[target_idx] = 1.0;

        let packed = volume.pack_probes_atlas_rgba16f();
        assert_eq!(packed.len(), 4 * 3 * (5 * 3) * 4);

        let slice_stride = 4 * 3 * 5;
        let read_texel = |band: usize| -> [u16; 4] {
            let base = (band * slice_stride + target_idx) * 4;
            [
                packed[base],
                packed[base + 1],
                packed[base + 2],
                packed[base + 3],
            ]
        };
        let k0 = (LAMBERT_A0 * SH_L1_C0) / PI;
        let k1 = (LAMBERT_A1 * SH_L1_C1) / PI;

        assert_eq!(
            read_texel(0),
            [
                f32_to_f16_bits(1.0 * k0),
                f32_to_f16_bits(-1.0 * k1),
                f32_to_f16_bits(0.0 * k1),
                f32_to_f16_bits(0.5 * k1),
            ]
        );
        assert_eq!(
            read_texel(1),
            [
                f32_to_f16_bits(0.5 * k0),
                f32_to_f16_bits(0.0 * k1),
                f32_to_f16_bits(2.0 * k1),
                f32_to_f16_bits(-1.0 * k1),
            ]
        );
        assert_eq!(
            read_texel(2),
            [
                f32_to_f16_bits(2.0 * k0),
                f32_to_f16_bits(0.5 * k1),
                f32_to_f16_bits(-0.5 * k1),
                f32_to_f16_bits(1.0 * k1),
            ]
        );
    }

    #[test]
    fn sdfgi_gpu_uniform_is_96_bytes_std140() {
        assert_eq!(std::mem::size_of::<SdfgiGpuUniform>(), 112);
        assert_eq!(std::mem::align_of::<SdfgiGpuUniform>(), 4);
        let disabled = SdfgiGpuUniform::disabled();
        assert_eq!(disabled.params0[0], 0.0);
    }

    #[test]
    fn async_sdfgi_baker_coalesces_and_completes_nonblocking() {
        let mut baker = AsyncSdfgiBaker::new();
        assert!(baker.poll_ready().is_none());

        let make_req = |intensity: f32| SdfgiBakeRequest {
            bounds_min: Vec3::new(-3.0, -0.5, -3.0),
            bounds_max: Vec3::new(3.0, 4.0, 3.0),
            voxel_dims: [12, 10, 12],
            probe_dims: [4, 4, 4],
            objects: build_cornell_test_objects(),
            triangle_meshes: Vec::new(),
            local_lights: Vec::new(),
            sun_dir: Vec3::new(0.6, 0.8, 0.3).normalize(),
            sun_color: Vec3::new(4.0, 3.8, 3.4),
            sky_zenith: Vec3::new(0.2, 0.4, 0.8),
            sky_horizon: Vec3::new(0.7, 0.8, 0.9),
            bounces: 1,
            rays_per_probe: 16,
            bake_cone_steps: 16,
            params: LiveSdfgiParams {
                enabled: true,
                intensity,
                ..LiveSdfgiParams::default()
            },
        };

        baker.request_bake(1, make_req(1.0), 40);
        let mut first_upload = None;
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if let Some(up) = baker.poll_ready() {
                first_upload = Some(up);
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let first = first_upload.expect("first async bake did not complete");
        assert_eq!(first.key, 1);
        assert_eq!(first.voxel_dims, [12, 10, 12]);
        assert_eq!(first.probe_dims, [4, 4, 4]);
        assert_eq!(first.sdf_r8.len(), 12 * 10 * 12);
        assert_eq!(first.radiance_rgba8.len(), 12 * 10 * 12);
        assert_eq!(first.probe_atlas_rgba16f.len(), 4 * 4 * 12 * 4);
        assert_eq!(first.uniform.params0[0], 1.0);

        baker.request_bake(2, make_req(1.2), 60);
        baker.request_bake(3, make_req(1.4), 60);
        baker.request_bake(4, make_req(1.8), 60);

        let mut latest = None;
        let deadline2 = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline2 {
            if let Some(up) = baker.poll_ready() {
                latest = Some(up);
                if latest.as_ref().is_some_and(|u| u.key == 4) {
                    break;
                }
            }
            thread::sleep(Duration::from_millis(5));
        }
        let coalesced = latest.expect("coalesced async bake did not complete");
        assert_eq!(coalesced.key, 4);
        assert!((coalesced.uniform.params0[1] - 1.8).abs() < 1e-5);
    }

    #[test]
    fn pack_probes_atlas_dilates_invalid_interior_probes_non_black() {
        let objects = vec![
            SdfObject {
                center: Vec3::new(0.0, -0.5, 0.0),
                kind: SdfPrimitiveKind::Box {
                    half_extents: Vec3::new(4.0, 0.5, 4.0),
                },
                material: SdfMaterial::diffuse(Vec3::new(0.7, 0.7, 0.7), 0.85),
            },
            SdfObject {
                center: Vec3::new(0.0, 1.0, 0.0),
                kind: SdfPrimitiveKind::Box {
                    half_extents: Vec3::new(1.5, 1.5, 1.5),
                },
                material: SdfMaterial::diffuse(Vec3::new(0.8, 0.25, 0.2), 0.8),
            },
        ];
        let volume = SdfgiVolume::build(
            Vec3::new(-3.0, -1.0, -3.0),
            Vec3::new(3.0, 3.0, 3.0),
            [16, 12, 16],
            [6, 5, 6],
            &objects,
            Vec3::new(0.4, 0.85, 0.3).normalize(),
            Vec3::splat(3.5),
            Vec3::new(0.2, 0.45, 0.9),
            Vec3::new(0.7, 0.8, 0.92),
            1,
            16,
        );
        let packed = volume.pack_probes_atlas_rgba16f();
        let count = (6 * 5 * 6) as usize;
        let mut non_zero_c0 = 0usize;
        for i in 0..count {
            let r = packed[i * 4];
            let g = packed[i * 4 + 1];
            let b = packed[i * 4 + 2];
            let a = packed[i * 4 + 3];
            assert!(a > 0);
            if r != 0 || g != 0 || b != 0 {
                non_zero_c0 += 1;
            }
        }
        assert_eq!(non_zero_c0, count);
    }

    fn build_hollow_room_mesh(min: Vec3, max: Vec3, mat: SdfMaterial) -> SdfTriangleMesh {
        let v = vec![
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
        ];
        let indices = vec![
            [0, 1, 2],
            [0, 2, 3],
            [4, 6, 5],
            [4, 7, 6],
            [0, 3, 7],
            [0, 7, 4],
            [1, 5, 6],
            [1, 6, 2],
            [0, 4, 5],
            [0, 5, 1],
            [3, 2, 6],
            [3, 6, 7],
        ];
        SdfTriangleMesh {
            vertices: v,
            indices,
            bounds_min: min,
            bounds_max: max,
            material: mat,
        }
    }

    #[test]
    fn hollow_triangle_mesh_room_stays_hollow_and_blocks_exterior_light() {
        let room = build_hollow_room_mesh(
            Vec3::new(-2.0, 0.0, -2.0),
            Vec3::new(2.0, 3.0, 2.0),
            SdfMaterial::diffuse(Vec3::new(0.8, 0.8, 0.8), 0.85),
        );
        let volume = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-3.5, -0.5, -3.5),
            Vec3::new(3.5, 4.0, 3.5),
            [28, 18, 28],
            [7, 5, 7],
            &[],
            &[room],
            &[],
            Vec3::new(0.5, 0.85, 0.25).normalize(),
            Vec3::new(8.0, 7.8, 7.4),
            Vec3::new(0.5, 0.7, 1.0),
            Vec3::new(0.85, 0.9, 0.98),
            1,
            24,
            18,
        );

        let center_dist = volume.voxels.sample_distance(Vec3::new(0.0, 1.5, 0.0));
        assert!(
            center_dist > 0.5,
            "expected hollow interior distance > 0.5, got {center_dist}"
        );

        let mut interior_valid = 0usize;
        for (pos, &val) in volume
            .probes
            .probe_positions
            .iter()
            .zip(volume.probes.probe_validity.iter())
        {
            if pos.x.abs() < 1.3 && pos.y > 0.6 && pos.y < 2.4 && pos.z.abs() < 1.3 && val > 0.5 {
                interior_valid += 1;
            }
        }
        assert!(
            interior_valid > 0,
            "expected valid probes inside hollow room"
        );

        let interior_gi = volume.sample_diffuse_gi(Vec3::new(0.0, 1.0, 0.0), Vec3::Y);
        let exterior_gi = volume.sample_diffuse_gi(Vec3::new(0.0, 3.5, 0.0), Vec3::Y);
        let int_sum = interior_gi.x + interior_gi.y + interior_gi.z;
        let ext_sum = exterior_gi.x + exterior_gi.y + exterior_gi.z;
        assert!(
            int_sum < ext_sum * 0.25,
            "expected walls to block exterior light: interior={int_sum}, exterior={ext_sum}"
        );
    }

    #[test]
    fn point_light_injects_bounce_radiance_into_interior_probes() {
        let room = build_hollow_room_mesh(
            Vec3::new(-2.0, 0.0, -2.0),
            Vec3::new(2.0, 3.0, 2.0),
            SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
        );
        let dark_vol = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 3.5, 3.0),
            [24, 16, 24],
            [6, 5, 6],
            &[],
            std::slice::from_ref(&room),
            &[],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            2,
            24,
            18,
        );
        let lamp = SdfLight {
            position: Vec3::new(0.0, 1.6, 0.0),
            color: Vec3::new(14.0, 8.0, 3.0),
            range: 6.0,
            direction: Vec3::NEG_Y,
            spot_cos_outer: -1.0,
        };
        let lit_vol = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 3.5, 3.0),
            [24, 16, 24],
            [6, 5, 6],
            &[],
            &[room],
            &[lamp],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            2,
            24,
            18,
        );

        let dark_gi = dark_vol.sample_diffuse_gi(Vec3::new(0.0, 0.8, 0.0), Vec3::Y);
        let lit_gi = lit_vol.sample_diffuse_gi(Vec3::new(0.0, 0.8, 0.0), Vec3::Y);
        let dark_sum = dark_gi.x + dark_gi.y + dark_gi.z;
        let lit_sum = lit_gi.x + lit_gi.y + lit_gi.z;
        assert!(
            lit_sum > dark_sum + 0.05,
            "expected point light bounce radiance ({lit_sum}) > dark ({dark_sum})"
        );
        assert!(
            lit_gi.x > lit_gi.z * 1.5,
            "expected warm point light tint (r={}, b={})",
            lit_gi.x,
            lit_gi.z
        );
    }

    #[test]
    fn six_presets_produce_distinct_grid_ray_and_step_counts() {
        let presets: Vec<LiveSdfgiParams> = (0..8).map(LiveSdfgiParams::from_preset).collect();
        let rays: Vec<u32> = presets.iter().map(|p| p.effective_rays_per_probe()).collect();
        let cone_steps: Vec<u32> = presets.iter().map(|p| p.effective_cone_steps()).collect();
        let bake_steps: Vec<u32> = presets
            .iter()
            .map(|p| p.effective_bake_cone_steps())
            .collect();
        let voxel_dims: Vec<[u32; 3]> = presets.iter().map(|p| p.effective_voxel_dims()).collect();
        let probe_dims: Vec<[u32; 3]> = presets.iter().map(|p| p.effective_probe_dims()).collect();

        assert_eq!(rays, vec![24, 32, 40, 48, 64, 80, 112, 160]);
        assert_eq!(cone_steps, vec![0, 0, 0, 4, 6, 8, 10, 12]);
        assert_eq!(bake_steps, vec![16, 18, 20, 22, 24, 28, 34, 42]);
        for i in 1..8 {
            assert!(voxel_dims[i][0] > voxel_dims[i - 1][0]);
            assert!(probe_dims[i][0] >= probe_dims[i - 1][0]);
            assert!(rays[i] > rays[i - 1]);
            assert!(bake_steps[i] > bake_steps[i - 1]);
        }
        assert!(probe_dims[7][0] > probe_dims[5][0]);
        for i in 4..8 {
            assert!(cone_steps[i] > cone_steps[i - 1]);
        }

        let mut custom = LiveSdfgiParams::from_preset(8);
        assert_eq!(custom.preset, 8);
        assert_eq!(custom.effective_rays_per_probe(), 48);
        assert_eq!(custom.effective_cone_steps(), 0);
        custom.glossy_reflections = true;
        assert_eq!(custom.effective_cone_steps(), 8);
        assert_eq!(custom.effective_bake_cone_steps(), 22);

        let base = SdfgiGpuUniform::disabled();
        let temp = base.with_temporal(0.65, 0.42);
        assert!((temp.params0[0] - 0.65).abs() < 1e-6);
        assert!((temp.sky_horizon[3] - 0.42).abs() < 1e-6);
    }

    #[test]
    fn sqrt_rgbm_preserves_dim_bounce_values() {
        let mut grid = SdfgiVoxelGrid::build_from_objects(
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
            [2, 2, 2],
            &[],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
        );
        grid.total_radiance[0] = Vec3::new(0.01, 0.005, 0.002);
        grid.total_radiance[1] = Vec3::ZERO;
        let packed = grid.pack_radiance_rgba8();

        let p0 = packed[0];
        assert!(p0[3] > 0, "expected non-zero alpha for 0.01 radiance");
        let a = p0[3] as f32 / 255.0;
        let scale = a * a * 16.0;
        let dec = Vec3::new(
            (p0[0] as f32 / 255.0) * scale,
            (p0[1] as f32 / 255.0) * scale,
            (p0[2] as f32 / 255.0) * scale,
        );
        assert!(
            (dec.x - 0.01).abs() < 0.002,
            "expected decoded R near 0.01, got {}",
            dec.x
        );
        assert!(
            (dec.y - 0.005).abs() < 0.001,
            "expected decoded G near 0.005, got {}",
            dec.y
        );
        assert!(
            (dec.z - 0.002).abs() < 0.001,
            "expected decoded B near 0.002, got {}",
            dec.z
        );
        assert_eq!(packed[1], [0, 0, 0, 0]);
    }

    #[test]
    fn spotlight_cone_falloff_illuminates_target_side_only() {
        let room = build_hollow_room_mesh(
            Vec3::new(-2.0, 0.0, -2.0),
            Vec3::new(2.0, 4.0, 2.0),
            SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
        );
        let spotlight = SdfLight {
            position: Vec3::new(0.0, 2.0, 0.0),
            color: Vec3::new(18.0, 18.0, 18.0),
            range: 6.0,
            direction: Vec3::NEG_Y,
            spot_cos_outer: 0.7,
        };
        let volume = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 4.5, 3.0),
            [24, 20, 24],
            [6, 6, 6],
            &[],
            &[room],
            &[spotlight],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            1,
            32,
            20,
        );

        let inside_cone_gi = volume.sample_diffuse_gi(Vec3::new(0.0, 0.7, 0.0), Vec3::NEG_Y);
        let behind_cone_gi = volume.sample_diffuse_gi(Vec3::new(0.0, 3.3, 0.0), Vec3::Y);
        let inside_sum = inside_cone_gi.x + inside_cone_gi.y + inside_cone_gi.z;
        let behind_sum = behind_cone_gi.x + behind_cone_gi.y + behind_cone_gi.z;
        assert!(
            inside_sum > 0.05,
            "expected spotlight cone indirect radiance > 0.05, got {inside_sum}"
        );
        assert!(
            inside_sum > behind_sum * 3.0,
            "expected spotlight cone radiance ({inside_sum}) >> behind-cone radiance ({behind_sum})"
        );
    }

    #[test]
    fn enclosed_dark_room_has_no_unshadowed_ambient_glow() {
        let room = build_hollow_room_mesh(
            Vec3::new(-2.0, 0.0, -2.0),
            Vec3::new(2.0, 3.0, 2.0),
            SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
        );
        let vol = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-3.0, -0.5, -3.0),
            Vec3::new(3.0, 3.5, 3.0),
            [20, 16, 20],
            [5, 4, 5],
            &[],
            std::slice::from_ref(&room),
            &[],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            2,
            24,
            16,
        );
        let irrad = vol.probes.sample_irradiance(Vec3::new(0.0, 1.0, 0.0), Vec3::Y, &vol.voxels);
        assert!(irrad.length() < 1e-4, "expected zero interior ambient glow, got {:?}", irrad);
    }

    #[test]
    fn local_light_sdf_shadow_blocks_through_wall() {
        let room = build_hollow_room_mesh(
            Vec3::new(-3.0, 0.0, -2.0),
            Vec3::new(3.0, 3.0, 2.0),
            SdfMaterial::diffuse(Vec3::new(0.85, 0.85, 0.85), 0.85),
        );
        let partition_wall = SdfObject {
            center: Vec3::new(0.0, 1.5, 0.0),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.35, 1.6, 2.1),
            },
            material: SdfMaterial::diffuse(Vec3::new(0.8, 0.8, 0.8), 0.85),
        };
        let lamp = SdfLight {
            position: Vec3::new(-1.6, 1.5, 0.0),
            color: Vec3::new(16.0, 12.0, 8.0),
            range: 8.0,
            direction: Vec3::NEG_Y,
            spot_cos_outer: -1.0,
        };
        let volume = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-4.0, -0.5, -3.0),
            Vec3::new(4.0, 3.5, 3.0),
            [32, 16, 20],
            [8, 5, 6],
            &[partition_wall],
            &[room],
            &[lamp],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            2,
            32,
            20,
        );

        let lit_gi = volume.sample_diffuse_gi(Vec3::new(-1.6, 0.8, 0.0), Vec3::Y);
        let occluded_gi = volume.sample_diffuse_gi(Vec3::new(1.6, 0.8, 0.0), Vec3::Y);
        let lit_sum = lit_gi.x + lit_gi.y + lit_gi.z;
        let occluded_sum = occluded_gi.x + occluded_gi.y + occluded_gi.z;
        assert!(
            lit_sum > 0.05,
            "expected lit-side bounce radiance > 0.05, got {lit_sum}"
        );
        assert!(
            lit_sum > occluded_sum * 4.0,
            "expected lit-side bounce radiance ({lit_sum}) >> occluded-side ({occluded_sum})"
        );
    }

    #[test]
    fn small_emissive_lamp_next_to_wall_survives_super_light_voxelization() {
        let room = build_hollow_room_mesh(
            Vec3::new(-3.0, 0.0, -3.0),
            Vec3::new(3.0, 3.0, 3.0),
            SdfMaterial::diffuse(Vec3::new(0.75, 0.75, 0.75), 0.9),
        );
        let lamp_mesh = SdfTriangleMesh {
            vertices: vec![
                Vec3::new(-0.15, 2.85, -0.15),
                Vec3::new(0.15, 2.85, -0.15),
                Vec3::new(0.15, 2.85, 0.15),
                Vec3::new(-0.15, 2.85, 0.15),
            ],
            indices: vec![[0, 1, 2], [0, 2, 3]],
            material: SdfMaterial {
                albedo: Vec3::ONE,
                roughness: 0.4,
                metallic: 0.0,
                emissive: Vec3::new(24.0, 16.0, 6.0),
            },
            bounds_min: Vec3::new(-0.15, 2.85, -0.15),
            bounds_max: Vec3::new(0.15, 2.85, 0.15),
        };
        let vol = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-8.0, -4.0, -8.0),
            Vec3::new(8.0, 8.0, 8.0),
            [24, 18, 24],
            [6, 4, 6],
            &[],
            &[room, lamp_mesh],
            &[],
            Vec3::Y,
            Vec3::ZERO,
            Vec3::ZERO,
            Vec3::ZERO,
            2,
            24,
            16,
        );
        let max_emissive = vol
            .voxels
            .total_radiance
            .iter()
            .map(|r| r.x + r.y + r.z)
            .fold(0.0_f32, f32::max);
        assert!(
            max_emissive > 1.0,
            "expected small ceiling lamp emissive splat to survive Super Light voxelization, got max {max_emissive}"
        );
    }

    #[test]
    fn enclosed_dark_room_atlas_has_full_validity_and_zero_sky_leak() {
        let room = build_hollow_room_mesh(
            Vec3::new(-2.5, 0.0, -2.5),
            Vec3::new(2.5, 3.0, 2.5),
            SdfMaterial::diffuse(Vec3::new(0.6, 0.6, 0.6), 0.9),
        );
        let vol = SdfgiVolume::build_with_meshes_and_lights(
            Vec3::new(-4.0, -1.0, -4.0),
            Vec3::new(4.0, 4.0, 4.0),
            [24, 18, 24],
            [6, 4, 6],
            &[],
            &[room],
            &[],
            Vec3::Y,
            Vec3::new(4.0, 3.8, 3.5),
            Vec3::new(0.6, 0.9, 1.5),
            Vec3::new(0.9, 0.95, 1.1),
            2,
            24,
            16,
        );
        let atlas = vol.pack_probes_atlas_rgba16f();
        let [px, py, pz] = vol.probes.dims;
        let probe_count = (px * py * pz) as usize;
        assert_eq!(atlas.len(), probe_count * 3 * 4);
        assert!(atlas.iter().all(|&bits| (bits & 0x7c00) != 0x7c00));
        let center_irrad = vol.probes.sample_irradiance(Vec3::new(0.0, 1.5, 0.0), Vec3::Y, &vol.voxels);
        assert!(
            center_irrad.length() < 0.05,
            "expected dark interior under bright outdoor sky, got {:?}",
            center_irrad
        );
    }
}
