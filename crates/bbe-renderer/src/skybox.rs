use crate::gi::{ShL2, f32_to_f16};
use bbe_core::{Mat4, Vec3};
use std::f32::consts::PI;

pub const SKY_LUT_WIDTH: u32 = 64;
pub const SKY_LUT_HEIGHT: u32 = 32;
pub const SKY_ENV_OCT_SIZE: u32 = 64;
pub const SKY_ENV_OCT_MIPS: u32 = 5;
pub const TRANSMITTANCE_LUT_WIDTH: u32 = 64;
pub const TRANSMITTANCE_LUT_HEIGHT: u32 = 32;
const SKY_RADIANCE_MAX: f32 = 65000.0;

const PLANET_RADIUS_M: f32 = 6_360_000.0;
const ATMO_RADIUS_M: f32 = 6_460_000.0;
const RAYLEIGH_SCALE_HEIGHT_M: f32 = 8_000.0;
const MIE_SCALE_HEIGHT_M: f32 = 1_200.0;
const BETA_RAYLEIGH: Vec3 = Vec3::new(5.802e-6, 13.558e-6, 33.1e-6);
const BETA_MIE_SCATTER_BASE: f32 = 3.996e-6;
const BETA_MIE_ABSORB_BASE: f32 = 4.40e-6;
const BETA_OZONE: Vec3 = Vec3::new(0.650e-6, 1.881e-6, 0.085e-6);

#[derive(Copy, Clone, Debug)]
pub struct AtmosphereParams {
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
    pub turbidity: f32,
    pub mie_g: f32,
    pub ground_albedo: Vec3,
    pub exposure: f32,
    pub sky_mode: u32,
}

pub type SkyParams = AtmosphereParams;

impl Default for AtmosphereParams {
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.35, 0.72, 0.59).normalize(),
            sun_intensity: 22.0,
            turbidity: 2.0,
            mie_g: 0.76,
            ground_albedo: Vec3::new(0.18, 0.16, 0.14),
            exposure: 0.25,
            sky_mode: 0,
        }
    }
}

impl AtmosphereParams {
    pub fn from_sun_and_turbidity(sun_direction: Vec3, turbidity: f32) -> Self {
        Self {
            sun_direction: sun_direction.normalize_or_zero(),
            turbidity: turbidity.clamp(1.0, 10.0),
            ..Self::default()
        }
    }

    pub fn to_uniform(&self, inv_view_proj: Mat4, camera_pos: Vec3) -> AtmosphereUniform {
        let sun = self.sun_direction.normalize_or_zero();
        AtmosphereUniform {
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 0.0],
            sun_dir_intensity: [sun.x, sun.y, sun.z, self.sun_intensity],
            atmosphere_params: [
                self.turbidity.clamp(1.0, 10.0),
                self.mie_g.clamp(-0.99, 0.99),
                self.exposure.max(0.01),
                self.sky_mode as f32,
            ],
            ground_albedo: [
                self.ground_albedo.x,
                self.ground_albedo.y,
                self.ground_albedo.z,
                0.0,
            ],
            post_params_a: [0.0, 1.0, 1.0, 1.0],
            post_params_b: [0.0, 0.45, 0.0, 0.9],
            post_params_c: [1.0, 0.0, 0.0, 0.0],
            post_params_d: [0.0, 0.0, 0.0, 0.0],
            post_params_e: [8.0, 0.0, 0.0, 0.5],
            camera_velocity: [0.0, 0.0, 0.0, 0.0],
            screen_size: [1280.0, 720.0, 1.0 / 1280.0, 1.0 / 720.0],
            fog_color_density: [0.68, 0.76, 0.86, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AtmosphereUniform {
    pub inv_view_proj: [[f32; 4]; 4],
    pub camera_pos: [f32; 4],
    pub sun_dir_intensity: [f32; 4],
    pub atmosphere_params: [f32; 4],
    pub ground_albedo: [f32; 4],
    pub post_params_a: [f32; 4],
    pub post_params_b: [f32; 4],
    pub post_params_c: [f32; 4],
    pub post_params_d: [f32; 4],
    pub post_params_e: [f32; 4],
    pub camera_velocity: [f32; 4],
    pub screen_size: [f32; 4],
    pub fog_color_density: [f32; 4],
}

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mie_scale_from_turbidity(turbidity: f32) -> f32 {
    0.5 + 0.5 * turbidity.clamp(1.0, 10.0)
}

fn ozone_density(altitude_m: f32) -> f32 {
    (1.0 - (altitude_m - 25_000.0).abs() / 15_000.0).max(0.0)
}

fn ray_sphere_intersect_near_far(r: f32, mu: f32, sphere_r: f32) -> (f32, f32) {
    let b = r * mu;
    let c = r * r - sphere_r * sphere_r;
    let disc = b * b - c;
    if disc < 0.0 {
        return (-1.0, -1.0);
    }
    let s = disc.sqrt();
    (-b - s, -b + s)
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    (3.0 / (16.0 * PI)) * (1.0 + cos_theta * cos_theta)
}

fn mie_phase_cornette_shanks(cos_theta: f32, g: f32) -> f32 {
    let g_c = g.clamp(-0.95, 0.95);
    let g2 = g_c * g_c;
    let num = 3.0 * (1.0 - g2) * (1.0 + cos_theta * cos_theta);
    let base = (1.0 + g2 - 2.0 * g_c * cos_theta).max(1e-4);
    let denom = 8.0 * PI * (2.0 + g2) * base * base.sqrt();
    num / denom
}

#[derive(Clone, Debug)]
pub struct TransmittanceLut {
    width: u32,
    height: u32,
    data: Vec<Vec3>,
}

impl TransmittanceLut {
    pub fn bake(turbidity: f32) -> Self {
        let width = TRANSMITTANCE_LUT_WIDTH;
        let height = TRANSMITTANCE_LUT_HEIGHT;
        let mie_scale = mie_scale_from_turbidity(turbidity);
        let beta_m_ext = Vec3::splat((BETA_MIE_SCATTER_BASE + BETA_MIE_ABSORB_BASE) * mie_scale);
        let h_max = (ATMO_RADIUS_M * ATMO_RADIUS_M - PLANET_RADIUS_M * PLANET_RADIUS_M).sqrt();
        let mut data = Vec::with_capacity((width * height) as usize);

        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            let rho = h_max * v;
            let r = (rho * rho + PLANET_RADIUS_M * PLANET_RADIUS_M).sqrt();
            let d_min = ATMO_RADIUS_M - r;
            let d_max = rho + h_max;

            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let d = d_min + u * (d_max - d_min);
                let mu = if d <= 1e-4 {
                    1.0
                } else {
                    ((h_max * h_max - rho * rho - d * d) / (2.0 * r * d)).clamp(-1.0, 1.0)
                };

                // Hillaire (2020) non-linear quadratic step distribution (>= 40 steps)
                // concentrating samples near the dense lower atmosphere.
                let steps = 40;
                let mut od_r = 0.0f32;
                let mut od_m = 0.0f32;
                let mut od_o = 0.0f32;
                let mut prev_t = 0.0f32;
                for s in 0..steps {
                    let u_s = (s as f32 + 1.0) / steps as f32;
                    let t1 = u_s * u_s * d;
                    let dt = t1 - prev_t;
                    let t = 0.5 * (prev_t + t1);
                    prev_t = t1;
                    let sample_r = (r * r + t * t + 2.0 * r * t * mu).max(0.0).sqrt();
                    let h = (sample_r - PLANET_RADIUS_M).max(0.0);
                    od_r += (-h / RAYLEIGH_SCALE_HEIGHT_M).exp() * dt;
                    od_m += (-h / MIE_SCALE_HEIGHT_M).exp() * dt;
                    od_o += ozone_density(h) * dt;
                }
                let tau = BETA_RAYLEIGH * od_r + beta_m_ext * od_m + BETA_OZONE * od_o;
                data.push(Vec3::new((-tau.x).exp(), (-tau.y).exp(), (-tau.z).exp()));
            }
        }

        Self {
            width,
            height,
            data,
        }
    }

    pub fn sample(&self, altitude_m: f32, cos_zenith: f32) -> Vec3 {
        let r = (PLANET_RADIUS_M + altitude_m.max(0.0)).min(ATMO_RADIUS_M - 1.0);
        let mu = cos_zenith.clamp(-1.0, 1.0);
        let h_max = (ATMO_RADIUS_M * ATMO_RADIUS_M - PLANET_RADIUS_M * PLANET_RADIUS_M).sqrt();
        let rho = (r * r - PLANET_RADIUS_M * PLANET_RADIUS_M).max(0.0).sqrt();
        let disc = (r * r * (mu * mu - 1.0) + ATMO_RADIUS_M * ATMO_RADIUS_M).max(0.0);
        let d = (-r * mu + disc.sqrt()).max(0.0);
        let d_min = ATMO_RADIUS_M - r;
        let d_max = rho + h_max;
        let u = ((d - d_min) / (d_max - d_min).max(1e-4)).clamp(0.0, 1.0);
        let v = (rho / h_max).clamp(0.0, 1.0);

        let fx = u * self.width as f32 - 0.5;
        let fy = v * self.height as f32 - 0.5;
        let x0 = fx.floor().clamp(0.0, (self.width - 1) as f32) as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y0 = fy.floor().clamp(0.0, (self.height - 1) as f32) as u32;
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);

        let c00 = self.data[(y0 * self.width + x0) as usize];
        let c10 = self.data[(y0 * self.width + x1) as usize];
        let c01 = self.data[(y1 * self.width + x0) as usize];
        let c11 = self.data[(y1 * self.width + x1) as usize];
        let top = c00.lerp(c10, tx);
        let bot = c01.lerp(c11, tx);
        top.lerp(bot, ty)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn to_rgba16f_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 8);
        let one = crate::gi::f32_to_f16(1.0);
        for &c in &self.data {
            out.extend_from_slice(&crate::gi::f32_to_f16(c.x.clamp(0.0, 1.0)).to_le_bytes());
            out.extend_from_slice(&crate::gi::f32_to_f16(c.y.clamp(0.0, 1.0)).to_le_bytes());
            out.extend_from_slice(&crate::gi::f32_to_f16(c.z.clamp(0.0, 1.0)).to_le_bytes());
            out.extend_from_slice(&one.to_le_bytes());
        }
        out
    }
}

/// Hillaire (2020) §5.5.2 RGB isotropic multi-scattering LUT:
/// Psi_ms(h, mu_s) = L_2nd(h, mu_s) / (1 - f_ms(h, mu_s)) per RGB channel.
pub struct MultiScatteringLut {
    size: u32,
    data: Vec<Vec3>,
}

impl MultiScatteringLut {
    pub fn bake(turbidity: f32, ground_albedo: Vec3, trans_lut: &TransmittanceLut) -> Self {
        let size = 16u32;
        let mie_scale = mie_scale_from_turbidity(turbidity);
        let beta_m_scat = Vec3::splat(BETA_MIE_SCATTER_BASE * mie_scale);
        let beta_m_ext = Vec3::splat((BETA_MIE_SCATTER_BASE + BETA_MIE_ABSORB_BASE) * mie_scale);
        let iso_phase = 1.0 / (4.0 * PI);
        let n_dirs = 24usize;
        let inv_n_dirs = 1.0 / n_dirs as f32;
        let golden = PI * (3.0 - 5.0_f32.sqrt());
        let mut dirs = Vec::with_capacity(n_dirs);
        for i in 0..n_dirs {
            let y = 1.0 - (2.0 * (i as f32 + 0.5)) * inv_n_dirs;
            let r_xy = (1.0 - y * y).max(0.0).sqrt();
            let phi = golden * i as f32;
            dirs.push(Vec3::new(phi.cos() * r_xy, y, phi.sin() * r_xy));
        }

        let mut data = Vec::with_capacity((size * size) as usize);
        let atmo_h = ATMO_RADIUS_M - PLANET_RADIUS_M;
        for y in 0..size {
            let v = (y as f32 + 0.5) / size as f32;
            let h0 = v * v * (atmo_h - 10.0);
            let r0 = PLANET_RADIUS_M + h0;
            for x in 0..size {
                let u = (x as f32 + 0.5) / size as f32;
                let mu_s = u * 2.0 - 1.0;
                let sin_s = (1.0 - mu_s * mu_s).max(0.0).sqrt();
                let sun_dir = Vec3::new(sin_s, mu_s, 0.0);

                let mut l_2nd = Vec3::ZERO;
                let mut f_ms = Vec3::ZERO;
                for &dir in &dirs {
                    let (p_near, _) = ray_sphere_intersect_near_far(r0, dir.y, PLANET_RADIUS_M);
                    let (_, a_far) = ray_sphere_intersect_near_far(r0, dir.y, ATMO_RADIUS_M);
                    let hit_ground = p_near > 0.0;
                    let t_max = if hit_ground { p_near.min(a_far) } else { a_far };
                    if t_max <= 1.0 {
                        continue;
                    }
                    let steps = 12usize;
                    let mut throughput = Vec3::ONE;
                    let mut lum = Vec3::ZERO;
                    let mut f_acc = Vec3::ZERO;
                    let mut prev_t = 0.0f32;
                    for s in 0..steps {
                        let s1 = (s + 1) as f32 / steps as f32;
                        let t1 = s1 * s1 * t_max;
                        let dt = (t1 - prev_t).max(1.0);
                        let t_mid = 0.5 * (prev_t + t1);
                        prev_t = t1;
                        let pos = Vec3::new(0.0, r0, 0.0) + dir * t_mid;
                        let r = pos.length();
                        let h = (r - PLANET_RADIUS_M).max(0.0);
                        let up = pos / r.max(1.0);
                        let sc = up.dot(sun_dir);
                        let rho_r = (-h / RAYLEIGH_SCALE_HEIGHT_M).exp();
                        let rho_m = (-h / MIE_SCALE_HEIGHT_M).exp();
                        let rho_o = ozone_density(h);
                        let sigma_s = BETA_RAYLEIGH * rho_r + beta_m_scat * rho_m;
                        let sigma_t = (BETA_RAYLEIGH * rho_r + beta_m_ext * rho_m + BETA_OZONE * rho_o)
                            .max(Vec3::splat(1e-8));
                        let (gp_near, _) = ray_sphere_intersect_near_far(r, sc, PLANET_RADIUS_M);
                        let shadow = if gp_near > 0.0 { 0.0 } else { 1.0 };
                        let t_sun = trans_lut.sample(h, sc) * shadow;
                        let step_trans = Vec3::new(
                            (-sigma_t.x * dt).exp(),
                            (-sigma_t.y * dt).exp(),
                            (-sigma_t.z * dt).exp(),
                        );
                        let inv_st = Vec3::ONE / sigma_t;
                        let s_int = (sigma_s - sigma_s * step_trans) * inv_st;
                        lum += throughput * (s_int * t_sun * iso_phase);
                        // Hillaire (2020) §5.5.2: L_f assumes unit isotropic incoming radiance; sphere average cancels 1/(4*pi) with 4*pi.
                        f_acc += throughput * s_int;
                        throughput *= step_trans;
                    }
                    if hit_ground {
                        let g_pos = Vec3::new(0.0, r0, 0.0) + dir * t_max;
                        let g_up = g_pos.normalize_or_zero();
                        let g_ndl = g_up.dot(sun_dir).max(0.0);
                        if g_ndl > 0.0 {
                            let t_g = trans_lut.sample(0.0, g_ndl);
                            lum += throughput * (ground_albedo / PI) * t_g * g_ndl;
                        }
                    }
                    l_2nd += lum * inv_n_dirs;
                    f_ms += f_acc * inv_n_dirs;
                }
                let denom = (Vec3::ONE - f_ms.min(Vec3::splat(0.92))).max(Vec3::splat(0.08));
                data.push((l_2nd / denom).max(Vec3::ZERO));
            }
        }
        Self { size, data }
    }

    pub fn sample(&self, altitude_m: f32, cos_sun_zenith: f32) -> Vec3 {
        let atmo_h = ATMO_RADIUS_M - PLANET_RADIUS_M;
        let u = (cos_sun_zenith * 0.5 + 0.5).clamp(0.0, 1.0);
        let v = (altitude_m.clamp(0.0, atmo_h) / atmo_h).sqrt().clamp(0.0, 1.0);
        let fx = u * self.size as f32 - 0.5;
        let fy = v * self.size as f32 - 0.5;
        let x0 = fx.floor().clamp(0.0, (self.size - 1) as f32) as u32;
        let x1 = (x0 + 1).min(self.size - 1);
        let y0 = fy.floor().clamp(0.0, (self.size - 1) as f32) as u32;
        let y1 = (y0 + 1).min(self.size - 1);
        let tx = (fx - x0 as f32).clamp(0.0, 1.0);
        let ty = (fy - y0 as f32).clamp(0.0, 1.0);
        let c00 = self.data[(y0 * self.size + x0) as usize];
        let c10 = self.data[(y0 * self.size + x1) as usize];
        let c01 = self.data[(y1 * self.size + x0) as usize];
        let c11 = self.data[(y1 * self.size + x1) as usize];
        c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
    }
}

fn integrate_hillaire_sky_upper(
    view_dir: Vec3,
    sun_dir: Vec3,
    params: &AtmosphereParams,
    trans_lut: &TransmittanceLut,
    ms_lut: &MultiScatteringLut,
) -> Vec3 {
    let mie_scale = mie_scale_from_turbidity(params.turbidity);
    let beta_m_scat = Vec3::splat(BETA_MIE_SCATTER_BASE * mie_scale);
    let beta_m_ext = Vec3::splat((BETA_MIE_SCATTER_BASE + BETA_MIE_ABSORB_BASE) * mie_scale);

    let r0 = PLANET_RADIUS_M + 2.0;
    let mu_v = view_dir.y.max(0.002);
    let (_, t_atmo) = ray_sphere_intersect_near_far(r0, mu_v, ATMO_RADIUS_M);
    if t_atmo <= 0.0 {
        return Vec3::ZERO;
    }

    let cos_theta = view_dir.dot(sun_dir).clamp(-1.0, 1.0);
    let pr = rayleigh_phase(cos_theta);
    let pm = mie_phase_cornette_shanks(cos_theta, params.mie_g);
    let origin = Vec3::new(0.0, r0, 0.0);

    let steps = 16usize;
    let mut throughput = Vec3::ONE;
    let mut luminance = Vec3::ZERO;
    let mut prev_t = 0.0f32;
    let sun_horizon_ms = smoothstep_f32(-0.18, 0.08, sun_dir.y);

    for i in 0..steps {
        let s1 = (i + 1) as f32 / steps as f32;
        let t1 = s1 * s1 * t_atmo;
        let dt = (t1 - prev_t).max(1.0);
        let t_mid = 0.5 * (prev_t + t1);
        prev_t = t1;

        let pos = origin + view_dir * t_mid;
        let r = pos.length();
        let h = (r - PLANET_RADIUS_M).max(0.0);
        let up = pos / r.max(1.0);
        let sun_cos = up.dot(sun_dir);

        let rho_r = (-h / RAYLEIGH_SCALE_HEIGHT_M).exp();
        let rho_m = (-h / MIE_SCALE_HEIGHT_M).exp();
        let rho_o = ozone_density(h);

        let scat_r = BETA_RAYLEIGH * rho_r;
        let scat_m = beta_m_scat * rho_m;
        let sigma_s = scat_r + scat_m;
        let sigma_t = (scat_r + beta_m_ext * rho_m + BETA_OZONE * rho_o).max(Vec3::splat(1e-8));

        let (p_near, _) = ray_sphere_intersect_near_far(r, sun_cos, PLANET_RADIUS_M);
        let earth_shadow = if p_near > 0.0 { 0.0 } else { 1.0 };
        let t_sun = trans_lut.sample(h, sun_cos) * earth_shadow;

        let single_scatter = (scat_r * pr + scat_m * pm) * t_sun;
        let ms_radiance = ms_lut.sample(h, sun_cos) * sun_horizon_ms;
        let multi_scatter = sigma_s * ms_radiance;

        let s_total = single_scatter + multi_scatter;
        let step_trans = Vec3::new(
            (-sigma_t.x * dt).exp(),
            (-sigma_t.y * dt).exp(),
            (-sigma_t.z * dt).exp(),
        );
        let s_int = (s_total - s_total * step_trans) / sigma_t;
        luminance += throughput * s_int;
        throughput *= step_trans;
    }

    let mut sky = luminance * params.sun_intensity;

    let moon_dir = -sun_dir;
    let night_factor = 1.0 - smoothstep_f32(-0.12, 0.10, sun_dir.y);
    if night_factor > 1e-4 {
        let night_airglow = Vec3::new(0.008, 0.014, 0.032) * (0.55 + 0.45 * (1.0 - mu_v));
        let moon_above = smoothstep_f32(-0.06, 0.08, moon_dir.y);
        let cos_moon = view_dir.dot(moon_dir).clamp(-1.0, 1.0);
        let moon_scatter = if moon_above > 1e-4 {
            let m_pr = rayleigh_phase(cos_moon);
            let m_pm = mie_phase_cornette_shanks(cos_moon, 0.72);
            Vec3::new(0.32, 0.44, 0.72) * ((m_pr * 0.45 + m_pm * 0.14) * moon_above)
        } else {
            Vec3::ZERO
        };
        let scale = (params.sun_intensity / 22.0).max(0.12);
        sky += (night_airglow + moon_scatter) * (night_factor * scale);
    }

    sky.max(Vec3::ZERO)
}

pub fn evaluate_sky_radiance_with_luts(
    dir: Vec3,
    params: &AtmosphereParams,
    trans_lut: &TransmittanceLut,
    ms_lut: &MultiScatteringLut,
) -> Vec3 {
    let view_dir = dir.normalize_or_zero();
    if params.sky_mode == 2 {
        let y = view_dir.y.clamp(-1.0, 1.0);
        let zenith = Vec3::new(0.22, 0.25, 0.30);
        let horizon = Vec3::new(0.42, 0.45, 0.50);
        let floor_col = Vec3::new(0.14, 0.15, 0.18);
        let upper = horizon.lerp(zenith, y.clamp(0.0, 1.0).powf(0.65));
        let lower = (horizon * 0.72).lerp(floor_col, (-y).clamp(0.0, 1.0).powf(0.55));
        let studio = lower.lerp(upper, smoothstep_f32(-0.08, 0.08, y));
        let scale = (params.exposure * 3.2).max(0.35);
        return (studio * scale).max(Vec3::ZERO);
    }

    let sun_dir = params.sun_direction.normalize_or_zero();
    let y = view_dir.y.clamp(-1.0, 1.0);
    let upper_dir = Vec3::new(view_dir.x, y.max(0.002), view_dir.z).normalize_or_zero();
    let sky_col = integrate_hillaire_sky_upper(upper_dir, sun_dir, params, trans_lut, ms_lut);

    let radiance = if y < 0.06 {
        let t_sun_ground = trans_lut.sample(2.0, sun_dir.y.max(0.0));
        let direct_ground = t_sun_ground * (sun_dir.y.max(0.0) * params.sun_intensity / PI);
        let sky_ambient = trans_lut.sample(2.0, sun_dir.y.max(0.08))
            * (0.04 * params.sun_intensity * smoothstep_f32(-0.18, 0.12, sun_dir.y))
            + Vec3::new(0.005, 0.008, 0.016);
        let ground_lit = params.ground_albedo * (direct_ground + sky_ambient);
        let horizon_dir = Vec3::new(view_dir.x, 0.002, view_dir.z).normalize_or_zero();
        let horizon_col = integrate_hillaire_sky_upper(horizon_dir, sun_dir, params, trans_lut, ms_lut);
        let ground_t = (-y).clamp(0.0, 1.0).powf(0.55);
        let ground_hemi = (horizon_col * 0.72).lerp(ground_lit, ground_t);
        ground_hemi.lerp(sky_col, smoothstep_f32(-0.06, 0.06, y))
    } else {
        sky_col
    };

    let exposure = params.exposure.max(0.01);
    (radiance * exposure).max(Vec3::ZERO)
}

pub fn evaluate_sky_radiance_with_lut(
    dir: Vec3,
    params: &AtmosphereParams,
    trans_lut: &TransmittanceLut,
) -> Vec3 {
    let ms_lut = MultiScatteringLut::bake(params.turbidity, params.ground_albedo, trans_lut);
    evaluate_sky_radiance_with_luts(dir, params, trans_lut, &ms_lut)
}

pub fn evaluate_sky_radiance(dir: Vec3, params: &AtmosphereParams) -> Vec3 {
    let lut = TransmittanceLut::bake(params.turbidity);
    let ms_lut = MultiScatteringLut::bake(params.turbidity, params.ground_albedo, &lut);
    evaluate_sky_radiance_with_luts(dir, params, &lut, &ms_lut)
}

pub fn bake_atmosphere_sh(params: &AtmosphereParams, sample_count: u32) -> ShL2 {
    let lut = TransmittanceLut::bake(params.turbidity);
    let ms_lut = MultiScatteringLut::bake(params.turbidity, params.ground_albedo, &lut);
    ShL2::project_environment(
        |dir| evaluate_sky_radiance_with_luts(dir, params, &lut, &ms_lut),
        sample_count,
    )
}

pub fn bake_sky_sh(sun_direction: Vec3, turbidity: f32, sample_count: u32) -> ShL2 {
    let params = AtmosphereParams::from_sun_and_turbidity(sun_direction, turbidity);
    bake_atmosphere_sh(&params, sample_count)
}

pub fn equirect_uv_to_dir(u: f32, v: f32) -> Vec3 {
    let phi = (u - 0.5) * 2.0 * PI;
    let theta = (0.5 - v) * PI;
    let cos_theta = theta.cos();
    Vec3::new(cos_theta * phi.cos(), theta.sin(), cos_theta * phi.sin()).normalize_or_zero()
}

pub fn dir_to_equirect_uv(dir: Vec3) -> (f32, f32) {
    let d = dir.normalize_or_zero();
    let u = d.z.atan2(d.x) / (2.0 * PI) + 0.5;
    let v = 0.5 - d.y.clamp(-1.0, 1.0).asin() / PI;
    (u.clamp(0.0, 1.0), v.clamp(0.0, 1.0))
}

pub fn dir_to_oct_uv(dir: Vec3) -> (f32, f32) {
    let d = dir.normalize_or_zero();
    let l1 = d.x.abs() + d.y.abs() + d.z.abs();
    if l1 <= 1e-8 {
        return (0.5, 0.5);
    }
    let mut ox = d.x / l1;
    let mut oz = d.z / l1;
    if d.y < 0.0 {
        let nx = (1.0 - oz.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
        let nz = (1.0 - ox.abs()) * if oz >= 0.0 { 1.0 } else { -1.0 };
        ox = nx;
        oz = nz;
    }
    (
        (ox * 0.5 + 0.5).clamp(0.0, 1.0),
        (oz * 0.5 + 0.5).clamp(0.0, 1.0),
    )
}

pub fn oct_uv_to_dir(u: f32, v: f32) -> Vec3 {
    let fx = u * 2.0 - 1.0;
    let fz = v * 2.0 - 1.0;
    let y = 1.0 - fx.abs() - fz.abs();
    let t = (-y).max(0.0);
    let x = fx + if fx >= 0.0 { -t } else { t };
    let z = fz + if fz >= 0.0 { -t } else { t };
    Vec3::new(x, y, z).normalize_or_zero()
}

fn clamp_sky_channel(v: f32) -> f32 {
    if !v.is_finite() {
        return if v.is_infinite() && v.is_sign_positive() {
            SKY_RADIANCE_MAX
        } else {
            0.0
        };
    }
    v.clamp(0.0, SKY_RADIANCE_MAX)
}

fn clamp_sky_radiance(v: Vec3) -> Vec3 {
    Vec3::new(
        clamp_sky_channel(v.x),
        clamp_sky_channel(v.y),
        clamp_sky_channel(v.z),
    )
}

fn f32_to_ufloat11(value: f32) -> u32 {
    let v = clamp_sky_channel(value);
    if v == 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;
    let unbiased_exp = exp - 112;
    if unbiased_exp <= 0 {
        if unbiased_exp < -6 {
            return 0;
        }
        let full_mant = mant | 0x0080_0000;
        let shift = (18 - unbiased_exp) as u32;
        return (full_mant + (1u32 << (shift - 1))) >> shift;
    }
    let rounded_mant = mant + 0x0001_0000;
    if (rounded_mant & 0x0080_0000) != 0 {
        let next_exp = (unbiased_exp + 1).min(30) as u32;
        return next_exp << 6;
    }
    ((unbiased_exp as u32) << 6) | (rounded_mant >> 17)
}

fn f32_to_ufloat10(value: f32) -> u32 {
    let v = clamp_sky_channel(value);
    if v == 0.0 {
        return 0;
    }
    let bits = v.to_bits();
    let exp = ((bits >> 23) & 0xFF) as i32;
    let mant = bits & 0x007F_FFFF;
    let unbiased_exp = exp - 112;
    if unbiased_exp <= 0 {
        if unbiased_exp < -5 {
            return 0;
        }
        let full_mant = mant | 0x0080_0000;
        let shift = (19 - unbiased_exp) as u32;
        return (full_mant + (1u32 << (shift - 1))) >> shift;
    }
    let rounded_mant = mant + 0x0002_0000;
    if (rounded_mant & 0x0080_0000) != 0 {
        let next_exp = (unbiased_exp + 1).min(30) as u32;
        return next_exp << 5;
    }
    ((unbiased_exp as u32) << 5) | (rounded_mant >> 18)
}

pub fn pack_r11g11b10f(r: f32, g: f32, b: f32) -> u32 {
    let rb = f32_to_ufloat11(r);
    let gb = f32_to_ufloat11(g);
    let bb = f32_to_ufloat10(b);
    rb | (gb << 11) | (bb << 22)
}

fn wrap_oct_coord(mut x: isize, mut y: isize, size: usize) -> (usize, usize) {
    let s = size as isize;
    let flip_x = x < 0 || x >= s;
    let flip_y = y < 0 || y >= s;
    if x < 0 {
        x = -x - 1;
    } else if x >= s {
        x = 2 * s - 1 - x;
    }
    if y < 0 {
        y = -y - 1;
    } else if y >= s {
        y = 2 * s - 1 - y;
    }
    if flip_x {
        y = s - 1 - y;
    }
    if flip_y {
        x = s - 1 - x;
    }
    (x.clamp(0, s - 1) as usize, y.clamp(0, s - 1) as usize)
}

fn sample_oct_bilinear(tex: &[Vec3], size: usize, dir: Vec3) -> Vec3 {
    let (u, v) = dir_to_oct_uv(dir);
    let fx = u * size as f32 - 0.5;
    let fy = v * size as f32 - 0.5;
    let x0 = fx.floor() as isize;
    let y0 = fy.floor() as isize;
    let tx = (fx - x0 as f32).clamp(0.0, 1.0);
    let ty = (fy - y0 as f32).clamp(0.0, 1.0);
    let (ax0, ay0) = wrap_oct_coord(x0, y0, size);
    let (ax1, ay1) = wrap_oct_coord(x0 + 1, y0, size);
    let (bx0, by0) = wrap_oct_coord(x0, y0 + 1, size);
    let (bx1, by1) = wrap_oct_coord(x0 + 1, y0 + 1, size);
    let c00 = tex[ay0 * size + ax0];
    let c10 = tex[ay1 * size + ax1];
    let c01 = tex[by0 * size + bx0];
    let c11 = tex[by1 * size + bx1];
    c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
}

fn radical_inverse_vdc_sky(mut bits: u32) -> f32 {
    bits = bits.rotate_right(16);
    bits = ((bits & 0x5555_5555) << 1) | ((bits & 0xAAAA_AAAA) >> 1);
    bits = ((bits & 0x3333_3333) << 2) | ((bits & 0xCCCC_CCCC) >> 2);
    bits = ((bits & 0x0F0F_0F0F) << 4) | ((bits & 0xF0F0_F0F0) >> 4);
    bits = ((bits & 0x00FF_00FF) << 8) | ((bits & 0xFF00_FF00) >> 8);
    (bits as f32) * 2.328_306_4e-10
}

fn bake_sky_octahedral_f32_mips(params: &SkyParams) -> Vec<Vec<Vec3>> {
    let trans_lut = TransmittanceLut::bake(params.turbidity);
    let ms_lut = MultiScatteringLut::bake(params.turbidity, params.ground_albedo, &trans_lut);
    let mut mips: Vec<Vec<Vec3>> = Vec::with_capacity(SKY_ENV_OCT_MIPS as usize);
    let base_size = SKY_ENV_OCT_SIZE as usize;
    let mut mip0 = Vec::with_capacity(base_size * base_size);
    for y in 0..base_size {
        let v = (y as f32 + 0.5) / base_size as f32;
        for x in 0..base_size {
            let u = (x as f32 + 0.5) / base_size as f32;
            let dir = oct_uv_to_dir(u, v);
            let rad = evaluate_sky_radiance_with_luts(dir, params, &trans_lut, &ms_lut);
            mip0.push(clamp_sky_radiance(rad));
        }
    }
    // Karis (2013) GGX importance-sampled specular IBL prefilter over mip0.
    let mut sub_mips: Vec<Vec<Vec3>> = Vec::with_capacity((SKY_ENV_OCT_MIPS as usize).saturating_sub(1));
    let mip0_ref = &mip0;
    let mut dst_size = base_size;
    for mip_idx in 1..SKY_ENV_OCT_MIPS {
        dst_size = (dst_size / 2).max(1);
        let roughness = (mip_idx as f32 / (SKY_ENV_OCT_MIPS - 1) as f32).clamp(0.05, 1.0);
        let alpha = roughness * roughness;
        let a2 = alpha * alpha;
        let sample_count = 32u32;
        let mut dst = Vec::with_capacity(dst_size * dst_size);
        for dy in 0..dst_size {
            let v = (dy as f32 + 0.5) / dst_size as f32;
            for dx in 0..dst_size {
                let u = (dx as f32 + 0.5) / dst_size as f32;
                let n = oct_uv_to_dir(u, v);
                let up = if n.y.abs() < 0.999 { Vec3::Y } else { Vec3::X };
                let tangent = up.cross(n).normalize_or_zero();
                let bitangent = n.cross(tangent);
                let mut acc = Vec3::ZERO;
                let mut w_sum = 0.0_f32;
                for s in 0..sample_count {
                    let xi1 = (s as f32 + 0.5) / sample_count as f32;
                    let xi2 = radical_inverse_vdc_sky(s);
                    let phi = 2.0 * PI * xi1;
                    let cos_theta = ((1.0 - xi2) / (1.0 + (a2 - 1.0) * xi2).max(1e-6))
                        .clamp(0.0, 1.0)
                        .sqrt();
                    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
                    let h = (tangent * (phi.cos() * sin_theta)
                        + bitangent * (phi.sin() * sin_theta)
                        + n * cos_theta)
                        .normalize_or_zero();
                    let l = (2.0 * n.dot(h) * h - n).normalize_or_zero();
                    let ndl = n.dot(l).max(0.0);
                    if ndl > 1e-4 {
                        acc += sample_oct_bilinear(mip0_ref, base_size, l) * ndl;
                        w_sum += ndl;
                    }
                }
                let out = if w_sum > 1e-5 {
                    acc / w_sum
                } else {
                    sample_oct_bilinear(mip0_ref, base_size, n)
                };
                dst.push(clamp_sky_radiance(out));
            }
        }
        sub_mips.push(dst);
    }
    mips.push(mip0);
    mips.extend(sub_mips);

    mips
}

pub fn bake_sky_octahedral_rgba16f_mips(params: &SkyParams) -> Vec<Vec<[u16; 4]>> {
    let one_f16 = f32_to_f16(1.0);
    bake_sky_octahedral_f32_mips(params)
        .into_iter()
        .map(|mip| {
            mip.into_iter()
                .map(|c| [f32_to_f16(c.x), f32_to_f16(c.y), f32_to_f16(c.z), one_f16])
                .collect()
        })
        .collect()
}

pub fn bake_sky_octahedral_r11g11b10f_mips(params: &SkyParams) -> Vec<Vec<u32>> {
    bake_sky_octahedral_f32_mips(params)
        .into_iter()
        .map(|mip| {
            mip.into_iter()
                .map(|c| pack_r11g11b10f(c.x, c.y, c.z))
                .collect()
        })
        .collect()
}

pub const REFL_PROBE_OCT_SIZE: u32 = 32;
pub const REFL_PROBE_OCT_MIPS: u32 = 5;
pub const MAX_REFL_PROBES: u32 = 8;

/// Prefilter an octahedral `mip0` radiance buffer into `mip_count` GGX specular mips
/// using Karis (2013) importance sampling and octahedral fold-edge wrapping.
fn prefilter_octahedral_ggx_mips(
    mip0: Vec<Vec3>,
    base_size: usize,
    mip_count: u32,
    sample_count: u32,
) -> Vec<Vec<Vec3>> {
    let mut mips: Vec<Vec<Vec3>> = Vec::with_capacity(mip_count as usize);
    let mut sub_mips: Vec<Vec<Vec3>> = Vec::with_capacity((mip_count as usize).saturating_sub(1));
    let mut dst_size = base_size;
    for mip_idx in 1..mip_count {
        dst_size = (dst_size / 2).max(1);
        let roughness = (mip_idx as f32 / (mip_count - 1).max(1) as f32).clamp(0.05, 1.0);
        let alpha = roughness * roughness;
        let a2 = alpha * alpha;
        let mut dst = Vec::with_capacity(dst_size * dst_size);
        for dy in 0..dst_size {
            let v = (dy as f32 + 0.5) / dst_size as f32;
            for dx in 0..dst_size {
                let u = (dx as f32 + 0.5) / dst_size as f32;
                let n = oct_uv_to_dir(u, v);
                let up = if n.y.abs() < 0.999 { Vec3::Y } else { Vec3::X };
                let tangent = up.cross(n).normalize_or_zero();
                let bitangent = n.cross(tangent);
                let mut acc = Vec3::ZERO;
                let mut w_sum = 0.0_f32;
                for s in 0..sample_count {
                    let xi1 = (s as f32 + 0.5) / sample_count as f32;
                    let xi2 = radical_inverse_vdc_sky(s);
                    let phi = 2.0 * PI * xi1;
                    let cos_theta = ((1.0 - xi2) / (1.0 + (a2 - 1.0) * xi2).max(1e-6))
                        .clamp(0.0, 1.0)
                        .sqrt();
                    let sin_theta = (1.0 - cos_theta * cos_theta).max(0.0).sqrt();
                    let h = (tangent * (phi.cos() * sin_theta)
                        + bitangent * (phi.sin() * sin_theta)
                        + n * cos_theta)
                        .normalize_or_zero();
                    let l = (2.0 * n.dot(h) * h - n).normalize_or_zero();
                    let ndl = n.dot(l).max(0.0);
                    if ndl > 1e-4 {
                        acc += sample_oct_bilinear(&mip0, base_size, l) * ndl;
                        w_sum += ndl;
                    }
                }
                let out = if w_sum > 1e-5 {
                    acc / w_sum
                } else {
                    sample_oct_bilinear(&mip0, base_size, n)
                };
                dst.push(clamp_sky_radiance(out));
            }
        }
        sub_mips.push(dst);
    }
    mips.push(mip0);
    mips.extend(sub_mips);
    mips
}

/// Capture a single reflection probe's local scene radiance via BVH raytracing from
/// `probe.position` into an octahedral environment map and prefilter GGX specular mips.
pub(crate) fn bake_reflection_probe_octahedral_f32_mips(
    probe: &crate::mesh::LiveReflectionProbe,
    bvh: &crate::gi::GiSurfaceBvh<'_>,
    lights: &[crate::gi::GiLightSample],
    sun_dir: Vec3,
    sun_color: Vec3,
    atmo: &AtmosphereParams,
    trans_lut: &TransmittanceLut,
    ms_lut: &MultiScatteringLut,
) -> Vec<Vec<Vec3>> {
    let base_size = REFL_PROBE_OCT_SIZE as usize;
    let origin = Vec3::from_array(probe.position);
    let p_sky = Vec3::from_array(probe.sky_color).max(Vec3::ZERO);
    let p_gnd = Vec3::from_array(probe.ground_color).max(Vec3::ZERO);
    let sun_dir_n = sun_dir.normalize_or_zero();
    let sun_col = sun_color.max(Vec3::ZERO);
    let has_sun = sun_dir_n.length_squared() > 0.5 && sun_col.length_squared() > 1e-6;
    let inv_pi = 1.0 / PI;
    let mut mip0 = Vec::with_capacity(base_size * base_size);

    for y in 0..base_size {
        let v = (y as f32 + 0.5) / base_size as f32;
        for x in 0..base_size {
            let u = (x as f32 + 0.5) / base_size as f32;
            let dir = oct_uv_to_dir(u, v);
            let rad = if let Some(hit) = bvh.trace_ray(origin, dir, 256.0) {
                let mut l_out = hit.emissive;
                let shadow_origin = hit.pos + hit.normal * 0.02;
                if has_sun {
                    let ndl = hit.normal.dot(sun_dir_n).max(0.0);
                    if ndl > 1e-4 && !bvh.is_occluded(shadow_origin, sun_dir_n, 128.0) {
                        l_out += hit.albedo * inv_pi * sun_col * ndl;
                    }
                }
                for l in lights {
                    let to_l = l.position - hit.pos;
                    let dist2 = to_l.length_squared();
                    if dist2 <= 1e-6 || dist2 >= l.range * l.range {
                        continue;
                    }
                    let dist = dist2.sqrt();
                    let l_dir = to_l / dist;
                    let ndl = hit.normal.dot(l_dir).max(0.0);
                    if ndl <= 1e-4 {
                        continue;
                    }
                    if !bvh.is_occluded(shadow_origin, l_dir, (dist - 0.04).max(0.01)) {
                        let ratio = (dist / l.range.max(1e-3)).clamp(0.0, 1.0);
                        let win = (1.0 - ratio * ratio * ratio * ratio).max(0.0);
                        let atten = (win * win) / (1.0 + dist2);
                        l_out += hit.albedo * inv_pi * l.color.max(Vec3::ZERO) * (l.intensity.max(0.0) * atten * ndl);
                    }
                }
                // Secondary ambient fill on hit surfaces so shadowed geometry is not pure black.
                let amb = if probe.interior {
                    p_gnd.lerp(p_sky, (hit.normal.y * 0.5 + 0.5).clamp(0.0, 1.0)) * 0.35
                } else {
                    evaluate_sky_radiance_with_luts(hit.normal, atmo, trans_lut, ms_lut) * 0.25
                };
                l_out += hit.albedo * inv_pi * amb;
                l_out
            } else if probe.interior {
                p_gnd.lerp(p_sky, (dir.y * 0.5 + 0.5).clamp(0.0, 1.0))
            } else {
                evaluate_sky_radiance_with_luts(dir, atmo, trans_lut, ms_lut)
            };
            mip0.push(clamp_sky_radiance(rad));
        }
    }

    prefilter_octahedral_ggx_mips(mip0, base_size, REFL_PROBE_OCT_MIPS, 24)
}

/// Capture and GGX-prefilter up to `MAX_REFL_PROBES` reflection probes sharing a single
/// scene BVH and atmosphere LUT bake, packed as `R16G16B16A16_SFLOAT` texels per layer/mip.
pub fn bake_reflection_probes_rgba16f_mips(
    probes: &[crate::mesh::LiveReflectionProbe],
    surfaces: &[crate::gi::GiSurfaceSample],
    lights: &[crate::gi::GiLightSample],
    sun_dir: Vec3,
    sun_color: Vec3,
    atmo: &AtmosphereParams,
) -> Vec<Vec<Vec<[u16; 4]>>> {
    let count = probes.len().min(MAX_REFL_PROBES as usize);
    if count == 0 {
        return Vec::new();
    }
    let bvh = crate::gi::GiSurfaceBvh::build(surfaces);
    let trans_lut = TransmittanceLut::bake(atmo.turbidity);
    let ms_lut = MultiScatteringLut::bake(atmo.turbidity, atmo.ground_albedo, &trans_lut);
    let one_f16 = f32_to_f16(1.0);
    let mut layers = Vec::with_capacity(count);
    for probe in &probes[..count] {
        let f32_mips = bake_reflection_probe_octahedral_f32_mips(
            probe,
            &bvh,
            lights,
            sun_dir,
            sun_color,
            atmo,
            &trans_lut,
            &ms_lut,
        );
        let packed_mips = f32_mips
            .into_iter()
            .map(|mip| {
                mip.into_iter()
                    .map(|c| [f32_to_f16(c.x), f32_to_f16(c.y), f32_to_f16(c.z), one_f16])
                    .collect()
            })
            .collect();
        layers.push(packed_mips);
    }
    layers
}

#[derive(Clone, Debug)]
pub struct SkyLut {
    width: u32,
    height: u32,
    rgba32f: Vec<[f32; 4]>,
}

impl SkyLut {
    pub fn bake(params: &AtmosphereParams, width: u32, height: u32) -> Self {
        let trans_lut = TransmittanceLut::bake(params.turbidity);
        let ms_lut = MultiScatteringLut::bake(params.turbidity, params.ground_albedo, &trans_lut);
        let mut rgba32f = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let dir = equirect_uv_to_dir(u, v);
                let radiance = evaluate_sky_radiance_with_luts(dir, params, &trans_lut, &ms_lut);
                rgba32f.push([radiance.x, radiance.y, radiance.z, 1.0]);
            }
        }
        Self {
            width,
            height,
            rgba32f,
        }
    }

    pub fn bake_default(params: &AtmosphereParams) -> Self {
        Self::bake(params, SKY_LUT_WIDTH, SKY_LUT_HEIGHT)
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

    pub fn to_rgba16f(&self) -> Vec<[u16; 4]> {
        self.rgba32f
            .iter()
            .map(|t| {
                [
                    f32_to_f16(t[0]),
                    f32_to_f16(t[1]),
                    f32_to_f16(t[2]),
                    f32_to_f16(t[3]),
                ]
            })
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

    pub fn sample_direction(&self, dir: Vec3) -> Vec3 {
        let (u_norm, v_norm) = dir_to_equirect_uv(dir);
        let fx_full = u_norm * self.width as f32 - 0.5;
        let fy_full = v_norm * self.height as f32 - 0.5;

        let x0 = fx_full.floor().clamp(0.0, (self.width - 1) as f32) as u32;
        let x1 = (x0 + 1).min(self.width - 1);
        let y0 = fy_full.floor().clamp(0.0, (self.height - 1) as f32) as u32;
        let y1 = (y0 + 1).min(self.height - 1);

        let fx = (fx_full - x0 as f32).clamp(0.0, 1.0);
        let fy = (fy_full - y0 as f32).clamp(0.0, 1.0);

        let t00 = self.rgba32f[(y0 * self.width + x0) as usize];
        let t10 = self.rgba32f[(y0 * self.width + x1) as usize];
        let t01 = self.rgba32f[(y1 * self.width + x0) as usize];
        let t11 = self.rgba32f[(y1 * self.width + x1) as usize];

        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let a = t00[c] + (t10[c] - t00[c]) * fx;
            let b = t01[c] + (t11[c] - t01[c]) * fx;
            out[c] = a + (b - a) * fy;
        }
        Vec3::new(out[0], out[1], out[2])
    }
}

pub const SKYBOX_LUT_WGSL: &str = r#"
struct AtmosphereUniform {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir_intensity: vec4<f32>,
    atmosphere_params: vec4<f32>,
    ground_albedo: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    fog_color_density: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> atmo: AtmosphereUniform;

@group(0) @binding(1)
var sky_env_tex: texture_2d<f32>;

@group(0) @binding(2)
var sky_env_sampler: sampler;

@group(0) @binding(3)
var sky_trans_tex: texture_2d<f32>;

struct SkyboxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ray_dir: vec3<f32>,
};

@vertex
fn vs_skybox(@builtin(vertex_index) vid: u32) -> SkyboxOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var out: SkyboxOut;
    let p = verts[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    let near_w = atmo.inv_view_proj * vec4<f32>(p, 1.0, 1.0);
    let far_w = atmo.inv_view_proj * vec4<f32>(p, 0.0, 1.0);
    out.ray_dir = (far_w.xyz / far_w.w) - (near_w.xyz / near_w.w);
    return out;
}

fn dir_to_oct_uv(dir: vec3<f32>) -> vec2<f32> {
    let n = dir / max(abs(dir.x) + abs(dir.y) + abs(dir.z), 1e-6);
    var oct = n.xz;
    if (n.y < 0.0) {
        let sign_x = select(-1.0, 1.0, oct.x >= 0.0);
        let sign_z = select(-1.0, 1.0, oct.y >= 0.0);
        oct = vec2<f32>(
            (1.0 - abs(oct.y)) * sign_x,
            (1.0 - abs(oct.x)) * sign_z,
        );
    }
    return clamp(oct * 0.5 + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
}

fn eval_studio_sky(dir: vec3<f32>, exposure: f32) -> vec3<f32> {
    let y = clamp(dir.y, -1.0, 1.0);
    let zenith = vec3<f32>(0.22, 0.25, 0.30);
    let horizon = vec3<f32>(0.42, 0.45, 0.50);
    let floor_col = vec3<f32>(0.14, 0.15, 0.18);
    let upper = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), 0.65));
    let lower = mix(horizon * 0.72, floor_col, pow(clamp(-y, 0.0, 1.0), 0.55));
    let studio = mix(lower, upper, smoothstep(-0.08, 0.08, y));
    return max(studio * max(exposure * 3.2, 0.35), vec3<f32>(0.0));
}

fn sample_transmittance_lut(altitude_m: f32, cos_zenith: f32) -> vec3<f32> {
    let planet_r = 6360000.0;
    let atmo_r = 6460000.0;
    let r = clamp(planet_r + max(altitude_m, 0.0), planet_r, atmo_r - 1.0);
    let mu = clamp(cos_zenith, -1.0, 1.0);
    let h_max = sqrt(atmo_r * atmo_r - planet_r * planet_r);
    let rho = sqrt(max(r * r - planet_r * planet_r, 0.0));
    let disc = max(r * r * (mu * mu - 1.0) + atmo_r * atmo_r, 0.0);
    let d = max(-r * mu + sqrt(disc), 0.0);
    let d_min = atmo_r - r;
    let d_max = rho + h_max;
    let u = clamp((d - d_min) / max(d_max - d_min, 1e-4), 0.0, 1.0);
    let v = clamp(rho / h_max, 0.0, 1.0);
    return max(textureSampleLevel(sky_trans_tex, sky_env_sampler, vec2<f32>(u, v), 0.0).rgb, vec3<f32>(0.0));
}

fn pcg_hash_u32(v_in: u32) -> u32 {
    let state = v_in * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn star_hash3(cell: vec3<i32>) -> vec2<f32> {
    let ux = bitcast<u32>(cell.x);
    let uy = bitcast<u32>(cell.y);
    let uz = bitcast<u32>(cell.z);
    let h1 = pcg_hash_u32(ux ^ pcg_hash_u32(uy ^ pcg_hash_u32(uz)));
    let h2 = pcg_hash_u32(h1 ^ 0x9e3779b9u);
    return vec2<f32>(f32(h1 & 0x00ffffffu), f32(h2 & 0x00ffffffu)) * (1.0 / 16777216.0);
}

@fragment
fn fs_skybox(in: SkyboxOut) -> @location(0) vec4<f32> {
    let sun_dir = normalize(atmo.sun_dir_intensity.xyz);
    let sun_intensity = atmo.sun_dir_intensity.w;
    let turbidity = clamp(atmo.atmosphere_params.x, 1.0, 10.0);
    let exposure = max(atmo.atmosphere_params.z, 0.01);
    let sky_mode = atmo.atmosphere_params.w;

    let dir = normalize(in.ray_dir);
    var hdr: vec3<f32>;
    if (sky_mode > 1.5) {
        hdr = eval_studio_sky(dir, exposure);
    } else {
        hdr = max(
            textureSampleLevel(sky_env_tex, sky_env_sampler, dir_to_oct_uv(dir), 0.0).rgb,
            vec3<f32>(0.0),
        );

        let y = clamp(dir.y, -1.0, 1.0);
        let sun_y = sun_dir.y;
        let cos_theta = clamp(dot(dir, sun_dir), -1.0, 1.0);
        let sun_above = smoothstep(-0.04, 0.04, y) * smoothstep(-0.06, 0.04, sun_y);
        if (sun_above > 0.001 && cos_theta > 0.995) {
            let t_sun = sample_transmittance_lut(2.0, max(sun_y, 0.0));
            let sun_core = smoothstep(0.99955, 0.99990, cos_theta) * sun_above;
            hdr = hdr + t_sun * (sun_intensity * exposure * 3.2 * sun_core);
        }

        let moon_dir = -sun_dir;
        let moon_above = smoothstep(-0.04, 0.05, y) * smoothstep(-0.06, 0.08, moon_dir.y);
        let cos_moon = clamp(dot(dir, moon_dir), -1.0, 1.0);
        let moon_disc = smoothstep(0.99855, 0.99918, cos_moon) * moon_above;
        let night_factor = 1.0 - smoothstep(-0.10, 0.14, sun_y);
        let sun_scale = max(sun_intensity / 22.0, 0.12);
        if (moon_above > 0.001 && cos_moon > 0.99855) {
            let moon_vis_gain = mix(0.25, 1.0, night_factor) * sun_scale;
            let up_ref = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(moon_dir.y) > 0.95);
            let m_right = normalize(cross(up_ref, moon_dir));
            let m_up = cross(moon_dir, m_right);
            let m_uv = vec2<f32>(dot(dir, m_right), dot(dir, m_up)) * 20.833333;
            let r2 = dot(m_uv, m_uv);
            let limb = sqrt(max(1.0 - r2 * 0.65, 0.08));
            let mare_a = sin(m_uv.x * 5.2 + 0.7) * cos(m_uv.y * 4.6 - 0.4);
            let mare_b = sin((m_uv.x - m_uv.y) * 9.5 + 1.3) * cos((m_uv.x + m_uv.y) * 8.1);
            let mare = clamp(0.84 + 0.14 * mare_a + 0.07 * mare_b, 0.56, 1.08);
            let moon_col = vec3<f32>(0.88, 0.92, 1.0) * (limb * mare);
            hdr = hdr + moon_col * (moon_disc * 9.5 * moon_vis_gain * exposure);
        }
        if (night_factor > 0.01 && y > 0.02) {
            let star_grid = vec3<i32>(floor(dir * 160.0));
            let h = star_hash3(star_grid);
            let star_mask = step(0.996, h.x) * (1.0 - moon_disc);
            let cell_center = normalize(vec3<f32>(star_grid) + vec3<f32>(0.5));
            let star_dot = smoothstep(0.99985, 0.99999, dot(dir, cell_center));
            let star_tint = mix(vec3<f32>(0.78, 0.86, 1.0), vec3<f32>(1.0, 0.92, 0.78), h.y);
            let star_fade = smoothstep(0.02, 0.25, y) * night_factor;
            hdr = hdr + star_tint * (star_mask * star_dot * (1.2 + 2.4 * h.y) * star_fade * sun_scale * exposure);
        }
    }

    if (atmo.fog_color_density.w > 0.00001) {
        let horizon_factor = 1.0 - smoothstep(0.0, 0.35, max(dir.y, 0.0));
        let fog_strength = clamp(1.0 - exp(-atmo.fog_color_density.w * 42.0), 0.0, 1.0);
        hdr = mix(hdr, atmo.fog_color_density.xyz, horizon_factor * fog_strength);
    }

    let safe_hdr = select(
        vec3<f32>(0.0),
        clamp(hdr, vec3<f32>(0.0), vec3<f32>(64.0)),
        hdr == hdr
    );
    return vec4<f32>(safe_hdr, 1.0);
}
"#;

pub const ATMOSPHERIC_SKYBOX_WGSL: &str = r#"
struct AtmosphereUniform {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir_intensity: vec4<f32>,
    atmosphere_params: vec4<f32>,
    ground_albedo: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    fog_color_density: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> atmo: AtmosphereUniform;

struct SkyboxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ray_dir: vec3<f32>,
};

@vertex
fn vs_skybox(@builtin(vertex_index) vid: u32) -> SkyboxOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var out: SkyboxOut;
    let p = verts[vid];
    out.pos = vec4<f32>(p, 0.0, 1.0);
    let near_w = atmo.inv_view_proj * vec4<f32>(p, 1.0, 1.0);
    let far_w = atmo.inv_view_proj * vec4<f32>(p, 0.0, 1.0);
    out.ray_dir = (far_w.xyz / far_w.w) - (near_w.xyz / near_w.w);
    return out;
}

fn ray_sphere_intersect(origin: vec3<f32>, dir: vec3<f32>, radius: f32) -> vec2<f32> {
    let b = dot(origin, dir);
    let c = dot(origin, origin) - radius * radius;
    let disc = b * b - c;
    if (disc < 0.0) {
        return vec2<f32>(-1.0, -1.0);
    }
    let sqrt_d = sqrt(disc);
    return vec2<f32>(-b - sqrt_d, -b + sqrt_d);
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    return 0.059683104 * (1.0 + cos_theta * cos_theta);
}

fn mie_phase_cornette_shanks(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let num = 3.0 * (1.0 - g2) * (1.0 + cos_theta * cos_theta);
    let base = max(1.0 + g2 - 2.0 * g * cos_theta, 1e-4);
    let denom = 25.132741 * (2.0 + g2) * pow(base, 1.5);
    return num / denom;
}

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn agx_tonemap_srgb(color: vec3<f32>) -> vec3<f32> {
    let agx_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.0423282422610123, 0.0423756549057051),
        vec3<f32>(0.0784335999999992, 0.878468636469772, 0.0784336),
        vec3<f32>(0.0792237451477643, 0.0791661274605434, 0.879142973793104)
    );
    let agx_mat_inv = mat3x3<f32>(
        vec3<f32>(1.19687900512017, -0.0528968517574562, -0.0529716355144438),
        vec3<f32>(-0.0980208811401368, 1.15190312990417, -0.0980434501171241),
        vec3<f32>(-0.0990297440797205, -0.0989611768448433, 1.15107367264116)
    );
    let min_ev = -12.47393;
    let max_ev = 4.026069;
    var val = agx_mat * max(color, vec3<f32>(1e-6));
    val = clamp(log2(val), vec3<f32>(min_ev), vec3<f32>(max_ev));
    val = (val - vec3<f32>(min_ev)) / (max_ev - min_ev);
    val = agx_default_contrast_approx(val);
    val = agx_mat_inv * val;
    return clamp(val, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn integrate_atmosphere(view_dir: vec3<f32>, sun_dir: vec3<f32>, sun_intensity: f32, turbidity: f32, mie_g: f32) -> vec3<f32> {
    let planet_radius = 6360000.0;
    let atmo_radius = 6460000.0;
    let hr_scale = 8000.0;
    let hm_scale = 1200.0;
    let mie_scale = 0.5 + 0.5 * clamp(turbidity, 1.0, 10.0);
    let beta_r = vec3<f32>(5.802e-6, 13.558e-6, 33.1e-6);
    let beta_m = vec3<f32>(3.996e-6 * mie_scale);
    let beta_m_ext = vec3<f32>((3.996e-6 + 4.40e-6) * mie_scale);
    let beta_o = vec3<f32>(0.650e-6, 1.881e-6, 0.085e-6);

    let origin = vec3<f32>(0.0, planet_radius + 2.0, 0.0);
    let hit = ray_sphere_intersect(origin, view_dir, atmo_radius);
    if (hit.y <= 0.0) {
        return vec3<f32>(0.0);
    }

    let view_steps = 12;
    let sun_steps = 6;
    let step_len = hit.y / f32(view_steps);

    var od_r = 0.0;
    var od_m = 0.0;
    var od_o = 0.0;
    var scatter_r = vec3<f32>(0.0);
    var scatter_m = vec3<f32>(0.0);

    for (var i = 0; i < view_steps; i = i + 1) {
        let t = (f32(i) + 0.5) * step_len;
        let pos = origin + view_dir * t;
        let height = max(length(pos) - planet_radius, 0.0);

        let hr = exp(-height / hr_scale) * step_len;
        let hm = exp(-height / hm_scale) * step_len;
        let ho = max(1.0 - abs(height - 25000.0) / 15000.0, 0.0) * step_len;
        od_r = od_r + hr;
        od_m = od_m + hm;
        od_o = od_o + ho;

        let sun_hit = ray_sphere_intersect(pos, sun_dir, atmo_radius);
        let planet_hit = ray_sphere_intersect(pos, sun_dir, planet_radius);
        if (sun_hit.y <= 0.0 || planet_hit.x > 0.0) {
            continue;
        }

        let sun_step = sun_hit.y / f32(sun_steps);
        var sun_od_r = 0.0;
        var sun_od_m = 0.0;
        var sun_od_o = 0.0;
        for (var j = 0; j < sun_steps; j = j + 1) {
            let sun_pos = pos + sun_dir * ((f32(j) + 0.5) * sun_step);
            let sun_h = max(length(sun_pos) - planet_radius, 0.0);
            sun_od_r = sun_od_r + exp(-sun_h / hr_scale) * sun_step;
            sun_od_m = sun_od_m + exp(-sun_h / hm_scale) * sun_step;
            sun_od_o = sun_od_o + max(1.0 - abs(sun_h - 25000.0) / 15000.0, 0.0) * sun_step;
        }

        let tau = beta_r * (od_r + sun_od_r) + beta_m_ext * (od_m + sun_od_m) + beta_o * (od_o + sun_od_o);
        let transmittance = exp(-tau);
        scatter_r = scatter_r + transmittance * hr;
        scatter_m = scatter_m + transmittance * hm;
    }

    let cos_theta = clamp(dot(view_dir, sun_dir), -1.0, 1.0);
    let pr = rayleigh_phase(cos_theta);
    let pm = mie_phase_cornette_shanks(cos_theta, mie_g);
    var radiance = (scatter_r * beta_r * pr + scatter_m * beta_m * pm) * sun_intensity;

    let sun_disk = smoothstep(0.9993, 0.99985, cos_theta);
    let view_tau = beta_r * od_r + beta_m_ext * od_m + beta_o * od_o;
    radiance = radiance + exp(-view_tau) * (sun_intensity * 0.6 * sun_disk);
    return max(radiance, vec3<f32>(0.0));
}

@fragment
fn fs_skybox(in: SkyboxOut) -> @location(0) vec4<f32> {
    let dir = normalize(in.ray_dir);
    let sun_dir = normalize(atmo.sun_dir_intensity.xyz);
    let sun_intensity = atmo.sun_dir_intensity.w;
    let turbidity = clamp(atmo.atmosphere_params.x, 1.0, 10.0);
    let mie_g = clamp(atmo.atmosphere_params.y, -0.99, 0.99);
    let exposure = max(atmo.atmosphere_params.z, 0.01);

    let sky_dir = normalize(vec3<f32>(dir.x, max(dir.y, 0.015), dir.z));
    let sky_col = integrate_atmosphere(sky_dir, sun_dir, sun_intensity, turbidity, mie_g);
    let sun_vis = clamp(sun_dir.y * 2.5 + 0.15, 0.02, 1.0);
    let ground_col = atmo.ground_albedo.xyz * sun_vis * (sun_intensity * 0.08);
    let t = pow(clamp(-dir.y, 0.0, 1.0), 0.5);
    let lower_col = mix(sky_col * 0.72, ground_col, t);
    let radiance = mix(lower_col, sky_col, smoothstep(-0.08, 0.08, dir.y));

    return vec4<f32>(agx_tonemap_srgb(radiance * exposure), 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::{
        ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, AtmosphereUniform, SKY_ENV_OCT_MIPS,
        SKY_ENV_OCT_SIZE, SKY_LUT_HEIGHT, SKY_LUT_WIDTH, SKYBOX_LUT_WGSL, SkyLut, SkyParams,
        TRANSMITTANCE_LUT_HEIGHT, TRANSMITTANCE_LUT_WIDTH, TransmittanceLut,
        bake_sky_octahedral_r11g11b10f_mips, bake_sky_octahedral_rgba16f_mips, bake_sky_sh,
        dir_to_equirect_uv, dir_to_oct_uv, equirect_uv_to_dir, evaluate_sky_radiance,
        oct_uv_to_dir, pack_r11g11b10f,
    };
    use crate::gi::f32_to_f16;
    use crate::shader::compile_wgsl;
    use bbe_core::Vec3;

    #[test]
    fn naga_compiles_atmospheric_skybox_wgsl() {
        let compiled = compile_wgsl(ATMOSPHERIC_SKYBOX_WGSL, "vs_skybox", "fs_skybox").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.spirv.len() > 5);
    }

    #[test]
    fn naga_compiles_skybox_lut_wgsl() {
        let compiled = compile_wgsl(SKYBOX_LUT_WGSL, "vs_skybox", "fs_skybox").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.spirv.len() > 5);
        assert_eq!(std::mem::size_of::<AtmosphereUniform>() % 16, 0);
        assert!(SKYBOX_LUT_WGSL.contains("eval_studio_sky"));
        assert!(SKYBOX_LUT_WGSL.contains("sky_env_tex"));
        assert!(SKYBOX_LUT_WGSL.contains("fog_color_density"));
        assert!(SKYBOX_LUT_WGSL.contains("vec3<f32>(64.0)"));
        assert!(SKYBOX_LUT_WGSL.contains("hdr == hdr"));
    }

    #[test]
    fn transmittance_lut_attenuates_horizon_more_strongly_in_blue_than_red() {
        let lut = TransmittanceLut::bake(2.0);
        assert_eq!(lut.width(), TRANSMITTANCE_LUT_WIDTH);
        assert_eq!(lut.height(), TRANSMITTANCE_LUT_HEIGHT);
        let t_zenith = lut.sample(2.0, 1.0);
        let t_horizon = lut.sample(2.0, 0.05);
        assert!(t_zenith.x > t_horizon.x && t_zenith.z > t_horizon.z);
        assert!(t_horizon.x > t_horizon.z);
    }

    #[test]
    fn sky_lut_64x32_bakes_equirectangular_rgba16f_and_matches_rayleigh_sky() {
        let sun = Vec3::new(0.58, 0.68, 0.45).normalize();
        let params = AtmosphereParams::from_sun_and_turbidity(sun, 2.0);
        let lut = SkyLut::bake_default(&params);

        assert_eq!(lut.width(), SKY_LUT_WIDTH);
        assert_eq!(lut.height(), SKY_LUT_HEIGHT);
        assert_eq!(lut.rgba32f().len(), (SKY_LUT_WIDTH * SKY_LUT_HEIGHT) as usize);
        assert_eq!(
            lut.to_rgba16f().len(),
            (SKY_LUT_WIDTH * SKY_LUT_HEIGHT) as usize
        );
        assert_eq!(
            lut.to_rgba16f_bytes().len(),
            (SKY_LUT_WIDTH * SKY_LUT_HEIGHT * 8) as usize
        );

        for texel in lut.rgba32f() {
            assert!(texel[0].is_finite() && texel[0] >= 0.0);
            assert!(texel[1].is_finite() && texel[1] >= 0.0);
            assert!(texel[2].is_finite() && texel[2] >= 0.0);
            assert_eq!(texel[3], 1.0);
        }

        let zenith_lut = lut.sample_direction(Vec3::Y);
        assert!(
            zenith_lut.z > zenith_lut.x,
            "baked SkyLut zenith must be bluer than red: {:?}",
            zenith_lut
        );

        let sample_dir = Vec3::new(-0.3, 0.45, 0.84).normalize();
        let (u, v) = dir_to_equirect_uv(sample_dir);
        let roundtrip = equirect_uv_to_dir(u, v);
        assert!((roundtrip - sample_dir).length() < 1e-4);

        let ref_rad = evaluate_sky_radiance(sample_dir, &params);
        let lut_rad = lut.sample_direction(sample_dir);
        assert!(
            (lut_rad - ref_rad).length() < ref_rad.length() * 0.25 + 0.05,
            "SkyLut sample {:?} drifted too far from reference {:?}",
            lut_rad,
            ref_rad
        );
    }

    #[test]
    fn sky_radiance_and_sh_bake_reflect_sun_elevation_and_turbidity() {
        let noon_sun = Vec3::new(0.0, 0.96, 0.28).normalize();
        let sunset_sun = Vec3::new(0.995, 0.09, 0.0).normalize();

        let noon_clear = AtmosphereParams::from_sun_and_turbidity(noon_sun, 1.5);
        let noon_hazy = AtmosphereParams::from_sun_and_turbidity(noon_sun, 6.0);

        let zenith_clear = evaluate_sky_radiance(Vec3::Y, &noon_clear);
        assert!(
            zenith_clear.z > zenith_clear.x,
            "Rayleigh noon zenith should be bluer than red: {:?}",
            zenith_clear
        );

        let aureole_dir = Vec3::new(0.0, 0.91, 0.41).normalize();
        let aureole_clear = evaluate_sky_radiance(aureole_dir, &noon_clear);
        let aureole_hazy = evaluate_sky_radiance(aureole_dir, &noon_hazy);
        assert!(
            aureole_hazy.x > aureole_clear.x,
            "higher turbidity must increase Mie forward scattering in solar aureole: {:?} vs {:?}",
            aureole_hazy,
            aureole_clear
        );

        let horizon_dir = Vec3::new(0.0, 0.12, 0.99).normalize();
        let horizon_clear = evaluate_sky_radiance(horizon_dir, &noon_clear);
        let horizon_hazy = evaluate_sky_radiance(horizon_dir, &noon_hazy);
        assert!(
            (horizon_hazy.x / horizon_hazy.z) > (horizon_clear.x / horizon_clear.z),
            "higher turbidity must desaturate horizon towards aerosol haze: {:?} vs {:?}",
            horizon_hazy,
            horizon_clear
        );

        let noon_sh = bake_sky_sh(noon_sun, 2.0, 512);
        let sunset_sh = bake_sky_sh(sunset_sun, 2.0, 512);

        let noon_up = noon_sh.evaluate_irradiance(Vec3::Y);
        let sunset_up = sunset_sh.evaluate_irradiance(Vec3::Y);
        assert!(noon_up.length() > 0.1);
        assert!(sunset_up.length() > 0.01);

        let noon_rb_ratio = noon_up.x / noon_up.z.max(1e-5);
        let sunset_rb_ratio = sunset_up.x / sunset_up.z.max(1e-5);
        assert!(
            sunset_rb_ratio > noon_rb_ratio,
            "sunset SH irradiance should be warmer than noon: sunset ratio {} vs noon ratio {}",
            sunset_rb_ratio,
            noon_rb_ratio
        );
    }

    #[test]
    fn studio_sky_mode_produces_neutral_studio_radiance_distinct_from_outdoor_sky() {
        let mut studio = AtmosphereParams::default();
        studio.sky_mode = 2;
        let outdoor = AtmosphereParams::default();

        let studio_up = evaluate_sky_radiance(Vec3::Y, &studio);
        let studio_down = evaluate_sky_radiance(-Vec3::Y, &studio);
        let outdoor_up = evaluate_sky_radiance(Vec3::Y, &outdoor);

        assert!(studio_up.x.is_finite() && studio_up.y.is_finite() && studio_up.z.is_finite());
        assert!(studio_up.x > studio_down.x);
        assert!((studio_up - outdoor_up).length() > 0.05);
    }

    #[test]
    fn oct_uv_to_dir_unit_length_and_round_trip() {
        for iy in 0..=8 {
            let v = iy as f32 / 8.0;
            for ix in 0..=8 {
                let u = ix as f32 / 8.0;
                let dir = oct_uv_to_dir(u, v);
                assert!(dir.x.is_finite() && dir.y.is_finite() && dir.z.is_finite());
                assert!((dir.length() - 1.0).abs() < 1e-5);
            }
        }

        let cardinal_uvs = [
            (Vec3::Y, (0.5, 0.5)),
            (-Vec3::Y, (1.0, 1.0)),
            (Vec3::X, (1.0, 0.5)),
            (-Vec3::X, (0.0, 0.5)),
            (Vec3::Z, (0.5, 1.0)),
            (-Vec3::Z, (0.5, 0.0)),
        ];
        for (dir, (eu, ev)) in cardinal_uvs {
            let (u, v) = dir_to_oct_uv(dir);
            assert!((u - eu).abs() < 1e-5);
            assert!((v - ev).abs() < 1e-5);
            let rt = oct_uv_to_dir(u, v);
            assert!((rt - dir).length() < 1e-5);
        }

        let dirs = [
            Vec3::X,
            -Vec3::X,
            Vec3::Y,
            -Vec3::Y,
            Vec3::Z,
            -Vec3::Z,
            Vec3::new(1.0, 1.0, 1.0).normalize(),
            Vec3::new(-1.0, 1.0, 1.0).normalize(),
            Vec3::new(1.0, 1.0, -1.0).normalize(),
            Vec3::new(-1.0, 1.0, -1.0).normalize(),
            Vec3::new(1.0, -1.0, 1.0).normalize(),
            Vec3::new(-1.0, -1.0, 1.0).normalize(),
            Vec3::new(1.0, -1.0, -1.0).normalize(),
            Vec3::new(-1.0, -1.0, -1.0).normalize(),
            Vec3::new(0.35, 0.72, 0.59).normalize(),
            Vec3::new(-0.42, 0.61, -0.67).normalize(),
            Vec3::new(0.55, -0.48, -0.68).normalize(),
            Vec3::new(-0.71, -0.33, 0.62).normalize(),
        ];
        for dir in dirs {
            let (u, v) = dir_to_oct_uv(dir);
            assert!((0.0..=1.0).contains(&u));
            assert!((0.0..=1.0).contains(&v));
            let rt = oct_uv_to_dir(u, v);
            assert!((rt - dir).length() < 1e-4);
        }
    }

    #[test]
    fn pack_r11g11b10f_finite_clamping() {
        assert_eq!(pack_r11g11b10f(0.0, 0.0, 0.0), 0);
        assert_eq!(pack_r11g11b10f(-5.0, f32::NAN, f32::NEG_INFINITY), 0);
        assert_eq!(pack_r11g11b10f(1.0, 1.0, 1.0), 0x781E_03C0);

        let p64 = pack_r11g11b10f(64.0, 64.0, 64.0);
        assert_eq!(p64, 0xA82A_0540);
        let max_packed = pack_r11g11b10f(super::SKY_RADIANCE_MAX, super::SKY_RADIANCE_MAX, super::SKY_RADIANCE_MAX);
        assert_eq!(pack_r11g11b10f(100000.0, 1e20, f32::INFINITY), max_packed);
        assert_ne!(pack_r11g11b10f(1000.0, 1000.0, 1000.0), p64);

        for sample in [
            pack_r11g11b10f(0.0001, 0.5, 3.25),
            pack_r11g11b10f(64.0, 64.0, 64.0),
            pack_r11g11b10f(f32::INFINITY, f32::NAN, -1.0),
        ] {
            assert!(((sample >> 6) & 0x1F) < 31);
            assert!(((sample >> 17) & 0x1F) < 31);
            assert!(((sample >> 27) & 0x1F) < 31);
        }
    }

    #[test]
    fn bake_sky_octahedral_5_mip_pyramid_sizes_and_finite_values() {
        assert_eq!(SKY_ENV_OCT_SIZE, 64);
        assert_eq!(SKY_ENV_OCT_MIPS, 5);
        let expected_sizes = [4096usize, 1024, 256, 64, 16];
        let one_f16 = f32_to_f16(1.0);

        let mut studio = SkyParams::default();
        studio.sky_mode = 2;
        for params in [SkyParams::default(), studio] {
            let rgba_mips = bake_sky_octahedral_rgba16f_mips(&params);
            let r11_mips = bake_sky_octahedral_r11g11b10f_mips(&params);
            assert_eq!(rgba_mips.len(), SKY_ENV_OCT_MIPS as usize);
            assert_eq!(r11_mips.len(), SKY_ENV_OCT_MIPS as usize);

            for (idx, &expected) in expected_sizes.iter().enumerate() {
                assert_eq!(rgba_mips[idx].len(), expected);
                assert_eq!(r11_mips[idx].len(), expected);
                for texel in &rgba_mips[idx] {
                    assert!((texel[0] & 0x7C00) != 0x7C00);
                    assert!((texel[1] & 0x7C00) != 0x7C00);
                    assert!((texel[2] & 0x7C00) != 0x7C00);
                    assert_eq!(texel[3], one_f16);
                }
                for &packed in &r11_mips[idx] {
                    assert!(((packed >> 6) & 0x1F) < 31);
                    assert!(((packed >> 17) & 0x1F) < 31);
                    assert!(((packed >> 27) & 0x1F) < 31);
                }
            }
        }
    }

    #[test]
    fn wave2d_multiscatter_lut_rgb_and_ggx_mips_are_finite() {
        let params = AtmosphereParams::from_sun_and_turbidity(Vec3::new(0.4, 0.7, 0.5), 2.5);
        let trans = TransmittanceLut::bake(params.turbidity);
        assert_eq!(trans.to_rgba16f_bytes().len(), (TRANSMITTANCE_LUT_WIDTH * TRANSMITTANCE_LUT_HEIGHT * 8) as usize);
        let ms = super::MultiScatteringLut::bake(params.turbidity, Vec3::new(0.5, 0.2, 0.1), &trans);
        let s_day = ms.sample(100.0, 0.8);
        assert!(s_day.is_finite() && s_day.x > 0.0 && s_day.y > 0.0 && s_day.z > 0.0);
        let mips = super::bake_sky_octahedral_f32_mips(&params);
        assert_eq!(mips.len(), SKY_ENV_OCT_MIPS as usize);
        for mip in &mips {
            assert!(mip.iter().all(|v| v.is_finite() && v.min_element() >= 0.0));
        }
    }

    #[test]
    fn wave2d_patch_multiscatter_f_ms_is_physically_nontrivial() {
        let params = AtmosphereParams::from_sun_and_turbidity(Vec3::new(0.0, 0.5, 0.866).normalize(), 2.5);
        let trans = TransmittanceLut::bake(params.turbidity);
        let ms = super::MultiScatteringLut::bake(params.turbidity, params.ground_albedo, &trans);
        let zero_ms = super::MultiScatteringLut {
            size: ms.size,
            data: vec![Vec3::ZERO; ms.data.len()],
        };
        let horizon_dir = Vec3::new(1.0, 0.03, 0.0).normalize();
        let rad_single = super::evaluate_sky_radiance_with_luts(horizon_dir, &params, &trans, &zero_ms);
        let rad_multi = super::evaluate_sky_radiance_with_luts(horizon_dir, &params, &trans, &ms);
        let gain_b = rad_multi.z / rad_single.z.max(1e-6);
        assert!(
            gain_b > 1.15,
            "multi-scatter gain at sea-level horizon must be > 1.15x (got {gain_b:.3}, single={rad_single:?}, multi={rad_multi:?})"
        );
        let ms_sample = ms.sample(0.0, params.sun_direction.y);
        assert!(
            ms_sample.z > 0.02 && ms_sample.is_finite(),
            "sea-level multi-scatter LUT must be physically non-trivial, got {ms_sample:?}"
        );
    }

    #[test]
    fn wave2d_patch_sample_oct_bilinear_wraps_fold_edges() {
        let size = 4usize;
        let mut tex = vec![Vec3::ZERO; size * size];
        // Left border texel (x=0, y=1) vs its wrapped fold neighbor (x=0, y=2).
        tex[1 * size + 0] = Vec3::new(1.0, 0.0, 0.0);
        tex[2 * size + 0] = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(super::wrap_oct_coord(-1, 1, size), (0, 2));
        assert_eq!(super::wrap_oct_coord(-1, -1, size), (3, 3));
        // u=0.0 places fx = -0.5, halfway between x=-1 (wrapped to (0,2)) and x=0 ((0,1)).
        let dir = oct_uv_to_dir(0.0, 1.5 / size as f32);
        let sampled = super::sample_oct_bilinear(&tex, size, dir);
        assert!(
            (sampled.x - 0.5).abs() < 1e-3 && (sampled.y - 0.5).abs() < 1e-3,
            "octahedral edge tap must blend with wrapped fold neighbor, got {sampled:?}"
        );
    }
}
