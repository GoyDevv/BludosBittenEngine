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
    point_light_count: vec4<u32>,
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
    @location(0) ndc: vec2<f32>,
};

struct GridFsOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

@vertex
fn vs_grid(@builtin(vertex_index) vid: u32) -> GridVsOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var out: GridVsOut;
    let p = verts[vid];
    out.pos = vec4<f32>(p, 0.5, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs_grid(in: GridVsOut) -> GridFsOut {
    let near_w = scene.inv_view_proj * vec4<f32>(in.ndc, 0.0, 1.0);
    let far_w = scene.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
    let near_p = near_w.xyz / near_w.w;
    let far_p = far_w.xyz / far_w.w;

    let denom = far_p.y - near_p.y;
    let valid_denom = abs(denom) > 1e-6;
    let safe_denom = select(1.0, denom, valid_denom);
    let t = -near_p.y / safe_denom;
    let t_clamped = clamp(t, 0.0, 1.0);
    let world_pos = near_p + (far_p - near_p) * t_clamped;

    let coord = world_pos.xz;
    let deriv = max(fwidth(coord), vec2<f32>(1e-4));
    let minor_grid = abs(fract(coord - 0.5) - 0.5) / deriv;
    let minor_line = 1.0 - min(min(minor_grid.x, minor_grid.y), 1.0);

    let coord5 = coord * 0.2;
    let deriv5 = max(fwidth(coord5), vec2<f32>(1e-4));
    let major_grid = abs(fract(coord5 - 0.5) - 0.5) / deriv5;
    let major_line = 1.0 - min(min(major_grid.x, major_grid.y), 1.0);

    let axis_x = 1.0 - clamp(abs(world_pos.z) / max(deriv.y * 1.65, 1e-4), 0.0, 1.0);
    let axis_z = 1.0 - clamp(abs(world_pos.x) / max(deriv.x * 1.65, 1e-4), 0.0, 1.0);

    if (!valid_denom || t <= 0.0 || t >= 1.0) {
        discard;
    }

    let clip = scene.view_proj * vec4<f32>(world_pos, 1.0);
    let frag_depth = clip.z / clip.w;
    if (frag_depth <= 0.0 || frag_depth >= 1.0) {
        discard;
    }

    let cam_vec = world_pos - scene.camera_pos.xyz;
    let cam_dist = length(cam_vec);
    let view_dir = cam_vec / max(cam_dist, 1e-4);
    let dist_fade = exp(-cam_dist * 0.028) * smoothstep(95.0, 10.0, cam_dist);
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
    if (final_alpha < 0.005) {
        discard;
    }

    var out: GridFsOut;
    out.color = vec4<f32>(line_col, final_alpha);
    out.depth = frag_depth;
    return out;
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
    let blend = smoothstep(-0.08 - blur * 0.35, 0.08 + blur * 0.35, y);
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

fn linear_tonemap_srgb(x: vec3<f32>) -> vec3<f32> {
    return clamp(pow(max(x, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2)), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn hash12(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let d = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
    return fract((p3.x + p3.y) * p3.z + d);
}

fn apply_post_process(hdr_in: vec3<f32>, frag_xy: vec2<f32>, cam_dist: f32) -> vec3<f32> {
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
    let sharpen = scene.post_params_d.y;
    let frame_t = scene.post_params_d.w;

    let dof_focus = scene.post_params_e.x;
    let dof_aperture = scene.post_params_e.y;
    let mb_int = scene.post_params_e.z;
    let mb_shutter = scene.post_params_e.w;

    var hdr = max(hdr_in, vec3<f32>(0.0)) * pp_exposure;

    var bloom_lift = vec3<f32>(0.0);
    if (bloom_int > 0.001) {
        let luma = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let excess = max(luma - bloom_thresh * 0.45, 0.0);
        let knee = excess / (excess + 0.45);
        hdr = hdr + hdr * (knee * bloom_int * 1.45);
        bloom_lift = hdr * (knee * bloom_int * 0.24);
    }

    var col: vec3<f32>;
    if (tonemap_mode > 2.5) {
        col = linear_tonemap_srgb(hdr);
    } else if (tonemap_mode > 1.5) {
        col = reinhard_tonemap_srgb(hdr);
    } else if (tonemap_mode > 0.5) {
        col = aces_tonemap_srgb(hdr);
    } else {
        col = agx_tonemap_srgb(hdr);
    }

    col = clamp(col + bloom_lift, vec3<f32>(0.0), vec3<f32>(1.0));

    let gx = dpdx(col);
    let gy = dpdy(col);

    if (dof_aperture > 0.01) {
        let coc = clamp(abs(cam_dist - dof_focus) / max(dof_aperture * 2.2, 0.5), 0.0, 1.0)
            * smoothstep(0.01, 0.25, dof_aperture);
        if (coc > 0.001) {
            let defocus_luma = vec3<f32>(dot(col, vec3<f32>(0.2126, 0.7152, 0.0722)));
            let haze_col = mix(defocus_luma, vec3<f32>(0.52, 0.58, 0.68), 0.35);
            let softened = col - (gx + gy) * (coc * 0.55);
            col = clamp(mix(softened, haze_col, coc * 0.48), vec3<f32>(0.0), vec3<f32>(1.0));
        }
    }

    let vel_speed = scene.camera_velocity.z;
    if (mb_int > 0.001 && vel_speed > 0.0005) {
        let vel_dir = scene.camera_velocity.xy / max(vel_speed, 1e-4);
        let smear = (gx * vel_dir.x + gy * vel_dir.y) * clamp(vel_speed * 22.0, 0.0, 1.5) * (mb_int * mb_shutter * 1.6);
        col = clamp(col - smear, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (sharpen > 0.001) {
        let edge_boost = (gx + gy) * (sharpen * 1.45);
        let luma_sh = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        col = clamp(col + edge_boost + (col - vec3<f32>(luma_sh)) * (sharpen * 0.18), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let warm = vec3<f32>(1.0 + temp * 0.28, 1.0 + tint * 0.18, 1.0 - temp * 0.28);
        col = clamp(col * warm, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    col = clamp((col - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let luma_s = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = clamp(mix(vec3<f32>(luma_s), col, saturation), vec3<f32>(0.0), vec3<f32>(1.0));

    let uv = frag_xy * scene.screen_size.zw;
    let centered = uv - vec2<f32>(0.5, 0.5);
    let dist = length(centered) * 1.4142135;

    if (chroma > 0.001) {
        let r_shift = (gx.r * centered.x + gy.r * centered.y) * (chroma * 16.0);
        let b_shift = (gx.b * centered.x + gy.b * centered.y) * (chroma * 16.0);
        let fringe = dist * chroma * 0.26;
        col = clamp(
            vec3<f32>(
                col.r * (1.0 + fringe) + r_shift,
                col.g,
                col.b * (1.0 - fringe * 0.75) - b_shift
            ),
            vec3<f32>(0.0),
            vec3<f32>(1.0)
        );
    }

    if (vig_int > 0.001) {
        let edge_start = clamp(0.76 - vig_smooth * 0.56, 0.10, 0.78);
        let vig = pow(smoothstep(edge_start, 1.04, dist), 1.15);
        col = col * (1.0 - vig * clamp(vig_int, 0.0, 1.0));
    }

    if (grain_int > 0.001) {
        let n = hash12(frag_xy + vec2<f32>(frame_t * 17.0, frame_t * 31.0)) - 0.5;
        col = clamp(col + vec3<f32>(n * grain_int * 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    return col;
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
    let rough = clamp(in.roughness, 0.045, 1.0);
    let metal = clamp(in.metallic, 0.0, 1.0);

    let shading_mode = scene.post_params_d.z;
    if (shading_mode > 1.5) {
        return vec4<f32>(apply_post_process(albedo, in.clip_pos.xy, cam_dist), 1.0);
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
    let hemi_ao = 0.55 + 0.45 * clamp(n.y * 0.5 + 0.5, 0.0, 1.0);
    let contact_ao = smoothstep(-0.35, 1.35, in.world_pos.y);
    let base_ao = clamp(0.26 + 0.74 * contact_ao * hemi_ao, 0.14, 1.0);
    let ao_factor = clamp(mix(1.0, base_ao, ao_strength), 0.10, 1.0);
    let ibl = (diff_ibl + spec_ibl) * ao_factor;

    var color = direct * mix(1.0, ao_factor, 0.35) + ibl;
    if (shading_mode > 0.5) {
        let edge_x = abs(fract(in.world_pos.x * 2.0) - 0.5);
        let edge_y = abs(fract(in.world_pos.y * 2.0) - 0.5);
        let edge_z = abs(fract(in.world_pos.z * 2.0) - 0.5);
        let wire = 1.0 - smoothstep(0.02, 0.05, min(edge_x, min(edge_y, edge_z)));
        color = mix(color * 0.35, vec3<f32>(0.35, 0.78, 1.0), wire);
    }

    return vec4<f32>(apply_post_process(color * 0.95, in.clip_pos.xy, cam_dist), 1.0);
}
"#;
