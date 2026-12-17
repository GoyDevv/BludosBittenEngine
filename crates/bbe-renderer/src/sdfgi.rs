use bbe_core::Vec3;
use std::f32::consts::PI;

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
        sky = sky.lerp(sky_horizon * 0.25, ground_fade);
    }
    let sun_dot = d.dot(s).max(0.0);
    let sun_glow = sun_dot.powf(24.0) * 0.35 + sun_dot.powf(256.0) * 1.4;
    sky + sun_color * sun_glow
}

fn trace_scene_sun_visibility(
    objects: &[SdfObject],
    origin: Vec3,
    sun_dir: Vec3,
    max_dist: f32,
    steps: u32,
) -> f32 {
    let mut t = 0.08;
    let mut vis = 1.0_f32;
    let k = 6.0_f32;
    for _ in 0..steps {
        let p = origin + sun_dir * t;
        let d = evaluate_scene_sdf(objects, p).0;
        if d < 0.002 {
            return 0.0;
        }
        vis = vis.min((k * d / t).clamp(0.0, 1.0));
        t += d.max(0.06);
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

        let mut distances = vec![0.0_f32; count];
        let mut albedos = vec![Vec3::ZERO; count];
        let mut emissives = vec![Vec3::ZERO; count];
        let mut metallics = vec![0.0_f32; count];
        let mut direct_radiance = vec![Vec3::ZERO; count];

        let surface_band = cell_diag * 2.2;
        let sky_hemi = (sky_zenith * 0.45 + sky_horizon * 0.55) * 0.12;

        for iz in 0..nz {
            for iy in 0..ny {
                for ix in 0..nx {
                    let idx = (iz * ny + iy) * nx + ix;
                    let p = Vec3::new(
                        bounds_min.x + (ix as f32 + 0.5) * cell_size.x,
                        bounds_min.y + (iy as f32 + 0.5) * cell_size.y,
                        bounds_min.z + (iz as f32 + 0.5) * cell_size.z,
                    );
                    let (dist, nearest) = evaluate_scene_sdf(objects, p);
                    distances[idx] = dist;

                    if let Some(obj_idx) = nearest {
                        let mat = objects[obj_idx].material;
                        albedos[idx] = mat.albedo;
                        emissives[idx] = mat.emissive;
                        metallics[idx] = mat.metallic;

                        if dist.abs() <= surface_band {
                            let n = evaluate_scene_normal(objects, p, (cell_diag * 0.15).max(0.01));
                            let surface_p = p - n * dist;
                            let ndotl = n.dot(sun_n).max(0.0);
                            let sun_vis = if ndotl > 0.001 {
                                trace_scene_sun_visibility(
                                    objects,
                                    surface_p + n * 0.05,
                                    sun_n,
                                    max_shadow_dist,
                                    12,
                                )
                            } else {
                                0.0
                            };
                            let diffuse_albedo = mat.albedo * (1.0 - mat.metallic);
                            let direct_sun = diffuse_albedo * sun_color * (ndotl * sun_vis / PI);
                            let sky_ambient = diffuse_albedo * sky_hemi * (0.5 + 0.5 * n.y);
                            direct_radiance[idx] = direct_sun + sky_ambient + mat.emissive;
                        }
                    }
                }
            }
        }

        let total_radiance = direct_radiance.clone();
        Self {
            bounds_min,
            bounds_max,
            dims,
            max_encoded_distance,
            distances,
            albedos,
            emissives,
            metallics,
            direct_radiance,
            total_radiance,
        }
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
                let max_c = r.x.max(r.y.max(r.z)).max(1e-5);
                let scale = max_c.min(16.0);
                let inv = 1.0 / scale;
                [
                    ((r.x * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((r.y * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((r.z * inv).clamp(0.0, 1.0) * 255.0).round() as u8,
                    ((scale / 16.0).clamp(0.0, 1.0) * 255.0).round() as u8,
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
        let base_step = self.voxel_size().min_element().max(0.08);
        let mut occlusion = 0.0_f32;
        let mut weight = 0.52_f32;
        for i in 1..=5 {
            let t = base_step * (i as f32 * 0.85);
            let sample_p = pos + n * t;
            let d = self.sample_distance(sample_p);
            let gap = (t - d).max(0.0);
            occlusion += weight * (gap / t).clamp(0.0, 1.0);
            weight *= 0.58;
        }
        (1.0 - occlusion * 1.15).clamp(0.12, 1.0)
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
        let min_voxel = self.voxel_size().min_element().max(0.08);
        let mut t = min_voxel * 0.75;
        let mut accum_rad = Vec3::ZERO;
        let mut accum_alpha = 0.0_f32;

        for _ in 0..max_steps {
            if t > max_dist || accum_alpha > 0.96 {
                break;
            }
            let p = origin + d_norm * t;
            if !self.contains(p) {
                break;
            }
            let dist = self.sample_distance(p);
            let cone_r = (t * cone_tan).max(min_voxel * 0.35);

            if dist < cone_r {
                let coverage = ((cone_r - dist) / (cone_r * 1.65)).clamp(0.0, 1.0);
                let sample_pos = p - d_norm * dist.clamp(-cone_r, cone_r);
                let rad = self.sample_radiance(sample_pos);
                let contrib = (1.0 - accum_alpha) * coverage;
                accum_rad += rad * contrib;
                accum_alpha += contrib;
            }

            let step = dist.max(cone_r * 0.72).max(min_voxel * 0.45);
            t += step;
        }

        if accum_alpha < 0.99 {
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
}

#[derive(Clone, Debug)]
pub struct SdfgiProbeGrid {
    pub bounds_min: Vec3,
    pub bounds_max: Vec3,
    pub dims: [u32; 3],
    pub probes: Vec<SdfgiShL1>,
    pub probe_positions: Vec<Vec3>,
    pub probe_validity: Vec<f32>,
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
        Self {
            bounds_min,
            bounds_max,
            dims,
            probes: vec![SdfgiShL1::zero(); count],
            probe_positions,
            probe_validity: vec![1.0; count],
        }
    }

    pub fn gpu_memory_bytes(&self) -> usize {
        self.probes.len() * 32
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
        sky_fn: &F,
    ) where
        F: Fn(Vec3) -> Vec3,
    {
        let bounces = bounces.max(1);
        let rays = rays_per_probe.max(16);
        let solid_angle = (4.0 * PI) / rays as f32;
        let golden_angle = PI * (3.0 - 5.0_f32.sqrt());
        let cone_tan = (4.0 * PI / rays as f32).sqrt() * 0.55;
        let max_dist = (voxels.bounds_max - voxels.bounds_min).length();
        let vs = voxels.voxel_size();
        let cell_diag = vs.length();
        let surface_band = cell_diag * 2.2;
        let min_voxel = vs.min_element().max(0.08);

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
            if d < min_voxel * 0.35 {
                let grad = voxels.sample_gradient(p);
                if grad.length_squared() > 0.01 && d > -cell_diag * 1.25 {
                    p += grad * (min_voxel * 0.45 - d);
                }
            }
            let d_after = voxels.sample_distance(p);
            adjusted_positions[i] = p;
            self.probe_validity[i] = if d_after < -min_voxel * 0.15 {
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
                                        voxels.direct_radiance[idx] + diffuse_albedo * (irrad / PI);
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
                    let rad = voxels.trace_cone(origin, dir, cone_tan, max_dist, 18, sky_fn);
                    sh.add_sample(dir, rad, solid_angle);
                }
                next_probes[i] = sh;
            }
            self.probes = next_probes;
        }
    }

    pub fn sample_irradiance(&self, pos: Vec3, normal: Vec3, voxels: &SdfgiVoxelGrid) -> Vec3 {
        let n = normal.normalize_or_zero();
        let spacing = self.probe_spacing();
        let bias = spacing.min_element() * 0.22;
        let biased = pos + n * bias;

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

        let mut accum = Vec3::ZERO;
        let mut weight_sum = 0.0_f32;
        let mut fallback_accum = Vec3::ZERO;
        let mut fallback_weight = 0.0_f32;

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
                    let dir_to_probe = if dist > 1e-4 {
                        to_probe / dist
                    } else {
                        n
                    };

                    let wrap = ((dir_to_probe.dot(n) + 1.0) * 0.5).clamp(0.05, 1.0);
                    let backface_w = wrap * wrap;

                    let mid = biased.lerp(probe_pos, 0.5);
                    let mid_d = voxels.sample_distance(mid);
                    let vis_w = if mid_d < 0.0 {
                        0.03
                    } else {
                        (mid_d / (spacing.min_element() * 0.35)).clamp(0.15, 1.0)
                    };

                    let irrad = self.probes[p_idx].evaluate_irradiance(n);
                    let w = trilinear * backface_w * vis_w * validity;
                    accum += irrad * w;
                    weight_sum += w;

                    let fw = trilinear * validity;
                    fallback_accum += irrad * fw;
                    fallback_weight += fw;
                }
            }
        }

        if weight_sum > 1e-5 {
            accum / weight_sum
        } else if fallback_weight > 1e-5 {
            fallback_accum / fallback_weight
        } else {
            Vec3::ZERO
        }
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
        let mut voxels = SdfgiVoxelGrid::build_from_objects(
            bounds_min,
            bounds_max,
            voxel_dims,
            objects,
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
        probes.bake_bounces(&mut voxels, bounces, rays_per_probe, &sky_fn);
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
        let irrad = self.probes.sample_irradiance(pos, normal, &self.voxels);
        let ao = self.voxels.compute_sdf_ao(pos, normal);
        irrad * ao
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
        let cone_tan = (rough * rough * 1.15).max(0.035);
        let max_dist = (self.voxels.bounds_max - self.voxels.bounds_min).length();
        let origin = pos + n * (self.voxels.voxel_size().min_element() * 0.55);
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
            .trace_cone(origin, refl, cone_tan, max_dist, 14, &sky_fn);
        let diffuse_fallback = self.probes.sample_irradiance(pos, refl, &self.voxels) / PI;
        let rough_blend = ((rough - 0.55) / 0.45).clamp(0.0, 1.0);
        cone_rad.lerp(diffuse_fallback, rough_blend * 0.65)
    }

    pub fn gpu_memory_bytes(&self) -> usize {
        self.voxels.gpu_memory_bytes() + self.probes.gpu_memory_bytes()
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
    return packed.rgb * (packed.a * 16.0);
}

fn sdfgi_sample_ao(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let base_step = max(sdfgi.voxel_meta.y, 0.08);
    var occlusion: f32 = 0.0;
    var weight: f32 = 0.52;
    for (var i: i32 = 1; i <= 5; i = i + 1) {
        let t = base_step * (f32(i) * 0.85);
        let d = sdfgi_sample_distance(world_pos + normal * t);
        let gap = max(t - d, 0.0);
        occlusion = occlusion + weight * clamp(gap / t, 0.0, 1.0);
        weight = weight * 0.58;
    }
    return clamp(1.0 - occlusion * 1.15, 0.12, 1.0);
}

fn sdfgi_sample_diffuse(world_pos: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let biased = world_pos + n * sdfgi.voxel_meta.z;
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
    let cone_tan = max(rough * rough * 1.15, 0.035);
    let min_step = max(sdfgi.voxel_meta.y, 0.08);
    var t: f32 = min_step * 0.8;
    var accum_rad: vec3<f32> = vec3<f32>(0.0);
    var accum_alpha: f32 = 0.0;
    let max_dist = sdfgi.voxel_meta.w;
    for (var step: i32 = 0; step < 8; step = step + 1) {
        if (t > max_dist || accum_alpha > 0.96) {
            break;
        }
        let p = world_pos + n * (min_step * 0.5) + refl * t;
        let dist = sdfgi_sample_distance(p);
        let cone_r = max(t * cone_tan, min_step * 0.35);
        if (dist < cone_r) {
            let coverage = clamp((cone_r - dist) / (cone_r * 1.65), 0.0, 1.0);
            let rad = sdfgi_sample_radiance(p);
            let contrib = (1.0 - accum_alpha) * coverage;
            accum_rad = accum_rad + rad * contrib;
            accum_alpha = accum_alpha + contrib;
        }
        t = t + max(max(dist, cone_r * 0.72), min_step * 0.5);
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
            ao_corner < ao_open - 0.1,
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
}
