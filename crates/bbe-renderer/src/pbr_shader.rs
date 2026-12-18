pub const SHADOW_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 4>,
    point_lights_color_int: array<vec4<f32>, 4>,
    point_lights_dir_cos_outer: array<vec4<f32>, 4>,
    point_lights_spot_params: array<vec4<f32>, 4>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@vertex
fn vs_shadow(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    return scene.light_view_proj * vec4<f32>(pos, 1.0);
}

@fragment
fn fs_shadow() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
}
"#;

pub const LIVE_SHADOW_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

struct LocalShadowUniform {
    tile_mat: array<mat4x4<f32>, 8>,
    tile_uv_rect: array<vec4<f32>, 8>,
    tile_params: array<vec4<f32>, 8>,
};

struct ObjectPushConstants {
    model: mat4x4<f32>,
    base_color_metallic: vec4<f32>,
    emissive_roughness: vec4<f32>,
    obj_flags: vec4<f32>,
};

var<immediate> pc: ObjectPushConstants;

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(5)
var<uniform> local_shadows: LocalShadowUniform;

@vertex
fn vs_shadow(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    let world_pos = pc.model * vec4<f32>(pos, 1.0);
    let shadow_mode = pc.obj_flags.w;
    if (shadow_mode < 0.5) {
        return scene.light_view_proj * world_pos;
    }
    let tile_idx = min(u32(max(pc.obj_flags.z, 0.0) + 0.5), 7u);
    if (shadow_mode < 1.5) {
        return local_shadows.tile_mat[tile_idx] * world_pos;
    }
    let hemi = select(-1.0, 1.0, shadow_mode < 2.5);
    let rel = (local_shadows.tile_mat[tile_idx] * world_pos).xyz;
    let dist = length(rel);
    let dir = rel / max(dist, 1e-5);
    let dir_z = dir.z * hemi;
    let denom = max(dir_z + 1.0, 0.1);
    let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / denom;
    let params = local_shadows.tile_params[tile_idx];
    let lin_depth = clamp((dist - params.z) / max(params.w - params.z, 1e-4), 0.0, 1.0);
    let out_z = select(lin_depth, -2.0, dir_z < -0.15);
    return vec4<f32>(p_xy.x, p_xy.y, out_z, 1.0);
}

@fragment
fn fs_shadow() -> @location(0) vec4<f32> {
    return vec4<f32>(1.0, 1.0, 1.0, 1.0);
}
"#;


pub const DEPTH_PREPASS_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

struct ObjectPush {
    model: mat4x4<f32>,
    base_color_roughness: vec4<f32>,
    obj_flags: vec4<f32>,
};

var<immediate> obj: ObjectPush;

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@vertex
fn vs_depth(@location(0) pos: vec3<f32>) -> @builtin(position) vec4<f32> {
    let world_pos = (obj.model * vec4<f32>(pos, 1.0)).xyz;
    return scene.view_proj * vec4<f32>(world_pos, 1.0);
}

@fragment
fn fs_depth() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}
"#;

pub const LIVE_SHADOW_ALPHA_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

struct LocalShadowUniform {
    tile_mat: array<mat4x4<f32>, 8>,
    tile_uv_rect: array<vec4<f32>, 8>,
    tile_params: array<vec4<f32>, 8>,
};

struct ObjectPushConstants {
    model: mat4x4<f32>,
    base_color_metallic: vec4<f32>,
    emissive_roughness: vec4<f32>,
    obj_flags: vec4<f32>,
};

struct MaterialUniform {
    albedo_tint: vec4<f32>,
    emission_color_strength: vec4<f32>,
    tex_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    ao_params: vec4<f32>,
    uv_transform: vec4<f32>,
    pbr_params: vec4<f32>,
    channel_params: vec4<f32>,
};

var<immediate> pc: ObjectPushConstants;

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(5)
var<uniform> local_shadows: LocalShadowUniform;

@group(1) @binding(0)
var<uniform> material: MaterialUniform;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var albedo_tex: texture_2d<f32>;

struct ShadowAlphaVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) flags: f32,
};

@vertex
fn vs_shadow_alpha(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) flags: f32,
) -> ShadowAlphaVsOut {
    var out: ShadowAlphaVsOut;
    let world_pos = pc.model * vec4<f32>(pos, 1.0);
    let c0 = pc.model[0].xyz;
    let c1 = pc.model[1].xyz;
    let c2 = pc.model[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let det = dot(c0, cof0);
    let adj_n = cof0 * normal.x + cof1 * normal.y + cof2 * normal.z;
    let raw_n = select(adj_n, -adj_n, det < 0.0);
    let n_len = length(raw_n);
    out.world_pos = world_pos.xyz;
    out.world_normal = select(vec3<f32>(0.0, 1.0, 0.0), raw_n / n_len, n_len > 1e-6);
    out.uv = uv;
    out.flags = flags;
    let shadow_mode = pc.obj_flags.w;
    if (shadow_mode < 0.5) {
        out.clip_pos = scene.light_view_proj * world_pos;
    } else {
        let tile_idx = min(u32(max(pc.obj_flags.z, 0.0) + 0.5), 7u);
        if (shadow_mode < 1.5) {
            out.clip_pos = local_shadows.tile_mat[tile_idx] * world_pos;
        } else {
            let hemi = select(-1.0, 1.0, shadow_mode < 2.5);
            let rel = (local_shadows.tile_mat[tile_idx] * world_pos).xyz;
            let dist = length(rel);
            let dir = rel / max(dist, 1e-5);
            let dir_z = dir.z * hemi;
            let denom = max(dir_z + 1.0, 0.1);
            let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / denom;
            let params = local_shadows.tile_params[tile_idx];
            let lin_depth = clamp((dist - params.z) / max(params.w - params.z, 1e-4), 0.0, 1.0);
            let out_z = select(lin_depth, -2.0, dir_z < -0.15);
            out.clip_pos = vec4<f32>(p_xy.x, p_xy.y, out_z, 1.0);
        }
    }
    return out;
}

fn compute_surface_uv(world_pos: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let an = abs(n);
    if (an.y >= an.x && an.y >= an.z) {
        return world_pos.xz;
    }
    if (an.x >= an.z) {
        return world_pos.zy;
    }
    return world_pos.xy;
}

@fragment
fn fs_shadow_alpha(in: ShadowAlphaVsOut) {
    let flag_bits = u32(max(in.flags, 0.0) + 0.5);
    let has_uv = (flag_bits & 2u) != 0u;
    let n_geom = normalize(in.world_normal);
    let base_uv = select(compute_surface_uv(in.world_pos, n_geom), in.uv, has_uv);
    let mat_uv = base_uv * material.uv_transform.xy + material.uv_transform.zw;
    let lod_bias_offset = clamp(material.channel_params.z, -16.0, 15.99);
    let sampled_a = textureSampleBias(albedo_tex, mat_sampler, mat_uv, lod_bias_offset).a;
    let alpha = material.albedo_tint.a * material.alpha_params.x * select(1.0, sampled_a, material.tex_flags.x > 0.5);
    if (alpha < material.alpha_params.z) {
        discard;
    }
}
"#;

pub const GRID_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

struct GridVsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) world_xz: vec2<f32>,
};

@vertex
fn vs_grid(@builtin(vertex_index) vi: u32) -> GridVsOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-120.0, -120.0),
        vec2<f32>(120.0, -120.0),
        vec2<f32>(120.0, 120.0),
        vec2<f32>(-120.0, -120.0),
        vec2<f32>(120.0, 120.0),
        vec2<f32>(-120.0, 120.0)
    );
    let center = floor(scene.camera_pos.xz);
    let xz = center + corners[vi];
    let world_pos = vec3<f32>(xz.x, 0.0, xz.y);
    var out: GridVsOut;
    out.pos = scene.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_xz = xz;
    return out;
}

@fragment
fn fs_grid(in: GridVsOut) -> @location(0) vec4<f32> {
    let coord = in.world_xz;
    let deriv = max(fwidth(coord), vec2<f32>(1e-4));
    let minor_grid = abs(fract(coord - 0.5) - 0.5) / deriv;
    let minor_line = 1.0 - min(min(minor_grid.x, minor_grid.y), 1.0);

    let coord5 = coord * 0.2;
    let deriv5 = max(fwidth(coord5), vec2<f32>(1e-4));
    let major_grid = abs(fract(coord5 - 0.5) - 0.5) / deriv5;
    let major_line = 1.0 - min(min(major_grid.x, major_grid.y), 1.0);

    let axis_x = 1.0 - clamp(abs(coord.y) / max(deriv.y * 1.65, 1e-4), 0.0, 1.0);
    let axis_z = 1.0 - clamp(abs(coord.x) / max(deriv.x * 1.65, 1e-4), 0.0, 1.0);

    let world_pos = vec3<f32>(coord.x, 0.0, coord.y);
    let cam_vec = world_pos - scene.camera_pos.xyz;
    let cam_dist = length(cam_vec);
    let view_dir = cam_vec / max(cam_dist, 1e-4);
    let dist_fade = exp(-cam_dist * 0.028) * (1.0 - smoothstep(10.0, 95.0, cam_dist));
    let angle_fade = smoothstep(0.015, 0.14, abs(view_dir.y));
    let fade = dist_fade * angle_fade;

    var line_col = vec3<f32>(0.68, 0.72, 0.78);
    var line_alpha = minor_line * 0.24;

    if (major_line > 0.01) {
        line_col = mix(line_col, vec3<f32>(0.84, 0.87, 0.92), major_line);
        line_alpha = max(line_alpha, major_line * 0.44);
    }

    if (axis_x > 0.01) {
        line_col = mix(line_col, vec3<f32>(0.90, 0.28, 0.30), axis_x);
        line_alpha = max(line_alpha, axis_x * 0.82);
    }

    if (axis_z > 0.01) {
        line_col = mix(line_col, vec3<f32>(0.28, 0.54, 0.96), axis_z);
        line_alpha = max(line_alpha, axis_z * 0.82);
    }

    let final_alpha = line_alpha * fade;
    return vec4<f32>(line_col, final_alpha);
}
"#;

pub const PBR_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 4>,
    point_lights_color_int: array<vec4<f32>, 4>,
    point_lights_dir_cos_outer: array<vec4<f32>, 4>,
    point_lights_spot_params: array<vec4<f32>, 4>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(1)
var shadow_tex: texture_depth_2d;

@group(0) @binding(2)
var shadow_sampler: sampler;

@group(0) @binding(3)
var dfg_lut_tex: texture_2d<f32>;

@group(0) @binding(4)
var dfg_lut_sampler: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
    @location(6) light_clip: vec4<f32>,
};

@vertex
fn vs_pbr(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
) -> VsOut {
    var out: VsOut;
    let n_vs = normalize(normal);
    let l_vs = normalize(scene.sun_dir.xyz);
    let ndl_vs = max(dot(n_vs, l_vs), 0.0);
    let normal_bias = 0.012 * (1.0 - ndl_vs) + 0.004;
    out.clip_pos = scene.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.normal = n_vs;
    out.base_color = base_color;
    out.metallic = metallic;
    out.roughness = roughness;
    out.emissive = emissive;
    out.light_clip = scene.light_view_proj * vec4<f32>(pos + n_vs * normal_bias, 1.0);
    return out;
}

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a_safe = max(a, 0.0036);
    let a2 = a_safe * a_safe;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-5);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let ggx_v = n_dot_l * (n_dot_v * (1.0 - a) + a);
    let ggx_l = n_dot_v * (n_dot_l * (1.0 - a) + a);
    return 0.5 / (ggx_v + ggx_l + 1e-5);
}

fn f_schlick(v_dot_h: f32, f0: vec3<f32>) -> vec3<f32> {
    let x = clamp(1.0 - v_dot_h, 0.0, 1.0);
    let x2 = x * x;
    let f = x2 * x2 * x;
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn eval_sh_irradiance(n: vec3<f32>) -> vec3<f32> {
    let x = n.x;
    let y = n.y;
    let z = n.z;
    var result = scene.sh_irradiance[0].xyz * 0.2820948;
    result = result + scene.sh_irradiance[1].xyz * (0.48860252 * y);
    result = result + scene.sh_irradiance[2].xyz * (0.48860252 * z);
    result = result + scene.sh_irradiance[3].xyz * (0.48860252 * x);
    result = result + scene.sh_irradiance[4].xyz * (1.0925485 * x * y);
    result = result + scene.sh_irradiance[5].xyz * (1.0925485 * y * z);
    result = result + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * z * z - 1.0));
    result = result + scene.sh_irradiance[7].xyz * (1.0925485 * x * z);
    result = result + scene.sh_irradiance[8].xyz * (0.54627424 * (x * x - y * y));
    return max(result, vec3<f32>(0.0));
}

fn sample_sky_ibl(dir: vec3<f32>, roughness: f32, sun_dir: vec3<f32>) -> vec3<f32> {
    let y = clamp(dir.y, -1.0, 1.0);
    let horiz_xz = vec3<f32>(dir.x, 0.0, dir.z);
    let horiz_len = length(horiz_xz);
    let horiz_dir = select(vec3<f32>(1.0, 0.0, 0.0), horiz_xz / max(horiz_len, 1e-6), horiz_len > 1e-6);
    let sh_y_base = scene.sh_irradiance[0].xyz * 0.2820948
        - scene.sh_irradiance[6].xyz * 0.31539157
        - scene.sh_irradiance[8].xyz * 0.54627424;
    let sh_y_lin = scene.sh_irradiance[1].xyz * 0.48860252;
    let zenith_sh = max(sh_y_base + sh_y_lin, vec3<f32>(0.0));
    let ground_sh = max(sh_y_base - sh_y_lin, vec3<f32>(0.0));
    let hx = horiz_dir.x;
    let hz = horiz_dir.z;
    let horizon_sh = max(
        scene.sh_irradiance[0].xyz * 0.2820948
            + scene.sh_irradiance[2].xyz * (0.48860252 * hz)
            + scene.sh_irradiance[3].xyz * (0.48860252 * hx)
            + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * hz * hz - 1.0))
            + scene.sh_irradiance[7].xyz * (1.0925485 * hx * hz)
            + scene.sh_irradiance[8].xyz * (0.54627424 * hx * hx),
        vec3<f32>(0.0),
    );
    let hemi_ambient = eval_sh_irradiance(dir) * 0.48;

    let r = clamp(roughness, 0.04, 1.0);
    let blur = r * r;
    let crisp = 1.0 - smoothstep(0.04, 0.45, r);
    let rough_mix = smoothstep(0.42, 0.88, r);

    let zenith = zenith_sh * mix(0.28, 0.44, crisp);
    let horizon = horizon_sh * mix(0.32, 0.52, crisp);
    let ground = ground_sh * mix(0.28, 0.16, crisp);

    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.38, 1.15, blur)));
    let down_col = mix(horizon * mix(0.22, 0.45, blur), ground, pow(clamp(-y, 0.0, 1.0), 0.32));
    let band_edge = mix(0.018, 0.42, blur);
    let blend = smoothstep(-band_edge, band_edge, y);
    var env = mix(down_col, up_col, blend);

    let horizon_band = exp(-abs(y) * mix(16.0, 2.2, blur)) * crisp;
    env = env + horizon * horizon_band * 0.65;

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let disk_pow = mix(420.0, 10.0, pow(r, 0.72));
    let halo_pow = mix(34.0, 3.0, r);
    let sun_disk = pow(sun_dot, disk_pow) * mix(9.5, 0.18, smoothstep(0.04, 0.52, r));
    let sun_halo = pow(sun_dot, halo_pow) * mix(1.35, 0.16, r);
    env = env + scene.sun_color.xyz * (sun_disk + sun_halo) * 0.42;

    return mix(env, hemi_ambient + scene.sun_color.xyz * sun_halo * 0.22, rough_mix);
}

fn sample_shadow(light_clip: vec4<f32>, n: vec3<f32>, l: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let horizon_fade = smoothstep(0.03, 0.22, l.y);
    if (horizon_fade <= 0.001) {
        return 1.0;
    }
    let ndl = max(dot(n, l), 0.0);
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z;

    let edge_dist = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
    if (edge_dist >= 1.0 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }
    let border_fade = 1.0 - smoothstep(0.85, 1.0, edge_dist);

    let texel = select(1.0 / 2048.0, scene.sun_dir.w, scene.sun_dir.w > 1e-6);
    let bias = max(0.0018 * (1.0 - ndl), 0.0006);
    let angle = fract(52.9829189 * fract(dot(frag_xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
    let s = sin(angle);
    let c = cos(angle);
    let radius = texel * 1.45;
    var offsets = array<vec2<f32>, 4>(
        vec2<f32>(-0.326212, -0.405810),
        vec2<f32>(-0.840144, 0.073580),
        vec2<f32>(0.695914, 0.457137),
        vec2<f32>(0.203345, -0.620716)
    );
    var vis = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        let p = offsets[i];
        let rot = vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c) * radius;
        let s_depth = textureSampleLevel(shadow_tex, shadow_sampler, uv + rot, 0);
        if (depth - bias <= s_depth) {
            vis = vis + 1.0;
        }
    }
    let raw_vis = vis * 0.25;
    return mix(1.0, raw_vis, horizon_fade * border_fade);
}

@fragment
fn fs_pbr(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let to_cam = scene.camera_pos.xyz - in.world_pos;
    let cam_dist = length(to_cam);
    let v = to_cam / max(cam_dist, 1e-4);
    let l = normalize(scene.sun_dir.xyz);
    let h = normalize(v + l);

    let albedo = in.base_color;
    let emissive = max(in.emissive, vec3<f32>(0.0));
    let rough = clamp(in.roughness, 0.045, 1.0);
    let metal = clamp(in.metallic, 0.0, 1.0);

    let shading_mode = scene.post_params_d.z;
    if (shading_mode > 1.5) {
        return vec4<f32>(max(albedo + emissive, vec3<f32>(0.0)), 1.0);
    }

    let a = rough * rough;
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    let dfg_uv = vec2<f32>(clamp(n_dot_v, 0.0, 1.0), clamp(rough, 0.0, 1.0));
    let dfg = textureSample(dfg_lut_tex, dfg_lut_sampler, dfg_uv).rg;
    let energy_comp = vec3<f32>(1.0) + f0 * (1.0 / max(dfg.x + dfg.y, 1e-4) - 1.0);

    let d = d_ggx(n_dot_h, a);
    let vis = v_smith_ggx_correlated(n_dot_v, n_dot_l, a);
    let f = f_schlick(v_dot_h, f0);
    let spec_direct = (d * vis) * f * energy_comp;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metal);
    let diff_direct = kd * albedo / 3.14159265;

    var shadow = 0.0;
    if (n_dot_l > 0.0) {
        shadow = sample_shadow(in.light_clip, n, l, in.clip_pos.xy);
    }
    let sun_radiance = scene.sun_color.xyz * 4.2;
    var direct = (diff_direct + spec_direct) * sun_radiance * n_dot_l * shadow;

    let light_count = min(scene.point_light_count.x, 4u);
    if (light_count > 0u) {
        let diff_base = albedo * ((1.0 - metal) * 0.31830989);
        for (var li: u32 = 0u; li < light_count; li = li + 1u) {
            let pos_range = scene.point_lights_pos_range[li];
            let lrange = pos_range.w;
            if (lrange <= 0.0) {
                continue;
            }
            let to_light = pos_range.xyz - in.world_pos;
            let dist_sq = dot(to_light, to_light);
            let range_sq = lrange * lrange;
            if (dist_sq >= range_sq || dist_sq <= 1e-8) {
                continue;
            }
            let n_dot_to = dot(n, to_light);
            if (n_dot_to <= 0.0) {
                continue;
            }
            let inv_dist = inverseSqrt(dist_sq);
            let pl = to_light * inv_dist;
            let pn_dot_l = n_dot_to * inv_dist;
            let dir_outer = scene.point_lights_dir_cos_outer[li];
            let cos_outer = dir_outer.w;
            var spot_atten = 1.0;
            if (cos_outer > -0.5) {
                let cos_theta = dot(-pl, dir_outer.xyz);
                if (cos_theta <= cos_outer) {
                    continue;
                }
                spot_atten = smoothstep(cos_outer, scene.point_lights_spot_params[li].x, cos_theta);
            }
            let r2 = dist_sq / range_sq;
            let window = max(1.0 - r2 * r2, 0.0);
            let atten = ((window * window) / (dist_sq + 1.0)) * spot_atten;
            let col_int = scene.point_lights_color_int[li];
            let ph = normalize(v + pl);
            let pn_dot_h = max(dot(n, ph), 0.0);
            let pv_dot_h = max(dot(v, ph), 0.0);
            let pd = d_ggx(pn_dot_h, a);
            let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
            let pf = f_schlick(pv_dot_h, f0);
            let pspec = (pd * pvis) * pf * energy_comp;
            let pdiff = (vec3<f32>(1.0) - pf) * diff_base;
            direct = direct + (pdiff + pspec) * (col_int.xyz * (col_int.w * atten * pn_dot_l));
        }
    }

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough, l);
    let f_env_base = f0 * dfg.x + vec3<f32>(dfg.y);
    let gf_x = clamp(1.0 - n_dot_v, 0.0, 1.0);
    let gf_x2 = gf_x * gf_x;
    let grazing_fresnel = gf_x2 * gf_x2 * gf_x;
    let smooth_gloss = clamp(1.0 - rough, 0.0, 1.0);
    let f_env = clamp(
        f_env_base + (vec3<f32>(1.0) - f_env_base) * (0.38 * smooth_gloss * smooth_gloss * smooth_gloss * grazing_fresnel),
        vec3<f32>(0.0),
        vec3<f32>(1.0)
    );
    let spec_ibl = prefiltered * f_env * energy_comp;

    let irradiance = eval_sh_irradiance(n) * 0.62;
    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ibl = diff_ibl + spec_ibl;
    var color = (direct + ibl) * 0.95 + emissive;
    if (scene.fog_color_density.w > 0.00001) {
        let fog_t = clamp(1.0 - exp(-cam_dist * scene.fog_color_density.w), 0.0, 1.0);
        color = mix(color, scene.fog_color_density.xyz, fog_t);
    }
    if (shading_mode > 0.5) {
        let edge_n = length(fwidth(n));
        let edge_p = length(fwidth(in.world_pos)) / max(cam_dist * 0.06, 0.05);
        let wire = clamp(smoothstep(0.18, 0.55, edge_n) + smoothstep(0.45, 1.2, edge_p), 0.0, 1.0);
        color = mix(color * 0.22, vec3<f32>(0.35, 0.78, 1.0), wire);
    }

    let safe_color = select(vec3<f32>(0.0), clamp(color, vec3<f32>(0.0), vec3<f32>(64.0)), color == color);
    return vec4<f32>(safe_color, 1.0);
}
"#;

pub fn pbr_opaque_wgsl(source: &str) -> String {
    let target = "    if (alpha_mode > 0.5 && alpha_mode < 1.5) {\n        if (albedo_alpha < material.alpha_params.z) {\n            discard;\n        }\n    }\n";
    assert!(source.contains(target));
    source.replacen(target, "", 1)
}

pub fn pbr_gi_fast_wgsl(source: &str) -> String {
    let mut out = pbr_opaque_wgsl(source);
    let glossy_eval_target = "    if (sdfgi.params1.x >= 0.5 && sdfgi.params1.z >= 0.5 && roughness <= sdfgi.params1.y) {\n        spec = sdfgi_trace_glossy(world_pos, n_geom, refl, roughness, sky_vis);\n    } else {";
    assert!(out.contains(glossy_eval_target));
    out = out.replacen(glossy_eval_target, "    if (false) {\n        spec = vec3<f32>(0.0);\n    } else {", 1);

    let glossy_only_target = "        } else if (sdf_glossy_req) {\n            let refl_dir = reflect(-v, n);\n            gi_spec = sdfgi_trace_glossy(in.world_pos, n_geom, refl_dir, rough, 1.0) * spec_scale;\n            gi_glossy_used = true;\n            blend_w = vol_w;\n        }";
    assert!(out.contains(glossy_only_target));
    out = out.replacen(glossy_only_target, "        }", 1);

    let cs_target = "        if (sdf_cs_str > 0.001 && receive_shadows) {\n            sdf_cs = mix(1.0, sdf_contact_shadow(in.world_pos, n_geom, l, sdf_cs_str), vol_w);\n        }";
    assert!(out.contains(cs_target));
    out = out.replacen(cs_target, "", 1);
    out
}

pub const PBR_TEXTURED_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

struct ObjectPushConstants {
    model: mat4x4<f32>,
    base_color_metallic: vec4<f32>,
    emissive_roughness: vec4<f32>,
    obj_flags: vec4<f32>,
};

var<immediate> pc: ObjectPushConstants;

struct MaterialUniform {
    albedo_tint: vec4<f32>,
    emission_color_strength: vec4<f32>,
    tex_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    ao_params: vec4<f32>,
    uv_transform: vec4<f32>,
    pbr_params: vec4<f32>,
    channel_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(1)
var shadow_tex: texture_depth_2d;

@group(0) @binding(2)
var shadow_sampler: sampler_comparison;

@group(0) @binding(3)
var dfg_lut_tex: texture_2d<f32>;

@group(0) @binding(4)
var dfg_lut_sampler: sampler;

struct LocalShadowUniform {
    tile_mat: array<mat4x4<f32>, 8>,
    tile_uv_rect: array<vec4<f32>, 8>,
    tile_params: array<vec4<f32>, 8>,
};

@group(0) @binding(5)
var<uniform> local_shadows: LocalShadowUniform;

@group(0) @binding(6)
var local_shadow_atlas: texture_depth_2d;

@group(1) @binding(0)
var<uniform> material: MaterialUniform;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var albedo_tex: texture_2d<f32>;

@group(1) @binding(3)
var emission_tex: texture_2d<f32>;

@group(1) @binding(4)
var normal_tex: texture_2d<f32>;

@group(1) @binding(5)
var orm_tex: texture_2d<f32>;

@group(1) @binding(6)
var ao_tex: texture_2d<f32>;

@group(1) @binding(7)
var metallic_tex: texture_2d<f32>;

@group(1) @binding(8)
var roughness_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
    @location(6) light_clip: vec4<f32>,
    @location(7) uv: vec2<f32>,
    @location(8) flags: f32,
    @location(9) vertex_color: vec3<f32>,
};

@vertex
fn vs_pbr(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) flags: f32,
) -> VsOut {
    var out: VsOut;
    let world_pos = (pc.model * vec4<f32>(pos, 1.0)).xyz;
    let c0 = pc.model[0].xyz;
    let c1 = pc.model[1].xyz;
    let c2 = pc.model[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let det = dot(c0, cof0);
    let adj_n = cof0 * normal.x + cof1 * normal.y + cof2 * normal.z;
    let raw_n = select(adj_n, -adj_n, det < 0.0);
    let n_len = length(raw_n);
    let n_vs = select(vec3<f32>(0.0, 1.0, 0.0), raw_n / n_len, n_len > 1e-6);
    let l_vs = normalize(scene.sun_dir.xyz);
    let ndl_vs = max(dot(n_vs, l_vs), 0.0);
    let normal_bias = 0.025 * (1.0 - ndl_vs) + 0.006;
    out.clip_pos = scene.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.normal = n_vs;
    let is_custom_mesh = pc.obj_flags.y > 0.5;
    out.base_color = select(base_color * pc.base_color_metallic.xyz, pc.base_color_metallic.xyz, is_custom_mesh);
    out.vertex_color = select(vec3<f32>(1.0, 1.0, 1.0), base_color, is_custom_mesh);
    out.metallic = select(metallic * pc.base_color_metallic.w, pc.base_color_metallic.w, is_custom_mesh);
    out.roughness = select(roughness * pc.emissive_roughness.w, pc.emissive_roughness.w, is_custom_mesh);
    out.emissive = select(emissive + pc.emissive_roughness.xyz, pc.emissive_roughness.xyz, is_custom_mesh);
    out.light_clip = scene.light_view_proj * vec4<f32>(world_pos + n_vs * normal_bias, 1.0);
    out.uv = uv;
    let raw_flags = u32(max(flags, 0.0) + 0.5);
    let final_flags = select(raw_flags & (~1u), raw_flags, pc.obj_flags.x > 0.5);
    out.flags = f32(final_flags);
    return out;
}

fn sample_channel(c: vec4<f32>, ch: u32) -> f32 {
    let rg = select(c.g, c.r, ch == 0u);
    let ba = select(c.a, c.b, ch == 2u);
    return select(ba, rg, ch < 2u);
}

fn compute_surface_uv(world_pos: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let an = abs(n);
    if (an.y >= an.x && an.y >= an.z) {
        return world_pos.xz;
    }
    if (an.x >= an.z) {
        return world_pos.zy;
    }
    return world_pos.xy;
}

fn perturb_normal(n: vec3<f32>, world_pos: vec3<f32>, uv: vec2<f32>, map_n: vec3<f32>) -> vec3<f32> {
    let raw_dp1 = dpdx(world_pos);
    let raw_dp2 = dpdy(world_pos);
    let raw_duv1 = dpdx(uv);
    let raw_duv2 = dpdy(uv);
    let dp_max = max(length(raw_dp1), length(raw_dp2));
    let duv_max = max(length(raw_duv1), length(raw_duv2));
    let inv_dp = 1.0 / max(dp_max, 1e-12);
    let inv_duv = 1.0 / max(duv_max, 1e-12);
    let dp1 = raw_dp1 * inv_dp;
    let dp2 = raw_dp2 * inv_dp;
    let duv1 = raw_duv1 * inv_duv;
    let duv2 = raw_duv2 * inv_duv;
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let max_sq = max(dot(t, t), dot(b, b));
    if (max_sq < 1e-10 || dp_max < 1e-12 || duv_max < 1e-12) {
        return n;
    }
    let invmax = inverseSqrt(max_sq);
    let t_norm = t * invmax;
    let b_norm = b * invmax;
    let perturbed = t_norm * map_n.x + b_norm * map_n.y + n * map_n.z;
    let p_len_sq = dot(perturbed, perturbed);
    if (!(p_len_sq > 1e-8) || !(p_len_sq < 1e8)) {
        return n;
    }
    let out_n = perturbed * inverseSqrt(p_len_sq);
    return select(n, out_n, dot(out_n, n) > 0.0);
}

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a_safe = max(a, 0.0036);
    let a2 = a_safe * a_safe;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-5);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let ggx_v = n_dot_l * (n_dot_v * (1.0 - a) + a);
    let ggx_l = n_dot_v * (n_dot_l * (1.0 - a) + a);
    return 0.5 / (ggx_v + ggx_l + 1e-5);
}

fn f_schlick(v_dot_h: f32, f0: vec3<f32>) -> vec3<f32> {
    let x = clamp(1.0 - v_dot_h, 0.0, 1.0);
    let x2 = x * x;
    let f = x2 * x2 * x;
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn eval_sh_irradiance(n: vec3<f32>) -> vec3<f32> {
    let x = n.x;
    let y = n.y;
    let z = n.z;
    var result = scene.sh_irradiance[0].xyz * 0.2820948;
    result = result + scene.sh_irradiance[1].xyz * (0.48860252 * y);
    result = result + scene.sh_irradiance[2].xyz * (0.48860252 * z);
    result = result + scene.sh_irradiance[3].xyz * (0.48860252 * x);
    result = result + scene.sh_irradiance[4].xyz * (1.0925485 * x * y);
    result = result + scene.sh_irradiance[5].xyz * (1.0925485 * y * z);
    result = result + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * z * z - 1.0));
    result = result + scene.sh_irradiance[7].xyz * (1.0925485 * x * z);
    result = result + scene.sh_irradiance[8].xyz * (0.54627424 * (x * x - y * y));
    return max(result, vec3<f32>(0.0));
}

fn sample_sky_ibl(dir: vec3<f32>, roughness: f32, sun_dir: vec3<f32>) -> vec3<f32> {
    let y = clamp(dir.y, -1.0, 1.0);
    let horiz_xz = vec3<f32>(dir.x, 0.0, dir.z);
    let horiz_len = length(horiz_xz);
    let horiz_dir = select(vec3<f32>(1.0, 0.0, 0.0), horiz_xz / max(horiz_len, 1e-6), horiz_len > 1e-6);
    let sh_y_base = scene.sh_irradiance[0].xyz * 0.2820948
        - scene.sh_irradiance[6].xyz * 0.31539157
        - scene.sh_irradiance[8].xyz * 0.54627424;
    let sh_y_lin = scene.sh_irradiance[1].xyz * 0.48860252;
    let zenith_sh = max(sh_y_base + sh_y_lin, vec3<f32>(0.0));
    let ground_sh = max(sh_y_base - sh_y_lin, vec3<f32>(0.0));
    let hx = horiz_dir.x;
    let hz = horiz_dir.z;
    let horizon_sh = max(
        scene.sh_irradiance[0].xyz * 0.2820948
            + scene.sh_irradiance[2].xyz * (0.48860252 * hz)
            + scene.sh_irradiance[3].xyz * (0.48860252 * hx)
            + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * hz * hz - 1.0))
            + scene.sh_irradiance[7].xyz * (1.0925485 * hx * hz)
            + scene.sh_irradiance[8].xyz * (0.54627424 * hx * hx),
        vec3<f32>(0.0),
    );
    let hemi_ambient = eval_sh_irradiance(dir) * (0.62 / 3.14159265);

    let r = clamp(roughness, 0.04, 1.0);
    let blur = r * r;
    let crisp = 1.0 - smoothstep(0.04, 0.45, r);
    let rough_mix = smoothstep(0.42, 0.88, r);

    let zenith = zenith_sh * mix(0.28, 0.44, crisp);
    let horizon = horizon_sh * mix(0.32, 0.52, crisp);
    let ground = ground_sh * mix(0.28, 0.16, crisp);

    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.38, 1.15, blur)));
    let down_col = mix(horizon * mix(0.22, 0.45, blur), ground, pow(clamp(-y, 0.0, 1.0), 0.32));
    let band_edge = mix(0.018, 0.42, blur);
    let blend = smoothstep(-band_edge, band_edge, y);
    var env = mix(down_col, up_col, blend);

    let horizon_band = exp(-abs(y) * mix(16.0, 2.2, blur)) * crisp;
    env = env + horizon * horizon_band * 0.65;

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let disk_pow = mix(420.0, 10.0, pow(r, 0.72));
    let halo_pow = mix(34.0, 3.0, r);
    let sun_disk = pow(sun_dot, disk_pow) * mix(9.5, 0.18, smoothstep(0.04, 0.52, r));
    let sun_halo = pow(sun_dot, halo_pow) * mix(1.35, 0.16, r);
    env = env + scene.sun_color.xyz * (sun_disk + sun_halo) * 0.42;

    return mix(env, hemi_ambient + scene.sun_color.xyz * (sun_halo * 0.22 * (1.0 - rough_mix * 0.65)), rough_mix);
}

fn sample_shadow(light_clip: vec4<f32>, n: vec3<f32>, l: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let horizon_fade = smoothstep(0.03, 0.22, l.y);
    if (horizon_fade <= 0.001) {
        return 1.0;
    }
    let ndl = max(dot(n, l), 0.0);
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z;

    let edge_dist = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
    if (edge_dist >= 1.0 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }
    let border_fade = 1.0 - smoothstep(0.85, 1.0, edge_dist);

    let base_bias = select(0.0018, scene.sun_color.w, scene.sun_color.w > 1e-6);
    let slope = clamp(sqrt(max(1.0 - ndl * ndl, 0.0)) / max(ndl, 0.05), 0.0, 4.0);
    let bias = max(base_bias * (0.5 + slope * 0.75), base_bias * 0.5);
    let ref_depth = clamp(depth - bias, 0.0, 1.0);
    if (scene.sun_dir.w <= 1e-6) {
        let raw_vis = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv, ref_depth);
        return mix(1.0, raw_vis, horizon_fade * border_fade);
    }
    let spread = scene.sun_dir.w * 1.15;
    let raw_vis = (
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-spread, -spread * 0.5), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(spread * 0.5, -spread), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(spread, spread * 0.5), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-spread * 0.5, spread), ref_depth)
    ) * 0.25;
    return mix(1.0, raw_vis, horizon_fade * border_fade);
}

fn sample_local_shadow(
    base_tile: u32,
    kind: u32,
    world_pos: vec3<f32>,
    n: vec3<f32>,
    ndl: f32,
    frag_xy: vec2<f32>,
) -> f32 {
    var tile_idx = min(base_tile, 7u);
    var local_uv = vec2<f32>(0.5, 0.5);
    var depth = 0.0;
    if (kind == 1u) {
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.55 * (1.0 - ndl));
        let clip = local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos + n * n_off, 1.0);
        if (clip.w <= 1e-4) {
            return 1.0;
        }
        let ndc = clip.xyz / clip.w;
        local_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        depth = ndc.z;
        if (local_uv.x <= 0.0 || local_uv.x >= 1.0 || local_uv.y <= 0.0 || local_uv.y >= 1.0 || depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    } else {
        let raw_rel = (local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos, 1.0)).xyz;
        let hemi = select(-1.0, 1.0, raw_rel.z >= 0.0);
        tile_idx = select(min(base_tile + 1u, 7u), tile_idx, raw_rel.z >= 0.0);
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.60 * (1.0 - ndl));
        let rel = raw_rel + n * n_off;
        let dist = length(rel);
        let dir = rel / max(dist, 1e-5);
        let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / max(dir.z * hemi + 1.0, 1e-4);
        local_uv = clamp(vec2<f32>(p_xy.x * 0.5 + 0.5, 0.5 - p_xy.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        depth = (dist - params.z) / max(params.w - params.z, 1e-4);
        if (depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    }
    let uv_rect = local_shadows.tile_uv_rect[tile_idx];
    let params = local_shadows.tile_params[tile_idx];
    let inv_atlas = max(params.y, 1.0 / 2048.0);
    let half_texel = inv_atlas * 0.5;
    let uv_min = uv_rect.xy + vec2<f32>(half_texel);
    let uv_max = uv_rect.xy + uv_rect.zw - vec2<f32>(half_texel);
    let atlas_uv = clamp(uv_rect.xy + local_uv * uv_rect.zw, uv_min, uv_max);
    let bias = max(params.x, 0.0012) * (1.0 + 2.2 * (1.0 - ndl));
    let ref_depth = clamp(depth - bias, 0.0, 1.0);
    if (scene.sun_dir.w <= 1e-6) {
        return textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, atlas_uv, ref_depth);
    }
    let spread = inv_atlas * 1.05;
    let vis = (
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(-spread, -spread * 0.5), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(spread * 0.5, -spread), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(spread, spread * 0.5), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(-spread * 0.5, spread), uv_min, uv_max), ref_depth)
    ) * 0.25;
    return vis;
}

fn sample_local_shadow_fast(
    base_tile: u32,
    kind: u32,
    world_pos: vec3<f32>,
    n: vec3<f32>,
    ndl: f32,
) -> f32 {
    var tile_idx = min(base_tile, 7u);
    var local_uv = vec2<f32>(0.5, 0.5);
    var depth = 0.0;
    if (kind == 1u) {
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.55 * (1.0 - ndl));
        let clip = local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos + n * n_off, 1.0);
        if (clip.w <= 1e-4) {
            return 1.0;
        }
        let ndc = clip.xyz / clip.w;
        local_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        depth = ndc.z;
        if (local_uv.x <= 0.0 || local_uv.x >= 1.0 || local_uv.y <= 0.0 || local_uv.y >= 1.0 || depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    } else {
        let raw_rel = (local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos, 1.0)).xyz;
        let hemi = select(-1.0, 1.0, raw_rel.z >= 0.0);
        tile_idx = select(min(base_tile + 1u, 7u), tile_idx, raw_rel.z >= 0.0);
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.60 * (1.0 - ndl));
        let rel = raw_rel + n * n_off;
        let dist = length(rel);
        let dir = rel / max(dist, 1e-5);
        let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / max(dir.z * hemi + 1.0, 1e-4);
        local_uv = clamp(vec2<f32>(p_xy.x * 0.5 + 0.5, 0.5 - p_xy.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        depth = (dist - params.z) / max(params.w - params.z, 1e-4);
        if (depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    }
    let uv_rect = local_shadows.tile_uv_rect[tile_idx];
    let params = local_shadows.tile_params[tile_idx];
    let half_texel = max(params.y, 1.0 / 2048.0) * 0.5;
    let uv_min = uv_rect.xy + vec2<f32>(half_texel);
    let uv_max = uv_rect.xy + uv_rect.zw - vec2<f32>(half_texel);
    let atlas_uv = clamp(uv_rect.xy + local_uv * uv_rect.zw, uv_min, uv_max);
    let bias = max(params.x, 0.0012) * (1.0 + 2.2 * (1.0 - ndl));
    return textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, atlas_uv, clamp(depth - bias, 0.0, 1.0));
}

@fragment
fn fs_pbr(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let n_geom = select(-normalize(in.normal), normalize(in.normal), front_facing);
    let flag_bits = u32(max(in.flags, 0.0) + 0.5);
    let receive_shadows = (flag_bits & 1u) != 0u;
    let has_uv = (flag_bits & 2u) != 0u;
    let base_uv = select(compute_surface_uv(in.world_pos, n_geom), in.uv, has_uv);
    let mat_uv = base_uv * material.uv_transform.xy + material.uv_transform.zw;
    let lod_bias_offset = clamp(material.channel_params.z, -16.0, 15.99);

    var n = n_geom;
    if (material.tex_flags.z > 0.5) {
        let normal_scale = clamp(material.pbr_params.x, 0.0, 4.0);
        let raw_n = textureSampleBias(normal_tex, mat_sampler, mat_uv, lod_bias_offset).xy * 2.0 - vec2<f32>(1.0);
        let scaled_xy = raw_n * normal_scale;
        let xy_len_sq = dot(scaled_xy, scaled_xy);
        let clamped_xy = select(scaled_xy, scaled_xy * inverseSqrt(xy_len_sq) * 0.995, xy_len_sq > 0.99);
        let map_z = sqrt(max(1.0 - dot(clamped_xy, clamped_xy), 1e-4));
        let map_n = vec3<f32>(clamped_xy, map_z);
        n = perturb_normal(n_geom, in.world_pos, mat_uv, map_n);
    }

    var albedo = in.base_color * material.albedo_tint.rgb;
    if (material.pbr_params.w > 0.5) {
        albedo = albedo * in.vertex_color;
    }
    var albedo_alpha = material.albedo_tint.a * material.alpha_params.x;
    if (material.tex_flags.x > 0.5) {
        let albedo_sample = textureSampleBias(albedo_tex, mat_sampler, mat_uv, lod_bias_offset);
        albedo = albedo * albedo_sample.rgb;
        albedo_alpha = albedo_alpha * albedo_sample.a;
    }

    let alpha_mode = material.alpha_params.y;
    if (alpha_mode > 0.5 && alpha_mode < 1.5) {
        if (albedo_alpha < material.alpha_params.z) {
            discard;
        }
    }
    let out_alpha = select(1.0, clamp(albedo_alpha, 0.0, 1.0), alpha_mode > 1.5);

    var emissive_sample = vec3<f32>(1.0);
    if (material.tex_flags.y > 0.5) {
        emissive_sample = textureSampleBias(emission_tex, mat_sampler, mat_uv, lod_bias_offset).rgb;
    }

    var rough = clamp(in.roughness, 0.045, 1.0);
    var metal = clamp(in.metallic, 0.0, 1.0);
    var mat_ao = 1.0;
    let ao_strength = clamp(material.ao_params.y, 0.0, 1.0);
    let metal_ch = u32(clamp(material.channel_params.x, 0.0, 3.0) + 0.5);
    let rough_ch = u32(clamp(material.channel_params.y, 0.0, 3.0) + 0.5);
    let has_metal_tex = material.ao_params.z > 0.5;
    let has_rough_tex = material.ao_params.w > 0.5;
    if (material.tex_flags.w > 0.5) {
        let orm = textureSampleBias(orm_tex, mat_sampler, mat_uv, lod_bias_offset);
        if (material.alpha_params.w > 0.5 && material.ao_params.x <= 0.5) {
            mat_ao = mix(1.0, orm.r, ao_strength);
        }
        if (!has_rough_tex) {
            rough = clamp(rough * sample_channel(orm, rough_ch), 0.045, 1.0);
        }
        if (!has_metal_tex) {
            metal = clamp(metal * sample_channel(orm, metal_ch), 0.0, 1.0);
        }
    }
    if (has_rough_tex) {
        let r_sample = textureSampleBias(roughness_tex, mat_sampler, mat_uv, lod_bias_offset);
        rough = clamp(rough * sample_channel(r_sample, rough_ch), 0.045, 1.0);
    }
    if (has_metal_tex) {
        let m_sample = textureSampleBias(metallic_tex, mat_sampler, mat_uv, lod_bias_offset);
        metal = clamp(metal * sample_channel(m_sample, metal_ch), 0.0, 1.0);
    }
    if (material.ao_params.x > 0.5) {
        let ao_sample = textureSampleBias(ao_tex, mat_sampler, mat_uv, lod_bias_offset).r;
        mat_ao = mix(1.0, ao_sample, ao_strength);
    }

    let mat_emit_strength = max(material.emission_color_strength.w, 0.0);
    var emission = vec3<f32>(0.0);
    if (mat_emit_strength > 0.0) {
        let raw_emit_rgb = max(material.emission_color_strength.rgb, vec3<f32>(0.0));
        let emit_peak = max(raw_emit_rgb.r, max(raw_emit_rgb.g, raw_emit_rgb.b));
        let fallback_rgb = select(albedo, vec3<f32>(1.0), material.tex_flags.y > 0.5);
        let emit_rgb = select(raw_emit_rgb, fallback_rgb, emit_peak <= 1e-4);
        emission = emit_rgb * mat_emit_strength * emissive_sample;
    } else if (material.tex_flags.y > 0.5) {
        emission = max(in.emissive, vec3<f32>(0.0)) * emissive_sample;
    } else {
        emission = max(in.emissive, vec3<f32>(0.0));
    }

    let shading_mode = scene.post_params_d.z;
    let mat_unshaded = material.pbr_params.z > 0.5;
    if (shading_mode > 1.5 || mat_unshaded) {
        return vec4<f32>(max(albedo + emission, vec3<f32>(0.0)), out_alpha);
    }

    let to_cam = scene.camera_pos.xyz - in.world_pos;
    let cam_dist = length(to_cam);
    let v = to_cam / max(cam_dist, 1e-4);
    let l = normalize(scene.sun_dir.xyz);

    let a = rough * rough;
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_l = max(dot(n, l), 0.0);

    let dielectric_f0 = vec3<f32>(0.08 * clamp(material.pbr_params.y, 0.0, 1.0));
    let f0 = mix(dielectric_f0, albedo, metal);
    let dfg_uv = vec2<f32>(clamp(n_dot_v, 0.0, 1.0), clamp(rough, 0.0, 1.0));
    let dfg = textureSample(dfg_lut_tex, dfg_lut_sampler, dfg_uv).rg;
    let energy_comp = vec3<f32>(1.0) + f0 * (1.0 / max(dfg.x + dfg.y, 1e-4) - 1.0);

    let diff_base = albedo * ((1.0 - metal) * 0.31830989);
    var direct = vec3<f32>(0.0);
    var sun_shadow = 1.0;
    if (max(scene.sun_color.x, max(scene.sun_color.y, scene.sun_color.z)) > 1e-4) {
        if (n_dot_l > 0.0) {
            let h = normalize(v + l);
            let n_dot_h = max(dot(n, h), 0.0);
            let v_dot_h = max(dot(v, h), 0.0);
            let d = d_ggx(n_dot_h, a);
            let vis = v_smith_ggx_correlated(n_dot_v, n_dot_l, a);
            let f = f_schlick(v_dot_h, f0);
            let spec_direct = (d * vis) * f * energy_comp;
            let diff_direct = (vec3<f32>(1.0) - f) * diff_base;
            if (receive_shadows) {
                sun_shadow = sample_shadow(in.light_clip, n_geom, l, in.clip_pos.xy);
            }
            let sun_radiance = scene.sun_color.xyz * 4.2;
            direct = (diff_direct + spec_direct) * (sun_radiance * (n_dot_l * sun_shadow));
        } else if (receive_shadows) {
            sun_shadow = 0.0;
        }
    }

    let full_count = min(scene.point_light_count.x, 64u);
    let total_count = min(scene.point_light_count.y, 64u);
    if (total_count > 0u) {
        let tile_x = min(u32(max(in.clip_pos.x * scene.screen_size.z, 0.0) * 16.0), 15u);
        let tile_y = min(u32(max(in.clip_pos.y * scene.screen_size.w, 0.0) * 9.0), 8u);
        let tile_id = tile_y * 16u + tile_x;
        let packed_mask = scene.light_tile_masks[tile_id >> 1u];
        let tile_lo = select(packed_mask.x, packed_mask.z, (tile_id & 1u) != 0u);
        let tile_hi = select(packed_mask.y, packed_mask.w, (tile_id & 1u) != 0u);

        let full_lo = select(0xffffffffu, (1u << min(full_count, 31u)) - 1u, full_count < 32u);
        let full_hi_shift = min(select(0u, full_count - 32u, full_count > 32u), 31u);
        let full_hi = select(0u, select(0xffffffffu, (1u << full_hi_shift) - 1u, full_count < 64u), full_count > 32u);
        let tot_lo = select(0xffffffffu, (1u << min(total_count, 31u)) - 1u, total_count < 32u);
        let tot_hi_shift = min(select(0u, total_count - 32u, total_count > 32u), 31u);
        let tot_hi = select(0u, select(0xffffffffu, (1u << tot_hi_shift) - 1u, total_count < 64u), total_count > 32u);

        for (var word_idx: u32 = 0u; word_idx < 2u; word_idx = word_idx + 1u) {
            var bits = select(tile_lo & full_lo, tile_hi & full_hi, word_idx != 0u);
            let base_idx = word_idx * 32u;
            while (bits != 0u) {
                let bit = countTrailingZeros(bits);
                bits = bits & (bits - 1u);
                let li = base_idx + bit;
                let pos_inv_r2 = scene.point_lights_pos_range[li];
                let to_light = pos_inv_r2.xyz - in.world_pos;
                let dist_sq = dot(to_light, to_light);
                let r2 = dist_sq * pos_inv_r2.w;
                let n_dot_to = dot(n, to_light);
                if (r2 >= 1.0 || dist_sq <= 1e-8 || n_dot_to <= 0.0) {
                    continue;
                }
                let inv_dist = inverseSqrt(dist_sq);
                let pl = to_light * inv_dist;
                let pn_dot_l = n_dot_to * inv_dist;
                let col_flags = scene.point_lights_color_int[li];
                let flags = bitcast<u32>(col_flags.w);
                let kind = flags & 3u;
                let shadow_slot = (flags >> 2u) & 15u;
                let dir_scale = scene.point_lights_dir_cos_outer[li];
                var spot_atten = 1.0;
                if (kind == 1u && dir_scale.w > 0.0) {
                    let cos_theta = dot(-pl, dir_scale.xyz);
                    let spot_t = clamp(cos_theta * dir_scale.w + scene.point_lights_spot_params[li].x, 0.0, 1.0);
                    if (spot_t <= 0.0) {
                        continue;
                    }
                    spot_atten = spot_t * spot_t * (3.0 - 2.0 * spot_t);
                }
                let window = max(1.0 - r2 * r2, 0.0);
                let atten = ((window * window) / (dist_sq + 1.0)) * spot_atten;
                var l_shadow = 1.0;
                if (receive_shadows && shadow_slot > 0u) {
                    l_shadow = sample_local_shadow(shadow_slot - 1u, kind, in.world_pos, n_geom, pn_dot_l, in.clip_pos.xy);
                }
                if (l_shadow <= 1e-4) {
                    continue;
                }
                let ph = normalize(v + pl);
                let pn_dot_h = max(dot(n, ph), 0.0);
                let pv_dot_h = max(dot(v, ph), 0.0);
                let pd = d_ggx(pn_dot_h, a);
                let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
                let pf = f_schlick(pv_dot_h, f0);
                let pspec = (pd * pvis) * pf * energy_comp;
                let pdiff = (vec3<f32>(1.0) - pf) * diff_base;
                direct = direct + (pdiff + pspec) * (col_flags.xyz * (atten * pn_dot_l * l_shadow));
            }
        }

        let lite_lo = tile_lo & (tot_lo & (~full_lo));
        let lite_hi = tile_hi & (tot_hi & (~full_hi));
        if ((lite_lo | lite_hi) != 0u) {
            let gloss = clamp(1.0 - rough, 0.0, 1.0);
            let lite_spec_gain = f0 * (0.25 + 0.75 * gloss);
            for (var word_idx: u32 = 0u; word_idx < 2u; word_idx = word_idx + 1u) {
                var bits = select(lite_lo, lite_hi, word_idx != 0u);
                let base_idx = word_idx * 32u;
                while (bits != 0u) {
                    let bit = countTrailingZeros(bits);
                    bits = bits & (bits - 1u);
                    let li = base_idx + bit;
                    let pos_inv_r2 = scene.point_lights_pos_range[li];
                    let to_light = pos_inv_r2.xyz - in.world_pos;
                    let dist_sq = dot(to_light, to_light);
                    let r2 = dist_sq * pos_inv_r2.w;
                    let n_dot_to = dot(n, to_light);
                    if (r2 >= 1.0 || n_dot_to <= 0.0) {
                        continue;
                    }
                    let inv_dist = inverseSqrt(max(dist_sq, 1e-8));
                    let pl = to_light * inv_dist;
                    let pn_dot_l = n_dot_to * inv_dist;
                    let col_flags = scene.point_lights_color_int[li];
                    let flags = bitcast<u32>(col_flags.w);
                    let kind = flags & 3u;
                    let shadow_slot = (flags >> 2u) & 15u;
                    var spot_atten = 1.0;
                    if (kind == 1u) {
                        let dir_scale = scene.point_lights_dir_cos_outer[li];
                        if (dir_scale.w > 0.0) {
                            let cos_theta = dot(-pl, dir_scale.xyz);
                            let spot_t = clamp(cos_theta * dir_scale.w + scene.point_lights_spot_params[li].x, 0.0, 1.0);
                            if (spot_t <= 0.0) {
                                continue;
                            }
                            spot_atten = spot_t * spot_t;
                        }
                    }
                    let w = 1.0 - r2;
                    let atten = ((w * w) / (dist_sq + 1.0)) * spot_atten;
                    var l_shadow = 1.0;
                    if (receive_shadows && shadow_slot > 0u) {
                        l_shadow = sample_local_shadow_fast(shadow_slot - 1u, kind, in.world_pos, n_geom, pn_dot_l);
                    }
                    let ph = normalize(v + pl);
                    let nh = max(dot(n, ph), 0.0);
                    let nh2 = nh * nh;
                    let nh4 = nh2 * nh2;
                    let lite_spec = mix(nh4, nh4 * nh4, gloss) * lite_spec_gain;
                    direct = direct + (diff_base + lite_spec) * (col_flags.xyz * (atten * pn_dot_l * l_shadow));
                }
            }
        }
    }

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough, l);
    let f_env = clamp(f0 * dfg.x + vec3<f32>(dfg.y), vec3<f32>(0.0), vec3<f32>(1.0));
    let spec_rough_atten = mix(1.0, 0.45, rough * rough);
    let spec_cavity = mix(0.55, 1.0, sun_shadow);
    var spec_ibl = prefiltered * f_env * energy_comp * (spec_rough_atten * spec_cavity);

    var irradiance = eval_sh_irradiance(n) * 0.62;
    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ibl = (diff_ibl + spec_ibl) * mat_ao;
    var color = (direct + ibl) * 0.95 + emission;
    if (scene.fog_color_density.w > 0.00001) {
        let fog_t = clamp(1.0 - exp(-cam_dist * scene.fog_color_density.w), 0.0, 1.0);
        color = mix(color, scene.fog_color_density.xyz, fog_t);
    }
    if (shading_mode > 0.5) {
        if (scene.point_light_count.z != 0u) {
            color = mix(color * 0.35, vec3<f32>(0.35, 0.80, 1.0), 0.85);
        } else {
            let edge_n = length(fwidth(n_geom));
            let edge_p = length(fwidth(in.world_pos)) / max(cam_dist * 0.06, 0.05);
            let wire = clamp(smoothstep(0.18, 0.55, edge_n) + smoothstep(0.45, 1.2, edge_p), 0.0, 1.0);
            color = mix(color * 0.22, vec3<f32>(0.35, 0.80, 1.0), wire);
        }
    }

    let safe_color = select(vec3<f32>(0.0), clamp(color, vec3<f32>(0.0), vec3<f32>(64.0)), color == color);
    return vec4<f32>(safe_color, out_alpha);
}
"#;

pub const PBR_TEXTURED_GI_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
    sh_irradiance: array<vec4<f32>, 9>,
    point_lights_pos_range: array<vec4<f32>, 64>,
    point_lights_color_int: array<vec4<f32>, 64>,
    point_lights_dir_cos_outer: array<vec4<f32>, 64>,
    point_lights_spot_params: array<vec4<f32>, 64>,
    point_light_count: vec4<u32>,
    fog_color_density: vec4<f32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    screen_size: vec4<f32>,
    light_tile_masks: array<vec4<u32>, 72>,
};

struct ObjectPushConstants {
    model: mat4x4<f32>,
    base_color_metallic: vec4<f32>,
    emissive_roughness: vec4<f32>,
    obj_flags: vec4<f32>,
};

var<immediate> pc: ObjectPushConstants;

struct MaterialUniform {
    albedo_tint: vec4<f32>,
    emission_color_strength: vec4<f32>,
    tex_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    ao_params: vec4<f32>,
    uv_transform: vec4<f32>,
    pbr_params: vec4<f32>,
    channel_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(1)
var shadow_tex: texture_depth_2d;

@group(0) @binding(2)
var shadow_sampler: sampler_comparison;

@group(0) @binding(3)
var dfg_lut_tex: texture_2d<f32>;

@group(0) @binding(4)
var dfg_lut_sampler: sampler;

struct LocalShadowUniform {
    tile_mat: array<mat4x4<f32>, 8>,
    tile_uv_rect: array<vec4<f32>, 8>,
    tile_params: array<vec4<f32>, 8>,
};

@group(0) @binding(5)
var<uniform> local_shadows: LocalShadowUniform;

@group(0) @binding(6)
var local_shadow_atlas: texture_depth_2d;

struct SdfgiGpuUniform {
    bounds_min: vec4<f32>,
    bounds_max: vec4<f32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    sky_zenith: vec4<f32>,
    sky_horizon: vec4<f32>,
};

@group(0) @binding(7)
var<uniform> sdfgi: SdfgiGpuUniform;

@group(0) @binding(8)
var sdf_tex: texture_3d<f32>;

@group(0) @binding(9)
var radiance_tex: texture_3d<f32>;

@group(0) @binding(10)
var probe_atlas_tex: texture_3d<f32>;

@group(0) @binding(12)
var probe_atlas_prev_tex: texture_3d<f32>;

@group(1) @binding(0)
var<uniform> material: MaterialUniform;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var albedo_tex: texture_2d<f32>;

@group(1) @binding(3)
var emission_tex: texture_2d<f32>;

@group(1) @binding(4)
var normal_tex: texture_2d<f32>;

@group(1) @binding(5)
var orm_tex: texture_2d<f32>;

@group(1) @binding(6)
var ao_tex: texture_2d<f32>;

@group(1) @binding(7)
var metallic_tex: texture_2d<f32>;

@group(1) @binding(8)
var roughness_tex: texture_2d<f32>;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
    @location(6) light_clip: vec4<f32>,
    @location(7) uv: vec2<f32>,
    @location(8) flags: f32,
    @location(9) vertex_color: vec3<f32>,
};

@vertex
fn vs_pbr(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
    @location(5) emissive: vec3<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) flags: f32,
) -> VsOut {
    var out: VsOut;
    let world_pos = (pc.model * vec4<f32>(pos, 1.0)).xyz;
    let c0 = pc.model[0].xyz;
    let c1 = pc.model[1].xyz;
    let c2 = pc.model[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let det = dot(c0, cof0);
    let adj_n = cof0 * normal.x + cof1 * normal.y + cof2 * normal.z;
    let raw_n = select(adj_n, -adj_n, det < 0.0);
    let n_len = length(raw_n);
    let n_vs = select(vec3<f32>(0.0, 1.0, 0.0), raw_n / n_len, n_len > 1e-6);
    let l_vs = normalize(scene.sun_dir.xyz);
    let ndl_vs = max(dot(n_vs, l_vs), 0.0);
    let normal_bias = 0.025 * (1.0 - ndl_vs) + 0.006;
    out.clip_pos = scene.view_proj * vec4<f32>(world_pos, 1.0);
    out.world_pos = world_pos;
    out.normal = n_vs;
    let is_custom_mesh = pc.obj_flags.y > 0.5;
    out.base_color = select(base_color * pc.base_color_metallic.xyz, pc.base_color_metallic.xyz, is_custom_mesh);
    out.vertex_color = select(vec3<f32>(1.0, 1.0, 1.0), base_color, is_custom_mesh);
    out.metallic = select(metallic * pc.base_color_metallic.w, pc.base_color_metallic.w, is_custom_mesh);
    out.roughness = select(roughness * pc.emissive_roughness.w, pc.emissive_roughness.w, is_custom_mesh);
    out.emissive = select(emissive + pc.emissive_roughness.xyz, pc.emissive_roughness.xyz, is_custom_mesh);
    out.light_clip = scene.light_view_proj * vec4<f32>(world_pos + n_vs * normal_bias, 1.0);
    out.uv = uv;
    let raw_flags = u32(max(flags, 0.0) + 0.5);
    let final_flags = select(raw_flags & (~1u), raw_flags, pc.obj_flags.x > 0.5);
    out.flags = f32(final_flags);
    return out;
}

fn sample_channel(c: vec4<f32>, ch: u32) -> f32 {
    let rg = select(c.g, c.r, ch == 0u);
    let ba = select(c.a, c.b, ch == 2u);
    return select(ba, rg, ch < 2u);
}

fn compute_surface_uv(world_pos: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let an = abs(n);
    if (an.y >= an.x && an.y >= an.z) {
        return world_pos.xz;
    }
    if (an.x >= an.z) {
        return world_pos.zy;
    }
    return world_pos.xy;
}

fn perturb_normal(n: vec3<f32>, world_pos: vec3<f32>, uv: vec2<f32>, map_n: vec3<f32>) -> vec3<f32> {
    let raw_dp1 = dpdx(world_pos);
    let raw_dp2 = dpdy(world_pos);
    let raw_duv1 = dpdx(uv);
    let raw_duv2 = dpdy(uv);
    let dp_max = max(length(raw_dp1), length(raw_dp2));
    let duv_max = max(length(raw_duv1), length(raw_duv2));
    let inv_dp = 1.0 / max(dp_max, 1e-12);
    let inv_duv = 1.0 / max(duv_max, 1e-12);
    let dp1 = raw_dp1 * inv_dp;
    let dp2 = raw_dp2 * inv_dp;
    let duv1 = raw_duv1 * inv_duv;
    let duv2 = raw_duv2 * inv_duv;
    let dp2perp = cross(dp2, n);
    let dp1perp = cross(n, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let max_sq = max(dot(t, t), dot(b, b));
    if (max_sq < 1e-10 || dp_max < 1e-12 || duv_max < 1e-12) {
        return n;
    }
    let invmax = inverseSqrt(max_sq);
    let t_norm = t * invmax;
    let b_norm = b * invmax;
    let perturbed = t_norm * map_n.x + b_norm * map_n.y + n * map_n.z;
    let p_len_sq = dot(perturbed, perturbed);
    if (!(p_len_sq > 1e-8) || !(p_len_sq < 1e8)) {
        return n;
    }
    let out_n = perturbed * inverseSqrt(p_len_sq);
    return select(n, out_n, dot(out_n, n) > 0.0);
}

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a_safe = max(a, 0.0036);
    let a2 = a_safe * a_safe;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-5);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let ggx_v = n_dot_l * (n_dot_v * (1.0 - a) + a);
    let ggx_l = n_dot_v * (n_dot_l * (1.0 - a) + a);
    return 0.5 / (ggx_v + ggx_l + 1e-5);
}

fn f_schlick(v_dot_h: f32, f0: vec3<f32>) -> vec3<f32> {
    let x = clamp(1.0 - v_dot_h, 0.0, 1.0);
    let x2 = x * x;
    let f = x2 * x2 * x;
    return f0 + (vec3<f32>(1.0) - f0) * f;
}

fn eval_sh_irradiance(n: vec3<f32>) -> vec3<f32> {
    let x = n.x;
    let y = n.y;
    let z = n.z;
    var result = scene.sh_irradiance[0].xyz * 0.2820948;
    result = result + scene.sh_irradiance[1].xyz * (0.48860252 * y);
    result = result + scene.sh_irradiance[2].xyz * (0.48860252 * z);
    result = result + scene.sh_irradiance[3].xyz * (0.48860252 * x);
    result = result + scene.sh_irradiance[4].xyz * (1.0925485 * x * y);
    result = result + scene.sh_irradiance[5].xyz * (1.0925485 * y * z);
    result = result + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * z * z - 1.0));
    result = result + scene.sh_irradiance[7].xyz * (1.0925485 * x * z);
    result = result + scene.sh_irradiance[8].xyz * (0.54627424 * (x * x - y * y));
    return max(result, vec3<f32>(0.0));
}

fn sample_sky_ibl(dir: vec3<f32>, roughness: f32, sun_dir: vec3<f32>) -> vec3<f32> {
    let y = clamp(dir.y, -1.0, 1.0);
    let horiz_xz = vec3<f32>(dir.x, 0.0, dir.z);
    let horiz_len = length(horiz_xz);
    let horiz_dir = select(vec3<f32>(1.0, 0.0, 0.0), horiz_xz / max(horiz_len, 1e-6), horiz_len > 1e-6);
    let sh_y_base = scene.sh_irradiance[0].xyz * 0.2820948
        - scene.sh_irradiance[6].xyz * 0.31539157
        - scene.sh_irradiance[8].xyz * 0.54627424;
    let sh_y_lin = scene.sh_irradiance[1].xyz * 0.48860252;
    let zenith_sh = max(sh_y_base + sh_y_lin, vec3<f32>(0.0));
    let ground_sh = max(sh_y_base - sh_y_lin, vec3<f32>(0.0));
    let hx = horiz_dir.x;
    let hz = horiz_dir.z;
    let horizon_sh = max(
        scene.sh_irradiance[0].xyz * 0.2820948
            + scene.sh_irradiance[2].xyz * (0.48860252 * hz)
            + scene.sh_irradiance[3].xyz * (0.48860252 * hx)
            + scene.sh_irradiance[6].xyz * (0.31539157 * (3.0 * hz * hz - 1.0))
            + scene.sh_irradiance[7].xyz * (1.0925485 * hx * hz)
            + scene.sh_irradiance[8].xyz * (0.54627424 * hx * hx),
        vec3<f32>(0.0),
    );
    let hemi_ambient = eval_sh_irradiance(dir) * (0.62 / 3.14159265);

    let r = clamp(roughness, 0.04, 1.0);
    let blur = r * r;
    let crisp = 1.0 - smoothstep(0.04, 0.45, r);
    let rough_mix = smoothstep(0.42, 0.88, r);

    let zenith = zenith_sh * mix(0.28, 0.44, crisp);
    let horizon = horizon_sh * mix(0.32, 0.52, crisp);
    let ground = ground_sh * mix(0.28, 0.16, crisp);

    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.38, 1.15, blur)));
    let down_col = mix(horizon * mix(0.22, 0.45, blur), ground, pow(clamp(-y, 0.0, 1.0), 0.32));
    let band_edge = mix(0.018, 0.42, blur);
    let blend = smoothstep(-band_edge, band_edge, y);
    var env = mix(down_col, up_col, blend);

    let horizon_band = exp(-abs(y) * mix(16.0, 2.2, blur)) * crisp;
    env = env + horizon * horizon_band * 0.65;

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let disk_pow = mix(420.0, 10.0, pow(r, 0.72));
    let halo_pow = mix(34.0, 3.0, r);
    let sun_disk = pow(sun_dot, disk_pow) * mix(9.5, 0.18, smoothstep(0.04, 0.52, r));
    let sun_halo = pow(sun_dot, halo_pow) * mix(1.35, 0.16, r);
    env = env + scene.sun_color.xyz * (sun_disk + sun_halo) * 0.42;

    return mix(env, hemi_ambient + scene.sun_color.xyz * (sun_halo * 0.22 * (1.0 - rough_mix * 0.65)), rough_mix);
}

fn sample_shadow(light_clip: vec4<f32>, n: vec3<f32>, l: vec3<f32>, frag_xy: vec2<f32>) -> f32 {
    let horizon_fade = smoothstep(0.03, 0.22, l.y);
    if (horizon_fade <= 0.001) {
        return 1.0;
    }
    let ndl = max(dot(n, l), 0.0);
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z;

    let edge_dist = max(abs(uv.x * 2.0 - 1.0), abs(uv.y * 2.0 - 1.0));
    if (edge_dist >= 1.0 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }
    let border_fade = 1.0 - smoothstep(0.85, 1.0, edge_dist);

    let base_bias = select(0.0018, scene.sun_color.w, scene.sun_color.w > 1e-6);
    let slope = clamp(sqrt(max(1.0 - ndl * ndl, 0.0)) / max(ndl, 0.05), 0.0, 4.0);
    let bias = max(base_bias * (0.5 + slope * 0.75), base_bias * 0.5);
    let ref_depth = clamp(depth - bias, 0.0, 1.0);
    if (scene.sun_dir.w <= 1e-6) {
        let raw_vis = textureSampleCompareLevel(shadow_tex, shadow_sampler, uv, ref_depth);
        return mix(1.0, raw_vis, horizon_fade * border_fade);
    }
    let spread = scene.sun_dir.w * 1.15;
    let raw_vis = (
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-spread, -spread * 0.5), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(spread * 0.5, -spread), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(spread, spread * 0.5), ref_depth) +
        textureSampleCompareLevel(shadow_tex, shadow_sampler, uv + vec2<f32>(-spread * 0.5, spread), ref_depth)
    ) * 0.25;
    return mix(1.0, raw_vis, horizon_fade * border_fade);
}

fn sample_local_shadow(
    base_tile: u32,
    kind: u32,
    world_pos: vec3<f32>,
    n: vec3<f32>,
    ndl: f32,
    frag_xy: vec2<f32>,
) -> f32 {
    var tile_idx = min(base_tile, 7u);
    var local_uv = vec2<f32>(0.5, 0.5);
    var depth = 0.0;
    if (kind == 1u) {
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.55 * (1.0 - ndl));
        let clip = local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos + n * n_off, 1.0);
        if (clip.w <= 1e-4) {
            return 1.0;
        }
        let ndc = clip.xyz / clip.w;
        local_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        depth = ndc.z;
        if (local_uv.x <= 0.0 || local_uv.x >= 1.0 || local_uv.y <= 0.0 || local_uv.y >= 1.0 || depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    } else {
        let raw_rel = (local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos, 1.0)).xyz;
        let hemi = select(-1.0, 1.0, raw_rel.z >= 0.0);
        tile_idx = select(min(base_tile + 1u, 7u), tile_idx, raw_rel.z >= 0.0);
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.60 * (1.0 - ndl));
        let rel = raw_rel + n * n_off;
        let dist = length(rel);
        let dir = rel / max(dist, 1e-5);
        let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / max(dir.z * hemi + 1.0, 1e-4);
        local_uv = clamp(vec2<f32>(p_xy.x * 0.5 + 0.5, 0.5 - p_xy.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        depth = (dist - params.z) / max(params.w - params.z, 1e-4);
        if (depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    }
    let uv_rect = local_shadows.tile_uv_rect[tile_idx];
    let params = local_shadows.tile_params[tile_idx];
    let inv_atlas = max(params.y, 1.0 / 2048.0);
    let half_texel = inv_atlas * 0.5;
    let uv_min = uv_rect.xy + vec2<f32>(half_texel);
    let uv_max = uv_rect.xy + uv_rect.zw - vec2<f32>(half_texel);
    let atlas_uv = clamp(uv_rect.xy + local_uv * uv_rect.zw, uv_min, uv_max);
    let bias = max(params.x, 0.0012) * (1.0 + 2.2 * (1.0 - ndl));
    let ref_depth = clamp(depth - bias, 0.0, 1.0);
    if (scene.sun_dir.w <= 1e-6) {
        return textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, atlas_uv, ref_depth);
    }
    let spread = inv_atlas * 1.05;
    let vis = (
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(-spread, -spread * 0.5), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(spread * 0.5, -spread), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(spread, spread * 0.5), uv_min, uv_max), ref_depth) +
        textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, clamp(atlas_uv + vec2<f32>(-spread * 0.5, spread), uv_min, uv_max), ref_depth)
    ) * 0.25;
    return vis;
}

fn sample_local_shadow_fast(
    base_tile: u32,
    kind: u32,
    world_pos: vec3<f32>,
    n: vec3<f32>,
    ndl: f32,
) -> f32 {
    var tile_idx = min(base_tile, 7u);
    var local_uv = vec2<f32>(0.5, 0.5);
    var depth = 0.0;
    if (kind == 1u) {
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.55 * (1.0 - ndl));
        let clip = local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos + n * n_off, 1.0);
        if (clip.w <= 1e-4) {
            return 1.0;
        }
        let ndc = clip.xyz / clip.w;
        local_uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        depth = ndc.z;
        if (local_uv.x <= 0.0 || local_uv.x >= 1.0 || local_uv.y <= 0.0 || local_uv.y >= 1.0 || depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    } else {
        let raw_rel = (local_shadows.tile_mat[tile_idx] * vec4<f32>(world_pos, 1.0)).xyz;
        let hemi = select(-1.0, 1.0, raw_rel.z >= 0.0);
        tile_idx = select(min(base_tile + 1u, 7u), tile_idx, raw_rel.z >= 0.0);
        let params = local_shadows.tile_params[tile_idx];
        let inv_a = max(params.y, 1.0 / 2048.0);
        let n_off = max(params.x * 4.0, (params.w - params.z) * inv_a * 0.60 * (1.0 - ndl));
        let rel = raw_rel + n * n_off;
        let dist = length(rel);
        let dir = rel / max(dist, 1e-5);
        let p_xy = vec2<f32>(-dir.x * hemi, dir.y) / max(dir.z * hemi + 1.0, 1e-4);
        local_uv = clamp(vec2<f32>(p_xy.x * 0.5 + 0.5, 0.5 - p_xy.y * 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        depth = (dist - params.z) / max(params.w - params.z, 1e-4);
        if (depth <= 0.0 || depth >= 1.0) {
            return 1.0;
        }
    }
    let uv_rect = local_shadows.tile_uv_rect[tile_idx];
    let params = local_shadows.tile_params[tile_idx];
    let half_texel = max(params.y, 1.0 / 2048.0) * 0.5;
    let uv_min = uv_rect.xy + vec2<f32>(half_texel);
    let uv_max = uv_rect.xy + uv_rect.zw - vec2<f32>(half_texel);
    let atlas_uv = clamp(uv_rect.xy + local_uv * uv_rect.zw, uv_min, uv_max);
    let bias = max(params.x, 0.0012) * (1.0 + 2.2 * (1.0 - ndl));
    return textureSampleCompareLevel(local_shadow_atlas, shadow_sampler, atlas_uv, clamp(depth - bias, 0.0, 1.0));
}

fn sdfgi_world_to_uvw(world_pos: vec3<f32>) -> vec3<f32> {
    let extent = max(sdfgi.bounds_max.xyz - sdfgi.bounds_min.xyz, vec3<f32>(0.0001));
    return clamp((world_pos - sdfgi.bounds_min.xyz) / extent, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn sdfgi_volume_weight(world_pos: vec3<f32>) -> f32 {
    let extent = max(sdfgi.bounds_max.xyz - sdfgi.bounds_min.xyz, vec3<f32>(0.0001));
    let raw_uvw = (world_pos - sdfgi.bounds_min.xyz) / extent;
    let dist_to_edge = min(
        min(min(raw_uvw.x, 1.0 - raw_uvw.x), min(raw_uvw.y, 1.0 - raw_uvw.y)),
        min(raw_uvw.z, 1.0 - raw_uvw.z)
    );
    return smoothstep(0.0, 0.12, dist_to_edge);
}

fn sdfgi_sample_distance(world_pos: vec3<f32>) -> f32 {
    let uvw = sdfgi_world_to_uvw(world_pos);
    let snorm_d = textureSampleLevel(sdf_tex, dfg_lut_sampler, uvw, 0.0).r;
    return snorm_d * sdfgi.bounds_min.w;
}

fn sdfgi_sample_radiance(world_pos: vec3<f32>) -> vec3<f32> {
    let uvw = sdfgi_world_to_uvw(world_pos);
    let raw = textureSampleLevel(radiance_tex, dfg_lut_sampler, uvw, 0.0);
    let scale = raw.a * raw.a * 16.0;
    return raw.rgb * scale;
}

struct SdfgiEval {
    diffuse: vec3<f32>,
    specular: vec3<f32>,
    validity: f32,
};

fn sdfgi_sample_probe_band_coord(coord: vec3<f32>, do_blend: bool, blend_t: f32) -> vec4<f32> {
    let curr = textureSampleLevel(probe_atlas_tex, dfg_lut_sampler, coord, 0.0);
    if (do_blend) {
        let prev = textureSampleLevel(probe_atlas_prev_tex, dfg_lut_sampler, coord, 0.0);
        return mix(prev, curr, blend_t);
    }
    return curr;
}

fn eval_sh_l1_geomerics(
    c0: vec3<f32>,
    cx: vec3<f32>,
    cy: vec3<f32>,
    cz: vec3<f32>,
    n: vec3<f32>,
) -> vec3<f32> {
    let r0 = max(c0 * 0.8862269, vec3<f32>(0.0));
    let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
    let lum_r0 = dot(r0, luma_w);
    if (lum_r0 <= 1e-5) {
        return vec3<f32>(0.0);
    }
    let rx = cx * 1.0233267;
    let ry = cy * 1.0233267;
    let rz = cz * 1.0233267;
    let l1_dir = vec3<f32>(dot(rx, luma_w), dot(ry, luma_w), dot(rz, luma_w));
    let r1_len = length(l1_dir);
    let dir_n = l1_dir / max(r1_len, 1e-5);
    let q = clamp(0.5 * (1.0 + dot(dir_n, n)), 1e-4, 1.0);
    let ratio = clamp(r1_len / (2.0 * lum_r0), 0.0, 1.0);
    let p = 1.0 + 2.0 * ratio;
    let a = (1.0 - ratio) / (1.0 + ratio);
    let factor = a + (1.0 - a) * (p + 1.0) * pow(q, p);
    return max(r0 * factor, vec3<f32>(0.0));
}

fn sdfgi_sample_ao(world_pos: vec3<f32>, normal: vec3<f32>) -> f32 {
    let ao_str = clamp(sdfgi.params0.z, 0.0, 1.5);
    if (ao_str <= 0.001) {
        return 1.0;
    }
    let min_v = max(sdfgi.bounds_max.w, 0.06);
    var occlusion: f32 = 0.0;
    if (ao_str > 0.68) {
        let t0 = min_v * 0.45;
        let t1 = min_v * 0.95;
        let t2 = min_v * 1.65;
        let t3 = min_v * 2.55;
        let g0 = clamp((t0 - sdfgi_sample_distance(world_pos + normal * t0)) / t0, 0.0, 1.0);
        let g1 = clamp((t1 - sdfgi_sample_distance(world_pos + normal * t1)) / t1, 0.0, 1.0);
        let g2 = clamp((t2 - sdfgi_sample_distance(world_pos + normal * t2)) / t2, 0.0, 1.0);
        let g3 = clamp((t3 - sdfgi_sample_distance(world_pos + normal * t3)) / t3, 0.0, 1.0);
        occlusion = 0.44 * g0 * g0 + 0.28 * g1 * g1 + 0.17 * g2 * g2 + 0.11 * g3 * g3;
    } else {
        let t0 = min_v * 0.50;
        let g0 = clamp((t0 - sdfgi_sample_distance(world_pos + normal * t0)) / t0, 0.0, 1.0);
        occlusion = g0 * g0;
        if (ao_str > 0.35) {
            let t1 = min_v * 1.35;
            let g1 = clamp((t1 - sdfgi_sample_distance(world_pos + normal * t1)) / t1, 0.0, 1.0);
            if (ao_str > 0.63) {
                let t2 = min_v * 2.20;
                let g2 = clamp((t2 - sdfgi_sample_distance(world_pos + normal * t2)) / t2, 0.0, 1.0);
                occlusion = 0.46 * occlusion + 0.34 * g1 * g1 + 0.20 * g2 * g2;
            } else {
                occlusion = 0.58 * occlusion + 0.42 * g1 * g1;
            }
        }
    }
    return clamp(1.0 - occlusion * ao_str * 0.88, 0.28, 1.0);
}

fn sdfgi_trace_glossy(
    world_pos: vec3<f32>,
    n_geom: vec3<f32>,
    refl: vec3<f32>,
    roughness: f32,
    sky_vis: f32,
) -> vec3<f32> {
    let max_steps = clamp(i32(sdfgi.params1.z + 0.5), 0, 12);
    if (max_steps <= 0) {
        return vec3<f32>(0.0);
    }
    let rough = clamp(roughness, 0.04, 1.0);
    let cone_tan = max(rough * rough * 1.15, 0.03);
    let min_voxel = max(sdfgi.bounds_max.w, 0.08);
    let origin = world_pos + n_geom * (min_voxel * 0.45);
    var t: f32 = min_voxel * 0.65;
    var accum_rad: vec3<f32> = vec3<f32>(0.0);
    var accum_a: f32 = 0.0;
    let max_dist = max(sdfgi.sky_zenith.w, 1.0);
    for (var s: i32 = 0; s < 12; s = s + 1) {
        if (s >= max_steps || t > max_dist || accum_a > 0.96) {
            break;
        }
        let p = origin + refl * t;
        let p_uvw = sdfgi_world_to_uvw(p);
        if (any(p_uvw < vec3<f32>(0.0)) || any(p_uvw > vec3<f32>(1.0))) {
            break;
        }
        let dist = sdfgi_sample_distance(p);
        let cone_r = max(t * cone_tan, min_voxel * 0.28);
        if (dist < cone_r) {
            let cov = clamp((cone_r - dist) / max(cone_r * 1.45, 0.001), 0.0, 1.0);
            let rad = sdfgi_sample_radiance(p);
            let contrib = (1.0 - accum_a) * cov;
            accum_rad = accum_rad + rad * contrib;
            accum_a = accum_a + contrib;
        }
        t = t + max(dist, max(cone_r * 0.52, min_voxel * 0.35));
    }
    let up = clamp(refl.y, 0.0, 1.0);
    var sky = mix(sdfgi.sky_zenith.rgb, sdfgi.sky_horizon.rgb, pow(1.0 - up, 2.2));
    if (refl.y < 0.0) {
        sky = sky * (0.28 + 0.72 * clamp(1.0 + refl.y, 0.0, 1.0));
    }
    return accum_rad + sky * (1.0 - accum_a) * sky_vis;
}

fn sdf_contact_shadow(world_pos: vec3<f32>, normal: vec3<f32>, light_dir: vec3<f32>, strength: f32) -> f32 {
    if (strength <= 0.001) {
        return 1.0;
    }
    let min_v = max(sdfgi.bounds_max.w, 0.06);
    var vis = 1.0;
    var t = min_v * 0.55;
    for (var s: i32 = 0; s < 4; s = s + 1) {
        let p = world_pos + normal * (min_v * 0.35) + light_dir * t;
        let d = sdfgi_sample_distance(p);
        let pen = clamp(d / max(t * 0.35, min_v * 0.25), 0.0, 1.0);
        vis = min(vis, pen);
        t = t + max(d, min_v * 0.65);
    }
    return mix(1.0, vis, clamp(strength, 0.0, 1.0));
}

fn sdfgi_evaluate(
    world_pos: vec3<f32>,
    n: vec3<f32>,
    n_geom: vec3<f32>,
    v_dir: vec3<f32>,
    roughness: f32,
) -> SdfgiEval {
    let refl = reflect(-v_dir, n);
    let min_voxel = max(sdfgi.bounds_max.w, 0.06);
    var bias = min_voxel * 0.75;
    if (sdfgi_sample_distance(world_pos + n_geom * bias) < 0.0) {
        bias = min_voxel * 0.22;
    }
    let uvw = clamp(sdfgi_world_to_uvw(world_pos + n_geom * bias), vec3<f32>(0.0), vec3<f32>(1.0));

    let dims = max(vec3<f32>(textureDimensions(probe_atlas_tex)), vec3<f32>(2.0));
    let nz = max(sdfgi.params0.w, 2.0);
    let px = (0.5 + uvw.x * (dims.x - 1.0)) / dims.x;
    let py = (0.5 + uvw.y * (dims.y - 1.0)) / dims.y;
    let inv_4nz = 0.25 / nz;
    let z_base = (0.5 + uvw.z * (nz - 1.0)) * inv_4nz;
    let z_step = 0.25;

    let blend_t = clamp(sdfgi.sky_horizon.w, 0.0, 1.0);
    let do_blend = blend_t < 0.995;

    let c0_rgba = sdfgi_sample_probe_band_coord(vec3<f32>(px, py, z_base), do_blend, blend_t);
    let c0 = c0_rgba.rgb;
    let cx = sdfgi_sample_probe_band_coord(vec3<f32>(px, py, z_base + z_step), do_blend, blend_t).rgb;
    let cy = sdfgi_sample_probe_band_coord(vec3<f32>(px, py, z_base + z_step * 2.0), do_blend, blend_t).rgb;
    let cz = sdfgi_sample_probe_band_coord(vec3<f32>(px, py, z_base + z_step * 3.0), do_blend, blend_t).rgb;

    let irrad = eval_sh_l1_geomerics(c0, cx, cy, cz, n);

    let sky_ref = max(dot(sdfgi.sky_zenith.rgb * 0.4 + sdfgi.sky_horizon.rgb * 0.6, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.05);
    let probe_lum = dot(c0 * 0.2820948, vec3<f32>(0.2126, 0.7152, 0.0722));
    let sky_vis = clamp(probe_lum / max(sky_ref * 0.65, 0.02), 0.0, 1.0);

    var spec: vec3<f32>;
    if (sdfgi.params1.x >= 0.5 && sdfgi.params1.z >= 0.5 && roughness <= sdfgi.params1.y) {
        spec = sdfgi_trace_glossy(world_pos, n_geom, refl, roughness, sky_vis);
    } else {
        spec = eval_sh_l1_geomerics(c0, cx, cy, cz, refl) * (1.0 / 3.14159265);
    }

    let validity = clamp(c0_rgba.a, 0.0, 1.0);
    return SdfgiEval(irrad, spec, validity);
}

@fragment
fn fs_pbr(in: VsOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    let n_geom = select(-normalize(in.normal), normalize(in.normal), front_facing);
    let flag_bits = u32(max(in.flags, 0.0) + 0.5);
    let receive_shadows = (flag_bits & 1u) != 0u;
    let has_uv = (flag_bits & 2u) != 0u;
    let base_uv = select(compute_surface_uv(in.world_pos, n_geom), in.uv, has_uv);
    let mat_uv = base_uv * material.uv_transform.xy + material.uv_transform.zw;
    let lod_bias_offset = clamp(material.channel_params.z, -16.0, 15.99);

    var n = n_geom;
    if (material.tex_flags.z > 0.5) {
        let normal_scale = clamp(material.pbr_params.x, 0.0, 4.0);
        let raw_n = textureSampleBias(normal_tex, mat_sampler, mat_uv, lod_bias_offset).xy * 2.0 - vec2<f32>(1.0);
        let scaled_xy = raw_n * normal_scale;
        let xy_len_sq = dot(scaled_xy, scaled_xy);
        let clamped_xy = select(scaled_xy, scaled_xy * inverseSqrt(xy_len_sq) * 0.995, xy_len_sq > 0.99);
        let map_z = sqrt(max(1.0 - dot(clamped_xy, clamped_xy), 1e-4));
        let map_n = vec3<f32>(clamped_xy, map_z);
        n = perturb_normal(n_geom, in.world_pos, mat_uv, map_n);
    }

    var albedo = in.base_color * material.albedo_tint.rgb;
    if (material.pbr_params.w > 0.5) {
        albedo = albedo * in.vertex_color;
    }
    var albedo_alpha = material.albedo_tint.a * material.alpha_params.x;
    if (material.tex_flags.x > 0.5) {
        let albedo_sample = textureSampleBias(albedo_tex, mat_sampler, mat_uv, lod_bias_offset);
        albedo = albedo * albedo_sample.rgb;
        albedo_alpha = albedo_alpha * albedo_sample.a;
    }

    let alpha_mode = material.alpha_params.y;
    if (alpha_mode > 0.5 && alpha_mode < 1.5) {
        if (albedo_alpha < material.alpha_params.z) {
            discard;
        }
    }
    let out_alpha = select(1.0, clamp(albedo_alpha, 0.0, 1.0), alpha_mode > 1.5);

    var emissive_sample = vec3<f32>(1.0);
    if (material.tex_flags.y > 0.5) {
        emissive_sample = textureSampleBias(emission_tex, mat_sampler, mat_uv, lod_bias_offset).rgb;
    }

    var rough = clamp(in.roughness, 0.045, 1.0);
    var metal = clamp(in.metallic, 0.0, 1.0);
    var mat_ao = 1.0;
    let ao_strength = clamp(material.ao_params.y, 0.0, 1.0);
    let metal_ch = u32(clamp(material.channel_params.x, 0.0, 3.0) + 0.5);
    let rough_ch = u32(clamp(material.channel_params.y, 0.0, 3.0) + 0.5);
    let has_metal_tex = material.ao_params.z > 0.5;
    let has_rough_tex = material.ao_params.w > 0.5;
    if (material.tex_flags.w > 0.5) {
        let orm = textureSampleBias(orm_tex, mat_sampler, mat_uv, lod_bias_offset);
        if (material.alpha_params.w > 0.5 && material.ao_params.x <= 0.5) {
            mat_ao = mix(1.0, orm.r, ao_strength);
        }
        if (!has_rough_tex) {
            rough = clamp(rough * sample_channel(orm, rough_ch), 0.045, 1.0);
        }
        if (!has_metal_tex) {
            metal = clamp(metal * sample_channel(orm, metal_ch), 0.0, 1.0);
        }
    }
    if (has_rough_tex) {
        let r_sample = textureSampleBias(roughness_tex, mat_sampler, mat_uv, lod_bias_offset);
        rough = clamp(rough * sample_channel(r_sample, rough_ch), 0.045, 1.0);
    }
    if (has_metal_tex) {
        let m_sample = textureSampleBias(metallic_tex, mat_sampler, mat_uv, lod_bias_offset);
        metal = clamp(metal * sample_channel(m_sample, metal_ch), 0.0, 1.0);
    }
    if (material.ao_params.x > 0.5) {
        let ao_sample = textureSampleBias(ao_tex, mat_sampler, mat_uv, lod_bias_offset).r;
        mat_ao = mix(1.0, ao_sample, ao_strength);
    }

    let mat_emit_strength = max(material.emission_color_strength.w, 0.0);
    var emission = vec3<f32>(0.0);
    if (mat_emit_strength > 0.0) {
        let raw_emit_rgb = max(material.emission_color_strength.rgb, vec3<f32>(0.0));
        let emit_peak = max(raw_emit_rgb.r, max(raw_emit_rgb.g, raw_emit_rgb.b));
        let fallback_rgb = select(albedo, vec3<f32>(1.0), material.tex_flags.y > 0.5);
        let emit_rgb = select(raw_emit_rgb, fallback_rgb, emit_peak <= 1e-4);
        emission = emit_rgb * mat_emit_strength * emissive_sample;
    } else if (material.tex_flags.y > 0.5) {
        emission = max(in.emissive, vec3<f32>(0.0)) * emissive_sample;
    } else {
        emission = max(in.emissive, vec3<f32>(0.0));
    }

    let shading_mode = scene.post_params_d.z;
    let mat_unshaded = material.pbr_params.z > 0.5;
    if (shading_mode > 1.5 || mat_unshaded) {
        return vec4<f32>(max(albedo + emission, vec3<f32>(0.0)), out_alpha);
    }

    let to_cam = scene.camera_pos.xyz - in.world_pos;
    let cam_dist = length(to_cam);
    let v = to_cam / max(cam_dist, 1e-4);
    let l = normalize(scene.sun_dir.xyz);

    let a = rough * rough;
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_l = max(dot(n, l), 0.0);

    let dielectric_f0 = vec3<f32>(0.08 * clamp(material.pbr_params.y, 0.0, 1.0));
    let f0 = mix(dielectric_f0, albedo, metal);
    let dfg_uv = vec2<f32>(clamp(n_dot_v, 0.0, 1.0), clamp(rough, 0.0, 1.0));
    let dfg = textureSample(dfg_lut_tex, dfg_lut_sampler, dfg_uv).rg;
    let energy_comp = vec3<f32>(1.0) + f0 * (1.0 / max(dfg.x + dfg.y, 1e-4) - 1.0);

    let diff_base = albedo * ((1.0 - metal) * 0.31830989);
    var direct = vec3<f32>(0.0);
    var sun_shadow = 1.0;
    if (max(scene.sun_color.x, max(scene.sun_color.y, scene.sun_color.z)) > 1e-4) {
        if (n_dot_l > 0.0) {
            let h = normalize(v + l);
            let n_dot_h = max(dot(n, h), 0.0);
            let v_dot_h = max(dot(v, h), 0.0);
            let d = d_ggx(n_dot_h, a);
            let vis = v_smith_ggx_correlated(n_dot_v, n_dot_l, a);
            let f = f_schlick(v_dot_h, f0);
            let spec_direct = (d * vis) * f * energy_comp;
            let diff_direct = (vec3<f32>(1.0) - f) * diff_base;
            if (receive_shadows) {
                sun_shadow = sample_shadow(in.light_clip, n_geom, l, in.clip_pos.xy);
            }
            let sun_radiance = scene.sun_color.xyz * 4.2;
            direct = (diff_direct + spec_direct) * (sun_radiance * (n_dot_l * sun_shadow));
        } else if (receive_shadows) {
            sun_shadow = 0.0;
        }
    }

    let full_count = min(scene.point_light_count.x, 64u);
    let total_count = min(scene.point_light_count.y, 64u);
    if (total_count > 0u) {
        let tile_x = min(u32(max(in.clip_pos.x * scene.screen_size.z, 0.0) * 16.0), 15u);
        let tile_y = min(u32(max(in.clip_pos.y * scene.screen_size.w, 0.0) * 9.0), 8u);
        let tile_id = tile_y * 16u + tile_x;
        let packed_mask = scene.light_tile_masks[tile_id >> 1u];
        let tile_lo = select(packed_mask.x, packed_mask.z, (tile_id & 1u) != 0u);
        let tile_hi = select(packed_mask.y, packed_mask.w, (tile_id & 1u) != 0u);

        let full_lo = select(0xffffffffu, (1u << min(full_count, 31u)) - 1u, full_count < 32u);
        let full_hi_shift = min(select(0u, full_count - 32u, full_count > 32u), 31u);
        let full_hi = select(0u, select(0xffffffffu, (1u << full_hi_shift) - 1u, full_count < 64u), full_count > 32u);
        let tot_lo = select(0xffffffffu, (1u << min(total_count, 31u)) - 1u, total_count < 32u);
        let tot_hi_shift = min(select(0u, total_count - 32u, total_count > 32u), 31u);
        let tot_hi = select(0u, select(0xffffffffu, (1u << tot_hi_shift) - 1u, total_count < 64u), total_count > 32u);

        for (var word_idx: u32 = 0u; word_idx < 2u; word_idx = word_idx + 1u) {
            var bits = select(tile_lo & full_lo, tile_hi & full_hi, word_idx != 0u);
            let base_idx = word_idx * 32u;
            while (bits != 0u) {
                let bit = countTrailingZeros(bits);
                bits = bits & (bits - 1u);
                let li = base_idx + bit;
                let pos_inv_r2 = scene.point_lights_pos_range[li];
                let to_light = pos_inv_r2.xyz - in.world_pos;
                let dist_sq = dot(to_light, to_light);
                let r2 = dist_sq * pos_inv_r2.w;
                let n_dot_to = dot(n, to_light);
                if (r2 >= 1.0 || dist_sq <= 1e-8 || n_dot_to <= 0.0) {
                    continue;
                }
                let inv_dist = inverseSqrt(dist_sq);
                let pl = to_light * inv_dist;
                let pn_dot_l = n_dot_to * inv_dist;
                let col_flags = scene.point_lights_color_int[li];
                let flags = bitcast<u32>(col_flags.w);
                let kind = flags & 3u;
                let shadow_slot = (flags >> 2u) & 15u;
                let dir_scale = scene.point_lights_dir_cos_outer[li];
                var spot_atten = 1.0;
                if (kind == 1u && dir_scale.w > 0.0) {
                    let cos_theta = dot(-pl, dir_scale.xyz);
                    let spot_t = clamp(cos_theta * dir_scale.w + scene.point_lights_spot_params[li].x, 0.0, 1.0);
                    if (spot_t <= 0.0) {
                        continue;
                    }
                    spot_atten = spot_t * spot_t * (3.0 - 2.0 * spot_t);
                }
                let window = max(1.0 - r2 * r2, 0.0);
                let atten = ((window * window) / (dist_sq + 1.0)) * spot_atten;
                var l_shadow = 1.0;
                if (receive_shadows && shadow_slot > 0u) {
                    l_shadow = sample_local_shadow(shadow_slot - 1u, kind, in.world_pos, n_geom, pn_dot_l, in.clip_pos.xy);
                }
                if (l_shadow <= 1e-4) {
                    continue;
                }
                let ph = normalize(v + pl);
                let pn_dot_h = max(dot(n, ph), 0.0);
                let pv_dot_h = max(dot(v, ph), 0.0);
                let pd = d_ggx(pn_dot_h, a);
                let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
                let pf = f_schlick(pv_dot_h, f0);
                let pspec = (pd * pvis) * pf * energy_comp;
                let pdiff = (vec3<f32>(1.0) - pf) * diff_base;
                direct = direct + (pdiff + pspec) * (col_flags.xyz * (atten * pn_dot_l * l_shadow));
            }
        }

        let lite_lo = tile_lo & (tot_lo & (~full_lo));
        let lite_hi = tile_hi & (tot_hi & (~full_hi));
        if ((lite_lo | lite_hi) != 0u) {
            let gloss = clamp(1.0 - rough, 0.0, 1.0);
            let lite_spec_gain = f0 * (0.25 + 0.75 * gloss);
            for (var word_idx: u32 = 0u; word_idx < 2u; word_idx = word_idx + 1u) {
                var bits = select(lite_lo, lite_hi, word_idx != 0u);
                let base_idx = word_idx * 32u;
                while (bits != 0u) {
                    let bit = countTrailingZeros(bits);
                    bits = bits & (bits - 1u);
                    let li = base_idx + bit;
                    let pos_inv_r2 = scene.point_lights_pos_range[li];
                    let to_light = pos_inv_r2.xyz - in.world_pos;
                    let dist_sq = dot(to_light, to_light);
                    let r2 = dist_sq * pos_inv_r2.w;
                    let n_dot_to = dot(n, to_light);
                    if (r2 >= 1.0 || n_dot_to <= 0.0) {
                        continue;
                    }
                    let inv_dist = inverseSqrt(max(dist_sq, 1e-8));
                    let pl = to_light * inv_dist;
                    let pn_dot_l = n_dot_to * inv_dist;
                    let col_flags = scene.point_lights_color_int[li];
                    let flags = bitcast<u32>(col_flags.w);
                    let kind = flags & 3u;
                    let shadow_slot = (flags >> 2u) & 15u;
                    var spot_atten = 1.0;
                    if (kind == 1u) {
                        let dir_scale = scene.point_lights_dir_cos_outer[li];
                        if (dir_scale.w > 0.0) {
                            let cos_theta = dot(-pl, dir_scale.xyz);
                            let spot_t = clamp(cos_theta * dir_scale.w + scene.point_lights_spot_params[li].x, 0.0, 1.0);
                            if (spot_t <= 0.0) {
                                continue;
                            }
                            spot_atten = spot_t * spot_t;
                        }
                    }
                    let w = 1.0 - r2;
                    let atten = ((w * w) / (dist_sq + 1.0)) * spot_atten;
                    var l_shadow = 1.0;
                    if (receive_shadows && shadow_slot > 0u) {
                        l_shadow = sample_local_shadow_fast(shadow_slot - 1u, kind, in.world_pos, n_geom, pn_dot_l);
                    }
                    let ph = normalize(v + pl);
                    let nh = max(dot(n, ph), 0.0);
                    let nh2 = nh * nh;
                    let nh4 = nh2 * nh2;
                    let lite_spec = mix(nh4, nh4 * nh4, gloss) * lite_spec_gain;
                    direct = direct + (diff_base + lite_spec) * (col_flags.xyz * (atten * pn_dot_l * l_shadow));
                }
            }
        }
    }

    let r_dir = reflect(-v, n);
    let f_env = clamp(f0 * dfg.x + vec3<f32>(dfg.y), vec3<f32>(0.0), vec3<f32>(1.0));
    let spec_rough_atten = mix(1.0, 0.45, rough * rough);
    let spec_cavity = mix(0.55, 1.0, sun_shadow);
    let spec_scale = f_env * energy_comp * (spec_rough_atten * spec_cavity);

    var irradiance = vec3<f32>(0.0);
    var spec_ibl = vec3<f32>(0.0);
    var blend_w = 0.0;
    var gi_glossy_used = false;
    var gi_diff = vec3<f32>(0.0);
    var gi_spec = vec3<f32>(0.0);

    let gi_enable_w = clamp(sdfgi.params0.x, 0.0, 1.0);
    let sdf_ao_str = clamp(sdfgi.params0.z, 0.0, 1.5);
    let sdf_cs_str = clamp(sdfgi.params1.w, 0.0, 1.0);
    let sdf_glossy_req = sdfgi.params1.x >= 0.5 && sdfgi.params1.z >= 0.5 && rough <= sdfgi.params1.y;
    let vol_w = sdfgi_volume_weight(in.world_pos);
    var sdf_ao = 1.0;
    var sdf_cs = 1.0;
    if (vol_w > 0.001) {
        if (sdf_ao_str > 0.001) {
            sdf_ao = mix(1.0, sdfgi_sample_ao(in.world_pos, n_geom), vol_w);
        }
        if (sdf_cs_str > 0.001 && receive_shadows) {
            sdf_cs = mix(1.0, sdf_contact_shadow(in.world_pos, n_geom, l, sdf_cs_str), vol_w);
        }
        if (gi_enable_w > 0.002) {
            let gi_scale = max(sdfgi.params0.y, 0.0);
            let gi_spec_scale = min(gi_scale, 1.5);
            let gi = sdfgi_evaluate(in.world_pos, n, n_geom, v, rough);
            blend_w = vol_w * clamp(gi.validity, 0.0, 1.0) * gi_enable_w;
            gi_diff = gi.diffuse * gi_scale;
            gi_glossy_used = sdf_glossy_req && gi_scale > 0.002;
            gi_spec = gi.specular * gi_spec_scale * spec_scale;
        } else if (sdf_glossy_req) {
            let refl_dir = reflect(-v, n);
            gi_spec = sdfgi_trace_glossy(in.world_pos, n_geom, refl_dir, rough, 1.0) * spec_scale;
            gi_glossy_used = true;
            blend_w = vol_w;
        }
    }

    if (gi_enable_w > 0.002 && blend_w >= 0.999) {
        irradiance = gi_diff * sdf_ao;
    } else if (gi_enable_w > 0.002 && blend_w > 0.001) {
        let sky_irrad = eval_sh_irradiance(n) * 0.62;
        irradiance = mix(sky_irrad, gi_diff, blend_w) * sdf_ao;
    } else {
        let sky_irrad = eval_sh_irradiance(n) * 0.62;
        irradiance = sky_irrad * sdf_ao;
    }

    if (gi_glossy_used && vol_w > 0.001) {
        if (vol_w >= 0.999) {
            spec_ibl = gi_spec * sdf_ao;
        } else {
            let prefiltered = sample_sky_ibl(r_dir, rough, l);
            let sky_spec = prefiltered * spec_scale;
            spec_ibl = mix(sky_spec, gi_spec, vol_w) * sdf_ao;
        }
    } else if (gi_enable_w > 0.002 && blend_w >= 0.999) {
        spec_ibl = gi_spec * sdf_ao;
    } else if (gi_enable_w > 0.002 && blend_w > 0.001) {
        let prefiltered = sample_sky_ibl(r_dir, rough, l);
        let sky_spec = prefiltered * spec_scale;
        spec_ibl = mix(sky_spec, gi_spec, blend_w) * sdf_ao;
    } else {
        spec_ibl = sample_sky_ibl(r_dir, rough, l) * spec_scale * sdf_ao;
    }

    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ibl = (diff_ibl + spec_ibl) * mat_ao;
    var color = (direct * sdf_cs + ibl) * 0.95 + emission;
    if (scene.fog_color_density.w > 0.00001) {
        let fog_t = clamp(1.0 - exp(-cam_dist * scene.fog_color_density.w), 0.0, 1.0);
        color = mix(color, scene.fog_color_density.xyz, fog_t);
    }
    if (shading_mode > 0.5) {
        if (scene.point_light_count.z != 0u) {
            color = mix(color * 0.35, vec3<f32>(0.35, 0.80, 1.0), 0.85);
        } else {
            let edge_n = length(fwidth(n_geom));
            let edge_p = length(fwidth(in.world_pos)) / max(cam_dist * 0.06, 0.05);
            let wire = clamp(smoothstep(0.18, 0.55, edge_n) + smoothstep(0.45, 1.2, edge_p), 0.0, 1.0);
            color = mix(color * 0.22, vec3<f32>(0.35, 0.80, 1.0), wire);
        }
    }

    let safe_color = select(vec3<f32>(0.0), clamp(color, vec3<f32>(0.0), vec3<f32>(64.0)), color == color);
    return vec4<f32>(safe_color, out_alpha);
}
"#;

pub const OUTLINE_WGSL: &str = r#"
struct OutlinePushConstants {
    model: mat4x4<f32>,
};

var<immediate> pc: OutlinePushConstants;

struct OutlineUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    outline_color: vec4<f32>,
    screen_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> outline: OutlineUniform;

@vertex
fn vs_outline(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    let world_pos = (pc.model * vec4<f32>(pos, 1.0)).xyz;
    let c0 = pc.model[0].xyz;
    let c1 = pc.model[1].xyz;
    let c2 = pc.model[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let det = dot(c0, cof0);
    let adj_n = cof0 * normal.x + cof1 * normal.y + cof2 * normal.z;
    let world_n = select(adj_n, -adj_n, det < 0.0);
    let clip_pos = outline.view_proj * vec4<f32>(world_pos, 1.0);
    let n_len = length(world_n);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), world_n / n_len, n_len > 1e-5);
    let clip_n = (outline.view_proj * vec4<f32>(n, 0.0)).xy;
    let clip_n_len = length(clip_n);
    let screen_px = select(
        vec2<f32>(1280.0, 720.0),
        outline.screen_params.xy,
        outline.screen_params.x > 1.0 && outline.screen_params.y > 1.0
    );
    let thickness_px = select(3.8, outline.screen_params.z, outline.screen_params.z > 0.1);
    if (clip_n_len > 1e-5 && clip_pos.w > 1e-4) {
        let ndc_offset = (clip_n / clip_n_len) * (thickness_px * 2.0 / screen_px) * clip_pos.w;
        return vec4<f32>(clip_pos.xy + ndc_offset, clip_pos.z, clip_pos.w);
    }
    let dist = length(outline.camera_pos.xyz - world_pos);
    let fallback_width = clamp(dist * 0.004, 0.006, 0.08);
    return outline.view_proj * vec4<f32>(world_pos + n * fallback_width, 1.0);
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    return outline.outline_color;
}
"#;

pub const OUTLINE_ALPHA_WGSL: &str = r#"
struct OutlinePushConstants {
    model: mat4x4<f32>,
};

var<immediate> pc: OutlinePushConstants;

struct OutlineUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    outline_color: vec4<f32>,
    screen_params: vec4<f32>,
};

struct MaterialUniform {
    albedo_tint: vec4<f32>,
    emission_color_strength: vec4<f32>,
    tex_flags: vec4<f32>,
    alpha_params: vec4<f32>,
    ao_params: vec4<f32>,
    uv_transform: vec4<f32>,
    pbr_params: vec4<f32>,
    channel_params: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> outline: OutlineUniform;

@group(1) @binding(0)
var<uniform> material: MaterialUniform;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var albedo_tex: texture_2d<f32>;

struct OutlineAlphaVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) flags: f32,
};

@vertex
fn vs_outline_alpha(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(6) uv: vec2<f32>,
    @location(7) flags: f32,
) -> OutlineAlphaVsOut {
    var out: OutlineAlphaVsOut;
    let world_pos = (pc.model * vec4<f32>(pos, 1.0)).xyz;
    let c0 = pc.model[0].xyz;
    let c1 = pc.model[1].xyz;
    let c2 = pc.model[2].xyz;
    let cof0 = cross(c1, c2);
    let cof1 = cross(c2, c0);
    let cof2 = cross(c0, c1);
    let det = dot(c0, cof0);
    let adj_n = cof0 * normal.x + cof1 * normal.y + cof2 * normal.z;
    let raw_n = select(adj_n, -adj_n, det < 0.0);
    let n_len = length(raw_n);
    var clip_pos = outline.view_proj * vec4<f32>(world_pos, 1.0);
    clip_pos.z = clip_pos.z - 0.00015 * clip_pos.w;
    out.clip_pos = clip_pos;
    out.world_pos = world_pos;
    out.world_normal = select(vec3<f32>(0.0, 1.0, 0.0), raw_n / n_len, n_len > 1e-6);
    out.uv = uv;
    out.flags = flags;
    return out;
}

fn compute_surface_uv(world_pos: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let an = abs(n);
    if (an.y >= an.x && an.y >= an.z) {
        return world_pos.xz;
    }
    if (an.x >= an.z) {
        return world_pos.zy;
    }
    return world_pos.xy;
}

@fragment
fn fs_outline_alpha(in: OutlineAlphaVsOut) -> @location(0) vec4<f32> {
    let flag_bits = u32(max(in.flags, 0.0) + 0.5);
    let has_uv = (flag_bits & 2u) != 0u;
    let n_geom = normalize(in.world_normal);
    let base_uv = select(compute_surface_uv(in.world_pos, n_geom), in.uv, has_uv);
    let mat_uv = base_uv * material.uv_transform.xy + material.uv_transform.zw;
    let lod_bias_offset = clamp(material.channel_params.z, -16.0, 15.99);
    let alpha_scale = material.albedo_tint.a * material.alpha_params.x;
    let has_albedo_tex = material.tex_flags.x > 0.5;
    let center_a = textureSampleBias(albedo_tex, mat_sampler, mat_uv, lod_bias_offset).a;
    let alpha = alpha_scale * select(1.0, center_a, has_albedo_tex);
    let cutoff = material.alpha_params.z;
    let duv = max(fwidth(mat_uv) * 2.0, vec2<f32>(0.002));
    let a_px = alpha_scale * textureSampleBias(albedo_tex, mat_sampler, mat_uv + vec2<f32>(duv.x, 0.0), lod_bias_offset).a;
    let a_nx = alpha_scale * textureSampleBias(albedo_tex, mat_sampler, mat_uv - vec2<f32>(duv.x, 0.0), lod_bias_offset).a;
    let a_py = alpha_scale * textureSampleBias(albedo_tex, mat_sampler, mat_uv + vec2<f32>(0.0, duv.y), lod_bias_offset).a;
    let a_ny = alpha_scale * textureSampleBias(albedo_tex, mat_sampler, mat_uv - vec2<f32>(0.0, duv.y), lod_bias_offset).a;
    if (alpha < cutoff) {
        discard;
    }
    let neighbor_min = min(min(a_px, a_nx), min(a_py, a_ny));
    let uv_border = mat_uv.x < 0.015 || mat_uv.x > 0.985 || mat_uv.y < 0.015 || mat_uv.y > 0.985;
    let is_edge = !has_albedo_tex || neighbor_min < cutoff || uv_border;
    if (!is_edge) {
        discard;
    }
    return outline.outline_color;
}
"#;

pub const PARTICLE_WGSL: &str = r#"
struct ParticleUniform {
    view_proj: mat4x4<f32>,
    flags: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> particle_u: ParticleUniform;

@group(0) @binding(1)
var particle_tex: texture_2d<f32>;

@group(0) @binding(2)
var particle_sampler: sampler;

struct ParticleVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local_uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_particle(
    @location(0) pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) local_uv: vec2<f32>,
    @location(3) color: vec4<f32>,
) -> ParticleVsOut {
    var out: ParticleVsOut;
    out.clip_pos = particle_u.view_proj * vec4<f32>(pos, 1.0);
    out.uv = uv;
    out.local_uv = local_uv;
    out.color = color;
    return out;
}

@fragment
fn fs_particle(in: ParticleVsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(particle_tex, particle_sampler, in.uv);
    let centered = in.local_uv * 2.0 - vec2<f32>(1.0);
    let r = length(centered);
    let soft = 1.0 - smoothstep(0.55, 1.0, r);
    let radial_mask = select(soft, 1.0, particle_u.flags.x > 0.5);
    let a = clamp(in.color.a * tex.a * radial_mask, 0.0, 1.0);
    if (a < 0.004) {
        discard;
    }
    return vec4<f32>(max(in.color.rgb * tex.rgb, vec3<f32>(0.0)), a);
}
"#;

pub const DEBUG_LINE_WGSL: &str = r#"
struct DebugLineUniform {
    view_proj: mat4x4<f32>,
};

@group(0) @binding(0)
var<uniform> debug_u: DebugLineUniform;

struct DebugLineVsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_debug_line(
    @location(0) pos: vec3<f32>,
    @location(1) color: vec4<f32>,
) -> DebugLineVsOut {
    var out: DebugLineVsOut;
    out.clip_pos = debug_u.view_proj * vec4<f32>(pos, 1.0);
    out.color = color;
    return out;
}

@fragment
fn fs_debug_line(in: DebugLineVsOut) -> @location(0) vec4<f32> {
    return in.color;
}
"#;

#[cfg(test)]
mod tests {
    use super::{
        DEBUG_LINE_WGSL, GRID_WGSL, LIVE_SHADOW_ALPHA_WGSL, LIVE_SHADOW_WGSL, OUTLINE_ALPHA_WGSL,
        OUTLINE_WGSL, PARTICLE_WGSL, PBR_TEXTURED_GI_WGSL, PBR_TEXTURED_WGSL, PBR_WGSL,
        SHADOW_WGSL,
    };
    use crate::compile_wgsl;

    #[test]
    fn naga_compiles_pbr_textured_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(PBR_TEXTURED_WGSL, "vs_pbr", "fs_pbr").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
        assert!(PBR_TEXTURED_WGSL.contains("material.tex_flags.z"));
        assert!(PBR_TEXTURED_WGSL.contains("material.tex_flags.w"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(albedo_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(normal_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(orm_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(ao_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("lod_bias_offset"));
        assert!(PBR_TEXTURED_WGSL.contains("material.channel_params.z"));
        assert!(PBR_TEXTURED_WGSL.contains("material.ao_params"));
        assert!(PBR_TEXTURED_WGSL.contains("mix(1.0, ao_sample, ao_strength)"));
        assert!(PBR_TEXTURED_WGSL.contains("perturb_normal"));
        assert!(PBR_TEXTURED_WGSL.contains("material.uv_transform"));
        assert!(PBR_TEXTURED_WGSL.contains("material.pbr_params"));
        assert!(PBR_TEXTURED_WGSL.contains("material.channel_params"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(metallic_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleBias(roughness_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("sample_channel"));
        assert!(PBR_TEXTURED_WGSL.contains("dielectric_f0"));
        assert!(PBR_TEXTURED_WGSL.contains("mat_unshaded"));
        assert!(PBR_TEXTURED_WGSL.contains("in.vertex_color"));
        assert!(PBR_TEXTURED_WGSL.contains("local_shadows"));
        assert!(PBR_TEXTURED_WGSL.contains("local_shadow_atlas"));
        assert!(PBR_TEXTURED_WGSL.contains("sample_local_shadow"));
        assert!(PBR_TEXTURED_WGSL.contains("sample_local_shadow_fast"));
        assert!(PBR_TEXTURED_WGSL.contains("lite_spec_gain"));
        assert!(!PBR_TEXTURED_WGSL.contains("SdfgiGpuUniform"));
        let compiled_gi = compile_wgsl(PBR_TEXTURED_GI_WGSL, "vs_pbr", "fs_pbr").unwrap();
        assert_eq!(compiled_gi.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled_gi.glsl_vs.contains("#version 300 es"));
        assert!(compiled_gi.glsl_fs.contains("#version 300 es"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("SdfgiGpuUniform"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("probe_atlas_tex"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("sdfgi_sample_probe_band"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("sdfgi_evaluate"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("sdfgi_trace_glossy"));
        assert!(PBR_TEXTURED_GI_WGSL.contains("probe_atlas_prev_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleCompareLevel"));
        let pbr_opaque = super::pbr_opaque_wgsl(PBR_TEXTURED_WGSL);
        let pbr_gi_opaque = super::pbr_opaque_wgsl(PBR_TEXTURED_GI_WGSL);
        assert!(!pbr_opaque.contains("discard"));
        assert!(!pbr_gi_opaque.contains("discard"));
        let op_res = compile_wgsl(&pbr_opaque, "vs_pbr", "fs_pbr").expect("pbr_opaque compiles");
        assert_eq!(op_res.spirv[0], 0x0723_0203);
        assert!(op_res.glsl_fs.contains("#version 300 es"));
        let gi_op_res = compile_wgsl(&pbr_gi_opaque, "vs_pbr", "fs_pbr").expect("pbr_gi_opaque compiles");
        assert_eq!(gi_op_res.spirv[0], 0x0723_0203);
        assert!(gi_op_res.glsl_fs.contains("#version 300 es"));
        let pbr_gi_fast = super::pbr_gi_fast_wgsl(PBR_TEXTURED_GI_WGSL);
        let gi_fast_res = compile_wgsl(&pbr_gi_fast, "vs_pbr", "fs_pbr").expect("pbr_gi_fast compiles");
        assert_eq!(gi_fast_res.spirv[0], 0x0723_0203);
        assert!(gi_fast_res.glsl_fs.contains("#version 300 es"));
        assert!(gi_fast_res.spirv.len() < gi_op_res.spirv.len());
        assert!(PBR_TEXTURED_GI_WGSL.contains("textureSampleCompareLevel"));
    }

    #[test]
    fn naga_compiles_all_renderer_shaders_to_spirv_and_gles300() {
        let cases = [
            (SHADOW_WGSL, "vs_shadow", "fs_shadow"),
            (LIVE_SHADOW_WGSL, "vs_shadow", "fs_shadow"),
            (LIVE_SHADOW_ALPHA_WGSL, "vs_shadow_alpha", "fs_shadow_alpha"),
            (GRID_WGSL, "vs_grid", "fs_grid"),
            (PBR_WGSL, "vs_pbr", "fs_pbr"),
            (OUTLINE_WGSL, "vs_outline", "fs_outline"),
            (OUTLINE_ALPHA_WGSL, "vs_outline_alpha", "fs_outline_alpha"),
            (PARTICLE_WGSL, "vs_particle", "fs_particle"),
            (DEBUG_LINE_WGSL, "vs_debug_line", "fs_debug_line"),
        ];
        for (src, vs, fs) in cases {
            let compiled = compile_wgsl(src, vs, fs).unwrap();
            assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
            assert!(compiled.glsl_vs.contains("#version 300 es"));
            assert!(compiled.glsl_fs.contains("#version 300 es"));
        }
    }
}
