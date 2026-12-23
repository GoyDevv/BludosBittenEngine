use crate::gi::DfgLut;
use crate::mesh::{AttributeVertex, PositionVertex, SplitMesh};
use crate::pbr_shader::{PBR_WGSL, SHADOW_WGSL};
use crate::skybox::{AtmosphereParams, AtmosphereUniform, SKY_ENV_OCT_SIZE, SKYBOX_LUT_WGSL, TRANSMITTANCE_LUT_HEIGHT, TRANSMITTANCE_LUT_WIDTH, TransmittanceLut, bake_sky_octahedral_rgba16f_mips, bake_sky_sh};
use crate::{RenderError, compile_wgsl};
use ash::vk;
use bbe_core::{Mat4, Vec3};
use std::ffi::CStr;
use std::time::Instant;

const SHADOW_SIZE: u32 = 2048;
const SKY_SH_SAMPLES: u32 = 512;

#[repr(C)]
#[derive(Copy, Clone)]
struct SceneUniform {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sh_irradiance: [[f32; 4]; 9],
    point_lights_pos_range: [[f32; 4]; 4],
    point_lights_color_int: [[f32; 4]; 4],
    point_lights_dir_cos_outer: [[f32; 4]; 4],
    point_lights_spot_params: [[f32; 4]; 4],
    point_light_count: [u32; 4],
    fog_color_density: [f32; 4],
    post_params_a: [f32; 4],
    post_params_b: [f32; 4],
    post_params_c: [f32; 4],
    post_params_d: [f32; 4],
    post_params_e: [f32; 4],
    camera_velocity: [f32; 4],
    screen_size: [f32; 4],
}

struct BufferAlloc {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
}

struct ImageAlloc {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
}

#[derive(Clone, Debug)]
pub struct SteadyStateTimings {
    pub setup_ms: f64,
    pub warmup_ms: f64,
    pub frame_ms: Vec<f64>,
    pub avg_ms: f64,
    pub min_ms: f64,
    pub max_ms: f64,
}

pub struct VulkanPbrOffscreenRenderer {
    _entry: ash::Entry,
    instance: ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    device_name: String,
}

impl VulkanPbrOffscreenRenderer {
    pub fn new() -> Result<Self, RenderError> {
        let entry = unsafe { ash::Entry::load().map_err(|_| RenderError::NoSuitableDevice)? };
        let app_name = c"BludosBittenEngine";
        let engine_name = c"BBE";
        let app_info = vk::ApplicationInfo::default()
            .application_name(app_name)
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(engine_name)
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_1);

        let create_info = vk::InstanceCreateInfo::default().application_info(&app_info);
        let instance = unsafe {
            entry
                .create_instance(&create_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let physical_devices = unsafe {
            instance
                .enumerate_physical_devices()
                .map_err(RenderError::Vulkan)?
        };

        let mut chosen = None;
        for pd in physical_devices {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            let qprops = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            let qidx = qprops
                .iter()
                .position(|q| q.queue_flags.contains(vk::QueueFlags::GRAPHICS));
            if let Some(q) = qidx {
                let name = unsafe {
                    CStr::from_ptr(props.device_name.as_ptr())
                        .to_string_lossy()
                        .into_owned()
                };
                let priority = match props.device_type {
                    vk::PhysicalDeviceType::DISCRETE_GPU => 3,
                    vk::PhysicalDeviceType::INTEGRATED_GPU => 2,
                    vk::PhysicalDeviceType::CPU => 1,
                    _ => 0,
                };
                if chosen.as_ref().is_none_or(|(_, _, _, p)| priority > *p) {
                    chosen = Some((pd, q as u32, name, priority));
                }
            }
        }

        let (physical_device, queue_family, device_name, _) =
            chosen.ok_or(RenderError::NoSuitableDevice)?;

        let priorities = [1.0f32];
        let queue_infos = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let device_info = vk::DeviceCreateInfo::default().queue_create_infos(&queue_infos);
        let device = unsafe {
            instance
                .create_device(physical_device, &device_info, None)
                .map_err(RenderError::Vulkan)?
        };
        let queue = unsafe { device.get_device_queue(queue_family, 0) };

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe {
            device
                .create_command_pool(&pool_info, None)
                .map_err(RenderError::Vulkan)?
        };

        Ok(Self {
            _entry: entry,
            instance,
            physical_device,
            device,
            queue,
            command_pool,
            device_name,
        })
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn render_showcase(&self, width: u32, height: u32) -> Result<Vec<u8>, RenderError> {
        let mesh = SplitMesh::build_pbr_showcase();
        self.render_mesh(&mesh, width, height)
    }

    pub fn benchmark_showcase_steady_state(
        &self,
        width: u32,
        height: u32,
        warmup_frames: usize,
        measured_frames: usize,
    ) -> Result<(Vec<u8>, SteadyStateTimings), RenderError> {
        let mesh = SplitMesh::build_pbr_showcase();
        self.benchmark_mesh_steady_state(&mesh, width, height, warmup_frames, measured_frames)
    }

    pub fn render_mesh(
        &self,
        mesh: &SplitMesh,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, RenderError> {
        self.benchmark_mesh_steady_state(mesh, width, height, 0, 1)
            .map(|(pixels, _)| pixels)
    }

    pub fn benchmark_mesh_steady_state(
        &self,
        mesh: &SplitMesh,
        width: u32,
        height: u32,
        warmup_frames: usize,
        measured_frames: usize,
    ) -> Result<(Vec<u8>, SteadyStateTimings), RenderError> {
        assert!(measured_frames > 0);
        let setup_t0 = Instant::now();
        let shadow_spv = compile_wgsl(SHADOW_WGSL, "vs_shadow", "fs_shadow")?;
        let sky_spv = compile_wgsl(SKYBOX_LUT_WGSL, "vs_skybox", "fs_skybox")?;
        let pbr_spv = compile_wgsl(PBR_WGSL, "vs_pbr", "fs_pbr")?;

        let camera_pos = Vec3::new(0.0, 2.35, 8.4);
        let target = Vec3::new(0.0, 1.25, -0.4);
        let view = Mat4::look_at_rh(camera_pos, target, Vec3::Y);
        let proj = Mat4::perspective_rh(42.0_f32.to_radians(), width as f32 / height as f32, 80.0, 0.1);
        let view_proj = proj * view;
        let inv_view_proj = view_proj.inverse();

        let sun_dir = Vec3::new(0.58, 0.68, 0.45).normalize();
        let light_view = Mat4::look_at_rh(sun_dir * 16.0, Vec3::new(0.0, 0.5, 0.0), Vec3::Y);
        let light_proj = Mat4::orthographic_rh(-8.5, 8.5, -8.5, 8.5, 1.0, 34.0);
        let light_view_proj = light_proj * light_view;

        let atmo_params = AtmosphereParams::from_sun_and_turbidity(sun_dir, 2.0);
        let atmo_uniform = atmo_params.to_uniform(inv_view_proj, camera_pos);
        let sky_sh = bake_sky_sh(sun_dir, atmo_params.turbidity, SKY_SH_SAMPLES).convolve_lambertian();

        let w_f = width.max(1) as f32;
        let h_f = height.max(1) as f32;
        let uniform = SceneUniform {
            view_proj: view_proj.to_cols_array_2d(),
            light_view_proj: light_view_proj.to_cols_array_2d(),
            inv_view_proj: inv_view_proj.to_cols_array_2d(),
            camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, 1.0],
            sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, 0.0],
            sun_color: [1.0, 0.94, 0.84, 1.0],
            sh_irradiance: sky_sh.to_gpu_vec4_array(),
            point_lights_pos_range: [[0.0; 4]; 4],
            point_lights_color_int: [[0.0; 4]; 4],
            point_lights_dir_cos_outer: [[0.0, -1.0, 0.0, -2.0]; 4],
            point_lights_spot_params: [[-1.0, 0.0, 0.0, 0.0]; 4],
            point_light_count: [0; 4],
            fog_color_density: [0.68, 0.76, 0.86, 0.0],
            post_params_a: [0.0, 1.0, 1.0, 1.0],
            post_params_b: [0.0, 0.45, 0.0, 0.9],
            post_params_c: [1.0, 0.0, 0.0, 0.0],
            post_params_d: [0.0, 0.0, 0.0, 0.0],
            post_params_e: [8.0, 0.0, 0.0, 0.5],
            camera_velocity: [0.0; 4],
            screen_size: [w_f, h_f, 1.0 / w_f, 1.0 / h_f],
        };

        let pos_buf = self.create_buffer_with_data(
            &mesh.positions,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        let attr_buf = self.create_buffer_with_data(
            &mesh.attributes,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        let idx_buf = self.create_buffer_with_data(
            &mesh.indices,
            vk::BufferUsageFlags::INDEX_BUFFER,
        )?;
        let ubo_buf = self.create_buffer_with_data(
            std::slice::from_ref(&uniform),
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;
        let atmo_ubo_buf = self.create_buffer_with_data(
            std::slice::from_ref(&atmo_uniform),
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )?;

        let dfg_lut = DfgLut::generate_default();
        let dfg_img = self.upload_dfg_lut_image(&dfg_lut)?;
        let sky_env_mips = bake_sky_octahedral_rgba16f_mips(&atmo_params);
        let mut sky_env_bytes = Vec::with_capacity(sky_env_mips[0].len() * 8);
        for px in &sky_env_mips[0] {
            for &ch in px {
                sky_env_bytes.extend_from_slice(&ch.to_le_bytes());
            }
        }
        let sky_env_img = self.upload_rgba16f_image(
            SKY_ENV_OCT_SIZE,
            SKY_ENV_OCT_SIZE,
            &sky_env_bytes,
        )?;
        let sky_trans_bytes = TransmittanceLut::bake(atmo_params.turbidity).to_rgba16f_bytes();
        let sky_trans_img = self.upload_rgba16f_image(
            TRANSMITTANCE_LUT_WIDTH,
            TRANSMITTANCE_LUT_HEIGHT,
            &sky_trans_bytes,
        )?;

        let readback_size = (width as u64) * (height as u64) * 4;
        let readback_buf = self.create_buffer(
            readback_size,
            vk::BufferUsageFlags::TRANSFER_DST,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;

        let shadow_img = self.create_image(
            SHADOW_SIZE,
            SHADOW_SIZE,
            vk::Format::D32_SFLOAT,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::DEPTH,
        )?;
        let color_img = self.create_image(
            width,
            height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
            vk::ImageAspectFlags::COLOR,
        )?;
        let depth_img = self.create_image(
            width,
            height,
            vk::Format::D32_SFLOAT,
            vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT,
            vk::ImageAspectFlags::DEPTH,
        )?;

        let shadow_sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let shadow_sampler = unsafe {
            self.device
                .create_sampler(&shadow_sampler_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let dfg_sampler_info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
        let dfg_sampler = unsafe {
            self.device
                .create_sampler(&dfg_sampler_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let ds_layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
        let ds_layout = unsafe {
            self.device
                .create_descriptor_set_layout(&ds_layout_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let sky_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let sky_ds_layout_info =
            vk::DescriptorSetLayoutCreateInfo::default().bindings(&sky_bindings);
        let sky_ds_layout = unsafe {
            self.device
                .create_descriptor_set_layout(&sky_ds_layout_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: 2,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: 4,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: 3,
            },
        ];
        let ds_pool_info = vk::DescriptorPoolCreateInfo::default()
            .max_sets(2)
            .pool_sizes(&pool_sizes);
        let ds_pool = unsafe {
            self.device
                .create_descriptor_pool(&ds_pool_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let alloc_layouts = [ds_layout, sky_ds_layout];
        let alloc_ds = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(ds_pool)
            .set_layouts(&alloc_layouts);
        let allocated_sets = unsafe {
            self.device
                .allocate_descriptor_sets(&alloc_ds)
                .map_err(RenderError::Vulkan)?
        };
        let descriptor_set = allocated_sets[0];
        let sky_descriptor_set = allocated_sets[1];

        let buf_info = [vk::DescriptorBufferInfo::default()
            .buffer(ubo_buf.buffer)
            .offset(0)
            .range(std::mem::size_of::<SceneUniform>() as u64)];
        let shadow_img_info = [vk::DescriptorImageInfo::default()
            .image_view(shadow_img.view)
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let shadow_smp_info = [vk::DescriptorImageInfo::default().sampler(shadow_sampler)];
        let dfg_img_info = [vk::DescriptorImageInfo::default()
            .image_view(dfg_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let dfg_smp_info = [vk::DescriptorImageInfo::default().sampler(dfg_sampler)];
        let atmo_buf_info = [vk::DescriptorBufferInfo::default()
            .buffer(atmo_ubo_buf.buffer)
            .offset(0)
            .range(std::mem::size_of::<AtmosphereUniform>() as u64)];
        let sky_env_img_info = [vk::DescriptorImageInfo::default()
            .image_view(sky_env_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let sky_trans_img_info = [vk::DescriptorImageInfo::default()
            .image_view(sky_trans_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];

        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&buf_info),
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&shadow_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&shadow_smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&dfg_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(descriptor_set)
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&dfg_smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(sky_descriptor_set)
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&atmo_buf_info),
            vk::WriteDescriptorSet::default()
                .dst_set(sky_descriptor_set)
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&sky_env_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(sky_descriptor_set)
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&dfg_smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(sky_descriptor_set)
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&sky_trans_img_info),
        ];
        unsafe { self.device.update_descriptor_sets(&writes, &[]) };

        let pbr_layouts = [ds_layout];
        let pipe_layout_info = vk::PipelineLayoutCreateInfo::default().set_layouts(&pbr_layouts);
        let pipeline_layout = unsafe {
            self.device
                .create_pipeline_layout(&pipe_layout_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let sky_layouts = [sky_ds_layout];
        let sky_pipe_layout_info =
            vk::PipelineLayoutCreateInfo::default().set_layouts(&sky_layouts);
        let sky_pipeline_layout = unsafe {
            self.device
                .create_pipeline_layout(&sky_pipe_layout_info, None)
                .map_err(RenderError::Vulkan)?
        };

        let shadow_rp = self.create_shadow_render_pass()?;
        let main_rp = self.create_main_render_pass()?;

        let shadow_fb = self.create_framebuffer(shadow_rp, &[shadow_img.view], SHADOW_SIZE, SHADOW_SIZE)?;
        let main_fb = self.create_framebuffer(main_rp, &[color_img.view, depth_img.view], width, height)?;

        let shadow_mod = self.create_shader_module(&shadow_spv.spirv)?;
        let sky_mod = self.create_shader_module(&sky_spv.spirv)?;
        let pbr_mod = self.create_shader_module(&pbr_spv.spirv)?;

        let shadow_pipe = self.create_shadow_pipeline(shadow_rp, pipeline_layout, shadow_mod)?;
        let sky_pipe = self.create_sky_pipeline(main_rp, sky_pipeline_layout, sky_mod, width, height)?;
        let pbr_pipe = self.create_pbr_pipeline(main_rp, pipeline_layout, pbr_mod, width, height)?;

        let cmd_alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe {
            self.device
                .allocate_command_buffers(&cmd_alloc)
                .map_err(RenderError::Vulkan)?[0]
        };

        let fence = unsafe {
            self.device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(RenderError::Vulkan)?
        };
        let setup_ms = setup_t0.elapsed().as_secs_f64() * 1000.0;

        let index_count = mesh.indices.len() as u32;
        let run_single_frame = |reset_first: bool| -> Result<f64, RenderError> {
            let frame_t0 = Instant::now();
            unsafe {
                if reset_first {
                    self.device
                        .reset_fences(&[fence])
                        .map_err(RenderError::Vulkan)?;
                    self.device
                        .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
                        .map_err(RenderError::Vulkan)?;
                }

                self.device
                    .begin_command_buffer(
                        cmd,
                        &vk::CommandBufferBeginInfo::default()
                            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                    )
                    .map_err(RenderError::Vulkan)?;

                let shadow_clear = [vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: 1.0,
                        stencil: 0,
                    },
                }];
                let shadow_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(shadow_rp)
                    .framebuffer(shadow_fb)
                    .render_area(vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: vk::Extent2D {
                            width: SHADOW_SIZE,
                            height: SHADOW_SIZE,
                        },
                    })
                    .clear_values(&shadow_clear);
                self.device
                    .cmd_begin_render_pass(cmd, &shadow_begin, vk::SubpassContents::INLINE);
                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, shadow_pipe);
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline_layout,
                    0,
                    &[descriptor_set],
                    &[],
                );
                self.device
                    .cmd_bind_vertex_buffers(cmd, 0, &[pos_buf.buffer], &[0]);
                self.device
                    .cmd_bind_index_buffer(cmd, idx_buf.buffer, 0, vk::IndexType::UINT32);
                self.device
                    .cmd_draw_indexed(cmd, index_count, 1, 0, 0, 0);
                self.device.cmd_end_render_pass(cmd);

                let main_clears = [
                    vk::ClearValue {
                        color: vk::ClearColorValue {
                            float32: [0.05, 0.08, 0.12, 1.0],
                        },
                    },
                    vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: 0.0,
                            stencil: 0,
                        },
                    },
                ];
                let main_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(main_rp)
                    .framebuffer(main_fb)
                    .render_area(vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: vk::Extent2D { width, height },
                    })
                    .clear_values(&main_clears);
                self.device
                    .cmd_begin_render_pass(cmd, &main_begin, vk::SubpassContents::INLINE);

                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, sky_pipe);
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    sky_pipeline_layout,
                    0,
                    &[sky_descriptor_set],
                    &[],
                );
                self.device.cmd_draw(cmd, 3, 1, 0, 0);

                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pbr_pipe);
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    pipeline_layout,
                    0,
                    &[descriptor_set],
                    &[],
                );
                self.device.cmd_bind_vertex_buffers(
                    cmd,
                    0,
                    &[pos_buf.buffer, attr_buf.buffer],
                    &[0, 0],
                );
                self.device
                    .cmd_bind_index_buffer(cmd, idx_buf.buffer, 0, vk::IndexType::UINT32);
                self.device
                    .cmd_draw_indexed(cmd, index_count, 1, 0, 0, 0);
                self.device.cmd_end_render_pass(cmd);

                let region = vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width,
                        height,
                        depth: 1,
                    });
                self.device.cmd_copy_image_to_buffer(
                    cmd,
                    color_img.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    readback_buf.buffer,
                    &[region],
                );

                self.device
                    .end_command_buffer(cmd)
                    .map_err(RenderError::Vulkan)?;

                let cmds = [cmd];
                let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
                self.device
                    .queue_submit(self.queue, &submit, fence)
                    .map_err(RenderError::Vulkan)?;
                self.device
                    .wait_for_fences(&[fence], true, u64::MAX)
                    .map_err(RenderError::Vulkan)?;
            }
            Ok(frame_t0.elapsed().as_secs_f64() * 1000.0)
        };

        let mut executed = 0usize;
        let mut warmup_ms = 0.0f64;
        for _ in 0..warmup_frames {
            warmup_ms += run_single_frame(executed > 0)?;
            executed += 1;
        }

        let mut frame_ms = Vec::with_capacity(measured_frames);
        for _ in 0..measured_frames {
            let ms = run_single_frame(executed > 0)?;
            frame_ms.push(ms);
            executed += 1;
        }

        let sum_ms: f64 = frame_ms.iter().sum();
        let avg_ms = sum_ms / (frame_ms.len() as f64);
        let min_ms = frame_ms.iter().copied().fold(f64::INFINITY, f64::min);
        let max_ms = frame_ms.iter().copied().fold(0.0f64, f64::max);

        let mut pixels = vec![0u8; readback_size as usize];
        unsafe {
            let mapped = self
                .device
                .map_memory(readback_buf.memory, 0, readback_size, vk::MemoryMapFlags::empty())
                .map_err(RenderError::Vulkan)?;
            std::ptr::copy_nonoverlapping(mapped as *const u8, pixels.as_mut_ptr(), pixels.len());
            self.device.unmap_memory(readback_buf.memory);

            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
            self.device.destroy_pipeline(pbr_pipe, None);
            self.device.destroy_pipeline(sky_pipe, None);
            self.device.destroy_pipeline(shadow_pipe, None);
            self.device.destroy_shader_module(pbr_mod, None);
            self.device.destroy_shader_module(sky_mod, None);
            self.device.destroy_shader_module(shadow_mod, None);
            self.device.destroy_framebuffer(main_fb, None);
            self.device.destroy_framebuffer(shadow_fb, None);
            self.device.destroy_render_pass(main_rp, None);
            self.device.destroy_render_pass(shadow_rp, None);
            self.device.destroy_pipeline_layout(sky_pipeline_layout, None);
            self.device.destroy_pipeline_layout(pipeline_layout, None);
            self.device.destroy_descriptor_pool(ds_pool, None);
            self.device.destroy_descriptor_set_layout(sky_ds_layout, None);
            self.device.destroy_descriptor_set_layout(ds_layout, None);
            self.device.destroy_sampler(dfg_sampler, None);
            self.device.destroy_sampler(shadow_sampler, None);
            self.destroy_image(depth_img);
            self.destroy_image(color_img);
            self.destroy_image(shadow_img);
            self.destroy_image(sky_trans_img);
            self.destroy_image(sky_env_img);
            self.destroy_image(dfg_img);
            self.destroy_buffer(readback_buf);
            self.destroy_buffer(atmo_ubo_buf);
            self.destroy_buffer(ubo_buf);
            self.destroy_buffer(idx_buf);
            self.destroy_buffer(attr_buf);
            self.destroy_buffer(pos_buf);
        }

        Ok((
            pixels,
            SteadyStateTimings {
                setup_ms,
                warmup_ms,
                frame_ms,
                avg_ms,
                min_ms,
                max_ms,
            },
        ))
    }

    fn upload_dfg_lut_image(&self, lut: &DfgLut) -> Result<ImageAlloc, RenderError> {
        let bytes = lut.to_rgba16f_bytes();
        self.upload_rgba16f_image(lut.width(), lut.height(), &bytes)
    }

    fn upload_rgba16f_image(
        &self,
        width: u32,
        height: u32,
        bytes: &[u8],
    ) -> Result<ImageAlloc, RenderError> {
        assert_eq!(bytes.len(), (width as usize) * (height as usize) * 8);

        let staging = self.create_buffer_with_data(&bytes, vk::BufferUsageFlags::TRANSFER_SRC)?;
        let img = self.create_image(
            width,
            height,
            vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?;

        let cmd_alloc = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        let cmd = unsafe {
            self.device
                .allocate_command_buffers(&cmd_alloc)
                .map_err(RenderError::Vulkan)?[0]
        };
        let fence = unsafe {
            self.device
                .create_fence(&vk::FenceCreateInfo::default(), None)
                .map_err(RenderError::Vulkan)?
        };

        let subresource_range = vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        };

        unsafe {
            self.device
                .begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(RenderError::Vulkan)?;

            let to_transfer = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(img.image)
                .subresource_range(subresource_range)
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &to_transfer,
            );

            let region = vk::BufferImageCopy::default()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });
            self.device.cmd_copy_buffer_to_image(
                cmd,
                staging.buffer,
                img.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );

            let to_shader_read = [vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(img.image)
                .subresource_range(subresource_range)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ)];
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &to_shader_read,
            );

            self.device
                .end_command_buffer(cmd)
                .map_err(RenderError::Vulkan)?;

            let cmds = [cmd];
            let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
            self.device
                .queue_submit(self.queue, &submit, fence)
                .map_err(RenderError::Vulkan)?;
            self.device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(RenderError::Vulkan)?;

            self.device.destroy_fence(fence, None);
            self.device.free_command_buffers(self.command_pool, &[cmd]);
        }

        self.destroy_buffer(staging);
        Ok(img)
    }

    fn find_memory_type(
        &self,
        type_filter: u32,
        properties: vk::MemoryPropertyFlags,
    ) -> Result<u32, RenderError> {
        let mem_props = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical_device)
        };
        for i in 0..mem_props.memory_type_count {
            let supported = (type_filter & (1 << i)) != 0;
            let has_props = mem_props.memory_types[i as usize]
                .property_flags
                .contains(properties);
            if supported && has_props {
                return Ok(i);
            }
        }
        Err(RenderError::NoSuitableDevice)
    }

    fn create_buffer(
        &self,
        size: u64,
        usage: vk::BufferUsageFlags,
        props: vk::MemoryPropertyFlags,
    ) -> Result<BufferAlloc, RenderError> {
        let info = vk::BufferCreateInfo::default()
            .size(size.max(16))
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        let buffer = unsafe {
            self.device
                .create_buffer(&info, None)
                .map_err(RenderError::Vulkan)?
        };
        let req = unsafe { self.device.get_buffer_memory_requirements(buffer) };
        let mem_type = self.find_memory_type(req.memory_type_bits, props)?;
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(mem_type);
        let memory = unsafe {
            self.device
                .allocate_memory(&alloc_info, None)
                .map_err(RenderError::Vulkan)?
        };
        unsafe {
            self.device
                .bind_buffer_memory(buffer, memory, 0)
                .map_err(RenderError::Vulkan)?;
        }
        Ok(BufferAlloc { buffer, memory })
    }

    fn create_buffer_with_data<T: Copy>(
        &self,
        data: &[T],
        usage: vk::BufferUsageFlags,
    ) -> Result<BufferAlloc, RenderError> {
        let byte_len = std::mem::size_of_val(data) as u64;
        let alloc = self.create_buffer(
            byte_len,
            usage,
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
        )?;
        if byte_len > 0 {
            unsafe {
                let ptr = self
                    .device
                    .map_memory(alloc.memory, 0, byte_len, vk::MemoryMapFlags::empty())
                    .map_err(RenderError::Vulkan)?;
                std::ptr::copy_nonoverlapping(
                    data.as_ptr() as *const u8,
                    ptr as *mut u8,
                    byte_len as usize,
                );
                self.device.unmap_memory(alloc.memory);
            }
        }
        Ok(alloc)
    }

    fn create_image(
        &self,
        width: u32,
        height: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
        aspect: vk::ImageAspectFlags,
    ) -> Result<ImageAlloc, RenderError> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let image = unsafe {
            self.device
                .create_image(&info, None)
                .map_err(RenderError::Vulkan)?
        };
        let req = unsafe { self.device.get_image_memory_requirements(image) };
        let mem_type =
            self.find_memory_type(req.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)?;
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(req.size)
            .memory_type_index(mem_type);
        let memory = unsafe {
            self.device
                .allocate_memory(&alloc_info, None)
                .map_err(RenderError::Vulkan)?
        };
        unsafe {
            self.device
                .bind_image_memory(image, memory, 0)
                .map_err(RenderError::Vulkan)?;
        }
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: aspect,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        let view = unsafe {
            self.device
                .create_image_view(&view_info, None)
                .map_err(RenderError::Vulkan)?
        };
        Ok(ImageAlloc {
            image,
            memory,
            view,
        })
    }

    fn destroy_buffer(&self, b: BufferAlloc) {
        unsafe {
            self.device.destroy_buffer(b.buffer, None);
            self.device.free_memory(b.memory, None);
        }
    }

    fn destroy_image(&self, img: ImageAlloc) {
        unsafe {
            self.device.destroy_image_view(img.view, None);
            self.device.destroy_image(img.image, None);
            self.device.free_memory(img.memory, None);
        }
    }

    fn create_shader_module(&self, spirv: &[u32]) -> Result<vk::ShaderModule, RenderError> {
        let info = vk::ShaderModuleCreateInfo::default().code(spirv);
        unsafe {
            self.device
                .create_shader_module(&info, None)
                .map_err(RenderError::Vulkan)
        }
    }

    fn create_shadow_render_pass(&self) -> Result<vk::RenderPass, RenderError> {
        let depth_att = [vk::AttachmentDescription::default()
            .format(vk::Format::D32_SFLOAT)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let depth_ref = vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .depth_stencil_attachment(&depth_ref)];
        let deps = [vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&depth_att)
            .subpasses(&subpass)
            .dependencies(&deps);
        unsafe {
            self.device
                .create_render_pass(&info, None)
                .map_err(RenderError::Vulkan)
        }
    }

    fn create_main_render_pass(&self) -> Result<vk::RenderPass, RenderError> {
        let attachments = [
            vk::AttachmentDescription::default()
                .format(vk::Format::R8G8B8A8_UNORM)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::STORE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL),
            vk::AttachmentDescription::default()
                .format(vk::Format::D32_SFLOAT)
                .samples(vk::SampleCountFlags::TYPE_1)
                .load_op(vk::AttachmentLoadOp::CLEAR)
                .store_op(vk::AttachmentStoreOp::DONT_CARE)
                .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
                .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
                .initial_layout(vk::ImageLayout::UNDEFINED)
                .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
        ];
        let color_ref = [vk::AttachmentReference {
            attachment: 0,
            layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
        }];
        let depth_ref = vk::AttachmentReference {
            attachment: 1,
            layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
        };
        let subpass = [vk::SubpassDescription::default()
            .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
            .color_attachments(&color_ref)
            .depth_stencil_attachment(&depth_ref)];
        let deps = [vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::TRANSFER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)];
        let info = vk::RenderPassCreateInfo::default()
            .attachments(&attachments)
            .subpasses(&subpass)
            .dependencies(&deps);
        unsafe {
            self.device
                .create_render_pass(&info, None)
                .map_err(RenderError::Vulkan)
        }
    }

    fn create_framebuffer(
        &self,
        render_pass: vk::RenderPass,
        attachments: &[vk::ImageView],
        width: u32,
        height: u32,
    ) -> Result<vk::Framebuffer, RenderError> {
        let info = vk::FramebufferCreateInfo::default()
            .render_pass(render_pass)
            .attachments(attachments)
            .width(width)
            .height(height)
            .layers(1);
        unsafe {
            self.device
                .create_framebuffer(&info, None)
                .map_err(RenderError::Vulkan)
        }
    }

    fn create_shadow_pipeline(
        &self,
        render_pass: vk::RenderPass,
        layout: vk::PipelineLayout,
        module: vk::ShaderModule,
    ) -> Result<vk::Pipeline, RenderError> {
        let vs_name = c"vs_shadow";
        let stages = [vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name)];

        let bindings = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<PositionVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let attrs = [vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        }];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attrs);
        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: SHADOW_SIZE as f32,
            height: SHADOW_SIZE as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let scissors = [vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D {
                width: SHADOW_SIZE,
                height: SHADOW_SIZE,
            },
        }];
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .depth_bias_enable(true)
            .depth_bias_constant_factor(0.5)
            .depth_bias_slope_factor(1.25)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::LESS);
        let blend = vk::PipelineColorBlendStateCreateInfo::default();

        let info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0)];

        unsafe {
            self.device
                .create_graphics_pipelines(vk::PipelineCache::null(), &info, None)
                .map(|v| v[0])
                .map_err(|(_, e)| RenderError::Vulkan(e))
        }
    }

    fn create_sky_pipeline(
        &self,
        render_pass: vk::RenderPass,
        layout: vk::PipelineLayout,
        module: vk::ShaderModule,
        width: u32,
        height: u32,
    ) -> Result<vk::Pipeline, RenderError> {
        let vs_name = c"vs_skybox";
        let fs_name = c"fs_skybox";
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(vs_name),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(fs_name),
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let scissors = [vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D { width, height },
        }];
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(false)
            .depth_write_enable(false);
        let blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);

        let info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0)];

        unsafe {
            self.device
                .create_graphics_pipelines(vk::PipelineCache::null(), &info, None)
                .map(|v| v[0])
                .map_err(|(_, e)| RenderError::Vulkan(e))
        }
    }

    fn create_pbr_pipeline(
        &self,
        render_pass: vk::RenderPass,
        layout: vk::PipelineLayout,
        module: vk::ShaderModule,
        width: u32,
        height: u32,
    ) -> Result<vk::Pipeline, RenderError> {
        let vs_name = c"vs_pbr";
        let fs_name = c"fs_pbr";
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(module)
                .name(vs_name),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(module)
                .name(fs_name),
        ];
        let bindings = [
            vk::VertexInputBindingDescription {
                binding: 0,
                stride: std::mem::size_of::<PositionVertex>() as u32,
                input_rate: vk::VertexInputRate::VERTEX,
            },
            vk::VertexInputBindingDescription {
                binding: 1,
                stride: std::mem::size_of::<AttributeVertex>() as u32,
                input_rate: vk::VertexInputRate::VERTEX,
            },
        ];
        let attrs = [
            vk::VertexInputAttributeDescription {
                location: 0,
                binding: 0,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            vk::VertexInputAttributeDescription {
                location: 1,
                binding: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 0,
            },
            vk::VertexInputAttributeDescription {
                location: 2,
                binding: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 12,
            },
            vk::VertexInputAttributeDescription {
                location: 3,
                binding: 1,
                format: vk::Format::R32_SFLOAT,
                offset: 24,
            },
            vk::VertexInputAttributeDescription {
                location: 4,
                binding: 1,
                format: vk::Format::R32_SFLOAT,
                offset: 28,
            },
            vk::VertexInputAttributeDescription {
                location: 5,
                binding: 1,
                format: vk::Format::R32G32B32_SFLOAT,
                offset: 32,
            },
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&bindings)
            .vertex_attribute_descriptions(&attrs);
        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewports = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];
        let scissors = [vk::Rect2D {
            offset: vk::Offset2D { x: 0, y: 0 },
            extent: vk::Extent2D { width, height },
        }];
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewports(&viewports)
            .scissors(&scissors);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::BACK)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(true)
            .depth_write_enable(true)
            .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
        let blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);

        let info = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .layout(layout)
            .render_pass(render_pass)
            .subpass(0)];

        unsafe {
            self.device
                .create_graphics_pipelines(vk::PipelineCache::null(), &info, None)
                .map(|v| v[0])
                .map_err(|(_, e)| RenderError::Vulkan(e))
        }
    }
}

impl Drop for VulkanPbrOffscreenRenderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VulkanPbrOffscreenRenderer;
    use crate::compile_wgsl;
    use crate::pbr_shader::{GRID_WGSL, PBR_WGSL, SHADOW_WGSL};

    #[test]
    fn naga_compiles_pbr_and_shadow_wgsl_with_sh_and_dfg_lut() {
        let pbr = compile_wgsl(PBR_WGSL, "vs_pbr", "fs_pbr").unwrap();
        assert_eq!(pbr.spirv.first().copied(), Some(0x0723_0203));
        assert!(pbr.spirv.len() > 5);

        let shadow = compile_wgsl(SHADOW_WGSL, "vs_shadow", "fs_shadow").unwrap();
        assert_eq!(shadow.spirv.first().copied(), Some(0x0723_0203));

        let grid = compile_wgsl(GRID_WGSL, "vs_grid", "fs_grid").unwrap();
        assert_eq!(grid.spirv.first().copied(), Some(0x0723_0203));
        assert!(grid.spirv.len() > 5);
    }

    #[test]
    fn vulkan_pbr_offscreen_renders_non_empty_frame() {
        let renderer = VulkanPbrOffscreenRenderer::new().unwrap();
        let pixels = renderer.render_showcase(160, 90).unwrap();
        assert_eq!(pixels.len(), 160 * 90 * 4);
        let non_black = pixels.chunks_exact(4).filter(|p| p[0] > 5 || p[1] > 5 || p[2] > 5).count();
        assert!(non_black > 1000);

        let top_row_center = (2 * 160 + 80) * 4;
        let sky_r = pixels[top_row_center];
        let sky_b = pixels[top_row_center + 2];
        assert!(
            sky_b > sky_r,
            "atmospheric Rayleigh sky at upper frame should be bluer than red: R={} B={}",
            sky_r,
            sky_b
        );
    }

    #[test]
    fn vulkan_pbr_steady_state_reuses_pipelines_across_frames() {
        let renderer = VulkanPbrOffscreenRenderer::new().unwrap();
        let (pixels, timings) = renderer.benchmark_showcase_steady_state(160, 90, 1, 5).unwrap();
        assert_eq!(pixels.len(), 160 * 90 * 4);
        assert_eq!(timings.frame_ms.len(), 5);
        assert!(timings.setup_ms >= 0.0);
        assert!(timings.warmup_ms >= 0.0);
        assert!(timings.min_ms <= timings.avg_ms && timings.avg_ms <= timings.max_ms);
        let non_black = pixels.chunks_exact(4).filter(|p| p[0] > 5 || p[1] > 5 || p[2] > 5).count();
        assert!(non_black > 1000);
    }
}
