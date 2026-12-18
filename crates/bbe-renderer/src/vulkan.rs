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

pub fn select_present_mode(modes: &[vk::PresentModeKHR]) -> vk::PresentModeKHR {
    if modes.contains(&vk::PresentModeKHR::MAILBOX) {
        vk::PresentModeKHR::MAILBOX
    } else {
        vk::PresentModeKHR::FIFO
    }
}

pub fn select_present_mode_mobile(modes: &[vk::PresentModeKHR]) -> vk::PresentModeKHR {
    if modes.contains(&vk::PresentModeKHR::FIFO) {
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
            vk::PresentModeKHR::FIFO
        );
        assert_eq!(super::select_present_mode_mobile(&[]), vk::PresentModeKHR::FIFO);
        assert_eq!(
            super::select_present_mode_mobile(&[vk::PresentModeKHR::IMMEDIATE]),
            vk::PresentModeKHR::IMMEDIATE
        );
    }
}
