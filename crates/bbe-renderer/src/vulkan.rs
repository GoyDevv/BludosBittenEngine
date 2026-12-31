use crate::quirks::DeviceQuirks;
use crate::{BackendKind, RenderBackend, RenderError};
use ash::vk;
use std::ffi::CStr;

pub struct PipelineCacheKey {
    pub vendor_id: u32,
    pub device_id: u32,
    pub driver_version: u32,
    pub cache_uuid: [u8; vk::UUID_SIZE],
    pub shader_hash: u64,
}

impl PipelineCacheKey {
    pub fn to_filename(&self) -> String {
        format!(
            "bbe_pso_{:04x}_{:04x}_{:08x}_{:016x}.bin",
            self.vendor_id, self.device_id, self.driver_version, self.shader_hash
        )
    }
}

pub fn select_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    prefer_16bit_shadow: bool,
) -> vk::Format {
    let candidates: &[vk::Format] = if prefer_16bit_shadow {
        &[
            vk::Format::D16_UNORM,
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
        ]
    } else {
        &[
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D16_UNORM,
        ]
    };

    for &fmt in candidates {
        let props = unsafe { instance.get_physical_device_format_properties(physical_device, fmt) };
        if props
            .optimal_tiling_features
            .contains(vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT)
        {
            return fmt;
        }
    }
    vk::Format::D16_UNORM
}

pub fn select_hdr_color_format(quirks: &DeviceQuirks) -> vk::Format {
    if quirks.use_r11g11b10f_hdr {
        vk::Format::B10G11R11_UFLOAT_PACK32
    } else {
        vk::Format::R16G16B16A16_SFLOAT
    }
}

pub fn pick_pre_transform(caps: &vk::SurfaceCapabilitiesKHR) -> vk::SurfaceTransformFlagsKHR {
    if caps.supported_transforms.contains(vk::SurfaceTransformFlagsKHR::IDENTITY) {
        vk::SurfaceTransformFlagsKHR::IDENTITY
    } else {
        caps.current_transform
    }
}

pub fn pick_pre_transform_for_live(
    caps: &vk::SurfaceCapabilitiesKHR,
) -> vk::SurfaceTransformFlagsKHR {
    let current = caps.current_transform;
    let is_cardinal = current == vk::SurfaceTransformFlagsKHR::IDENTITY
        || current == vk::SurfaceTransformFlagsKHR::ROTATE_90
        || current == vk::SurfaceTransformFlagsKHR::ROTATE_180
        || current == vk::SurfaceTransformFlagsKHR::ROTATE_270;
    if is_cardinal && caps.supported_transforms.contains(current) {
        current
    } else if caps
        .supported_transforms
        .contains(vk::SurfaceTransformFlagsKHR::IDENTITY)
    {
        vk::SurfaceTransformFlagsKHR::IDENTITY
    } else {
        current
    }
}

pub fn pre_transform_wgsl_mat2(transform: vk::SurfaceTransformFlagsKHR) -> [f32; 4] {
    if transform == vk::SurfaceTransformFlagsKHR::ROTATE_90 {
        [0.0, 1.0, -1.0, 0.0]
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_180 {
        [-1.0, 0.0, 0.0, -1.0]
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_270 {
        [0.0, -1.0, 1.0, 0.0]
    } else {
        [1.0, 0.0, 0.0, 1.0]
    }
}

pub fn pre_transform_physical_extent(
    logical: vk::Extent2D,
    transform: vk::SurfaceTransformFlagsKHR,
    caps: &vk::SurfaceCapabilitiesKHR,
) -> vk::Extent2D {
    let (raw_w, raw_h) = if transform == vk::SurfaceTransformFlagsKHR::ROTATE_90
        || transform == vk::SurfaceTransformFlagsKHR::ROTATE_270
    {
        (logical.height, logical.width)
    } else {
        (logical.width, logical.height)
    };
    let min_w = caps.min_image_extent.width;
    let max_w = caps.max_image_extent.width.max(min_w);
    let min_h = caps.min_image_extent.height;
    let max_h = caps.max_image_extent.height.max(min_h);
    vk::Extent2D {
        width: raw_w.clamp(min_w, max_w),
        height: raw_h.clamp(min_h, max_h),
    }
}

pub fn pre_transform_rect_px(
    rect: [i32; 4],
    logical: vk::Extent2D,
    physical: vk::Extent2D,
    transform: vk::SurfaceTransformFlagsKHR,
) -> vk::Rect2D {
    let w_l = logical.width as i32;
    let h_l = logical.height as i32;
    let x0 = rect[0].clamp(0, w_l);
    let y0 = rect[1].clamp(0, h_l);
    let x1 = rect[2].clamp(x0, w_l);
    let y1 = rect[3].clamp(y0, h_l);

    let (px, py, pw, ph) = if transform == vk::SurfaceTransformFlagsKHR::ROTATE_90 {
        (h_l - y1, x0, y1 - y0, x1 - x0)
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_180 {
        (w_l - x1, h_l - y1, x1 - x0, y1 - y0)
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_270 {
        (y0, w_l - x1, y1 - y0, x1 - x0)
    } else {
        (x0, y0, x1 - x0, y1 - y0)
    };

    let pw_max = physical.width as i32;
    let ph_max = physical.height as i32;
    let rx0 = px.clamp(0, pw_max);
    let ry0 = py.clamp(0, ph_max);
    let rx1 = (px + pw).clamp(rx0, pw_max);
    let ry1 = (py + ph).clamp(ry0, ph_max);

    vk::Rect2D {
        offset: vk::Offset2D { x: rx0, y: ry0 },
        extent: vk::Extent2D {
            width: (rx1 - rx0) as u32,
            height: (ry1 - ry0) as u32,
        },
    }
}

pub fn pre_transform_viewport(
    vp: [f32; 4],
    logical: vk::Extent2D,
    physical: vk::Extent2D,
    transform: vk::SurfaceTransformFlagsKHR,
) -> vk::Viewport {
    let w_l = logical.width as f32;
    let h_l = logical.height as f32;
    let x0 = vp[0].clamp(0.0, w_l);
    let y0 = vp[1].clamp(0.0, h_l);
    let x1 = (vp[0] + vp[2].max(0.0)).clamp(x0, w_l);
    let y1 = (vp[1] + vp[3].max(0.0)).clamp(y0, h_l);

    let (px, py, pw, ph) = if transform == vk::SurfaceTransformFlagsKHR::ROTATE_90 {
        (h_l - y1, x0, y1 - y0, x1 - x0)
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_180 {
        (w_l - x1, h_l - y1, x1 - x0, y1 - y0)
    } else if transform == vk::SurfaceTransformFlagsKHR::ROTATE_270 {
        (y0, w_l - x1, y1 - y0, x1 - x0)
    } else {
        (x0, y0, x1 - x0, y1 - y0)
    };

    let pw_max = physical.width as f32;
    let ph_max = physical.height as f32;
    let vx0 = px.clamp(0.0, pw_max);
    let vy0 = py.clamp(0.0, ph_max);
    let vx1 = (px + pw).clamp(vx0, pw_max);
    let vy1 = (py + ph).clamp(vy0, ph_max);

    vk::Viewport {
        x: vx0,
        y: vy0,
        width: vx1 - vx0,
        height: vy1 - vy0,
        min_depth: 0.0,
        max_depth: 1.0,
    }
}

fn pipeline_cache_filename(props: &vk::PhysicalDeviceProperties) -> String {
    let mut uuid_hex = String::with_capacity(props.pipeline_cache_uuid.len() * 2);
    for b in props.pipeline_cache_uuid {
        use std::fmt::Write as _;
        let _ = write!(&mut uuid_hex, "{:02x}", b);
    }
    format!(
        "bbe_vk_pc_{:04x}_{:04x}_{:08x}_{}.bin",
        props.vendor_id, props.device_id, props.driver_version, uuid_hex
    )
}

fn is_valid_pipeline_cache_header(bytes: &[u8], props: &vk::PhysicalDeviceProperties) -> bool {
    if bytes.len() < 32 {
        return false;
    }
    let header_size = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let header_version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let vendor_id = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    let device_id = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    header_size == 32
        && header_version == vk::PipelineCacheHeaderVersion::ONE.as_raw() as u32
        && vendor_id == props.vendor_id
        && device_id == props.device_id
        && bytes[16..32] == props.pipeline_cache_uuid[..]
}

pub fn load_pipeline_cache(
    device: &ash::Device,
    props: &vk::PhysicalDeviceProperties,
    cache_dir: Option<&std::path::Path>,
) -> vk::PipelineCache {
    let initial_data = cache_dir
        .map(|dir| dir.join(pipeline_cache_filename(props)))
        .and_then(|path| std::fs::read(path).ok())
        .filter(|bytes| is_valid_pipeline_cache_header(bytes, props));

    if let Some(ref bytes) = initial_data {
        let ci = vk::PipelineCacheCreateInfo::default().initial_data(bytes);
        if let Ok(cache) = unsafe { device.create_pipeline_cache(&ci, None) } {
            return cache;
        }
    }

    let empty_ci = vk::PipelineCacheCreateInfo::default().initial_data(&[]);
    unsafe { device.create_pipeline_cache(&empty_ci, None) }.unwrap_or(vk::PipelineCache::null())
}

pub fn save_pipeline_cache(
    device: &ash::Device,
    cache: vk::PipelineCache,
    props: &vk::PhysicalDeviceProperties,
    cache_dir: Option<&std::path::Path>,
) {
    if cache == vk::PipelineCache::null() {
        return;
    }
    let Some(dir) = cache_dir else {
        return;
    };
    let Ok(bytes) = (unsafe { device.get_pipeline_cache_data(cache) }) else {
        return;
    };
    if bytes.is_empty() {
        return;
    }
    let path = dir.join(pipeline_cache_filename(props));
    let _ = bbe_core::write_atomic_bytes(&path, &bytes);
}

pub fn select_present_mode(modes: &[vk::PresentModeKHR]) -> vk::PresentModeKHR {
    if modes.contains(&vk::PresentModeKHR::MAILBOX) {
        vk::PresentModeKHR::MAILBOX
    } else {
        vk::PresentModeKHR::FIFO
    }
}

pub fn select_present_mode_mobile(modes: &[vk::PresentModeKHR]) -> vk::PresentModeKHR {
    select_present_mode_for_preference(modes, true)
}

/// Selects a Vulkan swapchain present mode honoring the user's `vsync_mailbox` preference
/// universally across desktop and mobile without platform-specific overrides.
pub fn select_present_mode_for_preference(
    modes: &[vk::PresentModeKHR],
    prefer_mailbox: bool,
) -> vk::PresentModeKHR {
    if prefer_mailbox && modes.contains(&vk::PresentModeKHR::MAILBOX) {
        vk::PresentModeKHR::MAILBOX
    } else if modes.contains(&vk::PresentModeKHR::FIFO) {
        vk::PresentModeKHR::FIFO
    } else {
        modes.first().copied().unwrap_or(vk::PresentModeKHR::FIFO)
    }
}

pub struct VulkanTriangleRenderer {
    _entry: ash::Entry,
    instance: ash::Instance,
    surface_loader: ash::khr::surface::Instance,
    surface: vk::SurfaceKHR,
    physical_device: vk::PhysicalDevice,
    device: ash::Device,
    graphics_queue: vk::Queue,
    swapchain_loader: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swapchain_format: vk::Format,
    extent: vk::Extent2D,
    image_views: Vec<vk::ImageView>,
    render_pass: vk::RenderPass,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    framebuffers: Vec<vk::Framebuffer>,
    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    image_available: [vk::Semaphore; 2],
    render_finished: Vec<vk::Semaphore>,
    in_flight: [vk::Fence; 2],
    frame_index: usize,
    pub quirks: DeviceQuirks,
}

impl VulkanTriangleRenderer {
    #[cfg(target_os = "android")]
    pub unsafe fn new_android(
        native_window: *mut std::ffi::c_void,
        width: u32,
        height: u32,
        spirv_words: &[u32],
    ) -> Result<Self, RenderError> {
        assert!(!native_window.is_null(), "ANativeWindow pointer must be non-null");
        let entry = unsafe { ash::Entry::load() }.map_err(|_| RenderError::NoSuitableDevice)?;

        let app_info = vk::ApplicationInfo::default()
            .application_name(c"BludosBittenEngine")
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(c"BBE")
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_1);

        let ext_names = [
            ash::khr::surface::NAME.as_ptr(),
            ash::khr::android_surface::NAME.as_ptr(),
        ];
        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&ext_names);

        let instance = unsafe { entry.create_instance(&create_info, None) }
            .map_err(RenderError::Vulkan)?;
        let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
        let android_surface_loader = ash::khr::android_surface::Instance::new(&entry, &instance);

        let surface_ci = vk::AndroidSurfaceCreateInfoKHR::default().window(native_window);
        let surface = unsafe { android_surface_loader.create_android_surface(&surface_ci, None) }
            .map_err(RenderError::Vulkan)?;

        Self::init_with_surface(entry, instance, surface_loader, surface, width, height, spirv_words)
    }

    pub fn init_with_surface(
        entry: ash::Entry,
        instance: ash::Instance,
        surface_loader: ash::khr::surface::Instance,
        surface: vk::SurfaceKHR,
        width: u32,
        height: u32,
        spirv_words: &[u32],
    ) -> Result<Self, RenderError> {
        let physical_devices = unsafe { instance.enumerate_physical_devices() }
            .map_err(RenderError::Vulkan)?;

        let mut chosen = None;
        for pd in physical_devices {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            if props.api_version < vk::API_VERSION_1_1 {
                continue;
            }
            let qprops = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            for (idx, q) in qprops.iter().enumerate() {
                let present = unsafe {
                    surface_loader
                        .get_physical_device_surface_support(pd, idx as u32, surface)
                        .unwrap_or(false)
                };
                if q.queue_flags.contains(vk::QueueFlags::GRAPHICS) && present {
                    let name = unsafe {
                        CStr::from_ptr(props.device_name.as_ptr())
                            .to_string_lossy()
                            .into_owned()
                    };
                    let quirks = DeviceQuirks::detect(props.vendor_id, &name, props.api_version);
                    chosen = Some((pd, idx as u32, quirks));
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }

        let (physical_device, queue_family, quirks) =
            chosen.ok_or(RenderError::NoSuitableDevice)?;

        let priorities = [1.0f32];
        let queue_ci = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let dev_exts = [ash::khr::swapchain::NAME.as_ptr()];
        let dev_ci = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_ci)
            .enabled_extension_names(&dev_exts);

        let device = unsafe { instance.create_device(physical_device, &dev_ci, None) }
            .map_err(RenderError::Vulkan)?;
        let graphics_queue = unsafe { device.get_device_queue(queue_family, 0) };
        let swapchain_loader = ash::khr::swapchain::Device::new(&instance, &device);

        let caps = unsafe {
            surface_loader.get_physical_device_surface_capabilities(physical_device, surface)
        }
        .map_err(RenderError::Vulkan)?;
        let formats = unsafe {
            surface_loader.get_physical_device_surface_formats(physical_device, surface)
        }
        .map_err(RenderError::Vulkan)?;

        let surface_format = formats
            .iter()
            .copied()
            .find(|f| {
                f.format == vk::Format::R8G8B8A8_SRGB || f.format == vk::Format::B8G8R8A8_SRGB
            })
            .unwrap_or(formats[0]);

        let extent = if caps.current_extent.width != u32::MAX {
            caps.current_extent
        } else {
            vk::Extent2D {
                width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
                height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
            }
        };

        let image_count = (caps.min_image_count + 1)
            .min(if caps.max_image_count == 0 { u32::MAX } else { caps.max_image_count });

        let present_modes = unsafe {
            surface_loader.get_physical_device_surface_present_modes(physical_device, surface)
        }
        .unwrap_or_default();
        let present_mode = select_present_mode_mobile(&present_modes);

        let swapchain_ci = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count(image_count)
            .image_format(surface_format.format)
            .image_color_space(surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
            .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
            .pre_transform(pick_pre_transform(&caps))
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(present_mode)
            .clipped(true);

        let swapchain = unsafe { swapchain_loader.create_swapchain(&swapchain_ci, None) }
            .map_err(RenderError::Vulkan)?;
        let images = unsafe { swapchain_loader.get_swapchain_images(swapchain) }
            .map_err(RenderError::Vulkan)?;

        let mut image_views = Vec::with_capacity(images.len());
        for img in &images {
            let view_ci = vk::ImageViewCreateInfo::default()
                .image(*img)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(surface_format.format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let view = unsafe { device.create_image_view(&view_ci, None) }
                .map_err(RenderError::Vulkan)?;
            image_views.push(view);
        }

        let color_att = [vk::AttachmentDescription::default()
            .format(surface_format.format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::PRESENT_SRC_KHR)];
        let color_ref = [vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        }];
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)];
        let dep = [vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)];
        let rp_ci = vk::RenderPassCreateInfo::default()
            .attachments(&color_att)
            .subpasses(&subpass)
            .dependencies(&dep);
        let render_pass = unsafe { device.create_render_pass(&rp_ci, None) }
            .map_err(RenderError::Vulkan)?;

        let shader_ci = vk::ShaderModuleCreateInfo::default().code(spirv_words);
        let shader_mod = unsafe { device.create_shader_module(&shader_ci, None) }
            .map_err(RenderError::Vulkan)?;

        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(shader_mod)
                .name(c"vs_main"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(shader_mod)
                .name(c"fs_main"),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.width as f32,
            height: extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let scissors = [vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent,
        }];
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::CLOCKWISE)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend_state =
            vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
        let layout_ci = vk::PipelineLayoutCreateInfo::default();
        let pipeline_layout = unsafe { device.create_pipeline_layout(&layout_ci, None) }
            .map_err(RenderError::Vulkan)?;

        let pipe_ci = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .color_blend_state(&blend_state)
            .layout(pipeline_layout)
            .render_pass(render_pass)
            .subpass(0)];
        let pipeline = unsafe {
            device
                .create_graphics_pipelines(vk::PipelineCache::null(), &pipe_ci, None)
                .map_err(|(_, e)| RenderError::Vulkan(e))?
        }[0];
        unsafe { device.destroy_shader_module(shader_mod, None) };

        let mut framebuffers = Vec::with_capacity(image_views.len());
        for &view in &image_views {
            let atts = [view];
            let fb_ci = vk::FramebufferCreateInfo::default()
                .render_pass(render_pass)
                .attachments(&atts)
                .width(extent.width)
                .height(extent.height)
                .layers(1);
            let fb = unsafe { device.create_framebuffer(&fb_ci, None) }
                .map_err(RenderError::Vulkan)?;
            framebuffers.push(fb);
        }

        let pool_ci = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(queue_family);
        let command_pool = unsafe { device.create_command_pool(&pool_ci, None) }
            .map_err(RenderError::Vulkan)?;
        let alloc_ci = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(2);
        let command_buffers = unsafe { device.allocate_command_buffers(&alloc_ci) }
            .map_err(RenderError::Vulkan)?;

        let sem_ci = vk::SemaphoreCreateInfo::default();
        let fence_ci = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        let image_available = [
            unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
            unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
        ];
        let mut render_finished = Vec::with_capacity(images.len());
        for _ in 0..images.len() {
            render_finished.push(
                unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
            );
        }
        let in_flight = [
            unsafe { device.create_fence(&fence_ci, None) }.map_err(RenderError::Vulkan)?,
            unsafe { device.create_fence(&fence_ci, None) }.map_err(RenderError::Vulkan)?,
        ];

        Ok(Self {
            _entry: entry,
            instance,
            surface_loader,
            surface,
            physical_device,
            device,
            graphics_queue,
            swapchain_loader,
            swapchain,
            swapchain_format: surface_format.format,
            extent,
            image_views,
            render_pass,
            pipeline_layout,
            pipeline,
            framebuffers,
            command_pool,
            command_buffers,
            image_available,
            render_finished,
            in_flight,
            frame_index: 0,
            quirks,
        })
    }

    pub fn swapchain_format(&self) -> vk::Format {
        self.swapchain_format
    }

    pub fn physical_device(&self) -> vk::PhysicalDevice {
        self.physical_device
    }
}

impl RenderBackend for VulkanTriangleRenderer {
    fn kind(&self) -> BackendKind {
        BackendKind::Vulkan
    }

    fn resize(&mut self, _width: u32, _height: u32) -> Result<(), RenderError> {
        Ok(())
    }

    fn render_frame(&mut self) -> Result<(), RenderError> {
        let fi = self.frame_index;
        let fence = self.in_flight[fi];
        unsafe {
            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(RenderError::Vulkan)?;
        }

        let (img_idx, _) = match unsafe {
            self.swapchain_loader.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.image_available[fi],
                vk::Fence::null(),
            )
        } {
            Ok(pair) => pair,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Err(RenderError::SurfaceLost),
            Err(e) => return Err(RenderError::Vulkan(e)),
        };

        unsafe {
            self.device
                .reset_fences(&[fence])
                .map_err(RenderError::Vulkan)?;
            let cmd = self.command_buffers[fi];
            self.device
                .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
                .map_err(RenderError::Vulkan)?;
            let begin = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device
                .begin_command_buffer(cmd, &begin)
                .map_err(RenderError::Vulkan)?;

            let clear = [vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.06, 0.07, 0.09, 1.0],
                },
            }];
            let rp_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.render_pass)
                .framebuffer(self.framebuffers[img_idx as usize])
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.extent,
                })
                .clear_values(&clear);

            self.device
                .cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            self.device.cmd_draw(cmd, 3, 1, 0, 0);
            self.device.cmd_end_render_pass(cmd);
            self.device
                .end_command_buffer(cmd)
                .map_err(RenderError::Vulkan)?;

            let wait_sems = [self.image_available[fi]];
            let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
            let sig_sems = [self.render_finished[img_idx as usize]];
            let cmds = [cmd];
            let submit = [vk::SubmitInfo::default()
                .wait_semaphores(&wait_sems)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmds)
                .signal_semaphores(&sig_sems)];
            self.device
                .queue_submit(self.graphics_queue, &submit, fence)
                .map_err(RenderError::Vulkan)?;

            let swapchains = [self.swapchain];
            let indices = [img_idx];
            let present = vk::PresentInfoKHR::default()
                .wait_semaphores(&sig_sems)
                .swapchains(&swapchains)
                .image_indices(&indices);
            match self
                .swapchain_loader
                .queue_present(self.graphics_queue, &present)
            {
                Ok(_) | Err(vk::Result::SUBOPTIMAL_KHR) => {}
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Err(RenderError::SurfaceLost),
                Err(e) => return Err(RenderError::Vulkan(e)),
            }
        }

        self.frame_index = (self.frame_index + 1) & 1;
        Ok(())
    }
}

impl Drop for VulkanTriangleRenderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            for f in self.in_flight {
                self.device.destroy_fence(f, None);
            }
            for s in self.image_available {
                self.device.destroy_semaphore(s, None);
            }
            for s in &self.render_finished {
                self.device.destroy_semaphore(*s, None);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            for &fb in &self.framebuffers {
                self.device.destroy_framebuffer(fb, None);
            }
            self.device.destroy_pipeline(self.pipeline, None);
            self.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            self.device.destroy_render_pass(self.render_pass, None);
            for &v in &self.image_views {
                self.device.destroy_image_view(v, None);
            }
            self.swapchain_loader
                .destroy_swapchain(self.swapchain, None);
            self.device.destroy_device(None);
            self.surface_loader.destroy_surface(self.surface, None);
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::select_present_mode;
    use ash::vk;

    #[test]
    fn select_present_mode_prefers_mailbox_over_fifo() {
        assert_eq!(
            select_present_mode(&[vk::PresentModeKHR::FIFO, vk::PresentModeKHR::MAILBOX]),
            vk::PresentModeKHR::MAILBOX
        );
        assert_eq!(
            select_present_mode(&[vk::PresentModeKHR::FIFO, vk::PresentModeKHR::IMMEDIATE]),
            vk::PresentModeKHR::FIFO
        );
        assert_eq!(select_present_mode(&[]), vk::PresentModeKHR::FIFO);
        assert_eq!(
            super::select_present_mode_mobile(&[
                vk::PresentModeKHR::MAILBOX,
                vk::PresentModeKHR::FIFO,
            ]),
            vk::PresentModeKHR::MAILBOX
        );
        assert_eq!(super::select_present_mode_mobile(&[]), vk::PresentModeKHR::FIFO);
        assert_eq!(
            super::select_present_mode_mobile(&[vk::PresentModeKHR::IMMEDIATE]),
            vk::PresentModeKHR::IMMEDIATE
        );
        assert_eq!(
            super::select_present_mode_for_preference(
                &[vk::PresentModeKHR::FIFO, vk::PresentModeKHR::MAILBOX],
                false
            ),
            vk::PresentModeKHR::FIFO
        );
        assert_eq!(
            super::select_present_mode_for_preference(
                &[vk::PresentModeKHR::FIFO, vk::PresentModeKHR::MAILBOX],
                true
            ),
            vk::PresentModeKHR::MAILBOX
        );
    }

    #[test]
    fn pick_pre_transform_for_live_respects_supported_cardinal_rotations() {
        let cardinal = vk::SurfaceTransformFlagsKHR::IDENTITY
            | vk::SurfaceTransformFlagsKHR::ROTATE_90
            | vk::SurfaceTransformFlagsKHR::ROTATE_180
            | vk::SurfaceTransformFlagsKHR::ROTATE_270;
        for rot in [
            vk::SurfaceTransformFlagsKHR::IDENTITY,
            vk::SurfaceTransformFlagsKHR::ROTATE_90,
            vk::SurfaceTransformFlagsKHR::ROTATE_180,
            vk::SurfaceTransformFlagsKHR::ROTATE_270,
        ] {
            let caps = vk::SurfaceCapabilitiesKHR {
                current_transform: rot,
                supported_transforms: cardinal,
                ..Default::default()
            };
            assert_eq!(super::pick_pre_transform_for_live(&caps), rot);
        }

        let mirror_caps = vk::SurfaceCapabilitiesKHR {
            current_transform: vk::SurfaceTransformFlagsKHR::HORIZONTAL_MIRROR,
            supported_transforms: vk::SurfaceTransformFlagsKHR::IDENTITY
                | vk::SurfaceTransformFlagsKHR::HORIZONTAL_MIRROR,
            ..Default::default()
        };
        assert_eq!(
            super::pick_pre_transform_for_live(&mirror_caps),
            vk::SurfaceTransformFlagsKHR::IDENTITY
        );

        let fallback_caps = vk::SurfaceCapabilitiesKHR {
            current_transform: vk::SurfaceTransformFlagsKHR::HORIZONTAL_MIRROR,
            supported_transforms: vk::SurfaceTransformFlagsKHR::HORIZONTAL_MIRROR,
            ..Default::default()
        };
        assert_eq!(
            super::pick_pre_transform_for_live(&fallback_caps),
            vk::SurfaceTransformFlagsKHR::HORIZONTAL_MIRROR
        );
    }

    #[test]
    fn pre_transform_wgsl_mat2_all_rotations() {
        assert_eq!(
            super::pre_transform_wgsl_mat2(vk::SurfaceTransformFlagsKHR::IDENTITY),
            [1.0, 0.0, 0.0, 1.0]
        );
        assert_eq!(
            super::pre_transform_wgsl_mat2(vk::SurfaceTransformFlagsKHR::ROTATE_90),
            [0.0, 1.0, -1.0, 0.0]
        );
        assert_eq!(
            super::pre_transform_wgsl_mat2(vk::SurfaceTransformFlagsKHR::ROTATE_180),
            [-1.0, 0.0, 0.0, -1.0]
        );
        assert_eq!(
            super::pre_transform_wgsl_mat2(vk::SurfaceTransformFlagsKHR::ROTATE_270),
            [0.0, -1.0, 1.0, 0.0]
        );
    }

    #[test]
    fn pre_transform_physical_extent_all_rotations() {
        let logical = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let caps = vk::SurfaceCapabilitiesKHR {
            min_image_extent: vk::Extent2D {
                width: 64,
                height: 64,
            },
            max_image_extent: vk::Extent2D {
                width: 4096,
                height: 4096,
            },
            ..Default::default()
        };
        assert_eq!(
            super::pre_transform_physical_extent(
                logical,
                vk::SurfaceTransformFlagsKHR::IDENTITY,
                &caps
            ),
            vk::Extent2D {
                width: 1280,
                height: 720,
            }
        );
        assert_eq!(
            super::pre_transform_physical_extent(
                logical,
                vk::SurfaceTransformFlagsKHR::ROTATE_90,
                &caps
            ),
            vk::Extent2D {
                width: 720,
                height: 1280,
            }
        );
        assert_eq!(
            super::pre_transform_physical_extent(
                logical,
                vk::SurfaceTransformFlagsKHR::ROTATE_180,
                &caps
            ),
            vk::Extent2D {
                width: 1280,
                height: 720,
            }
        );
        assert_eq!(
            super::pre_transform_physical_extent(
                logical,
                vk::SurfaceTransformFlagsKHR::ROTATE_270,
                &caps
            ),
            vk::Extent2D {
                width: 720,
                height: 1280,
            }
        );

        let clamped_caps = vk::SurfaceCapabilitiesKHR {
            min_image_extent: vk::Extent2D {
                width: 800,
                height: 800,
            },
            max_image_extent: vk::Extent2D {
                width: 1000,
                height: 1000,
            },
            ..Default::default()
        };
        assert_eq!(
            super::pre_transform_physical_extent(
                logical,
                vk::SurfaceTransformFlagsKHR::ROTATE_90,
                &clamped_caps
            ),
            vk::Extent2D {
                width: 800,
                height: 1000,
            }
        );
    }

    #[test]
    fn pre_transform_rect_px_all_rotations() {
        let logical = vk::Extent2D {
            width: 800,
            height: 600,
        };
        let phys_same = vk::Extent2D {
            width: 800,
            height: 600,
        };
        let phys_swap = vk::Extent2D {
            width: 600,
            height: 800,
        };
        let rect = [100, 50, 300, 200];

        assert_eq!(
            super::pre_transform_rect_px(
                rect,
                logical,
                phys_same,
                vk::SurfaceTransformFlagsKHR::IDENTITY
            ),
            vk::Rect2D {
                offset: vk::Offset2D { x: 100, y: 50 },
                extent: vk::Extent2D {
                    width: 200,
                    height: 150,
                },
            }
        );
        assert_eq!(
            super::pre_transform_rect_px(
                rect,
                logical,
                phys_swap,
                vk::SurfaceTransformFlagsKHR::ROTATE_90
            ),
            vk::Rect2D {
                offset: vk::Offset2D { x: 400, y: 100 },
                extent: vk::Extent2D {
                    width: 150,
                    height: 200,
                },
            }
        );
        assert_eq!(
            super::pre_transform_rect_px(
                rect,
                logical,
                phys_same,
                vk::SurfaceTransformFlagsKHR::ROTATE_180
            ),
            vk::Rect2D {
                offset: vk::Offset2D { x: 500, y: 400 },
                extent: vk::Extent2D {
                    width: 200,
                    height: 150,
                },
            }
        );
        assert_eq!(
            super::pre_transform_rect_px(
                rect,
                logical,
                phys_swap,
                vk::SurfaceTransformFlagsKHR::ROTATE_270
            ),
            vk::Rect2D {
                offset: vk::Offset2D { x: 50, y: 500 },
                extent: vk::Extent2D {
                    width: 150,
                    height: 200,
                },
            }
        );
    }

    #[test]
    fn pre_transform_viewport_all_rotations() {
        let logical = vk::Extent2D {
            width: 800,
            height: 600,
        };
        let phys_same = vk::Extent2D {
            width: 800,
            height: 600,
        };
        let phys_swap = vk::Extent2D {
            width: 600,
            height: 800,
        };
        let vp = [100.0, 50.0, 200.0, 150.0];
        let unpack = |v: vk::Viewport| (v.x, v.y, v.width, v.height, v.min_depth, v.max_depth);

        assert_eq!(
            unpack(super::pre_transform_viewport(
                vp,
                logical,
                phys_same,
                vk::SurfaceTransformFlagsKHR::IDENTITY
            )),
            (100.0, 50.0, 200.0, 150.0, 0.0, 1.0)
        );
        assert_eq!(
            unpack(super::pre_transform_viewport(
                vp,
                logical,
                phys_swap,
                vk::SurfaceTransformFlagsKHR::ROTATE_90
            )),
            (400.0, 100.0, 150.0, 200.0, 0.0, 1.0)
        );
        assert_eq!(
            unpack(super::pre_transform_viewport(
                vp,
                logical,
                phys_same,
                vk::SurfaceTransformFlagsKHR::ROTATE_180
            )),
            (500.0, 400.0, 200.0, 150.0, 0.0, 1.0)
        );
        assert_eq!(
            unpack(super::pre_transform_viewport(
                vp,
                logical,
                phys_swap,
                vk::SurfaceTransformFlagsKHR::ROTATE_270
            )),
            (50.0, 500.0, 150.0, 200.0, 0.0, 1.0)
        );
    }

    #[test]
    fn pipeline_cache_filename_encodes_device_key() {
        let mut props = vk::PhysicalDeviceProperties::default();
        props.vendor_id = 0x13b5;
        props.device_id = 0x7212;
        props.driver_version = 0x00260001;
        props.pipeline_cache_uuid = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
            0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe,
        ];
        assert_eq!(
            super::pipeline_cache_filename(&props),
            "bbe_vk_pc_13b5_7212_00260001_0123456789abcdef1032547698badcfe.bin"
        );
    }

    #[test]
    fn pipeline_cache_header_validation_checks_all_fields() {
        let mut props = vk::PhysicalDeviceProperties::default();
        props.vendor_id = 0x13b5;
        props.device_id = 0x7212;
        props.pipeline_cache_uuid = [
            0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef,
            0x10, 0x32, 0x54, 0x76, 0x98, 0xba, 0xdc, 0xfe,
        ];

        let mut valid = Vec::with_capacity(40);
        valid.extend_from_slice(&32u32.to_le_bytes());
        valid.extend_from_slice(&(vk::PipelineCacheHeaderVersion::ONE.as_raw() as u32).to_le_bytes());
        valid.extend_from_slice(&props.vendor_id.to_le_bytes());
        valid.extend_from_slice(&props.device_id.to_le_bytes());
        valid.extend_from_slice(&props.pipeline_cache_uuid);
        assert!(super::is_valid_pipeline_cache_header(&valid, &props));

        valid.extend_from_slice(&[0xaa, 0xbb, 0xcc, 0xdd]);
        assert!(super::is_valid_pipeline_cache_header(&valid, &props));

        assert!(!super::is_valid_pipeline_cache_header(&valid[..31], &props));

        let mut bad_size = valid.clone();
        bad_size[0..4].copy_from_slice(&16u32.to_le_bytes());
        assert!(!super::is_valid_pipeline_cache_header(&bad_size, &props));

        let mut bad_version = valid.clone();
        bad_version[4..8].copy_from_slice(&2u32.to_le_bytes());
        assert!(!super::is_valid_pipeline_cache_header(&bad_version, &props));

        let mut bad_vendor = valid.clone();
        bad_vendor[8..12].copy_from_slice(&0x10deu32.to_le_bytes());
        assert!(!super::is_valid_pipeline_cache_header(&bad_vendor, &props));

        let mut bad_device = valid.clone();
        bad_device[12..16].copy_from_slice(&0x9999u32.to_le_bytes());
        assert!(!super::is_valid_pipeline_cache_header(&bad_device, &props));

        let mut bad_uuid = valid.clone();
        bad_uuid[31] ^= 0xff;
        assert!(!super::is_valid_pipeline_cache_header(&bad_uuid, &props));
    }
}
