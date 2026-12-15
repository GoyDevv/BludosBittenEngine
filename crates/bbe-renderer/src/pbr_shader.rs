pub const SHADOW_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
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

pub const SKY_WGSL: &str = r#"
struct SceneUniform {
    view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    sun_dir: vec4<f32>,
    sun_color: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

struct SkyOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_sky(@builtin(vertex_index) vid: u32) -> SkyOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    var out: SkyOut;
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

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far_clip = vec4<f32>(in.ndc.x, in.ndc.y, 1.0, 1.0);
    let world_far = scene.inv_view_proj * far_clip;
    let dir = normalize(world_far.xyz / world_far.w - scene.camera_pos.xyz);
    let sun_dir = normalize(scene.sun_dir.xyz);

    let y = clamp(dir.y, -1.0, 1.0);
    let zenith = vec3<f32>(0.05, 0.14, 0.42);
    let horizon = vec3<f32>(0.68, 0.72, 0.80);
    let ground = vec3<f32>(0.06, 0.07, 0.08);

    let up_t = pow(clamp(y, 0.0, 1.0), 0.48);
    let sky_up = mix(horizon, zenith, up_t);
    let down_t = pow(clamp(-y, 0.0, 1.0), 0.45);
    var col = select(mix(horizon * 0.4, ground, down_t), sky_up, y >= 0.0);

    let sun_dot = max(dot(dir, sun_dir), 0.0);
    let mie = pow(sun_dot, 10.0) * 0.35 + pow(sun_dot, 96.0) * 1.2;
    let sun_disk = smoothstep(0.9985, 0.9996, sun_dot) * 12.0;
    col = col + scene.sun_color.xyz * (mie * 0.3 + sun_disk);

    return vec4<f32>(agx_tonemap_srgb(col * 0.85), 1.0);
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
};

@group(0) @binding(0)
var<uniform> scene: SceneUniform;

@group(0) @binding(1)
var shadow_tex: texture_depth_2d;

@group(0) @binding(2)
var shadow_sampler: sampler;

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

fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> vec2<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    return vec2<f32>(-1.04, 1.04) * a004 + r.zw;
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
    let normal_bias = 0.010 * (1.0 - max(dot(n, l), 0.0)) + 0.003;
    let biased = world_pos + n * normal_bias;
    let light_clip = scene.light_view_proj * vec4<f32>(biased, 1.0);
    let ndc = light_clip.xyz / light_clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    let depth = ndc.z;

    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || depth < 0.0 || depth > 1.0) {
        return 1.0;
    }

    let texel = 1.0 / 2048.0;
    var vis = 0.0;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let off = vec2<f32>(f32(dx), f32(dy)) * texel * 1.4;
            let s_depth = textureSample(shadow_tex, shadow_sampler, uv + off);
            if (depth - 0.0006 <= s_depth) {
                vis = vis + 1.0;
            }
        }
    }
    return vis / 9.0;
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

@fragment
fn fs_pbr(in: VsOut) -> @location(0) vec4<f32> {
    let n = normalize(in.normal);
    let v = normalize(scene.camera_pos.xyz - in.world_pos);
    let l = normalize(scene.sun_dir.xyz);
    let h = normalize(v + l);

    var albedo = in.base_color;
    var rough = clamp(in.roughness, 0.045, 1.0);
    let metal = clamp(in.metallic, 0.0, 1.0);

    if (in.world_pos.y < 0.005 && abs(n.y) > 0.95) {
        let gx = floor(in.world_pos.x * 1.0);
        let gz = floor(in.world_pos.z * 1.0);
        let checker = (i32(gx) + i32(gz)) & 1;
        let tile = select(vec3<f32>(0.11, 0.12, 0.14), vec3<f32>(0.22, 0.24, 0.27), checker == 0);
        let dist_fade = clamp(length(in.world_pos.xz) / 14.0, 0.0, 1.0);
        albedo = mix(tile, vec3<f32>(0.16, 0.17, 0.19), dist_fade);
        rough = select(0.62, 0.36, checker == 0);
    }

    let a = rough * rough;
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_l = max(dot(n, l), 0.0);
    let n_dot_h = max(dot(n, h), 0.0);
    let v_dot_h = max(dot(v, h), 0.0);

    let f0 = mix(vec3<f32>(0.04), albedo, metal);
    let dfg = env_brdf_approx(rough, n_dot_v);
    let energy_comp = vec3<f32>(1.0) + f0 * (1.0 / max(dfg.x + dfg.y, 1e-4) - 1.0);

    let d = d_ggx(n_dot_h, a);
    let vis = v_smith_ggx_correlated(n_dot_v, n_dot_l, a);
    let f = f_schlick(v_dot_h, f0);
    let spec_direct = (d * vis) * f * energy_comp;
    let kd = (vec3<f32>(1.0) - f) * (1.0 - metal);
    let diff_direct = kd * albedo / 3.14159265;

    let shadow = sample_shadow(in.world_pos, n, l);
    let sun_radiance = scene.sun_color.xyz * 4.2;
    let direct = (diff_direct + spec_direct) * sun_radiance * n_dot_l * shadow;

    let r_dir = reflect(-v, n);
    let prefiltered = sample_sky_ibl(r_dir, rough);
    let spec_ibl = prefiltered * (f0 * dfg.x + vec3<f32>(dfg.y)) * energy_comp;

    let sky_irrad = vec3<f32>(0.18, 0.28, 0.48);
    let ground_irrad = vec3<f32>(0.10, 0.09, 0.08);
    let hemi = n.y * 0.5 + 0.5;
    let irradiance = mix(ground_irrad, sky_irrad, hemi);
    let diff_ibl = (1.0 - metal) * albedo * irradiance * 0.85;

    let height_ao = clamp(0.40 + 0.60 * clamp(in.world_pos.y * 0.9 + 0.25, 0.0, 1.0), 0.40, 1.0);
    let ibl = (diff_ibl + spec_ibl) * height_ao;

    let color = direct + ibl;
    return vec4<f32>(agx_tonemap_srgb(color * 0.95), 1.0);
}
"#;
