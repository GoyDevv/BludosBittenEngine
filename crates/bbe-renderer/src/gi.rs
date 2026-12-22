use bbe_core::Vec3;
use std::f32::consts::PI;

pub const DFG_LUT_SIZE: u32 = 128;

const SH_C0: f32 = 0.282_094_8;
const SH_C1: f32 = 0.488_602_52;
const SH_C2_0: f32 = 1.092_548_5;
const SH_C2_1: f32 = 0.315_391_57;
const SH_C2_2: f32 = 0.546_274_24;

const LAMBERT_A0: f32 = PI;
const LAMBERT_A1: f32 = 2.0 * PI / 3.0;
const LAMBERT_A2: f32 = PI / 4.0;

pub fn sh_basis_l2(dir: Vec3) -> [f32; 9] {
    let d = dir.normalize_or_zero();
    let x = d.x;
    let y = d.y;
    let z = d.z;
    [
        SH_C0,
        SH_C1 * y,
        SH_C1 * z,
        SH_C1 * x,
        SH_C2_0 * x * y,
        SH_C2_0 * y * z,
        SH_C2_1 * (3.0 * z * z - 1.0),
        SH_C2_0 * x * z,
        SH_C2_2 * (x * x - y * y),
    ]
}

#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ShL2 {
    pub coeffs: [Vec3; 9],
}

impl ShL2 {
    pub fn zero() -> Self {
        Self {
            coeffs: [Vec3::ZERO; 9],
        }
    }

    pub fn from_coeffs(coeffs: [Vec3; 9]) -> Self {
        Self { coeffs }
    }

    pub fn add_sample(&mut self, dir: Vec3, radiance: Vec3, solid_angle: f32) {
        let basis = sh_basis_l2(dir);
        let weighted = radiance * solid_angle;
        for i in 0..9 {
            self.coeffs[i] += weighted * basis[i];
        }
    }

    pub fn scale(&mut self, factor: f32) {
        for c in &mut self.coeffs {
            *c *= factor;
        }
    }

    pub fn project_environment<F>(sample_fn: F, sample_count: u32) -> Self
    where
        F: Fn(Vec3) -> Vec3,
    {
        assert!(sample_count > 0);
        let mut sh = Self::zero();
        let n = sample_count as f32;
        let solid_angle = (4.0 * PI) / n;
        let golden_angle = PI * (3.0 - 5.0_f32.sqrt());

        for i in 0..sample_count {
            let y = 1.0 - (2.0 * (i as f32 + 0.5)) / n;
            let radius = (1.0 - y * y).max(0.0).sqrt();
            let theta = golden_angle * i as f32;
            let dir = Vec3::new(theta.cos() * radius, y, theta.sin() * radius);
            let radiance = sample_fn(dir);
            sh.add_sample(dir, radiance, solid_angle);
        }

        sh
    }

    pub fn evaluate_radiance(&self, dir: Vec3) -> Vec3 {
        let basis = sh_basis_l2(dir);
        let mut result = Vec3::ZERO;
        for i in 0..9 {
            result += self.coeffs[i] * basis[i];
        }
        result
    }

    pub fn convolve_lambertian(&self) -> Self {
        let mut out = *self;
        out.coeffs[0] *= LAMBERT_A0;
        for i in 1..4 {
            out.coeffs[i] *= LAMBERT_A1;
        }
        for i in 4..9 {
            out.coeffs[i] *= LAMBERT_A2;
        }
        out
    }

    pub fn evaluate_irradiance(&self, normal: Vec3) -> Vec3 {
        let convolved = self.convolve_lambertian();
        convolved.evaluate_radiance(normal).max(Vec3::ZERO)
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let mut coeffs = [Vec3::ZERO; 9];
        for i in 0..9 {
            coeffs[i] = self.coeffs[i].lerp(other.coeffs[i], t);
        }
        Self { coeffs }
    }

    pub fn to_gpu_vec4_array(&self) -> [[f32; 4]; 9] {
        let mut out = [[0.0; 4]; 9];
        for i in 0..9 {
            let c = self.coeffs[i];
            out[i] = [c.x, c.y, c.z, 0.0];
        }
        out
    }
}

#[derive(Clone, Debug)]
pub struct IrradianceProbeGrid {
    bounds_min: Vec3,
    bounds_max: Vec3,
    dimensions: [u32; 3],
    probes: Vec<ShL2>,
}

impl IrradianceProbeGrid {
    pub fn new(bounds_min: Vec3, bounds_max: Vec3, dimensions: [u32; 3]) -> Self {
        assert!(dimensions[0] >= 1 && dimensions[1] >= 1 && dimensions[2] >= 1);
        assert!(
            bounds_max.x >= bounds_min.x
                && bounds_max.y >= bounds_min.y
                && bounds_max.z >= bounds_min.z
        );
        let count = (dimensions[0] as usize)
            * (dimensions[1] as usize)
            * (dimensions[2] as usize);
        Self {
            bounds_min,
            bounds_max,
            dimensions,
            probes: vec![ShL2::zero(); count],
        }
    }

    pub fn bounds_min(&self) -> Vec3 {
        self.bounds_min
    }

    pub fn bounds_max(&self) -> Vec3 {
        self.bounds_max
    }

    pub fn dimensions(&self) -> [u32; 3] {
        self.dimensions
    }

    pub fn probe_count(&self) -> usize {
        self.probes.len()
    }

    pub fn probe_index(&self, x: u32, y: u32, z: u32) -> usize {
        debug_assert!(x < self.dimensions[0] && y < self.dimensions[1] && z < self.dimensions[2]);
        let dx = self.dimensions[0] as usize;
        let dy = self.dimensions[1] as usize;
        (z as usize) * dx * dy + (y as usize) * dx + (x as usize)
    }

    pub fn probe_position(&self, x: u32, y: u32, z: u32) -> Vec3 {
        let tx = if self.dimensions[0] > 1 {
            x as f32 / (self.dimensions[0] - 1) as f32
        } else {
            0.5
        };
        let ty = if self.dimensions[1] > 1 {
            y as f32 / (self.dimensions[1] - 1) as f32
        } else {
            0.5
        };
        let tz = if self.dimensions[2] > 1 {
            z as f32 / (self.dimensions[2] - 1) as f32
        } else {
            0.5
        };
        self.bounds_min + (self.bounds_max - self.bounds_min) * Vec3::new(tx, ty, tz)
    }

    pub fn probe(&self, x: u32, y: u32, z: u32) -> &ShL2 {
        let idx = self.probe_index(x, y, z);
        &self.probes[idx]
    }

    pub fn probe_mut(&mut self, x: u32, y: u32, z: u32) -> &mut ShL2 {
        let idx = self.probe_index(x, y, z);
        &mut self.probes[idx]
    }

    pub fn bake_all<F>(&mut self, sample_fn: F, samples_per_probe: u32)
    where
        F: Fn(Vec3, Vec3) -> Vec3,
    {
        for z in 0..self.dimensions[2] {
            for y in 0..self.dimensions[1] {
                for x in 0..self.dimensions[0] {
                    let pos = self.probe_position(x, y, z);
                    let sh = ShL2::project_environment(|dir| sample_fn(pos, dir), samples_per_probe);
                    let idx = self.probe_index(x, y, z);
                    self.probes[idx] = sh;
                }
            }
        }
    }

    pub fn sample_sh(&self, world_pos: Vec3) -> ShL2 {
        let extent = self.bounds_max - self.bounds_min;
        let axis_coord = |pos: f32, min: f32, ext: f32, dim: u32| -> (u32, u32, f32) {
            if dim <= 1 || ext <= 1e-6 {
                return (0, 0, 0.0);
            }
            let norm = ((pos - min) / ext).clamp(0.0, 1.0);
            let scaled = norm * (dim - 1) as f32;
            let i0 = (scaled.floor() as u32).min(dim - 1);
            let i1 = (i0 + 1).min(dim - 1);
            let frac = (scaled - i0 as f32).clamp(0.0, 1.0);
            (i0, i1, frac)
        };

        let (x0, x1, fx) = axis_coord(world_pos.x, self.bounds_min.x, extent.x, self.dimensions[0]);
        let (y0, y1, fy) = axis_coord(world_pos.y, self.bounds_min.y, extent.y, self.dimensions[1]);
        let (z0, z1, fz) = axis_coord(world_pos.z, self.bounds_min.z, extent.z, self.dimensions[2]);

        let c000 = self.probe(x0, y0, z0);
        let c100 = self.probe(x1, y0, z0);
        let c010 = self.probe(x0, y1, z0);
        let c110 = self.probe(x1, y1, z0);
        let c001 = self.probe(x0, y0, z1);
        let c101 = self.probe(x1, y0, z1);
        let c011 = self.probe(x0, y1, z1);
        let c111 = self.probe(x1, y1, z1);

        let c00 = c000.lerp(c100, fx);
        let c10 = c010.lerp(c110, fx);
        let c01 = c001.lerp(c101, fx);
        let c11 = c011.lerp(c111, fx);

        let c0 = c00.lerp(&c10, fy);
        let c1 = c01.lerp(&c11, fy);

        c0.lerp(&c1, fz)
    }

    pub fn sample_irradiance(&self, world_pos: Vec3, normal: Vec3) -> Vec3 {
        self.sample_sh(world_pos).evaluate_irradiance(normal)
    }

    pub fn as_gpu_buffer(&self) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity(self.probes.len() * 9);
        for probe in &self.probes {
            out.extend_from_slice(&probe.to_gpu_vec4_array());
        }
        out
    }
}

fn radical_inverse_vdc(mut bits: u32) -> f32 {
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    (bits as f32) * 2.328_306_4e-10
}

fn hammersley(i: u32, n: u32) -> (f32, f32) {
    (i as f32 / n as f32, radical_inverse_vdc(i))
}

fn importance_sample_ggx(xi: (f32, f32), alpha: f32) -> Vec3 {
    let a2 = alpha * alpha;
    let phi = 2.0 * PI * xi.0;
    let cos_theta = ((1.0 - xi.1) / (1.0 + (a2 - 1.0) * xi.1)).max(0.0).sqrt();
    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
    Vec3::new(phi.cos() * sin_theta, phi.sin() * sin_theta, cos_theta)
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let ggx_v = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).max(0.0).sqrt();
    let ggx_l = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).max(0.0).sqrt();
    0.5 / (ggx_v + ggx_l).max(1e-7)
}

pub fn integrate_dfg_brdf(n_dot_v: f32, roughness: f32, sample_count: u32) -> [f32; 4] {
    assert!(sample_count > 0);
    let nov = n_dot_v.clamp(1e-4, 1.0);
    let rough = roughness.clamp(0.045, 1.0);
    let alpha = rough * rough;

    let v = Vec3::new((1.0 - nov * nov).max(0.0).sqrt(), 0.0, nov);
    let mut scale_acc = 0.0_f32;
    let mut bias_acc = 0.0_f32;

    for i in 0..sample_count {
        let xi = hammersley(i, sample_count);
        let h = importance_sample_ggx(xi, alpha);
        let v_dot_h = v.dot(h).max(0.0);
        let l = (2.0 * v_dot_h * h - v).normalize_or_zero();

        let n_dot_l = l.z;
        let n_dot_h = h.z.max(1e-6);

        if n_dot_l > 0.0 {
            let vis = v_smith_ggx_correlated(nov, n_dot_l, alpha);
            let g_vis = 4.0 * vis * n_dot_l * (v_dot_h / n_dot_h);
            let fc = (1.0 - v_dot_h).powi(5);
            scale_acc += (1.0 - fc) * g_vis;
            bias_acc += fc * g_vis;
        }
    }

    let inv_n = 1.0 / sample_count as f32;
    let mut scale = (scale_acc * inv_n).max(0.0);
    let mut bias = (bias_acc * inv_n).max(0.0);
    let sum = scale + bias;
    if sum > 1.0 {
        scale /= sum;
        bias /= sum;
    }
    let directional_albedo = (scale + bias).clamp(0.0, 1.0);
    [scale, bias, directional_albedo, 1.0]
}

pub fn f32_to_f16(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;

    if exp == 255 {
        if mant == 0 {
            return sign | 0x7C00;
        }
        return sign | 0x7C00 | ((mant >> 13) as u16).max(1);
    }

    let unbiased_exp = exp - 127 + 15;
    if unbiased_exp >= 31 {
        return sign | 0x7C00;
    }
    if unbiased_exp <= 0 {
        if unbiased_exp < -10 {
            return sign;
        }
        let shifted = (mant | 0x0080_0000) >> (1 - unbiased_exp);
        let rounded = (shifted + 0x0000_1000) >> 13;
        return sign | (rounded as u16);
    }

    let rounded_mant = mant + 0x0000_1000;
    if (rounded_mant & 0x0080_0000) != 0 {
        let next_exp = unbiased_exp + 1;
        if next_exp >= 31 {
            return sign | 0x7C00;
        }
        return sign | ((next_exp as u16) << 10);
    }

    sign | ((unbiased_exp as u16) << 10) | ((rounded_mant >> 13) as u16)
}

#[derive(Clone, Debug)]
pub struct DfgLut {
    width: u32,
    height: u32,
    rgba32f: Vec<[f32; 4]>,
}

impl DfgLut {
    pub fn generate(width: u32, height: u32, sample_count: u32) -> Self {
        assert!(width > 0 && height > 0 && sample_count > 0);
        let mut rgba32f = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let roughness = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let n_dot_v = (x as f32 + 0.5) / width as f32;
                rgba32f.push(integrate_dfg_brdf(n_dot_v, roughness, sample_count));
            }
        }
        Self {
            width,
            height,
            rgba32f,
        }
    }

    pub fn generate_default() -> Self {
        Self::generate(DFG_LUT_SIZE, DFG_LUT_SIZE, 64)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba32f(&self) -> &[[f32; 4]] {
        &self.rgba32f
    }

    pub fn to_rgba32f_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.rgba32f.len() * 16);
        for texel in &self.rgba32f {
            for &channel in texel {
                bytes.extend_from_slice(&channel.to_le_bytes());
            }
        }
        bytes
    }

    pub fn to_rgba16f(&self) -> Vec<[u16; 4]> {
        self.rgba32f
            .iter()
            .map(|t| [f32_to_f16(t[0]), f32_to_f16(t[1]), f32_to_f16(t[2]), f32_to_f16(t[3])])
            .collect()
    }

    pub fn to_rgba16f_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.rgba32f.len() * 8);
        for texel in &self.rgba32f {
            for &channel in texel {
                bytes.extend_from_slice(&f32_to_f16(channel).to_le_bytes());
            }
        }
        bytes
    }

    pub fn sample(&self, n_dot_v: f32, roughness: f32) -> [f32; 4] {
        let u = n_dot_v.clamp(0.0, 1.0) * (self.width - 1) as f32;
        let v = roughness.clamp(0.0, 1.0) * (self.height - 1) as f32;

        let x0 = (u.floor() as u32).min(self.width - 1);
        let x1 = (x0 + 1).min(self.width - 1);
        let y0 = (v.floor() as u32).min(self.height - 1);
        let y1 = (y0 + 1).min(self.height - 1);

        let fx = (u - x0 as f32).clamp(0.0, 1.0);
        let fy = (v - y0 as f32).clamp(0.0, 1.0);

        let t00 = self.rgba32f[(y0 * self.width + x0) as usize];
        let t10 = self.rgba32f[(y0 * self.width + x1) as usize];
        let t01 = self.rgba32f[(y1 * self.width + x0) as usize];
        let t11 = self.rgba32f[(y1 * self.width + x1) as usize];

        let mut out = [0.0; 4];
        for c in 0..4 {
            let a = t00[c] + (t10[c] - t00[c]) * fx;
            let b = t01[c] + (t11[c] - t01[c]) * fx;
            out[c] = a + (b - a) * fy;
        }
        out
    }
}


#[derive(Copy, Clone, Debug, PartialEq)]
pub struct LiveGlobalIlluminationParams {
    pub enabled: bool,
    pub intensity: f32,
    pub bounce_strength: f32,
    pub multi_bounce: bool,
    pub sky_strength: f32,
    pub sun_bounce: f32,
    pub ground_factor: f32,
    pub bounce_albedo: f32,
    pub ambient: f32,
    pub ambient_color: [f32; 3],
    pub probe_range: f32,
}

impl Default for LiveGlobalIlluminationParams {
    fn default() -> Self {
        Self {
            enabled: true,
            intensity: 1.0,
            bounce_strength: 0.75,
            multi_bounce: true,
            sky_strength: 1.0,
            sun_bounce: 0.85,
            ground_factor: 0.45,
            bounce_albedo: 0.65,
            ambient: 0.12,
            ambient_color: [0.55, 0.62, 0.75],
            probe_range: 24.0,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct GiSurfaceSample {
    pub position: Vec3,
    pub half_extents: Vec3,
    pub albedo: Vec3,
    pub emissive: Vec3,
}

#[derive(Copy, Clone, Debug)]
pub struct GiLightSample {
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub range: f32,
}

pub fn solve_world_gi_sh(
    gi: &LiveGlobalIlluminationParams,
    sky_sh: &ShL2,
    focus_center: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    surfaces: &[GiSurfaceSample],
    lights: &[GiLightSample],
) -> ShL2 {
    if !gi.enabled || gi.intensity <= 1e-4 {
        return *sky_sh;
    }

    let range = gi.probe_range.clamp(6.0, 64.0);
    let dims = [3usize, 3usize, 3usize];
    let cell = range / 2.0;
    let snap = Vec3::new(
        (focus_center.x / cell).round() * cell,
        (focus_center.y / cell).round() * cell,
        (focus_center.z / cell).round() * cell,
    );
    let total = dims[0] * dims[1] * dims[2];
    let mut probes = vec![ShL2::zero(); total];
    let mut inside_solid = vec![false; total];

    let idx3 = |x: usize, y: usize, z: usize| -> usize { z * dims[0] * dims[1] + y * dims[0] + x };
    let sun_up = sun_dir.y.max(0.0);
    let sun_dir_n = sun_dir.normalize_or_zero();
    let base_sky_w = gi.sky_strength.clamp(0.0, 2.5);
    let bounce_w = gi.bounce_strength.clamp(0.0, 2.0) * gi.bounce_albedo.clamp(0.0, 1.0);
    let sun_bounce_w = gi.sun_bounce.clamp(0.0, 2.5) * sun_up;
    let ground_w = gi.ground_factor.clamp(0.0, 1.5);
    let amb_col = Vec3::from_array(gi.ambient_color) * gi.ambient.clamp(0.0, 1.5);

    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let p = snap
                    + Vec3::new(
                        (x as f32 - 1.0) * cell * 0.65,
                        (y as f32 - 0.5) * cell * 0.45,
                        (z as f32 - 1.0) * cell * 0.65,
                    );
                let mut occluded = false;
                for surf in surfaces.iter().take(64) {
                    let rel = (p - surf.position).abs();
                    if rel.x < surf.half_extents.x * 0.92
                        && rel.y < surf.half_extents.y * 0.92
                        && rel.z < surf.half_extents.z * 0.92
                    {
                        occluded = true;
                        break;
                    }
                }
                let id = idx3(x, y, z);
                inside_solid[id] = occluded;
                if occluded {
                    continue;
                }

                let mut sh = *sky_sh;
                sh.scale(base_sky_w);
                sh.coeffs[0] += amb_col * (1.0 / SH_C0);

                if ground_w > 1e-4 && sun_bounce_w > 1e-4 {
                    let g_rad = sun_color * (sun_bounce_w * ground_w * 0.22 * gi.bounce_albedo.clamp(0.0, 1.0));
                    sh.add_sample(Vec3::NEG_Y, g_rad, 1.8);
                }

                for surf in surfaces.iter().take(48) {
                    let to_surf = surf.position - p;
                    let dist_sq = to_surf.length_squared();
                    if dist_sq < 0.04 || dist_sq > range * range {
                        continue;
                    }
                    let dist = dist_sq.sqrt();
                    let dir = to_surf / dist;
                    let surf_radius = surf.half_extents.length().max(0.25);
                    let solid_angle = ((surf_radius * surf_radius) / (dist_sq + surf_radius * surf_radius)).min(1.5);
                    let sun_lit = (0.35 + 0.65 * sun_up) * sun_bounce_w;
                    let bounce_rad = surf.albedo * sun_color * (sun_lit * bounce_w * 0.42) + surf.emissive * bounce_w;
                    sh.add_sample(dir, bounce_rad, solid_angle);
                }

                for l in lights.iter().take(16) {
                    let to_l = l.position - p;
                    let dist_sq = to_l.length_squared();
                    let max_r = l.range.max(0.25);
                    if dist_sq > max_r * max_r || dist_sq < 0.01 {
                        continue;
                    }
                    let dist = dist_sq.sqrt();
                    let dir = to_l / dist;
                    let atten = (1.0 - dist / max_r).max(0.0);
                    let l_rad = l.color * (l.intensity * atten * atten * bounce_w * 0.28);
                    sh.add_sample(dir, l_rad, 0.85);
                }

                if sun_bounce_w > 1e-4 {
                    let sun_fill = sun_color * (sun_bounce_w * 0.08 * bounce_w);
                    sh.add_sample(-sun_dir_n, sun_fill, 0.65);
                }

                probes[id] = sh;
            }
        }
    }

    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let id = idx3(x, y, z);
                if !inside_solid[id] {
                    continue;
                }
                let mut sum = ShL2::zero();
                let mut count = 0.0f32;
                let neighbors = [
                    (x.wrapping_sub(1), y, z),
                    (x + 1, y, z),
                    (x, y.wrapping_sub(1), z),
                    (x, y + 1, z),
                    (x, y, z.wrapping_sub(1)),
                    (x, y, z + 1),
                ];
                for (nx, ny, nz) in neighbors {
                    if nx < dims[0] && ny < dims[1] && nz < dims[2] {
                        let nid = idx3(nx, ny, nz);
                        if !inside_solid[nid] {
                            for c in 0..9 {
                                sum.coeffs[c] += probes[nid].coeffs[c];
                            }
                            count += 1.0;
                        }
                    }
                }
                if count > 0.0 {
                    sum.scale(1.0 / count);
                    probes[id] = sum;
                } else {
                    let mut fallback = *sky_sh;
                    fallback.scale(base_sky_w * 0.5);
                    probes[id] = fallback;
                }
            }
        }
    }

    if gi.multi_bounce && bounce_w > 1e-4 {
        let mut next = probes.clone();
        let rho = (bounce_w * 0.32).clamp(0.0, 0.45);
        for z in 0..dims[2] {
            for y in 0..dims[1] {
                for x in 0..dims[0] {
                    let id = idx3(x, y, z);
                    let mut n_sum = ShL2::zero();
                    let mut n_cnt = 0.0f32;
                    let neighbors = [
                        (x.wrapping_sub(1), y, z),
                        (x + 1, y, z),
                        (x, y.wrapping_sub(1), z),
                        (x, y + 1, z),
                        (x, y, z.wrapping_sub(1)),
                        (x, y, z + 1),
                    ];
                    for (nx, ny, nz) in neighbors {
                        if nx < dims[0] && ny < dims[1] && nz < dims[2] {
                            let nid = idx3(nx, ny, nz);
                            if !inside_solid[nid] {
                                for c in 0..9 {
                                    n_sum.coeffs[c] += probes[nid].coeffs[c];
                                }
                                n_cnt += 1.0;
                            }
                        }
                    }
                    if n_cnt > 0.0 {
                        let inv_n = rho / n_cnt;
                        for c in 0..9 {
                            next[id].coeffs[c] = probes[id].coeffs[c] * (1.0 - rho * 0.35) + n_sum.coeffs[c] * inv_n;
                        }
                    }
                }
            }
        }
        probes = next;
    }

    let center_id = idx3(1, 1, 1);
    let mut out = probes[center_id];
    out.scale(gi.intensity.clamp(0.0, 3.0));
    out
}

#[cfg(test)]
mod tests {
    use super::{DFG_LUT_SIZE, DfgLut, IrradianceProbeGrid, ShL2, f32_to_f16, sh_basis_l2};
    use bbe_core::Vec3;
    use std::f32::consts::PI;

    #[test]
    fn sh_projection_recovers_constant_radiance_and_lambertian_irradiance() {
        let constant_radiance = Vec3::new(0.8, 0.5, 0.25);
        let sh = ShL2::project_environment(|_| constant_radiance, 4096);

        for dir in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::NEG_Y,
            Vec3::new(1.0, 2.0, -3.0).normalize(),
        ] {
            let reconstructed = sh.evaluate_radiance(dir);
            assert!(
                (reconstructed - constant_radiance).length() < 1e-2,
                "expected {:?}, got {:?}",
                constant_radiance,
                reconstructed
            );

            let irradiance = sh.evaluate_irradiance(dir);
            let expected_irradiance = constant_radiance * PI;
            assert!(
                (irradiance - expected_irradiance).length() < 2e-2,
                "expected irradiance {:?}, got {:?}",
                expected_irradiance,
                irradiance
            );
        }
    }

    #[test]
    fn sh_projection_preserves_l2_basis_orthonormality() {
        for band in 0..9 {
            let sh = ShL2::project_environment(
                |dir| {
                    let b = sh_basis_l2(dir)[band];
                    Vec3::splat(b)
                },
                4096,
            );
            for i in 0..9 {
                let expected = if i == band { 1.0 } else { 0.0 };
                assert!(
                    (sh.coeffs[i].x - expected).abs() < 1.5e-2,
                    "band {} coeff {}: expected {}, got {}",
                    band,
                    i,
                    expected,
                    sh.coeffs[i].x
                );
            }
        }
    }

    #[test]
    fn irradiance_probe_grid_trilinearly_interpolates_probes() {
        let mut grid = IrradianceProbeGrid::new(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(10.0, 10.0, 10.0),
            [2, 2, 2],
        );
        assert_eq!(grid.probe_count(), 8);

        grid.bake_all(
            |pos, _| Vec3::new(pos.x * 0.1, pos.y * 0.1, pos.z * 0.1),
            512,
        );

        let center_irrad = grid.sample_irradiance(Vec3::new(5.0, 5.0, 5.0), Vec3::Y);
        let expected = Vec3::splat(0.5 * PI);
        assert!(
            (center_irrad - expected).length() < 5e-2,
            "expected {:?}, got {:?}",
            expected,
            center_irrad
        );
        assert_eq!(grid.as_gpu_buffer().len(), 8 * 9);
    }

    #[test]
    fn dfg_brdf_lut_128x128_conserves_energy_and_exports_f16_and_f32() {
        let lut = DfgLut::generate(DFG_LUT_SIZE, DFG_LUT_SIZE, 64);
        assert_eq!(lut.width(), 128);
        assert_eq!(lut.height(), 128);
        assert_eq!(lut.rgba32f().len(), 128 * 128);
        assert_eq!(lut.to_rgba32f_bytes().len(), 128 * 128 * 16);
        assert_eq!(lut.to_rgba16f_bytes().len(), 128 * 128 * 8);

        for texel in lut.rgba32f() {
            let scale = texel[0];
            let bias = texel[1];
            let total = scale + bias;
            assert!(scale >= 0.0 && scale <= 1.0);
            assert!(bias >= 0.0 && bias <= 1.0);
            assert!(
                total > 0.0 && total <= 1.0 + 1e-4,
                "energy violation: scale={}, bias={}, total={}",
                scale,
                bias,
                total
            );
            assert!((texel[2] - total.min(1.0)).abs() < 1e-5);
            assert_eq!(texel[3], 1.0);
        }

        let smooth_normal_inc = lut.sample(0.95, 0.05);
        assert!(
            smooth_normal_inc[0] > 0.90 && smooth_normal_inc[1] < 0.05,
            "smooth normal incidence expected high scale & low bias, got {:?}",
            smooth_normal_inc
        );

        let smooth_grazing = lut.sample(0.05, 0.05);
        assert!(
            smooth_grazing[1] > smooth_normal_inc[1],
            "grazing angle must exhibit stronger Fresnel bias: {:?} vs {:?}",
            smooth_grazing,
            smooth_normal_inc
        );

        assert_eq!(f32_to_f16(0.0), 0x0000);
        assert_eq!(f32_to_f16(1.0), 0x3C00);
        assert_eq!(f32_to_f16(0.5), 0x3800);
    }
}
