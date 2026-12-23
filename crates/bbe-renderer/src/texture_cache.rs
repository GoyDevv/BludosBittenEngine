use crate::RenderError;
use ash::vk;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const MAX_TEXTURE_DIM: u32 = 8192;
pub const MAX_CACHED_TEXTURES: usize = 512;
pub const DEFAULT_TEXTURE_CACHE_BUDGET_BYTES: usize = 192 * 1024 * 1024;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum TextureColorSpace {
    Srgb,
    Linear,
    NormalMap,
}

impl TextureColorSpace {
    pub fn vk_format(self) -> vk::Format {
        match self {
            Self::Srgb => vk::Format::R8G8B8A8_SRGB,
            Self::Linear | Self::NormalMap => vk::Format::R8G8B8A8_UNORM,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum SamplerWrap {
    #[default]
    Repeat,
    ClampToEdge,
    MirroredRepeat,
}

impl SamplerWrap {
    pub fn vk_address_mode(self) -> vk::SamplerAddressMode {
        match self {
            Self::Repeat => vk::SamplerAddressMode::REPEAT,
            Self::ClampToEdge => vk::SamplerAddressMode::CLAMP_TO_EDGE,
            Self::MirroredRepeat => vk::SamplerAddressMode::MIRRORED_REPEAT,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub enum SamplerFilter {
    #[default]
    Linear,
    Nearest,
}

impl SamplerFilter {
    pub fn vk_filter(self) -> vk::Filter {
        match self {
            Self::Linear => vk::Filter::LINEAR,
            Self::Nearest => vk::Filter::NEAREST,
        }
    }

    pub fn vk_mipmap_mode(self) -> vk::SamplerMipmapMode {
        match self {
            Self::Linear => vk::SamplerMipmapMode::LINEAR,
            Self::Nearest => vk::SamplerMipmapMode::NEAREST,
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub struct SamplerKey {
    pub wrap_u: SamplerWrap,
    pub wrap_v: SamplerWrap,
    pub filter: SamplerFilter,
}

impl SamplerKey {
    pub fn new(wrap_u: SamplerWrap, wrap_v: SamplerWrap, filter: SamplerFilter) -> Self {
        Self {
            wrap_u,
            wrap_v,
            filter,
        }
    }

    pub fn anisotropy_enabled(self, max_anisotropy: f32) -> bool {
        self.filter == SamplerFilter::Linear && max_anisotropy > 1.0
    }
}

pub fn compute_mip_levels(width: u32, height: u32) -> u32 {
    let max_dim = width.max(height).max(1);
    (max_dim as f32).log2().floor() as u32 + 1
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedTexture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

pub fn decode_image_file(path: &Path) -> Result<DecodedTexture, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("failed to read texture {}: {}", path.display(), e))?;
    decode_image_bytes(&bytes)
}

pub fn resize_rgba8_alpha_weighted(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
) -> Vec<u8> {
    resize_rgba8_color_space(src, sw, sh, dw, dh, TextureColorSpace::Srgb)
}

pub fn resize_rgba8_color_space(
    src: &[u8],
    sw: u32,
    sh: u32,
    dw: u32,
    dh: u32,
    color_space: TextureColorSpace,
) -> Vec<u8> {
    if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
        return Vec::new();
    }
    let sw_usize = sw as usize;
    let sh_usize = sh as usize;
    let dw_usize = dw as usize;
    let dh_usize = dh as usize;
    let expected_src = sw_usize.saturating_mul(sh_usize).saturating_mul(4);
    let mut dst = vec![0u8; dw_usize.saturating_mul(dh_usize).saturating_mul(4)];
    if src.len() < expected_src {
        return dst;
    }

    let srgb_lut = build_srgb_to_linear_lut();
    let mut x_spans = Vec::with_capacity(dw_usize);
    for dx in 0..dw_usize {
        let x0 = ((dx as f64) * (sw as f64) / (dw as f64)) as f32;
        let x1 = (((dx + 1) as f64) * (sw as f64) / (dw as f64)) as f32;
        let sx_start = (x0.floor() as usize).min(sw_usize - 1);
        let sx_end = (x1.ceil() as usize).clamp(sx_start + 1, sw_usize);
        x_spans.push((x0, x1, sx_start, sx_end));
    }

    for dy in 0..dh_usize {
        let y0 = ((dy as f64) * (sh as f64) / (dh as f64)) as f32;
        let y1 = (((dy + 1) as f64) * (sh as f64) / (dh as f64)) as f32;
        let sy_start = (y0.floor() as usize).min(sh_usize - 1);
        let sy_end = (y1.ceil() as usize).clamp(sy_start + 1, sh_usize);

        for (dx, &(x0, x1, sx_start, sx_end)) in x_spans.iter().enumerate() {
            let mut r_acc = 0.0f32;
            let mut g_acc = 0.0f32;
            let mut b_acc = 0.0f32;
            let mut aw_acc = 0.0f32;
            let mut area_acc = 0.0f32;

            for sy in sy_start..sy_end {
                let py0 = sy as f32;
                let py1 = (sy + 1) as f32;
                let wy = (y1.min(py1) - y0.max(py0)).max(0.0);
                if wy <= 0.0 {
                    continue;
                }
                let row = sy * sw_usize;
                for sx in sx_start..sx_end {
                    let px0 = sx as f32;
                    let px1 = (sx + 1) as f32;
                    let wx = (x1.min(px1) - x0.max(px0)).max(0.0);
                    let area_w = wx * wy;
                    if area_w <= 0.0 {
                        continue;
                    }
                    let idx = (row + sx) * 4;
                    let a = src[idx + 3] as f32;
                    let aw = match color_space {
                        TextureColorSpace::NormalMap => area_w,
                        TextureColorSpace::Srgb | TextureColorSpace::Linear => area_w * a,
                    };
                    match color_space {
                        TextureColorSpace::Srgb => {
                            r_acc += srgb_lut[src[idx] as usize] * aw;
                            g_acc += srgb_lut[src[idx + 1] as usize] * aw;
                            b_acc += srgb_lut[src[idx + 2] as usize] * aw;
                        }
                        TextureColorSpace::Linear => {
                            r_acc += (src[idx] as f32) * aw;
                            g_acc += (src[idx + 1] as f32) * aw;
                            b_acc += (src[idx + 2] as f32) * aw;
                        }
                        TextureColorSpace::NormalMap => {
                            r_acc += (src[idx] as f32 * (2.0 / 255.0) - 1.0) * area_w;
                            g_acc += (src[idx + 1] as f32 * (2.0 / 255.0) - 1.0) * area_w;
                            b_acc += (src[idx + 2] as f32 * (2.0 / 255.0) - 1.0) * area_w;
                        }
                    }
                    aw_acc += if matches!(color_space, TextureColorSpace::NormalMap) {
                        area_w * a
                    } else {
                        aw
                    };
                    area_acc += area_w;
                }
            }

            let out_idx = (dy * dw_usize + dx) * 4;
            if matches!(color_space, TextureColorSpace::NormalMap) && area_acc > 1e-6 {
                let len = (r_acc * r_acc + g_acc * g_acc + b_acc * b_acc).sqrt();
                let (nx, ny, nz) = if len > 1e-6 {
                    (r_acc / len, g_acc / len, b_acc / len)
                } else {
                    (0.0, 0.0, 1.0)
                };
                dst[out_idx] = ((nx * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 1] = ((ny * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 2] = ((nz * 0.5 + 0.5) * 255.0).round().clamp(0.0, 255.0) as u8;
                dst[out_idx + 3] = (aw_acc / area_acc).round().clamp(0.0, 255.0) as u8;
            } else if aw_acc > 1e-6 {
                let inv_aw = 1.0 / aw_acc;
                match color_space {
                    TextureColorSpace::Srgb => {
                        dst[out_idx] = linear_to_srgb_u8(r_acc * inv_aw);
                        dst[out_idx + 1] = linear_to_srgb_u8(g_acc * inv_aw);
                        dst[out_idx + 2] = linear_to_srgb_u8(b_acc * inv_aw);
                    }
                    TextureColorSpace::Linear | TextureColorSpace::NormalMap => {
                        dst[out_idx] = (r_acc * inv_aw).round().clamp(0.0, 255.0) as u8;
                        dst[out_idx + 1] = (g_acc * inv_aw).round().clamp(0.0, 255.0) as u8;
                        dst[out_idx + 2] = (b_acc * inv_aw).round().clamp(0.0, 255.0) as u8;
                    }
                }
                dst[out_idx + 3] = if area_acc > 1e-6 {
                    (aw_acc / area_acc).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                };
            } else if area_acc > 1e-6 {
                let mut ur = 0.0f32;
                let mut ug = 0.0f32;
                let mut ub = 0.0f32;
                for sy in sy_start..sy_end {
                    let py0 = sy as f32;
                    let py1 = (sy + 1) as f32;
                    let wy = (y1.min(py1) - y0.max(py0)).max(0.0);
                    if wy <= 0.0 {
                        continue;
                    }
                    let row = sy * sw_usize;
                    for sx in sx_start..sx_end {
                        let px0 = sx as f32;
                        let px1 = (sx + 1) as f32;
                        let wx = (x1.min(px1) - x0.max(px0)).max(0.0);
                        let area_w = wx * wy;
                        if area_w <= 0.0 {
                            continue;
                        }
                        let idx = (row + sx) * 4;
                        match color_space {
                            TextureColorSpace::Srgb => {
                                ur += srgb_lut[src[idx] as usize] * area_w;
                                ug += srgb_lut[src[idx + 1] as usize] * area_w;
                                ub += srgb_lut[src[idx + 2] as usize] * area_w;
                            }
                            TextureColorSpace::Linear | TextureColorSpace::NormalMap => {
                                ur += (src[idx] as f32) * area_w;
                                ug += (src[idx + 1] as f32) * area_w;
                                ub += (src[idx + 2] as f32) * area_w;
                            }
                        }
                    }
                }
                let inv_area = 1.0 / area_acc;
                match color_space {
                    TextureColorSpace::Srgb => {
                        dst[out_idx] = linear_to_srgb_u8(ur * inv_area);
                        dst[out_idx + 1] = linear_to_srgb_u8(ug * inv_area);
                        dst[out_idx + 2] = linear_to_srgb_u8(ub * inv_area);
                    }
                    TextureColorSpace::Linear | TextureColorSpace::NormalMap => {
                        dst[out_idx] = (ur * inv_area).round().clamp(0.0, 255.0) as u8;
                        dst[out_idx + 1] = (ug * inv_area).round().clamp(0.0, 255.0) as u8;
                        dst[out_idx + 2] = (ub * inv_area).round().clamp(0.0, 255.0) as u8;
                    }
                }
                dst[out_idx + 3] = 0;
            }
        }
    }

    dst
}

pub fn decode_image_bytes(bytes: &[u8]) -> Result<DecodedTexture, String> {
    decode_image_bytes_with_limit(bytes, MAX_TEXTURE_DIM)
}

pub fn decode_image_bytes_with_limit(bytes: &[u8], max_dim: u32) -> Result<DecodedTexture, String> {
    decode_image_bytes_with_limit_and_color_space(bytes, max_dim, TextureColorSpace::Srgb)
}

pub fn decode_image_bytes_with_limit_and_color_space(
    bytes: &[u8],
    max_dim: u32,
    color_space: TextureColorSpace,
) -> Result<DecodedTexture, String> {
    if bytes.is_empty() {
        return Err("empty image buffer".to_string());
    }
    let limit = max_dim.max(1);
    let dyn_img = image::load_from_memory(bytes)
        .map_err(|e| format!("failed to decode image bytes: {}", e))?;
    let (w, h) = (dyn_img.width(), dyn_img.height());
    if w == 0 || h == 0 {
        return Err("decoded image has zero dimension".to_string());
    }
    if w > limit || h > limit {
        let scale = (limit as f32 / w as f32).min(limit as f32 / h as f32);
        let target_w = ((w as f32 * scale).round() as u32).clamp(1, limit);
        let target_h = ((h as f32 * scale).round() as u32).clamp(1, limit);
        let rgba_img = dyn_img.to_rgba8();
        let out_rgba = resize_rgba8_color_space(
            rgba_img.as_raw(),
            w,
            h,
            target_w,
            target_h,
            color_space,
        );
        return Ok(DecodedTexture {
            width: target_w,
            height: target_h,
            rgba: out_rgba,
        });
    }
    let rgba_img = dyn_img.to_rgba8();
    let (out_w, out_h) = rgba_img.dimensions();
    Ok(DecodedTexture {
        width: out_w,
        height: out_h,
        rgba: rgba_img.into_raw(),
    })
}

pub fn is_grayscale_height_map(decoded: &DecodedTexture) -> bool {
    let px_count = (decoded.width as usize).saturating_mul(decoded.height as usize);
    if px_count == 0 || decoded.rgba.len() < px_count * 4 {
        return false;
    }
    let step = (px_count / 4096).max(1);
    let mut i = 0usize;
    while i < px_count {
        let base = i * 4;
        let r = decoded.rgba[base] as i16;
        let g = decoded.rgba[base + 1] as i16;
        let b = decoded.rgba[base + 2] as i16;
        if (r - g).abs() > 2 || (g - b).abs() > 2 || (r - b).abs() > 2 {
            return false;
        }
        i += step;
    }
    true
}

pub fn convert_grayscale_bump_to_normal_if_needed(mut decoded: DecodedTexture) -> DecodedTexture {
    if decoded.width == 0 || decoded.height == 0 || !is_grayscale_height_map(&decoded) {
        return decoded;
    }
    if decoded.width == 1 && decoded.height == 1 {
        if decoded.rgba.len() >= 4 {
            decoded.rgba[0] = 128;
            decoded.rgba[1] = 128;
            decoded.rgba[2] = 255;
            decoded.rgba[3] = 255;
        }
        return decoded;
    }
    let w = decoded.width as usize;
    let h = decoded.height as usize;
    let src = &decoded.rgba;
    let sample_h = |x: isize, y: isize| -> f32 {
        let wx = x.rem_euclid(w as isize) as usize;
        let wy = y.rem_euclid(h as isize) as usize;
        src[(wy * w + wx) * 4] as f32 / 255.0
    };
    let mut out = vec![0u8; w * h * 4];
    let strength = 2.0_f32;
    for y in 0..h {
        let yi = y as isize;
        for x in 0..w {
            let xi = x as isize;
            let tl = sample_h(xi - 1, yi - 1);
            let tc = sample_h(xi, yi - 1);
            let tr = sample_h(xi + 1, yi - 1);
            let ml = sample_h(xi - 1, yi);
            let mr = sample_h(xi + 1, yi);
            let bl = sample_h(xi - 1, yi + 1);
            let bc = sample_h(xi, yi + 1);
            let br = sample_h(xi + 1, yi + 1);
            let dx = ((tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl)) * strength;
            let dy = ((bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr)) * strength;
            let nx = -dx;
            let ny = dy;
            let nz = 1.0_f32;
            let inv_len = 1.0 / (nx * nx + ny * ny + nz * nz).sqrt();
            let base = (y * w + x) * 4;
            out[base] = (((nx * inv_len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[base + 1] = (((ny * inv_len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[base + 2] = (((nz * inv_len) * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
            out[base + 3] = 255;
        }
    }
    decoded.rgba = out;
    decoded
}

pub struct GpuTexture {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub width: u32,
    pub height: u32,
    pub mip_levels: u32,
}

struct CachedTextureEntry {
    texture: GpuTexture,
    last_used: u64,
    avg_linear_rgb: [f32; 3],
    vram_bytes: usize,
}

fn estimate_texture_vram_bytes(width: u32, height: u32, mip_levels: u32) -> usize {
    let base = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if mip_levels > 1 {
        base.saturating_mul(4) / 3
    } else {
        base
    }
}

pub fn compute_average_linear_rgb(decoded: &DecodedTexture, color_space: TextureColorSpace) -> [f32; 3] {
    let w_px = decoded.width as usize;
    let h_px = decoded.height as usize;
    if w_px == 0 || h_px == 0 || decoded.rgba.len() < w_px * h_px * 4 {
        return [1.0, 1.0, 1.0];
    }
    let grid_x = w_px.min(16);
    let grid_y = h_px.min(16);
    let mut sum = [0.0f64; 3];
    let mut weight = 0.0f64;
    let is_srgb = matches!(color_space, TextureColorSpace::Srgb);
    for gy in 0..grid_y {
        let y = ((gy * 2 + 1) * h_px) / (grid_y * 2);
        for gx in 0..grid_x {
            let x = ((gx * 2 + 1) * w_px) / (grid_x * 2);
            let base = (y * w_px + x) * 4;
            let a = decoded.rgba[base + 3] as f64 / 255.0;
            if a <= 1e-4 {
                continue;
            }
            for c in 0..3 {
                let v = decoded.rgba[base + c] as f64 / 255.0;
                let lin = if is_srgb {
                    if v <= 0.04045 {
                        v / 12.92
                    } else {
                        ((v + 0.055) / 1.055).powf(2.4)
                    }
                } else {
                    v
                };
                sum[c] += lin * a;
            }
            weight += a;
        }
    }
    if weight <= 1e-6 {
        return [1.0, 1.0, 1.0];
    }
    [
        (sum[0] / weight).clamp(0.0, 1.0) as f32,
        (sum[1] / weight).clamp(0.0, 1.0) as f32,
        (sum[2] / weight).clamp(0.0, 1.0) as f32,
    ]
}

struct DeferredDestroyItem {
    retire_frame: u64,
    texture: GpuTexture,
}

pub struct GpuTextureCache {
    white_default: GpuTexture,
    black_default: GpuTexture,
    flat_normal_default: GpuTexture,
    white_linear_default: GpuTexture,
    sampler: vk::Sampler,
    samplers: HashMap<SamplerKey, vk::Sampler>,
    max_anisotropy: f32,
    max_image_dim: u32,
    entries: HashMap<(String, TextureColorSpace), CachedTextureEntry>,
    failed_paths: HashSet<(String, TextureColorSpace)>,
    status_by_key: HashMap<(String, TextureColorSpace), String>,
    deferred_destroy: Vec<DeferredDestroyItem>,
    access_counter: u64,
    current_frame: u64,
    frame_stamp: u64,
    in_use_stamp: Option<u64>,
    total_vram_bytes: usize,
    max_vram_bytes: usize,
}

impl GpuTextureCache {
    pub fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        max_anisotropy: f32,
    ) -> Result<Self, RenderError> {
        let clamped_anisotropy = max_anisotropy.max(1.0);
        // SAFETY: instance and physical_device are valid Vulkan handles provided by caller.
        let max_image_dim = unsafe {
            instance.get_physical_device_properties(physical_device)
        }
        .limits
        .max_image_dimension2_d;
        let sampler_ci = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::REPEAT)
            .address_mode_v(vk::SamplerAddressMode::REPEAT)
            .address_mode_w(vk::SamplerAddressMode::REPEAT)
            .anisotropy_enable(clamped_anisotropy > 1.0)
            .max_anisotropy(clamped_anisotropy)
            .min_lod(0.0)
            .max_lod(vk::LOD_CLAMP_NONE);
        let sampler = unsafe { device.create_sampler(&sampler_ci, None) }
            .map_err(RenderError::Vulkan)?;

        let white_tex = DecodedTexture {
            width: 1,
            height: 1,
            rgba: vec![255, 255, 255, 255],
        };
        let black_tex = DecodedTexture {
            width: 1,
            height: 1,
            rgba: vec![0, 0, 0, 255],
        };
        let flat_normal_tex = DecodedTexture {
            width: 1,
            height: 1,
            rgba: vec![128, 128, 255, 255],
        };

        let white_default = match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &white_tex,
            TextureColorSpace::Srgb,
        ) {
            Ok(t) => t,
            Err(e) => {
                unsafe { device.destroy_sampler(sampler, None) };
                return Err(e);
            }
        };

        let black_default = match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &black_tex,
            TextureColorSpace::Srgb,
        ) {
            Ok(t) => t,
            Err(e) => {
                unsafe {
                    destroy_gpu_texture(device, &white_default);
                    device.destroy_sampler(sampler, None);
                }
                return Err(e);
            }
        };

        let flat_normal_default = match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &flat_normal_tex,
            TextureColorSpace::Linear,
        ) {
            Ok(t) => t,
            Err(e) => {
                unsafe {
                    destroy_gpu_texture(device, &black_default);
                    destroy_gpu_texture(device, &white_default);
                    device.destroy_sampler(sampler, None);
                }
                return Err(e);
            }
        };

        let white_linear_default = match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &white_tex,
            TextureColorSpace::Linear,
        ) {
            Ok(t) => t,
            Err(e) => {
                unsafe {
                    destroy_gpu_texture(device, &flat_normal_default);
                    destroy_gpu_texture(device, &black_default);
                    destroy_gpu_texture(device, &white_default);
                    device.destroy_sampler(sampler, None);
                }
                return Err(e);
            }
        };

        let mut samplers = HashMap::new();
        samplers.insert(SamplerKey::default(), sampler);

        Ok(Self {
            white_default,
            black_default,
            flat_normal_default,
            white_linear_default,
            sampler,
            samplers,
            max_anisotropy: clamped_anisotropy,
            max_image_dim,
            entries: HashMap::new(),
            failed_paths: HashSet::new(),
            status_by_key: HashMap::new(),
            deferred_destroy: Vec::new(),
            access_counter: 0,
            current_frame: 0,
            frame_stamp: 0,
            in_use_stamp: None,
            total_vram_bytes: 0,
            max_vram_bytes: DEFAULT_TEXTURE_CACHE_BUDGET_BYTES,
        })
    }

    pub fn sampler(&self) -> vk::Sampler {
        self.sampler
    }

    pub fn get_or_create_sampler(&mut self, device: &ash::Device, key: SamplerKey) -> vk::Sampler {
        if let Some(&existing) = self.samplers.get(&key) {
            return existing;
        }
        let use_aniso = key.anisotropy_enabled(self.max_anisotropy);
        let sampler_ci = vk::SamplerCreateInfo::default()
            .mag_filter(key.filter.vk_filter())
            .min_filter(key.filter.vk_filter())
            .mipmap_mode(key.filter.vk_mipmap_mode())
            .address_mode_u(key.wrap_u.vk_address_mode())
            .address_mode_v(key.wrap_v.vk_address_mode())
            .address_mode_w(vk::SamplerAddressMode::REPEAT)
            .anisotropy_enable(use_aniso)
            .max_anisotropy(if use_aniso { self.max_anisotropy } else { 1.0 })
            .min_lod(0.0)
            .max_lod(vk::LOD_CLAMP_NONE);
        match unsafe { device.create_sampler(&sampler_ci, None) } {
            Ok(created) => {
                self.samplers.insert(key, created);
                created
            }
            Err(_) => self.sampler,
        }
    }

    pub fn white_view(&self) -> vk::ImageView {
        self.white_default.view
    }

    pub fn black_view(&self) -> vk::ImageView {
        self.black_default.view
    }

    pub fn flat_normal_view(&self) -> vk::ImageView {
        self.flat_normal_default.view
    }

    pub fn white_linear_view(&self) -> vk::ImageView {
        self.white_linear_default.view
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn pending_destroy_count(&self) -> usize {
        self.deferred_destroy.len()
    }

    pub fn status_for(&self, path: &str, color_space: TextureColorSpace) -> String {
        self.status_by_key
            .get(&(path.to_string(), color_space))
            .cloned()
            .unwrap_or_else(|| "none".to_string())
    }

    pub fn begin_frame(&mut self, device: &ash::Device, frame_index: u64) {
        self.current_frame = frame_index;
        self.in_use_stamp = Some(self.frame_stamp);
        self.frame_stamp = self.access_counter;
        let mut idx = 0;
        while idx < self.deferred_destroy.len() {
            if self.deferred_destroy[idx].retire_frame <= frame_index {
                let item = self.deferred_destroy.swap_remove(idx);
                unsafe {
                    destroy_gpu_texture(device, &item.texture);
                }
            } else {
                idx += 1;
            }
        }
    }

    pub fn set_memory_budget_mb(&mut self, budget_mb: u32) {
        let clamped_mb = budget_mb.clamp(32, 2048) as usize;
        self.max_vram_bytes = clamped_mb.saturating_mul(1024 * 1024);
        self.evict_if_full();
    }

    pub fn total_vram_bytes(&self) -> usize {
        self.total_vram_bytes
    }

    pub fn flush_deferred_destroy(&mut self, device: &ash::Device) {
        for item in self.deferred_destroy.drain(..) {
            unsafe {
                destroy_gpu_texture(device, &item.texture);
            }
        }
    }

    fn evict_if_full(&mut self) {
        while self.entries.len() >= MAX_CACHED_TEXTURES
            || (self.total_vram_bytes > self.max_vram_bytes && self.entries.len() > 1)
        {
            let lru_key = self
                .entries
                .iter()
                .filter(|(_, entry)| self.in_use_stamp.is_none_or(|stamp| entry.last_used <= stamp))
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            if let Some(key) = lru_key {
                if let Some(removed) = self.entries.remove(&key) {
                    self.total_vram_bytes = self.total_vram_bytes.saturating_sub(removed.vram_bytes);
                    self.deferred_destroy.push(DeferredDestroyItem {
                        retire_frame: self.current_frame.saturating_add(3),
                        texture: removed.texture,
                    });
                }
            } else {
                break;
            }
        }
    }

    pub fn trim_unused(&mut self, device: &ash::Device, max_idle_frames: u64) {
        let cutoff = self.current_frame.saturating_sub(max_idle_frames);
        let stale_keys: Vec<_> = self
            .entries
            .iter()
            .filter(|(_, entry)| entry.last_used <= cutoff)
            .map(|(k, _)| k.clone())
            .collect();
        for key in stale_keys {
            if let Some(removed) = self.entries.remove(&key) {
                self.total_vram_bytes = self.total_vram_bytes.saturating_sub(removed.vram_bytes);
                self.deferred_destroy.push(DeferredDestroyItem {
                    retire_frame: self.current_frame.saturating_add(3),
                    texture: removed.texture,
                });
            }
        }
        let mut idx = 0;
        while idx < self.deferred_destroy.len() {
            if self.deferred_destroy[idx].retire_frame <= self.current_frame {
                let item = self.deferred_destroy.swap_remove(idx);
                unsafe {
                    destroy_gpu_texture(device, &item.texture);
                }
            } else {
                idx += 1;
            }
        }
    }

    pub fn get_or_load(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        path: &str,
    ) -> Option<vk::ImageView> {
        self.get_or_load_with_space(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            path,
            TextureColorSpace::Srgb,
        )
    }

    pub fn get_or_load_with_space(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        path: &str,
        color_space: TextureColorSpace,
    ) -> Option<vk::ImageView> {
        let key = (path.to_string(), color_space);
        self.access_counter = self.access_counter.saturating_add(1);
        let stamp = self.access_counter;
        if let Some(existing) = self.entries.get_mut(&key) {
            existing.last_used = stamp;
            return Some(existing.texture.view);
        }
        if self.failed_paths.contains(&key) {
            return None;
        }
        let bytes = match std::fs::read(Path::new(path)) {
            Ok(b) => b,
            Err(e) => {
                self.status_by_key
                    .insert(key.clone(), format!("err_read({e})"));
                eprintln!("texture_cache: failed to read '{}': {}", path, e);
                self.failed_paths.insert(key);
                return None;
            }
        };
        // Compute budget-safe max dimension so a single decoded RGBA8+mip texture cannot exceed max_vram_bytes.
        // Estimated mipmapped RGBA8 bytes ~= (4/3) * 4 * dim^2 = 5.33 * dim^2.
        let budget_dim = if self.max_vram_bytes > 0 {
            (((self.max_vram_bytes as f64) / 5.34).sqrt().floor() as u32).max(64)
        } else {
            self.max_image_dim
        };
        let effective_dim = self.max_image_dim.min(budget_dim);
        if effective_dim < self.max_image_dim {
            eprintln!(
                "texture_cache: capping single-texture dim to {} (hw max {}) to fit {} MB VRAM budget",
                effective_dim,
                self.max_image_dim,
                self.max_vram_bytes / (1024 * 1024)
            );
        }
        let decoded = match decode_image_bytes_with_limit_and_color_space(&bytes, effective_dim, color_space) {
            Ok(tex) => {
                if matches!(color_space, TextureColorSpace::NormalMap) {
                    convert_grayscale_bump_to_normal_if_needed(tex)
                } else {
                    tex
                }
            }
            Err(e) => {
                self.status_by_key
                    .insert(key.clone(), format!("err_decode({e})"));
                eprintln!("texture_cache: failed to decode '{}': {}", path, e);
                self.failed_paths.insert(key);
                return None;
            }
        };
        match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &decoded,
            color_space,
        ) {
            Ok(gpu_tex) => {
                let mip_levels = gpu_tex.mip_levels;
                self.status_by_key.insert(
                    key.clone(),
                    format!("ok({}x{}, mips={})", decoded.width, decoded.height, mip_levels),
                );
                let vram_bytes = estimate_texture_vram_bytes(decoded.width, decoded.height, mip_levels);
                let view = gpu_tex.view;
                let avg_linear_rgb = compute_average_linear_rgb(&decoded, color_space);
                self.total_vram_bytes = self.total_vram_bytes.saturating_add(vram_bytes);
                self.entries.insert(
                    key,
                    CachedTextureEntry {
                        texture: gpu_tex,
                        last_used: stamp,
                        avg_linear_rgb,
                        vram_bytes,
                    },
                );
                self.evict_if_full();
                Some(view)
            }
            Err(e) => {
                self.status_by_key
                    .insert(key.clone(), format!("err_upload({e:?})"));
                eprintln!("texture_cache: failed to upload '{}': {:?}", path, e);
                self.failed_paths.insert(key);
                None
            }
        }
    }

    pub fn upload_decoded(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        key: &str,
        decoded: &DecodedTexture,
    ) -> Result<vk::ImageView, RenderError> {
        self.upload_decoded_with_space(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            key,
            decoded,
            TextureColorSpace::Srgb,
        )
    }

    pub fn upload_decoded_with_space(
        &mut self,
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        key: &str,
        decoded: &DecodedTexture,
        color_space: TextureColorSpace,
    ) -> Result<vk::ImageView, RenderError> {
        let full_key = (key.to_string(), color_space);
        self.access_counter = self.access_counter.saturating_add(1);
        let stamp = self.access_counter;
        if let Some(existing) = self.entries.get_mut(&full_key) {
            existing.last_used = stamp;
            return Ok(existing.texture.view);
        }
        let gpu_tex = upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            decoded,
            color_space,
        )?;
        let vram_bytes = estimate_texture_vram_bytes(decoded.width, decoded.height, gpu_tex.mip_levels);
        let view = gpu_tex.view;
        self.failed_paths.remove(&full_key);
        let avg_linear_rgb = compute_average_linear_rgb(decoded, color_space);
        self.total_vram_bytes = self.total_vram_bytes.saturating_add(vram_bytes);
        self.entries.insert(
            full_key,
            CachedTextureEntry {
                texture: gpu_tex,
                last_used: stamp,
                avg_linear_rgb,
                vram_bytes,
            },
        );
        self.evict_if_full();
        Ok(view)
    }

    pub fn cached_count(&self) -> usize {
        self.entries.len()
    }

    pub fn average_linear_rgb(&self, path: &str) -> Option<[f32; 3]> {
        let key_srgb = (path.to_string(), TextureColorSpace::Srgb);
        if let Some(entry) = self.entries.get(&key_srgb) {
            return Some(entry.avg_linear_rgb);
        }
        let key_lin = (path.to_string(), TextureColorSpace::Linear);
        self.entries.get(&key_lin).map(|e| e.avg_linear_rgb)
    }

    pub fn invalidate_path(&mut self, path: &str) {
        for space in [
            TextureColorSpace::Srgb,
            TextureColorSpace::Linear,
            TextureColorSpace::NormalMap,
        ] {
            let key = (path.to_string(), space);
            self.failed_paths.remove(&key);
            self.status_by_key.remove(&key);
            if let Some(old) = self.entries.remove(&key) {
                self.total_vram_bytes = self.total_vram_bytes.saturating_sub(old.vram_bytes);
                self.deferred_destroy.push(DeferredDestroyItem {
                    retire_frame: self.current_frame.saturating_add(3),
                    texture: old.texture,
                });
            }
        }
    }

    pub fn invalidate(&mut self, _device: &ash::Device, path: &str) {
        self.invalidate_path(path);
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        unsafe {
            for (_, entry) in self.entries.drain() {
                destroy_gpu_texture(device, &entry.texture);
            }
            self.total_vram_bytes = 0;
            for item in self.deferred_destroy.drain(..) {
                destroy_gpu_texture(device, &item.texture);
            }
            self.failed_paths.clear();
            self.status_by_key.clear();
            destroy_gpu_texture(device, &self.white_linear_default);
            destroy_gpu_texture(device, &self.flat_normal_default);
            destroy_gpu_texture(device, &self.black_default);
            destroy_gpu_texture(device, &self.white_default);
            for (_, smp) in self.samplers.drain() {
                device.destroy_sampler(smp, None);
            }
        }
    }
}

unsafe fn destroy_gpu_texture(device: &ash::Device, tex: &GpuTexture) {
    unsafe {
        device.destroy_image_view(tex.view, None);
        device.destroy_image(tex.image, None);
        device.free_memory(tex.memory, None);
    }
}

fn find_memory_type(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    type_bits: u32,
    required: vk::MemoryPropertyFlags,
) -> Result<u32, RenderError> {
    let mem_props = unsafe { instance.get_physical_device_memory_properties(physical_device) };
    for i in 0..mem_props.memory_type_count {
        if (type_bits & (1 << i)) != 0
            && mem_props.memory_types[i as usize]
                .property_flags
                .contains(required)
        {
            return Ok(i);
        }
    }
    Err(RenderError::Vulkan(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY))
}

fn build_srgb_to_linear_lut() -> [f32; 256] {
    let mut lut = [0.0f32; 256];
    let mut i = 0usize;
    while i < 256 {
        let c = i as f32 / 255.0;
        lut[i] = if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        };
        i += 1;
    }
    lut
}

fn linear_to_srgb_u8(linear: f32) -> u8 {
    let c = linear.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn downsample_rgba8_2x2(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    color_space: TextureColorSpace,
    srgb_lut: Option<&[f32; 256]>,
) -> (u32, u32, Vec<u8>) {
    let dst_w = (src_w / 2).max(1);
    let dst_h = (src_h / 2).max(1);
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let fallback_lut = if color_space == TextureColorSpace::Srgb && srgb_lut.is_none() {
        Some(build_srgb_to_linear_lut())
    } else {
        None
    };

    let odd_w = sw > 1 && (sw & 1) == 1;
    let odd_h = sh > 1 && (sh & 1) == 1;
    for y in 0..dh {
        let sy_start = (y * 2).min(sh - 1);
        let sy_end = if odd_h && y + 1 == dh {
            sh
        } else {
            (y * 2 + 2).min(sh)
        };
        for x in 0..dw {
            let sx_start = (x * 2).min(sw - 1);
            let sx_end = if odd_w && x + 1 == dw {
                sw
            } else {
                (x * 2 + 2).min(sw)
            };
            let out_idx = (y * dw + x) * 4;
            let tap_count = ((sy_end - sy_start) * (sx_end - sx_start)) as u32;

            match color_space {
                TextureColorSpace::Srgb => {
                    let lut = match srgb_lut.or(fallback_lut.as_ref()) {
                        Some(l) => l,
                        None => continue,
                    };
                    let mut r_w = 0.0_f32;
                    let mut g_w = 0.0_f32;
                    let mut b_w = 0.0_f32;
                    let mut r_u = 0.0_f32;
                    let mut g_u = 0.0_f32;
                    let mut b_u = 0.0_f32;
                    let mut w_sum = 0.0_f32;
                    let mut a_sum = 0u32;
                    for sy in sy_start..sy_end {
                        let row = sy * sw;
                        for sx in sx_start..sx_end {
                            let idx = (row + sx) * 4;
                            let lr = lut[src[idx] as usize];
                            let lg = lut[src[idx + 1] as usize];
                            let lb = lut[src[idx + 2] as usize];
                            let a_u8 = src[idx + 3];
                            let w = a_u8 as f32 / 255.0;
                            r_w += lr * w;
                            g_w += lg * w;
                            b_w += lb * w;
                            r_u += lr;
                            g_u += lg;
                            b_u += lb;
                            w_sum += w;
                            a_sum += a_u8 as u32;
                        }
                    }
                    let (r, g, b) = if w_sum > 1e-4 {
                        let inv_w = 1.0 / w_sum;
                        (r_w * inv_w, g_w * inv_w, b_w * inv_w)
                    } else {
                        let inv_n = 1.0 / (tap_count.max(1) as f32);
                        (r_u * inv_n, g_u * inv_n, b_u * inv_n)
                    };
                    let a = ((a_sum + tap_count / 2) / tap_count.max(1)) as u8;
                    dst[out_idx] = linear_to_srgb_u8(r);
                    dst[out_idx + 1] = linear_to_srgb_u8(g);
                    dst[out_idx + 2] = linear_to_srgb_u8(b);
                    dst[out_idx + 3] = a;
                }
                TextureColorSpace::Linear => {
                    let mut acc = [0u32; 4];
                    for sy in sy_start..sy_end {
                        let row = sy * sw;
                        for sx in sx_start..sx_end {
                            let idx = (row + sx) * 4;
                            for c in 0..4 {
                                acc[c] += src[idx + c] as u32;
                            }
                        }
                    }
                    for c in 0..4 {
                        dst[out_idx + c] = ((acc[c] + tap_count / 2) / tap_count.max(1)) as u8;
                    }
                }
                TextureColorSpace::NormalMap => {
                    let mut nx = 0.0_f32;
                    let mut ny = 0.0_f32;
                    let mut nz = 0.0_f32;
                    let mut a_sum = 0u32;
                    for sy in sy_start..sy_end {
                        let row = sy * sw;
                        for sx in sx_start..sx_end {
                            let idx = (row + sx) * 4;
                            nx += src[idx] as f32 * (2.0 / 255.0) - 1.0;
                            ny += src[idx + 1] as f32 * (2.0 / 255.0) - 1.0;
                            nz += src[idx + 2] as f32 * (2.0 / 255.0) - 1.0;
                            a_sum += src[idx + 3] as u32;
                        }
                    }
                    let len = (nx * nx + ny * ny + nz * nz).sqrt();
                    let (rx, ry, rz) = if len > 1e-4 {
                        (nx / len, ny / len, nz / len)
                    } else {
                        (0.0, 0.0, 1.0)
                    };
                    dst[out_idx] = ((rx * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[out_idx + 1] = ((ry * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[out_idx + 2] = ((rz * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    dst[out_idx + 3] = ((a_sum + tap_count / 2) / tap_count.max(1)) as u8;
                }
            }
        }
    }

    (dst_w, dst_h, dst)
}

fn build_packed_mip_staging(
    tex: &DecodedTexture,
    color_space: TextureColorSpace,
) -> (Vec<u8>, Vec<vk::BufferImageCopy>, u32) {
    let mip_levels = compute_mip_levels(tex.width, tex.height);
    let srgb_lut = match color_space {
        TextureColorSpace::Srgb if mip_levels > 1 => Some(build_srgb_to_linear_lut()),
        _ => None,
    };
    let approx_total = tex.rgba.len().saturating_mul(4) / 3 + 16;
    let mut staging = Vec::with_capacity(approx_total);
    let mut regions = Vec::with_capacity(mip_levels as usize);

    staging.extend_from_slice(&tex.rgba);
    regions.push(vk::BufferImageCopy {
        buffer_offset: 0,
        buffer_row_length: 0,
        buffer_image_height: 0,
        image_subresource: vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: 0,
            base_array_layer: 0,
            layer_count: 1,
        },
        image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
        image_extent: vk::Extent3D {
            width: tex.width,
            height: tex.height,
            depth: 1,
        },
    });

    let mut prev_w = tex.width;
    let mut prev_h = tex.height;
    let mut prev_data: Vec<u8> = Vec::new();

    for level in 1..mip_levels {
        let src_slice: &[u8] = if level == 1 {
            &tex.rgba
        } else {
            &prev_data
        };
        let (next_w, next_h, next_data) = downsample_rgba8_2x2(
            src_slice,
            prev_w,
            prev_h,
            color_space,
            srgb_lut.as_ref(),
        );
        let aligned_offset = (staging.len() + 3) & !3;
        if aligned_offset > staging.len() {
            staging.resize(aligned_offset, 0);
        }
        staging.extend_from_slice(&next_data);
        regions.push(vk::BufferImageCopy {
            buffer_offset: aligned_offset as vk::DeviceSize,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: level,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
            image_extent: vk::Extent3D {
                width: next_w,
                height: next_h,
                depth: 1,
            },
        });
        prev_w = next_w;
        prev_h = next_h;
        prev_data = next_data;
    }

    (staging, regions, mip_levels)
}

fn upload_rgba8_texture(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    tex: &DecodedTexture,
    color_space: TextureColorSpace,
) -> Result<GpuTexture, RenderError> {
    let expected_bytes = (tex.width as usize)
        .saturating_mul(tex.height as usize)
        .saturating_mul(4);
    if tex.width == 0 || tex.height == 0 || tex.rgba.len() != expected_bytes {
        return Err(RenderError::Vulkan(vk::Result::ERROR_INITIALIZATION_FAILED));
    }

    let format = color_space.vk_format();
    let (staging_bytes, copy_regions, mip_levels) = build_packed_mip_staging(tex, color_space);

    let size_bytes = staging_bytes.len() as vk::DeviceSize;
    let staging_ci = vk::BufferCreateInfo::default()
        .size(size_bytes)
        .usage(vk::BufferUsageFlags::TRANSFER_SRC)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let staging_buf = unsafe { device.create_buffer(&staging_ci, None) }
        .map_err(RenderError::Vulkan)?;
    let staging_req = unsafe { device.get_buffer_memory_requirements(staging_buf) };
    let staging_mem_type = find_memory_type(
        instance,
        physical_device,
        staging_req.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )?;
    let staging_alloc = vk::MemoryAllocateInfo::default()
        .allocation_size(staging_req.size)
        .memory_type_index(staging_mem_type);
    let staging_mem = unsafe { device.allocate_memory(&staging_alloc, None) }
        .map_err(RenderError::Vulkan)?;
    unsafe {
        device
            .bind_buffer_memory(staging_buf, staging_mem, 0)
            .map_err(RenderError::Vulkan)?;
        let mapped = device
            .map_memory(staging_mem, 0, size_bytes, vk::MemoryMapFlags::empty())
            .map_err(RenderError::Vulkan)? as *mut u8;
        std::ptr::copy_nonoverlapping(staging_bytes.as_ptr(), mapped, staging_bytes.len());
        device.unmap_memory(staging_mem);
    }

    let usage = vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED;

    let image_ci = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: tex.width,
            height: tex.height,
            depth: 1,
        })
        .mip_levels(mip_levels)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&image_ci, None) }.map_err(|e| {
        unsafe {
            device.destroy_buffer(staging_buf, None);
            device.free_memory(staging_mem, None);
        }
        RenderError::Vulkan(e)
    })?;
    let img_req = unsafe { device.get_image_memory_requirements(image) };
    let img_mem_type = match find_memory_type(
        instance,
        physical_device,
        img_req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    ) {
        Ok(idx) => idx,
        Err(e) => {
            unsafe {
                device.destroy_image(image, None);
                device.destroy_buffer(staging_buf, None);
                device.free_memory(staging_mem, None);
            }
            return Err(e);
        }
    };
    let img_alloc = vk::MemoryAllocateInfo::default()
        .allocation_size(img_req.size)
        .memory_type_index(img_mem_type);
    let memory = unsafe { device.allocate_memory(&img_alloc, None) }.map_err(|e| {
        unsafe {
            device.destroy_image(image, None);
            device.destroy_buffer(staging_buf, None);
            device.free_memory(staging_mem, None);
        }
        RenderError::Vulkan(e)
    })?;
    if let Err(e) = unsafe { device.bind_image_memory(image, memory, 0) } {
        unsafe {
            device.destroy_image(image, None);
            device.free_memory(memory, None);
            device.destroy_buffer(staging_buf, None);
            device.free_memory(staging_mem, None);
        }
        return Err(RenderError::Vulkan(e));
    }

    let cmd_alloc = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cmd = unsafe { device.allocate_command_buffers(&cmd_alloc) }.map_err(|e| {
        unsafe {
            device.destroy_image(image, None);
            device.free_memory(memory, None);
            device.destroy_buffer(staging_buf, None);
            device.free_memory(staging_mem, None);
        }
        RenderError::Vulkan(e)
    })?[0];

    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }.map_err(
        |e| {
            unsafe {
                device.free_command_buffers(command_pool, &[cmd]);
                device.destroy_image(image, None);
                device.free_memory(memory, None);
                device.destroy_buffer(staging_buf, None);
                device.free_memory(staging_mem, None);
            }
            RenderError::Vulkan(e)
        },
    )?;

    let upload_res: Result<(), vk::Result> = (|| unsafe {
        device.begin_command_buffer(
            cmd,
            &vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
        )?;
        let all_mips_range = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: mip_levels,
            base_array_layer: 0,
            layer_count: 1,
        };
        let to_dst = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(all_mips_range)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_dst,
        );
        device.cmd_copy_buffer_to_image(
            cmd,
            staging_buf,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &copy_regions,
        );
        let to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(all_mips_range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_read,
        );
        device.end_command_buffer(cmd)?;
        let cmd_bufs = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmd_bufs)];
        device.queue_submit(queue, &submit, fence)?;
        device.wait_for_fences(&[fence], true, u64::MAX)?;
        Ok(())
    })();

    unsafe {
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
        device.destroy_buffer(staging_buf, None);
        device.free_memory(staging_mem, None);
    }

    if let Err(e) = upload_res {
        unsafe {
            device.destroy_image(image, None);
            device.free_memory(memory, None);
        }
        return Err(RenderError::Vulkan(e));
    }

    let view_ci = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: mip_levels,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = unsafe { device.create_image_view(&view_ci, None) }.map_err(|e| {
        unsafe {
            device.destroy_image(image, None);
            device.free_memory(memory, None);
        }
        RenderError::Vulkan(e)
    })?;

    Ok(GpuTexture {
        image,
        memory,
        view,
        width: tex.width,
        height: tex.height,
        mip_levels,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        MAX_CACHED_TEXTURES, MAX_TEXTURE_DIM, TextureColorSpace, compute_mip_levels, decode_image_bytes_with_limit,
        decode_image_bytes, decode_image_file,
    };
    use ash::vk;
    use image::{ColorType, ImageEncoder};
    use std::path::Path;

    fn encode_test_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut out);
        encoder
            .write_image(rgba, width, height, ColorType::Rgba8.into())
            .unwrap();
        out
    }

    #[test]
    fn decode_image_bytes_decodes_png_and_preserves_rgba() {
        let pixels: Vec<u8> = vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128,
        ];
        let png = encode_test_png(2, 2, &pixels);
        let decoded = decode_image_bytes(&png).unwrap();
        assert_eq!(decoded.width, 2);
        assert_eq!(decoded.height, 2);
        assert_eq!(decoded.rgba, pixels);
    }

    #[test]
    fn decode_image_bytes_downscales_oversized_texture_to_max_dim() {
        let w = 1280u32;
        let h = 640u32;
        let pixels = vec![180u8; (w * h * 4) as usize];
        let png = encode_test_png(w, h, &pixels);
        let decoded = decode_image_bytes_with_limit(&png, 1024).unwrap();
        assert_eq!(decoded.width, 1024);
        assert_eq!(decoded.height, 512);
        assert!(MAX_TEXTURE_DIM >= 8192);
        let full = decode_image_bytes(&png).unwrap();
        assert_eq!(full.width, 1280);
        assert_eq!(full.height, 640);
        assert_eq!(
            decoded.rgba.len(),
            (decoded.width * decoded.height * 4) as usize
        );
    }

    #[test]
    fn decode_image_bytes_rejects_empty_and_corrupt_inputs() {
        assert!(decode_image_bytes(&[]).is_err());
        assert!(decode_image_bytes(b"not-an-image").is_err());
        assert!(decode_image_file(Path::new("/nonexistent/bbe_missing_tex.png")).is_err());
    }

    #[test]
    fn color_space_and_mip_level_helpers_match_expectations() {
        assert_eq!(TextureColorSpace::Srgb.vk_format(), vk::Format::R8G8B8A8_SRGB);
        assert_eq!(
            TextureColorSpace::Linear.vk_format(),
            vk::Format::R8G8B8A8_UNORM
        );
        assert_eq!(compute_mip_levels(1, 1), 1);
        assert_eq!(compute_mip_levels(2, 2), 2);
        assert_eq!(compute_mip_levels(1024, 512), 11);
        assert_eq!(MAX_CACHED_TEXTURES, 512);
    }

    #[test]
    fn cpu_mip_chain_distinguishes_srgb_and_linear_and_handles_odd_dimensions() {
        let checker = super::DecodedTexture {
            width: 2,
            height: 2,
            rgba: vec![
                0, 0, 0, 128,
                255, 255, 255, 128,
                255, 255, 255, 128,
                0, 0, 0, 128,
            ],
        };
        let (srgb_buf, srgb_regions, srgb_levels) =
            super::build_packed_mip_staging(&checker, TextureColorSpace::Srgb);
        assert_eq!(srgb_levels, 2);
        assert_eq!(srgb_regions.len(), 2);
        assert_eq!(srgb_regions[1].buffer_offset, 16);
        assert_eq!(srgb_regions[1].buffer_offset % 4, 0);
        let srgb_mip1 = &srgb_buf[16..20];
        assert!((srgb_mip1[0] as i32 - 188).abs() <= 1);
        assert_eq!(srgb_mip1[0], srgb_mip1[1]);
        assert_eq!(srgb_mip1[1], srgb_mip1[2]);
        assert_eq!(srgb_mip1[3], 128);

        let (lin_buf, lin_regions, lin_levels) =
            super::build_packed_mip_staging(&checker, TextureColorSpace::Linear);
        assert_eq!(lin_levels, 2);
        assert_eq!(lin_regions.len(), 2);
        assert_eq!(&lin_buf[16..20], &[128, 128, 128, 128]);

        let odd = super::DecodedTexture {
            width: 5,
            height: 3,
            rgba: vec![200u8; 5 * 3 * 4],
        };
        let (odd_buf, odd_regions, odd_levels) =
            super::build_packed_mip_staging(&odd, TextureColorSpace::Srgb);
        assert_eq!(odd_levels, 3);
        assert_eq!(odd_regions.len(), 3);
        assert_eq!(odd_regions[0].image_extent, vk::Extent3D { width: 5, height: 3, depth: 1 });
        assert_eq!(odd_regions[1].image_extent, vk::Extent3D { width: 2, height: 1, depth: 1 });
        assert_eq!(odd_regions[2].image_extent, vk::Extent3D { width: 1, height: 1, depth: 1 });
        for r in &odd_regions {
            assert_eq!(r.buffer_offset % 4, 0);
        }
        assert_eq!(odd_buf.len(), (5 * 3 + 2 * 1 + 1 * 1) * 4);
    }

    #[test]
    fn sampler_key_maps_wrap_filter_and_anisotropy_distinctly() {
        use super::{SamplerFilter, SamplerKey, SamplerWrap};
        use std::collections::HashSet;

        assert_eq!(SamplerWrap::Repeat.vk_address_mode(), vk::SamplerAddressMode::REPEAT);
        assert_eq!(
            SamplerWrap::ClampToEdge.vk_address_mode(),
            vk::SamplerAddressMode::CLAMP_TO_EDGE
        );
        assert_eq!(
            SamplerWrap::MirroredRepeat.vk_address_mode(),
            vk::SamplerAddressMode::MIRRORED_REPEAT
        );
        assert_eq!(SamplerFilter::Linear.vk_filter(), vk::Filter::LINEAR);
        assert_eq!(SamplerFilter::Nearest.vk_filter(), vk::Filter::NEAREST);
        assert_eq!(
            SamplerFilter::Linear.vk_mipmap_mode(),
            vk::SamplerMipmapMode::LINEAR
        );
        assert_eq!(
            SamplerFilter::Nearest.vk_mipmap_mode(),
            vk::SamplerMipmapMode::NEAREST
        );

        let linear_key = SamplerKey::new(
            SamplerWrap::Repeat,
            SamplerWrap::ClampToEdge,
            SamplerFilter::Linear,
        );
        let nearest_key = SamplerKey::new(
            SamplerWrap::Repeat,
            SamplerWrap::ClampToEdge,
            SamplerFilter::Nearest,
        );
        assert!(linear_key.anisotropy_enabled(8.0));
        assert!(!linear_key.anisotropy_enabled(1.0));
        assert!(!nearest_key.anisotropy_enabled(8.0));

        let mut keys = HashSet::new();
        for wu in [
            SamplerWrap::Repeat,
            SamplerWrap::ClampToEdge,
            SamplerWrap::MirroredRepeat,
        ] {
            for wv in [
                SamplerWrap::Repeat,
                SamplerWrap::ClampToEdge,
                SamplerWrap::MirroredRepeat,
            ] {
                for f in [SamplerFilter::Linear, SamplerFilter::Nearest] {
                    keys.insert(SamplerKey::new(wu, wv, f));
                }
            }
        }
        assert_eq!(keys.len(), 18);
    }

    #[test]
    fn srgb_downsample_alpha_weighted_prevents_transparent_bleed() {
        let lut = super::build_srgb_to_linear_lut();
        let block: Vec<u8> = vec![
            0, 200, 0, 255,
            255, 255, 255, 0,
            255, 255, 255, 0,
            255, 255, 255, 0,
        ];
        let (dw, dh, dst) =
            super::downsample_rgba8_2x2(&block, 2, 2, TextureColorSpace::Srgb, Some(&lut));
        assert_eq!((dw, dh), (1, 1));
        assert_eq!(dst[0], 0);
        assert_eq!(dst[1], 200);
        assert_eq!(dst[2], 0);
        assert!((dst[3] as i32 - 64).abs() <= 1);

        let all_transparent: Vec<u8> = vec![
            0, 0, 0, 0,
            255, 255, 255, 0,
            255, 255, 255, 0,
            0, 0, 0, 0,
        ];
        let (_, _, fallback) = super::downsample_rgba8_2x2(
            &all_transparent,
            2,
            2,
            TextureColorSpace::Srgb,
            Some(&lut),
        );
        assert!((fallback[0] as i32 - 188).abs() <= 1);
        assert_eq!(fallback[0], fallback[1]);
        assert_eq!(fallback[1], fallback[2]);
        assert_eq!(fallback[3], 0);
    }

    #[test]
    fn decode_image_bytes_downscale_alpha_weighted_prevents_bleed() {
        let w = 2048u32;
        let h = 64u32;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                if x < 1024 && (x % 2 == 0) && (y % 2 == 0) {
                    pixels[idx] = 16;
                    pixels[idx + 1] = 180;
                    pixels[idx + 2] = 24;
                    pixels[idx + 3] = 255;
                } else {
                    pixels[idx] = 255;
                    pixels[idx + 1] = 255;
                    pixels[idx + 2] = 255;
                    pixels[idx + 3] = 0;
                }
            }
        }
        let png = encode_test_png(w, h, &pixels);
        let decoded = decode_image_bytes_with_limit(&png, 1024).unwrap();
        assert_eq!(decoded.width, 1024);
        assert_eq!(decoded.height, 32);

        for y in 0..decoded.height {
            for x in 0..decoded.width {
                let idx = ((y * decoded.width + x) * 4) as usize;
                let px = &decoded.rgba[idx..idx + 4];
                if x < 512 {
                    assert_eq!(px[0], 16);
                    assert_eq!(px[1], 180);
                    assert_eq!(px[2], 24);
                    assert!((px[3] as i32 - 64).abs() <= 1);
                } else {
                    assert_eq!(px, &[255, 255, 255, 0]);
                }
            }
        }

        let nw = 1040u32;
        let nh = 4u32;
        let mut npixels = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                let idx = ((y * nw + x) * 4) as usize;
                if x < 500 {
                    npixels[idx] = 16;
                    npixels[idx + 1] = 180;
                    npixels[idx + 2] = 24;
                    npixels[idx + 3] = 255;
                } else {
                    npixels[idx] = 255;
                    npixels[idx + 1] = 255;
                    npixels[idx + 2] = 255;
                    npixels[idx + 3] = 0;
                }
            }
        }
        let npng = encode_test_png(nw, nh, &npixels);
        let ndecoded = decode_image_bytes_with_limit(&npng, 1024).unwrap();
        assert!(ndecoded.width <= 1024);
        assert!(ndecoded.height <= 1024);
        let mut saw_boundary_partial = false;
        for px in ndecoded.rgba.chunks_exact(4) {
            if px[3] > 0 {
                assert_eq!(px[0], 16);
                assert_eq!(px[1], 180);
                assert_eq!(px[2], 24);
                if px[3] < 255 {
                    saw_boundary_partial = true;
                }
            }
        }
        assert!(saw_boundary_partial);
    }

    #[test]
    fn grayscale_bump_map_converts_to_tangent_space_normal_map_and_preserves_rgb_normals() {
        let mut bump_rgba = vec![0u8; 4 * 4 * 4];
        for y in 0..4 {
            for x in 0..4 {
                let v = if x >= 2 { 220u8 } else { 40u8 };
                let i = (y * 4 + x) * 4;
                bump_rgba[i] = v;
                bump_rgba[i + 1] = v;
                bump_rgba[i + 2] = v;
                bump_rgba[i + 3] = 255;
            }
        }
        let bump = super::DecodedTexture {
            width: 4,
            height: 4,
            rgba: bump_rgba,
        };
        assert!(super::is_grayscale_height_map(&bump));
        let converted = super::convert_grayscale_bump_to_normal_if_needed(bump);
        assert!(!super::is_grayscale_height_map(&converted));
        for px in converted.rgba.chunks_exact(4) {
            assert!(px[2] >= 128);
        }

        let flat_normal = super::DecodedTexture {
            width: 4,
            height: 4,
            rgba: [128u8, 128, 255, 255].repeat(16),
        };
        assert!(!super::is_grayscale_height_map(&flat_normal));
        let unchanged = super::convert_grayscale_bump_to_normal_if_needed(flat_normal.clone());
        assert_eq!(unchanged.rgba, flat_normal.rgba);
    }

    #[test]
    fn normal_map_mipmap_downsample_renormalizes_normals() {
        let mut block = Vec::with_capacity(16);
        block.extend_from_slice(&[255, 128, 128, 255]);
        block.extend_from_slice(&[128, 128, 255, 255]);
        block.extend_from_slice(&[255, 128, 128, 255]);
        block.extend_from_slice(&[128, 128, 255, 255]);
        let (dw, dh, out) =
            super::downsample_rgba8_2x2(&block, 2, 2, TextureColorSpace::NormalMap, None);
        assert_eq!((dw, dh), (1, 1));
        let nx = out[0] as f32 * (2.0 / 255.0) - 1.0;
        let ny = out[1] as f32 * (2.0 / 255.0) - 1.0;
        let nz = out[2] as f32 * (2.0 / 255.0) - 1.0;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        assert!((len - 1.0).abs() < 0.03);
    }

    #[test]
    fn bump_to_normal_y_polarity_matches_tangent_bitangent_down() {
        let mut h = vec![0u8; 3 * 3 * 4];
        for y in 0..3usize {
            let val = (y as u8) * 100;
            for x in 0..3usize {
                let b = (y * 3 + x) * 4;
                h[b] = val;
                h[b + 1] = val;
                h[b + 2] = val;
                h[b + 3] = 255;
            }
        }
        let n = super::convert_grayscale_bump_to_normal_if_needed(super::DecodedTexture {
            width: 3,
            height: 3,
            rgba: h,
        });
        let center_g = n.rgba[(1 * 3 + 1) * 4 + 1];
        assert!(center_g > 128);
    }

    #[test]
    fn wave2d_resize_rgba8_filters_in_linear_space() {
        let src = [
            255u8, 255, 255, 255,
            0, 0, 0, 255,
        ];
        let dst = super::resize_rgba8_alpha_weighted(&src, 2, 1, 1, 1);
        assert_eq!(dst.len(), 4);
        assert!(
            dst[0] >= 184 && dst[0] <= 191,
            "50/50 white+black linear average must encode near sRGB 188, got {}",
            dst[0]
        );
        assert_eq!(dst[3], 255);
    }

    #[test]
    fn wave2d_downsample_npot_includes_trailing_texels_and_normal_alpha() {
        let mut src = vec![0u8; 3 * 3 * 4];
        for y in 0..3 {
            for x in 0..3 {
                let idx = (y * 3 + x) * 4;
                if x == 2 && y == 2 {
                    src[idx] = 255;
                    src[idx + 1] = 255;
                    src[idx + 2] = 255;
                }
                src[idx + 3] = 255;
            }
        }
        let (dw, dh, dst) =
            super::downsample_rgba8_2x2(&src, 3, 3, super::TextureColorSpace::Linear, None);
        assert_eq!((dw, dh), (1, 1));
        assert!(
            dst[0] >= 25 && dst[0] <= 31,
            "NPOT 3x3->1x1 must include trailing corner (255/9 ~= 28), got {}",
            dst[0]
        );

        let mut norm = vec![128u8; 2 * 2 * 4];
        for i in 0..4 {
            norm[i * 4 + 2] = 255;
            norm[i * 4 + 3] = 80;
        }
        let (_, _, ndst) =
            super::downsample_rgba8_2x2(&norm, 2, 2, super::TextureColorSpace::NormalMap, None);
        assert_eq!(ndst[3], 80, "NormalMap downsample must preserve alpha channel");
    }

    #[test]
    fn wave2d_patch_opaque_srgb_resize_filters_in_linear_space() {
        let mut img = image::RgbImage::new(2, 1);
        img.put_pixel(0, 0, image::Rgb([0, 0, 0]));
        img.put_pixel(1, 0, image::Rgb([255, 255, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .expect("encode png");
        let decoded = super::decode_image_bytes_with_limit_and_color_space(
            &png,
            1,
            TextureColorSpace::Srgb,
        )
        .expect("decode");
        assert!(
            (decoded.rgba[0] as i32 - 188).abs() <= 2,
            "opaque sRGB 50/50 white+black must average to ~188 in linear space, got {}",
            decoded.rgba[0]
        );
    }

    #[test]
    fn wave2d_patch_linear_and_normal_resize_with_alpha_no_gamma_shift() {
        let src_lin = [0u8, 0, 0, 128, 255, 255, 255, 128];
        let dst_lin = super::resize_rgba8_color_space(
            &src_lin,
            2,
            1,
            1,
            1,
            TextureColorSpace::Linear,
        );
        assert!(
            (dst_lin[0] as i32 - 128).abs() <= 1 && dst_lin[3] == 128,
            "linear texture with alpha<255 must average linearly to ~128 without sRGB shift, got {dst_lin:?}"
        );

        // Two tangent-space normals tilted +X and +Z with alpha=128 -> normalized average (~0.707, 0, ~0.707)
        let src_nrm = [255u8, 128, 128, 128, 128, 128, 255, 128];
        let dst_nrm = super::resize_rgba8_color_space(
            &src_nrm,
            2,
            1,
            1,
            1,
            TextureColorSpace::NormalMap,
        );
        let nx = dst_nrm[0] as f32 / 255.0 * 2.0 - 1.0;
        let ny = dst_nrm[1] as f32 / 255.0 * 2.0 - 1.0;
        let nz = dst_nrm[2] as f32 / 255.0 * 2.0 - 1.0;
        let len = (nx * nx + ny * ny + nz * nz).sqrt();
        assert!(
            (len - 1.0).abs() < 0.03 && dst_nrm[3] == 128,
            "normal map resize must produce unit normal and preserve alpha, got {dst_nrm:?} len={len:.3}"
        );
    }
}
