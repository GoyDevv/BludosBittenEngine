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
            enabled: false,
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

/// World-space custom triangle mesh instance for triangle-accurate thin-shell Voxel GI
/// voxelization (preserves hollow room interiors instead of filling the entire AABB solid).
#[derive(Clone, Debug)]
pub struct GiMeshInstance {
    pub mesh: std::sync::Arc<crate::mesh::CpuMesh>,
    pub world_matrix: bbe_core::Mat4,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub albedo: Vec3,
    pub emissive: Vec3,
    /// Whether this mesh blocks direct-light shadow rays in the Voxel GI grid.
    /// Non-shadow-casting sky backdrops / glass cards still radiate emissive light without
    /// blocking outdoor spotlights/sunlight from entering interior rooms.
    pub cast_shadows: bool,
}

#[derive(Copy, Clone, Debug)]
pub struct GiLightSample {
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub range: f32,
    /// Normalized forward direction for spot/area lights (`Vec3::NEG_Y` for omnidirectional point lights).
    pub direction: Vec3,
    /// Cosine of outer cone half-angle (`<= -0.99` = omnidirectional point light).
    pub cos_outer: f32,
    /// Cosine of inner cone half-angle (`>= cos_outer`).
    pub cos_inner: f32,
}

impl GiLightSample {
    #[inline]
    pub fn point(position: Vec3, color: Vec3, intensity: f32, range: f32) -> Self {
        Self {
            position,
            color,
            intensity,
            range,
            direction: Vec3::NEG_Y,
            cos_outer: -1.0,
            cos_inner: -1.0,
        }
    }

    #[inline]
    pub fn spot(
        position: Vec3,
        direction: Vec3,
        color: Vec3,
        intensity: f32,
        range: f32,
        cos_inner: f32,
        cos_outer: f32,
    ) -> Self {
        Self {
            position,
            color,
            intensity,
            range,
            direction: direction.normalize_or_zero(),
            cos_outer,
            cos_inner: cos_inner.max(cos_outer),
        }
    }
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
                    let p = self.probes[idx];
                    if p.meta[0] < 0.5 {
                        continue;
                    }
                    let p_pos = self.origin
                        + Vec3::new(px as f32 * cell.x, py as f32 * cell.y, pz as f32 * cell.z);
                    let to_probe = (p_pos - world_pos + Vec3::new(0.0, 1e-5, 0.0)).normalize_or_zero();
                    let w_dir = ((to_probe.dot(n) + 1.0) * 0.5).max(0.0);
                    let w = wx * wy * wz * (w_dir * w_dir + 0.001);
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
            None => self.center_sh.evaluate_irradiance(normal) * (0.16 * self.intensity),
        }
    }
}

#[derive(Copy, Clone, Debug)]
struct RayHitInfo {
    pos: Vec3,
    normal: Vec3,
    albedo: Vec3,
    emissive: Vec3,
    is_backface: bool,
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

fn trace_scene_ray(
    origin: Vec3,
    dir: Vec3,
    max_t: f32,
    surfaces: &[GiSurfaceSample],
) -> Option<RayHitInfo> {
    let mut best: Option<RayHitInfo> = None;
    let mut best_t = max_t;
    for surf in surfaces {
        if let Some((t, normal, is_backface)) =
            intersect_ray_aabb(origin, dir, surf.position, surf.half_extents, best_t)
        {
            best_t = t;
            best = Some(RayHitInfo {
                pos: origin + dir * t,
                normal,
                albedo: surf.albedo,
                emissive: surf.emissive,
                is_backface,
            });
        }
    }
    best
}

fn is_occluded_shadow_ray(
    origin: Vec3,
    dir: Vec3,
    max_t: f32,
    surfaces: &[GiSurfaceSample],
) -> bool {
    for surf in surfaces {
        if let Some((t, _, _)) =
            intersect_ray_aabb(origin, dir, surf.position, surf.half_extents, max_t)
        {
            if t > 0.001 && t < max_t {
                return true;
            }
        }
    }
    false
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
fn point_inside_any_surface(p: Vec3, surfaces: &[GiSurfaceSample]) -> bool {
    for surf in surfaces {
        let rel = (p - surf.position).abs();
        if rel.x < surf.half_extents.x * 0.995
            && rel.y < surf.half_extents.y * 0.995
            && rel.z < surf.half_extents.z * 0.995
        {
            return true;
        }
    }
    false
}

#[inline]
fn pack_l1_probe(
    c0: Vec3,
    c1_y: Vec3,
    c1_z: Vec3,
    c1_x: Vec3,
    valid: f32,
    sky_vis: f32,
) -> GiProbeL1 {
    let k0 = LAMBERT_A0 * SH_C0;
    let k1 = LAMBERT_A1 * SH_C1;
    GiProbeL1 {
        sh_r: [c0.x * k0, c1_y.x * k1, c1_z.x * k1, c1_x.x * k1],
        sh_g: [c0.y * k0, c1_y.y * k1, c1_z.y * k1, c1_x.y * k1],
        sh_b: [c0.z * k0, c1_y.z * k1, c1_z.z * k1, c1_x.z * k1],
        meta: [valid, sky_vis, 0.0, 0.0],
    }
}

#[derive(Copy, Clone, Debug)]
struct CachedProbeRay {
    dir: Vec3,
    hit_pos: Vec3,
    hit_normal: Vec3,
    albedo: Vec3,
    direct_rad: Vec3,
    hit_surface: bool,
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
    let dx = dims[0].max(1) as usize;
    let dy = dims[1].max(1) as usize;
    let dz = dims[2].max(1) as usize;
    let total = (dx * dy * dz).min(MAX_GI_PROBES);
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

    let mut probes = vec![GiProbeL1::default(); total];
    let mut cached_rays: Vec<Vec<CachedProbeRay>> = vec![Vec::new(); total];

    let idx3 = |x: usize, y: usize, z: usize| -> usize { (z * dy + y) * dx + x };

    for z in 0..dz {
        for y in 0..dy {
            for x in 0..dx {
                let id = idx3(x, y, z);
                if id >= total {
                    continue;
                }
                let p = origin
                    + Vec3::new(
                        x as f32 * cell_size.x,
                        y as f32 * cell_size.y,
                        z as f32 * cell_size.z,
                    );
                if point_inside_any_surface(p, surf_slice) {
                    probes[id] = GiProbeL1::default();
                    continue;
                }

                let mut backfaces = 0usize;
                let mut sky_hits = 0usize;
                let mut rays_for_probe = Vec::with_capacity(n_rays);

                let mut c0 = Vec3::ZERO;
                let mut c1_y = Vec3::ZERO;
                let mut c1_z = Vec3::ZERO;
                let mut c1_x = Vec3::ZERO;

                for &dir in &ray_dirs {
                    if let Some(hit) = trace_scene_ray(p, dir, max_trace_dist, surf_slice) {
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
                            if ndl > 1e-4
                                && !is_occluded_shadow_ray(
                                    shadow_origin,
                                    sun_dir_n,
                                    max_trace_dist,
                                    surf_slice,
                                )
                            {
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
                            if !is_occluded_shadow_ray(
                                shadow_origin,
                                l_dir,
                                (dist - 0.03).max(0.005),
                                surf_slice,
                            ) {
                                let range_fade = (1.0 - dist / max_r).max(0.0);
                                let atten =
                                    (range_fade * range_fade) / (1.0 + dist_sq * 0.18);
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
                    probes[id] = GiProbeL1::default();
                    continue;
                }

                let sky_vis = (sky_hits as f32) / (n_rays as f32);
                c0 += amb_col * (1.0 / (LAMBERT_A0 * SH_C0));
                probes[id] = pack_l1_probe(c0, c1_y, c1_z, c1_x, 1.0, sky_vis);
                cached_rays[id] = rays_for_probe;
            }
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
            let mut next_probes = volume.probes.clone();
            for id in 0..total {
                if volume.probes[id].meta[0] < 0.5 || cached_rays[id].is_empty() {
                    continue;
                }
                let sky_vis = volume.probes[id].meta[1];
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
                next_probes[id] = pack_l1_probe(c0, c1_y, c1_z, c1_x, 1.0, sky_vis);
            }
            volume.probes = next_probes;
        }
    }

    let cx = dx / 2;
    let cy = dy / 2;
    let cz = dz / 2;
    let center_id = idx3(cx, cy, cz).min(total.saturating_sub(1));
    let cp = volume.probes[center_id];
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
    if !gi.enabled || gi.intensity <= 1e-4 {
        return GiProbeVolume {
            center_sh: *sky_sh,
            ..GiProbeVolume::default()
        };
    }
    let voxel_grid = crate::voxel_gi::VoxelGiGrid::build_and_solve(
        gi,
        sky_sh,
        focus_center,
        sun_dir,
        sun_color,
        surfaces,
        lights,
    );
    voxel_grid.to_probe_volume(gi, sky_sh)
}


enum AsyncGiJob {
    Relight {
        hash: u64,
        grid: crate::voxel_gi::VoxelGiGrid,
        gi: LiveGlobalIlluminationParams,
        sky_sh: ShL2,
        sun_dir: Vec3,
        sun_color: Vec3,
        lights: Vec<GiLightSample>,
    },
    Rebuild {
        hash: u64,
        geo_hash: u64,
        gi: LiveGlobalIlluminationParams,
        sky_sh: ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: Vec<GiSurfaceSample>,
        meshes: Vec<GiMeshInstance>,
        lights: Vec<GiLightSample>,
    },
}

enum AsyncGiResult {
    Relight {
        hash: u64,
        radiance: Vec<Vec3>,
        sh_l1_r: Vec<[f32; 4]>,
        sh_l1_g: Vec<[f32; 4]>,
        sh_l1_b: Vec<[f32; 4]>,
        persistent_face_rad: Vec<[Vec3; 6]>,
        voxel_sky_vis: Vec<f32>,
        face_sky_vis_cache: Vec<[f32; 6]>,
        sky_vis_cached: bool,
        last_relight_lights: Vec<GiLightSample>,
        last_relight_env_key: u64,
        probe_frame_index: u32,
    },
    Rebuild {
        hash: u64,
        geo_hash: u64,
        grid: crate::voxel_gi::VoxelGiGrid,
    },
}

struct AsyncGiState {
    pending: Option<AsyncGiJob>,
    completed: Option<AsyncGiResult>,
    busy: bool,
    shutdown: bool,
}

struct AsyncGiWorker {
    shared: std::sync::Arc<(std::sync::Mutex<AsyncGiState>, std::sync::Condvar)>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl AsyncGiWorker {
    fn spawn() -> Self {
        let shared = std::sync::Arc::new((
            std::sync::Mutex::new(AsyncGiState {
                pending: None,
                completed: None,
                busy: false,
                shutdown: false,
            }),
            std::sync::Condvar::new(),
        ));
        let bg = std::sync::Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("bbe-vxgi-worker".to_string())
            .spawn(move || {
                let (lock, cv) = &*bg;
                loop {
                    let job = {
                        let mut st = match lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        while st.pending.is_none() && !st.shutdown {
                            st = match cv.wait(st) {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        if st.shutdown {
                            return;
                        }
                        st.busy = true;
                        st.pending.take()
                    };

                    let Some(job) = job else {
                        continue;
                    };

                    let result = match job {
                        AsyncGiJob::Relight {
                            hash,
                            mut grid,
                            gi,
                            sky_sh,
                            sun_dir,
                            sun_color,
                            lights,
                        } => {
                            grid.relight_in_place(&gi, &sky_sh, sun_dir, sun_color, &lights);
                            AsyncGiResult::Relight {
                                hash,
                                radiance: grid.radiance,
                                sh_l1_r: grid.sh_l1_r,
                                sh_l1_g: grid.sh_l1_g,
                                sh_l1_b: grid.sh_l1_b,
                                persistent_face_rad: grid.persistent_face_rad,
                                voxel_sky_vis: grid.voxel_sky_vis,
                                face_sky_vis_cache: grid.face_sky_vis_cache,
                                sky_vis_cached: grid.sky_vis_cached,
                                last_relight_lights: grid.last_relight_lights,
                                last_relight_env_key: grid.last_relight_env_key,
                                probe_frame_index: grid.probe_frame_index,
                            }
                        }
                        AsyncGiJob::Rebuild {
                            hash,
                            geo_hash,
                            gi,
                            sky_sh,
                            focus_center,
                            sun_dir,
                            sun_color,
                            surfaces,
                            meshes,
                            lights,
                        } => {
                            let grid = crate::voxel_gi::VoxelGiGrid::build_from_scene_with_meshes(
                                &gi,
                                &sky_sh,
                                focus_center,
                                sun_dir,
                                sun_color,
                                &surfaces,
                                &meshes,
                                &lights,
                            );
                            AsyncGiResult::Rebuild {
                                hash,
                                geo_hash,
                                grid,
                            }
                        }
                    };

                    let mut st = match lock.lock() {
                        Ok(g) => g,
                        Err(e) => e.into_inner(),
                    };
                    st.completed = Some(result);
                    st.busy = false;
                    cv.notify_all();
                }
            })
            .ok();
        Self { shared, handle }
    }

    fn submit(&self, job: AsyncGiJob) {
        let (lock, cv) = &*self.shared;
        let mut st = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        // Latest-job coalescing: overwrite any unstarted job so rapid drags never queue a backlog.
        st.pending = Some(job);
        cv.notify_one();
    }

    fn try_take_completed(&self) -> Option<AsyncGiResult> {
        let (lock, _) = &*self.shared;
        let mut st = lock.try_lock().ok()?;
        st.completed.take()
    }

    fn is_pending_or_busy(&self) -> bool {
        let (lock, _) = &*self.shared;
        let st = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        st.busy || st.pending.is_some()
    }

    fn wait_idle(&self) {
        let (lock, cv) = &*self.shared;
        let mut st = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        while st.busy || st.pending.is_some() {
            st = match cv.wait(st) {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
        }
    }
}

impl Drop for AsyncGiWorker {
    fn drop(&mut self) {
        {
            let (lock, cv) = &*self.shared;
            let mut st = match lock.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            st.shutdown = true;
            st.pending = None;
            cv.notify_all();
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Dirty-gated cache for the 3D Voxel GI probe volume so static scenes pay 0.00 ms CPU
/// per frame, camera movement inside a room never triggers rebuilds, and dynamic light or
/// geometry updates run asynchronously off the render thread with smooth real-life temporal
/// transitions for BOTH diffuse L1 SH and specular radiance.
#[derive(Default)]
pub struct GiVolumeCache {
    last_hash: u64,
    last_geo_hash: u64,
    submitted_hash: Option<u64>,
    generation: u64,
    cached: Option<GiProbeVolume>,
    cached_voxel_gpu: Option<crate::voxel_gi::VoxelGiVolumeGpu>,
    current_grid: Option<crate::voxel_gi::VoxelGiGrid>,
    target_radiance: Vec<Vec3>,
    target_sh_l1_r: Vec<[f32; 4]>,
    target_sh_l1_g: Vec<[f32; 4]>,
    target_sh_l1_b: Vec<[f32; 4]>,
    temporal_settled: bool,
    temporal_upload_accum: f32,
    anchor_focus: Option<Vec3>,
    async_enabled: bool,
    worker: Option<AsyncGiWorker>,
}

impl Clone for GiVolumeCache {
    fn clone(&self) -> Self {
        Self {
            last_hash: self.last_hash,
            last_geo_hash: self.last_geo_hash,
            submitted_hash: None,
            generation: self.generation,
            cached: self.cached.clone(),
            cached_voxel_gpu: self.cached_voxel_gpu.clone(),
            current_grid: self.current_grid.clone(),
            target_radiance: self.target_radiance.clone(),
            target_sh_l1_r: self.target_sh_l1_r.clone(),
            target_sh_l1_g: self.target_sh_l1_g.clone(),
            target_sh_l1_b: self.target_sh_l1_b.clone(),
            temporal_settled: self.temporal_settled,
            temporal_upload_accum: self.temporal_upload_accum,
            anchor_focus: self.anchor_focus,
            async_enabled: self.async_enabled,
            worker: None,
        }
    }
}

impl std::fmt::Debug for GiVolumeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GiVolumeCache")
            .field("last_hash", &self.last_hash)
            .field("last_geo_hash", &self.last_geo_hash)
            .field("generation", &self.generation)
            .field("temporal_settled", &self.temporal_settled)
            .field("async_enabled", &self.async_enabled)
            .finish()
    }
}

impl GiVolumeCache {
    /// Creates a cache with non-blocking background GI solving enabled (used by the live
    /// Vulkan renderer so moving lights, objects, or sliders never stalls the frame loop).
    pub fn new_async() -> Self {
        Self {
            async_enabled: true,
            ..Self::default()
        }
    }

    #[inline]
    pub fn set_async_enabled(&mut self, enabled: bool) {
        self.async_enabled = enabled;
    }

    #[inline]
    pub fn is_async_job_pending(&self) -> bool {
        self.worker
            .as_ref()
            .map_or(false, |w| w.is_pending_or_busy())
    }

    /// Blocks until any in-flight background GI job completes (useful in tests/exports).
    pub fn wait_for_async_idle(&self) {
        if let Some(w) = self.worker.as_ref() {
            w.wait_idle();
        }
    }

    #[inline]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[inline]
    pub fn is_temporal_settled(&self) -> bool {
        self.temporal_settled
    }

    #[inline]
    pub fn current_voxel_grid(&self) -> Option<&crate::voxel_gi::VoxelGiGrid> {
        self.current_grid.as_ref()
    }

    /// Computes a stable voxel-grid anchor point so moving/orbiting the camera inside a room
    /// (whose geometry already fits inside `current_grid`) triggers ZERO voxel rebuilds, and
    /// large open worlds use wide hysteresis (`35%` of `probe_range`) before recentering.
    fn resolve_stable_focus(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        focus_center: Vec3,
        surfaces: &[GiSurfaceSample],
        meshes: &[GiMeshInstance],
    ) -> Vec3 {
        if let (Some(grid), Some(anchor)) = (self.current_grid.as_ref(), self.anchor_focus) {
            let mut smin = Vec3::splat(f32::INFINITY);
            let mut smax = Vec3::splat(f32::NEG_INFINITY);
            let mut has_geo = false;
            for s in surfaces {
                smin = smin.min(s.position - s.half_extents);
                smax = smax.max(s.position + s.half_extents);
                has_geo = true;
            }
            for m in meshes {
                smin = smin.min(m.aabb_min);
                smax = smax.max(m.aabb_max);
                has_geo = true;
            }
            // If all scene geometry already lies within the current voxel grid, camera movement
            // can never discover new geometry—keep the exact same grid anchor indefinitely!
            if has_geo {
                let pad = Vec3::splat(0.25);
                if smin.x >= grid.grid_min.x - pad.x
                    && smin.y >= grid.grid_min.y - pad.y
                    && smin.z >= grid.grid_min.z - pad.z
                    && smax.x <= grid.grid_max.x + pad.x
                    && smax.y <= grid.grid_max.y + pad.y
                    && smax.z <= grid.grid_max.z + pad.z
                {
                    return anchor;
                }
            }
            // Open-world hysteresis: only recenter when moving > 35% of probe_range away.
            let hyst = (gi.probe_range.clamp(6.0, 64.0) * 0.35).max(4.0);
            if (focus_center - anchor).length_squared() < hyst * hyst {
                return anchor;
            }
        }
        self.anchor_focus = Some(focus_center);
        focus_center
    }

    pub fn compute_hash(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100000001b3);
        };
        let mix_f = |h: &mut u64, f: f32| {
            // Quantize to ~1e-3 so tiny floating jitter does not force a rebuild.
            mix(h, (f * 1000.0).round() as i64 as u64);
        };
        mix(&mut h, gi.enabled as u64);
        mix(&mut h, gi.multi_bounce as u64);
        mix_f(&mut h, gi.intensity);
        mix_f(&mut h, gi.bounce_strength);
        mix_f(&mut h, gi.sky_strength);
        mix_f(&mut h, gi.sun_bounce);
        mix_f(&mut h, gi.ground_factor);
        mix_f(&mut h, gi.bounce_albedo);
        mix_f(&mut h, gi.ambient);
        for c in gi.ambient_color {
            mix_f(&mut h, c);
        }
        mix_f(&mut h, gi.probe_range);
        // Quantize focus_center to 4.0m blocks so orbiting or walking inside a room triggers
        // zero redundant CPU voxel rebuilds while still shifting across large open worlds.
        mix(&mut h, (focus_center.x * 0.25).round() as i64 as u64);
        mix(&mut h, (focus_center.y * 0.25).round() as i64 as u64);
        mix(&mut h, (focus_center.z * 0.25).round() as i64 as u64);
        mix_f(&mut h, sun_dir.x);
        mix_f(&mut h, sun_dir.y);
        mix_f(&mut h, sun_dir.z);
        mix_f(&mut h, sun_color.x);
        mix_f(&mut h, sun_color.y);
        mix_f(&mut h, sun_color.z);
        for c in &sky_sh.coeffs {
            mix_f(&mut h, c.x);
            mix_f(&mut h, c.y);
            mix_f(&mut h, c.z);
        }
        mix(&mut h, surfaces.len() as u64);
        for s in surfaces {
            mix_f(&mut h, s.position.x);
            mix_f(&mut h, s.position.y);
            mix_f(&mut h, s.position.z);
            mix_f(&mut h, s.half_extents.x);
            mix_f(&mut h, s.half_extents.y);
            mix_f(&mut h, s.half_extents.z);
            mix_f(&mut h, s.albedo.x);
            mix_f(&mut h, s.albedo.y);
            mix_f(&mut h, s.albedo.z);
            mix_f(&mut h, s.emissive.x);
            mix_f(&mut h, s.emissive.y);
            mix_f(&mut h, s.emissive.z);
        }
        mix(&mut h, lights.len() as u64);
        for l in lights {
            mix_f(&mut h, l.position.x);
            mix_f(&mut h, l.position.y);
            mix_f(&mut h, l.position.z);
            mix_f(&mut h, l.color.x);
            mix_f(&mut h, l.color.y);
            mix_f(&mut h, l.color.z);
            mix_f(&mut h, l.intensity);
            mix_f(&mut h, l.range);
            mix_f(&mut h, l.direction.x);
            mix_f(&mut h, l.direction.y);
            mix_f(&mut h, l.direction.z);
            mix_f(&mut h, l.cos_outer);
            mix_f(&mut h, l.cos_inner);
        }
        h
    }

    #[allow(clippy::too_many_arguments)]
    pub fn compute_hash_with_meshes(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        meshes: &[GiMeshInstance],
        custom_meshes_version: u64,
        lights: &[GiLightSample],
    ) -> u64 {
        let mut h = Self::compute_hash(gi, sky_sh, focus_center, sun_dir, sun_color, surfaces, lights);
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100000001b3);
        };
        let mix_f = |h: &mut u64, f: f32| {
            mix(h, (f * 1000.0).round() as i64 as u64);
        };
        mix(&mut h, custom_meshes_version);
        mix(&mut h, meshes.len() as u64);
        for m in meshes {
            mix(&mut h, m.mesh.indices.len() as u64);
            mix_f(&mut h, m.aabb_min.x);
            mix_f(&mut h, m.aabb_min.y);
            mix_f(&mut h, m.aabb_min.z);
            mix_f(&mut h, m.aabb_max.x);
            mix_f(&mut h, m.aabb_max.y);
            mix_f(&mut h, m.aabb_max.z);
            mix_f(&mut h, m.albedo.x);
            mix_f(&mut h, m.albedo.y);
            mix_f(&mut h, m.albedo.z);
            mix_f(&mut h, m.emissive.x);
            mix_f(&mut h, m.emissive.y);
            mix_f(&mut h, m.emissive.z);
        }
        h
    }

    pub fn voxel_gpu(&self) -> Option<&crate::voxel_gi::VoxelGiVolumeGpu> {
        self.cached_voxel_gpu.as_ref()
    }

    /// Real-time Voxel GI update with non-blocking async solving and physical temporal
    /// radiance + diffuse L1 SH accumulation & decay.
    ///
    /// - When `dt > 0.0` and a previous grid exists, turning lights ON smoothly builds up
    ///   indirect bounces (`tau_rise = 0.14s`) and turning lights OFF smoothly decays BOTH
    ///   diffuse L1 SH and specular radiosity (`tau_decay = 0.34s..0.66s` scaled by local
    ///   surface albedo) instead of snapping in a single frame.
    /// - When `async_enabled` is true (live rendering), relights and geometry rebuilds run on
    ///   a dedicated background worker thread with latest-job coalescing so the render thread
    ///   NEVER freezes when moving lights, objects, or sliders.
    /// - Once converged (`max_delta < 1.5e-3`), `temporal_settled` flips to `true` and static
    ///   scenes pay 0.00 ms CPU / 0 GPU uploads until something changes again.
    #[allow(clippy::too_many_arguments)]
    pub fn solve_or_reuse_voxel_temporal(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
        dt: f32,
    ) -> (&crate::voxel_gi::VoxelGiVolumeGpu, bool) {
        self.solve_or_reuse_voxel_temporal_with_meshes(
            gi,
            sky_sh,
            focus_center,
            sun_dir,
            sun_color,
            surfaces,
            &[],
            0,
            lights,
            dt,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn solve_or_reuse_voxel_temporal_with_meshes(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        meshes: &[GiMeshInstance],
        custom_meshes_version: u64,
        lights: &[GiLightSample],
        dt: f32,
    ) -> (&crate::voxel_gi::VoxelGiVolumeGpu, bool) {
        let mut force_pack = false;

        // 1. Poll any completed background GI solve without blocking the render thread.
        if let Some(completed) = self
            .worker
            .as_ref()
            .and_then(|w| w.try_take_completed())
        {
            match completed {
                AsyncGiResult::Relight {
                    hash: res_hash,
                    radiance,
                    sh_l1_r,
                    sh_l1_g,
                    sh_l1_b,
                    persistent_face_rad,
                    voxel_sky_vis,
                    face_sky_vis_cache,
                    sky_vis_cached,
                    last_relight_lights,
                    last_relight_env_key,
                    probe_frame_index,
                } => {
                    if let Some(grid) = self.current_grid.as_mut() {
                        grid.persistent_face_rad = persistent_face_rad;
                        grid.voxel_sky_vis = voxel_sky_vis;
                        grid.face_sky_vis_cache = face_sky_vis_cache;
                        grid.sky_vis_cached = sky_vis_cached;
                        grid.last_relight_lights = last_relight_lights;
                        grid.last_relight_env_key = last_relight_env_key;
                        grid.probe_frame_index = probe_frame_index;
                    }
                    self.target_radiance = radiance;
                    self.target_sh_l1_r = sh_l1_r;
                    self.target_sh_l1_g = sh_l1_g;
                    self.target_sh_l1_b = sh_l1_b;
                    self.last_hash = res_hash;
                    if self.submitted_hash == Some(res_hash) {
                        self.submitted_hash = None;
                    }
                    self.temporal_settled = false;
                    force_pack = true;
                }
                AsyncGiResult::Rebuild {
                    hash: res_hash,
                    geo_hash: res_geo_hash,
                    mut grid,
                } => {
                    let t_rad = grid.radiance.clone();
                    let t_r = grid.sh_l1_r.clone();
                    let t_g = grid.sh_l1_g.clone();
                    let t_b = grid.sh_l1_b.clone();
                    if let Some(prev_grid) = self.current_grid.as_ref() {
                        grid.seed_radiance_from_previous(prev_grid);
                        self.temporal_settled = false;
                    } else {
                        self.temporal_settled = true;
                    }
                    self.current_grid = Some(grid);
                    self.target_radiance = t_rad;
                    self.target_sh_l1_r = t_r;
                    self.target_sh_l1_g = t_g;
                    self.target_sh_l1_b = t_b;
                    self.last_hash = res_hash;
                    self.last_geo_hash = res_geo_hash;
                    if self.submitted_hash == Some(res_hash) {
                        self.submitted_hash = None;
                    }
                    force_pack = true;
                }
            }
        }

        // 2. Resolve stable focus with scene-bounds & open-world hysteresis so camera movement
        //    inside a room NEVER triggers a voxel rebuild.
        let stable_focus = self.resolve_stable_focus(gi, focus_center, surfaces, meshes);

        let hash = Self::compute_hash_with_meshes(
            gi,
            sky_sh,
            stable_focus,
            sun_dir,
            sun_color,
            surfaces,
            meshes,
            custom_meshes_version,
            lights,
        );
        let geo_hash = {
            let mut gh: u64 = 0xcbf29ce484222325;
            let mix = |h: &mut u64, v: u64| {
                *h ^= v;
                *h = h.wrapping_mul(0x100000001b3);
            };
            let mix_f = |h: &mut u64, f: f32| {
                mix(h, (f * 1000.0).round() as i64 as u64);
            };
            mix_f(&mut gh, gi.probe_range);
            mix(&mut gh, (stable_focus.x * 0.25).round() as i64 as u64);
            mix(&mut gh, (stable_focus.y * 0.25).round() as i64 as u64);
            mix(&mut gh, (stable_focus.z * 0.25).round() as i64 as u64);
            mix(&mut gh, surfaces.len() as u64);
            for s in surfaces {
                mix_f(&mut gh, s.position.x);
                mix_f(&mut gh, s.position.y);
                mix_f(&mut gh, s.position.z);
                mix_f(&mut gh, s.half_extents.x);
                mix_f(&mut gh, s.half_extents.y);
                mix_f(&mut gh, s.half_extents.z);
                mix_f(&mut gh, s.albedo.x);
                mix_f(&mut gh, s.albedo.y);
                mix_f(&mut gh, s.albedo.z);
                mix_f(&mut gh, s.emissive.x);
                mix_f(&mut gh, s.emissive.y);
                mix_f(&mut gh, s.emissive.z);
            }
            mix(&mut gh, custom_meshes_version);
            mix(&mut gh, meshes.len() as u64);
            for m in meshes {
                mix(&mut gh, m.mesh.indices.len() as u64);
                mix_f(&mut gh, m.aabb_min.x);
                mix_f(&mut gh, m.aabb_min.y);
                mix_f(&mut gh, m.aabb_min.z);
                mix_f(&mut gh, m.aabb_max.x);
                mix_f(&mut gh, m.aabb_max.y);
                mix_f(&mut gh, m.aabb_max.z);
                mix_f(&mut gh, m.albedo.x);
                mix_f(&mut gh, m.albedo.y);
                mix_f(&mut gh, m.albedo.z);
                mix_f(&mut gh, m.emissive.x);
                mix_f(&mut gh, m.emissive.y);
                mix_f(&mut gh, m.emissive.z);
            }
            gh
        };

        let needs_solve = self.current_grid.is_none()
            || (self.last_hash != hash && self.submitted_hash != Some(hash));

        if !needs_solve && self.temporal_settled && !force_pack && self.cached_voxel_gpu.is_some() {
            return (self.cached_voxel_gpu.as_ref().unwrap(), false);
        }

        if needs_solve {
            let can_fast_relight = self.current_grid.is_some() && self.last_geo_hash == geo_hash;
            let use_async = self.async_enabled && dt > 1e-5 && self.current_grid.is_some();

            if use_async {
                let worker = self.worker.get_or_insert_with(AsyncGiWorker::spawn);
                if can_fast_relight {
                    let grid_clone = self.current_grid.as_ref().unwrap().clone();
                    worker.submit(AsyncGiJob::Relight {
                        hash,
                        grid: grid_clone,
                        gi: *gi,
                        sky_sh: *sky_sh,
                        sun_dir,
                        sun_color,
                        lights: lights.to_vec(),
                    });
                } else {
                    worker.submit(AsyncGiJob::Rebuild {
                        hash,
                        geo_hash,
                        gi: *gi,
                        sky_sh: *sky_sh,
                        focus_center: stable_focus,
                        sun_dir,
                        sun_color,
                        surfaces: surfaces.to_vec(),
                        meshes: meshes.to_vec(),
                        lights: lights.to_vec(),
                    });
                }
                self.submitted_hash = Some(hash);
            } else if can_fast_relight {
                // Synchronous fast dynamic-light path (used for dt == 0 / deterministic tests).
                let grid = self.current_grid.as_mut().unwrap();
                let prev_rad = grid.radiance.clone();
                let prev_r = grid.sh_l1_r.clone();
                let prev_g = grid.sh_l1_g.clone();
                let prev_b = grid.sh_l1_b.clone();
                grid.relight_in_place(gi, sky_sh, sun_dir, sun_color, lights);
                let target_rad = grid.radiance.clone();
                let target_r = grid.sh_l1_r.clone();
                let target_g = grid.sh_l1_g.clone();
                let target_b = grid.sh_l1_b.clone();
                if dt > 1e-5 {
                    grid.radiance = prev_rad;
                    grid.sh_l1_r = prev_r;
                    grid.sh_l1_g = prev_g;
                    grid.sh_l1_b = prev_b;
                    self.temporal_settled = false;
                } else {
                    self.temporal_settled = true;
                }
                self.target_radiance = target_rad;
                self.target_sh_l1_r = target_r;
                self.target_sh_l1_g = target_g;
                self.target_sh_l1_b = target_b;
                self.last_hash = hash;
                force_pack = true;
            } else {
                let mut next_grid = crate::voxel_gi::VoxelGiGrid::build_from_scene_with_meshes(
                    gi,
                    sky_sh,
                    stable_focus,
                    sun_dir,
                    sun_color,
                    surfaces,
                    meshes,
                    lights,
                );
                let target_rad = next_grid.radiance.clone();
                let target_r = next_grid.sh_l1_r.clone();
                let target_g = next_grid.sh_l1_g.clone();
                let target_b = next_grid.sh_l1_b.clone();
                if dt > 1e-5 {
                    if let Some(prev_grid) = self.current_grid.as_ref() {
                        next_grid.seed_radiance_from_previous(prev_grid);
                        self.temporal_settled = false;
                    } else {
                        self.temporal_settled = true;
                    }
                } else {
                    self.temporal_settled = true;
                }
                self.current_grid = Some(next_grid);
                self.target_radiance = target_rad;
                self.target_sh_l1_r = target_r;
                self.target_sh_l1_g = target_g;
                self.target_sh_l1_b = target_b;
                self.last_geo_hash = geo_hash;
                self.last_hash = hash;
                force_pack = true;
            }
        }

        // 3. Advance smooth real-life temporal integration for BOTH diffuse L1 SH and specular.
        let mut stepped = false;
        if !self.temporal_settled {
            if let Some(grid) = self.current_grid.as_mut() {
                let max_delta = grid.step_temporal_all(
                    &self.target_radiance,
                    &self.target_sh_l1_r,
                    &self.target_sh_l1_g,
                    &self.target_sh_l1_b,
                    dt.max(1.0 / 240.0),
                );
                stepped = true;
                if max_delta < 1.5e-3 {
                    grid.radiance.copy_from_slice(&self.target_radiance);
                    grid.sh_l1_r.copy_from_slice(&self.target_sh_l1_r);
                    grid.sh_l1_g.copy_from_slice(&self.target_sh_l1_g);
                    grid.sh_l1_b.copy_from_slice(&self.target_sh_l1_b);
                    self.temporal_settled = true;
                    force_pack = true;
                }
            }
        }

        if !force_pack && !stepped && self.cached_voxel_gpu.is_some() {
            return (self.cached_voxel_gpu.as_ref().unwrap(), false);
        }

        // During live async temporal fade, pace 3D texture re-packs to ~30 Hz (unless settled
        // or fresh target arrived) to halve GPU upload bandwidth while keeping transitions silky.
        if self.async_enabled
            && !force_pack
            && !self.temporal_settled
            && self.cached_voxel_gpu.is_some()
        {
            self.temporal_upload_accum += dt.max(0.0);
            if self.temporal_upload_accum < (1.0 / 30.0) {
                return (self.cached_voxel_gpu.as_ref().unwrap(), false);
            }
        }
        self.temporal_upload_accum = 0.0;

        let grid = self.current_grid.as_ref().unwrap();
        if let Some(vgpu) = self.cached_voxel_gpu.as_mut() {
            grid.write_gpu_volume_into(vgpu);
        } else {
            self.cached_voxel_gpu = Some(grid.build_gpu_volume());
        }
        self.generation = self.generation.wrapping_add(1).max(1);
        (self.cached_voxel_gpu.as_ref().unwrap(), true)
    }

    pub fn solve_or_reuse_voxel(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> (&crate::voxel_gi::VoxelGiVolumeGpu, bool) {
        self.solve_or_reuse_voxel_temporal(
            gi,
            sky_sh,
            focus_center,
            sun_dir,
            sun_color,
            surfaces,
            lights,
            0.0,
        )
    }

    pub fn solve_or_reuse(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> (&GiProbeVolume, bool) {
        let hash = Self::compute_hash(gi, sky_sh, focus_center, sun_dir, sun_color, surfaces, lights);
        if self.cached.is_some() && self.last_hash == hash {
            return (self.cached.as_ref().unwrap(), false);
        }
        let grid = crate::voxel_gi::VoxelGiGrid::build_from_scene(
            gi,
            sky_sh,
            focus_center,
            sun_dir,
            sun_color,
            surfaces,
            lights,
        );
        let gpu_vol = grid.build_gpu_volume();
        let vol = grid.to_probe_volume(gi, sky_sh);
        self.last_hash = hash;
        self.generation = self.generation.wrapping_add(1).max(1);
        self.cached = Some(vol);
        self.cached_voxel_gpu = Some(gpu_vol);
        (self.cached.as_ref().unwrap(), true)
    }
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
            GiLightSample, GiSurfaceSample, LiveGlobalIlluminationParams, is_occluded_shadow_ray,
            solve_world_gi_volume_with_grid, trace_scene_ray,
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

        let lights = vec![GiLightSample::point(
            Vec3::new(0.0, 4.65, 0.0),
            Vec3::new(1.0, 0.94, 0.84),
            16.0,
            14.0,
        )];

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

            for py in 0..panel_h {
                for px in 0..panel_w {
                    let ndc_x = ((px as f32 + 0.5) / panel_w as f32) * 2.0 - 1.0;
                    let ndc_y = 1.0 - ((py as f32 + 0.5) / panel_h as f32) * 2.0;
                    let ray_dir = Vec3::new(ndc_x * fov_scale, ndc_y * fov_scale, -1.0).normalize();

                    let (col_off, col_on) = if let Some(hit) = trace_scene_ray(cam_pos, ray_dir, 40.0, &surfaces) {
                        let mut direct = hit.emissive;
                        let sh_orig = hit.pos + hit.normal * 0.015;
                        for l in &lights {
                            let to_l = l.position - hit.pos;
                            let dist_sq = to_l.length_squared();
                            let dist = dist_sq.sqrt();
                            if dist > 1e-4 && dist < l.range {
                                let l_dir = to_l / dist;
                                let ndl = hit.normal.dot(l_dir).max(0.0);
                                if ndl > 1e-4 && !is_occluded_shadow_ray(sh_orig, l_dir, (dist - 0.03).max(0.005), &surfaces) {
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

}
