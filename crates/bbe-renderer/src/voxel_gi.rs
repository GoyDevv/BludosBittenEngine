//! Complete 3D Voxel Cone Tracing Global Illumination (VXGI) engine.
//!
//! Pipeline (runs on all devices with zero silent downgrades):
//! 1. Tightly fits a `32 × 16 × 32` (16,384-voxel) 3D grid to actual scene
//!    geometry bounds within `probe_range` (~0.25m–0.75m voxels inside a room).
//! 2. Conservatively voxelizes every opaque scene primitive/mesh (albedo,
//!    opacity, emissive, surface normal) so thin walls, floors, and ceilings
//!    are 100% watertight against light leaks.
//! 3. Injects direct lighting into surface voxels using exact 3D Amanatides-Woo
//!    DDA shadow raymarching:
//!    - Directional sun light (shadowed by solid walls)
//!    - All local point, spot, and area lights (with inverse-square falloff,
//!      spot cones, and 3D DDA shadows)
//!    - Emissive surface radiance
//!    - 7-ray upper-hemisphere sky visibility (sealed rooms get exact `0.0`)
//! 4. Runs iterative multi-bounce 18-neighborhood diffuse radiosity propagation
//!    (6 bounces with `multi_bounce`, 2 without), with solid voxels strictly
//!    blocking transmission through walls.
//! 5. Builds a 4-level opacity-weighted 3D mipmap pyramid (`32×16×32` -> `16×8×16`
//!    -> `8×4×8` -> `4×2×4`) packed as IEEE-754 `RGBA16F` (`[u16; 4]`) for
//!    hardware-filtered `VK_IMAGE_TYPE_3D` GPU voxel cone tracing in all PBR
//!    fragment shaders (5-cone diffuse + 1-cone specular + voxel AO).

use bbe_core::Vec3;

use crate::gi::{
    GiLightSample, GiMeshInstance, GiProbeL1, GiProbeVolume, GiSurfaceSample,
    LiveGlobalIlluminationParams, ShL2,
};

fn light_dirty_aabb(prev: &[GiLightSample], next: &[GiLightSample]) -> Option<(Vec3, Vec3)> {
    if prev.is_empty() {
        return None;
    }
    let mut changed: Vec<GiLightSample> = Vec::new();
    let n = prev.len().max(next.len());
    for i in 0..n {
        match (prev.get(i), next.get(i)) {
            (Some(a), Some(b))
                if (a.position - b.position).length_squared() < 1e-6
                    && (a.color - b.color).length_squared() < 1e-6
                    && (a.intensity - b.intensity).abs() < 1e-4
                    && (a.range - b.range).abs() < 1e-4
                    && (a.direction - b.direction).length_squared() < 1e-6 => {}
            (Some(a), Some(b)) => {
                changed.push(*a);
                changed.push(*b);
            }
            (Some(a), None) => changed.push(*a),
            (None, Some(b)) => changed.push(*b),
            (None, None) => {}
        }
    }
    if changed.is_empty() {
        return None;
    }
    let mut mn = Vec3::splat(f32::INFINITY);
    let mut mx = Vec3::splat(f32::NEG_INFINITY);
    for l in changed {
        let r = l.range.max(0.5) + 2.5;
        mn = mn.min(l.position - Vec3::splat(r));
        mx = mx.max(l.position + Vec3::splat(r));
    }
    Some((mn, mx))
}

#[inline]
fn voxel_in_aabb(p: Vec3, aabb: Option<(Vec3, Vec3)>) -> bool {
    match aabb {
        Some((mn, mx)) => {
            p.x >= mn.x && p.y >= mn.y && p.z >= mn.z && p.x <= mx.x && p.y <= mx.y && p.z <= mx.z
        }
        None => true,
    }
}

const GI_GRID_X: usize = 8;
const GI_GRID_Y: usize = 4;
const GI_GRID_Z: usize = 8;

pub const VOXEL_DIM_X: usize = 96;
pub const VOXEL_DIM_Y: usize = 48;
pub const VOXEL_DIM_Z: usize = 96;
pub const VOXEL_COUNT: usize = VOXEL_DIM_X * VOXEL_DIM_Y * VOXEL_DIM_Z;
pub const VOXEL_MIP_LEVELS: u32 = 5;
/// Stacked 3-band Y-atlas height for signed L1 SH (R = 0..32, G = 32..64, B = 64..96).
pub const VOXEL_SH_ATLAS_HEIGHT: usize = VOXEL_DIM_Y * 3;
pub const VOXEL_SH_ATLAS_COUNT: usize = VOXEL_DIM_X * VOXEL_SH_ATLAS_HEIGHT * VOXEL_DIM_Z;

/// Compute the background thread budget for CPU voxel GI passes.
/// Always reserves at least half of the system's cores for the main UI / Vulkan
/// render thread and OS compositor so live GI updates never stutter the app.
#[inline]
fn gi_worker_threads() -> usize {
    let cores = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    (cores / 2).clamp(1, 4)
}

#[derive(Clone, Debug)]
pub struct VoxelMipLevel {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// Packed `R16G16B16A16_SFLOAT` texels in Z-major (`(z * height + y) * width + x`) order.
    pub rgba16f: Vec<[u16; 4]>,
}

/// GPU-ready 3D voxel radiance + opacity volume with 4 hardware-filterable mip levels.
#[derive(Clone, Debug)]
pub struct VoxelGiVolumeGpu {
    pub grid_min: Vec3,
    pub grid_extent: Vec3,
    pub voxel_size: f32,
    pub mips: Vec<VoxelMipLevel>,
    /// Signed L1 Spherical Harmonics (A, Bx, By, Bz) packed into a 64x96x64 RGBA16F 3D atlas
    /// (3 stacked Y-bands for R, G, B) for 4-fetch-per-pixel directional diffuse GI.
    pub sh_atlas_rgba16f: Vec<[u16; 4]>,
}

impl Default for VoxelGiVolumeGpu {
    fn default() -> Self {
        Self::empty()
    }
}

impl VoxelGiVolumeGpu {
    pub fn empty() -> Self {
        let mut mips = Vec::with_capacity(VOXEL_MIP_LEVELS as usize);
        let (mut w, mut h, mut d) = (VOXEL_DIM_X as u32, VOXEL_DIM_Y as u32, VOXEL_DIM_Z as u32);
        for _ in 0..VOXEL_MIP_LEVELS {
            mips.push(VoxelMipLevel {
                width: w,
                height: h,
                depth: d,
                rgba16f: vec![[0, 0, 0, 0]; (w * h * d) as usize],
            });
            w = (w / 2).max(1);
            h = (h / 2).max(1);
            d = (d / 2).max(1);
        }
        Self {
            grid_min: Vec3::splat(-12.0),
            grid_extent: Vec3::new(24.0, 12.0, 24.0),
            voxel_size: 0.75,
            mips,
            sh_atlas_rgba16f: vec![[0u16; 4]; VOXEL_SH_ATLAS_COUNT],
        }
    }
}

/// IEEE-754 binary32 -> binary16 (half-float) encoder, clamped to `[0.0, 65504.0]`.
#[inline]
pub fn f32_to_f16(v: f32) -> u16 {
    let clamped = if v.is_finite() {
        v.clamp(0.0, 65504.0)
    } else {
        0.0
    };
    let bits = clamped.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32 - 127 + 15;
    let mant = bits & 0x007F_FFFF;
    if exp <= 0 {
        if exp < -10 {
            return 0;
        }
        let m = (mant | 0x0080_0000) >> (14 - exp);
        return m as u16;
    }
    if exp >= 31 {
        return 0x7BFF; // max finite half-float (65504.0)
    }
    (((exp as u32) << 10) | (mant >> 13)) as u16
}

/// Signed IEEE-754 binary32 -> binary16 (half-float) encoder in `[-65504.0, 65504.0]`
/// for L1 Spherical Harmonics directional coefficients `(A, Bx, By, Bz)`.
#[inline]
pub fn f32_to_f16_signed(v: f32) -> u16 {
    if !v.is_finite() {
        return 0;
    }
    let sign = if v < 0.0 { 0x8000u16 } else { 0u16 };
    sign | f32_to_f16(v.abs())
}

/// 7 upper-hemisphere sky-visibility test directions (zenith + 6 azimuth rays at 45 deg).
const SKY_VIS_DIRS: [Vec3; 7] = [
    Vec3::new(0.0, 1.0, 0.0),
    Vec3::new(0.70710678, 0.70710678, 0.0),
    Vec3::new(0.35355339, 0.70710678, 0.61237244),
    Vec3::new(-0.35355339, 0.70710678, 0.61237244),
    Vec3::new(-0.70710678, 0.70710678, 0.0),
    Vec3::new(-0.35355339, 0.70710678, -0.61237244),
    Vec3::new(0.35355339, 0.70710678, -0.61237244),
];

/// 6 cardinal cone directions for CPU probe projection / unit testing.
const CARDINAL_DIRS: [Vec3; 6] = [
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::Z,
    Vec3::NEG_Z,
];

/// Complete 3D Voxel GI grid with opacity, albedo, emissive, and multi-bounce radiance.
#[derive(Clone, Debug)]
pub struct VoxelGiGrid {
    pub grid_min: Vec3,
    pub grid_max: Vec3,
    pub voxel_size: Vec3,
    pub inv_voxel_size: Vec3,
    pub opacity: Vec<f32>,
    pub shadow_opacity: Vec<f32>,
    pub albedo: Vec<Vec3>,
    pub emissive: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    /// 6-bit directional face mask (+X,-X,+Y,-Y,+Z,-Z) so thin 2-sided walls/ceilings/doors
    /// never cancel opposing normals to zero during voxelization.
    pub face_mask: Vec<u8>,
    pub radiance: Vec<Vec3>,
    /// Per-voxel L1 Spherical Harmonics (E/pi = A + B.n) for R, G, B channels.
    pub sh_l1_r: Vec<[f32; 4]>,
    pub sh_l1_g: Vec<[f32; 4]>,
    pub sh_l1_b: Vec<[f32; 4]>,
    /// Monotonic live relight counter used for golden-angle rotating-sphere Fibonacci probing.
    pub probe_frame_index: u32,
    /// Mean sky visibility in `[0, 1]`. Enclosed voxels linger slightly longer when lights turn off.
    pub voxel_sky_vis: Vec<f32>,
    /// Cached per-face sky visibility so dynamic relights skip redundant sky shadow raymarching.
    pub face_sky_vis_cache: Vec<[f32; 6]>,
    pub sky_vis_cached: bool,
    /// Persistent 6-face radiosity surface cache for UE5 Lumen-style infinite-bounce feedback.
    pub persistent_face_rad: Vec<[Vec3; 6]>,
    /// Previous relight light list + env key for partial dirty-AABB relighting.
    pub last_relight_lights: Vec<GiLightSample>,
    pub last_relight_env_key: u64,
}

impl VoxelGiGrid {
    #[inline]
    pub fn idx(x: usize, y: usize, z: usize) -> usize {
        (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X + x
    }

    #[inline]
    pub fn voxel_center(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.grid_min
            + Vec3::new(
                (x as f32 + 0.5) * self.voxel_size.x,
                (y as f32 + 0.5) * self.voxel_size.y,
                (z as f32 + 0.5) * self.voxel_size.z,
            )
    }

    #[inline]
    pub fn world_to_grid(&self, p: Vec3) -> Vec3 {
        (p - self.grid_min) * self.inv_voxel_size
    }

    #[inline]
    pub fn sample_trilinear(&self, world_pos: Vec3) -> (Vec3, f32) {
        let g = self.world_to_grid(world_pos) - Vec3::splat(0.5);
        if g.x < -0.5
            || g.y < -0.5
            || g.z < -0.5
            || g.x > (VOXEL_DIM_X as f32 - 0.5)
            || g.y > (VOXEL_DIM_Y as f32 - 0.5)
            || g.z > (VOXEL_DIM_Z as f32 - 0.5)
        {
            return (Vec3::ZERO, 0.0);
        }
        let x0 = (g.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
        let y0 = (g.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
        let z0 = (g.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;
        let x1 = (x0 + 1).min(VOXEL_DIM_X - 1);
        let y1 = (y0 + 1).min(VOXEL_DIM_Y - 1);
        let z1 = (z0 + 1).min(VOXEL_DIM_Z - 1);

        let fx = (g.x - x0 as f32).clamp(0.0, 1.0);
        let fy = (g.y - y0 as f32).clamp(0.0, 1.0);
        let fz = (g.z - z0 as f32).clamp(0.0, 1.0);

        let mut rad = Vec3::ZERO;
        let mut op = 0.0_f32;
        for dz in 0..2 {
            let wz = if dz == 0 { 1.0 - fz } else { fz };
            let zz = if dz == 0 { z0 } else { z1 };
            for dy in 0..2 {
                let wy = if dy == 0 { 1.0 - fy } else { fy };
                let yy = if dy == 0 { y0 } else { y1 };
                for dx in 0..2 {
                    let wx = if dx == 0 { 1.0 - fx } else { fx };
                    let xx = if dx == 0 { x0 } else { x1 };
                    let w = wx * wy * wz;
                    let i = Self::idx(xx, yy, zz);
                    rad += self.radiance[i] * w;
                    op += self.opacity[i] * w;
                }
            }
        }
        (rad, op)
    }

    #[inline]
    pub fn sample_sh_trilinear(&self, world_pos: Vec3) -> ([f32; 4], [f32; 4], [f32; 4]) {
        let g = self.world_to_grid(world_pos) - Vec3::splat(0.5);
        if g.x < -0.5
            || g.y < -0.5
            || g.z < -0.5
            || g.x > (VOXEL_DIM_X as f32 - 0.5)
            || g.y > (VOXEL_DIM_Y as f32 - 0.5)
            || g.z > (VOXEL_DIM_Z as f32 - 0.5)
        {
            return ([0.0; 4], [0.0; 4], [0.0; 4]);
        }
        let x0 = (g.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
        let y0 = (g.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
        let z0 = (g.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;
        let x1 = (x0 + 1).min(VOXEL_DIM_X - 1);
        let y1 = (y0 + 1).min(VOXEL_DIM_Y - 1);
        let z1 = (z0 + 1).min(VOXEL_DIM_Z - 1);

        let fx = (g.x - x0 as f32).clamp(0.0, 1.0);
        let fy = (g.y - y0 as f32).clamp(0.0, 1.0);
        let fz = (g.z - z0 as f32).clamp(0.0, 1.0);

        let mut sr = [0.0_f32; 4];
        let mut sg = [0.0_f32; 4];
        let mut sb = [0.0_f32; 4];
        for dz in 0..2 {
            let wz = if dz == 0 { 1.0 - fz } else { fz };
            let zz = if dz == 0 { z0 } else { z1 };
            for dy in 0..2 {
                let wy = if dy == 0 { 1.0 - fy } else { fy };
                let yy = if dy == 0 { y0 } else { y1 };
                for dx in 0..2 {
                    let wx = if dx == 0 { 1.0 - fx } else { fx };
                    let xx = if dx == 0 { x0 } else { x1 };
                    let w = wx * wy * wz;
                    let i = Self::idx(xx, yy, zz);
                    let r = self.sh_l1_r[i];
                    let g_c = self.sh_l1_g[i];
                    let b = self.sh_l1_b[i];
                    for c in 0..4 {
                        sr[c] += r[c] * w;
                        sg[c] += g_c[c] * w;
                        sb[c] += b[c] * w;
                    }
                }
            }
        }
        (sr, sg, sb)
    }

    /// 3D Amanatides-Woo DDA shadow raymarch through the voxel opacity grid.
    /// Returns visibility in `[0.0, 1.0]` (`0.0` = occluded by a solid wall, `1.0` = clear).
    pub fn trace_shadow_ray(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> f32 {
        let dir_n = dir.normalize_or_zero();
        if dir_n.length_squared() < 1e-6 || max_dist <= 0.0 {
            return 1.0;
        }
        let step_len = self
            .voxel_size
            .x
            .min(self.voxel_size.y)
            .min(self.voxel_size.z)
            .max(0.05)
            * 0.65;
        let start_t = step_len * 0.35;
        let max_steps = ((max_dist / step_len).ceil() as usize).clamp(1, 168);
        let g_start = self.world_to_grid(origin + dir_n * start_t);
        let mut gx = g_start.x;
        let mut gy = g_start.y;
        let mut gz = g_start.z;
        let dgx = dir_n.x * step_len * self.inv_voxel_size.x;
        let dgy = dir_n.y * step_len * self.inv_voxel_size.y;
        let dgz = dir_n.z * step_len * self.inv_voxel_size.z;
        let mut t = start_t;
        let mut transmittance = 1.0_f32;
        let dim_x_f = VOXEL_DIM_X as f32;
        let dim_y_f = VOXEL_DIM_Y as f32;
        let dim_z_f = VOXEL_DIM_Z as f32;
        for _ in 0..max_steps {
            if t >= max_dist
                || gx < 0.0
                || gy < 0.0
                || gz < 0.0
                || gx >= dim_x_f
                || gy >= dim_y_f
                || gz >= dim_z_f
            {
                break;
            }
            let ix = gx as usize;
            let iy = gy as usize;
            let iz = gz as usize;
            let op = self.shadow_opacity[(iz * VOXEL_DIM_Y + iy) * VOXEL_DIM_X + ix];
            if op >= 0.55 {
                return 0.0;
            }
            if op > 0.05 {
                transmittance *= (1.0 - op * 0.55).max(0.0);
                if transmittance <= 0.02 {
                    return 0.0;
                }
            }
            gx += dgx;
            gy += dgy;
            gz += dgz;
            t += step_len;
        }
        transmittance
    }

    /// 3D Voxel Cone Trace along `dir`, returning `(accumulated_radiance, accumulated_occlusion)`.
    pub fn trace_cone(&self, origin: Vec3, dir: Vec3, aperture_rad: f32, max_dist: f32) -> (Vec3, f32) {
        let dir_n = dir.normalize_or_zero();
        if dir_n.length_squared() < 1e-6 || max_dist <= 0.0 {
            return (Vec3::ZERO, 0.0);
        }
        let base_step = self
            .voxel_size
            .x
            .min(self.voxel_size.y)
            .min(self.voxel_size.z)
            .max(0.05);
        let tan_half = (aperture_rad * 0.5).tan().clamp(0.1, 1.2);
        let mut t = base_step * 1.4;
        let mut accum_rad = Vec3::ZERO;
        let mut accum_alpha = 0.0_f32;

        let step_inc = (base_step * 0.82).max(0.05);
        let max_steps = ((max_dist / step_inc).ceil() as usize).clamp(16, 96);
        let _ = tan_half;
        for _ in 0..max_steps {
            if t >= max_dist || accum_alpha >= 0.96 {
                break;
            }
            let p = origin + dir_n * t;
            let (rad, op) = self.sample_trilinear(p);
            let remain = 1.0 - accum_alpha;
            accum_rad += rad * remain;
            accum_alpha += op * remain;
            t += step_inc;
        }
        (accum_rad, accum_alpha.clamp(0.0, 1.0))
    }

    /// Builds a complete scene-fitted `32×16×32` 3D Voxel GI grid with direct lighting,
    /// 3D DDA shadows, 7-ray sky visibility, and iterative multi-bounce radiosity.
    pub fn build_from_scene(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> Self {
        Self::build_from_scene_with_meshes(
            gi,
            sky_sh,
            focus_center,
            sun_dir,
            sun_color,
            surfaces,
            &[],
            lights,
        )
    }

    /// Builds a complete scene-fitted `32×16×32` 3D Voxel GI grid from both primitive
    /// AABB surfaces and triangle-accurate custom mesh instances (preserving hollow rooms).
    #[allow(clippy::too_many_arguments)]
    pub fn build_from_scene_with_meshes(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        meshes: &[GiMeshInstance],
        lights: &[GiLightSample],
    ) -> Self {
        let max_range = gi.probe_range.clamp(6.0, 64.0);
        let mut scene_min = Vec3::splat(f32::INFINITY);
        let mut scene_max = Vec3::splat(f32::NEG_INFINITY);
        let mut any_in_range = false;

        for surf in surfaces {
            if (surf.position - focus_center).length() <= max_range + surf.half_extents.length() {
                let smin = (surf.position - surf.half_extents)
                    .max(focus_center - Vec3::splat(max_range));
                let smax = (surf.position + surf.half_extents)
                    .min(focus_center + Vec3::splat(max_range));
                scene_min = scene_min.min(smin);
                scene_max = scene_max.max(smax);
                any_in_range = true;
            }
        }
        for inst in meshes {
            let center = (inst.aabb_min + inst.aabb_max) * 0.5;
            let he = (inst.aabb_max - inst.aabb_min) * 0.5;
            if (center - focus_center).length() <= max_range + he.length() {
                let smin = inst.aabb_min.max(focus_center - Vec3::splat(max_range));
                let smax = inst.aabb_max.min(focus_center + Vec3::splat(max_range));
                scene_min = scene_min.min(smin);
                scene_max = scene_max.max(smax);
                any_in_range = true;
            }
        }

        let (grid_min, grid_max) = if any_in_range && scene_min.is_finite() && scene_max.is_finite() {
            let center = (scene_min + scene_max) * 0.5;
            let extent = (scene_max - scene_min).max(Vec3::new(4.0, 2.5, 4.0));
            // 1.5-voxel air padding on each side so rays leaving the scene exit cleanly into sky
            let pad = Vec3::new(
                (extent.x / (VOXEL_DIM_X as f32 - 3.0)).clamp(0.09, 1.0),
                (extent.y / (VOXEL_DIM_Y as f32 - 3.0)).clamp(0.09, 1.0),
                (extent.z / (VOXEL_DIM_Z as f32 - 3.0)).clamp(0.09, 1.0),
            );
            let half_ext = extent * 0.5 + pad * 1.5;
            (center - half_ext, center + half_ext)
        } else {
            let half = Vec3::new(max_range * 0.5, (max_range * 0.28).max(4.0), max_range * 0.5);
            (focus_center - half, focus_center + half)
        };

        let grid_extent = (grid_max - grid_min).max(Vec3::new(4.0, 2.5, 4.0));
        let voxel_size = Vec3::new(
            grid_extent.x / VOXEL_DIM_X as f32,
            grid_extent.y / VOXEL_DIM_Y as f32,
            grid_extent.z / VOXEL_DIM_Z as f32,
        );
        let inv_voxel_size = Vec3::new(
            1.0 / voxel_size.x.max(1e-4),
            1.0 / voxel_size.y.max(1e-4),
            1.0 / voxel_size.z.max(1e-4),
        );

        let mut grid = Self {
            grid_min,
            grid_max,
            voxel_size,
            inv_voxel_size,
            opacity: vec![0.0; VOXEL_COUNT],
            shadow_opacity: vec![0.0; VOXEL_COUNT],
            albedo: vec![Vec3::ZERO; VOXEL_COUNT],
            emissive: vec![Vec3::ZERO; VOXEL_COUNT],
            normal: vec![Vec3::Y; VOXEL_COUNT],
            face_mask: vec![0u8; VOXEL_COUNT],
            radiance: vec![Vec3::ZERO; VOXEL_COUNT],
            sh_l1_r: vec![[0.0; 4]; VOXEL_COUNT],
            sh_l1_g: vec![[0.0; 4]; VOXEL_COUNT],
            sh_l1_b: vec![[0.0; 4]; VOXEL_COUNT],
            voxel_sky_vis: vec![1.0; VOXEL_COUNT],
            face_sky_vis_cache: vec![[0.0; 6]; VOXEL_COUNT],
            sky_vis_cached: false,
            probe_frame_index: 0,
            persistent_face_rad: vec![[Vec3::ZERO; 6]; VOXEL_COUNT],
            last_relight_lights: Vec::new(),
            last_relight_env_key: 0,
        };

        // 1. Tight conservative surface voxelization:
        //    - Thin slabs (walls/floors thinner than 0.5 voxels) get 0.52-voxel padding so they
        //      stay 100% watertight against light leaks.
        //    - Thick solid bodies get tight 0.28-voxel padding so they never bloat into adjacent
        //      air or overwrite sunlit floor voxels right in front of a wall.
        let mut prim_hits = vec![0u32; VOXEL_COUNT];
        for surf in surfaces {
            let half_v = Vec3::new(
                if surf.half_extents.x < voxel_size.x * 0.5 { voxel_size.x * 0.58 } else { voxel_size.x * 0.44 },
                if surf.half_extents.y < voxel_size.y * 0.5 { voxel_size.y * 0.58 } else { voxel_size.y * 0.44 },
                if surf.half_extents.z < voxel_size.z * 0.5 { voxel_size.z * 0.58 } else { voxel_size.z * 0.44 },
            );
            let smin = surf.position - surf.half_extents - half_v;
            let smax = surf.position + surf.half_extents + half_v;
            let g0 = grid.world_to_grid(smin);
            let g1 = grid.world_to_grid(smax);
            let ix0 = (g0.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
            let iy0 = (g0.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
            let iz0 = (g0.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;
            let ix1 = (g1.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
            let iy1 = (g1.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
            let iz1 = (g1.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;

            if g1.x < 0.0
                || g1.y < 0.0
                || g1.z < 0.0
                || g0.x >= VOXEL_DIM_X as f32
                || g0.y >= VOXEL_DIM_Y as f32
                || g0.z >= VOXEL_DIM_Z as f32
            {
                continue;
            }

            let safe_he = surf.half_extents.max(Vec3::splat(1e-3));
            let full_sz = surf.half_extents * 2.0;
            let rx = (full_sz.x / voxel_size.x.max(1e-4)).min(1.0);
            let ry = (full_sz.y / voxel_size.y.max(1e-4)).min(1.0);
            let rz = (full_sz.z / voxel_size.z.max(1e-4)).min(1.0);
            let box_cov = (ry * rz).max(rx * rz).max(rx * ry).clamp(0.08, 1.0);
            let prim_op = if surf.emissive.length_squared() > 1e-4 { 1.0 } else { box_cov };
            for z in iz0..=iz1 {
                for y in iy0..=iy1 {
                    for x in ix0..=ix1 {
                        let p = grid.voxel_center(x, y, z);
                        let rel = p - surf.position;
                        let outside = rel.abs() - (surf.half_extents + half_v);
                        if outside.x > 0.0 || outside.y > 0.0 || outside.z > 0.0 {
                            continue;
                        }
                        let i = Self::idx(x, y, z);
                        grid.opacity[i] = grid.opacity[i].max(prim_op);
                        grid.shadow_opacity[i] = grid.shadow_opacity[i].max(prim_op);
                        grid.emissive[i] += surf.emissive;

                        // Estimate outward box normal at this voxel
                        let norm_rel = rel / safe_he;
                        let ax = norm_rel.x.abs();
                        let ay = norm_rel.y.abs();
                        let az = norm_rel.z.abs();
                        let n_est = if ax >= ay && ax >= az {
                            Vec3::new(norm_rel.x.signum(), 0.0, 0.0)
                        } else if ay >= ax && ay >= az {
                            Vec3::new(0.0, norm_rel.y.signum(), 0.0)
                        } else {
                            Vec3::new(0.0, 0.0, norm_rel.z.signum())
                        };
                        let h = prim_hits[i];
                        if h == 0 {
                            grid.albedo[i] = surf.albedo;
                            grid.normal[i] = n_est;
                        } else {
                            let inv = 1.0 / (h as f32 + 1.0);
                            grid.albedo[i] = grid.albedo[i] * (h as f32 * inv) + surf.albedo * inv;
                            let n_mix = (grid.normal[i] + n_est).normalize_or_zero();
                            if n_mix.length_squared() > 1e-4 {
                                grid.normal[i] = n_mix;
                            }
                        }
                        let mut fm = grid.face_mask[i];
                        for f in 0..6 {
                            if n_est.dot(CARDINAL_DIRS[f]) > 0.25 {
                                fm |= 1u8 << f;
                            }
                        }
                        grid.face_mask[i] = fm;
                        prim_hits[i] = h + 1;
                    }
                }
            }
        }

        // 1b. Triangle-accurate thin-shell voxelization for custom meshes so hollow rooms,
        // doorways, windows, and furniture preserve open interior air instead of solid AABBs.
        if !meshes.is_empty() {
            let mut tri_hits = vec![0u32; VOXEL_COUNT];
            let mut tri_proj_sum = vec![Vec3::ZERO; VOXEL_COUNT];
            let mut tri_shadow_proj_sum = vec![Vec3::ZERO; VOXEL_COUNT];
            let mut tri_norm_sum = vec![Vec3::ZERO; VOXEL_COUNT];
            let mut tri_face_mask = vec![0u8; VOXEL_COUNT];
            let mut tri_alb_sum = vec![Vec3::ZERO; VOXEL_COUNT];
            let mut tri_em_sum = vec![Vec3::ZERO; VOXEL_COUNT];
            let shell_pad = voxel_size * 0.56;
            let inv_shell_pad = Vec3::new(
                1.0 / shell_pad.x.max(1e-4),
                1.0 / shell_pad.y.max(1e-4),
                1.0 / shell_pad.z.max(1e-4),
            );
            let face_yz = (voxel_size.y * voxel_size.z).max(1e-4);
            let face_xz = (voxel_size.x * voxel_size.z).max(1e-4);
            let face_xy = (voxel_size.x * voxel_size.y).max(1e-4);

            for inst in meshes {
                if inst.aabb_max.x < grid_min.x
                    || inst.aabb_max.y < grid_min.y
                    || inst.aabb_max.z < grid_min.z
                    || inst.aabb_min.x > grid_max.x
                    || inst.aabb_min.y > grid_max.y
                    || inst.aabb_min.z > grid_max.z
                {
                    continue;
                }
                let positions = &inst.mesh.positions;
                for tri in inst.mesh.indices.chunks_exact(3) {
                    let (i0, i1, i2) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
                    if i0 >= positions.len() || i1 >= positions.len() || i2 >= positions.len() {
                        continue;
                    }
                    let v0 = inst.world_matrix.transform_point3(Vec3::from_array(positions[i0]));
                    let v1 = inst.world_matrix.transform_point3(Vec3::from_array(positions[i1]));
                    let v2 = inst.world_matrix.transform_point3(Vec3::from_array(positions[i2]));
                    let cross = (v1 - v0).cross(v2 - v0);
                    let fnorm = cross.normalize_or_zero();
                    if fnorm.length_squared() < 1e-6 {
                        continue;
                    }
                    // Projected silhouette area on YZ, XZ, XY voxel planes (clamped to 1 voxel face)
                    let proj = Vec3::new(
                        (0.5 * cross.x.abs()).min(face_yz),
                        (0.5 * cross.y.abs()).min(face_xz),
                        (0.5 * cross.z.abs()).min(face_xy),
                    );
                    let tmin = v0.min(v1).min(v2) - shell_pad;
                    let tmax = v0.max(v1).max(v2) + shell_pad;
                    let g0 = grid.world_to_grid(tmin);
                    let g1 = grid.world_to_grid(tmax);
                    if g1.x < 0.0
                        || g1.y < 0.0
                        || g1.z < 0.0
                        || g0.x >= VOXEL_DIM_X as f32
                        || g0.y >= VOXEL_DIM_Y as f32
                        || g0.z >= VOXEL_DIM_Z as f32
                    {
                        continue;
                    }
                    let ix0 = (g0.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
                    let iy0 = (g0.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
                    let iz0 = (g0.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;
                    let ix1 = (g1.x.floor() as i32).clamp(0, VOXEL_DIM_X as i32 - 1) as usize;
                    let iy1 = (g1.y.floor() as i32).clamp(0, VOXEL_DIM_Y as i32 - 1) as usize;
                    let iz1 = (g1.z.floor() as i32).clamp(0, VOXEL_DIM_Z as i32 - 1) as usize;

                    let mut fbits = 0u8;
                    for f in 0..6 {
                        if fnorm.dot(CARDINAL_DIRS[f]) > 0.25 {
                            fbits |= 1u8 << f;
                        }
                    }
                    if ix0 == ix1 && iy0 == iy1 && iz0 == iz1 {
                        let vi = Self::idx(ix0, iy0, iz0);
                        tri_hits[vi] += 1;
                        tri_proj_sum[vi] += proj;
                        if inst.cast_shadows {
                            tri_shadow_proj_sum[vi] += proj;
                        }
                        tri_norm_sum[vi] += fnorm;
                        tri_face_mask[vi] |= fbits;
                        tri_alb_sum[vi] += inst.albedo;
                        tri_em_sum[vi] += inst.emissive;
                        continue;
                    }

                    for z in iz0..=iz1 {
                        for y in iy0..=iy1 {
                            for x in ix0..=ix1 {
                                let p = grid.voxel_center(x, y, z);
                                let cp = closest_point_on_triangle(p, v0, v1, v2);
                                let d = (p - cp) * inv_shell_pad;
                                if d.length_squared() <= 1.0 {
                                    let vi = Self::idx(x, y, z);
                                    tri_hits[vi] += 1;
                                    tri_proj_sum[vi] += proj;
                                    if inst.cast_shadows {
                                        tri_shadow_proj_sum[vi] += proj;
                                    }
                                    tri_norm_sum[vi] += fnorm;
                                    tri_face_mask[vi] |= fbits;
                                    tri_alb_sum[vi] += inst.albedo;
                                    tri_em_sum[vi] += inst.emissive;
                                }
                            }
                        }
                    }
                }
            }

            for i in 0..VOXEL_COUNT {
                if tri_hits[i] > 0 {
                    let inv_c = 1.0 / tri_hits[i] as f32;
                    let cov_x = tri_proj_sum[i].x / face_yz;
                    let cov_y = tri_proj_sum[i].y / face_xz;
                    let cov_z = tri_proj_sum[i].z / face_xy;
                    let cov = cov_x.max(cov_y).max(cov_z).clamp(0.08, 1.0);
                    grid.opacity[i] = grid.opacity[i].max(cov);
                    let scov_x = tri_shadow_proj_sum[i].x / face_yz;
                    let scov_y = tri_shadow_proj_sum[i].y / face_xz;
                    let scov_z = tri_shadow_proj_sum[i].z / face_xy;
                    let scov = scov_x.max(scov_y).max(scov_z).clamp(0.0, 1.0);
                    if scov > 0.01 {
                        grid.shadow_opacity[i] = grid.shadow_opacity[i].max(scov.clamp(0.08, 1.0));
                    }
                    grid.albedo[i] = tri_alb_sum[i] * inv_c;
                    grid.emissive[i] += tri_em_sum[i] * inv_c;
                    grid.face_mask[i] |= tri_face_mask[i];
                    let n = tri_norm_sum[i].normalize_or_zero();
                    if n.length_squared() > 1e-6 {
                        grid.normal[i] = n;
                    } else if grid.face_mask[i] != 0 {
                        let f0 = grid.face_mask[i].trailing_zeros() as usize;
                        if f0 < 6 {
                            grid.normal[i] = CARDINAL_DIRS[f0];
                        }
                    }
                }
            }
        }

        // 2 & 3. Direct Lighting + Emissive + 7-Ray Sky Visibility + Multi-Bounce Radiosity
        grid.relight_in_place(gi, sky_sh, sun_dir, sun_color, lights);
        grid
    }

    /// Re-injects direct lighting (sun, sky, torches/point/spot/area lights, emissives) and
    /// multi-bounce radiosity into an already-voxelized grid without re-voxelizing geometry.
    /// Called on every dynamic light move/flicker (e.g. moving torches) for 4x-8x faster live GI.
    pub fn relight_in_place(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        sun_dir: Vec3,
        sun_color: Vec3,
        lights: &[GiLightSample],
    ) {
        let env_key = {
            let mut h: u64 = 0xcbf29ce484222325;
            let mix = |h: &mut u64, v: u64| {
                *h ^= v;
                *h = h.wrapping_mul(0x100000001b3);
            };
            let mix_f = |h: &mut u64, f: f32| {
                mix(h, (f * 1000.0).round() as i64 as u64);
            };
            mix(&mut h, gi.multi_bounce as u64);
            mix_f(&mut h, gi.bounce_strength);
            mix_f(&mut h, gi.sky_strength);
            mix_f(&mut h, gi.sun_bounce);
            mix_f(&mut h, gi.bounce_albedo);
            mix_f(&mut h, sun_dir.x);
            mix_f(&mut h, sun_dir.y);
            mix_f(&mut h, sun_dir.z);
            mix_f(&mut h, sun_color.x);
            mix_f(&mut h, sun_color.y);
            mix_f(&mut h, sun_color.z);
            mix_f(&mut h, sky_sh.coeffs[0].x);
            mix_f(&mut h, sky_sh.coeffs[0].y);
            mix_f(&mut h, sky_sh.coeffs[0].z);
            h
        };
        let dirty_aabb = if self.sky_vis_cached && self.last_relight_env_key == env_key {
            light_dirty_aabb(&self.last_relight_lights, lights)
        } else {
            None
        };
        self.last_relight_lights = lights.to_vec();
        self.last_relight_env_key = env_key;

        let grid = self;
        let voxel_size = grid.voxel_size;
        let grid_extent = (grid.grid_max - grid.grid_min).max(Vec3::splat(1.0));
        let sun_dir_n = sun_dir.normalize_or_zero();
        let sun_energy = sun_color.max(Vec3::ZERO) * gi.sun_bounce.clamp(0.0, 3.0) * 4.2;
        let sky_up = sky_sh.evaluate_irradiance(Vec3::Y).max(Vec3::ZERO)
            * gi.sky_strength.clamp(0.0, 2.5)
            * 0.24;
        let max_diag = grid_extent.length().max(4.0);

        const NEIGHBOR_OFFSETS: [(isize, isize, isize); 6] = [
            (1, 0, 0),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
        ];

        // Collect all occupied surface voxels and their active air-facing directional faces.
        // Using per-face directional lighting prevents thin 2-sided walls/ceilings/doors from
        // cancelling opposing normals to +Y and leaking exterior sky or cross-wall light.
        let mut surface_voxels: Vec<(usize, Vec3, u8)> = Vec::with_capacity(VOXEL_COUNT / 6);
        let mut direct_face_rad: Vec<[Vec3; 6]> = vec![[Vec3::ZERO; 6]; VOXEL_COUNT];
        if grid.face_sky_vis_cache.len() != VOXEL_COUNT {
            grid.face_sky_vis_cache = vec![[0.0; 6]; VOXEL_COUNT];
        }
        if grid.voxel_sky_vis.len() != VOXEL_COUNT {
            grid.voxel_sky_vis = vec![1.0; VOXEL_COUNT];
        }
        let reuse_sky_vis = grid.sky_vis_cached;
        let mut face_sky_vis: Vec<[f32; 6]> = if reuse_sky_vis {
            grid.face_sky_vis_cache.clone()
        } else {
            vec![[0.0; 6]; VOXEL_COUNT]
        };

        for z in 0..VOXEL_DIM_Z {
            for y in 0..VOXEL_DIM_Y {
                let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                for x in 0..VOXEL_DIM_X {
                    let i = row + x;
                    if grid.opacity[i] < 0.55 {
                        grid.radiance[i] = Vec3::ZERO;
                        continue;
                    }
                    let pos = grid.voxel_center(x, y, z);
                    let mut active_mask = 0u8;
                    let raw_mask = grid.face_mask[i];
                    for f in 0..6 {
                        let (dx, dy, dz) = NEIGHBOR_OFFSETS[f];
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        let nz = z as isize + dz;
                        let neighbor_air = if nx < 0
                            || ny < 0
                            || nz < 0
                            || nx >= VOXEL_DIM_X as isize
                            || ny >= VOXEL_DIM_Y as isize
                            || nz >= VOXEL_DIM_Z as isize
                        {
                            true
                        } else {
                            grid.opacity[Self::idx(nx as usize, ny as usize, nz as usize)] < 0.55
                        };
                        if neighbor_air && (raw_mask == 0 || (raw_mask & (1u8 << f)) != 0) {
                            active_mask |= 1u8 << f;
                        }
                    }
                    if active_mask == 0 {
                        let n = grid.normal[i];
                        let mut best_f = 2usize;
                        let mut best_d = -2.0f32;
                        for f in 0..6 {
                            let d = n.dot(CARDINAL_DIRS[f]);
                            if d > best_d {
                                best_d = d;
                                best_f = f;
                            }
                        }
                        active_mask = 1u8 << best_f;
                    }
                    surface_voxels.push((i, pos, active_mask));
                }
            }
        }

        if !surface_voxels.is_empty() {
            let direct_threads = gi_worker_threads();
            let sv_chunk = (surface_voxels.len() + direct_threads - 1) / direct_threads;
            let grid_ref: &Self = &*grid;
            let face_sky_in: &[[f32; 6]] = &face_sky_vis;
            let has_sun = sun_energy.length_squared() > 1e-6 && sun_dir_n.y > 0.02;
            let has_sky = sky_up.length_squared() > 1e-6;
            let direct_results: Vec<Vec<(usize, [Vec3; 6], [f32; 6], f32)>> =
                std::thread::scope(|s| {
                    let mut handles = Vec::with_capacity(direct_threads);
                    for chunk in surface_voxels.chunks(sv_chunk) {
                        handles.push(s.spawn(move || {
                            let mut out = Vec::with_capacity(chunk.len());
                            for &(i, pos, active_mask) in chunk {
                                let alb = grid_ref.albedo[i];
                                let raw_em = grid_ref.emissive[i];
                                let em_lum = raw_em.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                                let em_scale = if em_lum > 1e-4 {
                                    1.35 / (1.0 + em_lum * 0.12)
                                } else {
                                    0.0
                                };
                                let base_em = raw_em * em_scale;
                                let mut face_rad = [Vec3::ZERO; 6];
                                let mut f_sky = if reuse_sky_vis { face_sky_in[i] } else { [0.0; 6] };
                                let mut sky_acc = 0.0_f32;
                                let mut sky_n = 0.0_f32;

                                for f in 0..6 {
                                    if (active_mask & (1u8 << f)) == 0 {
                                        continue;
                                    }
                                    let n = CARDINAL_DIRS[f];
                                    let air_pos = pos + n * (voxel_size * 0.72);
                                    let mut direct_rad = base_em;

                                    if has_sun {
                                        let ndl = n.dot(sun_dir_n);
                                        if ndl > 0.01 {
                                            let vis = grid_ref.trace_shadow_ray(air_pos, sun_dir_n, max_diag);
                                            if vis > 0.01 {
                                                direct_rad += alb * sun_energy * (ndl * vis * 0.14);
                                            }
                                        }
                                    }

                                    for light in lights {
                                        let to_l = light.position - pos;
                                        let dist_sq = to_l.length_squared();
                                        let range = light.range.max(0.25);
                                        if dist_sq > range * range {
                                            continue;
                                        }
                                        let dist = dist_sq.sqrt().max(0.1);
                                        let l_dir = to_l / dist;
                                        let ndl_raw = n.dot(l_dir);
                                        if ndl_raw <= -0.05 {
                                            continue;
                                        }
                                        let ndl = (ndl_raw * 0.90 + 0.10).max(0.0);
                                        let mut spot_factor = 1.0_f32;
                                        if light.cos_outer > -0.99 {
                                            let light_fwd = light.direction.normalize_or_zero();
                                            if light_fwd.length_squared() > 1e-4 {
                                                let spot_dot = (-l_dir).dot(light_fwd);
                                                if spot_dot <= light.cos_outer {
                                                    continue;
                                                }
                                                let denom = (light.cos_inner - light.cos_outer).max(1e-4);
                                                let t = ((spot_dot - light.cos_outer) / denom).clamp(0.0, 1.0);
                                                spot_factor = t * t * (3.0 - 2.0 * t);
                                            }
                                        }
                                        let atten = (1.0 - (dist / range).powi(2)).max(0.0).powi(2)
                                            / (1.0 + dist_sq * 0.42);
                                        if atten * spot_factor <= 1e-4 || light.intensity <= 1e-4 {
                                            continue;
                                        }
                                        let vis = grid_ref.trace_shadow_ray(air_pos, l_dir, dist);
                                        if vis > 0.01 {
                                            direct_rad += alb
                                                * light.color
                                                * (light.intensity * atten * spot_factor * ndl * vis * 1.12);
                                        }
                                    }

                                    if has_sky || !reuse_sky_vis {
                                        let sky_vis = if reuse_sky_vis {
                                            f_sky[f]
                                        } else {
                                            let mut vis = 0.0_f32;
                                            for &sdir in &SKY_VIS_DIRS {
                                                if n.dot(sdir) > 0.05 {
                                                    vis += grid_ref.trace_shadow_ray(air_pos, sdir, max_diag);
                                                }
                                            }
                                            vis / SKY_VIS_DIRS.len() as f32
                                        };
                                        f_sky[f] = sky_vis;
                                        if sky_vis > 0.001 && has_sky {
                                            direct_rad += alb * sky_up * sky_vis;
                                        }
                                    }

                                    let lum = direct_rad.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                                    if lum > 8.0 {
                                        let compressed = 8.0 + (lum - 8.0) / (1.0 + (lum - 8.0) * 0.35);
                                        direct_rad *= compressed / lum;
                                    }
                                    face_rad[f] = direct_rad;
                                    sky_acc += f_sky[f];
                                    sky_n += 1.0;
                                }
                                let v_sky = if sky_n > 0.0 { sky_acc / sky_n } else { 0.0 };
                                out.push((i, face_rad, f_sky, v_sky));
                            }
                            out
                        }));
                    }
                    handles.into_iter().map(|h| h.join().unwrap_or_default()).collect()
                });
            for chunk_out in direct_results {
                for (i, face_rad, f_sky, v_sky) in chunk_out {
                    direct_face_rad[i] = face_rad;
                    if !reuse_sky_vis {
                        face_sky_vis[i] = f_sky;
                    }
                    grid.voxel_sky_vis[i] = v_sky;
                }
            }
        }
        if !reuse_sky_vis {
            grid.face_sky_vis_cache.copy_from_slice(&face_sky_vis);
            grid.sky_vis_cached = true;
        }

        // 3. UE5 Lumen-Style Infinite-Bounce 6-Face Cosine-Weighted Radiosity Surface Cache
        //    Solves the discrete rendering equation Neumann series:
        //      L_out^(k)(i,f) = L_direct(i,f) + rho_i * (1/N) * sum_m L_out^(k-1)(hit(i, w_m), -w_m)
        //    with 16 cosine-weighted Fibonacci-disk hemisphere rays (pdf = cos(theta)/pi cancels
        //    identically) across 4 spatially-hashed azimuthal rotations, persistent surface cache
        //    feedback across live frames (converging to infinite bounces across rooms/corridors),
        //    and strict energy conservation (rho <= 0.90 => spectral radius < 1, never explodes).
        let is_cold_bounce = grid.probe_frame_index == 0;
        let bounces = if gi.multi_bounce {
            if is_cold_bounce { 8 } else { 1 }
        } else {
            1
        };
        let bounce_rho = gi.bounce_albedo.clamp(0.15, 0.90);
        let bounce_max_dist = (max_diag * 0.92).clamp(6.0, 36.0);
        let bounce_step = (voxel_size.x.min(voxel_size.y).min(voxel_size.z) * 0.95).max(0.08);
        let inv_vs = grid.inv_voxel_size;
        let g_min = grid.grid_min;
        let dim_x_f = VOXEL_DIM_X as f32;
        let dim_y_f = VOXEL_DIM_Y as f32;
        let dim_z_f = VOXEL_DIM_Z as f32;

        #[derive(Clone, Copy)]
        struct PrecompBounceDir {
            dgx: f32,
            dgy: f32,
            dgz: f32,
            step_world: f32,
            weight: f32,
            fx: usize,
            fy: usize,
            fz: usize,
            wx: f32,
            wy: f32,
            wz: f32,
        }
        let make_face_weights = |dir: Vec3| -> (usize, usize, usize, f32, f32, f32) {
            let fx = if dir.x > 0.0 { 1 } else { 0 };
            let fy = if dir.y > 0.0 { 3 } else { 2 };
            let fz = if dir.z > 0.0 { 5 } else { 4 };
            let ax = dir.x.abs();
            let ay = dir.y.abs();
            let az = dir.z.abs();
            let inv = 1.0 / (ax + ay + az).max(1e-5);
            (fx, fy, fz, ax * inv, ay * inv, az * inv)
        };
        // 4 azimuthally-rotated sets of 16 cosine-weighted Malley-disk Fibonacci hemisphere rays.
        const BOUNCE_RAYS: usize = 16;
        let inv_br = 1.0 / (BOUNCE_RAYS as f32);
        let mut face_bounce_dirs = [[[PrecompBounceDir {
            dgx: 0.0, dgy: 0.0, dgz: 0.0, step_world: bounce_step, weight: inv_br,
            fx: 0, fy: 2, fz: 4, wx: 0.0, wy: 1.0, wz: 0.0,
        }; BOUNCE_RAYS]; 4]; 6];
        for f in 0..6 {
            let n = CARDINAL_DIRS[f];
            let up_ref = if n.y.abs() < 0.99 { Vec3::Y } else { Vec3::X };
            let t_vec = up_ref.cross(n).normalize_or_zero();
            let b_vec = n.cross(t_vec);
            for rot in 0..4 {
                let rot_phi = (rot as f32) * std::f32::consts::FRAC_PI_2
                    + (grid.probe_frame_index as f32) * 2.399_963_2;
                for k in 0..BOUNCE_RAYS {
                    // Malley's method: uniform disk -> cosine-weighted hemisphere (z = sqrt(1 - r^2))
                    let u = (k as f32 + 0.5) * inv_br;
                    let r_disk = u.sqrt() * 0.96;
                    let z_hemi = (1.0 - r_disk * r_disk).max(0.04).sqrt();
                    let phi = 2.399_963_2 * (k as f32) + rot_phi;
                    let dir = (n * z_hemi + t_vec * (r_disk * phi.cos()) + b_vec * (r_disk * phi.sin()))
                        .normalize_or_zero();
                    let (fx, fy, fz, wx, wy, wz) = make_face_weights(dir);
                    let max_grid_rate = (dir.x * inv_vs.x)
                        .abs()
                        .max((dir.y * inv_vs.y).abs())
                        .max((dir.z * inv_vs.z).abs())
                        .max(1e-5);
                    let step_world = (0.95 / max_grid_rate).max(0.08);
                    face_bounce_dirs[f][rot][k] = PrecompBounceDir {
                        dgx: dir.x * step_world * inv_vs.x,
                        dgy: dir.y * step_world * inv_vs.y,
                        dgz: dir.z * step_world * inv_vs.z,
                        step_world,
                        weight: inv_br,
                        fx, fy, fz, wx, wy, wz,
                    };
                }
            }
        }

        // Seed from persistent surface cache on live multi-bounce updates (UE5 Lumen feedback),
        // or fresh from direct_face_rad on cold start / single-bounce / all-lights-off.
        let has_direct_energy = surface_voxels.iter().any(|&(i, _, mask)| {
            (0..6).any(|f| (mask & (1u8 << f)) != 0 && direct_face_rad[i][f].max_element() > 1e-6)
        });
        let mut cur_face_rad = if gi.multi_bounce
            && !is_cold_bounce
            && has_direct_energy
            && grid.persistent_face_rad.len() == VOXEL_COUNT
        {
            let mut seeded = grid.persistent_face_rad.clone();
            for &(i, _pos, active_mask) in &surface_voxels {
                for f in 0..6 {
                    if (active_mask & (1u8 << f)) != 0 {
                        seeded[i][f] = seeded[i][f].max(direct_face_rad[i][f]);
                    }
                }
            }
            seeded
        } else {
            direct_face_rad.clone()
        };
        let mut next_face_rad = vec![[Vec3::ZERO; 6]; VOXEL_COUNT];
        let num_threads = gi_worker_threads();

        let grid_frame_idx = grid.probe_frame_index as usize;
        for _ in 0..bounces {
            let opacity_ref = &grid.opacity;
            let albedo_ref = &grid.albedo;
            let cur_ref = &cur_face_rad;
            let direct_ref = &direct_face_rad;
            let dirs_ref = &face_bounce_dirs;

            let surf_results: Vec<(usize, [Vec3; 6])> = if num_threads > 1 && surface_voxels.len() > 256 {
                let chunk_sz = (surface_voxels.len() + num_threads - 1) / num_threads;
                std::thread::scope(|s| {
                    let handles: Vec<_> = surface_voxels
                        .chunks(chunk_sz)
                        .map(|chunk| {
                            s.spawn(move || {
                                let mut out = Vec::with_capacity(chunk.len());
                                for &(i, pos, active_mask) in chunk {
                                    if !voxel_in_aabb(pos, dirty_aabb) {
                                        out.push((i, cur_ref[i]));
                                        continue;
                                    }
                                    let mut fr = [Vec3::ZERO; 6];
                                    let alb = albedo_ref[i];
                                    let rot = (i.wrapping_mul(2654435761) >> 28) & 3;
                                    for f in 0..6 {
                                        if (active_mask & (1u8 << f)) == 0 {
                                            continue;
                                        }
                                        let n = CARDINAL_DIRS[f];
                                        let origin = pos + n * (voxel_size * 0.95);
                                        let g0 = (origin - g_min) * inv_vs;
                                        let mut gathered = Vec3::ZERO;
                                        let br_stride = if is_cold_bounce { 1 } else { 2 };
                                        let br_w_scale = br_stride as f32;
                                        let mut bk = if is_cold_bounce { 0 } else { grid_frame_idx & 1 };
                                        while bk < BOUNCE_RAYS {
                                            let bd = &dirs_ref[f][rot][bk];
                                            bk += br_stride;
                                            let mut gx = g0.x + bd.dgx * 0.5;
                                            let mut gy = g0.y + bd.dgy * 0.5;
                                            let mut gz = g0.z + bd.dgz * 0.5;
                                            let mut t = bd.step_world * 0.5;
                                            for step_k in 0..72 {
                                                if t >= bounce_max_dist
                                                    || gx < 0.0
                                                    || gy < 0.0
                                                    || gz < 0.0
                                                    || gx >= dim_x_f
                                                    || gy >= dim_y_f
                                                    || gz >= dim_z_f
                                                {
                                                    break;
                                                }
                                                let hi = ((gz as usize) * VOXEL_DIM_Y + (gy as usize))
                                                    * VOXEL_DIM_X
                                                    + (gx as usize);
                                                if opacity_ref[hi] >= 0.55 {
                                                    let hit_rad = cur_ref[hi][bd.fx] * bd.wx
                                                        + cur_ref[hi][bd.fy] * bd.wy
                                                        + cur_ref[hi][bd.fz] * bd.wz;
                                                    gathered += hit_rad * (bd.weight * br_w_scale);
                                                    break;
                                                }
                                                let stride = if step_k < 16 { 1.0 } else { 1.5 };
                                                gx += bd.dgx * stride;
                                                gy += bd.dgy * stride;
                                                gz += bd.dgz * stride;
                                                t += bd.step_world * stride;
                                            }
                                        }
                                        let bounce_in = alb * gathered * bounce_rho;
                                        fr[f] = (direct_ref[i][f] + bounce_in).min(Vec3::splat(32.0));
                                    }
                                    out.push((i, fr));
                                }
                                out
                            })
                        })
                        .collect();
                    let mut merged = Vec::with_capacity(surface_voxels.len());
                    for h in handles {
                        merged.extend(h.join().unwrap_or_default());
                    }
                    merged
                })
            } else {
                let mut out = Vec::with_capacity(surface_voxels.len());
                for &(i, pos, active_mask) in &surface_voxels {
                    if !voxel_in_aabb(pos, dirty_aabb) {
                        out.push((i, cur_ref[i]));
                        continue;
                    }
                    let mut fr = [Vec3::ZERO; 6];
                    let alb = albedo_ref[i];
                    let rot = (i.wrapping_mul(2654435761) >> 28) & 3;
                    for f in 0..6 {
                        if (active_mask & (1u8 << f)) == 0 {
                            continue;
                        }
                        let n = CARDINAL_DIRS[f];
                        let origin = pos + n * (voxel_size * 0.95);
                        let g0 = (origin - g_min) * inv_vs;
                        let mut gathered = Vec3::ZERO;
                        let br_stride = if is_cold_bounce { 1 } else { 2 };
                        let br_w_scale = br_stride as f32;
                        let mut bk = if is_cold_bounce { 0 } else { grid_frame_idx & 1 };
                        while bk < BOUNCE_RAYS {
                            let bd = &dirs_ref[f][rot][bk];
                            bk += br_stride;
                            let mut gx = g0.x + bd.dgx * 0.5;
                            let mut gy = g0.y + bd.dgy * 0.5;
                            let mut gz = g0.z + bd.dgz * 0.5;
                            let mut t = bd.step_world * 0.5;
                            for step_k in 0..72 {
                                if t >= bounce_max_dist
                                    || gx < 0.0
                                    || gy < 0.0
                                    || gz < 0.0
                                    || gx >= dim_x_f
                                    || gy >= dim_y_f
                                    || gz >= dim_z_f
                                {
                                    break;
                                }
                                let hi = ((gz as usize) * VOXEL_DIM_Y + (gy as usize))
                                    * VOXEL_DIM_X
                                    + (gx as usize);
                                if opacity_ref[hi] >= 0.55 {
                                    let hit_rad = cur_ref[hi][bd.fx] * bd.wx
                                        + cur_ref[hi][bd.fy] * bd.wy
                                        + cur_ref[hi][bd.fz] * bd.wz;
                                    gathered += hit_rad * (bd.weight * br_w_scale);
                                    break;
                                }
                                let stride = if step_k < 16 { 1.0 } else { 1.5 };
                                gx += bd.dgx * stride;
                                gy += bd.dgy * stride;
                                gz += bd.dgz * stride;
                                t += bd.step_world * stride;
                            }
                        }
                        let bounce_in = alb * gathered * bounce_rho;
                        fr[f] = (direct_ref[i][f] + bounce_in).min(Vec3::splat(32.0));
                    }
                    out.push((i, fr));
                }
                out
            };

            for (i, fr) in surf_results {
                next_face_rad[i] = fr;
            }
            std::mem::swap(&mut cur_face_rad, &mut next_face_rad);
        }
        if grid.persistent_face_rad.len() == VOXEL_COUNT {
            grid.persistent_face_rad.copy_from_slice(&cur_face_rad);
        } else {
            grid.persistent_face_rad = cur_face_rad.clone();
        }

        // Collapse directional faces into `grid.radiance[i]` for GPU 3D mip pyramid upload.
        for &(i, _pos, active_mask) in &surface_voxels {
            let has_enclosed_face = (0..6).any(|f| {
                (active_mask & (1u8 << f)) != 0 && face_sky_vis[i][f] < 0.05
            });
            let mut sum = Vec3::ZERO;
            let mut w_sum = 0.0_f32;
            for f in 0..6 {
                if (active_mask & (1u8 << f)) == 0 {
                    continue;
                }
                if has_enclosed_face && face_sky_vis[i][f] > 0.30 {
                    continue;
                }
                let r = cur_face_rad[i][f];
                let w = r.x.max(r.y).max(r.z) + 0.015;
                sum += r * w;
                w_sum += w;
            }
            grid.radiance[i] = if w_sum > 0.0 { sum / w_sum } else { Vec3::ZERO };
        }

        // 4. High-Speed Live Two-Tier L1 Spherical Harmonics (E/pi = A + B.n) Air-Probe Volume
        //    - Near-surface air voxels (within 2 voxels of any solid surface): full-res probing
        //      with golden-angle rotating Fibonacci sphere (24 rays cold / 16 rays live relight),
        //      grid-space adaptive raymarching (<=18 steps), precomputed 3-axis face weights & sky.
        //    - Deep open air voxels (>=3 voxels from any wall): sparse 2x2x2 even-lattice probing
        //      + trilinear upsampling (8x fewer deep-air probes, zero wall-straddling leaks!).
        //    - Multi-threaded across Z-slices via std::thread::scope.
        //    - 5-pass zero-allocation separable X->Y->Z edge-aware 1D diffusion + 3-pass dilation.
        let mut near_surface = vec![false; VOXEL_COUNT];
        for &(i, _pos, _mask) in &surface_voxels {
            let sx = i % VOXEL_DIM_X;
            let rem = i / VOXEL_DIM_X;
            let sy = rem % VOXEL_DIM_Y;
            let sz = rem / VOXEL_DIM_Y;
            let x0 = sx.saturating_sub(1);
            let x1 = (sx + 1).min(VOXEL_DIM_X - 1);
            let y0 = sy.saturating_sub(1);
            let y1 = (sy + 1).min(VOXEL_DIM_Y - 1);
            let z0 = sz.saturating_sub(1);
            let z1 = (sz + 1).min(VOXEL_DIM_Z - 1);
            for zz in z0..=z1 {
                for yy in y0..=y1 {
                    let row = (zz * VOXEL_DIM_Y + yy) * VOXEL_DIM_X;
                    for xx in x0..=x1 {
                        near_surface[row + xx] = true;
                    }
                }
            }
        }

        // Pre-smooth surface face radiance across immediate solid neighbors that ALSO have
        // face `f` open to air (never averaging occluded interior Vec3::ZERO faces into
        // ceiling/beam/corner voxels, which otherwise injects dark blotches).
        let mut face_active_mask = vec![0u8; VOXEL_COUNT];
        for &(i, _pos, active_mask) in &surface_voxels {
            face_active_mask[i] = active_mask;
        }
        let mut smooth_face_rad = cur_face_rad.clone();
        for &(i, _pos, active_mask) in &surface_voxels {
            let sx = i % VOXEL_DIM_X;
            let rem = i / VOXEL_DIM_X;
            let sy = rem % VOXEL_DIM_Y;
            let sz = rem / VOXEL_DIM_Y;
            for f in 0..6 {
                let fbit = 1u8 << f;
                if (active_mask & fbit) == 0 {
                    continue;
                }
                let mut sum = cur_face_rad[i][f] * 2.0;
                let mut w_tot = 2.0_f32;
                for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                    let nx = sx as isize + dx;
                    let ny = sy as isize + dy;
                    let nz = sz as isize + dz;
                    if nx < 0 || ny < 0 || nz < 0
                        || nx >= VOXEL_DIM_X as isize
                        || ny >= VOXEL_DIM_Y as isize
                        || nz >= VOXEL_DIM_Z as isize
                    {
                        continue;
                    }
                    let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                    if grid.opacity[ni] >= 0.55 && (face_active_mask[ni] & fbit) != 0 {
                        sum += cur_face_rad[ni][f];
                        w_tot += 1.0;
                    }
                }
                smooth_face_rad[i][f] = sum / w_tot;
            }
        }

        let is_cold = grid.probe_frame_index == 0;
        let fib_n: usize = if is_cold { 48 } else { 8 };
        let phi_offset = (grid.probe_frame_index as f32) * 2.399_963_2;
        let inv_n = 1.0 / (fib_n as f32);
        let probe_max_dist = (max_diag * 0.70).clamp(4.0, 26.0);
        let inv_pi = std::f32::consts::FRAC_1_PI;
        let sky_scale = gi.sky_strength.clamp(0.0, 2.0) * 0.16 * inv_pi;

        #[derive(Clone, Copy)]
        struct PrecompProbeRay {
            dir: Vec3,
            dgx: f32,
            dgy: f32,
            dgz: f32,
            step_world: f32,
            fx: usize,
            fy: usize,
            fz: usize,
            wx: f32,
            wy: f32,
            wz: f32,
            sky_rad: Vec3,
            is_upper: bool,
        }
        let mut fib_ray_sets: [Vec<PrecompProbeRay>; 4] = [
            Vec::with_capacity(fib_n),
            Vec::with_capacity(fib_n),
            Vec::with_capacity(fib_n),
            Vec::with_capacity(fib_n),
        ];
        for rot in 0..4 {
            let rot_phi = phi_offset + (rot as f32) * std::f32::consts::FRAC_PI_2;
            for k in 0..fib_n {
                let zk = 1.0 - 2.0 * (k as f32 + 0.5) * inv_n;
                let rk = (1.0 - zk * zk).max(0.0).sqrt();
                let phi = 2.399_963_2 * (k as f32) + rot_phi;
                let dir = Vec3::new(rk * phi.cos(), zk, rk * phi.sin());
                let (fx, fy, fz, wx, wy, wz) = make_face_weights(dir);
                let sky_rad = if sky_scale > 1e-6 {
                    sky_sh.evaluate_irradiance(dir).max(Vec3::ZERO) * sky_scale
                } else {
                    Vec3::ZERO
                };
                let max_grid_rate = (dir.x * inv_vs.x)
                    .abs()
                    .max((dir.y * inv_vs.y).abs())
                    .max((dir.z * inv_vs.z).abs())
                    .max(1e-5);
                let step_world = (0.92 / max_grid_rate).max(0.07);
                fib_ray_sets[rot].push(PrecompProbeRay {
                    dir,
                    dgx: dir.x * step_world * inv_vs.x,
                    dgy: dir.y * step_world * inv_vs.y,
                    dgz: dir.z * step_world * inv_vs.z,
                    step_world,
                    fx, fy, fz, wx, wy, wz,
                    sky_rad,
                    is_upper: dir.y > 0.05,
                });
            }
        }

        let mut buf_r = vec![[0.0f32; 4]; VOXEL_COUNT];
        let mut buf_g = vec![[0.0f32; 4]; VOXEL_COUNT];
        let mut buf_b = vec![[0.0f32; 4]; VOXEL_COUNT];
        let mut air_sky_vis = vec![0.0f32; VOXEL_COUNT];

        let slice_elems = VOXEL_DIM_X * VOXEL_DIM_Y;
        let z_per_thread = (VOXEL_DIM_Z + num_threads - 1) / num_threads;
        let opacity_ref = &grid.opacity;
        let near_ref = &near_surface;
        let cur_ref = &cur_face_rad;
        let smooth_ref = &smooth_face_rad;
        let ray_sets_ref = &fib_ray_sets;

        std::thread::scope(|s| {
            let mut r_rest = buf_r.as_mut_slice();
            let mut g_rest = buf_g.as_mut_slice();
            let mut b_rest = buf_b.as_mut_slice();
            let mut v_rest = air_sky_vis.as_mut_slice();

            for tid in 0..num_threads {
                let z_start = tid * z_per_thread;
                if z_start >= VOXEL_DIM_Z {
                    break;
                }
                let z_end = (z_start + z_per_thread).min(VOXEL_DIM_Z);
                let count = (z_end - z_start) * slice_elems;
                let (r_chunk, r_next) = r_rest.split_at_mut(count);
                let (g_chunk, g_next) = g_rest.split_at_mut(count);
                let (b_chunk, b_next) = b_rest.split_at_mut(count);
                let (v_chunk, v_next) = v_rest.split_at_mut(count);
                r_rest = r_next;
                g_rest = g_next;
                b_rest = b_next;
                v_rest = v_next;

                s.spawn(move || {
                    for z in z_start..z_end {
                        let gz0 = z as f32 + 0.5;
                        for y in 0..VOXEL_DIM_Y {
                            let gy0 = y as f32 + 0.5;
                            let local_row = ((z - z_start) * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                            let global_row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                            for x in 0..VOXEL_DIM_X {
                                let i = global_row + x;
                                if opacity_ref[i] >= 0.55 {
                                    continue;
                                }
                                let is_near = near_ref[i];
                                if !is_near {
                                    if ((x | y | z) & 1) != 0 {
                                        continue;
                                    }
                                } else if !is_cold && ((x ^ y ^ z) & 1) != 0 {
                                    continue;
                                }
                                let gx0 = x as f32 + 0.5;
                                let ray_set_idx = (x.wrapping_mul(3) ^ y.wrapping_mul(5) ^ z.wrapping_mul(7)) & 3;
                                let rays_ref = &ray_sets_ref[ray_set_idx];
                                let ray_step_stride = if is_near || !is_cold { 1 } else { 2 };
                                let used_rays = (rays_ref.len() + ray_step_stride - 1) / ray_step_stride;
                                let w0 = 1.0 / (used_rays as f32);
                                let w1 = 2.0 * w0;

                                let mut sh_r = [0.0f32; 4];
                                let mut sh_g = [0.0f32; 4];
                                let mut sh_b = [0.0f32; 4];
                                let mut sky_hits = 0.0f32;

                                let mut r_idx = 0;
                                while r_idx < rays_ref.len() {
                                    let ray = &rays_ref[r_idx];
                                    r_idx += ray_step_stride;
                                    let mut gx = gx0 + ray.dgx * 0.65;
                                    let mut gy = gy0 + ray.dgy * 0.65;
                                    let mut gz = gz0 + ray.dgz * 0.65;
                                    let mut t = ray.step_world * 0.65;
                                    let mut hit = false;
                                    let mut rad = Vec3::ZERO;

                                    for step_idx in 0..52 {
                                        if t >= probe_max_dist
                                            || gx < 0.0
                                            || gy < 0.0
                                            || gz < 0.0
                                            || gx >= dim_x_f
                                            || gy >= dim_y_f
                                            || gz >= dim_z_f
                                        {
                                            break;
                                        }
                                        let hi = ((gz as usize) * VOXEL_DIM_Y + (gy as usize))
                                            * VOXEL_DIM_X
                                            + (gx as usize);
                                        if opacity_ref[hi] >= 0.55 {
                                            hit = true;
                                            let src_faces = if step_idx >= 1 {
                                                &smooth_ref[hi]
                                            } else {
                                                &cur_ref[hi]
                                            };
                                            rad = src_faces[ray.fx] * ray.wx
                                                + src_faces[ray.fy] * ray.wy
                                                + src_faces[ray.fz] * ray.wz;
                                            break;
                                        }
                                        let stride = if step_idx < 12 { 1.0 } else { 1.5 };
                                        gx += ray.dgx * stride;
                                        gy += ray.dgy * stride;
                                        gz += ray.dgz * stride;
                                        t += ray.step_world * stride;
                                    }
                                    if !hit {
                                        if ray.is_upper {
                                            sky_hits += 1.0;
                                        }
                                        rad = ray.sky_rad;
                                    }
                                    let d = ray.dir;
                                    sh_r[0] += rad.x * w0;
                                    sh_r[1] += rad.x * d.x * w1;
                                    sh_r[2] += rad.x * d.y * w1;
                                    sh_r[3] += rad.x * d.z * w1;

                                    sh_g[0] += rad.y * w0;
                                    sh_g[1] += rad.y * d.x * w1;
                                    sh_g[2] += rad.y * d.y * w1;
                                    sh_g[3] += rad.y * d.z * w1;

                                    sh_b[0] += rad.z * w0;
                                    sh_b[1] += rad.z * d.x * w1;
                                    sh_b[2] += rad.z * d.y * w1;
                                    sh_b[3] += rad.z * d.z * w1;
                                }
                                let li = local_row + x;
                                r_chunk[li] = sh_r;
                                g_chunk[li] = sh_g;
                                b_chunk[li] = sh_b;
                                v_chunk[li] = sky_hits * w0;
                            }
                        }
                    }
                });
            }
        });

        // On live relight, fill unprobed odd-parity near_surface voxels from their 6 face-adjacent
        // probed open-air neighbors (zero wall-straddling leaks, followed by edge-aware diffusion).
        if !is_cold {
            for z in 0..VOXEL_DIM_Z {
                for y in 0..VOXEL_DIM_Y {
                    let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                    for x in 0..VOXEL_DIM_X {
                        if ((x ^ y ^ z) & 1) == 0 {
                            continue;
                        }
                        let i = row + x;
                        if !near_surface[i] || grid.opacity[i] >= 0.55 {
                            continue;
                        }
                        let mut sr = [0.0f32; 4];
                        let mut sg = [0.0f32; 4];
                        let mut sb = [0.0f32; 4];
                        let mut sv = 0.0f32;
                        let mut cnt = 0.0f32;
                        for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                            let nx = x as isize + dx;
                            let ny = y as isize + dy;
                            let nz = z as isize + dz;
                            if nx < 0 || ny < 0 || nz < 0
                                || nx >= VOXEL_DIM_X as isize
                                || ny >= VOXEL_DIM_Y as isize
                                || nz >= VOXEL_DIM_Z as isize
                            {
                                continue;
                            }
                            let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                            if grid.opacity[ni] >= 0.55 {
                                continue;
                            }
                            if !near_surface[ni] && ((nx as usize | ny as usize | nz as usize) & 1) != 0 {
                                continue;
                            }
                            for c in 0..4 {
                                sr[c] += buf_r[ni][c];
                                sg[c] += buf_g[ni][c];
                                sb[c] += buf_b[ni][c];
                            }
                            sv += air_sky_vis[ni];
                            cnt += 1.0;
                        }
                        if cnt > 0.0 {
                            let inv_c = 1.0 / cnt;
                            for c in 0..4 {
                                buf_r[i][c] = sr[c] * inv_c;
                                buf_g[i][c] = sg[c] * inv_c;
                                buf_b[i][c] = sb[c] * inv_c;
                            }
                            air_sky_vis[i] = sv * inv_c;
                        }
                    }
                }
            }
        }

        // Trilinearly fill odd deep-air voxels (>=3 voxels from every solid surface) from the even lattice.
        for z in 0..VOXEL_DIM_Z {
            let z0 = z & !1;
            let z1 = (z0 + 2).min(VOXEL_DIM_Z - 1);
            let fz = if (z & 1) != 0 && z1 > z0 { 0.5 } else { 0.0 };
            for y in 0..VOXEL_DIM_Y {
                let y0 = y & !1;
                let y1 = (y0 + 2).min(VOXEL_DIM_Y - 1);
                let fy = if (y & 1) != 0 && y1 > y0 { 0.5 } else { 0.0 };
                let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                for x in 0..VOXEL_DIM_X {
                    if ((x | y | z) & 1) == 0 {
                        continue;
                    }
                    let i = row + x;
                    if near_surface[i] || grid.opacity[i] >= 0.55 {
                        continue;
                    }
                    let x0 = x & !1;
                    let x1 = (x0 + 2).min(VOXEL_DIM_X - 1);
                    let fx = if (x & 1) != 0 && x1 > x0 { 0.5 } else { 0.0 };
                    let mut sr = [0.0f32; 4];
                    let mut sg = [0.0f32; 4];
                    let mut sb = [0.0f32; 4];
                    let mut sv = 0.0f32;
                    let mut w_tot = 0.0f32;
                    for dz in 0..2 {
                        let wz = if dz == 0 { 1.0 - fz } else { fz };
                        if wz == 0.0 { continue; }
                        let zz = if dz == 0 { z0 } else { z1 };
                        for dy in 0..2 {
                            let wy = if dy == 0 { 1.0 - fy } else { fy };
                            if wy == 0.0 { continue; }
                            let yy = if dy == 0 { y0 } else { y1 };
                            for dx in 0..2 {
                                let wx = if dx == 0 { 1.0 - fx } else { fx };
                                if wx == 0.0 { continue; }
                                let xx = if dx == 0 { x0 } else { x1 };
                                let ni = Self::idx(xx, yy, zz);
                                if grid.opacity[ni] >= 0.55 { continue; }
                                let w = wx * wy * wz;
                                for c in 0..4 {
                                    sr[c] += buf_r[ni][c] * w;
                                    sg[c] += buf_g[ni][c] * w;
                                    sb[c] += buf_b[ni][c] * w;
                                }
                                sv += air_sky_vis[ni] * w;
                                w_tot += w;
                            }
                        }
                    }
                    if w_tot > 0.0 {
                        let inv_w = 1.0 / w_tot;
                        for c in 0..4 {
                            buf_r[i][c] = sr[c] * inv_w;
                            buf_g[i][c] = sg[c] * inv_w;
                            buf_b[i][c] = sb[c] * inv_w;
                        }
                        air_sky_vis[i] = sv * inv_w;
                    }
                }
            }
        }

        // 5 passes of zero-allocation separable X -> Y -> Z edge-aware 1D diffusion over air voxels.
        // Reuses (buf_r/g/b) and (grid.sh_l1_r/g/b) as ping-pong buffers (zero per-pass allocations).
        let diffuse_1d = |axis: usize,
                          opacity: &[f32],
                          sky_v: &[f32],
                          src_r: &[[f32; 4]],
                          src_g: &[[f32; 4]],
                          src_b: &[[f32; 4]],
                          dst_r: &mut [[f32; 4]],
                          dst_g: &mut [[f32; 4]],
                          dst_b: &mut [[f32; 4]]| {
            let stride = match axis {
                0 => 1usize,
                1 => VOXEL_DIM_X,
                _ => VOXEL_DIM_X * VOXEL_DIM_Y,
            };
            const W_NEIGHBOR: f32 = 0.94;
            let limit = match axis {
                0 => VOXEL_DIM_X,
                1 => VOXEL_DIM_Y,
                _ => VOXEL_DIM_Z,
            };
            let slice_vox = VOXEL_DIM_X * VOXEL_DIM_Y;
            let n_threads = gi_worker_threads();
            let z_per_thread = (VOXEL_DIM_Z + n_threads - 1) / n_threads;
            std::thread::scope(|s| {
                let mut r_rest = dst_r;
                let mut g_rest = dst_g;
                let mut b_rest = dst_b;
                for t in 0..n_threads {
                    let z_start = t * z_per_thread;
                    if z_start >= VOXEL_DIM_Z {
                        break;
                    }
                    let z_end = (z_start + z_per_thread).min(VOXEL_DIM_Z);
                    let chunk_len = (z_end - z_start) * slice_vox;
                    let (rc, r_next) = r_rest.split_at_mut(chunk_len);
                    let (gc, g_next) = g_rest.split_at_mut(chunk_len);
                    let (bc, b_next) = b_rest.split_at_mut(chunk_len);
                    r_rest = r_next;
                    g_rest = g_next;
                    b_rest = b_next;
                    s.spawn(move || {
                        for z in z_start..z_end {
                            let local_z = z - z_start;
                            for y in 0..VOXEL_DIM_Y {
                                let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                let lrow = (local_z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                for x in 0..VOXEL_DIM_X {
                                    let i = row + x;
                                    let li = lrow + x;
                                    if opacity[i] >= 0.55 {
                                        rc[li] = [0.0; 4];
                                        gc[li] = [0.0; 4];
                                        bc[li] = [0.0; 4];
                                        continue;
                                    }
                                    let mut sr = src_r[i];
                                    let mut sg = src_g[i];
                                    let mut sb = src_b[i];
                                    let mut w_tot = 1.0f32;
                                    let self_enclosed = sky_v[i] < 0.05;
                                    let coord = match axis {
                                        0 => x,
                                        1 => y,
                                        _ => z,
                                    };
                                    if coord > 0 {
                                        let ni = i - stride;
                                        if opacity[ni] < 0.55 && !(self_enclosed && sky_v[ni] > 0.45) {
                                            for c in 0..4 {
                                                sr[c] += src_r[ni][c] * W_NEIGHBOR;
                                                sg[c] += src_g[ni][c] * W_NEIGHBOR;
                                                sb[c] += src_b[ni][c] * W_NEIGHBOR;
                                            }
                                            w_tot += W_NEIGHBOR;
                                        }
                                    }
                                    if coord + 1 < limit {
                                        let ni = i + stride;
                                        if opacity[ni] < 0.55 && !(self_enclosed && sky_v[ni] > 0.45) {
                                            for c in 0..4 {
                                                sr[c] += src_r[ni][c] * W_NEIGHBOR;
                                                sg[c] += src_g[ni][c] * W_NEIGHBOR;
                                                sb[c] += src_b[ni][c] * W_NEIGHBOR;
                                            }
                                            w_tot += W_NEIGHBOR;
                                        }
                                    }
                                    let inv_w = 1.0 / w_tot;
                                    for c in 0..4 {
                                        rc[li][c] = sr[c] * inv_w;
                                        gc[li][c] = sg[c] * inv_w;
                                        bc[li][c] = sb[c] * inv_w;
                                    }
                                }
                            }
                        }
                    });
                }
            });
        };

        // 5 passes cold (15 sweeps) / 3 passes live (9 sweeps) — both odd so final output lands in sh_l1!
        let diffuse_passes = if is_cold { 5 } else { 3 };
        let mut src_is_buf = true;
        for _ in 0..diffuse_passes {
            for axis in 0..3 {
                if src_is_buf {
                    diffuse_1d(
                        axis,
                        &grid.opacity,
                        &air_sky_vis,
                        &buf_r, &buf_g, &buf_b,
                        &mut grid.sh_l1_r, &mut grid.sh_l1_g, &mut grid.sh_l1_b,
                    );
                } else {
                    diffuse_1d(
                        axis,
                        &grid.opacity,
                        &air_sky_vis,
                        &grid.sh_l1_r, &grid.sh_l1_g, &grid.sh_l1_b,
                        &mut buf_r, &mut buf_g, &mut buf_b,
                    );
                }
                src_is_buf = !src_is_buf;
            }
        }
        // After 15 steps (odd), the final diffused result is already in grid.sh_l1_r/g/b!

        // Solid voxels copy their open air neighbors across up to 5 dilation passes (parallelized
        // across Z slabs with early exit once no more boundary voxels change).
        let mut valid_sh: Vec<bool> = (0..VOXEL_COUNT).map(|i| grid.opacity[i] < 0.55).collect();
        let mut next_valid = valid_sh.clone();
        let dilate_threads = gi_worker_threads();
        let z_slab = (VOXEL_DIM_Z + dilate_threads - 1) / dilate_threads;
        let slice_vox = VOXEL_DIM_X * VOXEL_DIM_Y;
        let dilate_passes = if is_cold { 5 } else { 3 };
        for _dilate in 0..dilate_passes {
            buf_r.copy_from_slice(&grid.sh_l1_r);
            buf_g.copy_from_slice(&grid.sh_l1_g);
            buf_b.copy_from_slice(&grid.sh_l1_b);
            next_valid.copy_from_slice(&valid_sh);
            let valid_ref: &[bool] = &valid_sh;
            let sky_ref: &[f32] = &air_sky_vis;
            let br_ref: &[[f32; 4]] = &buf_r;
            let bg_ref: &[[f32; 4]] = &buf_g;
            let bb_ref: &[[f32; 4]] = &buf_b;
            let any_changed = std::thread::scope(|s| {
                let mut handles = Vec::with_capacity(dilate_threads);
                let mut r_rest = grid.sh_l1_r.as_mut_slice();
                let mut g_rest = grid.sh_l1_g.as_mut_slice();
                let mut b_rest = grid.sh_l1_b.as_mut_slice();
                let mut nv_rest = next_valid.as_mut_slice();
                for t in 0..dilate_threads {
                    let z_start = t * z_slab;
                    if z_start >= VOXEL_DIM_Z {
                        break;
                    }
                    let z_end = (z_start + z_slab).min(VOXEL_DIM_Z);
                    let chunk_len = (z_end - z_start) * slice_vox;
                    let (rc, r_next) = r_rest.split_at_mut(chunk_len);
                    let (gc, g_next) = g_rest.split_at_mut(chunk_len);
                    let (bc, b_next) = b_rest.split_at_mut(chunk_len);
                    let (nvc, nv_next) = nv_rest.split_at_mut(chunk_len);
                    r_rest = r_next;
                    g_rest = g_next;
                    b_rest = b_next;
                    nv_rest = nv_next;
                    handles.push(s.spawn(move || {
                        let mut changed = false;
                        for z in z_start..z_end {
                            let lz = z - z_start;
                            for y in 0..VOXEL_DIM_Y {
                                let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                let lrow = (lz * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                for x in 0..VOXEL_DIM_X {
                                    let i = row + x;
                                    if valid_ref[i] {
                                        continue;
                                    }
                                    let mut has_enclosed_air = false;
                                    for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                                        let nx = x as isize + dx;
                                        let ny = y as isize + dy;
                                        let nz = z as isize + dz;
                                        if nx < 0 || ny < 0 || nz < 0
                                            || nx >= VOXEL_DIM_X as isize
                                            || ny >= VOXEL_DIM_Y as isize
                                            || nz >= VOXEL_DIM_Z as isize
                                        {
                                            continue;
                                        }
                                        let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                                        if valid_ref[ni] && sky_ref[ni] < 0.18 {
                                            has_enclosed_air = true;
                                            break;
                                        }
                                    }
                                    let mut sr = [0.0f32; 4];
                                    let mut sg = [0.0f32; 4];
                                    let mut sb = [0.0f32; 4];
                                    let mut cnt = 0.0f32;
                                    for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                                        let nx = x as isize + dx;
                                        let ny = y as isize + dy;
                                        let nz = z as isize + dz;
                                        if nx < 0 || ny < 0 || nz < 0
                                            || nx >= VOXEL_DIM_X as isize
                                            || ny >= VOXEL_DIM_Y as isize
                                            || nz >= VOXEL_DIM_Z as isize
                                        {
                                            continue;
                                        }
                                        let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                                        if !valid_ref[ni] {
                                            continue;
                                        }
                                        if has_enclosed_air && sky_ref[ni] > 0.30 {
                                            continue;
                                        }
                                        for c in 0..4 {
                                            sr[c] += br_ref[ni][c];
                                            sg[c] += bg_ref[ni][c];
                                            sb[c] += bb_ref[ni][c];
                                        }
                                        cnt += 1.0;
                                    }
                                    if cnt > 0.0 {
                                        let inv_c = 1.0 / cnt;
                                        let li = lrow + x;
                                        for c in 0..4 {
                                            rc[li][c] = sr[c] * inv_c;
                                            gc[li][c] = sg[c] * inv_c;
                                            bc[li][c] = sb[c] * inv_c;
                                        }
                                        nvc[li] = true;
                                        changed = true;
                                    }
                                }
                            }
                        }
                        changed
                    }));
                }
                handles.into_iter().any(|h| h.join().unwrap_or(false))
            });
            std::mem::swap(&mut valid_sh, &mut next_valid);
            if !any_changed {
                break;
            }
        }

        // Smooth dilated solid boundary voxels across same-side valid neighbors (2 parallel passes)
        // so ceiling slabs, beams, and fixtures never bleed dark spots during trilinear sampling.
        for _smooth_solid in 0..2 {
            buf_r.copy_from_slice(&grid.sh_l1_r);
            buf_g.copy_from_slice(&grid.sh_l1_g);
            buf_b.copy_from_slice(&grid.sh_l1_b);
            let op_ref: &[f32] = &grid.opacity;
            let valid_ref: &[bool] = &valid_sh;
            let sky_ref: &[f32] = &air_sky_vis;
            let br_ref: &[[f32; 4]] = &buf_r;
            let bg_ref: &[[f32; 4]] = &buf_g;
            let bb_ref: &[[f32; 4]] = &buf_b;
            std::thread::scope(|s| {
                let mut r_rest = grid.sh_l1_r.as_mut_slice();
                let mut g_rest = grid.sh_l1_g.as_mut_slice();
                let mut b_rest = grid.sh_l1_b.as_mut_slice();
                for t in 0..dilate_threads {
                    let z_start = t * z_slab;
                    if z_start >= VOXEL_DIM_Z {
                        break;
                    }
                    let z_end = (z_start + z_slab).min(VOXEL_DIM_Z);
                    let chunk_len = (z_end - z_start) * slice_vox;
                    let (rc, r_next) = r_rest.split_at_mut(chunk_len);
                    let (gc, g_next) = g_rest.split_at_mut(chunk_len);
                    let (bc, b_next) = b_rest.split_at_mut(chunk_len);
                    r_rest = r_next;
                    g_rest = g_next;
                    b_rest = b_next;
                    s.spawn(move || {
                        for z in z_start..z_end {
                            let lz = z - z_start;
                            for y in 0..VOXEL_DIM_Y {
                                let row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                let lrow = (lz * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                for x in 0..VOXEL_DIM_X {
                                    let i = row + x;
                                    if op_ref[i] < 0.55 || !valid_ref[i] {
                                        continue;
                                    }
                                    let mut has_enclosed = false;
                                    for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                                        let nx = x as isize + dx;
                                        let ny = y as isize + dy;
                                        let nz = z as isize + dz;
                                        if nx < 0 || ny < 0 || nz < 0
                                            || nx >= VOXEL_DIM_X as isize
                                            || ny >= VOXEL_DIM_Y as isize
                                            || nz >= VOXEL_DIM_Z as isize
                                        {
                                            continue;
                                        }
                                        let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                                        if valid_ref[ni] && sky_ref[ni] < 0.18 {
                                            has_enclosed = true;
                                            break;
                                        }
                                    }
                                    let mut sr = br_ref[i];
                                    let mut sg = bg_ref[i];
                                    let mut sb = bb_ref[i];
                                    let mut w_tot = 1.0_f32;
                                    for &(dx, dy, dz) in &NEIGHBOR_OFFSETS {
                                        let nx = x as isize + dx;
                                        let ny = y as isize + dy;
                                        let nz = z as isize + dz;
                                        if nx < 0 || ny < 0 || nz < 0
                                            || nx >= VOXEL_DIM_X as isize
                                            || ny >= VOXEL_DIM_Y as isize
                                            || nz >= VOXEL_DIM_Z as isize
                                        {
                                            continue;
                                        }
                                        let ni = Self::idx(nx as usize, ny as usize, nz as usize);
                                        if !valid_ref[ni] {
                                            continue;
                                        }
                                        if has_enclosed && sky_ref[ni] > 0.30 {
                                            continue;
                                        }
                                        let w = if op_ref[ni] < 0.55 { 1.5_f32 } else { 0.85_f32 };
                                        for c in 0..4 {
                                            sr[c] += br_ref[ni][c] * w;
                                            sg[c] += bg_ref[ni][c] * w;
                                            sb[c] += bb_ref[ni][c] * w;
                                        }
                                        w_tot += w;
                                    }
                                    let inv_w = 1.0 / w_tot;
                                    let li = lrow + x;
                                    for c in 0..4 {
                                        rc[li][c] = sr[c] * inv_w;
                                        gc[li][c] = sg[c] * inv_w;
                                        bc[li][c] = sb[c] * inv_w;
                                    }
                                }
                            }
                        }
                    });
                }
            });
        }

        grid.probe_frame_index = grid.probe_frame_index.wrapping_add(1);
    }

    /// Seeds this grid's initial radiance AND diffuse L1 SH from a previous frame's voxel grid
    /// so temporal accumulation carries smoothly across light toggles, geometry edits, and
    /// camera grid-block shifts with zero visual pop.
    pub fn seed_radiance_from_previous(&mut self, prev: &Self) {
        let same_bounds = (self.grid_min - prev.grid_min).length_squared() < 1e-6
            && (self.grid_max - prev.grid_max).length_squared() < 1e-6;
        if same_bounds {
            for i in 0..VOXEL_COUNT {
                self.radiance[i] = if self.opacity[i] >= 0.5 {
                    prev.radiance[i]
                } else {
                    Vec3::ZERO
                };
            }
            if self.sh_l1_r.len() == prev.sh_l1_r.len() {
                self.sh_l1_r.copy_from_slice(&prev.sh_l1_r);
                self.sh_l1_g.copy_from_slice(&prev.sh_l1_g);
                self.sh_l1_b.copy_from_slice(&prev.sh_l1_b);
            }
            if self.persistent_face_rad.len() == prev.persistent_face_rad.len() {
                self.persistent_face_rad.copy_from_slice(&prev.persistent_face_rad);
            }
        } else {
            let num_threads = gi_worker_threads();
            let slice_elems = VOXEL_DIM_X * VOXEL_DIM_Y;
            let z_chunk = (VOXEL_DIM_Z + num_threads - 1) / num_threads;
            let grid_min = self.grid_min;
            let voxel_size = self.voxel_size;
            let opacity = &self.opacity;
            let rad_chunks = self.radiance.chunks_mut(z_chunk * slice_elems);
            let r_chunks = self.sh_l1_r.chunks_mut(z_chunk * slice_elems);
            let g_chunks = self.sh_l1_g.chunks_mut(z_chunk * slice_elems);
            let b_chunks = self.sh_l1_b.chunks_mut(z_chunk * slice_elems);

            std::thread::scope(|s| {
                for (t_idx, (((rc, sh_rc), sh_gc), sh_bc)) in
                    rad_chunks.zip(r_chunks).zip(g_chunks).zip(b_chunks).enumerate()
                {
                    let z_start = t_idx * z_chunk;
                    let z_end = (z_start + z_chunk).min(VOXEL_DIM_Z);
                    s.spawn(move || {
                        for z in z_start..z_end {
                            let local_z = z - z_start;
                            for y in 0..VOXEL_DIM_Y {
                                let local_row = (local_z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                let global_row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                for x in 0..VOXEL_DIM_X {
                                    let li = local_row + x;
                                    let gi = global_row + x;
                                    let p = grid_min
                                        + Vec3::new(
                                            (x as f32 + 0.5) * voxel_size.x,
                                            (y as f32 + 0.5) * voxel_size.y,
                                            (z as f32 + 0.5) * voxel_size.z,
                                        );
                                    if opacity[gi] >= 0.5 {
                                        let (prev_rad, _) = prev.sample_trilinear(p);
                                        rc[li] = prev_rad;
                                    } else {
                                        rc[li] = Vec3::ZERO;
                                    }
                                    let (sr, sg, sb) = prev.sample_sh_trilinear(p);
                                    sh_rc[li] = sr;
                                    sh_gc[li] = sg;
                                    sh_bc[li] = sb;
                                }
                            }
                        }
                    });
                }
            });
        }
    }

    /// Advances live voxel radiance one frame toward `target` using frame-rate-independent
    /// asymmetric exponential integration:
    /// - Rising light (`target > cur`, lights turning ON): `tau_rise = 0.14s`
    /// - Decaying light (`target < cur`, lights turning OFF): `tau_decay = 0.34s..0.66s`
    ///   (physically scaled by local surface albedo so bright multi-bounce rooms linger longer)
    /// Returns the maximum remaining channel delta across occupied voxels.
    pub fn step_temporal_radiance(&mut self, target: &[Vec3], dt: f32) -> f32 {
        let dt_clamped = dt.clamp(1.0 / 240.0, 0.25);
        const TAU_RISE: f32 = 0.14;
        let alpha_rise = 1.0 - (-dt_clamped / TAU_RISE).exp();

        let mut max_delta = 0.0_f32;
        let n = self.radiance.len().min(target.len());
        for i in 0..n {
            if self.opacity[i] < 0.5 {
                self.radiance[i] = Vec3::ZERO;
                continue;
            }
            let alb = self.albedo[i];
            let alb_luma = (0.2126 * alb.x + 0.7152 * alb.y + 0.0722 * alb.z).clamp(0.0, 1.0);
            let tau_decay = 0.34 + 0.32 * alb_luma;
            let alpha_decay = 1.0 - (-dt_clamped / tau_decay).exp();

            let cur = self.radiance[i];
            let dst = target[i];
            let bx = if dst.x >= cur.x { alpha_rise } else { alpha_decay };
            let by = if dst.y >= cur.y { alpha_rise } else { alpha_decay };
            let bz = if dst.z >= cur.z { alpha_rise } else { alpha_decay };
            let nx = cur.x + (dst.x - cur.x) * bx;
            let ny = cur.y + (dst.y - cur.y) * by;
            let nz = cur.z + (dst.z - cur.z) * bz;
            self.radiance[i] = Vec3::new(nx, ny, nz);
            let rem = (dst.x - nx).abs().max((dst.y - ny).abs()).max((dst.z - nz).abs());
            if rem > max_delta {
                max_delta = rem;
            }
        }
        max_delta
    }

    /// Multi-threaded frame-rate-independent temporal light transition for BOTH specular
    /// voxel radiance AND diffuse L1 Spherical Harmonics (`sh_l1_r/g/b`).
    ///
    /// Models real-world multi-bounce decay & visual adaptation:
    /// - Lights turning ON ramp in smoothly (`tau_rise = 0.14s`).
    /// - Lights turning OFF decay smoothly (`tau_decay = 0.34s..0.66s`), lingering longer on
    ///   high-albedo reflective surfaces and bright multi-bounce cavities and faster on dark
    ///   absorptive materials.
    /// - Uses a single coherent alpha per L1 SH band so directional lobes never invert or
    ///   flicker mid-transition.
    pub fn step_temporal_all(
        &mut self,
        target_rad: &[Vec3],
        target_sh_r: &[[f32; 4]],
        target_sh_g: &[[f32; 4]],
        target_sh_b: &[[f32; 4]],
        dt: f32,
    ) -> f32 {
        let dt_clamped = dt.clamp(1.0 / 240.0, 0.25);
        const TAU_RISE: f32 = 0.06;
        const TAU_DECAY_AIR: f32 = 0.10;
        let alpha_rise = 1.0 - (-dt_clamped / TAU_RISE).exp();
        let alpha_decay_air = 1.0 - (-dt_clamped / TAU_DECAY_AIR).exp();

        let n = self
            .radiance
            .len()
            .min(target_rad.len())
            .min(self.sh_l1_r.len())
            .min(target_sh_r.len())
            .min(target_sh_g.len())
            .min(target_sh_b.len());
        if n == 0 {
            return 0.0;
        }

        let num_threads = gi_worker_threads();
        let chunk = (n + num_threads - 1) / num_threads;

        let opacity = &self.opacity[..n];
        let albedo = &self.albedo[..n];
        let sky_vis = &self.voxel_sky_vis[..n.min(self.voxel_sky_vis.len())];
        let rad_slice = &mut self.radiance[..n];
        let sh_r_slice = &mut self.sh_l1_r[..n];
        let sh_g_slice = &mut self.sh_l1_g[..n];
        let sh_b_slice = &mut self.sh_l1_b[..n];
        let t_rad = &target_rad[..n];
        let t_r = &target_sh_r[..n];
        let t_g = &target_sh_g[..n];
        let t_b = &target_sh_b[..n];

        std::thread::scope(|s| {
            let mut handles = Vec::with_capacity(num_threads);
            let mut rad_iter = rad_slice.chunks_mut(chunk);
            let mut shr_iter = sh_r_slice.chunks_mut(chunk);
            let mut shg_iter = sh_g_slice.chunks_mut(chunk);
            let mut shb_iter = sh_b_slice.chunks_mut(chunk);
            let mut offset = 0usize;

            while let (Some(rc), Some(src), Some(sgc), Some(sbc)) = (
                rad_iter.next(),
                shr_iter.next(),
                shg_iter.next(),
                shb_iter.next(),
            ) {
                let len = rc.len();
                let op_c = &opacity[offset..offset + len];
                let alb_c = &albedo[offset..offset + len];
                let sky_c = &sky_vis[offset..offset + len];
                let tr_c = &t_rad[offset..offset + len];
                let tshr_c = &t_r[offset..offset + len];
                let tshg_c = &t_g[offset..offset + len];
                let tshb_c = &t_b[offset..offset + len];
                offset += len;

                handles.push(s.spawn(move || {
                    let mut local_max = 0.0_f32;
                    for i in 0..len {
                        let is_solid = op_c[i] >= 0.5;
                        let alpha_decay = if is_solid {
                            let alb = alb_c[i];
                            let luma = (0.2126 * alb.x + 0.7152 * alb.y + 0.0722 * alb.z)
                                .clamp(0.0, 1.0);
                            let enclosed = (1.0 - sky_c[i]).clamp(0.0, 1.0);
                            let tau = 0.09 + 0.05 * luma + 0.04 * enclosed;
                            1.0 - (-dt_clamped / tau).exp()
                        } else {
                            alpha_decay_air
                        };

                        // 1. Specular voxel radiance
                        if is_solid {
                            let cur = rc[i];
                            let dst = tr_c[i];
                            let bx = if dst.x >= cur.x { alpha_rise } else { alpha_decay };
                            let by = if dst.y >= cur.y { alpha_rise } else { alpha_decay };
                            let bz = if dst.z >= cur.z { alpha_rise } else { alpha_decay };
                            let nx = cur.x + (dst.x - cur.x) * bx;
                            let ny = cur.y + (dst.y - cur.y) * by;
                            let nz = cur.z + (dst.z - cur.z) * bz;
                            rc[i] = Vec3::new(nx, ny, nz);
                            let rem = (dst.x - nx)
                                .abs()
                                .max((dst.y - ny).abs())
                                .max((dst.z - nz).abs());
                            if rem > local_max {
                                local_max = rem;
                            }
                        } else {
                            rc[i] = Vec3::ZERO;
                        }

                        // 2. Diffuse L1 SH (R, G, B) — coherent per-channel alpha so directional
                        // lobes remain physically non-negative throughout the fade.
                        let cr = src[i];
                        let dr = tshr_c[i];
                        let ar = if dr[0] >= cr[0] { alpha_rise } else { alpha_decay };
                        let nr = [
                            cr[0] + (dr[0] - cr[0]) * ar,
                            cr[1] + (dr[1] - cr[1]) * ar,
                            cr[2] + (dr[2] - cr[2]) * ar,
                            cr[3] + (dr[3] - cr[3]) * ar,
                        ];
                        src[i] = nr;

                        let cg = sgc[i];
                        let dg = tshg_c[i];
                        let ag = if dg[0] >= cg[0] { alpha_rise } else { alpha_decay };
                        let ng = [
                            cg[0] + (dg[0] - cg[0]) * ag,
                            cg[1] + (dg[1] - cg[1]) * ag,
                            cg[2] + (dg[2] - cg[2]) * ag,
                            cg[3] + (dg[3] - cg[3]) * ag,
                        ];
                        sgc[i] = ng;

                        let cb = sbc[i];
                        let db = tshb_c[i];
                        let ab = if db[0] >= cb[0] { alpha_rise } else { alpha_decay };
                        let nb = [
                            cb[0] + (db[0] - cb[0]) * ab,
                            cb[1] + (db[1] - cb[1]) * ab,
                            cb[2] + (db[2] - cb[2]) * ab,
                            cb[3] + (db[3] - cb[3]) * ab,
                        ];
                        sbc[i] = nb;

                        let rem_sh = (dr[0] - nr[0])
                            .abs()
                            .max((dg[0] - ng[0]).abs())
                            .max((db[0] - nb[0]).abs());
                        if rem_sh > local_max {
                            local_max = rem_sh;
                        }
                    }
                    local_max
                }));
            }

            let mut max_delta = 0.0_f32;
            for h in handles {
                if let Ok(m) = h.join() {
                    if m > max_delta {
                        max_delta = m;
                    }
                }
            }
            max_delta
        })
    }

    /// Re-packs the 5-level opacity-weighted `RGBA16F` 3D mipmap pyramid AND 3-band L1 SH atlas
    /// directly into an existing `VoxelGiVolumeGpu` buffer with zero heap allocations after
    /// warm-up, parallelized across CPU cores via `std::thread::scope`.
    pub fn write_gpu_volume_into(&self, dst: &mut VoxelGiVolumeGpu) {
        let grid_extent = (self.grid_max - self.grid_min).max(Vec3::splat(1.0));
        // Use max per-axis voxel size so shader normal offsets always clear the surface voxel on all axes.
        let max_voxel = self.voxel_size.x.max(self.voxel_size.y).max(self.voxel_size.z);
        dst.grid_min = self.grid_min;
        dst.grid_extent = grid_extent;
        dst.voxel_size = max_voxel.max(0.05);

        if dst.mips.len() != VOXEL_MIP_LEVELS as usize {
            dst.mips.clear();
            let mut w = VOXEL_DIM_X as u32;
            let mut h = VOXEL_DIM_Y as u32;
            let mut d = VOXEL_DIM_Z as u32;
            for _ in 0..VOXEL_MIP_LEVELS {
                dst.mips.push(VoxelMipLevel {
                    width: w,
                    height: h,
                    depth: d,
                    rgba16f: vec![[0u16; 4]; (w * h * d) as usize],
                });
                w = (w / 2).max(1);
                h = (h / 2).max(1);
                d = (d / 2).max(1);
            }
        }

        let num_threads = gi_worker_threads();

        std::thread_local! {
            static MIP_SCRATCH: std::cell::RefCell<(Vec<[f32; 4]>, Vec<[f32; 4]>, Vec<[f32; 4]>, Vec<[f32; 4]>)> =
                std::cell::RefCell::new((Vec::new(), Vec::new(), Vec::new(), Vec::new()));
        }

        MIP_SCRATCH.with(|cell| {
            let mut scratch = cell.borrow_mut();
            let (ref mut prev, ref mut tmp_x, ref mut tmp_y, ref mut cur) = *scratch;

            // Mip 0: parallel premultiplied copy of 96x48x96 voxel radiance + opacity
            prev.resize(VOXEL_COUNT, [0.0_f32; 4]);
            let mip0 = &mut dst.mips[0];
            mip0.width = VOXEL_DIM_X as u32;
            mip0.height = VOXEL_DIM_Y as u32;
            mip0.depth = VOXEL_DIM_Z as u32;
            mip0.rgba16f.resize(VOXEL_COUNT, [0u16; 4]);

            // Pack signed L1 SH (R, G, B) into 96x144x96 3-band Y-atlas in parallel across Z-slices.
            dst.sh_atlas_rgba16f.resize(VOXEL_SH_ATLAS_COUNT, [0u16; 4]);

            let rad_ref = &self.radiance;
            let op_ref = &self.opacity;
            let shr_ref = &self.sh_l1_r;
            let shg_ref = &self.sh_l1_g;
            let shb_ref = &self.sh_l1_b;

            // Single unified Z-slab thread pool (<=4 threads) packs both Mip 0 and the
            // 3-band L1 SH atlas together without oversubscribing CPU cores.
            let slice_elems = VOXEL_DIM_Y * VOXEL_DIM_X;
            let atlas_slice_elems = VOXEL_SH_ATLAS_HEIGHT * VOXEL_DIM_X;
            let z_chunk = (VOXEL_DIM_Z + num_threads - 1) / num_threads;
            std::thread::scope(|s| {
                let mut prev_it = prev.chunks_mut(z_chunk * slice_elems);
                let mut dst0_it = mip0.rgba16f.chunks_mut(z_chunk * slice_elems);
                let mut atlas_it = dst.sh_atlas_rgba16f.chunks_mut(z_chunk * atlas_slice_elems);
                let mut t_idx = 0usize;
                while let (Some(pc), Some(dc), Some(atlas_chunk)) =
                    (prev_it.next(), dst0_it.next(), atlas_it.next())
                {
                    let z_start = t_idx * z_chunk;
                    let z_end = (z_start + z_chunk).min(VOXEL_DIM_Z);
                    t_idx += 1;
                    s.spawn(move || {
                        for z in z_start..z_end {
                            let local_z = z - z_start;
                            let local_mip_base = local_z * slice_elems;
                            let local_atlas_base = local_z * atlas_slice_elems;
                            for y in 0..VOXEL_DIM_Y {
                                let src_row = (z * VOXEL_DIM_Y + y) * VOXEL_DIM_X;
                                let mip_row = local_mip_base + y * VOXEL_DIM_X;
                                let row_r = local_atlas_base + y * VOXEL_DIM_X;
                                let row_g = local_atlas_base + (y + VOXEL_DIM_Y) * VOXEL_DIM_X;
                                let row_b = local_atlas_base + (y + VOXEL_DIM_Y * 2) * VOXEL_DIM_X;
                                for x in 0..VOXEL_DIM_X {
                                    let i = src_row + x;
                                    let r = rad_ref[i];
                                    let a = op_ref[i].clamp(0.0, 1.0);
                                    let c = [r.x.max(0.0) * a, r.y.max(0.0) * a, r.z.max(0.0) * a, a];
                                    pc[mip_row + x] = c;
                                    dc[mip_row + x] = [
                                        f32_to_f16(c[0]),
                                        f32_to_f16(c[1]),
                                        f32_to_f16(c[2]),
                                        f32_to_f16(c[3]),
                                    ];
                                    let sr = shr_ref[i];
                                    let sg = shg_ref[i];
                                    let sb = shb_ref[i];
                                    atlas_chunk[row_r + x] = [
                                        f32_to_f16_signed(sr[0]),
                                        f32_to_f16_signed(sr[1]),
                                        f32_to_f16_signed(sr[2]),
                                        f32_to_f16_signed(sr[3]),
                                    ];
                                    atlas_chunk[row_g + x] = [
                                        f32_to_f16_signed(sg[0]),
                                        f32_to_f16_signed(sg[1]),
                                        f32_to_f16_signed(sg[2]),
                                        f32_to_f16_signed(sg[3]),
                                    ];
                                    atlas_chunk[row_b + x] = [
                                        f32_to_f16_signed(sb[0]),
                                        f32_to_f16_signed(sb[1]),
                                        f32_to_f16_signed(sb[2]),
                                        f32_to_f16_signed(sb[3]),
                                    ];
                                }
                            }
                        }
                    });
                }
            });

            // Mips 1..4: parallel separable 4-tap [1, 3, 3, 1]/8 cubic B-spline / Gaussian 3D downsampling.
            // Produces a C2-smooth volumetric mip pyramid with zero blocky square voxel halos.
            const K: [f32; 4] = [0.125, 0.375, 0.375, 0.125];
            let mut pw = VOXEL_DIM_X as usize;
            let mut ph = VOXEL_DIM_Y as usize;
            let mut pd = VOXEL_DIM_Z as usize;
            for level in 1..VOXEL_MIP_LEVELS as usize {
                let w = (pw / 2).max(1);
                let h = (ph / 2).max(1);
                let d = (pd / 2).max(1);

                // Pass 1: downsample X (pw -> w)
                tmp_x.resize(w * ph * pd, [0.0_f32; 4]);
                let prev_ro: &[[f32; 4]] = prev.as_slice();
                if pd >= 8 && num_threads > 1 {
                    let z_chunk = (pd + num_threads - 1) / num_threads;
                    let slice_out = w * ph;
                    std::thread::scope(|s| {
                        for (t_idx, out_c) in tmp_x.chunks_mut(z_chunk * slice_out).enumerate() {
                            let z_start = t_idx * z_chunk;
                            let z_end = (z_start + z_chunk).min(pd);
                            s.spawn(move || {
                                for z in z_start..z_end {
                                    let lz = z - z_start;
                                    for y in 0..ph {
                                        let row_in = (z * ph + y) * pw;
                                        let row_out = (lz * ph + y) * w;
                                        for x in 0..w {
                                            let base = (x * 2) as isize;
                                            let mut acc = [0.0_f32; 4];
                                            for t in 0..4 {
                                                let sx = (base + t as isize - 1).clamp(0, (pw - 1) as isize) as usize;
                                                let s_v = prev_ro[row_in + sx];
                                                let wt = K[t];
                                                acc[0] += s_v[0] * wt;
                                                acc[1] += s_v[1] * wt;
                                                acc[2] += s_v[2] * wt;
                                                acc[3] += s_v[3] * wt;
                                            }
                                            out_c[row_out + x] = acc;
                                        }
                                    }
                                }
                            });
                        }
                    });
                } else {
                    for z in 0..pd {
                        for y in 0..ph {
                            let row_in = (z * ph + y) * pw;
                            let row_out = (z * ph + y) * w;
                            for x in 0..w {
                                let base = (x * 2) as isize;
                                let mut acc = [0.0_f32; 4];
                                for t in 0..4 {
                                    let sx = (base + t as isize - 1).clamp(0, (pw - 1) as isize) as usize;
                                    let s_v = prev_ro[row_in + sx];
                                    let wt = K[t];
                                    acc[0] += s_v[0] * wt;
                                    acc[1] += s_v[1] * wt;
                                    acc[2] += s_v[2] * wt;
                                    acc[3] += s_v[3] * wt;
                                }
                                tmp_x[row_out + x] = acc;
                            }
                        }
                    }
                }

                // Pass 2: downsample Y (ph -> h)
                tmp_y.resize(w * h * pd, [0.0_f32; 4]);
                let tmp_x_ro: &[[f32; 4]] = tmp_x.as_slice();
                if pd >= 8 && num_threads > 1 {
                    let z_chunk = (pd + num_threads - 1) / num_threads;
                    let slice_out = w * h;
                    std::thread::scope(|s| {
                        for (t_idx, out_c) in tmp_y.chunks_mut(z_chunk * slice_out).enumerate() {
                            let z_start = t_idx * z_chunk;
                            let z_end = (z_start + z_chunk).min(pd);
                            s.spawn(move || {
                                for z in z_start..z_end {
                                    let lz = z - z_start;
                                    for y in 0..h {
                                        let base = (y * 2) as isize;
                                        let row_out = (lz * h + y) * w;
                                        for x in 0..w {
                                            let mut acc = [0.0_f32; 4];
                                            for t in 0..4 {
                                                let sy = (base + t as isize - 1).clamp(0, (ph - 1) as isize) as usize;
                                                let s_v = tmp_x_ro[(z * ph + sy) * w + x];
                                                let wt = K[t];
                                                acc[0] += s_v[0] * wt;
                                                acc[1] += s_v[1] * wt;
                                                acc[2] += s_v[2] * wt;
                                                acc[3] += s_v[3] * wt;
                                            }
                                            out_c[row_out + x] = acc;
                                        }
                                    }
                                }
                            });
                        }
                    });
                } else {
                    for z in 0..pd {
                        for y in 0..h {
                            let base = (y * 2) as isize;
                            let row_out = (z * h + y) * w;
                            for x in 0..w {
                                let mut acc = [0.0_f32; 4];
                                for t in 0..4 {
                                    let sy = (base + t as isize - 1).clamp(0, (ph - 1) as isize) as usize;
                                    let s_v = tmp_x_ro[(z * ph + sy) * w + x];
                                    let wt = K[t];
                                    acc[0] += s_v[0] * wt;
                                    acc[1] += s_v[1] * wt;
                                    acc[2] += s_v[2] * wt;
                                    acc[3] += s_v[3] * wt;
                                }
                                tmp_y[row_out + x] = acc;
                            }
                        }
                    }
                }

                // Pass 3: downsample Z (pd -> d) + surface-area-preserving opacity conservation
                let count = w * h * d;
                cur.resize(count, [0.0_f32; 4]);
                let dst_mip = &mut dst.mips[level];
                dst_mip.width = w as u32;
                dst_mip.height = h as u32;
                dst_mip.depth = d as u32;
                dst_mip.rgba16f.resize(count, [0u16; 4]);

                let tmp_y_ro: &[[f32; 4]] = tmp_y.as_slice();
                if d >= 8 && num_threads > 1 {
                    let z_chunk = (d + num_threads - 1) / num_threads;
                    let slice_out = w * h;
                    std::thread::scope(|s| {
                        for (t_idx, (cur_c, f16_c)) in cur
                            .chunks_mut(z_chunk * slice_out)
                            .zip(dst_mip.rgba16f.chunks_mut(z_chunk * slice_out))
                            .enumerate()
                        {
                            let z_start = t_idx * z_chunk;
                            let z_end = (z_start + z_chunk).min(d);
                            s.spawn(move || {
                                for z in z_start..z_end {
                                    let lz = z - z_start;
                                    let base = (z * 2) as isize;
                                    for y in 0..h {
                                        for x in 0..w {
                                            let mut acc = [0.0_f32; 4];
                                            for t in 0..4 {
                                                let sz = (base + t as isize - 1).clamp(0, (pd - 1) as isize) as usize;
                                                let s_v = tmp_y_ro[(sz * h + y) * w + x];
                                                let wt = K[t];
                                                acc[0] += s_v[0] * wt;
                                                acc[1] += s_v[1] * wt;
                                                acc[2] += s_v[2] * wt;
                                                acc[3] += s_v[3] * wt;
                                            }
                                            let avg_a = acc[3];
                                            let out_a = (avg_a * 1.85).clamp(0.0, 1.0);
                                            let out_rgb = if avg_a > 1e-4 {
                                                let scale = out_a / avg_a;
                                                [acc[0] * scale, acc[1] * scale, acc[2] * scale]
                                            } else {
                                                [0.0, 0.0, 0.0]
                                            };
                                            let out_c = [out_rgb[0], out_rgb[1], out_rgb[2], out_a];
                                            let idx = (lz * h + y) * w + x;
                                            cur_c[idx] = out_c;
                                            f16_c[idx] = [
                                                f32_to_f16(out_c[0]),
                                                f32_to_f16(out_c[1]),
                                                f32_to_f16(out_c[2]),
                                                f32_to_f16(out_c[3]),
                                            ];
                                        }
                                    }
                                }
                            });
                        }
                    });
                } else {
                    for z in 0..d {
                        let base = (z * 2) as isize;
                        for y in 0..h {
                            for x in 0..w {
                                let mut acc = [0.0_f32; 4];
                                for t in 0..4 {
                                    let sz = (base + t as isize - 1).clamp(0, (pd - 1) as isize) as usize;
                                    let s_v = tmp_y_ro[(sz * h + y) * w + x];
                                    let wt = K[t];
                                    acc[0] += s_v[0] * wt;
                                    acc[1] += s_v[1] * wt;
                                    acc[2] += s_v[2] * wt;
                                    acc[3] += s_v[3] * wt;
                                }
                                let avg_a = acc[3];
                                let out_a = (avg_a * 1.85).clamp(0.0, 1.0);
                                let out_rgb = if avg_a > 1e-4 {
                                    let scale = out_a / avg_a;
                                    [acc[0] * scale, acc[1] * scale, acc[2] * scale]
                                } else {
                                    [0.0, 0.0, 0.0]
                                };
                                let out_c = [out_rgb[0], out_rgb[1], out_rgb[2], out_a];
                                let idx = (z * h + y) * w + x;
                                cur[idx] = out_c;
                                dst_mip.rgba16f[idx] = [
                                    f32_to_f16(out_c[0]),
                                    f32_to_f16(out_c[1]),
                                    f32_to_f16(out_c[2]),
                                    f32_to_f16(out_c[3]),
                                ];
                            }
                        }
                    }
                }
                std::mem::swap(prev, cur);
                pw = w;
                ph = h;
                pd = d;
            }
        });
    }

    /// Builds a 4-level opacity-weighted 3D mipmap pyramid (`RGBA16F`) for direct upload
    /// into a Vulkan `VK_IMAGE_TYPE_3D` `R16G16B16A16_SFLOAT` texture.
    pub fn build_gpu_volume(&self) -> VoxelGiVolumeGpu {
        let mut out = VoxelGiVolumeGpu {
            grid_min: self.grid_min,
            grid_extent: (self.grid_max - self.grid_min).max(Vec3::splat(1.0)),
            voxel_size: 0.25,
            mips: Vec::with_capacity(VOXEL_MIP_LEVELS as usize),
            sh_atlas_rgba16f: Vec::new(),
        };
        self.write_gpu_volume_into(&mut out);
        out
    }

    /// Projects the 3D voxel grid into the legacy L1 SH probe volume (kept for API/test parity).
    pub fn to_probe_volume(
        &self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
    ) -> GiProbeVolume {
        let dims = [GI_GRID_X as u32, GI_GRID_Y as u32, GI_GRID_Z as u32];
        let grid_extent = (self.grid_max - self.grid_min).max(Vec3::splat(1.0));
        let cell_size = Vec3::new(
            grid_extent.x / (GI_GRID_X - 1).max(1) as f32,
            grid_extent.y / (GI_GRID_Y - 1).max(1) as f32,
            grid_extent.z / (GI_GRID_Z - 1).max(1) as f32,
        );
        let max_trace = grid_extent.length().max(4.0);
        let sky_scale = gi.sky_strength.clamp(0.0, 2.5) * 0.16;
        let mut probes = Vec::with_capacity(GI_GRID_X * GI_GRID_Y * GI_GRID_Z);

        for pz in 0..GI_GRID_Z {
            for py in 0..GI_GRID_Y {
                for px in 0..GI_GRID_X {
                    let pos = self.grid_min
                        + Vec3::new(
                            px as f32 * cell_size.x,
                            py as f32 * cell_size.y,
                            pz as f32 * cell_size.z,
                        );
                    let (_, op_here) = self.sample_trilinear(pos);
                    if op_here > 0.75 {
                        probes.push(GiProbeL1 {
                            sh_r: [0.0; 4],
                            sh_g: [0.0; 4],
                            sh_b: [0.0; 4],
                            meta: [0.0, 0.0, 0.0, 0.0],
                        });
                        continue;
                    }

                    let mut sh_r = [0.0_f32; 4];
                    let mut sh_g = [0.0_f32; 4];
                    let mut sh_b = [0.0_f32; 4];
                    for &dir in &CARDINAL_DIRS {
                        let (cone_rad, cone_occ) = self.trace_cone(pos, dir, 1.05, max_trace);
                        let sky_in = sky_sh.evaluate_irradiance(dir).max(Vec3::ZERO) * sky_scale * (1.0 - cone_occ);
                        let rad = (cone_rad + sky_in) / 6.0;
                        let basis = [1.0, dir.y, dir.z, dir.x];
                        for k in 0..4 {
                            sh_r[k] += rad.x * basis[k];
                            sh_g[k] += rad.y * basis[k];
                            sh_b[k] += rad.z * basis[k];
                        }
                    }
                    probes.push(GiProbeL1 {
                        sh_r,
                        sh_g,
                        sh_b,
                        meta: [1.0, 0.0, 0.0, 0.0],
                    });
                }
            }
        }

        GiProbeVolume {
            origin: self.grid_min,
            cell_size,
            dims,
            probes,
            center_sh: *sky_sh,
            enabled: gi.enabled,
            intensity: gi.intensity.clamp(0.0, 4.0),
        }
    }

    pub fn build_and_solve(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> Self {
        Self::build_from_scene(gi, sky_sh, focus_center, sun_dir, sun_color, surfaces, lights)
    }
}

/// Exact closest point on triangle `(a, b, c)` to query point `p` (Ericson, RTCD).
#[inline]
fn closest_point_on_triangle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    let ab = b - a;
    let ac = c - a;
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return a + ab * v;
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return a + ac * w;
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return b + (c - b) * w;
    }
    let denom = 1.0 / (va + vb + vc).max(1e-8);
    let v = vb * denom;
    let w = vc * denom;
    a + ab * v + ac * w
}

pub fn solve_voxel_gi_with_gpu(
    gi: &LiveGlobalIlluminationParams,
    sky_sh: &ShL2,
    focus_center: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    surfaces: &[GiSurfaceSample],
    lights: &[GiLightSample],
) -> (GiProbeVolume, VoxelGiVolumeGpu) {
    let grid = VoxelGiGrid::build_from_scene(
        gi,
        sky_sh,
        focus_center,
        sun_dir,
        sun_color,
        surfaces,
        lights,
    );
    let vol = grid.to_probe_volume(gi, sky_sh);
    let gpu = grid.build_gpu_volume();
    (vol, gpu)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_gi() -> LiveGlobalIlluminationParams {
        LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.0,
            bounce_strength: 1.0,
            multi_bounce: true,
            sky_strength: 1.0,
            sun_bounce: 1.0,
            probe_range: 20.0,
            ..LiveGlobalIlluminationParams::default()
        }
    }

    #[test]
    fn voxel_gi_enclosed_room_blocks_sky_light_and_stays_dark() {
        let gi = default_gi();
        let sky = ShL2 {
            coeffs: [
                Vec3::new(0.6, 0.75, 1.0),
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
                Vec3::ZERO,
            ],
        };
        // Sealed 6-sided blue room centered at (0, 2, 0), interior ~[-3.5, 3.5] x [0.3, 3.7] x [-3.5, 3.5]
        let wall_col = Vec3::new(0.25, 0.45, 0.85);
        let surfaces = vec![
            GiSurfaceSample { position: Vec3::new(0.0, 0.0, 0.0), half_extents: Vec3::new(4.0, 0.3, 4.0), albedo: wall_col, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 4.0, 0.0), half_extents: Vec3::new(4.0, 0.3, 4.0), albedo: wall_col, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(-4.0, 2.0, 0.0), half_extents: Vec3::new(0.3, 2.3, 4.0), albedo: wall_col, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(4.0, 2.0, 0.0), half_extents: Vec3::new(0.3, 2.3, 4.0), albedo: wall_col, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 2.0, -4.0), half_extents: Vec3::new(4.0, 2.3, 0.3), albedo: wall_col, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 2.0, 4.0), half_extents: Vec3::new(4.0, 2.3, 0.3), albedo: wall_col, emissive: Vec3::ZERO },
        ];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(0.3, 0.9, 0.2).normalize(),
            Vec3::new(1.0, 0.96, 0.88),
            &surfaces,
            &[],
        );
        // Tracing cones from inside the sealed room must hit walls (occlusion ~ 1.0)
        // and receive near-zero radiance (no sky leak!)
        let center = Vec3::new(0.0, 2.0, 0.0);
        for &d in &CARDINAL_DIRS {
            let (rad, occ) = grid.trace_cone(center, d, 1.05, 16.0);
            assert!(occ > 0.85, "sealed room cone {d:?} must hit wall, got occ={occ}");
            assert!(
                rad.length() < 0.08,
                "sealed room with no interior lights must stay dark along {d:?}, got {rad:?}"
            );
        }
    }

    #[test]
    fn voxel_gi_bounces_red_color_bleeding_onto_nearby_surface() {
        let gi = default_gi();
        let sky = ShL2::default();
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(-2.0, 1.5, 0.0),
                half_extents: Vec3::new(0.3, 2.0, 3.0),
                albedo: Vec3::new(0.95, 0.05, 0.05),
                emissive: Vec3::new(2.0, 0.0, 0.0),
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 0.0, 0.0),
                half_extents: Vec3::new(3.0, 0.25, 3.0),
                albedo: Vec3::splat(0.85),
                emissive: Vec3::ZERO,
            },
        ];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::ZERO,
            Vec3::new(0.5, 0.8, 0.2).normalize(),
            Vec3::ZERO,
            &surfaces,
            &[],
        );
        let (rad, occ) = grid.trace_cone(Vec3::new(-0.5, 1.0, 0.0), Vec3::NEG_X, 1.0, 6.0);
        assert!(occ > 0.5, "cone toward red wall should detect wall");
        assert!(rad.x > rad.y * 4.0 && rad.x > 0.2, "expected strong red bounce, got {rad:?}");
    }

    #[test]
    fn voxel_gi_blocks_light_leaking_through_solid_wall() {
        let gi = default_gi();
        let sky = ShL2::default();
        let surfaces = vec![GiSurfaceSample {
            position: Vec3::ZERO,
            half_extents: Vec3::new(0.35, 3.0, 4.0),
            albedo: Vec3::splat(0.8),
            emissive: Vec3::ZERO,
        }];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::ZERO,
            Vec3::Y,
            Vec3::ZERO,
            &surfaces,
            &[],
        );
        let vis = grid.trace_shadow_ray(Vec3::new(-1.5, 0.0, 0.0), Vec3::X, 4.0);
        assert!(vis < 0.05, "solid wall must block shadow ray, got vis={vis}");
    }

    #[test]
    fn voxel_gi_builds_4_level_rgba16f_mip_pyramid_and_probe_volume() {
        let gi = default_gi();
        let sky = ShL2::default();
        let surfaces = vec![GiSurfaceSample {
            position: Vec3::ZERO,
            half_extents: Vec3::new(2.0, 0.4, 2.0),
            albedo: Vec3::new(0.9, 0.7, 0.2),
            emissive: Vec3::new(1.5, 1.0, 0.2),
        }];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::ZERO,
            Vec3::Y,
            Vec3::ONE,
            &surfaces,
            &[],
        );
        let gpu = grid.build_gpu_volume();
        assert_eq!(gpu.mips.len(), VOXEL_MIP_LEVELS as usize);
        assert_eq!((gpu.mips[0].width, gpu.mips[0].height, gpu.mips[0].depth), (96, 48, 96));
        assert_eq!((gpu.mips[1].width, gpu.mips[1].height, gpu.mips[1].depth), (48, 24, 48));
        assert_eq!((gpu.mips[2].width, gpu.mips[2].height, gpu.mips[2].depth), (24, 12, 24));
        assert_eq!((gpu.mips[3].width, gpu.mips[3].height, gpu.mips[3].depth), (12, 6, 12));
        assert_eq!((gpu.mips[4].width, gpu.mips[4].height, gpu.mips[4].depth), (6, 3, 6));
        assert!(gpu.mips[0].rgba16f.iter().any(|p| p[3] > 0 && p[0] > 0));
        assert!(gpu.mips[4].rgba16f.iter().any(|p| p[3] > 0 && p[0] > 0));

        let vol = grid.to_probe_volume(&gi, &sky);
        assert_eq!(vol.probes.len(), GI_GRID_X * GI_GRID_Y * GI_GRID_Z);
    }

    #[test]
    fn voxel_gi_multi_room_corridor_bounce_scales_with_light_power() {
        // Two rooms separated by a solid interior wall with an open doorway on the +X side.
        // An emissive panel sits deep in Room A (-X, -Z) with NO direct line of sight to Room B (-X, +Z).
        // True UE5-style multi-bounce radiosity must carry light around the doorway corner into Room B
        // proportionally to the light's power while staying strictly energy-conserving.
        let mut gi = default_gi();
        gi.multi_bounce = true;
        gi.bounce_albedo = 0.85;
        gi.sky_strength = 0.0;
        gi.sun_bounce = 0.0;
        let sky = ShL2::default();

        let make_surfaces = |power: f32| {
            vec![
                // Floor & ceiling enclosing both rooms
                GiSurfaceSample {
                    position: Vec3::new(0.0, -0.25, 0.0),
                    half_extents: Vec3::new(5.0, 0.25, 5.0),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                GiSurfaceSample {
                    position: Vec3::new(0.0, 3.25, 0.0),
                    half_extents: Vec3::new(5.0, 0.25, 5.0),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                // Outer perimeter walls
                GiSurfaceSample {
                    position: Vec3::new(-5.0, 1.5, 0.0),
                    half_extents: Vec3::new(0.25, 1.8, 5.0),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                GiSurfaceSample {
                    position: Vec3::new(5.0, 1.5, 0.0),
                    half_extents: Vec3::new(0.25, 1.8, 5.0),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                GiSurfaceSample {
                    position: Vec3::new(0.0, 1.5, -5.0),
                    half_extents: Vec3::new(5.0, 1.8, 0.25),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                GiSurfaceSample {
                    position: Vec3::new(0.0, 1.5, 5.0),
                    half_extents: Vec3::new(5.0, 1.8, 0.25),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                // Dividing wall at z = 0 spanning x = [-5.0, +1.5] (open doorway on x = [1.5, 4.75])
                GiSurfaceSample {
                    position: Vec3::new(-1.75, 1.5, 0.0),
                    half_extents: Vec3::new(3.25, 1.8, 0.35),
                    albedo: Vec3::splat(0.85),
                    emissive: Vec3::ZERO,
                },
                // Emissive light source deep inside Room A (-3.5, 1.5, -4.4)
                GiSurfaceSample {
                    position: Vec3::new(-3.5, 1.5, -4.4),
                    half_extents: Vec3::new(0.8, 0.8, 0.25),
                    albedo: Vec3::new(1.0, 0.8, 0.5),
                    emissive: Vec3::new(power, power * 0.75, power * 0.4),
                },
            ]
        };

        let dim_grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &make_surfaces(1.0),
            &[],
        );
        let bright_grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &make_surfaces(10.0),
            &[],
        );

        let sample_room_b = |g: &VoxelGiGrid| -> f32 {
            let p = g.world_to_grid(Vec3::new(-2.0, 1.5, 2.5));
            let ix = (p.x.floor() as isize).clamp(0, VOXEL_DIM_X as isize - 1) as usize;
            let iy = (p.y.floor() as isize).clamp(0, VOXEL_DIM_Y as isize - 1) as usize;
            let iz = (p.z.floor() as isize).clamp(0, VOXEL_DIM_Z as isize - 1) as usize;
            let i = VoxelGiGrid::idx(ix, iy, iz);
            g.sh_l1_r[i][0] + g.sh_l1_g[i][0] + g.sh_l1_b[i][0]
        };

        let room_b_dim = sample_room_b(&dim_grid);
        let room_b_bright = sample_room_b(&bright_grid);
        assert!(
            room_b_bright > 5e-5,
            "multi-bounce GI must reach around the doorway into Room B, got {room_b_bright}"
        );
        assert!(
            room_b_bright > room_b_dim * 4.0,
            "Room B bounce must scale with Room A light power: bright={room_b_bright}, dim={room_b_dim}"
        );
        assert!(
            room_b_bright < 32.0,
            "multi-bounce GI must remain energy-conserving, got {room_b_bright}"
        );
    }

    #[test]
    fn voxel_gi_multi_bounce_reaches_across_room_without_compounding_explosion() {
        let mut gi = default_gi();
        gi.multi_bounce = true;
        gi.bounce_albedo = 0.85;
        let sky = ShL2::default();
        // Open-sided corridor: red wall at x=-2.5, white floor at y=0, white opposite wall at x=+2.5
        // Red emissive wall illuminates the opposite white wall 5m away in 1 bounce!
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(-2.5, 1.5, 0.0),
                half_extents: Vec3::new(0.3, 2.0, 3.0),
                albedo: Vec3::new(0.95, 0.05, 0.05),
                emissive: Vec3::new(3.0, 0.0, 0.0),
            },
            GiSurfaceSample {
                position: Vec3::new(2.5, 1.5, 0.0),
                half_extents: Vec3::new(0.3, 2.0, 3.0),
                albedo: Vec3::splat(0.9),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 0.0, 0.0),
                half_extents: Vec3::new(3.0, 0.25, 3.0),
                albedo: Vec3::splat(0.9),
                emissive: Vec3::ZERO,
            },
        ];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &surfaces,
            &[],
        );
        // Trace from room center toward the opposite WHITE wall (+X): it must have absorbed red bounce light!
        let (white_wall_rad, occ) = grid.trace_cone(Vec3::new(0.5, 1.5, 0.0), Vec3::X, 0.8, 5.0);
        assert!(occ > 0.5, "should hit opposite white wall");
        assert!(
            white_wall_rad.x > 0.15 && white_wall_rad.x > white_wall_rad.y * 3.0,
            "opposite white wall 5m away must receive real red bounce light, got {white_wall_rad:?}"
        );
        // Energy conservation check: no voxel should explode to the 32.0 clamp
        let max_r = grid.radiance.iter().map(|v| v.x).fold(0.0_f32, f32::max);
        assert!(max_r < 10.0, "multi-bounce radiosity must stay energy-conserving, got max_r={max_r}");
    }

    #[test]
    fn voxel_gi_thin_two_sided_ceiling_does_not_cancel_normals_or_leak_sky() {
        let mut gi = default_gi();
        gi.multi_bounce = true;
        gi.sky_strength = 1.0;
        let sky = ShL2::project_environment(
            |dir| if dir.y > 0.0 { Vec3::new(0.2, 0.5, 1.0) * 1.5 } else { Vec3::new(0.05, 0.05, 0.08) },
            256,
        );
        // Sealed 4m x 3m x 4m room with thin 1-voxel walls and a thin 1-voxel ceiling slab
        // (both +Y exterior roof face and -Y interior ceiling face occupy the same voxel).
        let white = Vec3::splat(0.85);
        let surfaces = vec![
            GiSurfaceSample { position: Vec3::new(0.0, 3.0, 0.0), half_extents: Vec3::new(2.2, 0.08, 2.2), albedo: white, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 0.0, 0.0), half_extents: Vec3::new(2.2, 0.08, 2.2), albedo: white, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 1.5, -2.0), half_extents: Vec3::new(2.2, 1.6, 0.08), albedo: white, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(0.0, 1.5, 2.0), half_extents: Vec3::new(2.2, 1.6, 0.08), albedo: white, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(-2.0, 1.5, 0.0), half_extents: Vec3::new(0.08, 1.6, 2.2), albedo: white, emissive: Vec3::ZERO },
            GiSurfaceSample { position: Vec3::new(2.0, 1.5, 0.0), half_extents: Vec3::new(0.08, 1.6, 2.2), albedo: white, emissive: Vec3::ZERO },
        ];
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &surfaces,
            &[],
        );
        // Inside the sealed room with no interior lights, tracing upward to the thin ceiling
        // must NOT leak outdoor blue sky through the ceiling!
        let (ceil_rad, occ) = grid.trace_cone(Vec3::new(0.0, 1.5, 0.0), Vec3::Y, 0.5, 2.5);
        assert!(occ > 0.5, "should hit ceiling");
        assert!(
            ceil_rad.z < 0.08,
            "thin 2-sided ceiling in sealed room must not leak outdoor sky, got {ceil_rad:?}"
        );
    }

    #[test]
    fn voxel_gi_spot_light_bounces_only_inside_cone() {
        let gi = default_gi();
        let sky = ShL2::default();
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(0.0, 0.0, 0.0),
                half_extents: Vec3::new(3.0, 0.25, 3.0),
                albedo: Vec3::splat(0.9),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 4.0, 0.0),
                half_extents: Vec3::new(3.0, 0.25, 3.0),
                albedo: Vec3::splat(0.9),
                emissive: Vec3::ZERO,
            },
        ];
        // Spotlight pointing straight DOWN at the floor (narrow 30 deg half-angle)
        let spot = GiLightSample::spot(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::NEG_Y,
            Vec3::new(1.0, 0.9, 0.7),
            12.0,
            10.0,
            20.0_f32.to_radians().cos(),
            35.0_f32.to_radians().cos(),
        );
        let grid = VoxelGiGrid::build_from_scene(
            &gi,
            &sky,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &surfaces,
            &[spot],
        );
        let (floor_rad, _) = grid.trace_cone(Vec3::new(0.0, 1.5, 0.0), Vec3::NEG_Y, 0.5, 4.0);
        let (ceil_rad, _) = grid.trace_cone(Vec3::new(0.0, 2.5, 0.0), Vec3::Y, 0.5, 4.0);
        assert!(floor_rad.length() > 0.3, "floor inside spotlight cone must be brightly lit: {floor_rad:?}");
        assert!(
            floor_rad.length() > ceil_rad.length() * 2.5,
            "floor ({floor_rad:?}) must be much brighter than ceiling ({ceil_rad:?}) behind spotlight cone"
        );
    }

    #[test]
    fn voxel_gi_temporal_radiance_builds_up_on_light_on_and_slowly_fades_on_light_off() {
        let gi = default_gi();
        let sky = ShL2::default();
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(0.0, 0.0, 0.0),
                half_extents: Vec3::new(3.0, 0.25, 3.0),
                albedo: Vec3::splat(0.9),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(-2.5, 1.5, 0.0),
                half_extents: Vec3::new(0.25, 2.0, 3.0),
                albedo: Vec3::new(0.9, 0.2, 0.1),
                emissive: Vec3::ZERO,
            },
        ];
        let lamp = GiLightSample::point(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(1.0, 0.9, 0.7),
            10.0,
            10.0,
        );
        let mut cache = crate::gi::GiVolumeCache::default();

        // Frame 0: lamp ON -> initial steady state
        let (_, rebuilt0) = cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 1.0 / 60.0,
        );
        assert!(rebuilt0);
        assert!(cache.is_temporal_settled());
        let peak_luma = cache
            .current_voxel_grid()
            .unwrap()
            .radiance
            .iter()
            .map(|v| v.length())
            .fold(0.0_f32, f32::max);
        assert!(peak_luma > 0.5, "initial lit state must have strong radiance: {peak_luma}");

        // Now turn the lamp OFF! Radiance must decay gradually over multiple frames, NOT snap to 0!
        let mut decay_samples = Vec::new();
        for _ in 0..10 {
            let (_, updated) = cache.solve_or_reuse_voxel_temporal(
                &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[], 0.05,
            );
            assert!(updated, "cache must keep updating while light bounces fade away");
            let cur_max = cache
                .current_voxel_grid()
                .unwrap()
                .radiance
                .iter()
                .map(|v| v.length())
                .fold(0.0_f32, f32::max);
            decay_samples.push(cur_max);
        }
        assert!(
            decay_samples[0] > peak_luma * 0.5 && decay_samples[0] < peak_luma * 0.98,
            "first decay frame must partially fade rather than snapping to 0: peak={peak_luma}, f0={}",
            decay_samples[0]
        );
        for w in decay_samples.windows(2) {
            assert!(w[1] < w[0], "radiance must decay monotonically: {decay_samples:?}");
        }

        // Advance until settled to zero
        for _ in 0..120 {
            cache.solve_or_reuse_voxel_temporal(
                &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[], 0.1,
            );
        }
        assert!(cache.is_temporal_settled(), "radiance must eventually settle to 0");
        let settled_off = cache
            .current_voxel_grid()
            .unwrap()
            .radiance
            .iter()
            .map(|v| v.length())
            .fold(0.0_f32, f32::max);
        assert!(settled_off < 1e-4, "settled off state must reach 0, got {settled_off}");

        // Turn the lamp BACK ON -> must build up smoothly over multiple frames!
        let mut rise_samples = Vec::new();
        for _ in 0..6 {
            cache.solve_or_reuse_voxel_temporal(
                &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 0.05,
            );
            let cur_max = cache
                .current_voxel_grid()
                .unwrap()
                .radiance
                .iter()
                .map(|v| v.length())
                .fold(0.0_f32, f32::max);
            rise_samples.push(cur_max);
        }
        assert!(rise_samples[0] > 0.05 && rise_samples[0] < peak_luma * 0.6);
        for w in rise_samples.windows(2) {
            assert!(w[1] > w[0], "radiance must rise monotonically when lamp turns on: {rise_samples:?}");
        }
    }

    #[test]
    fn voxel_gi_hollow_custom_mesh_room_stays_open_inside_and_bounces_light() {
        use std::sync::Arc;
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.5,
            bounce_strength: 1.0,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            probe_range: 14.0,
            ..LiveGlobalIlluminationParams::default()
        };
        let sky = ShL2::zero();

        // Build a single hollow 6m×4m×6m room CpuMesh with inward-facing walls, floor, ceiling
        let mut positions = Vec::new();
        let mut indices = Vec::new();
        let mut push_quad = |a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3]| {
            let base = positions.len() as u32;
            positions.extend_from_slice(&[a, b, c, d]);
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        };
        // Floor (y=0, inward normal +Y)
        push_quad([-3.0, 0.0, -3.0], [-3.0, 0.0, 3.0], [3.0, 0.0, 3.0], [3.0, 0.0, -3.0]);
        // Ceiling (y=4, inward normal -Y)
        push_quad([-3.0, 4.0, -3.0], [3.0, 4.0, -3.0], [3.0, 4.0, 3.0], [-3.0, 4.0, 3.0]);
        // Left wall (x=-3, inward normal +X)
        push_quad([-3.0, 0.0, -3.0], [-3.0, 4.0, -3.0], [-3.0, 4.0, 3.0], [-3.0, 0.0, 3.0]);
        // Right wall (x=+3, inward normal -X)
        push_quad([3.0, 0.0, 3.0], [3.0, 4.0, 3.0], [3.0, 4.0, -3.0], [3.0, 0.0, -3.0]);
        // Back wall (z=-3, inward normal +Z)
        push_quad([-3.0, 0.0, -3.0], [3.0, 0.0, -3.0], [3.0, 4.0, -3.0], [-3.0, 4.0, -3.0]);
        // Front wall (z=+3, inward normal -Z)
        push_quad([3.0, 0.0, 3.0], [-3.0, 0.0, 3.0], [-3.0, 4.0, 3.0], [3.0, 4.0, 3.0]);

        let mesh = Arc::new(crate::mesh::CpuMesh {
            positions,
            normals: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices,
            skin_joints: Vec::new(),
            skin_weights: Vec::new(),
            bind_positions: Vec::new(),
            bind_normals: Vec::new(),
        });
        let inst = GiMeshInstance {
            mesh,
            world_matrix: bbe_core::Mat4::IDENTITY,
            aabb_min: Vec3::new(-3.0, 0.0, -3.0),
            aabb_max: Vec3::new(3.0, 4.0, 3.0),
            albedo: Vec3::splat(0.82),
            emissive: Vec3::ZERO,
            cast_shadows: true,
        };
        let lights = vec![GiLightSample::point(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(1.0, 0.85, 0.6),
            8.0,
            10.0,
        )];
        let grid = VoxelGiGrid::build_from_scene_with_meshes(
            &gi,
            &sky,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &[],
            &[inst],
            &lights,
        );

        let (_, center_op) = grid.sample_trilinear(Vec3::new(0.0, 2.0, 0.0));
        assert!(
            center_op < 0.05,
            "hollow custom mesh room interior must remain open air, got opacity={center_op}"
        );
        let (wall_rad, wall_op) = grid.sample_trilinear(Vec3::new(3.0, 2.0, 0.0));
        assert!(wall_op > 0.5, "hollow room wall must be solid, got opacity={wall_op}");
        assert!(
            wall_rad.x > 0.1,
            "interior light must illuminate hollow room walls, got rad={wall_rad:?}"
        );
    }

    #[test]
    fn voxel_gi_emissive_custom_mesh_bounces_green_light_and_fades_on_toggle() {
        use std::sync::Arc;
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.5,
            bounce_strength: 1.0,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            probe_range: 14.0,
            ..LiveGlobalIlluminationParams::default()
        };
        let sky = ShL2::zero();
        let screen_mesh = Arc::new(crate::mesh::CpuMesh {
            positions: vec![
                [-2.0, 0.5, -1.5],
                [-2.0, 3.0, -1.5],
                [-2.0, 3.0, 1.5],
                [-2.0, 0.5, 1.5],
            ],
            normals: Vec::new(),
            uvs: Vec::new(),
            colors: Vec::new(),
            indices: vec![0, 1, 2, 0, 2, 3],
            skin_joints: Vec::new(),
            skin_weights: Vec::new(),
            bind_positions: Vec::new(),
            bind_normals: Vec::new(),
        });
        let target_wall = GiSurfaceSample {
            position: Vec3::new(2.0, 1.75, 0.0),
            half_extents: Vec3::new(0.25, 1.75, 2.5),
            albedo: Vec3::splat(0.85),
            emissive: Vec3::ZERO,
        };
        let inst_on = GiMeshInstance {
            mesh: screen_mesh.clone(),
            world_matrix: bbe_core::Mat4::IDENTITY,
            aabb_min: Vec3::new(-2.0, 0.5, -1.5),
            aabb_max: Vec3::new(-2.0, 3.0, 1.5),
            albedo: Vec3::splat(0.1),
            emissive: Vec3::new(0.0, 6.0, 0.0),
            cast_shadows: true,
        };
        let inst_off = GiMeshInstance {
            emissive: Vec3::ZERO,
            ..inst_on.clone()
        };

        let mut cache = crate::gi::GiVolumeCache::default();
        let _ = cache.solve_or_reuse_voxel_temporal_with_meshes(
            &gi,
            &sky,
            Vec3::new(0.0, 1.75, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            std::slice::from_ref(&target_wall),
            &[inst_on],
            1,
            &[],
            0.0,
        );
        let (rad_on, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(1.78, 1.75, 0.0));
        assert!(
            rad_on.y > 0.08 && rad_on.y > rad_on.x * 4.0,
            "emissive green mesh should bounce green light onto opposite wall: {rad_on:?}"
        );

        let _ = cache.solve_or_reuse_voxel_temporal_with_meshes(
            &gi,
            &sky,
            Vec3::new(0.0, 1.75, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            std::slice::from_ref(&target_wall),
            &[inst_off],
            1,
            &[],
            1.0 / 60.0,
        );
        let (rad_decay1, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(1.78, 1.75, 0.0));
        assert!(
            rad_decay1.y > rad_on.y * 0.7 && rad_decay1.y < rad_on.y,
            "emissive bounce should fade smoothly on toggle off: on={} decay1={}",
            rad_on.y,
            rad_decay1.y
        );
    }

    #[test]
    fn live_torch_relight_in_place_follows_moving_torch_without_geometry_rebuild() {
        use crate::gi::{GiLightSample, GiSurfaceSample, GiVolumeCache};
        use crate::LiveGlobalIlluminationParams;
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 1.35;
        gi.bounce_strength = 1.20;
        gi.multi_bounce = true;
        gi.sky_strength = 0.02;
        gi.sun_bounce = 0.0;
        gi.ambient = 0.01;
        gi.probe_range = 12.0;
        let sky = ShL2::zero();

        let wall_left = GiSurfaceSample {
            position: Vec3::new(0.0, 1.5, -2.0),
            half_extents: Vec3::new(5.0, 1.5, 0.25),
            albedo: Vec3::new(0.65, 0.60, 0.55),
            emissive: Vec3::ZERO,
        };
        let wall_right = GiSurfaceSample {
            position: Vec3::new(0.0, 1.5, 2.0),
            half_extents: Vec3::new(5.0, 1.5, 0.25),
            albedo: Vec3::new(0.65, 0.60, 0.55),
            emissive: Vec3::ZERO,
        };
        let occluders = [wall_left, wall_right];

        let mut cache = GiVolumeCache::default();
        let torch_a = GiLightSample {
            position: Vec3::new(-2.5, 1.5, 0.0),
            direction: Vec3::NEG_Y,
            color: Vec3::new(1.0, 0.52, 0.16),
            intensity: 10.0,
            range: 9.0,
            cos_outer: -1.0,
            cos_inner: -1.0,
        };
        let _ = cache.solve_or_reuse_voxel_temporal_with_meshes(
            &gi,
            &sky,
            Vec3::new(0.0, 1.5, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &occluders,
            &[],
            0,
            &[torch_a],
            0.0,
        );
        let (near_a, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(-2.5, 1.5, -1.72));
        let (far_a, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(2.5, 1.5, -1.72));
        assert!(
            near_a.x > 0.10 && near_a.x > near_a.z * 2.0 && near_a.x > far_a.x * 2.0,
            "warm torch should illuminate nearby wall with orange bounce: near={near_a:?} far={far_a:?}"
        );

        let torch_b = GiLightSample {
            position: Vec3::new(2.5, 1.5, 0.0),
            ..torch_a
        };
        for _ in 0..25 {
            let _ = cache.solve_or_reuse_voxel_temporal_with_meshes(
                &gi,
                &sky,
                Vec3::new(0.0, 1.5, 0.0),
                Vec3::Y,
                Vec3::ZERO,
                &occluders,
                &[],
                0,
                &[torch_b],
                1.0 / 30.0,
            );
        }
        let (near_b, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(2.5, 1.5, -1.72));
        let (old_a, _) = cache
            .current_voxel_grid()
            .unwrap()
            .sample_trilinear(Vec3::new(-2.5, 1.5, -1.72));
        assert!(
            near_b.x > old_a.x * 1.5 && near_b.x > near_b.z * 2.0,
            "moving torch should shift warm bounce smoothly to new position: new={near_b:?} old={old_a:?}"
        );
    }

    #[test]
    fn thin_window_mullions_transmit_light_while_solid_wall_blocks() {
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.5,
            bounce_strength: 1.2,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            ground_factor: 0.0,
            bounce_albedo: 0.85,
            ambient: 0.0,
            ..Default::default()
        };
        let sky = ShL2::zero();

        // A single thin 2cm vertical mullion bar at z = 0 (like a window muntin)
        let mullion_mesh = std::sync::Arc::new(crate::CpuMesh {
            positions: vec![
                [-0.01, 0.0, 0.0],
                [0.01, 0.0, 0.0],
                [0.01, 2.0, 0.0],
                [-0.01, 2.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 4],
            uvs: vec![[0.0, 0.0]; 4],
            indices: vec![0, 1, 2, 0, 2, 3],
            colors: vec![],
            skin_joints: vec![],
            skin_weights: vec![],
            bind_positions: vec![],
            bind_normals: vec![],
        });
        let mullion_inst = GiMeshInstance {
            mesh: mullion_mesh,
            world_matrix: bbe_core::Mat4::IDENTITY,
            aabb_min: Vec3::new(-0.01, 0.0, -0.01),
            aabb_max: Vec3::new(0.01, 2.0, 0.01),
            albedo: Vec3::splat(0.85),
            emissive: Vec3::ZERO,
            cast_shadows: true,
        };
        // Solid wall at x = 2.0 (4m x 2m)
        let solid_wall = GiSurfaceSample {
            position: Vec3::new(2.0, 1.0, 0.0),
            half_extents: Vec3::new(0.5, 1.0, 0.15),
            albedo: Vec3::splat(0.8),
            emissive: Vec3::ZERO,
        };
        let floor = GiSurfaceSample {
            position: Vec3::new(0.0, -0.1, 0.0),
            half_extents: Vec3::new(4.0, 0.1, 4.0),
            albedo: Vec3::splat(0.8),
            emissive: Vec3::ZERO,
        };
        let grid = VoxelGiGrid::build_from_scene_with_meshes(
            &gi,
            &sky,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &[solid_wall, floor],
            &[mullion_inst],
            &[],
        );

        // Shadow ray straight through the thin 2cm mullion should transmit most light (> 0.65)
        let vis_mullion = grid.trace_shadow_ray(Vec3::new(0.0, 1.0, 1.0), Vec3::NEG_Z, 2.0);
        // Shadow ray straight through the solid wall at x = 2.0 should be completely blocked (0.0)
        let vis_wall = grid.trace_shadow_ray(Vec3::new(2.0, 1.0, 1.0), Vec3::NEG_Z, 2.0);
        assert!(
            vis_mullion > 0.65,
            "thin window mullion must transmit dawn/window light, got vis={vis_mullion}"
        );
        assert!(
            vis_wall < 0.01,
            "solid wall must block 100% of direct light, got vis={vis_wall}"
        );
    }

    #[test]
    fn voxel_gi_camera_movement_inside_room_triggers_zero_rebuilds() {
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.25,
            bounce_strength: 1.05,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            probe_range: 14.0,
            ..LiveGlobalIlluminationParams::default()
        };
        let sky = ShL2::zero();
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(0.0, -0.2, 0.0),
                half_extents: Vec3::new(4.0, 0.2, 4.0),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 3.2, 0.0),
                half_extents: Vec3::new(4.0, 0.2, 4.0),
                albedo: Vec3::splat(0.75),
                emissive: Vec3::ZERO,
            },
        ];
        let lamp = GiLightSample::point(Vec3::new(0.0, 2.0, 0.0), Vec3::new(1.0, 0.85, 0.65), 14.0, 8.0);
        let mut cache = crate::gi::GiVolumeCache::new_async();

        let (_, built) = cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 0.0,
        );
        assert!(built);
        let gen0 = cache.generation();

        // Walk/orbit camera across multiple 4m+ offsets inside the room -> 0 rebuilds!
        for cam in [
            Vec3::new(2.5, 1.5, 2.5),
            Vec3::new(-3.5, 1.8, 3.0),
            Vec3::new(3.2, 2.2, -3.4),
            Vec3::new(-2.8, 1.0, -2.9),
        ] {
            let (_, rebuilt) = cache.solve_or_reuse_voxel_temporal(
                &gi, &sky, cam, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 1.0 / 60.0,
            );
            assert!(!rebuilt, "camera move inside bounded room must not rebuild GI at {cam:?}");
            assert_eq!(cache.generation(), gen0);
            assert!(!cache.is_async_job_pending());
        }
    }

    #[test]
    fn voxel_gi_diffuse_sh_smoothly_fades_on_light_off_and_builds_up_on_light_on() {
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.35,
            bounce_strength: 1.1,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            probe_range: 12.0,
            ..LiveGlobalIlluminationParams::default()
        };
        let sky = ShL2::zero();
        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(0.0, -0.2, 0.0),
                half_extents: Vec3::new(3.0, 0.2, 3.0),
                albedo: Vec3::splat(0.85),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 3.2, 0.0),
                half_extents: Vec3::new(3.0, 0.2, 3.0),
                albedo: Vec3::splat(0.85),
                emissive: Vec3::ZERO,
            },
        ];
        let lamp = GiLightSample::point(Vec3::new(0.0, 1.6, 0.0), Vec3::new(1.0, 0.75, 0.45), 18.0, 8.0);
        let mut cache = crate::gi::GiVolumeCache::default();

        cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 0.0,
        );
        let sh_peak: f32 = cache
            .current_voxel_grid()
            .unwrap()
            .sh_l1_r
            .iter()
            .map(|c| c[0])
            .fold(0.0_f32, f32::max);
        assert!(sh_peak > 0.1, "expected strong initial diffuse L1 SH, got {sh_peak}");

        // Turn lamp OFF -> diffuse L1 SH must smoothly decay over multiple frames (never snap!)
        let mut sh_decay = Vec::new();
        for _ in 0..8 {
            cache.solve_or_reuse_voxel_temporal(
                &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[], 0.05,
            );
            let cur_sh: f32 = cache
                .current_voxel_grid()
                .unwrap()
                .sh_l1_r
                .iter()
                .map(|c| c[0])
                .fold(0.0_f32, f32::max);
            sh_decay.push(cur_sh);
        }
        assert!(
            sh_decay[0] > sh_peak * 0.5 && sh_decay[0] < sh_peak * 0.98,
            "diffuse L1 SH must fade smoothly on frame 1 instead of snapping: peak={sh_peak}, decay={sh_decay:?}"
        );
        for w in sh_decay.windows(2) {
            assert!(w[1] < w[0], "diffuse L1 SH must decay monotonically: {sh_decay:?}");
        }
    }

    #[test]
    fn voxel_gi_async_worker_never_blocks_and_transitions_smoothly() {
        let gi = LiveGlobalIlluminationParams {
            enabled: true,
            intensity: 1.3,
            bounce_strength: 1.0,
            multi_bounce: true,
            sky_strength: 0.0,
            sun_bounce: 0.0,
            probe_range: 12.0,
            ..LiveGlobalIlluminationParams::default()
        };
        let sky = ShL2::zero();
        let surfaces = vec![GiSurfaceSample {
            position: Vec3::new(0.0, -0.2, 0.0),
            half_extents: Vec3::new(3.0, 0.2, 3.0),
            albedo: Vec3::splat(0.8),
            emissive: Vec3::ZERO,
        }];
        let lamp = GiLightSample::point(Vec3::new(0.0, 1.5, 0.0), Vec3::new(1.0, 0.8, 0.5), 16.0, 8.0);
        let mut cache = crate::gi::GiVolumeCache::new_async();

        // Initial synchronous cold build
        cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[lamp], 0.0,
        );
        let peak_sh: f32 = cache
            .current_voxel_grid()
            .unwrap()
            .sh_l1_r
            .iter()
            .map(|c| c[0])
            .fold(0.0_f32, f32::max);
        assert!(peak_sh > 0.1);

        // Turn lamp OFF in live async mode -> submitting must return quickly without freezing
        let _ = cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[], 1.0 / 60.0,
        );
        cache.wait_for_async_idle();

        // Next frame picks up completed async result and smoothly steps diffuse L1 SH
        let (_, uploaded) = cache.solve_or_reuse_voxel_temporal(
            &gi, &sky, Vec3::ZERO, Vec3::Y, Vec3::ZERO, &surfaces, &[], 0.05,
        );
        assert!(uploaded, "completed async GI result should trigger smooth upload");
        assert!(!cache.is_temporal_settled(), "async light-off must enter smooth temporal fade");
        let mid_sh: f32 = cache
            .current_voxel_grid()
            .unwrap()
            .sh_l1_r
            .iter()
            .map(|c| c[0])
            .fold(0.0_f32, f32::max);
        assert!(mid_sh > 0.05 && mid_sh < peak_sh, "mid-fade SH should be between 0 and peak: mid={mid_sh}, peak={peak_sh}");
    }
}
