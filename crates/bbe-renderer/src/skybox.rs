use crate::gi::{ShL2, f32_to_f16};
use bbe_core::{Mat4, Vec3};
use std::f32::consts::PI;

pub const SKY_LUT_WIDTH: u32 = 64;
pub const SKY_LUT_HEIGHT: u32 = 32;

const PLANET_RADIUS_M: f32 = 6_360_000.0;
const ATMOSPHERE_RADIUS_M: f32 = 6_420_000.0;
const RAYLEIGH_SCALE_HEIGHT_M: f32 = 8_000.0;
const MIE_SCALE_HEIGHT_M: f32 = 1_200.0;
const RAYLEIGH_BETA: Vec3 = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
const MIE_BASE_BETA: f32 = 2.1e-5;

#[derive(Copy, Clone, Debug)]
pub struct AtmosphereParams {
    pub sun_direction: Vec3,
    pub sun_intensity: f32,
    pub turbidity: f32,
    pub mie_g: f32,
    pub ground_albedo: Vec3,
    pub exposure: f32,
}

impl Default for AtmosphereParams {
    fn default() -> Self {
        Self {
            sun_direction: Vec3::new(0.35, 0.72, 0.59).normalize(),
            sun_intensity: 22.0,
            turbidity: 2.0,
            mie_g: 0.76,
            ground_albedo: Vec3::new(0.18, 0.16, 0.14),
            exposure: 0.25,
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
                0.0,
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
}

fn ray_sphere_intersect(origin: Vec3, dir: Vec3, radius: f32) -> (f32, f32) {
    let b = origin.dot(dir);
    let c = origin.dot(origin) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return (-1.0, -1.0);
    }
    let sqrt_d = disc.sqrt();
    (-b - sqrt_d, -b + sqrt_d)
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    (3.0 / (16.0 * PI)) * (1.0 + cos_theta * cos_theta)
}

fn mie_phase_cornette_shanks(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let num = 3.0 * (1.0 - g2) * (1.0 + cos_theta * cos_theta);
    let denom = 8.0 * PI * (2.0 + g2) * (1.0 + g2 - 2.0 * g * cos_theta).max(1e-4).powf(1.5);
    num / denom
}

fn vec3_exp(v: Vec3) -> Vec3 {
    Vec3::new(v.x.exp(), v.y.exp(), v.z.exp())
}

fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn evaluate_upper_sky(view_dir: Vec3, params: &AtmosphereParams) -> Vec3 {
    let sun_dir = params.sun_direction.normalize_or_zero();
    let turbidity = params.turbidity.clamp(1.0, 10.0);
    let mie_g = params.mie_g.clamp(-0.99, 0.99);
    let mie_beta = Vec3::splat(MIE_BASE_BETA * turbidity);
    let mie_extinction = mie_beta * 1.11;

    let origin = Vec3::new(0.0, PLANET_RADIUS_M + 1.0, 0.0);
    let (_, t_max) = ray_sphere_intersect(origin, view_dir, ATMOSPHERE_RADIUS_M);
    if t_max <= 0.0 {
        return Vec3::ZERO;
    }

    let view_steps: u32 = 16;
    let sun_steps: u32 = 8;
    let step_len = t_max / view_steps as f32;

    let mut optical_depth_r = 0.0_f32;
    let mut optical_depth_m = 0.0_f32;
    let mut scatter_r = Vec3::ZERO;
    let mut scatter_m = Vec3::ZERO;

    for i in 0..view_steps {
        let t = (i as f32 + 0.5) * step_len;
        let pos = origin + view_dir * t;
        let height = (pos.length() - PLANET_RADIUS_M).max(0.0);

        let hr = (-height / RAYLEIGH_SCALE_HEIGHT_M).exp() * step_len;
        let hm = (-height / MIE_SCALE_HEIGHT_M).exp() * step_len;
        optical_depth_r += hr;
        optical_depth_m += hm;

        let (_, sun_t_max) = ray_sphere_intersect(pos, sun_dir, ATMOSPHERE_RADIUS_M);
        let (planet_t0, _) = ray_sphere_intersect(pos, sun_dir, PLANET_RADIUS_M);
        if sun_t_max <= 0.0 || planet_t0 > 0.0 {
            continue;
        }

        let sun_step_len = sun_t_max / sun_steps as f32;
        let mut sun_od_r = 0.0_f32;
        let mut sun_od_m = 0.0_f32;
        for j in 0..sun_steps {
            let sun_pos = pos + sun_dir * ((j as f32 + 0.5) * sun_step_len);
            let sun_h = (sun_pos.length() - PLANET_RADIUS_M).max(0.0);
            sun_od_r += (-sun_h / RAYLEIGH_SCALE_HEIGHT_M).exp() * sun_step_len;
            sun_od_m += (-sun_h / MIE_SCALE_HEIGHT_M).exp() * sun_step_len;
        }

        let tau = RAYLEIGH_BETA * (optical_depth_r + sun_od_r)
            + mie_extinction * (optical_depth_m + sun_od_m);
        let transmittance = vec3_exp(-tau);

        scatter_r += transmittance * hr;
        scatter_m += transmittance * hm;
    }

    let cos_theta = view_dir.dot(sun_dir).clamp(-1.0, 1.0);
    let phase_r = rayleigh_phase(cos_theta);
    let phase_m = mie_phase_cornette_shanks(cos_theta, mie_g);

    let mut radiance =
        (scatter_r * RAYLEIGH_BETA * phase_r + scatter_m * mie_beta * phase_m) * params.sun_intensity;

    let sun_disk_edge = ((cos_theta - 0.9993) / (0.99985 - 0.9993)).clamp(0.0, 1.0);
    let sun_disk = sun_disk_edge * sun_disk_edge * (3.0 - 2.0 * sun_disk_edge);
    if sun_disk > 0.0 {
        let view_tau = RAYLEIGH_BETA * optical_depth_r + mie_extinction * optical_depth_m;
        radiance += vec3_exp(-view_tau) * (params.sun_intensity * 0.6 * sun_disk);
    }

    radiance.max(Vec3::ZERO)
}

pub fn evaluate_sky_radiance(dir: Vec3, params: &AtmosphereParams) -> Vec3 {
    let view_dir = dir.normalize_or_zero();
    let sun_dir = params.sun_direction.normalize_or_zero();
    if view_dir.y >= 0.08 {
        return evaluate_upper_sky(view_dir, params);
    }

    let horizon_dir = Vec3::new(view_dir.x, view_dir.y.max(0.015), view_dir.z).normalize();
    let sky_col = evaluate_upper_sky(horizon_dir, params);
    let sun_vis = (sun_dir.y * 2.5 + 0.15).clamp(0.02, 1.0);
    let ground_col = params.ground_albedo * sun_vis * (params.sun_intensity * 0.08);
    let ground_t = (-view_dir.y).clamp(0.0, 1.0).powf(0.5);
    let lower_col = (sky_col * 0.72).lerp(ground_col, ground_t);
    let blend = smoothstep_f32(-0.08, 0.08, view_dir.y);
    lower_col.lerp(sky_col, blend)
}

pub fn bake_atmosphere_sh(params: &AtmosphereParams, sample_count: u32) -> ShL2 {
    ShL2::project_environment(|dir| evaluate_sky_radiance(dir, params), sample_count)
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

#[derive(Clone, Debug)]
pub struct SkyLut {
    width: u32,
    height: u32,
    rgba32f: Vec<[f32; 4]>,
}

impl SkyLut {
    pub fn bake(params: &AtmosphereParams, width: u32, height: u32) -> Self {
        assert!(width > 0 && height > 0);
        let mut rgba32f = Vec::with_capacity((width * height) as usize);
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let dir = equirect_uv_to_dir(u, v);
                let radiance = evaluate_sky_radiance(dir, params);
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
};

@group(0) @binding(0)
var<uniform> atmo: AtmosphereUniform;

struct SkyboxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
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
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
    return out;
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

fn eval_procedural_sky(dir: vec3<f32>, sun_dir: vec3<f32>, sun_intensity: f32, turbidity: f32, mie_g: f32, dof_blur: f32, bloom_int: f32) -> vec3<f32> {
    let y = clamp(dir.y, -1.0, 1.0);
    let sun_y = sun_dir.y;
    let day_factor = smoothstep(-0.14, 0.28, sun_y);
    let sunset_factor = smoothstep(-0.16, 0.04, sun_y) * (1.0 - smoothstep(0.08, 0.48, sun_y));
    let haze = clamp((turbidity - 1.0) / 9.0, 0.0, 1.0);
    let sun_scale = max(sun_intensity / 22.0, 0.12);

    let day_zenith = mix(vec3<f32>(0.36, 0.96, 2.65), vec3<f32>(0.78, 1.18, 1.88), haze * 0.65);
    let sunset_zenith = vec3<f32>(0.24, 0.36, 0.82);
    let night_zenith = vec3<f32>(0.025, 0.045, 0.11);
    let zenith_col = mix(night_zenith, mix(day_zenith, sunset_zenith, sunset_factor * 0.65), day_factor) * sun_scale;

    let day_horizon = mix(vec3<f32>(1.55, 1.98, 2.48), vec3<f32>(2.10, 2.05, 1.95), haze * 0.7);
    let sunset_horizon = vec3<f32>(2.85, 1.32, 0.56);
    let night_horizon = vec3<f32>(0.06, 0.09, 0.17);
    let horizon_col = mix(night_horizon, mix(day_horizon, sunset_horizon, sunset_factor * 0.85), day_factor) * sun_scale;

    let y_up = max(y, 0.0);
    let elev_pow = mix(0.42, 0.68, haze);
    var sky_col = mix(horizon_col, zenith_col, pow(y_up, elev_pow));

    let cos_theta = clamp(dot(dir, sun_dir), -1.0, 1.0);
    let g = clamp(mie_g, 0.0, 0.90);
    let g2 = g * g;
    let mie_denom = pow(max(1.0 + g2 - 2.0 * g * cos_theta, 0.03), 1.5);
    let mie_phase = (1.0 - g2) / (12.5663706 * mie_denom);

    let sun_tint = mix(vec3<f32>(1.0, 0.46, 0.18), vec3<f32>(1.0, 0.95, 0.86), smoothstep(-0.02, 0.42, sun_y));
    let mie_strength = (0.20 + haze * 0.55) * day_factor * sun_scale;
    sky_col = sky_col + sun_tint * (mie_phase * mie_strength);

    let horizon_band = exp(-abs(y) * 8.0);
    let sun_glow_horiz = pow(max(cos_theta, 0.0), 3.0) * sunset_factor * horizon_band;
    sky_col = sky_col + vec3<f32>(1.45, 0.68, 0.24) * sun_glow_horiz * sun_scale;

    let sun_above = smoothstep(-0.06, 0.06, y) * smoothstep(-0.08, 0.05, sun_y);
    let disc_inner = mix(0.9991, 0.9945, dof_blur);
    let disc_outer = mix(0.99985, 0.9985, dof_blur);
    let sun_disc = smoothstep(disc_inner, disc_outer, cos_theta) * sun_above;
    sky_col = sky_col + sun_tint * (sun_intensity * 0.55 * sun_disc * mix(1.0, 0.55, dof_blur));

    if (bloom_int > 0.001) {
        let halo_pow = mix(22.0, 6.0, clamp(bloom_int * 0.5, 0.0, 1.0));
        let sun_halo = pow(max(cos_theta, 0.0), halo_pow) * sun_above;
        sky_col = sky_col + sun_tint * (sun_halo * bloom_int * 1.45 * sun_scale);
    }

    let ground_base = atmo.ground_albedo.xyz * mix(0.25, 1.35, day_factor) * sun_scale;
    let ground_nadir = ground_base * 0.55;
    let ground_t = pow(clamp(-y, 0.0, 1.0), 0.55);
    let ground_hemisphere = mix(horizon_col * 0.78, ground_nadir, ground_t);

    let sky_blend = smoothstep(-0.08, 0.08, y);
    var radiance = mix(ground_hemisphere, sky_col, sky_blend);
    radiance = radiance + horizon_col * (horizon_band * 0.08 * (1.0 - abs(y)));
    return max(radiance, vec3<f32>(0.0));
}

fn dir_from_ndc(ndc: vec2<f32>) -> vec3<f32> {
    let far_clip = vec4<f32>(ndc.x, ndc.y, 1.0, 1.0);
    let world_far = atmo.inv_view_proj * far_clip;
    return normalize(world_far.xyz / world_far.w - atmo.camera_pos.xyz);
}

@fragment
fn fs_skybox(in: SkyboxOut) -> @location(0) vec4<f32> {
    let sun_dir = normalize(atmo.sun_dir_intensity.xyz);
    let sun_intensity = atmo.sun_dir_intensity.w;
    let turbidity = clamp(atmo.atmosphere_params.x, 1.0, 10.0);
    let mie_g = clamp(atmo.atmosphere_params.y, 0.0, 0.92);
    let exposure = max(atmo.atmosphere_params.z, 0.01);

    let bloom_int = atmo.post_params_b.z;
    let bloom_thresh = atmo.post_params_b.w;
    let chroma = atmo.post_params_d.x;
    let sharpen = atmo.post_params_d.y;
    let dof_focus = atmo.post_params_e.x;
    let dof_aperture = atmo.post_params_e.y;
    let mb_int = atmo.post_params_e.z;
    let mb_shutter = atmo.post_params_e.w;

    let dof_blur = clamp((60.0 - dof_focus) / max(dof_aperture * 9.0, 2.0), 0.0, 1.0)
        * smoothstep(0.01, 0.25, dof_aperture);

    let dir = dir_from_ndc(in.ndc);
    var radiance: vec3<f32>;

    if (chroma > 0.001) {
        let radial = in.ndc * (chroma * 0.042);
        let dir_r = dir_from_ndc(in.ndc + radial);
        let dir_b = dir_from_ndc(in.ndc - radial);
        let r_col = eval_procedural_sky(dir_r, sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
        let g_col = eval_procedural_sky(dir, sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
        let b_col = eval_procedural_sky(dir_b, sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
        radiance = vec3<f32>(r_col.r, g_col.g, b_col.b);
    } else {
        radiance = eval_procedural_sky(dir, sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
    }

    let vel_speed = atmo.camera_velocity.z;
    if (mb_int > 0.001 && vel_speed > 0.0005) {
        let smear = clamp(atmo.camera_velocity.xy * (mb_int * mb_shutter * 1.8), vec2<f32>(-0.18), vec2<f32>(0.18));
        let s1 = eval_procedural_sky(dir_from_ndc(in.ndc - smear), sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
        let s2 = eval_procedural_sky(dir_from_ndc(in.ndc + smear), sun_dir, sun_intensity, turbidity, mie_g, dof_blur, bloom_int);
        radiance = radiance * 0.5 + (s1 + s2) * 0.25;
    }

    var hdr = max(radiance * exposure * max(atmo.post_params_a.y, 0.05), vec3<f32>(0.0));
    var bloom_lift = vec3<f32>(0.0);
    if (bloom_int > 0.001) {
        let luma = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let excess = max(luma - bloom_thresh * 0.45, 0.0);
        let knee = excess / (excess + 0.45);
        hdr = hdr + hdr * (knee * bloom_int * 1.45);
        bloom_lift = hdr * (knee * bloom_int * 0.22);
    }

    var col: vec3<f32>;
    let tm = atmo.post_params_a.x;
    if (tm > 2.5) {
        col = clamp(pow(hdr, vec3<f32>(1.0 / 2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
    } else if (tm > 1.5) {
        let m = hdr / (hdr + vec3<f32>(1.0));
        col = pow(clamp(m, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
    } else if (tm > 0.5) {
        let m = clamp((hdr * (2.51 * hdr + 0.03)) / (hdr * (2.43 * hdr + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
        col = pow(m, vec3<f32>(1.0 / 2.2));
    } else {
        col = agx_tonemap_srgb(hdr);
    }

    col = clamp(col + bloom_lift, vec3<f32>(0.0), vec3<f32>(1.0));

    if (dof_blur > 0.001) {
        let sky_avg = vec3<f32>(dot(col, vec3<f32>(0.2126, 0.7152, 0.0722)));
        col = mix(col, mix(col, sky_avg * 0.92 + vec3<f32>(0.06), 0.35), dof_blur * 0.65);
    }

    let temp = atmo.post_params_c.z;
    let tint = atmo.post_params_c.w;
    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let warm = vec3<f32>(1.0 + temp * 0.28, 1.0 + tint * 0.18, 1.0 - temp * 0.28);
        col = clamp(col * warm, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    col = clamp((col - vec3<f32>(0.5)) * atmo.post_params_a.z + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let ls = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = clamp(mix(vec3<f32>(ls), col, atmo.post_params_a.w), vec3<f32>(0.0), vec3<f32>(1.0));

    if (sharpen > 0.001) {
        let clarity = (col - vec3<f32>(ls)) * (sharpen * 0.22);
        col = clamp(col + clarity, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let uv_s = in.pos.xy * atmo.screen_size.zw;
    let dist_s = length(uv_s - vec2<f32>(0.5, 0.5)) * 1.4142135;

    let vig_int = atmo.post_params_b.x;
    let vig_smooth = max(atmo.post_params_b.y, 0.05);
    if (vig_int > 0.001) {
        let edge_start = clamp(0.76 - vig_smooth * 0.56, 0.10, 0.78);
        let vig = pow(smoothstep(edge_start, 1.04, dist_s), 1.15);
        col = col * (1.0 - vig * clamp(vig_int, 0.0, 1.0));
    }

    let grain_int = atmo.post_params_c.y;
    if (grain_int > 0.001) {
        let p3 = fract(vec3<f32>(in.pos.x + atmo.post_params_d.w * 17.0, in.pos.y + atmo.post_params_d.w * 31.0, in.pos.x) * 0.1031);
        let gd = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
        let gn = fract((p3.x + p3.y) * p3.z + gd) - 0.5;
        col = clamp(col + vec3<f32>(gn * grain_int * 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
    }
    return vec4<f32>(col, 1.0);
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
};

@group(0) @binding(0)
var<uniform> atmo: AtmosphereUniform;

struct SkyboxOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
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
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.ndc = p;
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
    let atmo_radius = 6420000.0;
    let hr_scale = 8000.0;
    let hm_scale = 1200.0;
    let beta_r = vec3<f32>(5.8e-6, 13.5e-6, 33.1e-6);
    let beta_m = vec3<f32>(2.1e-5 * turbidity);
    let beta_m_ext = beta_m * 1.11;

    let origin = vec3<f32>(0.0, planet_radius + 1.0, 0.0);
    let hit = ray_sphere_intersect(origin, view_dir, atmo_radius);
    if (hit.y <= 0.0) {
        return vec3<f32>(0.0);
    }

    let view_steps = 12;
    let sun_steps = 6;
    let step_len = hit.y / f32(view_steps);

    var od_r = 0.0;
    var od_m = 0.0;
    var scatter_r = vec3<f32>(0.0);
    var scatter_m = vec3<f32>(0.0);

    for (var i = 0; i < view_steps; i = i + 1) {
        let t = (f32(i) + 0.5) * step_len;
        let pos = origin + view_dir * t;
        let height = max(length(pos) - planet_radius, 0.0);

        let hr = exp(-height / hr_scale) * step_len;
        let hm = exp(-height / hm_scale) * step_len;
        od_r = od_r + hr;
        od_m = od_m + hm;

        let sun_hit = ray_sphere_intersect(pos, sun_dir, atmo_radius);
        let planet_hit = ray_sphere_intersect(pos, sun_dir, planet_radius);
        if (sun_hit.y <= 0.0 || planet_hit.x > 0.0) {
            continue;
        }

        let sun_step = sun_hit.y / f32(sun_steps);
        var sun_od_r = 0.0;
        var sun_od_m = 0.0;
        for (var j = 0; j < sun_steps; j = j + 1) {
            let sun_pos = pos + sun_dir * ((f32(j) + 0.5) * sun_step);
            let sun_h = max(length(sun_pos) - planet_radius, 0.0);
            sun_od_r = sun_od_r + exp(-sun_h / hr_scale) * sun_step;
            sun_od_m = sun_od_m + exp(-sun_h / hm_scale) * sun_step;
        }

        let tau = beta_r * (od_r + sun_od_r) + beta_m_ext * (od_m + sun_od_m);
        let transmittance = exp(-tau);
        scatter_r = scatter_r + transmittance * hr;
        scatter_m = scatter_m + transmittance * hm;
    }

    let cos_theta = clamp(dot(view_dir, sun_dir), -1.0, 1.0);
    let pr = rayleigh_phase(cos_theta);
    let pm = mie_phase_cornette_shanks(cos_theta, mie_g);
    var radiance = (scatter_r * beta_r * pr + scatter_m * beta_m * pm) * sun_intensity;

    let sun_disk = smoothstep(0.9993, 0.99985, cos_theta);
    let view_tau = beta_r * od_r + beta_m_ext * od_m;
    radiance = radiance + exp(-view_tau) * (sun_intensity * 0.6 * sun_disk);
    return max(radiance, vec3<f32>(0.0));
}

@fragment
fn fs_skybox(in: SkyboxOut) -> @location(0) vec4<f32> {
    let far_clip = vec4<f32>(in.ndc.x, in.ndc.y, 1.0, 1.0);
    let world_far = atmo.inv_view_proj * far_clip;
    let dir = normalize(world_far.xyz / world_far.w - atmo.camera_pos.xyz);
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
        ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, SKY_LUT_HEIGHT, SKY_LUT_WIDTH,
        SKYBOX_LUT_WGSL, SkyLut, bake_sky_sh, dir_to_equirect_uv, equirect_uv_to_dir,
        evaluate_sky_radiance,
    };
    use crate::shader::compile_wgsl;
    use bbe_core::Vec3;

    #[test]
    fn naga_compiles_atmospheric_skybox_wgsl() {
        let compiled = compile_wgsl(ATMOSPHERIC_SKYBOX_WGSL, "vs_skybox", "fs_skybox").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
    }

    #[test]
    fn naga_compiles_skybox_lut_wgsl() {
        let compiled = compile_wgsl(SKYBOX_LUT_WGSL, "vs_skybox", "fs_skybox").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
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
}
