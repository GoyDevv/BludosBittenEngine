use crate::RenderError;
use ash::vk;
use image::imageops::FilterType;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const MAX_TEXTURE_DIM: u32 = 1024;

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
}

pub struct GpuTextureCache {
    white_default: GpuTexture,
    black_default: GpuTexture,
    sampler: vk::Sampler,
    entries: HashMap<String, GpuTexture>,
    failed_paths: HashSet<String>,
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
            .max_lod(1.0);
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

        let white_default = match upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            &white_tex,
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

        Ok(Self {
            white_default,
            black_default,
            sampler,
            entries: HashMap::new(),
            failed_paths: HashSet::new(),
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

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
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
        if let Some(existing) = self.entries.get(path) {
            return Some(existing.view);
        }
        if self.failed_paths.contains(path) {
            return None;
        }
        let decoded = match decode_image_file(Path::new(path)) {
            Ok(tex) => tex,
            Err(_) => {
                self.failed_paths.insert(path.to_string());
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
        ) {
            Ok(gpu_tex) => {
                let view = gpu_tex.view;
                self.entries.insert(path.to_string(), gpu_tex);
                Some(view)
            }
            Err(_) => {
                self.failed_paths.insert(path.to_string());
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
        if let Some(existing) = self.entries.get(key) {
            return Ok(existing.view);
        }
        let gpu_tex = upload_rgba8_texture(
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            decoded,
        )?;
        let view = gpu_tex.view;
        self.failed_paths.remove(key);
        self.entries.insert(key.to_string(), gpu_tex);
        Ok(view)
    }

    pub fn invalidate(&mut self, device: &ash::Device, path: &str) {
        self.failed_paths.remove(path);
        if let Some(old) = self.entries.remove(path) {
            unsafe {
                destroy_gpu_texture(device, &old);
            }
        }
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        unsafe {
            for (_, tex) in self.entries.drain() {
                destroy_gpu_texture(device, &tex);
            }
            self.failed_paths.clear();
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

fn upload_rgba8_texture(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    tex: &DecodedTexture,
) -> Result<GpuTexture, RenderError> {
    let expected_bytes = (tex.width as usize)
        .saturating_mul(tex.height as usize)
        .saturating_mul(4);
    if tex.width == 0 || tex.height == 0 || tex.rgba.len() != expected_bytes {
        return Err(RenderError::Vulkan(vk::Result::ERROR_INITIALIZATION_FAILED));
    }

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

    let image_ci = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_SRGB)
        .extent(vk::Extent3D {
            width: tex.width,
            height: tex.height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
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
        let range = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };
        let to_dst = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(range)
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
        let to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(range)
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
        .format(vk::Format::R8G8B8A8_SRGB)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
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
    })
}

#[cfg(test)]
mod tests {
    use super::{MAX_TEXTURE_DIM, decode_image_bytes, decode_image_file};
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
}
