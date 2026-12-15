use crate::gi::ShL2;
use bbe_core::{Mat4, Vec3};
use std::f32::consts::PI;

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

pub fn evaluate_sky_radiance(dir: Vec3, params: &AtmosphereParams) -> Vec3 {
    let view_dir = dir.normalize_or_zero();
    let sun_dir = params.sun_direction.normalize_or_zero();
    let turbidity = params.turbidity.clamp(1.0, 10.0);
    let mie_g = params.mie_g.clamp(-0.99, 0.99);
    let mie_beta = Vec3::splat(MIE_BASE_BETA * turbidity);
    let mie_extinction = mie_beta * 1.11;

    if view_dir.y < 0.0 {
        let horizon_dir = Vec3::new(view_dir.x, 0.015, view_dir.z).normalize();
        let horizon_col = evaluate_sky_radiance(horizon_dir, params);
        let sun_vis = (sun_dir.y * 2.5 + 0.15).clamp(0.02, 1.0);
        let ground_col = params.ground_albedo * sun_vis * (params.sun_intensity * 0.08);
        let t = (-view_dir.y).clamp(0.0, 1.0).powf(0.45);
        return (horizon_col * 0.35).lerp(ground_col, t);
    }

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

pub fn bake_atmosphere_sh(params: &AtmosphereParams, sample_count: u32) -> ShL2 {
    ShL2::project_environment(|dir| evaluate_sky_radiance(dir, params), sample_count)
}

pub fn bake_sky_sh(sun_direction: Vec3, turbidity: f32, sample_count: u32) -> ShL2 {
    let params = AtmosphereParams::from_sun_and_turbidity(sun_direction, turbidity);
    bake_atmosphere_sh(&params, sample_count)
}

pub const ATMOSPHERIC_SKYBOX_WGSL: &str = r#"
struct AtmosphereUniform {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir_intensity: vec4<f32>,
    atmosphere_params: vec4<f32>,
    ground_albedo: vec4<f32>,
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

    var radiance = vec3<f32>(0.0);
    if (dir.y >= 0.0) {
        radiance = integrate_atmosphere(dir, sun_dir, sun_intensity, turbidity, mie_g);
    } else {
        let horizon_dir = normalize(vec3<f32>(dir.x, 0.015, dir.z));
        let horizon_col = integrate_atmosphere(horizon_dir, sun_dir, sun_intensity, turbidity, mie_g);
        let sun_vis = clamp(sun_dir.y * 2.5 + 0.15, 0.02, 1.0);
        let ground_col = atmo.ground_albedo.xyz * sun_vis * (sun_intensity * 0.08);
        let t = pow(clamp(-dir.y, 0.0, 1.0), 0.45);
        radiance = mix(horizon_col * 0.35, ground_col, t);
    }

    return vec4<f32>(agx_tonemap_srgb(radiance * exposure), 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::{
        ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, bake_sky_sh, evaluate_sky_radiance,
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
