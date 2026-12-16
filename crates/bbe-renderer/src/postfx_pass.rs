use ash::vk;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct PostFxUniform {
    pub post_params_a: [f32; 4],
    pub post_params_b: [f32; 4],
    pub post_params_c: [f32; 4],
    pub post_params_d: [f32; 4],
    pub post_params_e: [f32; 4],
    pub camera_velocity: [f32; 4],
    pub viewport_uv_min_max: [f32; 4],
    pub texel_size: [f32; 2],
    pub near_plane: f32,
    pub far_plane: f32,
}

impl Default for PostFxUniform {
    fn default() -> Self {
        Self {
            post_params_a: [0.0, 1.0, 1.0, 1.0],
            post_params_b: [0.0, 0.45, 0.0, 0.9],
            post_params_c: [1.0, 0.0, 0.0, 0.0],
            post_params_d: [0.0, 0.0, 0.0, 0.0],
            post_params_e: [8.0, 0.0, 0.0, 0.5],
            camera_velocity: [0.0, 0.0, 0.0, 0.0],
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            near_plane: 0.1,
            far_plane: 400.0,
        }
    }
}

pub fn is_srgb_format(format: vk::Format) -> bool {
    matches!(
        format,
        vk::Format::R8G8B8A8_SRGB
            | vk::Format::B8G8R8A8_SRGB
            | vk::Format::A8B8G8R8_SRGB_PACK32
    )
}

pub fn select_hdr_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> vk::Format {
    let props = unsafe {
        instance.get_physical_device_format_properties(
            physical_device,
            vk::Format::R16G16B16A16_SFLOAT,
        )
    };
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R16G16B16A16_SFLOAT
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_sampled_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> vk::Format {
    let required =
        vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE;
    for candidate in [
        vk::Format::D32_SFLOAT,
        vk::Format::D32_SFLOAT_S8_UINT,
        vk::Format::D24_UNORM_S8_UINT,
        vk::Format::D16_UNORM,
    ] {
        let props =
            unsafe { instance.get_physical_device_format_properties(physical_device, candidate) };
        if props.optimal_tiling_features.contains(required) {
            return candidate;
        }
    }
    vk::Format::D32_SFLOAT
}

pub const POSTFX_WGSL: &str = r#"
struct PostFxUniform {
    post_params_a: vec4<f32>,
    post_params_b: vec4<f32>,
    post_params_c: vec4<f32>,
    post_params_d: vec4<f32>,
    post_params_e: vec4<f32>,
    camera_velocity: vec4<f32>,
    viewport_uv_min_max: vec4<f32>,
    texel_size: vec2<f32>,
    near_plane: f32,
    far_plane: f32,
};

@group(0) @binding(0)
var t_hdr: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> postfx: PostFxUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_postfx(@builtin(vertex_index) vid: u32) -> VsOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = verts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.local_uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn clamp_vp_uv(uv: vec2<f32>) -> vec2<f32> {
    let half_tx = postfx.texel_size * 0.5;
    let lo = postfx.viewport_uv_min_max.xy + half_tx;
    let hi = max(postfx.viewport_uv_min_max.zw - half_tx, lo);
    return clamp(uv, lo, hi);
}

fn sample_depth_raw(uv: vec2<f32>) -> f32 {
    let clamped = clamp_vp_uv(uv);
    let dims = vec2<f32>(textureDimensions(t_depth));
    let max_coord = max(vec2<i32>(dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let coord = clamp(vec2<i32>(clamped * dims), vec2<i32>(0, 0), max_coord);
    return textureLoad(t_depth, coord, 0).r;
}

fn linearize_depth(raw_d: f32, near_p: f32, far_p: f32, is_ortho: f32) -> f32 {
    let d = clamp(raw_d, 0.0, 1.0);
    if (is_ortho > 0.5) {
        return mix(near_p, far_p, d);
    }
    return (near_p * far_p) / max(far_p - d * (far_p - near_p), 1e-4);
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

fn srgb_channel_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

fn srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(
        srgb_channel_to_linear(c.x),
        srgb_channel_to_linear(c.y),
        srgb_channel_to_linear(c.z)
    );
}

fn hash12(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let d = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
    return fract((p3.x + p3.y) * p3.z + d);
}

@fragment
fn fs_postfx(in: VsOut) -> @location(0) vec4<f32> {
    let tonemap_mode = postfx.post_params_a.x;
    let pp_exposure = max(postfx.post_params_a.y, 0.05);
    let contrast = postfx.post_params_a.z;
    let saturation = postfx.post_params_a.w;

    let vig_int = postfx.post_params_b.x;
    let vig_smooth = max(postfx.post_params_b.y, 0.05);
    let bloom_int = postfx.post_params_b.z;
    let bloom_thresh = postfx.post_params_b.w;

    let grain_int = postfx.post_params_c.y;
    let temp = postfx.post_params_c.z;
    let tint = postfx.post_params_c.w;

    let chroma = postfx.post_params_d.x;
    let sharpen = postfx.post_params_d.y;
    let is_srgb_swapchain = postfx.post_params_d.z;
    let frame_t = postfx.post_params_d.w;

    let dof_focus = postfx.post_params_e.x;
    let dof_aperture = postfx.post_params_e.y;
    let mb_int = postfx.post_params_e.z;
    let mb_shutter = postfx.post_params_e.w;

    let vp_min = postfx.viewport_uv_min_max.xy;
    let vp_max = postfx.viewport_uv_min_max.zw;
    let vp_span = max(vp_max - vp_min, postfx.texel_size);
    let tex_uv = clamp_vp_uv(mix(vp_min, vp_max, in.local_uv));
    let tx = postfx.texel_size;

    let center_raw = textureSampleLevel(t_hdr, s_linear, tex_uv, 0.0).rgb;
    var hdr = center_raw;

    if (dof_focus > 0.0 && dof_aperture > 0.0) {
        let raw_depth = sample_depth_raw(tex_uv);
        let linear_dist = linearize_depth(
            raw_depth,
            postfx.near_plane,
            postfx.far_plane,
            postfx.camera_velocity.w
        );
        let coc = clamp(abs(linear_dist - dof_focus) * dof_aperture * 0.25, 0.0, 1.0) * 6.0;
        if (coc > 0.05) {
            let r = coc * tx;
            var disc_offsets = array<vec2<f32>, 8>(
                vec2<f32>(1.0, 0.0),
                vec2<f32>(0.70710678, 0.70710678),
                vec2<f32>(0.0, 1.0),
                vec2<f32>(-0.70710678, 0.70710678),
                vec2<f32>(-1.0, 0.0),
                vec2<f32>(-0.70710678, -0.70710678),
                vec2<f32>(0.0, -1.0),
                vec2<f32>(0.70710678, -0.70710678)
            );
            var bokeh = center_raw;
            for (var i = 0; i < 8; i = i + 1) {
                let s_uv = clamp_vp_uv(tex_uv + disc_offsets[i] * r);
                bokeh = bokeh + textureSampleLevel(t_hdr, s_linear, s_uv, 0.0).rgb;
            }
            hdr = bokeh / 9.0;
        }
    }

    if (mb_int > 0.001) {
        let vel_dir = clamp(
            postfx.camera_velocity.xy * (mb_int * mb_shutter * 1.5),
            vec2<f32>(-0.08, -0.08),
            vec2<f32>(0.08, 0.08)
        ) * vp_span;
        if (dot(vel_dir, vel_dir) > 1e-10) {
            var mb_acc = hdr;
            let s_m2 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - vel_dir * 1.0), 0.0).rgb;
            let s_m1 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - vel_dir * 0.5), 0.0).rgb;
            let s_p1 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vel_dir * 0.5), 0.0).rgb;
            let s_p2 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vel_dir * 1.0), 0.0).rgb;
            mb_acc = (mb_acc + s_m2 + s_m1 + s_p1 + s_p2) * 0.2;
            hdr = mb_acc;
        }
    }

    if (chroma > 0.001) {
        let centered_vp = in.local_uv - vec2<f32>(0.5, 0.5);
        let shift = centered_vp * (chroma * 0.024) * vp_span;
        let r_sample = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + shift), 0.0).r;
        let b_sample = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - shift), 0.0).b;
        hdr = vec3<f32>(
            max(hdr.r + (r_sample - center_raw.r), 0.0),
            hdr.g,
            max(hdr.b + (b_sample - center_raw.b), 0.0)
        );
    }

    if (bloom_int > 0.001) {
        let b_step = tx * 3.5;
        let b_diag = tx * 5.2;
        var b_offsets = array<vec2<f32>, 9>(
            vec2<f32>(0.0, 0.0),
            vec2<f32>(b_step.x, 0.0),
            vec2<f32>(-b_step.x, 0.0),
            vec2<f32>(0.0, b_step.y),
            vec2<f32>(0.0, -b_step.y),
            vec2<f32>(b_diag.x, b_diag.y),
            vec2<f32>(-b_diag.x, b_diag.y),
            vec2<f32>(b_diag.x, -b_diag.y),
            vec2<f32>(-b_diag.x, -b_diag.y)
        );
        var b_weights = array<f32, 9>(
            0.20, 0.12, 0.12, 0.12, 0.12, 0.08, 0.08, 0.08, 0.08
        );
        var bloom_sum = vec3<f32>(0.0);
        for (var j = 0; j < 9; j = j + 1) {
            let s = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + b_offsets[j]), 0.0).rgb;
            let bright = max(s - vec3<f32>(bloom_thresh), vec3<f32>(0.0));
            bloom_sum = bloom_sum + bright * b_weights[j];
        }
        hdr = hdr + bloom_sum * bloom_int;
    }

    if (sharpen > 0.001) {
        let s_n = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(0.0, -tx.y)), 0.0).rgb;
        let s_s = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(0.0, tx.y)), 0.0).rgb;
        let s_e = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(tx.x, 0.0)), 0.0).rgb;
        let s_w = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(-tx.x, 0.0)), 0.0).rgb;
        let laplacian = 4.0 * center_raw - s_n - s_s - s_e - s_w;
        let min_nb = min(center_raw, min(min(s_n, s_s), min(s_e, s_w)));
        let max_nb = max(center_raw, max(max(s_n, s_s), max(s_e, s_w)));
        let amp = clamp(min(min_nb, vec3<f32>(2.0) - max_nb) / max(max_nb, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
        let weight = sqrt(amp) * sharpen * 0.45;
        hdr = max(hdr + laplacian * weight, vec3<f32>(0.0));
    }

    hdr = max(hdr, vec3<f32>(0.0)) * pp_exposure;

    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let grade = vec3<f32>(1.0 + temp * 0.28, 1.0 + tint * 0.18, 1.0 - temp * 0.28);
        hdr = max(hdr * grade, vec3<f32>(0.0));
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

    col = clamp((col - vec3<f32>(0.5)) * contrast + vec3<f32>(0.5), vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
    col = clamp(mix(vec3<f32>(luma), col, saturation), vec3<f32>(0.0), vec3<f32>(1.0));

    if (vig_int > 0.001) {
        let dist = length(in.local_uv - vec2<f32>(0.5, 0.5)) * 1.4142135;
        let edge_start = clamp(0.76 - vig_smooth * 0.56, 0.10, 0.78);
        let vig = pow(smoothstep(edge_start, 1.04, dist), 1.15);
        col = col * (1.0 - vig * clamp(vig_int, 0.0, 1.0));
    }

    if (grain_int > 0.001) {
        let n = hash12(in.pos.xy + vec2<f32>(frame_t * 17.0, frame_t * 31.0)) - 0.5;
        col = clamp(col + vec3<f32>(n * grain_int * 0.24), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    if (is_srgb_swapchain > 0.5) {
        col = srgb_to_linear(col);
    }

    return vec4<f32>(col, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::{POSTFX_WGSL, PostFxUniform, is_srgb_format};
    use crate::shader::compile_wgsl;
    use ash::vk;

    #[test]
    fn naga_compiles_postfx_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(POSTFX_WGSL, "vs_postfx", "fs_postfx").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));
    }

    #[test]
    fn postfx_uniform_is_std140_aligned_and_srgb_helper_matches_formats() {
        assert_eq!(std::mem::size_of::<PostFxUniform>(), 128);
        assert_eq!(std::mem::size_of::<PostFxUniform>() % 16, 0);
        assert!(is_srgb_format(vk::Format::R8G8B8A8_SRGB));
        assert!(is_srgb_format(vk::Format::B8G8R8A8_SRGB));
        assert!(!is_srgb_format(vk::Format::R8G8B8A8_UNORM));
        assert!(!is_srgb_format(vk::Format::B8G8R8A8_UNORM));
    }
}
