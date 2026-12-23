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

pub fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, alpha: f32) -> f32 {
    let a2 = alpha * alpha;
    let ggx_v = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).max(0.0).sqrt();
    let ggx_l = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).max(0.0).sqrt();
    0.5 / (ggx_v + ggx_l).max(1e-7)
}

pub fn v_smith_ggx_correlated_anisotropic(
    at: f32,
    ab: f32,
    to_v: f32,
    bo_v: f32,
    to_l: f32,
    bo_l: f32,
    n_dot_v: f32,
    n_dot_l: f32,
) -> f32 {
    let lambda_v = n_dot_l * Vec3::new(at * to_v, ab * bo_v, n_dot_v).length();
    let lambda_l = n_dot_v * Vec3::new(at * to_l, ab * bo_l, n_dot_l).length();
    0.5 / (lambda_v + lambda_l).max(1e-7)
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

pub fn f16_to_f32(bits: u16) -> f32 {
    let sign = ((bits & 0x8000) as u32) << 16;
    let exp = ((bits >> 10) & 0x1F) as i32;
    let mant = (bits & 0x03FF) as u32;
    if exp == 0 {
        if mant == 0 {
            return f32::from_bits(sign);
        }
        let mut m = mant;
        let mut e = -14_i32;
        while (m & 0x0400) == 0 {
            m <<= 1;
            e -= 1;
        }
        m &= 0x03FF;
        let f_exp = ((e + 127) as u32) << 23;
        return f32::from_bits(sign | f_exp | (m << 13));
    }
    if exp == 31 {
        let f_mant = if mant == 0 { 0 } else { (mant << 13) | 0x0040_0000 };
        return f32::from_bits(sign | 0x7F80_0000 | f_mant);
    }
    let f_exp = ((exp - 15 + 127) as u32) << 23;
    f32::from_bits(sign | f_exp | (mant << 13))
}

const EMBEDDED_DFG_LUT_RG16F: &[u8] = include_bytes!("../assets/dfg_lut_128x128_rg16f.bin");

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
        Self::from_embedded_default()
    }

    pub fn from_embedded_default() -> Self {
        let count = (DFG_LUT_SIZE * DFG_LUT_SIZE) as usize;
        if EMBEDDED_DFG_LUT_RG16F.len() != count * 4 {
            return Self::generate(DFG_LUT_SIZE, DFG_LUT_SIZE, 64);
        }
        let mut rgba32f = Vec::with_capacity(count);
        for chunk in EMBEDDED_DFG_LUT_RG16F.chunks_exact(4) {
            let r_bits = u16::from_le_bytes([chunk[0], chunk[1]]);
            let g_bits = u16::from_le_bytes([chunk[2], chunk[3]]);
            let scale = f16_to_f32(r_bits).clamp(0.0, 1.0);
            let bias = f16_to_f32(g_bits).clamp(0.0, 1.0);
            let directional_albedo = (scale + bias).clamp(0.0, 1.0);
            rgba32f.push([scale, bias, directional_albedo, 1.0]);
        }
        Self {
            width: DFG_LUT_SIZE,
            height: DFG_LUT_SIZE,
            rgba32f,
        }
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

    pub fn embedded_rg16f_bytes() -> Option<(u32, u32, &'static [u8])> {
        let expected = (DFG_LUT_SIZE as usize) * (DFG_LUT_SIZE as usize) * 4;
        if EMBEDDED_DFG_LUT_RG16F.len() == expected {
            Some((DFG_LUT_SIZE, DFG_LUT_SIZE, EMBEDDED_DFG_LUT_RG16F))
        } else {
            None
        }
    }

    pub fn to_rg16f_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.rgba32f.len() * 4);
        for texel in &self.rgba32f {
            bytes.extend_from_slice(&f32_to_f16(texel[0]).to_le_bytes());
            bytes.extend_from_slice(&f32_to_f16(texel[1]).to_le_bytes());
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

pub const MAX_GI_PROBES: usize = 256;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct GiProbeL1 {
    pub sh_r: [f32; 4],
    pub sh_g: [f32; 4],
    pub sh_b: [f32; 4],
    pub meta: [f32; 4],
}

#[derive(Clone, Debug)]
pub struct GiProbeVolume {
    pub origin: Vec3,
    pub cell_size: Vec3,
    pub dims: [u32; 3],
    pub intensity: f32,
    pub enabled: bool,
    pub probes: Vec<GiProbeL1>,
    pub center_sh: ShL2,
}

impl Default for GiProbeVolume {
    fn default() -> Self {
        Self {
            origin: Vec3::ZERO,
            cell_size: Vec3::ONE,
            dims: [1, 1, 1],
            intensity: 1.0,
            enabled: false,
            probes: vec![GiProbeL1::default()],
            center_sh: ShL2::zero(),
        }
    }
}

impl GiProbeVolume {
    #[inline]
    pub fn probe_index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] as usize + y) * self.dims[0] as usize + x
    }

    pub fn sample_irradiance_unscaled(&self, world_pos: Vec3, normal: Vec3) -> Option<Vec3> {
        if self.probes.is_empty() || self.dims[0] == 0 || self.dims[1] == 0 || self.dims[2] == 0 {
            return None;
        }
        let n = normal.normalize_or_zero();
        let cell = Vec3::new(
            self.cell_size.x.max(1e-4),
            self.cell_size.y.max(1e-4),
            self.cell_size.z.max(1e-4),
        );
        let max_idx = [
            (self.dims[0] as i32 - 1).max(0),
            (self.dims[1] as i32 - 1).max(0),
            (self.dims[2] as i32 - 1).max(0),
        ];
        let min_cell = cell.x.min(cell.y).min(cell.z);
        let biased_pos = world_pos + n * (min_cell * 0.25);
        let gx = ((biased_pos.x - self.origin.x) / cell.x).clamp(0.0, max_idx[0] as f32);
        let gy = ((biased_pos.y - self.origin.y) / cell.y).clamp(0.0, max_idx[1] as f32);
        let gz = ((biased_pos.z - self.origin.z) / cell.z).clamp(0.0, max_idx[2] as f32);
        let bx = gx.floor() as i32;
        let by = gy.floor() as i32;
        let bz = gz.floor() as i32;
        let fx = gx - bx as f32;
        let fy = gy - by as f32;
        let fz = gz - bz as f32;

        let basis = [1.0f32, n.y, n.z, n.x];
        let mut acc = Vec3::ZERO;
        let mut w_sum = 0.0f32;

        for dz in 0..2 {
            let pz = (bz + dz).min(max_idx[2]) as usize;
            let wz = if dz == 1 { fz } else { 1.0 - fz };
            for dy in 0..2 {
                let py = (by + dy).min(max_idx[1]) as usize;
                let wy = if dy == 1 { fy } else { 1.0 - fy };
                for dx in 0..2 {
                    let px = (bx + dx).min(max_idx[0]) as usize;
                    let wx = if dx == 1 { fx } else { 1.0 - fx };
                    let idx = self.probe_index(px, py, pz);
                    let Some(&p) = self.probes.get(idx) else {
                        continue;
                    };
                    if p.meta[0] < 0.5 {
                        continue;
                    }
                    let p_pos = self.origin
                        + Vec3::new(px as f32 * cell.x, py as f32 * cell.y, pz as f32 * cell.z);
                    let to_probe_v = p_pos - world_pos;
                    let dist = to_probe_v.length();
                    let to_probe = (to_probe_v + Vec3::new(0.0, 1e-5, 0.0)).normalize_or_zero();
                    let w_dir = ((to_probe.dot(n) + 1.0) * 0.5).max(0.0);
                    let mean_d = p.meta[2];
                    let mean_d2 = p.meta[3];
                    let mut w_vis = 1.0_f32;
                    if mean_d > 1e-4 && dist > mean_d {
                        let variance = (mean_d2 - mean_d * mean_d).max(1e-4);
                        let delta = dist - mean_d;
                        let cheb = variance / (variance + delta * delta);
                        w_vis = (cheb * cheb * cheb).max(0.05);
                    }
                    let w = wx * wy * wz * (w_dir * w_dir + 0.001) * w_vis;
                    let r = (p.sh_r[0] * basis[0]
                        + p.sh_r[1] * basis[1]
                        + p.sh_r[2] * basis[2]
                        + p.sh_r[3] * basis[3])
                        .max(0.0);
                    let g = (p.sh_g[0] * basis[0]
                        + p.sh_g[1] * basis[1]
                        + p.sh_g[2] * basis[2]
                        + p.sh_g[3] * basis[3])
                        .max(0.0);
                    let b = (p.sh_b[0] * basis[0]
                        + p.sh_b[1] * basis[1]
                        + p.sh_b[2] * basis[2]
                        + p.sh_b[3] * basis[3])
                        .max(0.0);
                    acc += Vec3::new(r, g, b) * w;
                    w_sum += w;
                }
            }
        }
        if w_sum <= 1e-5 {
            None
        } else {
            Some(acc / w_sum)
        }
    }

    pub fn sample_irradiance(&self, world_pos: Vec3, normal: Vec3) -> Vec3 {
        if !self.enabled {
            return Vec3::ZERO;
        }
        match self.sample_irradiance_unscaled(world_pos, normal) {
            Some(v) => v * self.intensity,
            None => self.center_sh.evaluate_irradiance(normal) * self.intensity,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub(crate) struct RayHitInfo {
    pub(crate) pos: Vec3,
    pub(crate) normal: Vec3,
    pub(crate) albedo: Vec3,
    pub(crate) emissive: Vec3,
    pub(crate) is_backface: bool,
}

#[inline]
fn intersect_ray_aabb(
    origin: Vec3,
    dir: Vec3,
    center: Vec3,
    half_extents: Vec3,
    max_t: f32,
) -> Option<(f32, Vec3, bool)> {
    let bmin = center - half_extents;
    let bmax = center + half_extents;

    let mut tmin = 0.0005f32;
    let mut tmax = max_t;
    let mut hit_axis = -1i32;
    let mut hit_sign = 0.0f32;
    let mut exit_axis = -1i32;
    let mut exit_sign = 0.0f32;

    let orig_a = [origin.x, origin.y, origin.z];
    let dir_a = [dir.x, dir.y, dir.z];
    let min_a = [bmin.x, bmin.y, bmin.z];
    let max_a = [bmax.x, bmax.y, bmax.z];

    for axis in 0..3 {
        let d = dir_a[axis];
        if d.abs() < 1e-7 {
            if orig_a[axis] < min_a[axis] || orig_a[axis] > max_a[axis] {
                return None;
            }
        } else {
            let inv_d = 1.0 / d;
            let mut t0 = (min_a[axis] - orig_a[axis]) * inv_d;
            let mut t1 = (max_a[axis] - orig_a[axis]) * inv_d;
            let mut n0 = -1.0f32;
            let mut n1 = 1.0f32;
            if t0 > t1 {
                std::mem::swap(&mut t0, &mut t1);
                std::mem::swap(&mut n0, &mut n1);
            }
            if t0 > tmin {
                tmin = t0;
                hit_axis = axis as i32;
                hit_sign = n0;
            }
            if t1 < tmax {
                tmax = t1;
                exit_axis = axis as i32;
                exit_sign = n1;
            }
            if tmax < tmin {
                return None;
            }
        }
    }

    if hit_axis >= 0 && tmin > 0.0005 && tmin < max_t {
        let mut n = [0.0f32; 3];
        n[hit_axis as usize] = hit_sign;
        return Some((tmin, Vec3::from_array(n), false));
    }
    if exit_axis >= 0 && tmax > 0.0005 && tmax < max_t {
        let mut n = [0.0f32; 3];
        n[exit_axis as usize] = exit_sign;
        return Some((tmax, Vec3::from_array(n), true));
    }
    None
}

#[inline]
fn fibonacci_sphere_dir(i: usize, n: usize) -> Vec3 {
    let golden_angle = 2.399_963_2_f32;
    let y = 1.0 - (2.0 * (i as f32 + 0.5)) / (n as f32);
    let r = (1.0 - y * y).max(0.0).sqrt();
    let theta = golden_angle * (i as f32);
    Vec3::new(theta.cos() * r, y, theta.sin() * r).normalize_or_zero()
}

#[inline]
fn pack_l1_probe(
    c0: Vec3,
    c1_y: Vec3,
    c1_z: Vec3,
    c1_x: Vec3,
    valid: f32,
    sky_vis: f32,
    mean_dist: f32,
    mean_dist_sq: f32,
) -> GiProbeL1 {
    let k0 = LAMBERT_A0 * SH_C0;
    let k1 = LAMBERT_A1 * SH_C1;
    GiProbeL1 {
        sh_r: [c0.x * k0, c1_y.x * k1, c1_z.x * k1, c1_x.x * k1],
        sh_g: [c0.y * k0, c1_y.y * k1, c1_z.y * k1, c1_x.y * k1],
        sh_b: [c0.z * k0, c1_y.z * k1, c1_z.z * k1, c1_x.z * k1],
        meta: [valid, sky_vis, mean_dist, mean_dist_sq],
    }
}

#[derive(Copy, Clone, Debug)]
struct GiBvhNode {
    bounds_min: Vec3,
    bounds_max: Vec3,
    first: u32,
    count: u32,
}

pub(crate) struct GiSurfaceBvh<'a> {
    surfaces: &'a [GiSurfaceSample],
    nodes: Vec<GiBvhNode>,
    indices: Vec<usize>,
}

impl<'a> GiSurfaceBvh<'a> {
    pub(crate) fn build(surfaces: &'a [GiSurfaceSample]) -> Self {
        let count = surfaces.len();
        if count == 0 {
            return Self {
                surfaces,
                nodes: Vec::new(),
                indices: Vec::new(),
            };
        }
        let mut indices: Vec<usize> = (0..count).collect();
        let mut nodes: Vec<GiBvhNode> = Vec::with_capacity(count * 2);
        nodes.push(GiBvhNode {
            bounds_min: Vec3::ZERO,
            bounds_max: Vec3::ZERO,
            first: 0,
            count: 0,
        });
        let mut stack: Vec<(usize, usize, usize)> = Vec::with_capacity(64);
        stack.push((0, 0, count));
        while let Some((node_idx, start, end)) = stack.pop() {
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            let mut cmin = Vec3::splat(f32::INFINITY);
            let mut cmax = Vec3::splat(f32::NEG_INFINITY);
            for &si in &indices[start..end] {
                let s = &surfaces[si];
                bmin = bmin.min(s.position - s.half_extents);
                bmax = bmax.max(s.position + s.half_extents);
                cmin = cmin.min(s.position);
                cmax = cmax.max(s.position);
            }
            let n = end - start;
            if n <= 4 {
                nodes[node_idx] = GiBvhNode {
                    bounds_min: bmin,
                    bounds_max: bmax,
                    first: start as u32,
                    count: n as u32,
                };
                continue;
            }
            let c_ext = cmax - cmin;
            let b_ext = bmax - bmin;
            let ext = if c_ext.length_squared() > 1e-8 {
                c_ext
            } else {
                b_ext
            };
            let axis = if ext.x >= ext.y && ext.x >= ext.z {
                0
            } else if ext.y >= ext.z {
                1
            } else {
                2
            };
            let mid = start + n / 2;
            let slice = &mut indices[start..end];
            slice.select_nth_unstable_by(mid - start, |&a, &b| {
                surfaces[a].position[axis].total_cmp(&surfaces[b].position[axis])
            });
            let left = nodes.len();
            nodes.push(GiBvhNode {
                bounds_min: Vec3::ZERO,
                bounds_max: Vec3::ZERO,
                first: 0,
                count: 0,
            });
            nodes.push(GiBvhNode {
                bounds_min: Vec3::ZERO,
                bounds_max: Vec3::ZERO,
                first: 0,
                count: 0,
            });
            nodes[node_idx] = GiBvhNode {
                bounds_min: bmin,
                bounds_max: bmax,
                first: left as u32,
                count: 0,
            };
            stack.push((left + 1, mid, end));
            stack.push((left, start, mid));
        }
        Self {
            surfaces,
            nodes,
            indices,
        }
    }

    fn inv_dir(dir: Vec3) -> [f32; 3] {
        let inv = |d: f32| {
            if d.abs() < 1e-7 {
                if d.is_sign_negative() {
                    f32::NEG_INFINITY
                } else {
                    f32::INFINITY
                }
            } else {
                1.0 / d
            }
        };
        [inv(dir.x), inv(dir.y), inv(dir.z)]
    }

    fn slab_hit(bmin: Vec3, bmax: Vec3, origin: Vec3, inv_d: [f32; 3], t_min: f32, t_max: f32) -> bool {
        let mut t0 = t_min;
        let mut t1 = t_max;
        for a in 0..3 {
            let inv = inv_d[a];
            if inv.is_infinite() {
                if origin[a] < bmin[a] || origin[a] > bmax[a] {
                    return false;
                }
                continue;
            }
            let mut s0 = (bmin[a] - origin[a]) * inv;
            let mut s1 = (bmax[a] - origin[a]) * inv;
            if s0 > s1 {
                std::mem::swap(&mut s0, &mut s1);
            }
            t0 = t0.max(s0);
            t1 = t1.min(s1);
            if t1 < t0 {
                return false;
            }
        }
        true
    }

    fn contains_point(&self, p: Vec3) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp] as usize];
            if p.x < node.bounds_min.x
                || p.x > node.bounds_max.x
                || p.y < node.bounds_min.y
                || p.y > node.bounds_max.y
                || p.z < node.bounds_min.z
                || p.z > node.bounds_max.z
            {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                let e = s + node.count as usize;
                for &si in &self.indices[s..e] {
                    let surf = &self.surfaces[si];
                    let rel = (p - surf.position).abs();
                    if rel.x < surf.half_extents.x * 0.995
                        && rel.y < surf.half_extents.y * 0.995
                        && rel.z < surf.half_extents.z * 0.995
                    {
                        return true;
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.first;
                stack[sp + 1] = node.first + 1;
                sp += 2;
            }
        }
        false
    }

    pub(crate) fn trace_ray(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<RayHitInfo> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_d = Self::inv_dir(dir);
        let mut best_t = max_t;
        let mut best_hit: Option<RayHitInfo> = None;
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp] as usize];
            if !Self::slab_hit(node.bounds_min, node.bounds_max, origin, inv_d, 0.0, best_t) {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                let e = s + node.count as usize;
                for &si in &self.indices[s..e] {
                    let surf = &self.surfaces[si];
                    if let Some((t, normal, is_backface)) = intersect_ray_aabb(origin, dir, surf.position, surf.half_extents, best_t) {
                        if t > 0.0005 && t < best_t {
                            best_t = t;
                            best_hit = Some(RayHitInfo {
                                pos: origin + dir * t,
                                normal,
                                albedo: surf.albedo.clamp(Vec3::ZERO, Vec3::splat(0.95)),
                                emissive: surf.emissive.max(Vec3::ZERO),
                                is_backface,
                            });
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.first;
                stack[sp + 1] = node.first + 1;
                sp += 2;
            }
        }
        best_hit
    }

    pub(crate) fn is_occluded(&self, origin: Vec3, dir: Vec3, max_t: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_d = Self::inv_dir(dir);
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let node = self.nodes[stack[sp] as usize];
            if !Self::slab_hit(node.bounds_min, node.bounds_max, origin, inv_d, 0.0, max_t) {
                continue;
            }
            if node.count > 0 {
                let s = node.first as usize;
                let e = s + node.count as usize;
                for &si in &self.indices[s..e] {
                    if let Some((t, _, _)) = intersect_ray_aabb(origin, dir, self.surfaces[si].position, self.surfaces[si].half_extents, max_t) {
                        if t > 0.001 && t < max_t {
                            return true;
                        }
                    }
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = node.first;
                stack[sp + 1] = node.first + 1;
                sp += 2;
            }
        }
        false
    }
}

fn gi_job_system() -> &'static bbe_core::JobSystem {
    static GI_JOBS: std::sync::OnceLock<bbe_core::JobSystem> = std::sync::OnceLock::new();
    GI_JOBS.get_or_init(|| {
        let mut cfg = bbe_core::JobPoolConfig::default();
        cfg.inline_threshold = 16;
        bbe_core::JobSystem::new(cfg)
    })
}

struct CachedProbeRay {
    dir: Vec3,
    hit_pos: Vec3,
    hit_normal: Vec3,
    albedo: Vec3,
    direct_rad: Vec3,
    hit_surface: bool,
}

pub fn clamp_gi_dims(dims: [u32; 3]) -> [u32; 3] {
    let mut d = [dims[0].max(1), dims[1].max(1), dims[2].max(1)];
    while (d[0] as usize)
        .saturating_mul(d[1] as usize)
        .saturating_mul(d[2] as usize)
        > MAX_GI_PROBES
    {
        let max_axis = if d[0] >= d[1] && d[0] >= d[2] {
            0
        } else if d[1] >= d[2] {
            1
        } else {
            2
        };
        if d[max_axis] <= 1 {
            break;
        }
        d[max_axis] -= 1;
    }
    d
}

pub fn solve_world_gi_volume_with_grid(
    gi: &LiveGlobalIlluminationParams,
    sky_sh: &ShL2,
    origin: Vec3,
    cell_size: Vec3,
    dims: [u32; 3],
    ray_count: usize,
    sun_dir: Vec3,
    sun_color: Vec3,
    surfaces: &[GiSurfaceSample],
    lights: &[GiLightSample],
) -> GiProbeVolume {
    let dims = clamp_gi_dims(dims);
    let dx = dims[0] as usize;
    let dy = dims[1] as usize;
    let dz = dims[2] as usize;
    let total = dx * dy * dz;
    if !gi.enabled || gi.intensity <= 1e-4 {
        return GiProbeVolume {
            origin,
            cell_size,
            dims,
            intensity: 0.0,
            enabled: false,
            probes: vec![GiProbeL1::default(); total],
            center_sh: *sky_sh,
        };
    }

    let n_rays = ray_count.clamp(16, 256);
    let d_omega = (4.0 * PI) / (n_rays as f32);
    let ray_dirs: Vec<Vec3> = (0..n_rays).map(|i| fibonacci_sphere_dir(i, n_rays)).collect();

    let surf_slice = &surfaces[..surfaces.len().min(96)];
    let light_slice = &lights[..lights.len().min(32)];

    let sun_dir_n = sun_dir.normalize_or_zero();
    let sun_up = sun_dir_n.y.max(0.0);
    let sky_w = gi.sky_strength.clamp(0.0, 2.5);
    let bounce_w = gi.bounce_strength.clamp(0.0, 2.0);
    let rho = (gi.bounce_albedo.clamp(0.0, 0.95) * bounce_w.min(1.0)).clamp(0.0, 0.92);
    let sun_bounce_w = gi.sun_bounce.clamp(0.0, 2.5);
    let amb_col = Vec3::from_array(gi.ambient_color) * gi.ambient.clamp(0.0, 1.5);
    let max_trace_dist = (gi.probe_range.clamp(4.0, 96.0)) * 2.0;

    let bvh = GiSurfaceBvh::build(surf_slice);
    let jobs = gi_job_system();
    let probe_slots: Vec<std::sync::OnceLock<(GiProbeL1, Vec<CachedProbeRay>)>> =
        (0..total).map(|_| std::sync::OnceLock::new()).collect();

    let idx3 = |x: usize, y: usize, z: usize| -> usize { (z * dy + y) * dx + x };

    jobs.parallel_for(total, |id| {
        let x = id % dx;
        let y = (id / dx) % dy;
        let z = id / (dx * dy);
        if z >= dz {
            return;
        }
        let p = origin
            + Vec3::new(
                x as f32 * cell_size.x,
                y as f32 * cell_size.y,
                z as f32 * cell_size.z,
            );
        if bvh.contains_point(p) {
            return;
        }

        let mut backfaces = 0usize;
        let mut sky_hits = 0usize;
        let mut sum_dist = 0.0f32;
        let mut sum_dist_sq = 0.0f32;
        let mut rays_for_probe = Vec::with_capacity(n_rays);

        let mut c0 = Vec3::ZERO;
        let mut c1_y = Vec3::ZERO;
        let mut c1_z = Vec3::ZERO;
        let mut c1_x = Vec3::ZERO;

        for &dir in &ray_dirs {
            if let Some(hit) = bvh.trace_ray(p, dir, max_trace_dist) {
                if hit.is_backface {
                    backfaces += 1;
                    rays_for_probe.push(CachedProbeRay {
                        dir,
                        hit_pos: hit.pos,
                        hit_normal: hit.normal,
                        albedo: Vec3::ZERO,
                        direct_rad: Vec3::ZERO,
                        hit_surface: false,
                    });
                    continue;
                }
                let mut direct_rad = hit.emissive;
                let shadow_origin = hit.pos + hit.normal * 0.025;

                if sun_up > 1e-4 && sun_bounce_w > 1e-4 {
                    let ndl = hit.normal.dot(sun_dir_n).max(0.0);
                    if ndl > 1e-4 && !bvh.is_occluded(shadow_origin, sun_dir_n, max_trace_dist) {
                        direct_rad +=
                            (hit.albedo / PI) * sun_color * (ndl * sun_bounce_w * bounce_w);
                    }
                }

                for l in light_slice {
                    let to_l = l.position - hit.pos;
                    let dist_sq = to_l.length_squared();
                    let max_r = l.range.max(0.25);
                    if dist_sq < 1e-4 || dist_sq > max_r * max_r {
                        continue;
                    }
                    let dist = dist_sq.sqrt();
                    let l_dir = to_l / dist;
                    let ndl = hit.normal.dot(l_dir).max(0.0);
                    if ndl <= 1e-4 {
                        continue;
                    }
                    if !bvh.is_occluded(shadow_origin, l_dir, (dist - 0.03).max(0.005)) {
                        let r2 = (dist_sq / (max_r * max_r)).min(1.0);
                        let window = (1.0 - r2 * r2).max(0.0);
                        let atten = (window * window) / (1.0 + dist_sq);
                        direct_rad += (hit.albedo / PI)
                            * l.color
                            * (l.intensity * atten * ndl * bounce_w);
                    }
                }

                let w_rad = direct_rad * d_omega;
                c0 += w_rad * SH_C0;
                c1_y += w_rad * (SH_C1 * dir.y);
                c1_z += w_rad * (SH_C1 * dir.z);
                c1_x += w_rad * (SH_C1 * dir.x);

                let hd = (hit.pos - p).length().min(max_trace_dist);
                sum_dist += hd;
                sum_dist_sq += hd * hd;
                rays_for_probe.push(CachedProbeRay {
                    dir,
                    hit_pos: hit.pos,
                    hit_normal: hit.normal,
                    albedo: hit.albedo,
                    direct_rad,
                    hit_surface: true,
                });
            } else {
                sky_hits += 1;
                sum_dist += max_trace_dist;
                sum_dist_sq += max_trace_dist * max_trace_dist;
                let sky_rad = sky_sh.evaluate_radiance(dir).max(Vec3::ZERO) * sky_w;
                let w_rad = sky_rad * d_omega;
                c0 += w_rad * SH_C0;
                c1_y += w_rad * (SH_C1 * dir.y);
                c1_z += w_rad * (SH_C1 * dir.z);
                c1_x += w_rad * (SH_C1 * dir.x);

                rays_for_probe.push(CachedProbeRay {
                    dir,
                    hit_pos: Vec3::ZERO,
                    hit_normal: Vec3::ZERO,
                    albedo: Vec3::ZERO,
                    direct_rad: sky_rad,
                    hit_surface: false,
                });
            }
        }

        if (backfaces as f32) / (n_rays as f32) > 0.25 {
            return;
        }

        let sky_vis = (sky_hits as f32) / (n_rays as f32);
        let valid_rays = (n_rays.saturating_sub(backfaces)).max(1) as f32;
        let mean_d = sum_dist / valid_rays;
        let mean_d2 = sum_dist_sq / valid_rays;
        c0 += amb_col * (1.0 / (LAMBERT_A0 * SH_C0));
        let _ = probe_slots[id].set((
            pack_l1_probe(c0, c1_y, c1_z, c1_x, 1.0, sky_vis, mean_d, mean_d2),
            rays_for_probe,
        ));
    });

    let mut probes = vec![GiProbeL1::default(); total];
    let mut cached_rays: Vec<Vec<CachedProbeRay>> = (0..total).map(|_| Vec::new()).collect();
    for (id, slot) in probe_slots.into_iter().enumerate() {
        if let Some((p, rays)) = slot.into_inner() {
            probes[id] = p;
            cached_rays[id] = rays;
        }
    }

    let mut volume = GiProbeVolume {
        origin,
        cell_size,
        dims,
        intensity: gi.intensity.clamp(0.0, 3.0),
        enabled: true,
        probes,
        center_sh: *sky_sh,
    };

    if gi.multi_bounce && rho > 1e-4 {
        for _bounce_pass in 0..2 {
            let next_slots: Vec<std::sync::OnceLock<GiProbeL1>> =
                (0..total).map(|_| std::sync::OnceLock::new()).collect();
            jobs.parallel_for(total, |id| {
                if volume.probes[id].meta[0] < 0.5 || cached_rays[id].is_empty() {
                    return;
                }
                let sky_vis = volume.probes[id].meta[1];
                let mean_d = volume.probes[id].meta[2];
                let mean_d2 = volume.probes[id].meta[3];
                let mut c0 = Vec3::ZERO;
                let mut c1_y = Vec3::ZERO;
                let mut c1_z = Vec3::ZERO;
                let mut c1_x = Vec3::ZERO;

                for ray in &cached_rays[id] {
                    let mut rad = ray.direct_rad;
                    if ray.hit_surface {
                        if let Some(prev_irr) =
                            volume.sample_irradiance_unscaled(ray.hit_pos, ray.hit_normal)
                        {
                            rad += (ray.albedo * rho / PI) * prev_irr;
                        }
                    }
                    let w_rad = rad * d_omega;
                    c0 += w_rad * SH_C0;
                    c1_y += w_rad * (SH_C1 * ray.dir.y);
                    c1_z += w_rad * (SH_C1 * ray.dir.z);
                    c1_x += w_rad * (SH_C1 * ray.dir.x);
                }

                c0 += amb_col * (1.0 / (LAMBERT_A0 * SH_C0));
                let _ = next_slots[id].set(pack_l1_probe(c0, c1_y, c1_z, c1_x, 1.0, sky_vis, mean_d, mean_d2));
            });
            let mut next_probes = volume.probes.clone();
            for (id, slot) in next_slots.into_iter().enumerate() {
                if let Some(p) = slot.into_inner() {
                    next_probes[id] = p;
                }
            }
            volume.probes = next_probes;
        }
    }

    let cx = dx / 2;
    let cy = dy / 2;
    let cz = dz / 2;
    let center_id = idx3(cx, cy, cz).min(total.saturating_sub(1));
    let center_pos = origin
        + Vec3::new(cx as f32 * cell_size.x, cy as f32 * cell_size.y, cz as f32 * cell_size.z);
    let mut best_probe = volume.probes[center_id];
    if best_probe.meta[0] < 0.5 {
        let mut best_d2 = f32::MAX;
        for pz in 0..dz {
            for py in 0..dy {
                for px in 0..dx {
                    let p = volume.probes[idx3(px, py, pz)];
                    if p.meta[0] >= 0.5 {
                        let p_pos = origin
                            + Vec3::new(
                                px as f32 * cell_size.x,
                                py as f32 * cell_size.y,
                                pz as f32 * cell_size.z,
                            );
                        let d2 = p_pos.distance_squared(center_pos);
                        if d2 < best_d2 {
                            best_d2 = d2;
                            best_probe = p;
                        }
                    }
                }
            }
        }
    }
    let cp = best_probe;
    if cp.meta[0] >= 0.5 {
        let mut center_sh = ShL2::zero();
        let inv_k0 = 1.0 / (LAMBERT_A0 * SH_C0).max(1e-5);
        let inv_k1 = 1.0 / (LAMBERT_A1 * SH_C1).max(1e-5);
        center_sh.coeffs[0] = Vec3::new(cp.sh_r[0], cp.sh_g[0], cp.sh_b[0]) * inv_k0;
        center_sh.coeffs[1] = Vec3::new(cp.sh_r[1], cp.sh_g[1], cp.sh_b[1]) * inv_k1;
        center_sh.coeffs[2] = Vec3::new(cp.sh_r[2], cp.sh_g[2], cp.sh_b[2]) * inv_k1;
        center_sh.coeffs[3] = Vec3::new(cp.sh_r[3], cp.sh_g[3], cp.sh_b[3]) * inv_k1;
        center_sh.scale(volume.intensity);
        volume.center_sh = center_sh;
    } else {
        let mut fallback = *sky_sh;
        fallback.scale(volume.intensity * sky_w);
        volume.center_sh = fallback;
    }

    volume
}

pub fn solve_world_gi_volume(
    gi: &LiveGlobalIlluminationParams,
    sky_sh: &ShL2,
    focus_center: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    surfaces: &[GiSurfaceSample],
    lights: &[GiLightSample],
) -> GiProbeVolume {
    let dims = [6u32, 4u32, 6u32];
    let range = gi.probe_range.clamp(6.0, 64.0);
    let cell_xz = (range / (dims[0] as f32 - 1.0)).max(0.5);
    let cell_y = ((range * 0.55) / (dims[1] as f32 - 1.0)).max(0.5);
    let cell_size = Vec3::new(cell_xz, cell_y, cell_xz);
    let snap = Vec3::new(
        (focus_center.x / cell_xz).round() * cell_xz,
        (focus_center.y / cell_y).round() * cell_y,
        (focus_center.z / cell_xz).round() * cell_xz,
    );
    let half_span = Vec3::new(
        cell_xz * (dims[0] as f32 - 1.0) * 0.5,
        cell_y * (dims[1] as f32 - 1.0) * 0.35,
        cell_xz * (dims[2] as f32 - 1.0) * 0.5,
    );
    let origin = snap - half_span;

    solve_world_gi_volume_with_grid(
        gi,
        sky_sh,
        origin,
        cell_size,
        dims,
        32,
        sun_dir,
        sun_color,
        surfaces,
        lights,
    )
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
    let vol = solve_world_gi_volume(
        gi,
        sky_sh,
        focus_center,
        sun_dir,
        sun_color,
        surfaces,
        lights,
    );
    vol.center_sh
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
    fn embedded_dfg_lut_matches_monte_carlo_and_anisotropic_smith_ggx_matches_isotropic() {
        let lut = DfgLut::generate_default();
        assert_eq!(lut.width(), DFG_LUT_SIZE);
        assert_eq!(lut.height(), DFG_LUT_SIZE);
        for &(nov, rough) in &[(0.95_f32, 0.05_f32), (0.5, 0.5), (0.15, 0.85), (0.8, 0.25)] {
            let sampled = lut.sample(nov, rough);
            let integrated = super::integrate_dfg_brdf(nov, rough, 128);
            assert!(
                (sampled[0] - integrated[0]).abs() < 0.025,
                "scale mismatch at ({nov}, {rough}): {} vs {}",
                sampled[0],
                integrated[0]
            );
            assert!(
                (sampled[1] - integrated[1]).abs() < 0.025,
                "bias mismatch at ({nov}, {rough}): {} vs {}",
                sampled[1],
                integrated[1]
            );
        }
        let n = Vec3::Y;
        let t = Vec3::X;
        let b = Vec3::Z;
        let v = Vec3::new(0.45, 0.72, 0.52).normalize();
        let l = Vec3::new(-0.35, 0.81, 0.47).normalize();
        let a = 0.32_f32;
        let iso = super::v_smith_ggx_correlated(n.dot(v), n.dot(l), a);
        let aniso = super::v_smith_ggx_correlated_anisotropic(
            a,
            a,
            t.dot(v),
            b.dot(v),
            t.dot(l),
            b.dot(l),
            n.dot(v),
            n.dot(l),
        );
        assert!((iso - aniso).abs() < 1e-5, "iso={iso} vs aniso={aniso}");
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

    fn aces_tonemap_srgb(c: Vec3) -> [u8; 3] {
        let map = |x: f32| -> u8 {
            let v = x.max(0.0);
            let mapped = (v * (2.51 * v + 0.03)) / (v * (2.43 * v + 0.59) + 0.14);
            let srgb = mapped.clamp(0.0, 1.0).powf(1.0 / 2.2);
            (srgb * 255.0).round().clamp(0.0, 255.0) as u8
        };
        [map(c.x), map(c.y), map(c.z)]
    }

    fn draw_bitmap_label(img: &mut image::RgbImage, start_x: u32, start_y: u32, text: &str, color: [u8; 3]) {
        let glyph = |ch: char| -> [u8; 5] {
            match ch {
                'G' => [0b01110, 0b10000, 0b10110, 0b10001, 0b01110],
                'I' => [0b11111, 0b00100, 0b00100, 0b00100, 0b11111],
                'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b01110],
                'F' => [0b11111, 0b10000, 0b11110, 0b10000, 0b10000],
                'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001],
                ' ' => [0, 0, 0, 0, 0],
                _ => [0, 0, 0, 0, 0],
            }
        };
        let scale = 3u32;
        let mut cx = start_x;
        for ch in text.chars() {
            let rows = glyph(ch);
            for (ry, row) in rows.iter().enumerate() {
                for rx in 0..5u32 {
                    if (row >> (4 - rx)) & 1 == 1 {
                        for sy in 0..scale {
                            for sx in 0..scale {
                                let px = cx + rx * scale + sx;
                                let py = start_y + (ry as u32) * scale + sy;
                                if px < img.width() && py < img.height() {
                                    img.put_pixel(px, py, image::Rgb(color));
                                }
                            }
                        }
                    }
                }
            }
            cx += 6 * scale;
        }
    }

    #[test]
    fn cornell_box_gi_volume_proves_real_spatial_color_bleeding_and_zero_leaks() {
        use super::{
            GiLightSample, GiSurfaceBvh, GiSurfaceSample, LiveGlobalIlluminationParams,
            solve_world_gi_volume_with_grid,
        };

        let surfaces = vec![
            GiSurfaceSample {
                position: Vec3::new(0.0, -0.25, 0.0),
                half_extents: Vec3::new(2.75, 0.25, 2.75),
                albedo: Vec3::new(0.78, 0.78, 0.78),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 5.25, 0.0),
                half_extents: Vec3::new(2.75, 0.25, 2.75),
                albedo: Vec3::new(0.78, 0.78, 0.78),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 2.5, -2.75),
                half_extents: Vec3::new(2.75, 2.75, 0.25),
                albedo: Vec3::new(0.78, 0.78, 0.78),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 2.5, 2.75),
                half_extents: Vec3::new(2.75, 2.75, 0.25),
                albedo: Vec3::new(0.55, 0.55, 0.55),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(-2.75, 2.5, 0.0),
                half_extents: Vec3::new(0.25, 2.75, 2.75),
                albedo: Vec3::new(0.88, 0.06, 0.05),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(2.75, 2.5, 0.0),
                half_extents: Vec3::new(0.25, 2.75, 2.75),
                albedo: Vec3::new(0.06, 0.88, 0.09),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 4.96, 0.0),
                half_extents: Vec3::new(0.65, 0.05, 0.65),
                albedo: Vec3::ONE,
                emissive: Vec3::new(4.2, 3.9, 3.3),
            },
            GiSurfaceSample {
                position: Vec3::new(-0.85, 1.35, -0.55),
                half_extents: Vec3::new(0.68, 1.35, 0.68),
                albedo: Vec3::new(0.82, 0.82, 0.82),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.95, 0.75, 0.55),
                half_extents: Vec3::new(0.68, 0.75, 0.68),
                albedo: Vec3::new(0.82, 0.82, 0.82),
                emissive: Vec3::ZERO,
            },
        ];

        let lights = vec![GiLightSample {
            position: Vec3::new(0.0, 4.65, 0.0),
            color: Vec3::new(1.0, 0.94, 0.84),
            intensity: 16.0,
            range: 14.0,
        }];

        let bright_blue_sky = ShL2::project_environment(|_| Vec3::new(0.1, 0.35, 2.5), 256);
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 0.85;
        gi.bounce_strength = 1.2;
        gi.bounce_albedo = 0.85;
        gi.ambient = 0.0;
        gi.sky_strength = 1.0;
        gi.multi_bounce = true;
        gi.probe_range = 10.0;

        let vol = solve_world_gi_volume_with_grid(
            &gi,
            &bright_blue_sky,
            Vec3::new(-2.6, 0.35, -2.6),
            Vec3::new(1.04, 0.86, 1.04),
            [6, 6, 6],
            128,
            Vec3::Y,
            Vec3::new(2.0, 2.0, 2.0),
            &surfaces,
            &lights,
        );

        let left_face_irr = vol.sample_irradiance(Vec3::new(-1.54, 1.35, -0.55), Vec3::NEG_X);
        let right_face_irr = vol.sample_irradiance(Vec3::new(1.64, 0.75, 0.55), Vec3::X);
        let ceiling_irr = vol.sample_irradiance(Vec3::new(0.0, 4.98, -1.5), Vec3::NEG_Y);

        assert!(
            left_face_irr.x > left_face_irr.y * 1.4 && left_face_irr.x > 0.05,
            "expected strong red bounce on left face, got {:?}",
            left_face_irr
        );
        assert!(
            right_face_irr.y > right_face_irr.x * 1.4 && right_face_irr.y > 0.05,
            "expected strong green bounce on right face, got {:?}",
            right_face_irr
        );
        assert!(
            ceiling_irr.x > 0.05 && ceiling_irr.y > 0.05,
            "expected bounced light on ceiling, got {:?}",
            ceiling_irr
        );
        assert!(
            vol.probes.iter().any(|p| p.meta[0] < 0.5),
            "expected inside-wall/box probes to be marked invalid by leak guard"
        );
        for p in &vol.probes {
            for v in p.sh_r.iter().chain(&p.sh_g).chain(&p.sh_b).chain(&p.meta) {
                assert!(v.is_finite(), "non-finite GI probe value detected");
            }
        }

        if let Ok(out_path) = std::env::var("BBE_RENDER_CORNELL_PNG") {
            let panel_w = 400u32;
            let panel_h = 400u32;
            let mut img = image::RgbImage::new(panel_w * 2, panel_h);
            let cam_pos = Vec3::new(0.0, 2.5, 2.42);
            let fov_scale = (74.0_f32.to_radians() * 0.5).tan();
            let bvh = GiSurfaceBvh::build(&surfaces);

            for py in 0..panel_h {
                for px in 0..panel_w {
                    let ndc_x = ((px as f32 + 0.5) / panel_w as f32) * 2.0 - 1.0;
                    let ndc_y = 1.0 - ((py as f32 + 0.5) / panel_h as f32) * 2.0;
                    let ray_dir = Vec3::new(ndc_x * fov_scale, ndc_y * fov_scale, -1.0).normalize();

                    let (col_off, col_on) = if let Some(hit) = bvh.trace_ray(cam_pos, ray_dir, 40.0) {
                        let mut direct = hit.emissive;
                        let sh_orig = hit.pos + hit.normal * 0.015;
                        for l in &lights {
                            let to_l = l.position - hit.pos;
                            let dist_sq = to_l.length_squared();
                            let dist = dist_sq.sqrt();
                            if dist > 1e-4 && dist < l.range {
                                let l_dir = to_l / dist;
                                let ndl = hit.normal.dot(l_dir).max(0.0);
                                if ndl > 1e-4 && !bvh.is_occluded(sh_orig, l_dir, (dist - 0.03).max(0.005)) {
                                    let rf = (1.0 - dist / l.range).max(0.0);
                                    let atten = (rf * rf) / (1.0 + dist_sq * 0.18);
                                    direct += (hit.albedo / PI) * l.color * (l.intensity * atten * ndl);
                                }
                            }
                        }
                        let gi_irr = vol.sample_irradiance(hit.pos, hit.normal);
                        let indirect = (hit.albedo / PI) * gi_irr;
                        (aces_tonemap_srgb(direct), aces_tonemap_srgb(direct + indirect))
                    } else {
                        ([10, 10, 14], [10, 10, 14])
                    };

                    img.put_pixel(px, py, image::Rgb(col_off));
                    img.put_pixel(px + panel_w, py, image::Rgb(col_on));
                }
            }
            for py in 0..panel_h {
                img.put_pixel(panel_w - 1, py, image::Rgb([230, 230, 235]));
                img.put_pixel(panel_w, py, image::Rgb([230, 230, 235]));
            }
            draw_bitmap_label(&mut img, 14, 14, "GI OFF", [245, 245, 250]);
            draw_bitmap_label(&mut img, panel_w + 14, 14, "GI ON", [120, 255, 160]);
            if let Some(parent) = std::path::Path::new(&out_path).parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            img.save(&out_path).expect("failed to save cornell GI proof png");
        }
    }


    #[test]
    fn oversized_gi_dims_clamped_and_safe_to_sample() {
        let clamped = super::clamp_gi_dims([10, 10, 10]);
        let product = (clamped[0] as usize) * (clamped[1] as usize) * (clamped[2] as usize);
        assert!(product <= super::MAX_GI_PROBES);
        let mut gi = super::LiveGlobalIlluminationParams::default();
        gi.enabled = false;
        let vol = super::solve_world_gi_volume_with_grid(
            &gi,
            &super::ShL2::default(),
            bbe_core::Vec3::ZERO,
            bbe_core::Vec3::ONE,
            [10, 10, 10],
            16,
            bbe_core::Vec3::Y,
            bbe_core::Vec3::ONE,
            &[],
            &[],
        );
        assert_eq!(
            vol.probes.len(),
            (vol.dims[0] as usize) * (vol.dims[1] as usize) * (vol.dims[2] as usize)
        );
        assert!(vol.probes.len() <= super::MAX_GI_PROBES);
        let _ = vol.sample_irradiance_unscaled(bbe_core::Vec3::new(99.0, 99.0, 99.0), bbe_core::Vec3::Y);
    }

    #[test]
    fn wave2d_gi_chebyshev_depth_moments_and_indoor_center_fallback() {
        let mut vol = super::GiProbeVolume {
            origin: Vec3::ZERO,
            cell_size: Vec3::splat(4.0),
            dims: [2, 1, 1],
            intensity: 1.0,
            enabled: true,
            probes: vec![
                super::GiProbeL1 {
                    sh_r: [10.0, 0.0, 0.0, 0.0],
                    sh_g: [0.0, 0.0, 0.0, 0.0],
                    sh_b: [0.0, 0.0, 0.0, 0.0],
                    // Wall at 0.5m from probe 0 (tight variance -> strong Chebyshev occlusion at 3.5m)
                    meta: [1.0, 0.0, 0.5, 0.26],
                },
                super::GiProbeL1 {
                    sh_r: [0.0, 0.0, 0.0, 0.0],
                    sh_g: [0.0, 0.0, 0.0, 0.0],
                    sh_b: [10.0, 0.0, 0.0, 0.0],
                    // Open probe 1 with mean distance 4.0m
                    meta: [1.0, 0.0, 4.0, 16.0],
                },
            ],
            center_sh: ShL2::zero(),
        };
        let irr = vol
            .sample_irradiance_unscaled(Vec3::new(3.0, 0.0, 0.0), Vec3::Y)
            .expect("valid probes");
        assert!(
            irr.z > irr.x * 5.0,
            "Chebyshev visibility must suppress occluded probe 0 (red={}) in favor of open probe 1 (blue={})",
            irr.x,
            irr.z
        );
        vol.probes[0].meta[0] = 0.0;
        assert!(vol.sample_irradiance_unscaled(Vec3::new(3.0, 0.0, 0.0), Vec3::Y).is_some());
    }
}
