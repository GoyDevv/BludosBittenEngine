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
    pub pre_transform_mat: [f32; 4],
    pub gi_params_a: [f32; 4],
    pub gi_params_b: [f32; 4],
    pub lens_params: [f32; 4],
    pub flare_params: [f32; 4],
    pub grade_gamma: [f32; 4],
    pub grade_gain: [f32; 4],
    pub grade_offset: [f32; 4],
    pub aces_params: [f32; 4],
    pub aces_vig_extra: [f32; 4],
}

impl Default for PostFxUniform {
    fn default() -> Self {
        Self {
            post_params_a: [0.0, 1.0, 1.0, 1.04],
            post_params_b: [0.48, 0.45, 0.08, 1.05],
            post_params_c: [0.50, 0.0, 0.0, 0.0],
            post_params_d: [0.0, 0.0, 0.0, 0.0],
            post_params_e: [8.0, 0.0, 0.0, 0.5],
            camera_velocity: [0.0, 0.0, 0.0, 0.0],
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            near_plane: 0.1,
            far_plane: 400.0,
            pre_transform_mat: [1.0, 0.0, 0.0, 1.0],
            gi_params_a: [0.0, 4.5, 8.0, 1.15],
            gi_params_b: [0.0, 0.25, 0.68, 0.38],
            lens_params: [0.0, 0.0, 0.5, 1.0],
            flare_params: [0.0, 1.2, 6.0, 0.0],
            grade_gamma: [1.0, 1.0, 1.0, 0.0],
            grade_gain: [1.0, 1.0, 1.0, 0.0],
            grade_offset: [0.0, 0.0, 0.0, 0.0],
            aces_params: [0.88, 0.55, 0.26, 0.0],
            aces_vig_extra: [0.04, 0.0, 0.0, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct BloomPassUniform {
    pub src_texel_size: [f32; 2],
    pub threshold: f32,
    pub knee: f32,
    pub viewport_uv_min_max: [f32; 4],
    pub pass_flags: [f32; 4],
}

impl Default for BloomPassUniform {
    fn default() -> Self {
        Self {
            src_texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            threshold: 1.05,
            knee: 0.5,
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            pass_flags: [0.0, 1.0, 0.0, 0.0],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct AoUniform {
    pub viewport_uv_min_max: [f32; 4],
    pub texel_size: [f32; 2],
    pub ao_texel_size: [f32; 2],
    pub proj_params: [f32; 4],
    pub ao_params: [f32; 4],
    pub tuning_params: [f32; 4],
}

impl Default for AoUniform {
    fn default() -> Self {
        let radius = 0.65_f32;
        Self {
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            texel_size: [1.0 / 1280.0, 1.0 / 720.0],
            ao_texel_size: [1.0 / 640.0, 1.0 / 360.0],
            proj_params: [0.1, 400.0, 0.68, 0.38],
            ao_params: [radius, 0.025, 1.45, 0.0],
            tuning_params: [24.0, 0.0025, 0.035, 1.0 / (radius * radius)],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct VolumetricUniform {
    pub inv_view_proj: [[f32; 4]; 4],
    pub light_view_proj: [[f32; 4]; 4],
    pub camera_pos_steps: [f32; 4],
    pub sun_dir_density: [f32; 4],
    pub sun_color_g: [f32; 4],
    pub fog_color_maxdist: [f32; 4],
    pub height_params: [f32; 4],
    pub vol_texel_size: [f32; 4],
    pub near_far_ortho: [f32; 4],
    pub cloud_params_a: [f32; 4],
    pub cloud_params_b: [f32; 4],
    pub cloud_params_c: [f32; 4],
    pub cloud_color_count: [f32; 4],
    pub cloud_reactors: [[f32; 4]; 8],
    pub cloud_reactor_vel: [[f32; 4]; 8],
    pub cloud_volume_count: [f32; 4],
    pub cloud_vol_pos_shape: [[f32; 4]; 8],
    pub cloud_vol_ext_dens: [[f32; 4]; 8],
    pub cloud_vol_color_scale: [[f32; 4]; 8],
    pub cloud_vol_params: [[f32; 4]; 8],
    pub cloud_drift_phase: [f32; 4],
    pub wind_jet_pos_force: [f32; 4],
    pub wind_jet_dir_carve: [f32; 4],
    pub wind_jet_box_extents: [f32; 4],
    pub wind_jet_inv_rot: [f32; 4],
    pub cloud_vol_anim: [[f32; 4]; 8],
}

impl Default for VolumetricUniform {
    fn default() -> Self {
        Self {
            inv_view_proj: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            light_view_proj: [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ],
            camera_pos_steps: [0.0, 2.0, 5.0, 16.0],
            sun_dir_density: [0.4, 0.8, 0.4, 0.035],
            sun_color_g: [1.0, 0.94, 0.82, 0.72],
            fog_color_maxdist: [0.85, 0.90, 0.96, 48.0],
            height_params: [0.0, 0.12, 0.0, 1.0],
            vol_texel_size: [1.0 / 320.0, 1.0 / 180.0, 320.0, 180.0],
            near_far_ortho: [0.1, 400.0, 0.0, 0.0],
            cloud_params_a: [0.0, 0.54, 1.15, 10.0],
            cloud_params_b: [14.0, 0.065, 1.6, 0.0],
            cloud_params_c: [1.0, 0.85, 1.0, 0.25],
            cloud_color_count: [0.96, 0.97, 1.0, 0.0],
            cloud_reactors: [[0.0; 4]; 8],
            cloud_reactor_vel: [[0.0; 4]; 8],
            cloud_volume_count: [0.0; 4],
            cloud_vol_pos_shape: [[0.0; 4]; 8],
            cloud_vol_ext_dens: [[0.0; 4]; 8],
            cloud_vol_color_scale: [[0.0; 4]; 8],
            cloud_vol_params: [[0.0; 4]; 8],
            cloud_drift_phase: [0.0; 4],
            wind_jet_pos_force: [0.0; 4],
            wind_jet_dir_carve: [1.0, 0.0, 0.0, 1.0],
            wind_jet_box_extents: [4.0, 4.0, 4.0, 1.0],
            wind_jet_inv_rot: [0.0, 0.0, 0.0, 1.0],
            cloud_vol_anim: [[0.0, 1.0, 0.0, 1.0]; 8],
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
    prefer_r11g11b10f: bool,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::COLOR_ATTACHMENT_BLEND
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    if prefer_r11g11b10f {
        let props = unsafe {
            instance.get_physical_device_format_properties(
                physical_device,
                vk::Format::B10G11R11_UFLOAT_PACK32,
            )
        };
        if props.optimal_tiling_features.contains(required) {
            return vk::Format::B10G11R11_UFLOAT_PACK32;
        }
    }
    let props = unsafe {
        instance.get_physical_device_format_properties(
            physical_device,
            vk::Format::R16G16B16A16_SFLOAT,
        )
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R16G16B16A16_SFLOAT
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_bloom_hdr_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    prefer_r11g11b10f: bool,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    if prefer_r11g11b10f {
        let props = unsafe {
            instance.get_physical_device_format_properties(
                physical_device,
                vk::Format::B10G11R11_UFLOAT_PACK32,
            )
        };
        if props.optimal_tiling_features.contains(required) {
            return vk::Format::B10G11R11_UFLOAT_PACK32;
        }
    }
    let props = unsafe {
        instance.get_physical_device_format_properties(
            physical_device,
            vk::Format::R16G16B16A16_SFLOAT,
        )
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R16G16B16A16_SFLOAT
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_ao_packed_format(
    instance: &ash::Instance,
    pdev: vk::PhysicalDevice,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    let props = unsafe {
        instance.get_physical_device_format_properties(pdev, vk::Format::R8G8_UNORM)
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R8G8_UNORM
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_ao_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    let props = unsafe {
        instance.get_physical_device_format_properties(physical_device, vk::Format::R8_UNORM)
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R8_UNORM
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_ao_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
) -> vk::Format {
    let required =
        vk::FormatFeatureFlags::COLOR_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE;
    for candidate in [
        vk::Format::R32_SFLOAT,
        vk::Format::R16_SFLOAT,
        vk::Format::R32G32B32A32_SFLOAT,
    ] {
        let props =
            unsafe { instance.get_physical_device_format_properties(physical_device, candidate) };
        if props.optimal_tiling_features.contains(required) {
            return candidate;
        }
    }
    vk::Format::R32_SFLOAT
}

pub fn select_volumetric_format(
    instance: &ash::Instance,
    phys: vk::PhysicalDevice,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::COLOR_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    let props = unsafe {
        instance.get_physical_device_format_properties(phys, vk::Format::R16G16B16A16_SFLOAT)
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::R16G16B16A16_SFLOAT
    } else {
        vk::Format::R8G8B8A8_UNORM
    }
}

pub fn select_sampled_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    prefer_16bit: bool,
) -> vk::Format {
    let required =
        vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT | vk::FormatFeatureFlags::SAMPLED_IMAGE;
    let candidates = if prefer_16bit {
        [
            vk::Format::D16_UNORM,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D32_SFLOAT,
            vk::Format::D32_SFLOAT_S8_UINT,
        ]
    } else {
        [
            vk::Format::D32_SFLOAT,
            vk::Format::D32_SFLOAT_S8_UINT,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D16_UNORM,
        ]
    };
    for candidate in candidates {
        let props =
            unsafe { instance.get_physical_device_format_properties(physical_device, candidate) };
        if props.optimal_tiling_features.contains(required) {
            return candidate;
        }
    }
    vk::Format::D32_SFLOAT
}

pub const BLOOM_DOWN_WGSL: &str = r#"
struct BloomPassUniform {
    src_texel_size: vec2<f32>,
    threshold: f32,
    knee: f32,
    viewport_uv_min_max: vec4<f32>,
    pass_flags: vec4<f32>,
};

@group(0) @binding(0)
var t_src: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var<uniform> bloom: BloomPassUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) vid: u32) -> VsOut {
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

fn soft_threshold(c: vec3<f32>, thresh: f32, k: f32, two_k: f32, inv_4k: f32) -> vec3<f32> {
    let br = max(c.r, max(c.g, c.b));
    let soft = clamp(br - thresh + k, 0.0, two_k);
    let soft_contrib = (soft * soft) * inv_4k;
    let contrib = max(soft_contrib, br - thresh);
    return max(c, vec3<f32>(0.0)) * (contrib / max(br, 1e-5));
}

fn karis_weight(c: vec3<f32>) -> f32 {
    let luma = dot(max(c, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
    return 1.0 / (1.0 + luma);
}

@fragment
fn fs_bloom_down(in: VsOut) -> @location(0) vec4<f32> {
    let use_karis = bloom.pass_flags.x > 0.5;
    let tx = bloom.src_texel_size;
    let half_tx = tx * 0.5;

    var base_uv = in.local_uv;
    var uv_lo = half_tx;
    var uv_hi = max(vec2<f32>(1.0, 1.0) - half_tx, uv_lo);
    if (use_karis) {
        let vp_min = bloom.viewport_uv_min_max.xy;
        let vp_max = bloom.viewport_uv_min_max.zw;
        base_uv = mix(vp_min, vp_max, in.local_uv);
        uv_lo = vp_min + half_tx;
        uv_hi = max(vp_max - half_tx, uv_lo);
    }

    let off = tx;

    if (use_karis) {
        let th = bloom.threshold;
        let k = max(th * bloom.knee, 1e-4);
        let two_k = 2.0 * k;
        let inv_4k = 1.0 / (4.0 * k + 1e-5);

        let t0 = soft_threshold(textureSampleLevel(t_src, s_linear, clamp(base_uv, uv_lo, uv_hi), 0.0).rgb, th, k, two_k, inv_4k);
        let w0 = 0.2 * karis_weight(t0);
        var acc = t0 * w0;
        var w_sum = w0;

        let t1 = soft_threshold(textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(-off.x, -off.y), uv_lo, uv_hi), 0.0).rgb, th, k, two_k, inv_4k);
        let w1 = 0.2 * karis_weight(t1);
        acc = acc + t1 * w1;
        w_sum = w_sum + w1;

        let t2 = soft_threshold(textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(off.x, -off.y), uv_lo, uv_hi), 0.0).rgb, th, k, two_k, inv_4k);
        let w2 = 0.2 * karis_weight(t2);
        acc = acc + t2 * w2;
        w_sum = w_sum + w2;

        let t3 = soft_threshold(textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(-off.x, off.y), uv_lo, uv_hi), 0.0).rgb, th, k, two_k, inv_4k);
        let w3 = 0.2 * karis_weight(t3);
        acc = acc + t3 * w3;
        w_sum = w_sum + w3;

        let t4 = soft_threshold(textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(off.x, off.y), uv_lo, uv_hi), 0.0).rgb, th, k, two_k, inv_4k);
        let w4 = 0.2 * karis_weight(t4);
        acc = acc + t4 * w4;
        w_sum = w_sum + w4;

        return vec4<f32>(max(acc / max(w_sum, 1e-5), vec3<f32>(0.0)), 1.0);
    }

    var res = textureSampleLevel(t_src, s_linear, clamp(base_uv, uv_lo, uv_hi), 0.0).rgb * 0.5;
    res = res + textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(-off.x, -off.y), uv_lo, uv_hi), 0.0).rgb * 0.125;
    res = res + textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(off.x, -off.y), uv_lo, uv_hi), 0.0).rgb * 0.125;
    res = res + textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(-off.x, off.y), uv_lo, uv_hi), 0.0).rgb * 0.125;
    res = res + textureSampleLevel(t_src, s_linear, clamp(base_uv + vec2<f32>(off.x, off.y), uv_lo, uv_hi), 0.0).rgb * 0.125;
    return vec4<f32>(max(res, vec3<f32>(0.0)), 1.0);
}
"#;

pub const BLOOM_UP_WGSL: &str = r#"
struct BloomPassUniform {
    src_texel_size: vec2<f32>,
    threshold: f32,
    knee: f32,
    viewport_uv_min_max: vec4<f32>,
    pass_flags: vec4<f32>,
};

@group(0) @binding(0)
var t_src: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var<uniform> bloom: BloomPassUniform;

@group(0) @binding(3)
var t_base: texture_2d<f32>;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_bloom(@builtin(vertex_index) vid: u32) -> VsOut {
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

@fragment
fn fs_bloom_up(in: VsOut) -> @location(0) vec4<f32> {
    let radius = clamp(bloom.pass_flags.y, 0.5, 2.5);
    let r = bloom.src_texel_size * radius;
    let uv = in.local_uv;
    let lo = vec2<f32>(0.0);
    let hi = vec2<f32>(1.0);

    var tent: vec3<f32>;
    if (bloom.pass_flags.z > 0.5) {
        let hr = r * 0.5;
        let q0 = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(-hr.x, -hr.y), lo, hi), 0.0).rgb;
        let q1 = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(hr.x, -hr.y), lo, hi), 0.0).rgb;
        let q2 = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(-hr.x, hr.y), lo, hi), 0.0).rgb;
        let q3 = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(hr.x, hr.y), lo, hi), 0.0).rgb;
        tent = (q0 + q1 + q2 + q3) * 0.25;
    } else {
        let a = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(-r.x, -r.y), lo, hi), 0.0).rgb;
        let b = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(0.0, -r.y), lo, hi), 0.0).rgb;
        let c = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(r.x, -r.y), lo, hi), 0.0).rgb;
        let d = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(-r.x, 0.0), lo, hi), 0.0).rgb;
        let e = textureSampleLevel(t_src, s_linear, clamp(uv, lo, hi), 0.0).rgb;
        let f = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(r.x, 0.0), lo, hi), 0.0).rgb;
        let g = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(-r.x, r.y), lo, hi), 0.0).rgb;
        let h = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(0.0, r.y), lo, hi), 0.0).rgb;
        let i = textureSampleLevel(t_src, s_linear, clamp(uv + vec2<f32>(r.x, r.y), lo, hi), 0.0).rgb;
        tent = (a + c + g + i) * 0.0625 + (b + d + f + h) * 0.125 + e * 0.25;
    }
    let base = textureSampleLevel(t_base, s_linear, uv, 0.0).rgb;
    return vec4<f32>(max(base + tent, vec3<f32>(0.0)), 1.0);
}
"#;

pub const AO_DEPTH_WGSL: &str = r#"
struct AoUniform {
    viewport_uv_min_max: vec4<f32>,
    texel_size: vec2<f32>,
    ao_texel_size: vec2<f32>,
    proj_params: vec4<f32>,
    ao_params: vec4<f32>,
    tuning_params: vec4<f32>,
};

@group(0) @binding(0)
var t_depth: texture_2d<f32>;

@group(0) @binding(1)
var<uniform> ao: AoUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_ao(@builtin(vertex_index) vid: u32) -> VsOut {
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

@fragment
fn fs_ao_depth(in: VsOut) -> @location(0) vec4<f32> {
    let vp_min = ao.viewport_uv_min_max.xy;
    let vp_max = ao.viewport_uv_min_max.zw;
    let half_tx = ao.texel_size * 0.5;
    let lo = vp_min + half_tx;
    let hi = max(vp_max - half_tx, lo);
    let uv = clamp(mix(vp_min, vp_max, clamp(in.local_uv, vec2<f32>(0.0), vec2<f32>(1.0))), lo, hi);
    let dims = vec2<f32>(textureDimensions(t_depth));
    let max_c = max(vec2<i32>(dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0, 0), max_c);
    let raw_d = clamp(textureLoad(t_depth, coord, 0).r, 0.0, 1.0);
    if (raw_d >= 0.9995) {
        return vec4<f32>(1000000.0, 0.0, 0.0, 1.0);
    }
    let near_p = ao.proj_params.x;
    let far_p = ao.proj_params.y;
    var z_lin = 0.0;
    if (ao.ao_params.w > 0.5) {
        z_lin = mix(near_p, far_p, raw_d);
    } else {
        z_lin = (near_p * far_p) / max(far_p - raw_d * (far_p - near_p), 1e-4);
    }
    return vec4<f32>(z_lin, 0.0, 0.0, 1.0);
}
"#;

pub const GTAO_WGSL: &str = r#"
struct AoUniform {
    viewport_uv_min_max: vec4<f32>,
    texel_size: vec2<f32>,
    ao_texel_size: vec2<f32>,
    proj_params: vec4<f32>,
    ao_params: vec4<f32>,
    tuning_params: vec4<f32>,
};

@group(0) @binding(0)
var t_depth: texture_2d<f32>;

@group(0) @binding(1)
var<uniform> ao: AoUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_ao(@builtin(vertex_index) vid: u32) -> VsOut {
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

fn fast_acos(x_in: f32) -> f32 {
    let x = clamp(x_in, -1.0, 1.0);
    let a = abs(x);
    var res = -0.1565827 * a + 1.5707963;
    res = res * sqrt(max(1.0 - a, 0.0));
    return select(3.14159265 - res, res, x >= 0.0);
}

fn pack_log_depth(z_lin: f32, near_p: f32, far_p: f32) -> f32 {
    let n = max(abs(near_p), 0.01);
    let f = max(abs(far_p), n * 1.001);
    let ratio = max(f / n, 1.001);
    return clamp(log2(max(abs(z_lin), n) / n) / log2(ratio), 0.0, 1.0);
}

fn load_linear_depth_fast(
    c: vec2<i32>,
    ao_to_depth_scale: vec2<f32>,
    ao_to_depth_bias: vec2<f32>,
    min_dc: vec2<i32>,
    max_dc: vec2<i32>,
    near_p: f32,
    far_p: f32,
    near_far: f32,
    far_minus_near: f32,
    is_ortho: bool
) -> f32 {
    let coord = clamp(vec2<i32>(vec2<f32>(c) * ao_to_depth_scale + ao_to_depth_bias), min_dc, max_dc);
    let raw_d = clamp(textureLoad(t_depth, coord, 0).r, 0.0, 1.0);
    if (raw_d >= 0.9995) {
        return 1000000.0;
    }
    if (is_ortho) {
        return mix(near_p, far_p, raw_d);
    }
    return near_far / max(far_p - raw_d * far_minus_near, 1e-4);
}

fn view_pos_from_coord_fast(c: vec2<i32>, z_lin: f32, proj_xy: vec2<f32>, is_ortho: bool) -> vec3<f32> {
    let uv = (vec2<f32>(c) + vec2<f32>(0.5, 0.5)) * ao.ao_texel_size;
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let scale = select(z_lin, 1.0, is_ortho);
    return vec3<f32>(ndc * proj_xy * scale, -z_lin);
}

@fragment
fn fs_gtao(in: VsOut) -> @location(0) vec4<f32> {
    let depth_dims = vec2<f32>(textureDimensions(t_depth));
    let max_dc = max(vec2<i32>(depth_dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let vp_min = ao.viewport_uv_min_max.xy;
    let vp_max = ao.viewport_uv_min_max.zw;
    let vp_span = vp_max - vp_min;
    let half_tx = ao.texel_size * 0.5;
    let lo = vp_min + half_tx;
    let hi = max(vp_max - half_tx, lo);
    let ao_to_depth_scale = vp_span * ao.ao_texel_size * depth_dims;
    let ao_to_depth_bias = (vp_min + vp_span * (ao.ao_texel_size * 0.5)) * depth_dims;
    let min_dc = clamp(vec2<i32>(lo * depth_dims), vec2<i32>(0, 0), max_dc);
    let hi_dc = clamp(vec2<i32>(hi * depth_dims), min_dc, max_dc);
    let near_p = ao.proj_params.x;
    let far_p = ao.proj_params.y;
    let near_far = near_p * far_p;
    let far_minus_near = far_p - near_p;
    let proj_xy = ao.proj_params.zw;
    let is_ortho = ao.ao_params.w > 0.5;
    let ao_dims_f = max(round(vec2<f32>(1.0, 1.0) / max(ao.ao_texel_size, vec2<f32>(1e-5, 1e-5))), vec2<f32>(1.0, 1.0));
    let ao_dims = vec2<i32>(ao_dims_f);
    let max_c = max(ao_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let base_c = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0, 0), max_c);
    let center_z = load_linear_depth_fast(base_c, ao_to_depth_scale, ao_to_depth_bias, min_dc, hi_dc, near_p, far_p, near_far, far_minus_near, is_ortho);
    let p = view_pos_from_coord_fast(base_c, min(center_z, 500000.0), proj_xy, is_ortho);
    let dpx = dpdx(p);
    let dpy = dpdy(p);
    if (center_z > 500000.0) {
        return vec4<f32>(1.0, 1.0, 0.0, 1.0);
    }

    let packed_z = pack_log_depth(center_z, ao.proj_params.x, ao.proj_params.y);
    let view_v = select(normalize(-p), vec3<f32>(0.0, 0.0, 1.0), ao.ao_params.w > 0.5);
    let raw_n = cross(dpy, dpx);
    let n_len2 = dot(raw_n, raw_n);
    var n = view_v;
    if (n_len2 >= 1e-12) {
        n = raw_n * inverseSqrt(n_len2);
        if (dot(n, view_v) < 0.0) {
            n = -n;
        }
    }

    let radius = max(ao.ao_params.x, 0.05);
    let base_bias = clamp(ao.ao_params.y, 0.0, 0.35);
    let power = max(ao.ao_params.z, 0.1);
    let inv_radius2 = select(1.0 / max(radius * radius, 1e-4), ao.tuning_params.w, ao.tuning_params.w > 1e-6);
    let z_abs = max(center_z, 0.15);
    let p_origin = p + n * (z_abs * ao.tuning_params.y + 0.001);
    let eff_bias = clamp(base_bias + z_abs * 0.0012, 0.0, 0.40);

    var screen_radius_uv = vec2<f32>(0.04, 0.04);
    if (ao.ao_params.w > 0.5) {
        screen_radius_uv = vec2<f32>(
            radius / max(ao.proj_params.z * 2.0, 0.2),
            radius / max(ao.proj_params.w * 2.0, 0.2)
        );
    } else {
        screen_radius_uv = vec2<f32>(
            radius / max(ao.proj_params.z * z_abs * 2.0, 0.2),
            radius / max(ao.proj_params.w * z_abs * 2.0, 0.2)
        );
    }
    let max_px = max(ao.tuning_params.x, 4.0);
    let radius_px = clamp(
        screen_radius_uv * ao_dims_f,
        vec2<f32>(2.0, 2.0),
        vec2<f32>(max_px, max_px)
    );

    let ign = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    let j_hash = fract(52.9829189 * fract(dot(in.pos.xy + vec2<f32>(17.0, 31.0), vec2<f32>(0.06711056, 0.00583715))));
    let half_pi = 1.5707963;
    let base_angle = ign * 3.14159265;
    let jitter = j_hash * 0.70 + 0.15;

    var vis_sum = 0.0;
    var weight_sum = 0.0;
    for (var slice = 0; slice < 2; slice = slice + 1) {
        let angle = base_angle + f32(slice) * half_pi;
        let ca = cos(angle);
        let sa = sin(angle);
        let dir_px = vec2<f32>(ca, sa) * radius_px;

        let slice_dir = vec3<f32>(ca, -sa, 0.0);
        let ortho_dir = slice_dir - view_v * dot(slice_dir, view_v);
        let axis_raw = cross(slice_dir, view_v);
        let axis_len2 = dot(axis_raw, axis_raw);
        let axis_v = select(vec3<f32>(0.0, 1.0, 0.0), axis_raw * inverseSqrt(axis_len2), axis_len2 > 1e-8);

        let proj_n = n - axis_v * dot(n, axis_v);
        let proj_n_len = max(length(proj_n), 1e-4);
        let cos_n = clamp(dot(proj_n, view_v) / proj_n_len, -1.0, 1.0);
        let sign_n = select(-1.0, 1.0, dot(proj_n, ortho_dir) >= 0.0);
        let n_angle = sign_n * fast_acos(cos_n);

        var cos_h1 = -1.0;
        var cos_h2 = -1.0;

        for (var step = 1; step <= 4; step = step + 1) {
            let t = (f32(step) - 1.0 + jitter) * 0.25;
            let frac = t * t * 0.70 + t * 0.30;
            let off_px = vec2<i32>(round(dir_px * frac));

            let sc_neg = base_c - off_px;
            if (sc_neg.x >= 0 && sc_neg.x <= max_c.x && sc_neg.y >= 0 && sc_neg.y <= max_c.y && (sc_neg.x != base_c.x || sc_neg.y != base_c.y)) {
                let s_z = load_linear_depth_fast(sc_neg, ao_to_depth_scale, ao_to_depth_bias, min_dc, hi_dc, near_p, far_p, near_far, far_minus_near, is_ortho);
                if (s_z < 500000.0) {
                    let sp = view_pos_from_coord_fast(sc_neg, s_z, proj_xy, is_ortho);
                    let v = sp - p_origin;
                    let dist2 = dot(v, v);
                    if (dist2 > 1e-6) {
                        let inv_d = inverseSqrt(dist2);
                        let norm_d2 = dist2 * inv_radius2;
                        let falloff = clamp(1.0 - norm_d2, 0.0, 1.0);
                        let thickness_w = clamp(1.0 - max(norm_d2 - 0.45, 0.0) * 1.4, 0.0, 1.0);
                        let h_cos = clamp(dot(v * inv_d, view_v) - eff_bias, -1.0, 1.0);
                        let eff_cos = mix(-1.0, h_cos, falloff * thickness_w);
                        cos_h1 = max(cos_h1, eff_cos);
                    }
                }
            }

            let sc_pos = base_c + off_px;
            if (sc_pos.x >= 0 && sc_pos.x <= max_c.x && sc_pos.y >= 0 && sc_pos.y <= max_c.y && (sc_pos.x != base_c.x || sc_pos.y != base_c.y)) {
                let s_z = load_linear_depth_fast(sc_pos, ao_to_depth_scale, ao_to_depth_bias, min_dc, hi_dc, near_p, far_p, near_far, far_minus_near, is_ortho);
                if (s_z < 500000.0) {
                    let sp = view_pos_from_coord_fast(sc_pos, s_z, proj_xy, is_ortho);
                    let v = sp - p_origin;
                    let dist2 = dot(v, v);
                    if (dist2 > 1e-6) {
                        let inv_d = inverseSqrt(dist2);
                        let norm_d2 = dist2 * inv_radius2;
                        let falloff = clamp(1.0 - norm_d2, 0.0, 1.0);
                        let thickness_w = clamp(1.0 - max(norm_d2 - 0.45, 0.0) * 1.4, 0.0, 1.0);
                        let h_cos = clamp(dot(v * inv_d, view_v) - eff_bias, -1.0, 1.0);
                        let eff_cos = mix(-1.0, h_cos, falloff * thickness_w);
                        cos_h2 = max(cos_h2, eff_cos);
                    }
                }
            }
        }

        let h1 = n_angle + max(-fast_acos(cos_h1) - n_angle, -half_pi);
        let h2 = n_angle + min(fast_acos(cos_h2) - n_angle, half_pi);
        let sin_n = sign_n * sqrt(max(1.0 - cos_n * cos_n, 0.0));
        let arc1 = -cos(2.0 * h1 - n_angle) + cos_n + 2.0 * h1 * sin_n;
        let arc2 = -cos(2.0 * h2 - n_angle) + cos_n + 2.0 * h2 * sin_n;
        vis_sum = vis_sum + proj_n_len * 0.25 * (arc1 + arc2);
        weight_sum = weight_sum + proj_n_len * max(cos_n + n_angle * sin_n, 1e-4);
    }

    let raw_ao = clamp(vis_sum / max(weight_sum, 1e-4), 0.0, 1.0);
    var final_ao = raw_ao;
    if (abs(power - 1.5) < 0.002) {
        final_ao = raw_ao * sqrt(raw_ao);
    } else if (abs(power - 1.0) >= 0.002) {
        final_ao = pow(raw_ao, power);
    }
    return vec4<f32>(final_ao, packed_z, 0.0, 1.0);
}
"#;

pub const AO_BLUR_WGSL: &str = r#"
struct AoUniform {
    viewport_uv_min_max: vec4<f32>,
    texel_size: vec2<f32>,
    ao_texel_size: vec2<f32>,
    proj_params: vec4<f32>,
    ao_params: vec4<f32>,
    tuning_params: vec4<f32>,
};

@group(0) @binding(0)
var t_ao: texture_2d<f32>;

@group(0) @binding(1)
var<uniform> u_ao: AoUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_ao(@builtin(vertex_index) vid: u32) -> VsOut {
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

fn bilateral_cross_5tap(pos_xy: vec2<f32>) -> vec4<f32> {
    let ao_dims = vec2<i32>(textureDimensions(t_ao));
    let max_c = max(ao_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let base_c = clamp(vec2<i32>(pos_xy), vec2<i32>(0, 0), max_c);
    let center = textureLoad(t_ao, base_c, 0).rg;
    if (center.g >= 0.995) {
        return vec4<f32>(1.0, center.g, 0.0, 1.0);
    }

    let inv_sigma = 1.0 / max(u_ao.tuning_params.z * 0.65, 0.018);

    var acc = center.r * 0.36;
    var w_sum = 0.36;

    let s0 = textureLoad(t_ao, clamp(base_c + vec2<i32>(1, 0), vec2<i32>(0, 0), max_c), 0).rg;
    let dz0 = abs(s0.g - center.g) * inv_sigma;
    let w0 = 0.16 / (1.0 + dz0 * dz0 * 4.0);
    acc = acc + s0.r * w0;
    w_sum = w_sum + w0;

    let s1 = textureLoad(t_ao, clamp(base_c + vec2<i32>(-1, 0), vec2<i32>(0, 0), max_c), 0).rg;
    let dz1 = abs(s1.g - center.g) * inv_sigma;
    let w1 = 0.16 / (1.0 + dz1 * dz1 * 4.0);
    acc = acc + s1.r * w1;
    w_sum = w_sum + w1;

    let s2 = textureLoad(t_ao, clamp(base_c + vec2<i32>(0, 1), vec2<i32>(0, 0), max_c), 0).rg;
    let dz2 = abs(s2.g - center.g) * inv_sigma;
    let w2 = 0.16 / (1.0 + dz2 * dz2 * 4.0);
    acc = acc + s2.r * w2;
    w_sum = w_sum + w2;

    let s3 = textureLoad(t_ao, clamp(base_c + vec2<i32>(0, -1), vec2<i32>(0, 0), max_c), 0).rg;
    let dz3 = abs(s3.g - center.g) * inv_sigma;
    let w3 = 0.16 / (1.0 + dz3 * dz3 * 4.0);
    acc = acc + s3.r * w3;
    w_sum = w_sum + w3;

    let denoised_ao = clamp(acc / max(w_sum, 1e-4), 0.0, 1.0);
    return vec4<f32>(denoised_ao, center.g, 0.0, 1.0);
}

@fragment
fn fs_ao_blur(in: VsOut) -> @location(0) vec4<f32> {
    return bilateral_cross_5tap(in.pos.xy);
}

@fragment
fn fs_ao_blur_h(in: VsOut) -> @location(0) vec4<f32> {
    return bilateral_cross_5tap(in.pos.xy);
}

@fragment
fn fs_ao_blur_v(in: VsOut) -> @location(0) vec4<f32> {
    return bilateral_cross_5tap(in.pos.xy);
}
"#;

pub const VOLUMETRIC_MARCH_WGSL: &str = r#"
struct VolumetricUniform {
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos_steps: vec4<f32>,
    sun_dir_density: vec4<f32>,
    sun_color_g: vec4<f32>,
    fog_color_maxdist: vec4<f32>,
    height_params: vec4<f32>,
    vol_texel_size: vec4<f32>,
    near_far_ortho: vec4<f32>,
    cloud_params_a: vec4<f32>,
    cloud_params_b: vec4<f32>,
    cloud_params_c: vec4<f32>,
    cloud_color_count: vec4<f32>,
    cloud_reactors: array<vec4<f32>, 8>,
    cloud_reactor_vel: array<vec4<f32>, 8>,
    cloud_volume_count: vec4<f32>,
    cloud_vol_pos_shape: array<vec4<f32>, 8>,
    cloud_vol_ext_dens: array<vec4<f32>, 8>,
    cloud_vol_color_scale: array<vec4<f32>, 8>,
    cloud_vol_params: array<vec4<f32>, 8>,
    cloud_drift_phase: vec4<f32>,
    wind_jet_pos_force: vec4<f32>,
    wind_jet_dir_carve: vec4<f32>,
    wind_jet_box_extents: vec4<f32>,
    wind_jet_inv_rot: vec4<f32>,
    cloud_vol_anim: array<vec4<f32>, 8>,
};

@group(0) @binding(0)
var t_depth: texture_2d<f32>;

@group(0) @binding(1)
var<uniform> vol: VolumetricUniform;

@group(0) @binding(2)
var t_shadow: texture_depth_2d;

@group(0) @binding(3)
var s_shadow: sampler_comparison;

@group(0) @binding(4)
var t_vol_noise: texture_3d<f32>;

@group(0) @binding(5)
var s_vol_noise: sampler;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_vol(@builtin(vertex_index) vid: u32) -> VsOut {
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

fn hg_phase(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let denom = max(1.0 + g2 - 2.0 * g * cos_theta, 0.02);
    return (1.0 - g2) / (12.5663706 * denom * sqrt(denom));
}

fn sample_volumetric_shadow_clip(lclip: vec4<f32>) -> f32 {
    if (lclip.w <= 1e-4) {
        return 1.0;
    }
    let inv_w = 1.0 / lclip.w;
    let ndc_xy = lclip.xy * inv_w;
    let ndc_z = lclip.z * inv_w;
    let suv = vec2<f32>(ndc_xy.x * 0.5 + 0.5, 0.5 - ndc_xy.y * 0.5);
    if (suv.x <= 0.002 || suv.x >= 0.998 || suv.y <= 0.002 || suv.y >= 0.998 || ndc_z <= 0.0 || ndc_z >= 1.0) {
        return 1.0;
    }
    return textureSampleCompareLevel(t_shadow, s_shadow, suv, clamp(ndc_z - 0.0025, 0.0, 1.0));
}

fn sample_vol_lut(p: vec3<f32>) -> vec4<f32> {
    return textureSampleLevel(t_vol_noise, s_vol_noise, p * 0.16, 0.0);
}

fn apply_cloud_reactors(
    p: vec3<f32>,
    base_d: f32,
    detail: f32,
    interact: f32,
    edge_mask: f32,
    max_carve_rad: f32,
) -> f32 {
    let reactor_count = clamp(i32(vol.cloud_color_count.w + 0.5), 0, 8);
    if (interact <= 0.001 || reactor_count <= 0) {
        return base_d;
    }
    var carve_mul = 1.0;
    var rim_add = 0.0;
    for (var k = 0; k < 8; k = k + 1) {
        if (k >= reactor_count) {
            break;
        }
        let r_info = vol.cloud_reactors[k];
        let v_info = vol.cloud_reactor_vel[k];
        let rad = min(max(r_info.w, 0.25), max_carve_rad);
        let to_p = p - r_info.xyz;
        let dist_sq = dot(to_p, to_p);
        let speed_sq = dot(v_info.xyz, v_info.xyz);
        let reach = select(rad * 2.4, min(rad * 2.6 + sqrt(speed_sq) * 0.65, 18.0), speed_sq > 0.0225);
        if (dist_sq > reach * reach) {
            continue;
        }
        let strength = max(v_info.w, 0.0) * interact;
        let dist = sqrt(dist_sq);
        let inner_r = rad * 0.82;
        let outer_r = rad * (1.32 + 0.22 * clamp(strength, 0.0, 2.0));
        let local_carve = smoothstep(inner_r, outer_r, dist);
        carve_mul = carve_mul * mix(1.0, local_carve, clamp(strength, 0.0, 1.0));

        let rim_center = rad * 1.48;
        let rim_w = max(rad * 0.50, 0.25);
        let rim_u = (dist - rim_center) / rim_w;
        let rim_band = exp2(-rim_u * rim_u * 1.44269504);
        rim_add = rim_add + rim_band * 0.72 * clamp(strength, 0.0, 1.8) * (0.45 + 0.55 * detail);

        if (speed_sq > 0.0225) {
            let speed = sqrt(speed_sq);
            let vel_dir = v_info.xyz / speed;
            let wake_len = min(rad * 2.8 + speed * 0.90, 18.0);
            let proj = dot(to_p, -vel_dir);
            if (proj > 0.0 && proj < wake_len) {
                let wake_t = proj / wake_len;
                let perp_v = to_p + vel_dir * proj;
                let perp_dist = length(perp_v);
                let wake_r = rad * mix(1.00, 1.65, wake_t);
                let wake_fade = (1.0 - wake_t) * clamp(speed * 0.35, 0.0, 1.0);
                let core_carve = smoothstep(wake_r * 0.42, wake_r * 1.10, perp_dist);
                carve_mul = carve_mul * mix(1.0, core_carve, wake_fade * clamp(strength, 0.0, 1.0) * 0.95);
                let edge_u = (perp_dist - wake_r * 1.20) / max(wake_r * 0.42, 0.25);
                rim_add = rim_add + exp2(-edge_u * edge_u * 1.44269504) * wake_fade * 0.52 * clamp(strength, 0.0, 1.6);
            }
        }
    }
    return clamp((base_d + rim_add * edge_mask) * carve_mul, 0.0, 1.0);
}

fn sample_cloud_density(p: vec3<f32>, with_detail: bool) -> f32 {
    let base_alt = vol.cloud_params_a.w;
    let thickness = max(vol.cloud_params_b.x, 1.0);
    let h = (p.y - base_alt) / thickness;
    if (h <= 0.0 || h >= 1.0) {
        return 0.0;
    }
    let height_grad = smoothstep(0.0, 0.16, h) * (1.0 - smoothstep(0.58, 1.0, h));
    if (height_grad <= 0.001) {
        return 0.0;
    }

    let scale = max(vol.cloud_params_b.y, 0.005);
    let detail_p = vol.cloud_drift_phase.y;
    let drift = vec3<f32>(vol.cloud_drift_phase.x, detail_p * 0.5, vol.cloud_drift_phase.z);
    let q = (p - drift) * scale;
    let lut0 = sample_vol_lut(q);
    let billow = mix(lut0.r, lut0.b, 0.44);
    let cov = clamp(vol.cloud_params_a.y, 0.05, 0.98);
    let thresh = (1.0 - cov) * 0.72;
    let inv_t = 1.0 / max(1.0 - thresh, 0.12);
    let coarse = (billow * height_grad - thresh) * inv_t;
    if (!with_detail) {
        return clamp(coarse, 0.0, 1.0) * max(vol.cloud_params_a.z, 0.0);
    }
    if (coarse <= -0.18) {
        return 0.0;
    }

    let lut1 = sample_vol_lut(q * 2.15 + vec3<f32>(0.37, detail_p * 0.28, 0.71));
    let n1 = lut0.g * 0.45 + lut1.a * 0.55;
    let combined = billow * 0.68 + n1 * 0.32;
    var d = clamp((combined * height_grad - thresh) * inv_t, 0.0, 1.0);
    if (vol.cloud_color_count.w > 0.5 && vol.cloud_params_c.x > 0.001) {
        d = apply_cloud_reactors(p, d, n1, vol.cloud_params_c.x, height_grad, 22.0);
    }
    return d * max(vol.cloud_params_a.z, 0.0);
}

fn q_rot_vec(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    let t = 2.0 * cross(q.xyz, v);
    return v + q.w * t + cross(q.xyz, t);
}

fn sample_placed_volume_density(
    p: vec3<f32>,
    center: vec3<f32>,
    half_ext: vec3<f32>,
    inv_eff_ext: vec3<f32>,
    shape_mode: f32,
    v_dens: f32,
    v_scale: f32,
    vparams: vec4<f32>,
    vanim: vec4<f32>,
    form_fade: f32,
    thresh: f32,
    inv_thresh: f32,
    wind_active: bool,
    with_detail: bool,
) -> f32 {
    let w_pos = vol.wind_jet_pos_force.xyz;
    let w_force = vol.wind_jet_pos_force.w;
    let w_dir = vol.wind_jet_dir_carve.xyz;
    let w_carve = vol.wind_jet_dir_carve.w;
    let gust_mod = max(vanim.w, 0.2);

    var in_wind = 0.0;
    var perp_d = 9999.0;
    var wind_push = vec3<f32>(0.0);

    if (wind_active) {
        let rel_w = p - w_pos;
        if (vol.wind_jet_box_extents.w > 0.5) {
            let loc_w = q_rot_vec(vol.wind_jet_inv_rot, rel_w);
            let bext = max(vol.wind_jet_box_extents.xyz, vec3<f32>(0.25, 0.25, 0.25));
            let bn = abs(loc_w) / bext;
            let bm = max(bn.x, max(bn.y, bn.z));
            if (bm < 1.0) {
                in_wind = 1.0 - smoothstep(0.68, 1.0, bm);
            }
        } else {
            let wrad = max(vol.wind_jet_box_extents.x, 0.5);
            let wd_len = length(rel_w);
            if (wd_len < wrad) {
                in_wind = 1.0 - smoothstep(wrad * 0.50, wrad, wd_len);
            }
        }

        if (in_wind > 0.005) {
            let along = dot(rel_w, w_dir);
            perp_d = length(rel_w - w_dir * along);
            let push_amt = min(w_force * 0.24 * gust_mod, 5.2) * in_wind;
            wind_push = w_dir * push_amt;
        }
    }

    let p_unpushed = p - wind_push * 0.62;
    let local = (p_unpushed - center) * inv_eff_ext;
    let abs_l = abs(local);
    if (abs_l.x >= 1.0 || abs_l.y >= 1.0 || abs_l.z >= 1.0) {
        return 0.0;
    }

    let swirl_p = vanim.x;
    let lean_h = clamp(local.y * 0.5 + 0.5, 0.0, 1.0);
    let wind_shear = mix(0.30, 1.35, lean_h);
    let p_warped = p - wind_push * wind_shear;
    let rise_v = vec3<f32>(0.0, swirl_p * 0.52, 0.0);
    let drift_a = w_dir * (vanim.z * 0.95 * in_wind * wind_shear) + rise_v;
    let base_scale = max(v_scale, 0.06) * 1.35;
    let q0 = (p_warped - drift_a) * base_scale;

    let lut_a = sample_vol_lut(q0);
    let lut_b = sample_vol_lut(q0 + vec3<f32>(0.37, 0.19, 0.61) - rise_v * 0.28);
    let curl_vec = cross(
        vec3<f32>(lut_a.g - 0.5, lut_a.a - 0.5, lut_a.b - 0.5),
        vec3<f32>(lut_b.r - 0.5, lut_b.g - 0.5, lut_b.a - 0.5)
    );
    let curl_amp = (0.55 + 0.85 * lean_h) * (1.0 + 0.45 * in_wind);
    let q_curl = q0 + curl_vec * curl_amp + vec3<f32>(lut_a.g - 0.5, (lut_b.a - 0.5) * 0.65, lut_b.b - 0.5) * 0.48;

    let shape_disp = (lut_a.r - 0.5) * 0.46 + (lut_b.g - 0.5) * 0.24;
    let softness = clamp(vparams.y, 0.08, 0.95);
    var edge_mask = 1.0;
    if (shape_mode < 0.5) {
        let plume_xz = mix(1.08, 0.82, lean_h);
        let shaped_l = vec3<f32>(local.x * plume_xz, local.y, local.z * plume_xz);
        let rad = sqrt(dot(shaped_l, shaped_l)) - shape_disp * 0.55;
        if (rad >= 1.05) {
            return 0.0;
        }
        edge_mask = 1.0 - smoothstep(max(0.05, 0.92 - softness * 0.88), 1.02, rad);
    } else {
        let m = max(abs_l.x, max(abs_l.y, abs_l.z)) - shape_disp * 0.42;
        if (m >= 1.04) {
            return 0.0;
        }
        edge_mask = 1.0 - smoothstep(max(0.05, 0.92 - softness * 0.88), 1.02, m);
    }
    let bottom_taper = smoothstep(0.0, 0.14, lean_h);
    let top_dissipate = 1.0 - smoothstep(0.76, 1.0, lean_h) * 0.55;
    let box_fade = 1.0 - smoothstep(0.84, 0.99, max(abs_l.x, max(abs_l.y, abs_l.z)));
    edge_mask = edge_mask * box_fade * mix(0.45, 1.0, bottom_taper) * top_dissipate * form_fade;
    if (edge_mask <= 0.002) {
        return 0.0;
    }

    let n0 = lut_a.r;
    var hole_cut = 0.0;
    var rim_boost = 0.0;
    if (in_wind > 0.005 && w_carve > 0.01) {
        let min_ext = min(half_ext.x, min(half_ext.y, half_ext.z));
        let jet_w = min_ext * clamp(0.42 + w_force * 0.028, 0.42, 1.15) * clamp(w_carve, 0.0, 2.5);
        let eff_jet = jet_w * (0.76 + 0.48 * n0) * gust_mod;
        let hole_norm = perp_d / max(eff_jet, 0.15);
        let hole_mask = (1.0 - smoothstep(0.45, 1.12, hole_norm)) * in_wind;
        hole_cut = clamp(hole_mask * clamp(w_force * 0.24 * w_carve, 0.0, 1.0), 0.0, 1.0);
        if (hole_cut >= 0.96) {
            return 0.0;
        }
        let rim_band = smoothstep(0.68, 1.10, hole_norm) * (1.0 - smoothstep(1.10, 1.75, hole_norm));
        rim_boost = rim_band * in_wind * min(w_force * 0.08 * w_carve, 0.95);
    }

    let lut_curl = sample_vol_lut(q_curl * 0.85);
    let macro_billow = mix(lut_a.r, lut_curl.r, 0.52) * 0.62 + mix(lut_b.r, lut_curl.g, 0.45) * 0.38;
    let base_smoke = clamp((macro_billow * edge_mask - thresh * 0.68) * inv_thresh * 1.18, 0.0, 1.0);
    if (!with_detail) {
        let d_c = base_smoke * (1.0 - hole_cut) * (1.0 + rim_boost);
        return d_c * v_dens;
    }
    if (base_smoke <= 0.004) {
        return 0.0;
    }

    let lut1 = sample_vol_lut(q_curl * 2.05 + vec3<f32>(0.29, -swirl_p * 0.24, 0.63));
    let lut2 = sample_vol_lut(q_curl * 4.10 + vec3<f32>(-0.41, -swirl_p * 0.46, 0.17));
    let mid_fbm = mix(lut1.g, lut1.b, 0.52);
    let fine_wisp = mix(lut2.a, lut2.g, 0.55);
    let erosion_noise = 1.0 - (mid_fbm * 0.62 + fine_wisp * 0.38);
    let edge_erode = mix(0.68, 0.22, edge_mask);
    let eroded = clamp((base_smoke - erosion_noise * edge_erode) / max(1.0 - erosion_noise * edge_erode, 0.12), 0.0, 1.0);
    var d = pow(max(eroded, 1e-4), 1.12) * (0.72 + 0.48 * mid_fbm);
    d = d * (1.0 - hole_cut) * (1.0 + rim_boost);
    if (vol.cloud_color_count.w > 0.5 && vparams.w > 0.001) {
        let max_carve = max(max(half_ext.x, max(half_ext.y, half_ext.z)) * 1.15, 0.85);
        d = apply_cloud_reactors(p, d, mid_fbm, vparams.w, edge_mask, max_carve);
    }
    return d * v_dens;
}

fn ray_aabb_hit(ro: vec3<f32>, rd: vec3<f32>, bmin: vec3<f32>, bmax: vec3<f32>) -> vec2<f32> {
    let safe_rd = vec3<f32>(
        select(rd.x, 1e-6, abs(rd.x) < 1e-6),
        select(rd.y, 1e-6, abs(rd.y) < 1e-6),
        select(rd.z, 1e-6, abs(rd.z) < 1e-6)
    );
    let inv_d = vec3<f32>(1.0, 1.0, 1.0) / safe_rd;
    let t0 = (bmin - ro) * inv_d;
    let t1 = (bmax - ro) * inv_d;
    let tmin_v = min(t0, t1);
    let tmax_v = max(t0, t1);
    let t_enter = max(tmin_v.x, max(tmin_v.y, tmin_v.z));
    let t_exit = min(tmax_v.x, min(tmax_v.y, tmax_v.z));
    return vec2<f32>(t_enter, t_exit);
}

fn ray_ellipsoid_hit(ro: vec3<f32>, rd: vec3<f32>, center: vec3<f32>, half_ext: vec3<f32>) -> vec2<f32> {
    let inv_e = vec3<f32>(1.0, 1.0, 1.0) / half_ext;
    let oc = (ro - center) * inv_e;
    let d = rd * inv_e;
    let a = dot(d, d);
    let b = dot(oc, d);
    let c = dot(oc, oc) - 1.0;
    let disc = b * b - a * c;
    if (disc <= 0.0 || a <= 1e-8) {
        return vec2<f32>(1.0, -1.0);
    }
    let s = sqrt(disc);
    let inv_a = 1.0 / a;
    return vec2<f32>((-b - s) * inv_a, (-b + s) * inv_a);
}

@fragment
fn fs_vol_march(in: VsOut) -> @location(0) vec4<f32> {
    let fog_on = vol.sun_dir_density.w > 0.0001;
    let clouds_on = vol.cloud_params_a.x > 0.5 && vol.cloud_params_a.z > 0.0001;
    let vol_count = clamp(i32(vol.cloud_volume_count.x + 0.5), 0, 8);
    if (vol.height_params.x <= 0.5 || (!fog_on && !clouds_on && vol_count == 0)) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }

    let dims = vec2<f32>(textureDimensions(t_depth));
    let max_coord = max(vec2<i32>(dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let uv = clamp(in.local_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0, 0), max_coord);
    let raw_depth = textureLoad(t_depth, coord, 0).r;

    let cam_pos = vol.camera_pos_steps.xyz;
    let max_steps = clamp(i32(vol.camera_pos_steps.w + 0.5), 8, 32);
    let base_density = max(vol.sun_dir_density.w, 0.0);
    let sd_len = length(vol.sun_dir_density.xyz);
    let sun_dir = select(vec3<f32>(0.0, 1.0, 0.0), vol.sun_dir_density.xyz / max(sd_len, 1e-5), sd_len > 1e-5);
    let g = clamp(vol.sun_color_g.w, -0.85, 0.92);
    let max_dist = max(vol.fog_color_maxdist.w, 1.0);
    let height_falloff = max(vol.height_params.y, 0.0);
    let base_height = vol.height_params.z;
    let sun_vis_fade = clamp(vol.height_params.w, 0.0, 1.0);

    let ndc_xy = vec2<f32>(in.local_uv.x * 2.0 - 1.0, 1.0 - in.local_uv.y * 2.0);
    let sample_z = clamp(raw_depth, 0.0001, 0.9999);
    let world_h = vol.inv_view_proj * vec4<f32>(ndc_xy, sample_z, 1.0);
    let safe_w = select(max(world_h.w, 1e-5), min(world_h.w, -1e-5), world_h.w < 0.0);
    let world_p = world_h.xyz / safe_w;
    let ray_vec = world_p - cam_pos;
    let hit_dist = length(ray_vec);
    let rd = ray_vec / max(hit_dist, 1e-4);

    let cos_theta = dot(rd, sun_dir);
    let jitter_xy = in.pos.xy + vec2<f32>(vol.near_far_ortho.w * 5.588238, vol.near_far_ortho.w * 5.588238);
    let jitter = fract(52.9829189 * fract(dot(jitter_xy, vec2<f32>(0.06711056, 0.00583715))));

    var transmittance = 1.0;
    var scattered = vec3<f32>(0.0);

    if (fog_on) {
        let march_dist = min(select(hit_dist, max_dist, raw_depth >= 0.9998), max_dist);
        if (march_dist > 0.05) {
            let phase_sun = mix(0.0795775, hg_phase(cos_theta, g), 0.85) * 4.0 * 3.14159265;
            let step_len = march_dist / f32(max_steps);
            let lclip_origin = vol.light_view_proj * vec4<f32>(cam_pos, 1.0);
            let lclip_step = (vol.light_view_proj * vec4<f32>(rd, 0.0)) * step_len;
            var lclip = lclip_origin + lclip_step * jitter;

            let y_step = rd.y * step_len;
            let y0 = cam_pos.y + y_step * jitter;
            let h_decay_step = exp(-clamp(y_step * height_falloff, -40.0, 40.0));
            var h_exp = exp(-clamp((y0 - base_height) * height_falloff, -40.0, 40.0));
            let neg_step_log2 = -step_len * 1.44269504;

            let sun_col = vol.sun_color_g.rgb * (sun_vis_fade * vol.cloud_volume_count.z);
            let amb_col = vol.fog_color_maxdist.rgb * 0.14;
            let cloud_god_ray_str = vol.cloud_volume_count.y;
            let use_cloud_god_rays = cloud_god_ray_str > 0.001 && clouds_on && sun_dir.y > 0.04;
            let cloud_mid_y = vol.cloud_params_a.w + max(vol.cloud_params_b.x, 1.0) * 0.45;
            let inv_sun_y = 1.0 / max(sun_dir.y, 0.04);
            var t_fog = step_len * jitter;

            for (var i = 0; i < 32; i = i + 1) {
                if (i >= max_steps || transmittance < 0.015) {
                    break;
                }
                let rho = base_density * min(h_exp, 1.0);
                if (rho > 1e-5) {
                    var vis = sample_volumetric_shadow_clip(lclip);
                    if (use_cloud_god_rays) {
                        let p_fog = cam_pos + rd * t_fog;
                        if (p_fog.y < cloud_mid_y) {
                            let t_to_cloud = (cloud_mid_y - p_fog.y) * inv_sun_y;
                            let p_cloud = p_fog + sun_dir * t_to_cloud;
                            let c_occ = sample_cloud_density(p_cloud, false);
                            let c_trans = exp(-c_occ * 3.4 * cloud_god_ray_str);
                            let ray_boost = mix(0.22, 1.38, c_trans);
                            vis = vis * mix(1.0, ray_boost, clamp(cloud_god_ray_str, 0.0, 1.0));
                        }
                    }
                    let in_scatter = (sun_col * (phase_sun * vis) + amb_col) * rho;
                    let step_ext = exp2(rho * neg_step_log2);
                    let integ = (1.0 - step_ext) / max(rho, 1e-5);
                    scattered = scattered + transmittance * in_scatter * integ;
                    transmittance = transmittance * step_ext;
                }
                lclip = lclip + lclip_step;
                t_fog = t_fog + step_len;
                h_exp = clamp(h_exp * h_decay_step, 1e-12, 1e12);
            }
        }
    }

    let cloud_max_dist = clamp(vol.near_far_ortho.y * 0.9, 140.0, 320.0);
    let scene_limit = select(min(hit_dist, cloud_max_dist), cloud_max_dist, raw_depth >= 0.9998);

    if (vol_count > 0 && transmittance > 0.015) {
        let hg_fwd_v = hg_phase(cos_theta, 0.62) * (4.0 * 3.14159265) * 0.34;
        let hg_back_v = hg_phase(cos_theta, -0.22) * (4.0 * 3.14159265) * 0.28;
        let vol_phase = 0.54 + hg_fwd_v + hg_back_v;
        let sun_col_v = vol.sun_color_g.rgb * sun_vis_fade * 1.35;

        for (var vi = 0; vi < 8; vi = vi + 1) {
            if (vi >= vol_count || transmittance < 0.02) {
                break;
            }
            let pos_shape = vol.cloud_vol_pos_shape[vi];
            let ext_dens = vol.cloud_vol_ext_dens[vi];
            let col_scale = vol.cloud_vol_color_scale[vi];
            let vparams = vol.cloud_vol_params[vi];
            let vanim = vol.cloud_vol_anim[vi];
            let form_p = clamp(vanim.y, 0.0, 1.0);
            if (form_p <= 0.005) {
                continue;
            }
            let center = pos_shape.xyz;
            let shape_mode = pos_shape.w;
            let half_ext = max(ext_dens.xyz, vec3<f32>(0.25, 0.25, 0.25));
            let v_dens = max(ext_dens.w, 0.0);

            let w_force = vol.wind_jet_pos_force.w;
            let w_dir = vol.wind_jet_dir_carve.xyz;
            let w_pos = vol.wind_jet_pos_force.xyz;
            var wind_active = false;
            var bound_center = center;
            var bound_ext = half_ext;
            if (w_force > 0.01) {
                let w_reach = length(vol.wind_jet_box_extents.xyz) + length(half_ext) + 2.0;
                let d_wc = center - w_pos;
                if (dot(d_wc, d_wc) <= w_reach * w_reach) {
                    wind_active = true;
                    let spread = min(w_force * 0.16 * max(vanim.w, 0.2), 4.2);
                    bound_center = center + w_dir * (spread * 0.45);
                    bound_ext = half_ext + abs(w_dir) * (spread * 0.65);
                }
            }

            var hit: vec2<f32>;
            if (shape_mode < 0.5) {
                hit = ray_ellipsoid_hit(cam_pos, rd, bound_center, bound_ext);
            } else {
                hit = ray_aabb_hit(cam_pos, rd, bound_center - bound_ext, bound_center + bound_ext);
            }
            let t_s = max(hit.x, 0.05);
            let t_e = min(hit.y, scene_limit);
            if (t_e <= t_s + 0.02) {
                continue;
            }
            let form_ease = smoothstep(0.0, 1.0, form_p);
            let form_rad = mix(0.22, 1.0, form_ease);
            let inv_eff_ext = vec3<f32>(1.0, 1.0, 1.0) / max(half_ext * form_rad, vec3<f32>(0.05, 0.05, 0.05));
            let form_fade = smoothstep(0.0, 0.25, form_p);
            let cov = clamp(vparams.x, 0.05, 0.98);
            let thresh = (1.0 - cov) * 0.52;
            let inv_thresh = 1.0 / max(1.0 - thresh, 0.15);

            let ray_len = t_e - t_s;
            let min_ext = min(half_ext.x, min(half_ext.y, half_ext.z));
            let target_step = max(min_ext * 0.16, 0.14);
            let v_steps = clamp(i32(ceil(ray_len / target_step)), 8, 24);
            let v_step = ray_len / f32(v_steps);
            let v_tint = col_scale.rgb;
            let v_scale = col_scale.w;
            let light_stride = max(min_ext, 0.45) * 0.34;
            let soft_depth_range = clamp(min_ext * 0.35, 0.25, 1.25);

            var v_trans = 1.0;
            var v_scat = vec3<f32>(0.0);
            var t_cur = t_s + v_step * jitter;
            var empty_streak = 0;

            for (var si = 0; si < 24; si = si + 1) {
                if (si >= v_steps || v_trans < 0.02 || t_cur > t_e) {
                    break;
                }
                let p = cam_pos + rd * t_cur;
                let depth_soft = smoothstep(0.0, soft_depth_range, scene_limit - t_cur);
                let rho = sample_placed_volume_density(p, center, half_ext, inv_eff_ext, shape_mode, v_dens, v_scale, vparams, vanim, form_fade, thresh, inv_thresh, wind_active, true) * depth_soft;
                if (rho > 0.004) {
                    empty_streak = 0;
                    let h = clamp(((p.y - center.y) / half_ext.y) * 0.5 + 0.5, 0.0, 1.0);
                    let ls1 = sample_placed_volume_density(
                        p + sun_dir * (light_stride * 0.65),
                        center, half_ext, inv_eff_ext, shape_mode, v_dens, v_scale, vparams, vanim, form_fade, thresh, inv_thresh, wind_active, false
                    );
                    let ls2 = sample_placed_volume_density(
                        p + sun_dir * (light_stride * 1.65),
                        center, half_ext, inv_eff_ext, shape_mode, v_dens, v_scale, vparams, vanim, form_fade, thresh, inv_thresh, wind_active, false
                    );
                    var ls3 = 0.0;
                    if (v_trans >= 0.25) {
                        ls3 = sample_placed_volume_density(
                            p + sun_dir * (light_stride * 3.10),
                            center, half_ext, inv_eff_ext, shape_mode, v_dens, v_scale, vparams, vanim, form_fade, thresh, inv_thresh, wind_active, false
                        );
                    }
                    let shadow_od = (rho * 0.22 + ls1 * 0.42 + ls2 * 0.52 + ls3 * 0.64) * light_stride * 1.35;
                    let beer0 = exp(-shadow_od);
                    let beer1 = exp(-shadow_od * 0.36);
                    let beer2 = exp(-shadow_od * 0.12);
                    let multi = beer0 * 0.60 + beer1 * 0.28 + beer2 * 0.12;
                    let powder = 1.0 - exp(-shadow_od * 2.1);
                    let lclip_v = vol.light_view_proj * vec4<f32>(p, 1.0);
                    let scene_vis = sample_volumetric_shadow_clip(lclip_v);
                    let direct_e = multi * mix(0.62, 1.18, powder) * mix(0.38, 1.0, scene_vis);

                    let smoke_ao = exp(-rho * 1.15);
                    let amb_grad = mix(vec3<f32>(0.18, 0.20, 0.25), vec3<f32>(0.74, 0.78, 0.85), h);
                    let amb_e = amb_grad * (0.28 + 0.72 * smoke_ao) * (0.38 + 0.62 * sun_vis_fade);
                    let sigma = rho * 1.65;
                    let sample_col = v_tint * (sun_col_v * (direct_e * vol_phase) + amb_e);
                    let step_ext = exp(-sigma * v_step);
                    let integ = (1.0 - step_ext) / max(sigma, 1e-5);
                    v_scat = v_scat + v_trans * sample_col * sigma * integ;
                    v_trans = v_trans * step_ext;
                    t_cur = t_cur + v_step;
                } else {
                    empty_streak = empty_streak + 1;
                    t_cur = t_cur + select(v_step, v_step * 1.28, empty_streak >= 2);
                }
            }
            scattered = scattered + transmittance * v_scat;
            transmittance = transmittance * v_trans;
        }
    }

    let standalone_ray_str = vol.cloud_volume_count.y;
    if (clouds_on && standalone_ray_str > 0.001 && sun_dir.y > 0.02 && sun_vis_fade > 0.01 && cos_theta > 0.0) {
        let base_alt_r = vol.cloud_params_a.w;
        let thick_r = max(vol.cloud_params_b.x, 1.0);
        let top_alt_r = base_alt_r + thick_r;
        let cloud_mid_y_r = base_alt_r + thick_r * 0.45;
        let inv_sy_r = 1.0 / max(sun_dir.y, 0.05);
        let ray_end = min(scene_limit, 130.0);
        let depth_fade = smoothstep(3.0, 18.0, ray_end);
        if (depth_fade > 0.001) {
            let r_steps = 8;
            let r_step = (ray_end - 3.0) / f32(r_steps);
            var t_r = 3.0 + r_step * jitter;
            var shaft_sum = 0.0;
            for (var ri = 0; ri < 8; ri = ri + 1) {
                let p_r = cam_pos + rd * t_r;
                let below_cloud = 1.0 - smoothstep(base_alt_r, top_alt_r, p_r.y);
                if (below_cloud > 0.005) {
                    let tc = min(max(cloud_mid_y_r - p_r.y, 0.0) * inv_sy_r, 220.0);
                    let p_c = p_r + sun_dir * tc;
                    let cd = sample_cloud_density(p_c, false);
                    let gap = exp2(-cd * 6.5);
                    let dist_w = 1.0 - smoothstep(0.0, ray_end, t_r) * 0.45;
                    shaft_sum = shaft_sum + gap * dist_w * below_cloud;
                }
                t_r = t_r + r_step;
            }
            let avg_gap = shaft_sum / f32(r_steps);
            let sun_cone = smoothstep(0.0, 0.90, cos_theta);
            let hg_ray = hg_phase(cos_theta, 0.78) * (4.0 * 3.14159265) * 0.24;
            let ray_phase = (0.24 + hg_ray) * (sun_cone * sun_cone);
            let ray_intensity = avg_gap * ray_phase * depth_fade * standalone_ray_str * sun_vis_fade * 0.58;
            let ray_col = vol.sun_color_g.rgb * ray_intensity;
            scattered = scattered + transmittance * ray_col;
        }
    }

    if (clouds_on && transmittance > 0.015) {
        let base_alt = vol.cloud_params_a.w;
        let thickness = max(vol.cloud_params_b.x, 1.0);
        let top_alt = base_alt + thickness;

        var t0 = 0.0;
        var t1 = -1.0;
        if (abs(rd.y) < 1e-4) {
            if (cam_pos.y >= base_alt && cam_pos.y <= top_alt) {
                t0 = 0.05;
                t1 = scene_limit;
            }
        } else {
            let ta = (base_alt - cam_pos.y) / rd.y;
            let tb = (top_alt - cam_pos.y) / rd.y;
            t0 = min(ta, tb);
            t1 = max(ta, tb);
        }

        let t_start = max(t0, 0.05);
        let t_end = min(min(t1, scene_limit), t_start + 130.0);
        if (t_end > t_start + 0.05) {
            let cloud_steps = 14;
            let c_step = (t_end - t_start) / f32(cloud_steps);
            let silver = max(vol.cloud_params_c.y, 0.0);
            let hg_fwd = hg_phase(cos_theta, 0.78) * (4.0 * 3.14159265) * silver * 0.55;
            let hg_back = hg_phase(cos_theta, -0.25) * (4.0 * 3.14159265) * 0.35;
            let cloud_phase = 0.48 + hg_fwd + hg_back;
            let cloud_tint = vol.cloud_color_count.rgb;
            let sun_col_c = vol.sun_color_g.rgb * sun_vis_fade * 1.40;
            let light_probe_dist = thickness * 0.34;

            var c_trans = 1.0;
            var c_scat = vec3<f32>(0.0);
            var t_cur = t_start + c_step * jitter;
            var c_empty = 0;

            for (var ci = 0; ci < 14; ci = ci + 1) {
                if (c_trans < 0.03 || t_cur > t_end) {
                    break;
                }
                let p = cam_pos + rd * t_cur;
                let rho = sample_cloud_density(p, true);
                if (rho > 0.003) {
                    c_empty = 0;
                    let h = clamp((p.y - base_alt) / thickness, 0.0, 1.0);
                    var ls = rho * 0.85;
                    if (c_trans > 0.22) {
                        ls = sample_cloud_density(p + sun_dir * light_probe_dist, false);
                    }
                    let shadow_od = (ls * 0.75 + rho * 0.25) * thickness * 0.36;
                    let e_base = exp2(-shadow_od * 0.4039546);
                    let e2 = e_base * e_base;
                    let beer = e2 * e2;
                    let multi = max(beer, e_base * 0.50);
                    let powder = 1.0 - beer * beer;
                    var scene_vis = 1.0;
                    if (p.y < 24.0) {
                        let lclip_c = vol.light_view_proj * vec4<f32>(p, 1.0);
                        scene_vis = sample_volumetric_shadow_clip(lclip_c);
                    }
                    let direct_e = multi * mix(0.70, 1.0, powder) * mix(0.42, 1.0, scene_vis);

                    let amb_grad = mix(vec3<f32>(0.26, 0.30, 0.38), vec3<f32>(0.82, 0.88, 0.96), h);
                    let amb_e = amb_grad * (0.30 + 0.70 * sun_vis_fade);
                    let dist_fade = 1.0 - smoothstep(cloud_max_dist * 0.72, cloud_max_dist, t_cur);
                    let sigma = rho * 0.26 * dist_fade;
                    if (sigma > 1e-5) {
                        let sample_col = cloud_tint * (sun_col_c * (direct_e * cloud_phase) + amb_e);
                        let step_ext = exp2(-sigma * c_step * 1.44269504);
                        let integ = (1.0 - step_ext) / max(sigma, 1e-5);
                        c_scat = c_scat + c_trans * sample_col * sigma * integ;
                        c_trans = c_trans * step_ext;
                    }
                    t_cur = t_cur + c_step;
                } else {
                    c_empty = c_empty + 1;
                    t_cur = t_cur + select(c_step, c_step * 1.60, c_empty >= 2);
                }
            }

            scattered = scattered + transmittance * c_scat;
            transmittance = transmittance * c_trans;
        }
    }

    return vec4<f32>(scattered, clamp(transmittance, 0.0, 1.0));
}
"#;

pub const VOLUMETRIC_BLUR_WGSL: &str = r#"
struct VolumetricUniform {
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos_steps: vec4<f32>,
    sun_dir_density: vec4<f32>,
    sun_color_g: vec4<f32>,
    fog_color_maxdist: vec4<f32>,
    height_params: vec4<f32>,
    vol_texel_size: vec4<f32>,
    near_far_ortho: vec4<f32>,
    cloud_params_a: vec4<f32>,
    cloud_params_b: vec4<f32>,
    cloud_params_c: vec4<f32>,
    cloud_color_count: vec4<f32>,
    cloud_reactors: array<vec4<f32>, 8>,
    cloud_reactor_vel: array<vec4<f32>, 8>,
    cloud_volume_count: vec4<f32>,
    cloud_vol_pos_shape: array<vec4<f32>, 8>,
    cloud_vol_ext_dens: array<vec4<f32>, 8>,
    cloud_vol_color_scale: array<vec4<f32>, 8>,
    cloud_vol_params: array<vec4<f32>, 8>,
    cloud_drift_phase: vec4<f32>,
    wind_jet_pos_force: vec4<f32>,
    wind_jet_dir_carve: vec4<f32>,
    wind_jet_box_extents: vec4<f32>,
    wind_jet_inv_rot: vec4<f32>,
    cloud_vol_anim: array<vec4<f32>, 8>,
};

@group(0) @binding(0)
var t_vol_raw: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> vol: VolumetricUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local_uv: vec2<f32>,
};

@vertex
fn vs_vol(@builtin(vertex_index) vid: u32) -> VsOut {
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

fn load_linear_depth_hoisted(
    local_uv: vec2<f32>,
    dims: vec2<f32>,
    max_c: vec2<i32>,
    near_p: f32,
    far_p: f32,
    near_far: f32,
    far_minus_near: f32,
    is_ortho: bool,
) -> f32 {
    let uv = clamp(local_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0, 0), max_c);
    let d = clamp(textureLoad(t_depth, coord, 0).r, 0.0, 1.0);
    if (is_ortho) {
        return mix(near_p, far_p, d);
    }
    return near_far / max(far_p - d * far_minus_near, 1e-4);
}

@fragment
fn fs_vol_blur(in: VsOut) -> @location(0) vec4<f32> {
    let vol_dims = vec2<i32>(textureDimensions(t_vol_raw));
    let max_vc = max(vol_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let base_c = clamp(vec2<i32>(in.local_uv * vec2<f32>(vol_dims)), vec2<i32>(0, 0), max_vc);
    let center_vol = textureLoad(t_vol_raw, base_c, 0);
    let depth_dims = vec2<f32>(textureDimensions(t_depth));
    let max_dc = max(vec2<i32>(depth_dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let near_p = vol.near_far_ortho.x;
    let far_p = vol.near_far_ortho.y;
    let near_far = near_p * far_p;
    let far_minus_near = far_p - near_p;
    let is_ortho = vol.near_far_ortho.z > 0.5;
    let center_uv = (vec2<f32>(base_c) + vec2<f32>(0.5, 0.5)) * vol.vol_texel_size.xy;
    let center_z = load_linear_depth_hoisted(center_uv, depth_dims, max_dc, near_p, far_p, near_far, far_minus_near, is_ortho);
    let inv_sigma = 1.0 / max(center_z * 0.12, 0.12);

    var offsets = array<vec2<i32>, 4>(
        vec2<i32>(-1, 0),
        vec2<i32>(1, 0),
        vec2<i32>(0, -1),
        vec2<i32>(0, 1)
    );

    var acc = center_vol * 0.36;
    var w_sum = 0.36;

    for (var i = 0; i < 4; i = i + 1) {
        let sc = clamp(base_c + offsets[i], vec2<i32>(0, 0), max_vc);
        let s_vol = textureLoad(t_vol_raw, sc, 0);
        let s_uv = (vec2<f32>(sc) + vec2<f32>(0.5, 0.5)) * vol.vol_texel_size.xy;
        let s_z = load_linear_depth_hoisted(s_uv, depth_dims, max_dc, near_p, far_p, near_far, far_minus_near, is_ortho);
        let dz = (s_z - center_z) * inv_sigma;
        let w = 0.16 / (1.0 + dz * dz * 3.0);
        acc = acc + s_vol * w;
        w_sum = w_sum + w;
    }

    let res = acc / max(w_sum, 1e-4);
    return vec4<f32>(max(res.rgb, vec3<f32>(0.0)), clamp(res.a, 0.0, 1.0));
}
"#;

pub const POSTFX_FAST_WGSL: &str = r#"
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
    pre_transform_mat: vec4<f32>,
    gi_params_a: vec4<f32>,
    gi_params_b: vec4<f32>,
    lens_params: vec4<f32>,
    flare_params: vec4<f32>,
    grade_gamma: vec4<f32>,
    grade_gain: vec4<f32>,
    grade_offset: vec4<f32>,
    aces_params: vec4<f32>,
    aces_vig_extra: vec4<f32>,
};

@group(0) @binding(0)
var t_hdr: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> postfx: PostFxUniform;

@group(0) @binding(4)
var t_bloom: texture_2d<f32>;

@group(0) @binding(5)
var t_ao: texture_2d<f32>;

struct VolumetricUniform {
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos_steps: vec4<f32>,
    sun_dir_density: vec4<f32>,
    sun_color_g: vec4<f32>,
    fog_color_maxdist: vec4<f32>,
    height_params: vec4<f32>,
    vol_texel_size: vec4<f32>,
    near_far_ortho: vec4<f32>,
    cloud_params_a: vec4<f32>,
    cloud_params_b: vec4<f32>,
    cloud_params_c: vec4<f32>,
    cloud_color_count: vec4<f32>,
    cloud_reactors: array<vec4<f32>, 8>,
    cloud_reactor_vel: array<vec4<f32>, 8>,
    cloud_volume_count: vec4<f32>,
    cloud_vol_pos_shape: array<vec4<f32>, 8>,
    cloud_vol_ext_dens: array<vec4<f32>, 8>,
    cloud_vol_color_scale: array<vec4<f32>, 8>,
    cloud_vol_params: array<vec4<f32>, 8>,
    cloud_drift_phase: vec4<f32>,
    wind_jet_pos_force: vec4<f32>,
    wind_jet_dir_carve: vec4<f32>,
    wind_jet_box_extents: vec4<f32>,
    wind_jet_inv_rot: vec4<f32>,
    cloud_vol_anim: array<vec4<f32>, 8>,
};

@group(0) @binding(6)
var<uniform> vol: VolumetricUniform;

@group(0) @binding(7)
var t_vol: texture_2d<f32>;

fn sample_depth_raw_fast(uv: vec2<f32>) -> f32 {
    let dims = vec2<f32>(textureDimensions(t_depth));
    let max_c = max(vec2<i32>(dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let coord = clamp(vec2<i32>(uv * dims), vec2<i32>(0, 0), max_c);
    return clamp(textureLoad(t_depth, coord, 0).r, 0.0, 1.0);
}

fn linearize_depth_fast(raw_d: f32, near_p: f32, far_p: f32, is_ortho: f32) -> f32 {
    if (is_ortho > 0.5) {
        return mix(near_p, far_p, raw_d);
    }
    return (near_p * far_p) / max(far_p - raw_d * (far_p - near_p), 1e-4);
}

fn upsample_volumetric_fast(local_uv: vec2<f32>, tex_uv: vec2<f32>) -> vec4<f32> {
    let d_dims = vec2<f32>(textureDimensions(t_depth));
    let d_max = max(vec2<i32>(d_dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let raw_c = clamp(textureLoad(t_depth, clamp(vec2<i32>(tex_uv * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let vol_dims = max(vol.vol_texel_size.zw, vec2<f32>(1.0, 1.0));
    let vol_tx = vol.vol_texel_size.xy;
    let f_coord = local_uv * vol_dims - vec2<f32>(0.5, 0.5);
    let base_uv = (floor(f_coord) + vec2<f32>(0.5, 0.5)) * vol_tx;
    let f = clamp(fract(f_coord), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv00 = clamp(base_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let uv10 = clamp(base_uv + vec2<f32>(vol_tx.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv01 = clamp(base_uv + vec2<f32>(0.0, vol_tx.y), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv11 = clamp(base_uv + vol_tx, vec2<f32>(0.0), vec2<f32>(1.0));
    let vp_min = postfx.viewport_uv_min_max.xy;
    let vp_span = postfx.viewport_uv_min_max.zw - vp_min;
    let rd00 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv00) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd10 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv10) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd01 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv01) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd11 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv11) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let raw_diff = max(max(abs(rd00 - raw_c), abs(rd10 - raw_c)), max(abs(rd01 - raw_c), abs(rd11 - raw_c)));
    if (raw_diff < 0.0004) {
        return textureSampleLevel(t_vol, s_linear, local_uv, 0.0);
    }
    let near_p = postfx.near_plane;
    let far_p = postfx.far_plane;
    let is_ortho = postfx.camera_velocity.w;
    let center_z = linearize_depth_fast(raw_c, near_p, far_p, is_ortho);
    let z00 = linearize_depth_fast(rd00, near_p, far_p, is_ortho);
    let z10 = linearize_depth_fast(rd10, near_p, far_p, is_ortho);
    let z01 = linearize_depth_fast(rd01, near_p, far_p, is_ortho);
    let z11 = linearize_depth_fast(rd11, near_p, far_p, is_ortho);
    let max_dz = max(max(abs(z00 - center_z), abs(z10 - center_z)), max(abs(z01 - center_z), abs(z11 - center_z)));
    let edge_thresh = max(center_z * 0.08, 0.15);
    if (max_dz <= edge_thresh) {
        return textureSampleLevel(t_vol, s_linear, local_uv, 0.0);
    }
    let inv_sigma = 1.0 / edge_thresh;
    let d00 = (z00 - center_z) * inv_sigma;
    let d10 = (z10 - center_z) * inv_sigma;
    let d01 = (z01 - center_z) * inv_sigma;
    let d11 = (z11 - center_z) * inv_sigma;
    let w00 = ((1.0 - f.x) * (1.0 - f.y)) / (1.0 + d00 * d00 * 4.0);
    let w10 = (f.x * (1.0 - f.y)) / (1.0 + d10 * d10 * 4.0);
    let w01 = ((1.0 - f.x) * f.y) / (1.0 + d01 * d01 * 4.0);
    let w11 = (f.x * f.y) / (1.0 + d11 * d11 * 4.0);
    let vol_i_dims = vec2<i32>(textureDimensions(t_vol));
    let max_vc = max(vol_i_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let c00 = clamp(vec2<i32>(floor(f_coord)), vec2<i32>(0, 0), max_vc);
    let c10 = clamp(c00 + vec2<i32>(1, 0), vec2<i32>(0, 0), max_vc);
    let c01 = clamp(c00 + vec2<i32>(0, 1), vec2<i32>(0, 0), max_vc);
    let c11 = clamp(c00 + vec2<i32>(1, 1), vec2<i32>(0, 0), max_vc);
    let v00 = textureLoad(t_vol, c00, 0);
    let v10 = textureLoad(t_vol, c10, 0);
    let v01 = textureLoad(t_vol, c01, 0);
    let v11 = textureLoad(t_vol, c11, 0);
    let w_sum = w00 + w10 + w01 + w11;
    if (w_sum <= 1e-4) {
        return v00;
    }
    return (v00 * w00 + v10 * w10 + v01 * w01 + v11 * w11) / w_sum;
}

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
    let m = postfx.pre_transform_mat;
    let rp = vec2<f32>(dot(m.xy, p), dot(m.zw, p));
    var out: VsOut;
    out.pos = vec4<f32>(rp, 0.0, 1.0);
    out.local_uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

fn fast_linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let s1 = sqrt(x);
    let s2 = sqrt(s1);
    let s3 = sqrt(s2);
    return clamp(0.662002687 * s1 + 0.684122060 * s2 - 0.323583601 * s3 - 0.022541147 * x, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn fast_srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return x * (x * (x * 0.305306011 + 0.682171111) + 0.012522878);
}

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    var y = vec3<f32>(15.5) * x + vec3<f32>(-40.14);
    y = y * x + vec3<f32>(31.96);
    y = y * x + vec3<f32>(-6.868);
    y = y * x + vec3<f32>(0.4298);
    y = y * x + vec3<f32>(0.1191);
    return y * x + vec3<f32>(-0.00232);
}

fn agx_punchy_display(color: vec3<f32>, is_srgb_swapchain: f32) -> vec3<f32> {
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
    val = (val - vec3<f32>(min_ev)) * (1.0 / (max_ev - min_ev));
    val = agx_default_contrast_approx(val);
    val = clamp(agx_mat_inv * val, vec3<f32>(0.0), vec3<f32>(1.0));
    if (is_srgb_swapchain > 0.5) {
        return fast_srgb_to_linear(val);
    }
    return val;
}

fn aces_hill_linear(color: vec3<f32>) -> vec3<f32> {
    let aces_input = mat3x3<f32>(
        vec3<f32>(0.59719, 0.07600, 0.02840),
        vec3<f32>(0.35458, 0.90834, 0.13383),
        vec3<f32>(0.04823, 0.01566, 0.83777)
    );
    let aces_output = mat3x3<f32>(
        vec3<f32>(1.60475, -0.10208, -0.00327),
        vec3<f32>(-0.53108, 1.10813, -0.07276),
        vec3<f32>(-0.07367, -0.00605, 1.07602)
    );
    let v = aces_input * max(color, vec3<f32>(0.0));
    let a = v * (v + vec3<f32>(0.0245786)) - vec3<f32>(0.000090537);
    let b = v * (0.983729 * v + vec3<f32>(0.4329510)) + vec3<f32>(0.238081);
    return clamp(aces_output * (a / b), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn khronos_pbr_neutral_linear(color: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.76;
    let desaturation = 0.15;
    var c = max(color, vec3<f32>(0.0));
    let x = min(c.r, min(c.g, c.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    c = c - vec3<f32>(offset);
    let peak = max(c.r, max(c.g, c.b));
    if (peak >= start_compression) {
        let d = 1.0 - start_compression;
        let new_peak = 1.0 - (d * d) / (peak + d - start_compression);
        c = c * (new_peak / peak);
        let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
        c = mix(c, vec3<f32>(new_peak), g);
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn aces_filmic_custom(color: vec3<f32>, slope: f32, toe: f32, shoulder: f32, black_clip: f32, white_clip: f32) -> vec3<f32> {
    let base = aces_hill_linear(color);
    let x = max(color, vec3<f32>(1e-5));
    let log_x = log2(x / vec3<f32>(0.18)) * 0.30103;
    let s = max(slope, 0.2);
    let t = max(toe, 0.1);
    let sh = max(shoulder, 0.05);
    let straight = log_x * s + vec3<f32>(0.18);
    let toe_curve = straight - vec3<f32>(t) * log(vec3<f32>(1.0) + exp(-straight / max(t, 0.05)));
    let shoulder_curve = vec3<f32>(1.0) - vec3<f32>(sh) * log(vec3<f32>(1.0) + exp((vec3<f32>(1.0) - toe_curve) / max(sh, 0.05)));
    let custom = clamp((shoulder_curve - vec3<f32>(black_clip)) / max(1.0 - black_clip - white_clip, 0.1), vec3<f32>(0.0), vec3<f32>(1.0));
    let is_default = abs(slope - 0.88) + abs(toe - 0.55) + abs(shoulder - 0.26) + abs(black_clip) + abs(white_clip - 0.04);
    let blend = clamp(is_default * 4.0, 0.0, 1.0);
    return mix(base, custom, blend);
}

fn apply_grade_and_tonemap(
    hdr_in: vec3<f32>,
    tonemap_mode: f32,
    pp_exposure: f32,
    contrast: f32,
    saturation: f32,
    temp: f32,
    tint: f32,
    is_srgb_swapchain: f32,
) -> vec3<f32> {
    var hdr = max(hdr_in, vec3<f32>(0.0)) * pp_exposure;
    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let grade = vec3<f32>(1.0 + temp * 0.28, 1.0 + tint * 0.18, 1.0 - temp * 0.28);
        hdr = max(hdr * grade, vec3<f32>(0.0));
    }
    let sh_bias = postfx.grade_gamma.w;
    let mid_bias = postfx.grade_gain.w;
    let hi_bias = postfx.grade_offset.w;
    if (abs(sh_bias) > 0.001 || abs(mid_bias) > 0.001 || abs(hi_bias) > 0.001) {
        let l_smh = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let w_sh = 1.0 - smoothstep(0.0, 0.35, l_smh);
        let w_hi = smoothstep(0.45, 1.4, l_smh);
        let w_mid = clamp(1.0 - w_sh - w_hi, 0.0, 1.0);
        let smh_scale = max(1.0 + sh_bias * w_sh * 0.65 + mid_bias * w_mid * 0.55 + hi_bias * w_hi * 0.65, 0.1);
        hdr = max(hdr * smh_scale, vec3<f32>(0.0));
    }
    let g_off = postfx.grade_offset.xyz;
    let g_gain = postfx.grade_gain.xyz;
    let g_gam = max(postfx.grade_gamma.xyz, vec3<f32>(0.2));
    hdr = max(hdr * g_gain + g_off, vec3<f32>(0.0));
    if (abs(g_gam.x - 1.0) > 0.001 || abs(g_gam.y - 1.0) > 0.001 || abs(g_gam.z - 1.0) > 0.001) {
        hdr = pow(max(hdr, vec3<f32>(1e-5)), vec3<f32>(1.0) / g_gam);
    }
    if (abs(contrast - 1.0) > 0.001) {
        hdr = max(
            vec3<f32>(0.18) * pow(max(hdr * 5.5555556, vec3<f32>(1e-5)), vec3<f32>(contrast)),
            vec3<f32>(0.0)
        );
    }
    let vibrance = postfx.flare_params.w;
    if (abs(vibrance) > 0.001) {
        let mx = max(hdr.r, max(hdr.g, hdr.b));
        let mn = min(hdr.r, min(hdr.g, hdr.b));
        let sat_est = (mx - mn) / max(mx, 1e-4);
        let luma_v = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let vib_scale = 1.0 + vibrance * (1.0 - sat_est);
        hdr = max(mix(vec3<f32>(luma_v), hdr, vib_scale), vec3<f32>(0.0));
    }
    if (abs(saturation - 1.0) > 0.001) {
        let luma_lin = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        hdr = max(mix(vec3<f32>(luma_lin), hdr, saturation), vec3<f32>(0.0));
    }

    if (tonemap_mode <= 0.5) {
        return agx_punchy_display(hdr, is_srgb_swapchain);
    }
    var mapped: vec3<f32>;
    if (tonemap_mode <= 1.5) {
        mapped = aces_filmic_custom(
            hdr,
            postfx.aces_params.x,
            postfx.aces_params.y,
            postfx.aces_params.z,
            postfx.aces_params.w,
            postfx.aces_vig_extra.x
        );
    } else if (tonemap_mode <= 2.5) {
        let c = max(hdr, vec3<f32>(0.0));
        mapped = c / (c + vec3<f32>(1.0));
    } else if (tonemap_mode <= 3.5) {
        mapped = clamp(hdr, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        mapped = khronos_pbr_neutral_linear(hdr);
    }
    if (is_srgb_swapchain > 0.5) {
        return mapped;
    }
    return fast_linear_to_srgb(mapped);
}

fn hash12(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let d = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
    return fract((p3.x + p3.y) * p3.z + d);
}

@fragment
fn fs_postfx_fast(in: VsOut) -> @location(0) vec4<f32> {
    let vp_min = postfx.viewport_uv_min_max.xy;
    let vp_max = postfx.viewport_uv_min_max.zw;
    let half_tx = postfx.texel_size * 0.5;
    let lo = vp_min + half_tx;
    let hi = max(vp_max - half_tx, lo);
    let tex_uv = clamp(mix(vp_min, vp_max, in.local_uv), lo, hi);

    var hdr = textureSampleLevel(t_hdr, s_linear, tex_uv, 0.0).rgb;

    let ao_int = postfx.post_params_c.x;
    if (ao_int > 0.001) {
        let ao_val = clamp(textureSampleLevel(t_ao, s_linear, in.local_uv, 0.0).r, 0.0, 1.0);
        let luma = dot(max(hdr, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
        let ao_protect = smoothstep(0.6, 2.2, luma);
        let eff_ao = mix(ao_val, 1.0, ao_protect * 0.65);
        let ao_c = clamp(eff_ao, 0.0, 1.0);
        let ao_p = max(ao_int, 0.0);
        var ao_shaped = ao_c;
        if (abs(ao_p - 0.5) < 0.002) {
            ao_shaped = sqrt(ao_c);
        } else if (abs(ao_p - 1.0) >= 0.002) {
            ao_shaped = pow(ao_c, ao_p);
        }
        hdr = hdr * ao_shaped;
    }

    if (vol.height_params.x > 0.5) {
        let vol_res = upsample_volumetric_fast(in.local_uv, tex_uv);
        hdr = hdr * vol_res.a + vol_res.rgb;
    }

    let bloom_int = postfx.post_params_b.z;
    var bloom_add = vec3<f32>(0.0);
    if (bloom_int > 0.001) {
        bloom_add = max(textureSampleLevel(t_bloom, s_linear, in.local_uv, 0.0).rgb, vec3<f32>(0.0)) * bloom_int;
        hdr = hdr + bloom_add;
    }

    let sharpen = postfx.post_params_d.y;
    if (sharpen > 0.001) {
        let tx = postfx.texel_size;
        let luma_w = vec3<f32>(0.2126, 0.7152, 0.0722);
        let raw_l_c = max(dot(max(hdr, vec3<f32>(0.0)), luma_w), 0.0);
        let l_c = raw_l_c / (1.0 + raw_l_c);
        let rn = max(dot(max(textureSampleLevel(t_hdr, s_linear, clamp(tex_uv + vec2<f32>(0.0, -tx.y), lo, hi), 0.0).rgb + bloom_add, vec3<f32>(0.0)), luma_w), 0.0);
        let rs = max(dot(max(textureSampleLevel(t_hdr, s_linear, clamp(tex_uv + vec2<f32>(0.0, tx.y), lo, hi), 0.0).rgb + bloom_add, vec3<f32>(0.0)), luma_w), 0.0);
        let re = max(dot(max(textureSampleLevel(t_hdr, s_linear, clamp(tex_uv + vec2<f32>(tx.x, 0.0), lo, hi), 0.0).rgb + bloom_add, vec3<f32>(0.0)), luma_w), 0.0);
        let rw = max(dot(max(textureSampleLevel(t_hdr, s_linear, clamp(tex_uv + vec2<f32>(-tx.x, 0.0), lo, hi), 0.0).rgb + bloom_add, vec3<f32>(0.0)), luma_w), 0.0);
        let l_n = rn / (1.0 + rn);
        let l_s = rs / (1.0 + rs);
        let l_e = re / (1.0 + re);
        let l_w = rw / (1.0 + rw);
        let min_l = min(l_c, min(min(l_n, l_s), min(l_e, l_w)));
        let max_l = max(l_c, max(max(l_n, l_s), max(l_e, l_w)));
        let amp = clamp(min(min_l, 1.0 - max_l) / max(max_l, 1e-4), 0.0, 1.0);
        let lobe = -0.1875 * sqrt(amp) * clamp(sharpen, 0.0, 1.0);
        let l_sharp = clamp((lobe * (l_n + l_s + l_e + l_w) + l_c) / (4.0 * lobe + 1.0), 0.0, 0.999);
        let target_raw = l_sharp / max(1.0 - l_sharp, 1e-4);
        let ratio = clamp(target_raw / max(raw_l_c, 1e-4), 0.5, 2.0);
        hdr = max(hdr * ratio, vec3<f32>(0.0));
    }

    var col = apply_grade_and_tonemap(
        hdr,
        postfx.post_params_a.x,
        max(postfx.post_params_a.y, 0.05),
        postfx.post_params_a.z,
        postfx.post_params_a.w,
        postfx.post_params_c.z,
        postfx.post_params_c.w,
        postfx.post_params_d.z
    );

    let vig_int = postfx.post_params_b.x;
    if (vig_int > 0.001) {
        let vp_span = max(vp_max - vp_min, postfx.texel_size);
        let vp_px = vp_span / max(postfx.texel_size, vec2<f32>(1e-6));
        let aspect = vp_px.x / max(vp_px.y, 1.0);
        let centered = (in.local_uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(mix(1.0, aspect, 0.5), 1.0);
        let d = length(centered);
        let soft = clamp(postfx.post_params_b.y, 0.05, 1.0);
        let inner_r = mix(0.18, 0.44, soft);
        let outer_r = inner_r + mix(0.26, 0.62, soft);
        let mask = smoothstep(inner_r, outer_r, d);
        let vi = clamp(vig_int, 0.0, 1.0);
        let v_base = clamp(1.0 - mask * vi * 0.96, 0.0, 1.0);
        let vig = mix(v_base, v_base * v_base, vi * 0.8);
        col = col * vig;
    }

    let grain_int = postfx.post_params_c.y;
    if (grain_int > 0.001) {
        let g_luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let luma_w = 1.0 - smoothstep(0.15, 0.95, g_luma) * 0.65;
        let frame_t = postfx.post_params_d.w;
        let n = hash12(in.pos.xy + vec2<f32>(frame_t * 17.0, frame_t * 31.0)) - 0.5;
        col = clamp(col + vec3<f32>(n * grain_int * 0.16 * luma_w), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let ign_dither = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    col = clamp(col + vec3<f32>((ign_dither - 0.5) / 255.0), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, 1.0);
}
"#;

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
    pre_transform_mat: vec4<f32>,
    gi_params_a: vec4<f32>,
    gi_params_b: vec4<f32>,
    lens_params: vec4<f32>,
    flare_params: vec4<f32>,
    grade_gamma: vec4<f32>,
    grade_gain: vec4<f32>,
    grade_offset: vec4<f32>,
    aces_params: vec4<f32>,
    aces_vig_extra: vec4<f32>,
};

@group(0) @binding(0)
var t_hdr: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> postfx: PostFxUniform;

@group(0) @binding(4)
var t_bloom: texture_2d<f32>;

@group(0) @binding(5)
var t_ao: texture_2d<f32>;

struct VolumetricUniform {
    inv_view_proj: mat4x4<f32>,
    light_view_proj: mat4x4<f32>,
    camera_pos_steps: vec4<f32>,
    sun_dir_density: vec4<f32>,
    sun_color_g: vec4<f32>,
    fog_color_maxdist: vec4<f32>,
    height_params: vec4<f32>,
    vol_texel_size: vec4<f32>,
    near_far_ortho: vec4<f32>,
    cloud_params_a: vec4<f32>,
    cloud_params_b: vec4<f32>,
    cloud_params_c: vec4<f32>,
    cloud_color_count: vec4<f32>,
    cloud_reactors: array<vec4<f32>, 8>,
    cloud_reactor_vel: array<vec4<f32>, 8>,
    cloud_volume_count: vec4<f32>,
    cloud_vol_pos_shape: array<vec4<f32>, 8>,
    cloud_vol_ext_dens: array<vec4<f32>, 8>,
    cloud_vol_color_scale: array<vec4<f32>, 8>,
    cloud_vol_params: array<vec4<f32>, 8>,
    cloud_drift_phase: vec4<f32>,
    wind_jet_pos_force: vec4<f32>,
    wind_jet_dir_carve: vec4<f32>,
    wind_jet_box_extents: vec4<f32>,
    wind_jet_inv_rot: vec4<f32>,
    cloud_vol_anim: array<vec4<f32>, 8>,
};

@group(0) @binding(6)
var<uniform> vol: VolumetricUniform;

@group(0) @binding(7)
var t_vol: texture_2d<f32>;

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
    let m = postfx.pre_transform_mat;
    let rp = vec2<f32>(dot(m.xy, p), dot(m.zw, p));
    var out: VsOut;
    out.pos = vec4<f32>(rp, 0.0, 1.0);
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

fn fast_linear_to_srgb(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    let s1 = sqrt(x);
    let s2 = sqrt(s1);
    let s3 = sqrt(s2);
    return clamp(0.662002687 * s1 + 0.684122060 * s2 - 0.323583601 * s3 - 0.022541147 * x, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn fast_srgb_to_linear(c: vec3<f32>) -> vec3<f32> {
    let x = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    return x * (x * (x * 0.305306011 + 0.682171111) + 0.012522878);
}

fn agx_default_contrast_approx(x: vec3<f32>) -> vec3<f32> {
    var y = vec3<f32>(15.5) * x + vec3<f32>(-40.14);
    y = y * x + vec3<f32>(31.96);
    y = y * x + vec3<f32>(-6.868);
    y = y * x + vec3<f32>(0.4298);
    y = y * x + vec3<f32>(0.1191);
    return y * x + vec3<f32>(-0.00232);
}

fn agx_punchy_display(color: vec3<f32>, is_srgb_swapchain: f32) -> vec3<f32> {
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
    val = (val - vec3<f32>(min_ev)) * (1.0 / (max_ev - min_ev));
    val = agx_default_contrast_approx(val);
    val = clamp(agx_mat_inv * val, vec3<f32>(0.0), vec3<f32>(1.0));
    if (is_srgb_swapchain > 0.5) {
        return fast_srgb_to_linear(val);
    }
    return val;
}

fn aces_hill_linear(color: vec3<f32>) -> vec3<f32> {
    let aces_input = mat3x3<f32>(
        vec3<f32>(0.59719, 0.07600, 0.02840),
        vec3<f32>(0.35458, 0.90834, 0.13383),
        vec3<f32>(0.04823, 0.01566, 0.83777)
    );
    let aces_output = mat3x3<f32>(
        vec3<f32>(1.60475, -0.10208, -0.00327),
        vec3<f32>(-0.53108, 1.10813, -0.07276),
        vec3<f32>(-0.07367, -0.00605, 1.07602)
    );
    let v = aces_input * max(color, vec3<f32>(0.0));
    let a = v * (v + vec3<f32>(0.0245786)) - vec3<f32>(0.000090537);
    let b = v * (0.983729 * v + vec3<f32>(0.4329510)) + vec3<f32>(0.238081);
    return clamp(aces_output * (a / b), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn khronos_pbr_neutral_linear(color: vec3<f32>) -> vec3<f32> {
    let start_compression = 0.76;
    let desaturation = 0.15;
    var c = max(color, vec3<f32>(0.0));
    let x = min(c.r, min(c.g, c.b));
    let offset = select(0.04, x - 6.25 * x * x, x < 0.08);
    c = c - vec3<f32>(offset);
    let peak = max(c.r, max(c.g, c.b));
    if (peak >= start_compression) {
        let d = 1.0 - start_compression;
        let new_peak = 1.0 - (d * d) / (peak + d - start_compression);
        c = c * (new_peak / peak);
        let g = 1.0 - 1.0 / (desaturation * (peak - new_peak) + 1.0);
        c = mix(c, vec3<f32>(new_peak), g);
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn aces_filmic_custom(color: vec3<f32>, slope: f32, toe: f32, shoulder: f32, black_clip: f32, white_clip: f32) -> vec3<f32> {
    let base = aces_hill_linear(color);
    let x = max(color, vec3<f32>(1e-5));
    let log_x = log2(x / vec3<f32>(0.18)) * 0.30103;
    let s = max(slope, 0.2);
    let t = max(toe, 0.1);
    let sh = max(shoulder, 0.05);
    let straight = log_x * s + vec3<f32>(0.18);
    let toe_curve = straight - vec3<f32>(t) * log(vec3<f32>(1.0) + exp(-straight / max(t, 0.05)));
    let shoulder_curve = vec3<f32>(1.0) - vec3<f32>(sh) * log(vec3<f32>(1.0) + exp((vec3<f32>(1.0) - toe_curve) / max(sh, 0.05)));
    let custom = clamp((shoulder_curve - vec3<f32>(black_clip)) / max(1.0 - black_clip - white_clip, 0.1), vec3<f32>(0.0), vec3<f32>(1.0));
    let is_default = abs(slope - 0.88) + abs(toe - 0.55) + abs(shoulder - 0.26) + abs(black_clip) + abs(white_clip - 0.04);
    let blend = clamp(is_default * 4.0, 0.0, 1.0);
    return mix(base, custom, blend);
}

fn apply_grade_and_tonemap(
    hdr_in: vec3<f32>,
    tonemap_mode: f32,
    pp_exposure: f32,
    contrast: f32,
    saturation: f32,
    temp: f32,
    tint: f32,
    is_srgb_swapchain: f32,
) -> vec3<f32> {
    var hdr = max(hdr_in, vec3<f32>(0.0)) * pp_exposure;
    if (abs(temp) > 0.001 || abs(tint) > 0.001) {
        let grade = vec3<f32>(1.0 + temp * 0.28, 1.0 + tint * 0.18, 1.0 - temp * 0.28);
        hdr = max(hdr * grade, vec3<f32>(0.0));
    }
    let sh_bias = postfx.grade_gamma.w;
    let mid_bias = postfx.grade_gain.w;
    let hi_bias = postfx.grade_offset.w;
    if (abs(sh_bias) > 0.001 || abs(mid_bias) > 0.001 || abs(hi_bias) > 0.001) {
        let l_smh = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let w_sh = 1.0 - smoothstep(0.0, 0.35, l_smh);
        let w_hi = smoothstep(0.45, 1.4, l_smh);
        let w_mid = clamp(1.0 - w_sh - w_hi, 0.0, 1.0);
        let smh_scale = max(1.0 + sh_bias * w_sh * 0.65 + mid_bias * w_mid * 0.55 + hi_bias * w_hi * 0.65, 0.1);
        hdr = max(hdr * smh_scale, vec3<f32>(0.0));
    }
    let g_off = postfx.grade_offset.xyz;
    let g_gain = postfx.grade_gain.xyz;
    let g_gam = max(postfx.grade_gamma.xyz, vec3<f32>(0.2));
    hdr = max(hdr * g_gain + g_off, vec3<f32>(0.0));
    if (abs(g_gam.x - 1.0) > 0.001 || abs(g_gam.y - 1.0) > 0.001 || abs(g_gam.z - 1.0) > 0.001) {
        hdr = pow(max(hdr, vec3<f32>(1e-5)), vec3<f32>(1.0) / g_gam);
    }
    if (abs(contrast - 1.0) > 0.001) {
        hdr = max(
            vec3<f32>(0.18) * pow(max(hdr * 5.5555556, vec3<f32>(1e-5)), vec3<f32>(contrast)),
            vec3<f32>(0.0)
        );
    }
    let vibrance = postfx.flare_params.w;
    if (abs(vibrance) > 0.001) {
        let mx = max(hdr.r, max(hdr.g, hdr.b));
        let mn = min(hdr.r, min(hdr.g, hdr.b));
        let sat_est = (mx - mn) / max(mx, 1e-4);
        let luma_v = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        let vib_scale = 1.0 + vibrance * (1.0 - sat_est);
        hdr = max(mix(vec3<f32>(luma_v), hdr, vib_scale), vec3<f32>(0.0));
    }
    if (abs(saturation - 1.0) > 0.001) {
        let luma_lin = dot(hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
        hdr = max(mix(vec3<f32>(luma_lin), hdr, saturation), vec3<f32>(0.0));
    }

    if (tonemap_mode <= 0.5) {
        return agx_punchy_display(hdr, is_srgb_swapchain);
    }
    var mapped: vec3<f32>;
    if (tonemap_mode <= 1.5) {
        mapped = aces_filmic_custom(
            hdr,
            postfx.aces_params.x,
            postfx.aces_params.y,
            postfx.aces_params.z,
            postfx.aces_params.w,
            postfx.aces_vig_extra.x
        );
    } else if (tonemap_mode <= 2.5) {
        let c = max(hdr, vec3<f32>(0.0));
        mapped = c / (c + vec3<f32>(1.0));
    } else if (tonemap_mode <= 3.5) {
        mapped = clamp(hdr, vec3<f32>(0.0), vec3<f32>(1.0));
    } else {
        mapped = khronos_pbr_neutral_linear(hdr);
    }
    if (is_srgb_swapchain > 0.5) {
        return mapped;
    }
    return fast_linear_to_srgb(mapped);
}

fn compressed_luma(c: vec3<f32>) -> f32 {
    let l = max(dot(max(c, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0);
    return l / (1.0 + l);
}

fn hash12(p: vec2<f32>) -> f32 {
    let p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    let d = dot(p3, vec3<f32>(p3.y + 33.33, p3.z + 33.33, p3.x + 33.33));
    return fract((p3.x + p3.y) * p3.z + d);
}

fn upsample_volumetric_fog(local_uv: vec2<f32>, tex_uv: vec2<f32>) -> vec4<f32> {
    let d_dims = vec2<f32>(textureDimensions(t_depth));
    let d_max = max(vec2<i32>(d_dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let raw_c = clamp(textureLoad(t_depth, clamp(vec2<i32>(tex_uv * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let vol_dims = max(vol.vol_texel_size.zw, vec2<f32>(1.0, 1.0));
    let vol_tx = vol.vol_texel_size.xy;
    let f_coord = local_uv * vol_dims - vec2<f32>(0.5, 0.5);
    let base_uv = (floor(f_coord) + vec2<f32>(0.5, 0.5)) * vol_tx;
    let f = clamp(fract(f_coord), vec2<f32>(0.0), vec2<f32>(1.0));

    let uv00 = clamp(base_uv, vec2<f32>(0.0), vec2<f32>(1.0));
    let uv10 = clamp(base_uv + vec2<f32>(vol_tx.x, 0.0), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv01 = clamp(base_uv + vec2<f32>(0.0, vol_tx.y), vec2<f32>(0.0), vec2<f32>(1.0));
    let uv11 = clamp(base_uv + vol_tx, vec2<f32>(0.0), vec2<f32>(1.0));

    let vp_min = postfx.viewport_uv_min_max.xy;
    let vp_span = postfx.viewport_uv_min_max.zw - vp_min;
    let rd00 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv00) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd10 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv10) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd01 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv01) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let rd11 = clamp(textureLoad(t_depth, clamp(vec2<i32>((vp_min + vp_span * uv11) * d_dims), vec2<i32>(0, 0), d_max), 0).r, 0.0, 1.0);
    let raw_diff = max(max(abs(rd00 - raw_c), abs(rd10 - raw_c)), max(abs(rd01 - raw_c), abs(rd11 - raw_c)));
    if (raw_diff < 0.0004) {
        return textureSampleLevel(t_vol, s_linear, local_uv, 0.0);
    }
    let center_z = linearize_depth(raw_c, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);
    let z00 = linearize_depth(rd00, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);
    let z10 = linearize_depth(rd10, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);
    let z01 = linearize_depth(rd01, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);
    let z11 = linearize_depth(rd11, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);

    let max_dz = max(
        max(abs(z00 - center_z), abs(z10 - center_z)),
        max(abs(z01 - center_z), abs(z11 - center_z))
    );
    let edge_thresh = max(center_z * 0.08, 0.15);
    if (max_dz <= edge_thresh) {
        return textureSampleLevel(t_vol, s_linear, local_uv, 0.0);
    }

    let inv_sigma = 1.0 / edge_thresh;
    let d00 = (z00 - center_z) * inv_sigma;
    let d10 = (z10 - center_z) * inv_sigma;
    let d01 = (z01 - center_z) * inv_sigma;
    let d11 = (z11 - center_z) * inv_sigma;

    let w00 = ((1.0 - f.x) * (1.0 - f.y)) / (1.0 + d00 * d00 * 4.0);
    let w10 = (f.x * (1.0 - f.y)) / (1.0 + d10 * d10 * 4.0);
    let w01 = ((1.0 - f.x) * f.y) / (1.0 + d01 * d01 * 4.0);
    let w11 = (f.x * f.y) / (1.0 + d11 * d11 * 4.0);

    let vol_i_dims = vec2<i32>(textureDimensions(t_vol));
    let max_vc = max(vol_i_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let base_c = vec2<i32>(floor(f_coord));
    let c00 = clamp(base_c, vec2<i32>(0, 0), max_vc);
    let c10 = clamp(base_c + vec2<i32>(1, 0), vec2<i32>(0, 0), max_vc);
    let c01 = clamp(base_c + vec2<i32>(0, 1), vec2<i32>(0, 0), max_vc);
    let c11 = clamp(base_c + vec2<i32>(1, 1), vec2<i32>(0, 0), max_vc);
    let v00 = textureLoad(t_vol, c00, 0);
    let v10 = textureLoad(t_vol, c10, 0);
    let v01 = textureLoad(t_vol, c01, 0);
    let v11 = textureLoad(t_vol, c11, 0);

    let w_sum = w00 + w10 + w01 + w11;
    if (w_sum <= 1e-4) {
        let ad00 = abs(z00 - center_z);
        let ad10 = abs(z10 - center_z);
        let ad01 = abs(z01 - center_z);
        let ad11 = abs(z11 - center_z);
        var best_v = v00;
        var best_d = ad00;
        if (ad10 < best_d) {
            best_d = ad10;
            best_v = v10;
        }
        if (ad01 < best_d) {
            best_d = ad01;
            best_v = v01;
        }
        if (ad11 < best_d) {
            best_v = v11;
        }
        return vec4<f32>(max(best_v.rgb, vec3<f32>(0.0)), clamp(best_v.a, 0.0, 1.0));
    }
    let res = (v00 * w00 + v10 * w10 + v01 * w01 + v11 * w11) / w_sum;
    return vec4<f32>(max(res.rgb, vec3<f32>(0.0)), clamp(res.a, 0.0, 1.0));
}

fn pack_log_depth(z_lin: f32, near_p: f32, far_p: f32) -> f32 {
    let n = max(abs(near_p), 0.01);
    let f = max(abs(far_p), n * 1.001);
    let ratio = max(f / n, 1.001);
    return clamp(log2(max(abs(z_lin), n) / n) / log2(ratio), 0.0, 1.0);
}

fn upsample_ao(local_uv: vec2<f32>, tex_uv: vec2<f32>) -> f32 {
    let center_raw = sample_depth_raw(tex_uv);
    if (center_raw >= 0.9995) {
        return 1.0;
    }
    let center_z = linearize_depth(center_raw, postfx.near_plane, postfx.far_plane, postfx.camera_velocity.w);
    let center_packed_z = pack_log_depth(center_z, postfx.near_plane, postfx.far_plane);
    let s = textureSampleLevel(t_ao, s_linear, local_uv, 0.0).rg;
    let edge_thresh = 0.012;
    if (abs(s.g - center_packed_z) <= edge_thresh) {
        return clamp(s.r, 0.0, 1.0);
    }

    let ao_i_dims = vec2<i32>(textureDimensions(t_ao));
    let ao_dims = max(vec2<f32>(ao_i_dims), vec2<f32>(1.0, 1.0));
    let max_ac = max(ao_i_dims - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let f_coord = local_uv * ao_dims - vec2<f32>(0.5, 0.5);
    let base_c = vec2<i32>(floor(f_coord));
    let f = clamp(fract(f_coord), vec2<f32>(0.0), vec2<f32>(1.0));

    let c00 = clamp(base_c, vec2<i32>(0, 0), max_ac);
    let c10 = clamp(base_c + vec2<i32>(1, 0), vec2<i32>(0, 0), max_ac);
    let c01 = clamp(base_c + vec2<i32>(0, 1), vec2<i32>(0, 0), max_ac);
    let c11 = clamp(base_c + vec2<i32>(1, 1), vec2<i32>(0, 0), max_ac);

    let s00 = textureLoad(t_ao, c00, 0).rg;
    let s10 = textureLoad(t_ao, c10, 0).rg;
    let s01 = textureLoad(t_ao, c01, 0).rg;
    let s11 = textureLoad(t_ao, c11, 0).rg;

    let inv_sigma = 1.0 / edge_thresh;
    let d00 = (s00.g - center_packed_z) * inv_sigma;
    let d10 = (s10.g - center_packed_z) * inv_sigma;
    let d01 = (s01.g - center_packed_z) * inv_sigma;
    let d11 = (s11.g - center_packed_z) * inv_sigma;

    let w00 = ((1.0 - f.x) * (1.0 - f.y)) / (1.0 + d00 * d00 * 5.0);
    let w10 = (f.x * (1.0 - f.y)) / (1.0 + d10 * d10 * 5.0);
    let w01 = ((1.0 - f.x) * f.y) / (1.0 + d01 * d01 * 5.0);
    let w11 = (f.x * f.y) / (1.0 + d11 * d11 * 5.0);

    let w_sum = w00 + w10 + w01 + w11;
    if (w_sum <= 1e-4) {
        return clamp(s00.r, 0.0, 1.0);
    }
    return clamp((s00.r * w00 + s10.r * w10 + s01.r * w01 + s11.r * w11) / w_sum, 0.0, 1.0);
}

@fragment
fn fs_postfx_composite(in: VsOut) -> @location(0) vec4<f32> {
    let tonemap_mode = postfx.post_params_a.x;
    let pp_exposure = max(postfx.post_params_a.y, 0.05);
    let contrast = postfx.post_params_a.z;
    let saturation = postfx.post_params_a.w;

    let vig_int = postfx.post_params_b.x;
    let vig_smooth = max(postfx.post_params_b.y, 0.05);
    let bloom_int = postfx.post_params_b.z;

    let ao_int = postfx.post_params_c.x;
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
    let tx = postfx.texel_size;

    var local_uv = in.local_uv;
    let lens_k = postfx.lens_params.x;
    if (abs(lens_k) > 0.001) {
        let vp_px_l = vp_span / max(tx, vec2<f32>(1e-6));
        let asp_l = vp_px_l.x / max(vp_px_l.y, 1.0);
        let pl = local_uv * 2.0 - vec2<f32>(1.0, 1.0);
        let pal = vec2<f32>(pl.x * asp_l, pl.y);
        let rn2_l = dot(pal, pal) / (asp_l * asp_l + 1.0);
        let k_clamped = clamp(lens_k, -0.65, 0.85);
        let dist_l = (1.0 + k_clamped * rn2_l) / (1.0 + max(k_clamped, 0.0));
        local_uv = clamp(vec2<f32>(0.5, 0.5) + pl * 0.5 * dist_l, vec2<f32>(0.0), vec2<f32>(1.0));
    }

    let tex_uv = clamp_vp_uv(mix(vp_min, vp_max, local_uv));
    let center_raw = textureSampleLevel(t_hdr, s_linear, tex_uv, 0.0).rgb;
    var hdr = center_raw;

    let gi_int = postfx.gi_params_a.x;
    let gi_spec_int = postfx.gi_params_b.x;
    if (gi_int > 0.001 || gi_spec_int > 0.001) {
        let raw_d_gi = sample_depth_raw(tex_uv);
        if (raw_d_gi < 0.99995) {
            let is_ortho_gi = postfx.camera_velocity.w;
            let near_gi = postfx.near_plane;
            let far_gi = postfx.far_plane;
            let z_c = linearize_depth(raw_d_gi, near_gi, far_gi, is_ortho_gi);
            let proj_xy = postfx.gi_params_b.zw;
            let ndc_c = local_uv * 2.0 - vec2<f32>(1.0, 1.0);
            let p_c = select(
                vec3<f32>(ndc_c.x * proj_xy.x * z_c, -ndc_c.y * proj_xy.y * z_c, -z_c),
                vec3<f32>(ndc_c.x * proj_xy.x, -ndc_c.y * proj_xy.y, -z_c),
                is_ortho_gi > 0.5
            );
            let uv_r = clamp_vp_uv(tex_uv + vec2<f32>(tx.x, 0.0));
            let uv_l = clamp_vp_uv(tex_uv - vec2<f32>(tx.x, 0.0));
            let uv_u = clamp_vp_uv(tex_uv - vec2<f32>(0.0, tx.y));
            let uv_d = clamp_vp_uv(tex_uv + vec2<f32>(0.0, tx.y));
            let z_r = linearize_depth(sample_depth_raw(uv_r), near_gi, far_gi, is_ortho_gi);
            let z_l = linearize_depth(sample_depth_raw(uv_l), near_gi, far_gi, is_ortho_gi);
            let z_u = linearize_depth(sample_depth_raw(uv_u), near_gi, far_gi, is_ortho_gi);
            let z_d = linearize_depth(sample_depth_raw(uv_d), near_gi, far_gi, is_ortho_gi);
            let du_x = tx.x / max(vp_span.x, 1e-5);
            let du_y = tx.y / max(vp_span.y, 1e-5);
            let ndc_x = select(ndc_c.x + 2.0 * du_x, ndc_c.x - 2.0 * du_x, abs(z_l - z_c) < abs(z_r - z_c));
            let z_x = select(z_r, z_l, abs(z_l - z_c) < abs(z_r - z_c));
            let ndc_y = select(ndc_c.y - 2.0 * du_y, ndc_c.y + 2.0 * du_y, abs(z_d - z_c) < abs(z_u - z_c));
            let z_y = select(z_u, z_d, abs(z_d - z_c) < abs(z_u - z_c));
            let p_x = select(
                vec3<f32>(ndc_x * proj_xy.x * z_x, -ndc_c.y * proj_xy.y * z_x, -z_x),
                vec3<f32>(ndc_x * proj_xy.x, -ndc_c.y * proj_xy.y, -z_x),
                is_ortho_gi > 0.5
            );
            let p_y = select(
                vec3<f32>(ndc_c.x * proj_xy.x * z_y, -ndc_y * proj_xy.y * z_y, -z_y),
                vec3<f32>(ndc_c.x * proj_xy.x, -ndc_y * proj_xy.y, -z_y),
                is_ortho_gi > 0.5
            );
            let sx_sign = select(1.0, -1.0, abs(z_l - z_c) < abs(z_r - z_c));
            let sy_sign = select(1.0, -1.0, abs(z_d - z_c) < abs(z_u - z_c));
            let raw_n_gi = cross((p_x - p_c) * sx_sign, (p_y - p_c) * sy_sign);
            let v_dir = select(normalize(-p_c), vec3<f32>(0.0, 0.0, 1.0), is_ortho_gi > 0.5);
            var n_gi = v_dir;
            let n_gi_len2 = dot(raw_n_gi, raw_n_gi);
            if (n_gi_len2 > 1e-10) {
                n_gi = raw_n_gi * inverseSqrt(n_gi_len2);
                if (dot(n_gi, v_dir) < 0.0) {
                    n_gi = -n_gi;
                }
            }
            let gi_radius = clamp(postfx.gi_params_a.y, 0.5, 20.0);
            let gi_steps = i32(clamp(postfx.gi_params_a.z, 4.0, 16.0));
            let gi_sat = clamp(postfx.gi_params_a.w, 0.0, 2.5);
            let sky_fb = clamp(postfx.gi_params_b.y, 0.0, 2.0);

            if (gi_int > 0.001) {
                let max_uv_rad = clamp(gi_radius / max(z_c * proj_xy.y * 2.0, 0.5), 0.03, 0.38);
                var indirect_accum = vec3<f32>(0.0);
                var hit_weight = 0.0;
                // Deterministic 8-direction smooth gather (zero per-pixel IGN cross-hatch noise).
                for (var d_i = 0; d_i < 8; d_i = d_i + 1) {
                    let ang = (f32(d_i) + 0.37) * 0.78539816;
                    let r_dir = vec2<f32>(cos(ang), sin(ang));
                    var dir_hit = false;
                    for (var s_i = 1; s_i <= 12; s_i = s_i + 1) {
                        if (s_i > gi_steps) {
                            break;
                        }
                        let frac = (f32(s_i) - 0.25) / f32(gi_steps);
                        let s_local = local_uv + r_dir * (max_uv_rad * frac * frac);
                        if (s_local.x < 0.005 || s_local.x > 0.995 || s_local.y < 0.005 || s_local.y > 0.995) {
                            break;
                        }
                        let s_uv = clamp_vp_uv(mix(vp_min, vp_max, s_local));
                        let s_raw_d = sample_depth_raw(s_uv);
                        if (s_raw_d >= 0.99995) {
                            continue;
                        }
                        let s_z = linearize_depth(s_raw_d, near_gi, far_gi, is_ortho_gi);
                        let s_ndc = s_local * 2.0 - vec2<f32>(1.0, 1.0);
                        let s_p = select(
                            vec3<f32>(s_ndc.x * proj_xy.x * s_z, -s_ndc.y * proj_xy.y * s_z, -s_z),
                            vec3<f32>(s_ndc.x * proj_xy.x, -s_ndc.y * proj_xy.y, -s_z),
                            is_ortho_gi > 0.5
                        );
                        let delta_p = s_p - p_c;
                        let dist2 = dot(delta_p, delta_p);
                        if (dist2 > 0.002 && dist2 < gi_radius * gi_radius) {
                            let inv_dist = inverseSqrt(dist2);
                            let l_vec = delta_p * inv_dist;
                            let ndotl = dot(n_gi, l_vec);
                            if (ndotl > 0.08) {
                                let atten = clamp(1.0 - dist2 / (gi_radius * gi_radius), 0.0, 1.0);
                                let s_col = min(max(textureSampleLevel(t_hdr, s_linear, s_uv, 0.0).rgb, vec3<f32>(0.0)), vec3<f32>(6.0));
                                let s_luma = dot(s_col, vec3<f32>(0.2126, 0.7152, 0.0722));
                                let bounce_col = max(mix(vec3<f32>(s_luma), s_col, gi_sat), vec3<f32>(0.0));
                                indirect_accum = indirect_accum + bounce_col * (ndotl * atten);
                                hit_weight = hit_weight + 1.0;
                                dir_hit = true;
                                break;
                            }
                        }
                    }
                    if (!dir_hit && sky_fb > 0.001) {
                        let up_w = clamp(n_gi.y * 0.5 + 0.5, 0.0, 1.0);
                        indirect_accum = indirect_accum + vec3<f32>(0.14, 0.18, 0.26) * (up_w * sky_fb * 0.28);
                        hit_weight = hit_weight + 1.0;
                    }
                }
                let gi_avg = indirect_accum / max(hit_weight, 6.0);
                let c_luma = dot(max(hdr, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
                let albedo_est = mix(vec3<f32>(0.55), clamp(hdr / max(c_luma, 0.18), vec3<f32>(0.15), vec3<f32>(1.35)), 0.65);
                hdr = hdr + gi_avg * albedo_est * gi_int * 0.85;
            }

            if (gi_spec_int > 0.001 && n_gi.y > -0.35) {
                let refl_v = reflect(-v_dir, n_gi);
                if (refl_v.z < 0.85) {
                    let step_len = (gi_radius * 0.65) / 14.0;
                    var ray_p = p_c + n_gi * 0.04;
                    var ssr_col = vec3<f32>(0.0);
                    var ssr_w = 0.0;
                    for (var r_i = 1; r_i <= 14; r_i = r_i + 1) {
                        ray_p = ray_p + refl_v * (step_len * (0.6 + 0.08 * f32(r_i)));
                        if (ray_p.z >= -near_gi) {
                            break;
                        }
                        let ray_z = -ray_p.z;
                        let r_ndc = select(
                            vec2<f32>(ray_p.x / (proj_xy.x * ray_z), -ray_p.y / (proj_xy.y * ray_z)),
                            vec2<f32>(ray_p.x / proj_xy.x, -ray_p.y / proj_xy.y),
                            is_ortho_gi > 0.5
                        );
                        let r_local = r_ndc * 0.5 + vec2<f32>(0.5, 0.5);
                        if (r_local.x < 0.01 || r_local.x > 0.99 || r_local.y < 0.01 || r_local.y > 0.99) {
                            break;
                        }
                        let r_uv = clamp_vp_uv(mix(vp_min, vp_max, r_local));
                        let scene_z = linearize_depth(sample_depth_raw(r_uv), near_gi, far_gi, is_ortho_gi);
                        let dz = ray_z - scene_z;
                        if (dz > 0.02 && dz < 0.65) {
                            let edge = min(min(r_local.x, 1.0 - r_local.x), min(r_local.y, 1.0 - r_local.y));
                            let edge_fade = smoothstep(0.01, 0.14, edge);
                            let ndotv = clamp(dot(n_gi, v_dir), 0.0, 1.0);
                            let fresnel = 0.04 + 0.55 * pow(1.0 - ndotv, 5.0);
                            let ssr_off = tx * 2.0;
                            let ssr_avg = (
                                textureSampleLevel(t_hdr, s_linear, r_uv, 0.0).rgb
                                + textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(r_uv + vec2<f32>(ssr_off.x, 0.0)), 0.0).rgb
                                + textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(r_uv - vec2<f32>(ssr_off.x, 0.0)), 0.0).rgb
                                + textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(r_uv + vec2<f32>(0.0, ssr_off.y)), 0.0).rgb
                                + textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(r_uv - vec2<f32>(0.0, ssr_off.y)), 0.0).rgb
                            ) * 0.2;
                            ssr_col = min(max(ssr_avg, vec3<f32>(0.0)), vec3<f32>(4.5));
                            ssr_w = edge_fade * fresnel * gi_spec_int * 0.45;
                            break;
                        }
                    }
                    hdr = hdr + ssr_col * ssr_w;
                }
            }
        }
    }

    if (dof_focus > 0.0 && dof_aperture > 0.001) {
        let raw_depth = sample_depth_raw(tex_uv);
        let center_dist = linearize_depth(
            raw_depth,
            postfx.near_plane,
            postfx.far_plane,
            postfx.camera_velocity.w
        );
        let center_coc = clamp(abs(center_dist - dof_focus) * dof_aperture * 0.25, 0.0, 1.0) * 6.0;
        if (center_coc > 0.05) {
            let ign_rot = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715)))) * 6.2831853;
            var bokeh = center_raw;
            var total_w = 1.0;
            for (var i = 0; i < 6; i = i + 1) {
                let r_norm = sqrt((f32(i) + 0.5) / 6.0);
                let theta = f32(i) * 2.3999632 + ign_rot;
                let off = vec2<f32>(cos(theta), sin(theta)) * (r_norm * center_coc) * tx;
                let s_uv = clamp_vp_uv(tex_uv + off);
                let s_dist = linearize_depth(
                    sample_depth_raw(s_uv),
                    postfx.near_plane,
                    postfx.far_plane,
                    postfx.camera_velocity.w
                );
                let s_coc = clamp(abs(s_dist - dof_focus) * dof_aperture * 0.25, 0.0, 1.0) * 6.0;
                var w = 1.0;
                if (s_dist < center_dist - 0.15) {
                    w = smoothstep(0.05, 0.65, s_coc);
                }
                bokeh = bokeh + textureSampleLevel(t_hdr, s_linear, s_uv, 0.0).rgb * w;
                total_w = total_w + w;
            }
            hdr = bokeh / max(total_w, 1e-4);
        }
    }

    if (mb_int > 0.001) {
        let vel_dir = clamp(
            postfx.camera_velocity.xy * (mb_int * mb_shutter * 1.5),
            vec2<f32>(-0.08, -0.08),
            vec2<f32>(0.08, 0.08)
        ) * vp_span;
        if (dot(vel_dir, vel_dir) > 1e-10) {
            let s_m2 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - vel_dir * 1.0), 0.0).rgb;
            let s_m1 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - vel_dir * 0.5), 0.0).rgb;
            let s_p1 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vel_dir * 0.5), 0.0).rgb;
            let s_p2 = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vel_dir * 1.0), 0.0).rgb;
            hdr = (hdr + s_m2 + s_m1 + s_p1 + s_p2) * 0.2;
        }
    }

    if (chroma > 0.001) {
        let centered_vp = local_uv - vec2<f32>(0.5, 0.5);
        let r_ca = length(centered_vp) * 1.4142135;
        let ca_start = clamp(postfx.lens_params.y, 0.0, 0.95);
        let ca_mask = smoothstep(ca_start, 1.0, r_ca);
        let shift = centered_vp * (chroma * 0.024 * ca_mask) * vp_span;
        let r_sample = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + shift), 0.0).r;
        let b_sample = textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv - shift), 0.0).b;
        hdr = vec3<f32>(
            max(hdr.r + (r_sample - center_raw.r), 0.0),
            hdr.g,
            max(hdr.b + (b_sample - center_raw.b), 0.0)
        );
    }

    if (ao_int > 0.001) {
        let ao_val = upsample_ao(in.local_uv, tex_uv);
        let luma = dot(max(hdr, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722));
        let ao_protect = smoothstep(0.6, 2.2, luma);
        let eff_ao = mix(ao_val, 1.0, ao_protect * 0.65);
        let ao_c = clamp(eff_ao, 0.0, 1.0);
        let ao_p = max(ao_int, 0.0);
        var ao_shaped = ao_c;
        if (abs(ao_p - 0.5) < 0.002) {
            ao_shaped = sqrt(ao_c);
        } else if (abs(ao_p - 1.0) >= 0.002) {
            ao_shaped = pow(ao_c, ao_p);
        }
        hdr = hdr * ao_shaped;
    }

    if (vol.height_params.x > 0.5) {
        let vol_res = upsample_volumetric_fog(in.local_uv, tex_uv);
        hdr = hdr * vol_res.a + vol_res.rgb;
    }

    var bloom_add = vec3<f32>(0.0);
    if (bloom_int > 0.001) {
        bloom_add = max(textureSampleLevel(t_bloom, s_linear, local_uv, 0.0).rgb, vec3<f32>(0.0)) * bloom_int;
        hdr = hdr + bloom_add;
    }
    let flare_int = postfx.flare_params.x;
    if (flare_int > 0.001 && bloom_int > 0.001) {
        let flare_thresh = max(postfx.flare_params.y, 0.05);
        let g_vec = (vec2<f32>(0.5, 0.5) - local_uv) * 0.55;
        var flare_sum = vec3<f32>(0.0);
        for (var fi = 1; fi <= 3; fi = fi + 1) {
            let g_uv = clamp(local_uv + g_vec * f32(fi), vec2<f32>(0.0), vec2<f32>(1.0));
            let g_s = max(textureSampleLevel(t_bloom, s_linear, g_uv, 0.0).rgb - vec3<f32>(flare_thresh), vec3<f32>(0.0));
            let g_d = length(vec2<f32>(0.5, 0.5) - g_uv) * 1.4142;
            let g_w = pow(clamp(1.0 - g_d, 0.0, 1.0), 2.5);
            let tint_g = select(
                select(vec3<f32>(0.65, 0.85, 1.25), vec3<f32>(1.20, 0.88, 0.60), fi == 2),
                vec3<f32>(0.90, 1.15, 0.95),
                fi == 3
            );
            flare_sum = flare_sum + g_s * tint_g * g_w;
        }
        hdr = hdr + flare_sum * flare_int * 0.45;
    }

    if (sharpen > 0.001) {
        let raw_l_c = max(dot(max(hdr, vec3<f32>(0.0)), vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0);
        let l_c = raw_l_c / (1.0 + raw_l_c);
        let l_n = compressed_luma(textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(0.0, -tx.y)), 0.0).rgb + bloom_add);
        let l_s = compressed_luma(textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(0.0, tx.y)), 0.0).rgb + bloom_add);
        let l_e = compressed_luma(textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(tx.x, 0.0)), 0.0).rgb + bloom_add);
        let l_w = compressed_luma(textureSampleLevel(t_hdr, s_linear, clamp_vp_uv(tex_uv + vec2<f32>(-tx.x, 0.0)), 0.0).rgb + bloom_add);

        let min_l = min(l_c, min(min(l_n, l_s), min(l_e, l_w)));
        let max_l = max(l_c, max(max(l_n, l_s), max(l_e, l_w)));
        let amp = clamp(min(min_l, 1.0 - max_l) / max(max_l, 1e-4), 0.0, 1.0);
        let lobe = -0.1875 * sqrt(amp) * clamp(sharpen, 0.0, 1.0);
        let l_sharp = clamp((lobe * (l_n + l_s + l_e + l_w) + l_c) / (4.0 * lobe + 1.0), 0.0, 0.999);
        let target_raw = l_sharp / max(1.0 - l_sharp, 1e-4);
        let ratio = clamp(target_raw / max(raw_l_c, 1e-4), 0.5, 2.0);
        hdr = max(hdr * ratio, vec3<f32>(0.0));
    }

    var col = apply_grade_and_tonemap(
        hdr,
        tonemap_mode,
        pp_exposure,
        contrast,
        saturation,
        temp,
        tint,
        is_srgb_swapchain
    );

    if (vig_int > 0.001) {
        let vp_px = vp_span / max(tx, vec2<f32>(1e-6));
        let aspect = vp_px.x / max(vp_px.y, 1.0);
        let roundness = clamp(postfx.lens_params.z, 0.0, 1.0);
        let centered = (in.local_uv - vec2<f32>(0.5, 0.5)) * vec2<f32>(mix(1.0, aspect, roundness), 1.0);
        let d = length(centered);
        let soft = clamp(vig_smooth, 0.05, 1.0);
        let inner_r = mix(0.18, 0.44, soft);
        let outer_r = inner_r + mix(0.26, 0.62, soft);
        let mask = smoothstep(inner_r, outer_r, d);
        let vi = clamp(vig_int, 0.0, 1.0);
        let v_base = clamp(1.0 - mask * vi * 0.96, 0.0, 1.0);
        let vig = mix(v_base, v_base * v_base, vi * 0.8);
        let vig_col = clamp(postfx.aces_vig_extra.yzw, vec3<f32>(0.0), vec3<f32>(1.0));
        col = mix(vig_col, col, vig);
    }

    if (grain_int > 0.001) {
        let g_luma = dot(col, vec3<f32>(0.2126, 0.7152, 0.0722));
        let luma_w = 1.0 - smoothstep(0.15, 0.95, g_luma) * 0.65;
        let g_size = clamp(postfx.lens_params.w, 0.5, 4.0);
        let g_coord = floor(in.pos.xy / g_size);
        let n = hash12(g_coord + vec2<f32>(frame_t * 17.0, frame_t * 31.0)) - 0.5;
        col = clamp(col + vec3<f32>(n * grain_int * 0.16 * luma_w), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    let ign_dither = fract(52.9829189 * fract(dot(in.pos.xy, vec2<f32>(0.06711056, 0.00583715))));
    col = clamp(col + vec3<f32>((ign_dither - 0.5) / 255.0), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(col, 1.0);
}
"#;

#[cfg(test)]
mod tests {
    use super::{
        AO_BLUR_WGSL, AO_DEPTH_WGSL, AoUniform, BLOOM_DOWN_WGSL, BLOOM_UP_WGSL, BloomPassUniform, GTAO_WGSL,
        POSTFX_FAST_WGSL, POSTFX_WGSL, PostFxUniform, VOLUMETRIC_BLUR_WGSL, VOLUMETRIC_MARCH_WGSL,
        VolumetricUniform, is_srgb_format,
    };
    use crate::shader::compile_wgsl;
    use ash::vk;

    #[test]
    fn naga_compiles_all_postfx_multipass_wgsl_to_spirv_and_gles300() {
        let cases = [
            (BLOOM_DOWN_WGSL, "vs_bloom", "fs_bloom_down"),
            (BLOOM_UP_WGSL, "vs_bloom", "fs_bloom_up"),
            (AO_DEPTH_WGSL, "vs_ao", "fs_ao_depth"),
            (GTAO_WGSL, "vs_ao", "fs_gtao"),
            (AO_BLUR_WGSL, "vs_ao", "fs_ao_blur"),
            (AO_BLUR_WGSL, "vs_ao", "fs_ao_blur_h"),
            (AO_BLUR_WGSL, "vs_ao", "fs_ao_blur_v"),
            (VOLUMETRIC_MARCH_WGSL, "vs_vol", "fs_vol_march"),
            (VOLUMETRIC_BLUR_WGSL, "vs_vol", "fs_vol_blur"),
            (POSTFX_FAST_WGSL, "vs_postfx", "fs_postfx_fast"),
            (POSTFX_WGSL, "vs_postfx", "fs_postfx_composite"),
        ];
        for (src, vs, fs) in cases {
            let compiled = compile_wgsl(src, vs, fs).unwrap();
            assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
            assert!(compiled.glsl_vs.contains("#version 300 es"));
            assert!(compiled.glsl_fs.contains("#version 300 es"));
        }
        assert!(POSTFX_FAST_WGSL.contains("tonemap_mode <= 3.5"));
        assert!(POSTFX_WGSL.contains("tonemap_mode <= 3.5"));
        assert!(POSTFX_FAST_WGSL.contains("val = clamp(agx_mat_inv * val, vec3<f32>(0.0), vec3<f32>(1.0));"));
        assert!(POSTFX_WGSL.contains("val = clamp(agx_mat_inv * val, vec3<f32>(0.0), vec3<f32>(1.0));"));
        assert!(!POSTFX_FAST_WGSL.contains("sqrt(max(val, vec3<f32>(0.0)))"));
        assert!(!POSTFX_WGSL.contains("sqrt(max(val, vec3<f32>(0.0)))"));
        assert!(GTAO_WGSL.contains("dot(n, view_v) < 0.0"));
        assert!(GTAO_WGSL.contains("weight_sum"));
        assert!(!AO_BLUR_WGSL.contains("(base_c.x + base_c.y) & 1"));
        assert!(!POSTFX_FAST_WGSL.contains("t_bloom_up"));
        assert!(!POSTFX_FAST_WGSL.contains("t_ao_depth"));
        assert!(!POSTFX_WGSL.contains("t_bloom_up"));
        assert!(!POSTFX_WGSL.contains("t_ao_depth"));
        assert!(!AO_BLUR_WGSL.contains("t_ao_depth"));
        assert!(POSTFX_FAST_WGSL.contains("pre_transform_mat"));
        assert!(POSTFX_WGSL.contains("pre_transform_mat"));
        assert!(VOLUMETRIC_MARCH_WGSL.contains("textureSampleCompareLevel"));
        assert!(VOLUMETRIC_MARCH_WGSL.contains("sample_cloud_density"));
        assert!(VOLUMETRIC_MARCH_WGSL.contains("cloud_reactors"));
        assert!(VOLUMETRIC_MARCH_WGSL.contains("sample_placed_volume_density"));
        assert!(VOLUMETRIC_BLUR_WGSL.contains("textureLoad(t_vol_raw"));
    }

    #[test]
    fn postfx_uniforms_are_std140_aligned_and_srgb_helper_matches_formats() {
        assert_eq!(std::mem::size_of::<PostFxUniform>(), 288);
        assert_eq!(std::mem::size_of::<PostFxUniform>() % 16, 0);
        assert_eq!(PostFxUniform::default().post_params_a[0], 0.0);
        assert_eq!(PostFxUniform::default().post_params_a[2], 1.0);
        assert_eq!(PostFxUniform::default().pre_transform_mat, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(std::mem::size_of::<BloomPassUniform>(), 48);
        assert_eq!(std::mem::size_of::<BloomPassUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<AoUniform>(), 80);
        assert_eq!(std::mem::size_of::<AoUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<VolumetricUniform>(), 1296);
        assert_eq!(std::mem::size_of::<VolumetricUniform>() % 16, 0);
        assert!(is_srgb_format(vk::Format::R8G8B8A8_SRGB));
        assert!(is_srgb_format(vk::Format::B8G8R8A8_SRGB));
        assert!(!is_srgb_format(vk::Format::R8G8B8A8_UNORM));
        assert!(!is_srgb_format(vk::Format::B8G8R8A8_UNORM));
    }
}
