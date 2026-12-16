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

pub const GRID_WGSL: &str = r#"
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
    let a2 = a * a;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-6);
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
    let zenith = vec3<f32>(0.08, 0.22, 0.58);
    let horizon = vec3<f32>(0.76, 0.78, 0.84);
    let ground = vec3<f32>(0.09, 0.09, 0.10);

    let blur = roughness * roughness;
    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.45, 1.1, blur)));
    let down_col = mix(horizon * 0.28, ground, pow(clamp(-y, 0.0, 1.0), 0.35));
    let blend = smoothstep(-0.08 - blur * 0.35, 0.08 + blur * 0.35, y);
    var env = mix(down_col, up_col, blend);

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let spec_pow = mix(220.0, 4.0, roughness);
    let sun_lobe = pow(sun_dot, spec_pow) * mix(5.5, 0.4, roughness);
    env = env + scene.sun_color.xyz * sun_lobe * 0.38;
    return env;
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

    if (uv.x < 0.01 || uv.x > 0.99 || uv.y < 0.01 || uv.y > 0.99 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }

    let texel = select(1.0 / 2048.0, scene.sun_dir.w, scene.sun_dir.w > 1e-6);
    let bias = max(0.0012 * (1.0 - ndl), 0.0005);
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
    return mix(1.0, raw_vis, horizon_fade);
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
    for (var li: u32 = 0u; li < light_count; li = li + 1u) {
        let lpos = scene.point_lights_pos_range[li].xyz;
        let lrange = scene.point_lights_pos_range[li].w;
        let lcol = scene.point_lights_color_int[li].xyz;
        let lint = scene.point_lights_color_int[li].w;
        let to_light = lpos - in.world_pos;
        let dist = length(to_light);
        if (lrange > 0.0 && dist < lrange && dist > 1e-4) {
            let pl = to_light / dist;
            let spot_dir = scene.point_lights_dir_cos_outer[li].xyz;
            let cos_outer = scene.point_lights_dir_cos_outer[li].w;
            let cos_inner = scene.point_lights_spot_params[li].x;
            var spot_atten = 1.0;
            if (cos_outer > -0.5) {
                spot_atten = smoothstep(cos_outer, cos_inner, dot(-pl, spot_dir));
            }
            let ph = normalize(v + pl);
            let pn_dot_l = max(dot(n, pl), 0.0);
            let pn_dot_h = max(dot(n, ph), 0.0);
            let pv_dot_h = max(dot(v, ph), 0.0);
            let ratio = dist / lrange;
            let r2 = ratio * ratio;
            let window = max(1.0 - r2 * r2, 0.0);
            let atten = ((window * window) / (dist * dist + 1.0)) * spot_atten;
            let pd = d_ggx(pn_dot_h, a);
            let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
            let pf = f_schlick(pv_dot_h, f0);
            let pspec = (pd * pvis) * pf * energy_comp;
            let pkd = (vec3<f32>(1.0) - pf) * (1.0 - metal);
            let pdiff = pkd * albedo / 3.14159265;
            direct = direct + (pdiff + pspec) * (lcol * lint * atten) * pn_dot_l;
        }
    }

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough, l);
    let f_env = f0 * dfg.x + vec3<f32>(dfg.y);
    let spec_ibl = prefiltered * f_env * energy_comp;

    let irradiance = eval_sh_irradiance(n) * 0.25;
    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ibl = diff_ibl + spec_ibl;
    var color = (direct + ibl) * 0.95 + emissive;
    if (scene.fog_color_density.w > 0.00001) {
        let fog_t = clamp(1.0 - exp(-cam_dist * scene.fog_color_density.w), 0.0, 1.0);
        color = mix(color, scene.fog_color_density.xyz, fog_t);
    }
    if (shading_mode > 0.5) {
        let edge_x = abs(fract(in.world_pos.x * 2.0) - 0.5);
        let edge_y = abs(fract(in.world_pos.y * 2.0) - 0.5);
        let edge_z = abs(fract(in.world_pos.z * 2.0) - 0.5);
        let wire = 1.0 - smoothstep(0.02, 0.05, min(edge_x, min(edge_y, edge_z)));
        color = mix(color * 0.35, vec3<f32>(0.35, 0.78, 1.0), wire);
    }

    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
"#;

pub const PBR_TEXTURED_WGSL: &str = r#"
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

struct MaterialUniform {
    albedo_tint: vec4<f32>,
    emission_color_strength: vec4<f32>,
    tex_flags: vec4<f32>,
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

@group(1) @binding(0)
var<uniform> material: MaterialUniform;

@group(1) @binding(1)
var mat_sampler: sampler;

@group(1) @binding(2)
var albedo_tex: texture_2d<f32>;

@group(1) @binding(3)
var emission_tex: texture_2d<f32>;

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

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-6);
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
    let zenith = vec3<f32>(0.08, 0.22, 0.58);
    let horizon = vec3<f32>(0.76, 0.78, 0.84);
    let ground = vec3<f32>(0.09, 0.09, 0.10);

    let blur = roughness * roughness;
    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.45, 1.1, blur)));
    let down_col = mix(horizon * 0.28, ground, pow(clamp(-y, 0.0, 1.0), 0.35));
    let blend = smoothstep(-0.08 - blur * 0.35, 0.08 + blur * 0.35, y);
    var env = mix(down_col, up_col, blend);

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let spec_pow = mix(220.0, 4.0, roughness);
    let sun_lobe = pow(sun_dot, spec_pow) * mix(5.5, 0.4, roughness);
    env = env + scene.sun_color.xyz * sun_lobe * 0.38;
    return env;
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

    if (uv.x < 0.01 || uv.x > 0.99 || uv.y < 0.01 || uv.y > 0.99 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }

    let texel = select(1.0 / 2048.0, scene.sun_dir.w, scene.sun_dir.w > 1e-6);
    let bias = max(0.0012 * (1.0 - ndl), 0.0005);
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
    return mix(1.0, raw_vis, horizon_fade);
}

@fragment
fn fs_pbr(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let to_cam = scene.camera_pos.xyz - in.world_pos;
    let cam_dist = length(to_cam);
    let v = to_cam / max(cam_dist, 1e-4);
    let l = normalize(scene.sun_dir.xyz);
    let h = normalize(v + l);

    var albedo = in.base_color * material.albedo_tint.rgb;
    var emissive_sample = vec3<f32>(1.0);
    if (material.tex_flags.x > 0.5 || material.tex_flags.y > 0.5) {
        let mat_uv = compute_surface_uv(in.world_pos, n);
        if (material.tex_flags.x > 0.5) {
            albedo = albedo * textureSampleLevel(albedo_tex, mat_sampler, mat_uv, 0.0).rgb;
        }
        if (material.tex_flags.y > 0.5) {
            emissive_sample = textureSampleLevel(emission_tex, mat_sampler, mat_uv, 0.0).rgb;
        }
    }
    let emission = max(in.emissive, vec3<f32>(0.0)) + max(material.emission_color_strength.rgb, vec3<f32>(0.0)) * max(material.emission_color_strength.w, 0.0) * emissive_sample;
    let rough = clamp(in.roughness, 0.045, 1.0);
    let metal = clamp(in.metallic, 0.0, 1.0);

    let shading_mode = scene.post_params_d.z;
    if (shading_mode > 1.5) {
        return vec4<f32>(max(albedo + emission, vec3<f32>(0.0)), 1.0);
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
    for (var li: u32 = 0u; li < light_count; li = li + 1u) {
        let lpos = scene.point_lights_pos_range[li].xyz;
        let lrange = scene.point_lights_pos_range[li].w;
        let lcol = scene.point_lights_color_int[li].xyz;
        let lint = scene.point_lights_color_int[li].w;
        let to_light = lpos - in.world_pos;
        let dist = length(to_light);
        if (lrange > 0.0 && dist < lrange && dist > 1e-4) {
            let pl = to_light / dist;
            let spot_dir = scene.point_lights_dir_cos_outer[li].xyz;
            let cos_outer = scene.point_lights_dir_cos_outer[li].w;
            let cos_inner = scene.point_lights_spot_params[li].x;
            var spot_atten = 1.0;
            if (cos_outer > -0.5) {
                spot_atten = smoothstep(cos_outer, cos_inner, dot(-pl, spot_dir));
            }
            let ph = normalize(v + pl);
            let pn_dot_l = max(dot(n, pl), 0.0);
            let pn_dot_h = max(dot(n, ph), 0.0);
            let pv_dot_h = max(dot(v, ph), 0.0);
            let ratio = dist / lrange;
            let r2 = ratio * ratio;
            let window = max(1.0 - r2 * r2, 0.0);
            let atten = ((window * window) / (dist * dist + 1.0)) * spot_atten;
            let pd = d_ggx(pn_dot_h, a);
            let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
            let pf = f_schlick(pv_dot_h, f0);
            let pspec = (pd * pvis) * pf * energy_comp;
            let pkd = (vec3<f32>(1.0) - pf) * (1.0 - metal);
            let pdiff = pkd * albedo / 3.14159265;
            direct = direct + (pdiff + pspec) * (lcol * lint * atten) * pn_dot_l;
        }
    }

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough, l);
    let f_env = f0 * dfg.x + vec3<f32>(dfg.y);
    let spec_ibl = prefiltered * f_env * energy_comp;

    let irradiance = eval_sh_irradiance(n) * 0.25;
    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ibl = diff_ibl + spec_ibl;
    var color = (direct + ibl) * 0.95 + emission;
    if (scene.fog_color_density.w > 0.00001) {
        let fog_t = clamp(1.0 - exp(-cam_dist * scene.fog_color_density.w), 0.0, 1.0);
        color = mix(color, scene.fog_color_density.xyz, fog_t);
    }
    if (shading_mode > 0.5) {
        let edge_x = abs(fract(in.world_pos.x * 2.0) - 0.5);
        let edge_y = abs(fract(in.world_pos.y * 2.0) - 0.5);
        let edge_z = abs(fract(in.world_pos.z * 2.0) - 0.5);
        let wire = 1.0 - smoothstep(0.02, 0.05, min(edge_x, min(edge_y, edge_z)));
        color = mix(color * 0.35, vec3<f32>(0.35, 0.78, 1.0), wire);
    }

    return vec4<f32>(max(color, vec3<f32>(0.0)), 1.0);
}
"#;

pub const OUTLINE_WGSL: &str = r#"
struct OutlineUniform {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    outline_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> outline: OutlineUniform;

@vertex
fn vs_outline(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
) -> @builtin(position) vec4<f32> {
    let dist = length(outline.camera_pos.xyz - pos);
    let outline_width = clamp(dist * 0.0085, 0.015, 0.14);
    let n_len = length(normal);
    let n = select(vec3<f32>(0.0, 1.0, 0.0), normal / n_len, n_len > 1e-5);
    let extruded = pos + n * outline_width;
    return outline.view_proj * vec4<f32>(extruded, 1.0);
}

@fragment
fn fs_outline() -> @location(0) vec4<f32> {
    return outline.outline_color;
}
"#;

#[cfg(test)]
mod tests {
    use super::{OUTLINE_WGSL, PBR_TEXTURED_WGSL};
    use crate::compile_wgsl;

    #[test]
    fn naga_compiles_pbr_textured_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(PBR_TEXTURED_WGSL, "vs_pbr", "fs_pbr").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
        assert!(!PBR_TEXTURED_WGSL.contains("material.tex_flags.z"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleLevel(albedo_tex"));
        assert!(PBR_TEXTURED_WGSL.contains("textureSampleLevel(emission_tex"));
    }

    #[test]
    fn naga_compiles_outline_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(OUTLINE_WGSL, "vs_outline", "fs_outline").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
    }
}
