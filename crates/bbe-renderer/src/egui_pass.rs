use crate::compile_wgsl;
use ash::vk;
use std::collections::HashMap;
use std::mem::{offset_of, size_of};

const EGUI_FRAMES_IN_FLIGHT: usize = 2;
const MAX_TEXTURE_SETS: u32 = 256;
const MIN_BUFFER_BYTES: u64 = 64 * 1024;

pub const EGUI_WGSL: &str = r#"
struct PushConstants {
    screen_size_points: vec2<f32>,
    _pad: vec2<f32>,
    pre_transform: vec4<f32>,
};

var<immediate> pc: PushConstants;

@group(0) @binding(0)
var t_tex: texture_2d<f32>;

@group(0) @binding(1)
var s_tex: sampler;

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

fn unpack_srgba(packed: u32) -> vec4<f32> {
    let r = f32(packed & 255u) / 255.0;
    let g = f32((packed >> 8u) & 255u) / 255.0;
    let b = f32((packed >> 16u) & 255u) / 255.0;
    let a = f32((packed >> 24u) & 255u) / 255.0;
    return vec4<f32>(r, g, b, a);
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
        srgb_channel_to_linear(c.z),
    );
}

@vertex
fn vs_egui(
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: u32,
) -> VsOut {
    let sw = max(pc.screen_size_points.x, 1.0);
    let sh = max(pc.screen_size_points.y, 1.0);
    let p = vec2<f32>(2.0 * pos.x / sw - 1.0, 1.0 - 2.0 * pos.y / sh);
    let r = vec2<f32>(dot(pc.pre_transform.xy, p), dot(pc.pre_transform.zw, p));
    var out: VsOut;
    out.clip_pos = vec4<f32>(r.x, r.y, 0.0, 1.0);
    out.uv = uv;
    out.color = unpack_srgba(color);
    return out;
}

@fragment
fn fs_egui(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(t_tex, s_tex, in.uv);
    return in.color * tex;
}

@fragment
fn fs_egui_srgb(in: VsOut) -> @location(0) vec4<f32> {
    let tex = textureSample(t_tex, s_tex, in.uv);
    let srgba = in.color * tex;
    let a = srgba.a;
    if (a <= 0.0001) {
        return vec4<f32>(srgb_to_linear(clamp(srgba.rgb, vec3<f32>(0.0), vec3<f32>(1.0))), 0.0);
    }
    let straight = clamp(srgba.rgb / a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_to_linear(straight) * a, a);
}
"#;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EguiPushConstants {
    pub screen_size_points: [f32; 2],
    pub _pad: [f32; 2],
    pub pre_transform: [f32; 4],
}

struct EguiTexture {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    descriptor_set: vk::DescriptorSet,
    width: u32,
    height: u32,
    format: vk::Format,
    r8_pixels: Option<Vec<u8>>,
}

struct HostBuffer {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    capacity_bytes: u64,
    mapped: *mut u8,
}

struct FrameBuffers {
    vb: Option<HostBuffer>,
    ib: Option<HostBuffer>,
    last_hash: u64,
    cached_batches: Vec<DrawBatch>,
}

#[derive(Clone)]
struct DrawBatch {
    primitive_index: usize,
    texture_id: egui::TextureId,
    clip_rect: egui::Rect,
    index_count: u32,
    first_index: u32,
    vertex_offset: i32,
}

pub struct EguiVulkanPass {
    descriptor_set_layout: vk::DescriptorSetLayout,
    descriptor_pool: vk::DescriptorPool,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    sampler: vk::Sampler,
    mem_props: vk::PhysicalDeviceMemoryProperties,
    textures: HashMap<egui::TextureId, EguiTexture>,
    pending_frees: [Vec<egui::TextureId>; EGUI_FRAMES_IN_FLIGHT],
    pending_replaced: [Vec<EguiTexture>; EGUI_FRAMES_IN_FLIGHT],
    frames: [FrameBuffers; EGUI_FRAMES_IN_FLIGHT],
    draw_batches: Vec<DrawBatch>,
    logical_extent: vk::Extent2D,
    physical_extent: vk::Extent2D,
    pre_transform: vk::SurfaceTransformFlagsKHR,
    destroyed: bool,
}

impl EguiVulkanPass {
    pub fn new(
        instance: &ash::Instance,
        physical_device: vk::PhysicalDevice,
        device: &ash::Device,
        render_pass: vk::RenderPass,
        swapchain_format: vk::Format,
        pipeline_cache: vk::PipelineCache,
    ) -> Result<Self, String> {
        let is_srgb = crate::postfx_pass::is_srgb_format(swapchain_format);
        let fs_entry = if is_srgb { "fs_egui_srgb" } else { "fs_egui" };
        let compiled = compile_wgsl(EGUI_WGSL, "vs_egui", fs_entry)
            .map_err(|e| format!("egui shader compile failed: {:?}", e))?;

        let mem_props =
            unsafe { instance.get_physical_device_memory_properties(physical_device) };

        let bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let descriptor_set_layout = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )
        }
        .map_err(|e| format!("create_descriptor_set_layout failed: {:?}", e))?;

        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: MAX_TEXTURE_SETS,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: MAX_TEXTURE_SETS,
            },
        ];
        let descriptor_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET)
                    .max_sets(MAX_TEXTURE_SETS)
                    .pool_sizes(&pool_sizes),
                None,
            )
        }
        .map_err(|e| format!("create_descriptor_pool failed: {:?}", e))?;

        let push_constant_ranges = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::VERTEX,
            offset: 0,
            size: size_of::<EguiPushConstants>() as u32,
        }];
        let set_layouts = [descriptor_set_layout];
        let pipeline_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&set_layouts)
                    .push_constant_ranges(&push_constant_ranges),
                None,
            )
        }
        .map_err(|e| format!("create_pipeline_layout failed: {:?}", e))?;

        let shader_module = unsafe {
            device.create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(&compiled.spirv),
                None,
            )
        }
        .map_err(|e| format!("create_shader_module failed: {:?}", e))?;

        let fs_name = if is_srgb { c"fs_egui_srgb" } else { c"fs_egui" };
        let stages = [
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::VERTEX)
                .module(shader_module)
                .name(c"vs_egui"),
            vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::FRAGMENT)
                .module(shader_module)
                .name(fs_name),
        ];

        let binding_desc = [vk::VertexInputBindingDescription {
            binding: 0,
            stride: size_of::<egui::epaint::Vertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        }];
        let attr_descs = [
            vk::VertexInputAttributeDescription {
                location: 0,
                binding: 0,
                format: vk::Format::R32G32_SFLOAT,
                offset: offset_of!(egui::epaint::Vertex, pos) as u32,
            },
            vk::VertexInputAttributeDescription {
                location: 1,
                binding: 0,
                format: vk::Format::R32G32_SFLOAT,
                offset: offset_of!(egui::epaint::Vertex, uv) as u32,
            },
            vk::VertexInputAttributeDescription {
                location: 2,
                binding: 0,
                format: vk::Format::R32_UINT,
                offset: offset_of!(egui::epaint::Vertex, color) as u32,
            },
        ];
        let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
            .vertex_binding_descriptions(&binding_desc)
            .vertex_attribute_descriptions(&attr_descs);

        let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
            .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
        let viewport_state = vk::PipelineViewportStateCreateInfo::default()
            .viewport_count(1)
            .scissor_count(1);
        let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
        let dynamic_state =
            vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
        let raster = vk::PipelineRasterizationStateCreateInfo::default()
            .polygon_mode(vk::PolygonMode::FILL)
            .cull_mode(vk::CullModeFlags::NONE)
            .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
            .line_width(1.0);
        let multisample = vk::PipelineMultisampleStateCreateInfo::default()
            .rasterization_samples(vk::SampleCountFlags::TYPE_1);
        let depth = vk::PipelineDepthStencilStateCreateInfo::default()
            .depth_test_enable(false)
            .depth_write_enable(false);
        let blend_att = [vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_DST_ALPHA)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)];
        let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);

        let pipeline_ci = [vk::GraphicsPipelineCreateInfo::default()
            .stages(&stages)
            .vertex_input_state(&vertex_input)
            .input_assembly_state(&input_assembly)
            .viewport_state(&viewport_state)
            .rasterization_state(&raster)
            .multisample_state(&multisample)
            .depth_stencil_state(&depth)
            .color_blend_state(&blend)
            .dynamic_state(&dynamic_state)
            .layout(pipeline_layout)
            .render_pass(render_pass)
            .subpass(0)];

        let pipeline_res = unsafe {
            device.create_graphics_pipelines(pipeline_cache, &pipeline_ci, None)
        };
        unsafe { device.destroy_shader_module(shader_module, None) };
        let pipeline = pipeline_res
            .map(|v| v[0])
            .map_err(|(_, e)| format!("create_graphics_pipelines failed: {:?}", e))?;

        let sampler_ci = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .max_lod(1.0);
        let sampler = unsafe { device.create_sampler(&sampler_ci, None) }
            .map_err(|e| format!("create_sampler failed: {:?}", e))?;

        Ok(Self {
            descriptor_set_layout,
            descriptor_pool,
            pipeline_layout,
            pipeline,
            sampler,
            mem_props,
            textures: HashMap::new(),
            pending_frees: [Vec::new(), Vec::new()],
            pending_replaced: [Vec::new(), Vec::new()],
            frames: [
                FrameBuffers { vb: None, ib: None, last_hash: 0, cached_batches: Vec::new() },
                FrameBuffers { vb: None, ib: None, last_hash: 0, cached_batches: Vec::new() },
            ],
            draw_batches: Vec::new(),
            logical_extent: vk::Extent2D { width: 0, height: 0 },
            physical_extent: vk::Extent2D { width: 0, height: 0 },
            pre_transform: vk::SurfaceTransformFlagsKHR::IDENTITY,
            destroyed: false,
        })
    }

    pub fn set_surface_transform(
        &mut self,
        logical_extent: vk::Extent2D,
        physical_extent: vk::Extent2D,
        pre_transform: vk::SurfaceTransformFlagsKHR,
    ) {
        self.logical_extent = logical_extent;
        self.physical_extent = physical_extent;
        self.pre_transform = pre_transform;
    }

    pub fn apply_texture_sets(
        &mut self,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        sets: &[(egui::TextureId, egui::epaint::ImageDelta)],
    ) -> Result<(), String> {
        self.apply_texture_sets_deferred(device, physical_device, command_pool, queue, 0, sets)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn apply_texture_sets_deferred(
        &mut self,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
        frame_index: usize,
        sets: &[(egui::TextureId, egui::epaint::ImageDelta)],
    ) -> Result<(), String> {
        let _ = physical_device;
        let slot = frame_index % EGUI_FRAMES_IN_FLIGHT;
        for (id, image_delta) in sets {
            for bucket in &mut self.pending_frees {
                bucket.retain(|pending_id| pending_id != id);
            }
            let [w, h] = image_delta.image.size();
            let width = w as u32;
            let height = h as u32;
            if width == 0 || height == 0 {
                continue;
            }
            let mut promote_partial = false;
            let target_format = if image_delta.pos.is_some() {
                match self.textures.get(id) {
                    Some(existing) => {
                        if existing.format == vk::Format::R8_UNORM
                            && !is_alpha_mask_delta_compatible(&image_delta.image)
                        {
                            promote_partial = true;
                            vk::Format::R8G8B8A8_UNORM
                        } else {
                            existing.format
                        }
                    }
                    None => {
                        return Err(format!("partial update for unknown egui texture {:?}", id));
                    }
                }
            } else if is_alpha_mask_image(&image_delta.image) {
                vk::Format::R8_UNORM
            } else {
                vk::Format::R8G8B8A8_UNORM
            };

            if promote_partial {
                let Some([px, py]) = image_delta.pos else {
                    continue;
                };
                let (existing_w, existing_h, r8_src) = match self.textures.get(id) {
                    Some(existing) => (
                        existing.width,
                        existing.height,
                        existing.r8_pixels.as_deref().unwrap_or(&[]),
                    ),
                    None => {
                        return Err(format!("partial update for unknown egui texture {:?}", id));
                    }
                };
                let ox = px as u32;
                let oy = py as u32;
                if ox.saturating_add(width) > existing_w || oy.saturating_add(height) > existing_h {
                    return Err(format!(
                        "egui sub-rect [{}, {}, {}, {}] out of bounds for {}x{}",
                        ox, oy, width, height, existing_w, existing_h
                    ));
                }
                let patch_rgba = image_data_to_rgba8(&image_delta.image);
                let promoted_rgba = promote_r8_to_rgba8_with_patch(
                    r8_src,
                    [existing_w, existing_h],
                    [ox, oy],
                    [width, height],
                    &patch_rgba,
                );
                let staging = allocate_host_buffer(
                    device,
                    &self.mem_props,
                    promoted_rgba.len() as u64,
                    vk::BufferUsageFlags::TRANSFER_SRC,
                )?;
                if let Err(e) = write_host_bytes(&staging, &promoted_rgba) {
                    destroy_host_buffer(device, &staging);
                    return Err(e);
                }
                let upload_res = match create_texture(
                    device,
                    &self.mem_props,
                    self.descriptor_pool,
                    self.descriptor_set_layout,
                    self.sampler,
                    existing_w,
                    existing_h,
                    vk::Format::R8G8B8A8_UNORM,
                ) {
                    Ok(tex) => {
                        let res = upload_image_region(
                            device,
                            command_pool,
                            queue,
                            staging.buffer,
                            tex.image,
                            vk::ImageLayout::UNDEFINED,
                            0,
                            0,
                            existing_w,
                            existing_h,
                        );
                        if res.is_ok() {
                            if let Some(old) = self.textures.insert(*id, tex) {
                                self.pending_replaced[slot].push(old);
                            }
                        } else {
                            destroy_texture(device, self.descriptor_pool, &tex);
                        }
                        res
                    }
                    Err(e) => Err(e),
                };
                destroy_host_buffer(device, &staging);
                upload_res?;
                continue;
            }

            let pixels = if target_format == vk::Format::R8_UNORM {
                image_data_to_r8(&image_delta.image)
            } else {
                image_data_to_rgba8(&image_delta.image)
            };
            let byte_len = pixels.len() as u64;
            let staging = allocate_host_buffer(
                device,
                &self.mem_props,
                byte_len,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?;
            if let Err(e) = write_host_bytes(&staging, &pixels) {
                destroy_host_buffer(device, &staging);
                return Err(e);
            }

            let upload_res = if let Some([px, py]) = image_delta.pos {
                if let Some(existing) = self.textures.get_mut(id) {
                    let ox = px as u32;
                    let oy = py as u32;
                    if ox.saturating_add(width) > existing.width
                        || oy.saturating_add(height) > existing.height
                    {
                        Err(format!(
                            "egui sub-rect [{}, {}, {}, {}] out of bounds for {}x{}",
                            ox, oy, width, height, existing.width, existing.height
                        ))
                    } else {
                        let res = upload_image_region(
                            device,
                            command_pool,
                            queue,
                            staging.buffer,
                            existing.image,
                            vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                            ox as i32,
                            oy as i32,
                            width,
                            height,
                        );
                        if res.is_ok() {
                            if let Some(ref mut r8_buf) = existing.r8_pixels {
                                patch_r8_buffer(
                                    r8_buf,
                                    existing.width,
                                    [ox, oy],
                                    [width, height],
                                    &pixels,
                                );
                            }
                        }
                        res
                    }
                } else {
                    Err(format!("partial update for unknown egui texture {:?}", id))
                }
            } else {
                match create_texture(
                    device,
                    &self.mem_props,
                    self.descriptor_pool,
                    self.descriptor_set_layout,
                    self.sampler,
                    width,
                    height,
                    target_format,
                ) {
                    Ok(mut tex) => {
                        let res = upload_image_region(
                            device,
                            command_pool,
                            queue,
                            staging.buffer,
                            tex.image,
                            vk::ImageLayout::UNDEFINED,
                            0,
                            0,
                            width,
                            height,
                        );
                        if res.is_ok() {
                            if target_format == vk::Format::R8_UNORM {
                                tex.r8_pixels = Some(pixels);
                            }
                            if let Some(old) = self.textures.insert(*id, tex) {
                                self.pending_replaced[slot].push(old);
                            }
                        } else {
                            destroy_texture(device, self.descriptor_pool, &tex);
                        }
                        res
                    }
                    Err(e) => Err(e),
                }
            };

            destroy_host_buffer(device, &staging);
            upload_res?;
        }

        Ok(())
    }

    pub fn queue_texture_frees(&mut self, frame_index: usize, ids: &[egui::TextureId]) {
        if ids.is_empty() {
            return;
        }
        let slot = frame_index % EGUI_FRAMES_IN_FLIGHT;
        self.pending_frees[slot].extend_from_slice(ids);
    }

    pub fn flush_pending_frees(&mut self, device: &ash::Device, frame_index: usize) {
        let slot = frame_index % EGUI_FRAMES_IN_FLIGHT;
        for id in self.pending_frees[slot].drain(..) {
            if let Some(tex) = self.textures.remove(&id) {
                destroy_texture(device, self.descriptor_pool, &tex);
            }
        }
        for tex in self.pending_replaced[slot].drain(..) {
            destroy_texture(device, self.descriptor_pool, &tex);
        }
    }

    pub fn upload_primitives(
        &mut self,
        device: &ash::Device,
        frame_index: usize,
        primitives: &[egui::ClippedPrimitive],
    ) -> Result<usize, String> {
        self.draw_batches.clear();
        if primitives.is_empty() {
            return Ok(0);
        }

        let mut total_verts = 0usize;
        let mut total_indices = 0usize;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut mix = |v: u64| {
            h ^= v;
            h = h.wrapping_mul(0x0100_0000_01b3);
        };
        for clipped in primitives {
            if let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive {
                if !mesh.vertices.is_empty()
                    && !mesh.indices.is_empty()
                    && self.textures.contains_key(&mesh.texture_id)
                {
                    total_verts += mesh.vertices.len();
                    total_indices += mesh.indices.len();
                    mix(mesh.vertices.len() as u64);
                    mix(mesh.indices.len() as u64);
                    mix(clipped.clip_rect.min.x.to_bits() as u64);
                    mix(clipped.clip_rect.min.y.to_bits() as u64);
                    mix(clipped.clip_rect.max.x.to_bits() as u64);
                    mix(clipped.clip_rect.max.y.to_bits() as u64);
                    let tex_tag = match mesh.texture_id {
                        egui::TextureId::Managed(id) => id.wrapping_mul(2),
                        egui::TextureId::User(id) => id.wrapping_mul(2).wrapping_add(1),
                    };
                    mix(tex_tag);
                    // Hash first, middle, and last vertex to detect text/slider/color updates cheaply
                    for &vi in &[0usize, mesh.vertices.len() / 2, mesh.vertices.len() - 1] {
                        let v = &mesh.vertices[vi];
                        mix(v.pos.x.to_bits() as u64);
                        mix(v.pos.y.to_bits() as u64);
                        mix(v.uv.x.to_bits() as u64);
                        mix(v.uv.y.to_bits() as u64);
                        mix(u32::from_le_bytes(v.color.to_array()) as u64);
                    }
                }
            }
        }
        if total_verts == 0 || total_indices == 0 {
            return Ok(0);
        }
        if h == 0 {
            h = 1;
        }

        let slot = frame_index % EGUI_FRAMES_IN_FLIGHT;
        if self.frames[slot].last_hash == h
            && self.frames[slot].vb.is_some()
            && self.frames[slot].ib.is_some()
            && !self.frames[slot].cached_batches.is_empty()
        {
            self.draw_batches.extend_from_slice(&self.frames[slot].cached_batches);
            return Ok(self.draw_batches.len());
        }

        let vb_bytes = (total_verts * size_of::<egui::epaint::Vertex>()) as u64;
        let ib_bytes = (total_indices * size_of::<u32>()) as u64;

        ensure_host_buffer(
            device,
            &self.mem_props,
            &mut self.frames[slot].vb,
            vb_bytes,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        ensure_host_buffer(
            device,
            &self.mem_props,
            &mut self.frames[slot].ib,
            ib_bytes,
            vk::BufferUsageFlags::INDEX_BUFFER,
        )?;

        let vb = self.frames[slot].vb.as_ref().unwrap();
        let ib = self.frames[slot].ib.as_ref().unwrap();

        unsafe {
            let vptr = vb.mapped as *mut egui::epaint::Vertex;
            let iptr = ib.mapped as *mut u32;

            let mut v_cursor = 0usize;
            let mut i_cursor = 0usize;
            for (prim_idx, clipped) in primitives.iter().enumerate() {
                if let egui::epaint::Primitive::Mesh(mesh) = &clipped.primitive {
                    if mesh.vertices.is_empty()
                        || mesh.indices.is_empty()
                        || !self.textures.contains_key(&mesh.texture_id)
                    {
                        continue;
                    }
                    std::ptr::copy_nonoverlapping(
                        mesh.vertices.as_ptr(),
                        vptr.add(v_cursor),
                        mesh.vertices.len(),
                    );
                    std::ptr::copy_nonoverlapping(
                        mesh.indices.as_ptr(),
                        iptr.add(i_cursor),
                        mesh.indices.len(),
                    );
                    self.draw_batches.push(DrawBatch {
                        primitive_index: prim_idx,
                        texture_id: mesh.texture_id,
                        clip_rect: clipped.clip_rect,
                        index_count: mesh.indices.len() as u32,
                        first_index: i_cursor as u32,
                        vertex_offset: v_cursor as i32,
                    });
                    v_cursor += mesh.vertices.len();
                    i_cursor += mesh.indices.len();
                }
            }
        }

        self.frames[slot].last_hash = h;
        self.frames[slot].cached_batches.clear();
        self.frames[slot].cached_batches.extend_from_slice(&self.draw_batches);

        Ok(self.draw_batches.len())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_uploaded_range(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        extent: vk::Extent2D,
        frame_index: usize,
        pixels_per_point: f32,
        prim_range: std::ops::Range<usize>,
    ) {
        let logical_extent = if self.logical_extent.width > 0 && self.logical_extent.height > 0 {
            self.logical_extent
        } else {
            extent
        };
        let physical_extent = if self.physical_extent.width > 0 && self.physical_extent.height > 0 {
            self.physical_extent
        } else {
            extent
        };
        if self.draw_batches.is_empty()
            || prim_range.is_empty()
            || logical_extent.width == 0
            || logical_extent.height == 0
            || physical_extent.width == 0
            || physical_extent.height == 0
        {
            return;
        }
        let has_range_batch = self.draw_batches.iter().any(|batch| {
            batch.primitive_index >= prim_range.start && batch.primitive_index < prim_range.end
        });
        if !has_range_batch {
            return;
        }
        let slot = frame_index % EGUI_FRAMES_IN_FLIGHT;
        let (Some(vb), Some(ib)) = (self.frames[slot].vb.as_ref(), self.frames[slot].ib.as_ref())
        else {
            return;
        };

        let ppp = pixels_per_point.max(0.01);
        let pc = EguiPushConstants {
            screen_size_points: [
                logical_extent.width as f32 / ppp,
                logical_extent.height as f32 / ppp,
            ],
            _pad: [0.0, 0.0],
            pre_transform: crate::vulkan::pre_transform_wgsl_mat2(self.pre_transform),
        };
        let pc_bytes = unsafe {
            std::slice::from_raw_parts(
                (&pc as *const EguiPushConstants) as *const u8,
                size_of::<EguiPushConstants>(),
            )
        };
        let viewport = [vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: physical_extent.width as f32,
            height: physical_extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        }];

        unsafe {
            device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            device.cmd_set_viewport(cmd, 0, &viewport);
            device.cmd_push_constants(
                cmd,
                self.pipeline_layout,
                vk::ShaderStageFlags::VERTEX,
                0,
                pc_bytes,
            );
            device.cmd_bind_vertex_buffers(cmd, 0, &[vb.buffer], &[0]);
            device.cmd_bind_index_buffer(cmd, ib.buffer, 0, vk::IndexType::UINT32);

            let mut bound_tex: Option<egui::TextureId> = None;
            let mut last_scissor: Option<vk::Rect2D> = None;
            for batch in &self.draw_batches {
                if batch.primitive_index < prim_range.start
                    || batch.primitive_index >= prim_range.end
                {
                    continue;
                }
                let min_x = (batch.clip_rect.min.x * ppp)
                    .round()
                    .clamp(0.0, logical_extent.width as f32) as i32;
                let min_y = (batch.clip_rect.min.y * ppp)
                    .round()
                    .clamp(0.0, logical_extent.height as f32) as i32;
                let max_x = (batch.clip_rect.max.x * ppp)
                    .round()
                    .clamp(0.0, logical_extent.width as f32) as i32;
                let max_y = (batch.clip_rect.max.y * ppp)
                    .round()
                    .clamp(0.0, logical_extent.height as f32) as i32;
                if max_x <= min_x || max_y <= min_y {
                    continue;
                }
                let scissor_rect = crate::vulkan::pre_transform_rect_px(
                    [min_x, min_y, max_x, max_y],
                    logical_extent,
                    physical_extent,
                    self.pre_transform,
                );
                if scissor_rect.extent.width == 0 || scissor_rect.extent.height == 0 {
                    continue;
                }
                if last_scissor != Some(scissor_rect) {
                    let scissor = [scissor_rect];
                    device.cmd_set_scissor(cmd, 0, &scissor);
                    last_scissor = Some(scissor_rect);
                }

                if bound_tex != Some(batch.texture_id) {
                    if let Some(tex) = self.textures.get(&batch.texture_id) {
                        device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pipeline_layout,
                            0,
                            &[tex.descriptor_set],
                            &[],
                        );
                        bound_tex = Some(batch.texture_id);
                    } else {
                        continue;
                    }
                }

                device.cmd_draw_indexed(
                    cmd,
                    batch.index_count,
                    1,
                    batch.first_index,
                    batch.vertex_offset,
                    0,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &ash::Device,
        physical_device: vk::PhysicalDevice,
        cmd: vk::CommandBuffer,
        extent: vk::Extent2D,
        frame_index: usize,
        pixels_per_point: f32,
        primitives: &[egui::ClippedPrimitive],
    ) -> Result<(), String> {
        let _ = physical_device;
        if primitives.is_empty() || extent.width == 0 || extent.height == 0 {
            return Ok(());
        }
        let count = self.upload_primitives(device, frame_index, primitives)?;
        if count > 0 {
            self.draw_uploaded_range(
                device,
                cmd,
                extent,
                frame_index,
                pixels_per_point,
                0..primitives.len(),
            );
        }
        Ok(())
    }

    pub fn destroy(&mut self, device: &ash::Device) {
        if self.destroyed {
            return;
        }
        self.destroyed = true;
        for bucket in &mut self.pending_frees {
            bucket.clear();
        }
        for bucket in &mut self.pending_replaced {
            for tex in bucket.drain(..) {
                destroy_texture(device, self.descriptor_pool, &tex);
            }
        }
        for (_, tex) in self.textures.drain() {
            destroy_texture(device, self.descriptor_pool, &tex);
        }
        for frame in &mut self.frames {
            if let Some(vb) = frame.vb.take() {
                destroy_host_buffer(device, &vb);
            }
            if let Some(ib) = frame.ib.take() {
                destroy_host_buffer(device, &ib);
            }
        }
        unsafe {
            device.destroy_sampler(self.sampler, None);
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
    }
}

fn is_alpha_mask_delta_compatible(image: &egui::ImageData) -> bool {
    match image {
        egui::ImageData::Font(_) => true,
        egui::ImageData::Color(color_image) => color_image.pixels.iter().all(|c| {
            let [r, g, b, a] = c.to_array();
            r == a && g == a && b == a
        }),
    }
}

fn is_alpha_mask_image(image: &egui::ImageData) -> bool {
    match image {
        egui::ImageData::Font(_) => true,
        egui::ImageData::Color(color_image) => {
            !color_image.pixels.is_empty()
                && color_image.pixels.iter().any(|c| c.a() > 0)
                && is_alpha_mask_delta_compatible(image)
        }
    }
}

fn patch_r8_buffer(
    dst: &mut [u8],
    dst_width: u32,
    offset: [u32; 2],
    patch_size: [u32; 2],
    patch: &[u8],
) {
    let dw = dst_width as usize;
    let pw = patch_size[0] as usize;
    let ph = patch_size[1] as usize;
    let x0 = offset[0] as usize;
    let y0 = offset[1] as usize;
    for row in 0..ph {
        let dst_start = (y0 + row) * dw + x0;
        let src_start = row * pw;
        if dst_start + pw <= dst.len() && src_start + pw <= patch.len() {
            dst[dst_start..dst_start + pw].copy_from_slice(&patch[src_start..src_start + pw]);
        }
    }
}

fn promote_r8_to_rgba8_with_patch(
    r8_src: &[u8],
    tex_size: [u32; 2],
    offset: [u32; 2],
    patch_size: [u32; 2],
    patch_rgba: &[u8],
) -> Vec<u8> {
    let tw = tex_size[0] as usize;
    let th = tex_size[1] as usize;
    let mut out = vec![0u8; tw * th * 4];
    for (i, &a) in r8_src.iter().take(tw * th).enumerate() {
        let base = i * 4;
        out[base] = a;
        out[base + 1] = a;
        out[base + 2] = a;
        out[base + 3] = a;
    }
    let pw = patch_size[0] as usize;
    let ph = patch_size[1] as usize;
    let x0 = offset[0] as usize;
    let y0 = offset[1] as usize;
    let row_bytes = pw * 4;
    for row in 0..ph {
        let dst_start = ((y0 + row) * tw + x0) * 4;
        let src_start = row * row_bytes;
        if dst_start + row_bytes <= out.len() && src_start + row_bytes <= patch_rgba.len() {
            out[dst_start..dst_start + row_bytes]
                .copy_from_slice(&patch_rgba[src_start..src_start + row_bytes]);
        }
    }
    out
}

fn image_data_to_r8(image: &egui::ImageData) -> Vec<u8> {
    match image {
        egui::ImageData::Font(font_image) => {
            font_image.srgba_pixels(None).map(|c| c.a()).collect()
        }
        egui::ImageData::Color(color_image) => {
            color_image.pixels.iter().map(|c| c.a()).collect()
        }
    }
}

fn component_mapping_for_format(format: vk::Format) -> vk::ComponentMapping {
    if format == vk::Format::R8_UNORM {
        vk::ComponentMapping {
            r: vk::ComponentSwizzle::R,
            g: vk::ComponentSwizzle::R,
            b: vk::ComponentSwizzle::R,
            a: vk::ComponentSwizzle::R,
        }
    } else {
        vk::ComponentMapping::default()
    }
}

fn image_data_to_rgba8(image: &egui::ImageData) -> Vec<u8> {
    match image {
        egui::ImageData::Color(color_image) => {
            let mut out = Vec::with_capacity(color_image.pixels.len() * 4);
            for c in &color_image.pixels {
                out.extend_from_slice(&c.to_array());
            }
            out
        }
        egui::ImageData::Font(font_image) => {
            let mut out = Vec::with_capacity(font_image.pixels.len() * 4);
            for c in font_image.srgba_pixels(None) {
                out.extend_from_slice(&c.to_array());
            }
            out
        }
    }
}

fn find_memory_type_from_props(
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    type_filter: u32,
    required: vk::MemoryPropertyFlags,
) -> Option<u32> {
    for i in 0..mem_props.memory_type_count {
        let supported = (type_filter & (1 << i)) != 0;
        let has_props = mem_props.memory_types[i as usize]
            .property_flags
            .contains(required);
        if supported && has_props {
            return Some(i);
        }
    }
    None
}

fn allocate_host_buffer(
    device: &ash::Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    size: u64,
    usage: vk::BufferUsageFlags,
) -> Result<HostBuffer, String> {
    let alloc_size = size.max(16);
    let info = vk::BufferCreateInfo::default()
        .size(alloc_size)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let buffer = unsafe { device.create_buffer(&info, None) }
        .map_err(|e| format!("create_buffer failed: {:?}", e))?;
    let req = unsafe { device.get_buffer_memory_requirements(buffer) };
    let mem_type = find_memory_type_from_props(
        mem_props,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )
    .ok_or_else(|| "no host-visible coherent memory type found".to_string())?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }
        .map_err(|e| format!("allocate_memory failed: {:?}", e))?;
    unsafe { device.bind_buffer_memory(buffer, memory, 0) }
        .map_err(|e| format!("bind_buffer_memory failed: {:?}", e))?;
    let mapped = unsafe {
        device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
    }
    .map_err(|e| {
        unsafe {
            device.destroy_buffer(buffer, None);
            device.free_memory(memory, None);
        }
        format!("map_memory failed: {:?}", e)
    })? as *mut u8;
    Ok(HostBuffer {
        buffer,
        memory,
        capacity_bytes: alloc_size,
        mapped,
    })
}

fn ensure_host_buffer(
    device: &ash::Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    slot: &mut Option<HostBuffer>,
    needed_bytes: u64,
    usage: vk::BufferUsageFlags,
) -> Result<(), String> {
    if let Some(existing) = slot.as_ref() {
        if existing.capacity_bytes >= needed_bytes {
            return Ok(());
        }
    }
    let prev_cap = slot.as_ref().map(|b| b.capacity_bytes).unwrap_or(0);
    if let Some(old) = slot.take() {
        destroy_host_buffer(device, &old);
    }
    let next_cap = needed_bytes.max(prev_cap.saturating_mul(2)).max(MIN_BUFFER_BYTES);
    *slot = Some(allocate_host_buffer(device, mem_props, next_cap, usage)?);
    Ok(())
}

fn write_host_bytes(buf: &HostBuffer, data: &[u8]) -> Result<(), String> {
    if data.is_empty() {
        return Ok(());
    }
    if (data.len() as u64) > buf.capacity_bytes || buf.mapped.is_null() {
        return Err("host buffer capacity exceeded or unmapped".to_string());
    }
    unsafe {
        std::ptr::copy_nonoverlapping(data.as_ptr(), buf.mapped, data.len());
    }
    Ok(())
}

fn destroy_host_buffer(device: &ash::Device, buf: &HostBuffer) {
    unsafe {
        if !buf.mapped.is_null() {
            device.unmap_memory(buf.memory);
        }
        device.destroy_buffer(buf.buffer, None);
        device.free_memory(buf.memory, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn create_texture(
    device: &ash::Device,
    mem_props: &vk::PhysicalDeviceMemoryProperties,
    descriptor_pool: vk::DescriptorPool,
    descriptor_set_layout: vk::DescriptorSetLayout,
    sampler: vk::Sampler,
    width: u32,
    height: u32,
    format: vk::Format,
) -> Result<EguiTexture, String> {
    let img_ci = vk::ImageCreateInfo::default()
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
        .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&img_ci, None) }
        .map_err(|e| format!("create_image failed: {:?}", e))?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = find_memory_type_from_props(
        mem_props,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )
    .or_else(|| {
        find_memory_type_from_props(
            mem_props,
            req.memory_type_bits,
            vk::MemoryPropertyFlags::empty(),
        )
    })
    .ok_or_else(|| "no suitable memory type for egui texture".to_string())?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }
        .map_err(|e| format!("allocate_memory failed: {:?}", e))?;
    unsafe { device.bind_image_memory(image, memory, 0) }
        .map_err(|e| format!("bind_image_memory failed: {:?}", e))?;

    let view_ci = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .components(component_mapping_for_format(format))
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = unsafe { device.create_image_view(&view_ci, None) }
        .map_err(|e| format!("create_image_view failed: {:?}", e))?;

    let layouts = [descriptor_set_layout];
    let alloc_ds = vk::DescriptorSetAllocateInfo::default()
        .descriptor_pool(descriptor_pool)
        .set_layouts(&layouts);
    let descriptor_set = unsafe { device.allocate_descriptor_sets(&alloc_ds) }
        .map_err(|e| format!("allocate_descriptor_sets failed: {:?}", e))?[0];

    let img_info = [vk::DescriptorImageInfo::default()
        .image_view(view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let smp_info = [vk::DescriptorImageInfo::default().sampler(sampler)];
    let writes = [
        vk::WriteDescriptorSet::default()
            .dst_set(descriptor_set)
            .dst_binding(0)
            .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
            .image_info(&img_info),
        vk::WriteDescriptorSet::default()
            .dst_set(descriptor_set)
            .dst_binding(1)
            .descriptor_type(vk::DescriptorType::SAMPLER)
            .image_info(&smp_info),
    ];
    unsafe { device.update_descriptor_sets(&writes, &[]) };

    Ok(EguiTexture {
        image,
        memory,
        view,
        descriptor_set,
        width,
        height,
        format,
        r8_pixels: None,
    })
}

fn destroy_texture(
    device: &ash::Device,
    descriptor_pool: vk::DescriptorPool,
    tex: &EguiTexture,
) {
    unsafe {
        let _ = device.free_descriptor_sets(descriptor_pool, &[tex.descriptor_set]);
        device.destroy_image_view(tex.view, None);
        device.destroy_image(tex.image, None);
        device.free_memory(tex.memory, None);
    }
}

#[allow(clippy::too_many_arguments)]
fn upload_image_region(
    device: &ash::Device,
    command_pool: vk::CommandPool,
    queue: vk::Queue,
    staging_buffer: vk::Buffer,
    dst_image: vk::Image,
    old_layout: vk::ImageLayout,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let alloc_ci = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cmd = unsafe { device.allocate_command_buffers(&alloc_ci) }
        .map_err(|e| format!("allocate_command_buffers failed: {:?}", e))?[0];

    let subresource_range = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    };

    let src_stage = if old_layout == vk::ImageLayout::UNDEFINED {
        vk::PipelineStageFlags::TOP_OF_PIPE
    } else {
        vk::PipelineStageFlags::FRAGMENT_SHADER
    };
    let src_access = if old_layout == vk::ImageLayout::UNDEFINED {
        vk::AccessFlags::empty()
    } else {
        vk::AccessFlags::SHADER_READ
    };

    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(|e| format!("begin_command_buffer failed: {:?}", e))?;

        let to_dst = [vk::ImageMemoryBarrier::default()
            .old_layout(old_layout)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(dst_image)
            .subresource_range(subresource_range)
            .src_access_mask(src_access)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        device.cmd_pipeline_barrier(
            cmd,
            src_stage,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_dst,
        );

        let region = [vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_offset(vk::Offset3D { x, y, z: 0 })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })];
        device.cmd_copy_buffer_to_image(
            cmd,
            staging_buffer,
            dst_image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &region,
        );

        let to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(dst_image)
            .subresource_range(subresource_range)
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

        device
            .end_command_buffer(cmd)
            .map_err(|e| format!("end_command_buffer failed: {:?}", e))?;

        let fence = device
            .create_fence(&vk::FenceCreateInfo::default(), None)
            .map_err(|e| format!("create_fence failed: {:?}", e))?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        let submit_res = device.queue_submit(queue, &submit, fence);
        let wait_res = if submit_res.is_ok() {
            device.wait_for_fences(&[fence], true, u64::MAX)
        } else {
            Ok(())
        };
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
        submit_res.map_err(|e| format!("queue_submit failed: {:?}", e))?;
        wait_res.map_err(|e| format!("wait_for_fences failed: {:?}", e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        EGUI_WGSL, EguiPushConstants, component_mapping_for_format, image_data_to_r8,
        image_data_to_rgba8, is_alpha_mask_delta_compatible, is_alpha_mask_image, patch_r8_buffer,
        promote_r8_to_rgba8_with_patch,
    };
    use crate::compile_wgsl;
    use ash::vk;

    #[test]
    fn naga_compiles_egui_wgsl_to_spirv_and_gles300() {
        let compiled = compile_wgsl(EGUI_WGSL, "vs_egui", "fs_egui").unwrap();
        assert_eq!(compiled.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled.glsl_vs.contains("#version 300 es"));
        assert!(compiled.glsl_fs.contains("#version 300 es"));

        let compiled_srgb = compile_wgsl(EGUI_WGSL, "vs_egui", "fs_egui_srgb").unwrap();
        assert_eq!(compiled_srgb.spirv.first().copied(), Some(0x0723_0203));
        assert!(compiled_srgb.glsl_vs.contains("#version 300 es"));
        assert!(compiled_srgb.glsl_fs.contains("#version 300 es"));
    }

    #[test]
    fn egui_vertex_layout_and_image_conversion_match_expectations() {
        assert_eq!(std::mem::size_of::<egui::epaint::Vertex>(), 20);
        let color_img = egui::ColorImage::new([2, 1], egui::Color32::from_rgba_premultiplied(10, 20, 30, 40));
        let bytes = image_data_to_rgba8(&egui::ImageData::Color(std::sync::Arc::new(color_img)));
        assert_eq!(bytes, vec![10, 20, 30, 40, 10, 20, 30, 40]);

        let mut font_img = egui::FontImage::new([2, 1]);
        font_img.pixels[0] = 0.0;
        font_img.pixels[1] = 1.0;
        let font_bytes = image_data_to_rgba8(&egui::ImageData::Font(font_img));
        assert_eq!(font_bytes.len(), 8);
        assert_eq!(&font_bytes[0..4], &[0, 0, 0, 0]);
        assert_eq!(&font_bytes[4..8], &[255, 255, 255, 255]);
    }

    #[test]
    fn egui_push_constants_and_r8_font_atlas_helpers() {
        assert_eq!(std::mem::size_of::<EguiPushConstants>(), 32);

        let mut font_img = egui::FontImage::new([2, 1]);
        font_img.pixels[0] = 0.0;
        font_img.pixels[1] = 1.0;
        let font_data = egui::ImageData::Font(font_img);
        assert!(is_alpha_mask_image(&font_data));
        assert_eq!(image_data_to_r8(&font_data), vec![0, 255]);

        let white_alpha = egui::ColorImage::new(
            [2, 1],
            egui::Color32::from_rgba_premultiplied(128, 128, 128, 128),
        );
        let white_alpha_data = egui::ImageData::Color(std::sync::Arc::new(white_alpha));
        assert!(is_alpha_mask_image(&white_alpha_data));
        assert_eq!(image_data_to_r8(&white_alpha_data), vec![128, 128]);

        let color_img = egui::ColorImage::new(
            [2, 1],
            egui::Color32::from_rgba_premultiplied(10, 20, 30, 40),
        );
        assert!(!is_alpha_mask_image(&egui::ImageData::Color(
            std::sync::Arc::new(color_img)
        )));

        let additive_white = egui::ColorImage::new(
            [2, 1],
            egui::Color32::from_rgba_premultiplied(255, 255, 255, 0),
        );
        let additive_white_data = egui::ImageData::Color(std::sync::Arc::new(additive_white));
        assert!(!is_alpha_mask_image(&additive_white_data));
        assert!(!is_alpha_mask_delta_compatible(&additive_white_data));

        let non_premul_white = egui::ColorImage::new(
            [2, 1],
            egui::Color32::from_rgba_premultiplied(255, 255, 255, 128),
        );
        let non_premul_white_data = egui::ImageData::Color(std::sync::Arc::new(non_premul_white));
        assert!(!is_alpha_mask_image(&non_premul_white_data));
        assert!(!is_alpha_mask_delta_compatible(&non_premul_white_data));

        let clear_img = egui::ColorImage::new(
            [2, 1],
            egui::Color32::from_rgba_premultiplied(0, 0, 0, 0),
        );
        let clear_data = egui::ImageData::Color(std::sync::Arc::new(clear_img));
        assert!(!is_alpha_mask_image(&clear_data));
        assert!(is_alpha_mask_delta_compatible(&clear_data));

        let r8_map = component_mapping_for_format(vk::Format::R8_UNORM);
        assert_eq!(r8_map.r, vk::ComponentSwizzle::R);
        assert_eq!(r8_map.g, vk::ComponentSwizzle::R);
        assert_eq!(r8_map.b, vk::ComponentSwizzle::R);
        assert_eq!(r8_map.a, vk::ComponentSwizzle::R);
    }

    #[test]
    fn r8_partial_patch_and_rgba8_promotion_preserve_pixels() {
        let mut r8 = vec![10, 20, 30, 40];
        patch_r8_buffer(&mut r8, 2, [1, 0], [1, 2], &[99, 111]);
        assert_eq!(r8, vec![10, 99, 30, 111]);

        let promoted = promote_r8_to_rgba8_with_patch(
            &r8,
            [2, 2],
            [0, 1],
            [1, 1],
            &[255, 12, 34, 200],
        );
        assert_eq!(
            promoted,
            vec![
                10, 10, 10, 10,
                99, 99, 99, 99,
                255, 12, 34, 200,
                111, 111, 111, 111,
            ]
        );
    }
}
