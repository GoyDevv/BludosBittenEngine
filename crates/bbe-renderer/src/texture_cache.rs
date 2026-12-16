use crate::RenderError;
use ash::vk;
use image::imageops::FilterType;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const MAX_TEXTURE_DIM: u32 = 1024;
pub const MAX_CACHED_TEXTURES: usize = 128;

#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug)]
pub enum TextureColorSpace {
    Srgb,
    Linear,
}

impl TextureColorSpace {
    pub fn vk_format(self) -> vk::Format {
        match self {
            Self::Srgb => vk::Format::R8G8B8A8_SRGB,
            Self::Linear => vk::Format::R8G8B8A8_UNORM,
        }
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

pub fn decode_image_bytes(bytes: &[u8]) -> Result<DecodedTexture, String> {
    if bytes.is_empty() {
        return Err("empty image buffer".to_string());
    }
    let dyn_img = image::load_from_memory(bytes)
        .map_err(|e| format!("failed to decode image bytes: {}", e))?;
    let (w, h) = (dyn_img.width(), dyn_img.height());
    if w == 0 || h == 0 {
        return Err("decoded image has zero dimension".to_string());
    }
    let resized = if w > MAX_TEXTURE_DIM || h > MAX_TEXTURE_DIM {
        let scale = (MAX_TEXTURE_DIM as f32 / w as f32).min(MAX_TEXTURE_DIM as f32 / h as f32);
        let target_w = ((w as f32 * scale).round() as u32).clamp(1, MAX_TEXTURE_DIM);
        let target_h = ((h as f32 * scale).round() as u32).clamp(1, MAX_TEXTURE_DIM);
        dyn_img.resize_exact(target_w, target_h, FilterType::Triangle)
    } else {
        dyn_img
    };
    let rgba_img = resized.to_rgba8();
    let (out_w, out_h) = rgba_img.dimensions();
    Ok(DecodedTexture {
        width: out_w,
        height: out_h,
        rgba: rgba_img.into_raw(),
    })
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
    entries: HashMap<(String, TextureColorSpace), CachedTextureEntry>,
    failed_paths: HashSet<(String, TextureColorSpace)>,
    deferred_destroy: Vec<DeferredDestroyItem>,
    access_counter: u64,
    current_frame: u64,
}

impl GpuTextureCache {
    pub fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
    ) -> Result<Self, RenderError> {
        let sampler_ci = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::REPEAT)
            .address_mode_v(vk::SamplerAddressMode::REPEAT)
            .address_mode_w(vk::SamplerAddressMode::REPEAT)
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

        Ok(Self {
            white_default,
            black_default,
            flat_normal_default,
            white_linear_default,
            sampler,
            entries: HashMap::new(),
            failed_paths: HashSet::new(),
            deferred_destroy: Vec::new(),
            access_counter: 0,
            current_frame: 0,
        })
    }

    pub fn sampler(&self) -> vk::Sampler {
        self.sampler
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

    pub fn begin_frame(&mut self, device: &ash::Device, frame_index: u64) {
        self.current_frame = frame_index;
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

    fn evict_if_full(&mut self) {
        while self.entries.len() >= MAX_CACHED_TEXTURES {
            let lru_key = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone());
            if let Some(key) = lru_key {
                if let Some(removed) = self.entries.remove(&key) {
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
        let decoded = match decode_image_file(Path::new(path)) {
            Ok(tex) => tex,
            Err(err) => {
                eprintln!("texture_cache: failed to load '{}': {}", path, err);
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
                self.evict_if_full();
                let view = gpu_tex.view;
                self.entries.insert(
                    key,
                    CachedTextureEntry {
                        texture: gpu_tex,
                        last_used: stamp,
                    },
                );
                Some(view)
            }
            Err(err) => {
                eprintln!("texture_cache: failed to upload '{}': {:?}", path, err);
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
        self.evict_if_full();
        let view = gpu_tex.view;
        self.failed_paths.remove(&full_key);
        self.entries.insert(
            full_key,
            CachedTextureEntry {
                texture: gpu_tex,
                last_used: stamp,
            },
        );
        Ok(view)
    }

    pub fn invalidate_path(&mut self, path: &str) {
        for space in [TextureColorSpace::Srgb, TextureColorSpace::Linear] {
            let key = (path.to_string(), space);
            self.failed_paths.remove(&key);
            if let Some(old) = self.entries.remove(&key) {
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
            for item in self.deferred_destroy.drain(..) {
                destroy_gpu_texture(device, &item.texture);
            }
            self.failed_paths.clear();
            destroy_gpu_texture(device, &self.white_linear_default);
            destroy_gpu_texture(device, &self.flat_normal_default);
            destroy_gpu_texture(device, &self.black_default);
            destroy_gpu_texture(device, &self.white_default);
            device.destroy_sampler(self.sampler, None);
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

fn format_supports_linear_blit(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    format: vk::Format,
) -> bool {
    let props = unsafe { instance.get_physical_device_format_properties(physical_device, format) };
    let required = vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::BLIT_SRC
        | vk::FormatFeatureFlags::BLIT_DST;
    props.optimal_tiling_features.contains(required)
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
    let can_gen_mips = (tex.width > 1 || tex.height > 1)
        && format_supports_linear_blit(instance, physical_device, format);
    let mip_levels = if can_gen_mips {
        compute_mip_levels(tex.width, tex.height)
    } else {
        1
    };

    let size_bytes = tex.rgba.len() as vk::DeviceSize;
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
        std::ptr::copy_nonoverlapping(tex.rgba.as_ptr(), mapped, tex.rgba.len());
        device.unmap_memory(staging_mem);
    }

    let usage = if mip_levels > 1 {
        vk::ImageUsageFlags::TRANSFER_SRC
            | vk::ImageUsageFlags::TRANSFER_DST
            | vk::ImageUsageFlags::SAMPLED
    } else {
        vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED
    };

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
        let region = [vk::BufferImageCopy {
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
        }];
        device.cmd_copy_buffer_to_image(
            cmd,
            staging_buf,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &region,
        );

        let mut mip_w = tex.width as i32;
        let mut mip_h = tex.height as i32;
        for level in 1..mip_levels {
            let prev_range = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: level - 1,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            };
            let prev_to_src = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(prev_range)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &prev_to_src,
            );

            let next_w = (mip_w / 2).max(1);
            let next_h = (mip_h / 2).max(1);
            let blit = [vk::ImageBlit {
                src_subresource: vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: level - 1,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                src_offsets: [
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D {
                        x: mip_w,
                        y: mip_h,
                        z: 1,
                    },
                ],
                dst_subresource: vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: level,
                    base_array_layer: 0,
                    layer_count: 1,
                },
                dst_offsets: [
                    vk::Offset3D { x: 0, y: 0, z: 0 },
                    vk::Offset3D {
                        x: next_w,
                        y: next_h,
                        z: 1,
                    },
                ],
            }];
            device.cmd_blit_image(
                cmd,
                image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &blit,
                vk::Filter::LINEAR,
            );

            let prev_to_read = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(prev_range)
                .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)];
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &prev_to_read,
            );

            mip_w = next_w;
            mip_h = next_h;
        }

        let last_range = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: mip_levels - 1,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        let last_to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(last_range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &last_to_read,
        );
        device.end_command_buffer(cmd)?;
        let cmd_bufs = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmd_bufs)];
        device.queue_submit(queue, &submit, vk::Fence::null())?;
        device.queue_wait_idle(queue)?;
        Ok(())
    })();

    unsafe {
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
        MAX_CACHED_TEXTURES, MAX_TEXTURE_DIM, TextureColorSpace, compute_mip_levels,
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
        let decoded = decode_image_bytes(&png).unwrap();
        assert_eq!(decoded.width, MAX_TEXTURE_DIM);
        assert_eq!(decoded.height, MAX_TEXTURE_DIM / 2);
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
        assert_eq!(MAX_CACHED_TEXTURES, 128);
    }
}
