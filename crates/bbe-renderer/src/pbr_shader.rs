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
    point_light_count: vec4<u32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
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
    point_light_count: vec4<u32>,
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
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
};

@vertex
fn vs_pbr(
    @location(0) pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) base_color: vec3<f32>,
    @location(3) metallic: f32,
    @location(4) roughness: f32,
) -> VsOut {
    var out: VsOut;
    out.clip_pos = scene.view_proj * vec4<f32>(pos, 1.0);
    out.world_pos = pos;
    out.normal = normalize(normal);
    out.base_color = base_color;
    out.metallic = metallic;
    out.roughness = roughness;
    return out;
}

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    return a2 / (3.14159265 * d * d + 1e-6);
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let a2 = a * a;
    let ggx_v = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let ggx_l = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / (ggx_v + ggx_l + 1e-6);
}

fn f_schlick(v_dot_h: f32, f0: vec3<f32>) -> vec3<f32> {
    let f = pow(1.0 - v_dot_h, 5.0);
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

fn sample_sky_ibl(dir: vec3<f32>, roughness: f32) -> vec3<f32> {
    let sun_dir = normalize(scene.sun_dir.xyz);
    let y = clamp(dir.y, -1.0, 1.0);
    let zenith = vec3<f32>(0.08, 0.22, 0.58);
    let horizon = vec3<f32>(0.76, 0.78, 0.84);
    let ground = vec3<f32>(0.09, 0.09, 0.10);

    let blur = roughness * roughness;
    let up_col = mix(horizon, zenith, pow(clamp(y, 0.0, 1.0), mix(0.45, 1.1, blur)));
    let down_col = mix(horizon * 0.28, ground, pow(clamp(-y, 0.0, 1.0), 0.35));
    let blend = smoothstep(-0.04 - blur * 0.35, 0.04 + blur * 0.35, y);
    var env = mix(down_col, up_col, blend);

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let spec_pow = mix(220.0, 4.0, roughness);
    let sun_lobe = pow(sun_dot, spec_pow) * mix(5.5, 0.4, roughness);
    env = env + scene.sun_color.xyz * sun_lobe * 0.38;
    return env;
}

fn sample_shadow(world_pos: vec3<f32>, n: vec3<f32>, l: vec3<f32>) -> f32 {
    let horizon_fade = smoothstep(0.03, 0.22, l.y);
    if (horizon_fade <= 0.001) {
        return 1.0;
    }
    let ndl = max(dot(n, l), 0.0);
    let normal_bias = 0.012 * (1.0 - ndl) + 0.004;
    let biased = world_pos + n * normal_bias;
    let light_clip = scene.light_view_proj * vec4<f32>(biased, 1.0);
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z;

    if (uv.x < 0.01 || uv.x > 0.99 || uv.y < 0.01 || uv.y > 0.99 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }

    let texel = 1.0 / 2048.0;
    let bias = max(0.0012 * (1.0 - ndl), 0.0005);
    var vis = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * texel * 1.35;
            let s_depth = textureSample(shadow_tex, shadow_sampler, uv + off);
            if (depth - bias <= s_depth) {
                vis = vis + 1.0;
            }
        }
    }
    let raw_vis = vis / 9.0;
    return mix(1.0, raw_vis, horizon_fade);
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

fn aces_tonemap_srgb(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    let mapped = clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
    return pow(mapped, vec3<f32>(1.0 / 2.2));
}

fn reinhard_tonemap_srgb(x: vec3<f32>) -> vec3<f32> {
    let mapped = x / (x + vec3<f32>(1.0));
    return pow(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(1.0 / 2.2));
}

fn hash12(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let d = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
    return fract((p3.x + p3.y) * p3.z + d);
}

fn apply_post_process(hdr_in: vec3<f32>, frag_xy: vec2<f32>) -> vec3<f32> {
    let tonemap_mode = scene.post_params_a.x;
    let pp_exposure = max(scene.post_params_a.y, 0.05);
    let contrast = scene.post_params_a.z;
    let saturation = scene.post_params_a.w;

    let vig_int = scene.post_params_b.x;
    let vig_smooth = max(scene.post_params_b.y, 0.05);
    let bloom_int = scene.post_params_b.z;
    let bloom_thresh = scene.post_params_b.w;

    let grain_int = scene.post_params_c.y;
    let temp = scene.post_params_c.z;
    let tint = scene.post_params_c.w;

    let chroma = scene.post_params_d.x;
    let frame_t = scene.post_params_d.w;

    var hdr = max(hdr_in, vec3<f32>(0.0)) * pp_exposure;

    if (bloom_int > 0.001) {
        let luma = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let excess = max(luma - bloom_thresh, 0.0);
        let knee = excess / (excess + 0.65);
        hdr = hdr + hdr * (knee * bloom_int * 1.15);
    }

    var col: vec3<f32>;
    if (tonemap_mode > 1.5) {
        col = reinhard_tonemap_srgb(hdr);
    } else if (tonemap_mode > 0.5) {
        col = aces_tonemap_srgb(hdr);
    } else {
        col = agx_tonemap_srgb(hdr);
    }

    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let warm = vec3<f32>(1.0 + temp * 0.22, 1.0 + tint * 0.14, 1.0 - temp * 0.22);
        col = clamp(col * warm, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    col = clamp((col - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let luma_s = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = clamp(mix(vec3<f32>(luma_s), col, saturation), vec3<f32>(0.0), vec3<f32>(1.0));

    let uv = frag_xy * scene.screen_size.zw;
    let centered = uv - vec2<f32>(0.5, 0.5);
    let dist = length(centered) * 1.4142135;

    if (chroma > 0.001) {
        let fringe = dist * chroma * 0.28;
        col = clamp(vec3<f32>(col.r * (1.0 + fringe), col.g, col.b * (1.0 - fringe * 0.7)), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (vig_int > 0.001) {
        let edge_start = clamp(0.85 - vig_smooth * 0.55, 0.15, 0.85);
        let vig = smoothstep(edge_start, 1.15, dist);
        col = col * (1.0 - vig * clamp(vig_int, 0.0, 1.0));
    }

    if (grain_int > 0.001) {
        let n = hash12(frag_xy + vec2<f32>(frame_t * 17.0, frame_t * 31.0)) - 0.5;
        col = clamp(col + vec3<f32>(n * grain_int * 0.16), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return col;
}

@fragment
fn fs_pbr(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(scene.camera_pos.xyz - in.world_pos);
    let l = normalize(scene.sun_dir.xyz);
    let h = normalize(v + l);

    var albedo = in.base_color;
    var rough = clamp(in.roughness, 0.045, 1.0);
    let metal = clamp(in.metallic, 0.0, 1.0);
    let is_ground = in.world_pos.y < 0.005 && abs(n.y) > 0.95;

    if (is_ground) {
        let fx = abs(fract(in.world_pos.x + 0.5) - 0.5);
        let fz = abs(fract(in.world_pos.z + 0.5) - 0.5);
        let line = 1.0 - smoothstep(0.015, 0.032, min(fx, fz));
        let major_x = abs(fract(in.world_pos.x * 0.2 + 0.5) - 0.5);
        let major_z = abs(fract(in.world_pos.z * 0.2 + 0.5) - 0.5);
        let major = 1.0 - smoothstep(0.008, 0.018, min(major_x, major_z));
        let axis_x = 1.0 - smoothstep(0.018, 0.036, abs(in.world_pos.z));
        let axis_z = 1.0 - smoothstep(0.018, 0.036, abs(in.world_pos.x));
        let dist_fade = 1.0 - clamp(length(in.world_pos.xz) / 18.0, 0.0, 1.0);

        var grid_col = vec3<f32>(0.11, 0.12, 0.145);
        grid_col = mix(grid_col, vec3<f32>(0.22, 0.24, 0.28), line * 0.65 * dist_fade);
        grid_col = mix(grid_col, vec3<f32>(0.34, 0.37, 0.43), major * 0.85 * dist_fade);
        grid_col = mix(grid_col, vec3<f32>(0.85, 0.24, 0.24), axis_x * 0.90 * dist_fade);
        grid_col = mix(grid_col, vec3<f32>(0.24, 0.48, 0.92), axis_z * 0.90 * dist_fade);
        albedo = grid_col;
        rough = 0.78;
    }

    let shading_mode = scene.post_params_d.z;
    if (shading_mode > 1.5) {
        return vec4<f32>(apply_post_process(albedo, in.clip_pos.xy), 1.0);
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

    let shadow = sample_shadow(in.world_pos, n, l);
    let sun_radiance = scene.sun_color.xyz * 4.2;
    var direct = (diff_direct + spec_direct) * sun_radiance * n_dot_l * shadow;

    let light_count = min(scene.point_light_count.x, 4u);
    for (var li: u32 = 0u; li < 4u; li = li + 1u) {
        if (li < light_count) {
            let lpos = scene.point_lights_pos_range[li].xyz;
            let lrange = scene.point_lights_pos_range[li].w;
            let lcol = scene.point_lights_color_int[li].xyz;
            let lint = scene.point_lights_color_int[li].w;
            let to_light = lpos - in.world_pos;
            let dist = length(to_light);
            if (lrange > 0.0 && dist < lrange && dist > 1e-4) {
                let pl = to_light / dist;
                let ph = normalize(v + pl);
                let pn_dot_l = max(dot(n, pl), 0.0);
                let pn_dot_h = max(dot(n, ph), 0.0);
                let pv_dot_h = max(dot(v, ph), 0.0);
                let ratio = dist / lrange;
                let r2 = ratio * ratio;
                let window = max(1.0 - r2 * r2, 0.0);
                let atten = (window * window) / (dist * dist + 1.0);
                let pd = d_ggx(pn_dot_h, a);
                let pvis = v_smith_ggx_correlated(n_dot_v, pn_dot_l, a);
                let pf = f_schlick(pv_dot_h, f0);
                let pspec = (pd * pvis) * pf * energy_comp;
                let pkd = (vec3<f32>(1.0) - pf) * (1.0 - metal);
                let pdiff = pkd * albedo / 3.14159265;
                direct = direct + (pdiff + pspec) * (lcol * lint * atten) * pn_dot_l;
            }
        }
    }

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough);
    let f_env = f0 * dfg.x + vec3<f32>(dfg.y);
    let spec_ibl = prefiltered * f_env * energy_comp;

    let irradiance = eval_sh_irradiance(n) * 0.25;
    let kd_ibl = (vec3<f32>(1.0) - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / 3.14159265) * irradiance;

    let ao_strength = clamp(scene.post_params_c.x, 0.0, 2.0);
    let base_ao = clamp(0.45 + 0.55 * clamp(in.world_pos.y * 0.9 + 0.25, 0.0, 1.0), 0.25, 1.0);
    let height_ao = clamp(mix(1.0, base_ao, ao_strength), 0.15, 1.0);
    let ibl = (diff_ibl + spec_ibl) * height_ao;

    var color = direct + ibl;
    if (shading_mode > 0.5 && !is_ground) {
        let edge_x = abs(fract(in.world_pos.x * 2.0) - 0.5);
        let edge_y = abs(fract(in.world_pos.y * 2.0) - 0.5);
        let edge_z = abs(fract(in.world_pos.z * 2.0) - 0.5);
        let wire = 1.0 - smoothstep(0.02, 0.05, min(edge_x, min(edge_y, edge_z)));
        color = mix(color * 0.35, vec3<f32>(0.35, 0.78, 1.0), wire);
    }

    return vec4<f32>(apply_post_process(color * 0.95, in.clip_pos.xy), 1.0);
}
"#;
