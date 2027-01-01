#![deny(warnings)]

pub mod batching;
pub mod csm;
pub mod dynamic_res;
pub mod egui_pass;
pub mod gi;
pub use gi::LiveGlobalIlluminationParams;
pub mod gizmo_mesh;
pub mod gles;
pub mod lod;
pub mod mesh;
pub mod pbr;
pub mod pbr_shader;
pub mod postfx_pass;
pub mod profiler;
pub mod quirks;
pub mod spatial_bvh;
pub mod shader;
pub mod skybox;
pub mod texture_cache;
pub mod voxel_gi;
pub mod vulkan;
pub mod vulkan_live;

pub use batching::{BatchInstance, CullAndBatchStats, DrawBatch, InstanceBatchKey, PassBucket, build_culled_instance_batches, object_bounding_sphere};
pub use csm::compute_camera_following_shadow_matrix;
pub use dynamic_res::DynamicResolutionScaler;
pub use egui_pass::{EGUI_WGSL, EguiVulkanPass};
pub use gi::{DFG_LUT_SIZE, DfgLut, IrradianceProbeGrid, ShL2};
pub use voxel_gi::{VOXEL_DIM_X, VOXEL_DIM_Y, VOXEL_DIM_Z, VOXEL_MIP_LEVELS, VoxelGiGrid, VoxelGiVolumeGpu, VoxelMipLevel};
pub use gizmo_mesh::{
    GIZMO_AXIS_ALL, GIZMO_AXIS_NONE, GIZMO_AXIS_X, GIZMO_AXIS_XY, GIZMO_AXIS_XZ, GIZMO_AXIS_Y,
    GIZMO_AXIS_YZ, GIZMO_AXIS_Z, GIZMO_WGSL, GizmoUniform, GizmoVertex, build_rotate_gizmo,
    build_rotate_gizmo_oriented, build_scale_gizmo, build_scale_gizmo_oriented,
    build_translate_gizmo, build_translate_gizmo_oriented,
};
pub use mesh::{
    AttributeVertex, CpuMesh, LiveDecal, LiveFogVolume, LiveLight, LiveVolumetricCloudVolume, LiveReflectionProbe, LiveSceneObject, MaterialCullMode, PositionVertex,
    PrimitiveShape, SkinVertex, SplitMesh, encode_vertex_flags, euler_deg_to_quat_yxz,
};
pub use pbr::VulkanPbrOffscreenRenderer;
pub use pbr_shader::{
    DEBUG_LINE_WGSL, LIVE_SHADOW_WGSL, OUTLINE_WGSL, PARTICLE_WGSL,
    PBR_TEXTURED_WGSL, pbr_opaque_wgsl,
};
pub use postfx_pass::{POSTFX_WGSL, PostFxUniform, VolumetricUniform};
pub use profiler::{
    BandwidthEstimateInput, FrameTimings, ProfilerRing, ShaderSpvStats, analyze_spirv_words,
    collect_core_shader_stats, estimate_frame_bandwidth_bytes,
};
pub use quirks::{DeviceQuirks, DeviceTier};
pub use shader::{CompiledShader, compile_wgsl};
pub use skybox::{
    ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, AtmosphereUniform, SKY_LUT_HEIGHT, SKY_LUT_WIDTH,
    SKYBOX_LUT_WGSL, SkyLut, bake_atmosphere_sh, bake_sky_sh, evaluate_sky_radiance,
};
pub use texture_cache::{
    DecodedTexture, GpuTexture, GpuTextureCache, MAX_CACHED_TEXTURES, MAX_TEXTURE_DIM,
    SamplerFilter, SamplerKey, SamplerWrap, TextureColorSpace, decode_image_bytes,
    decode_image_file,
};
pub use vulkan_live::{
    CustomPostFxPassSpec, DebugWireframeCollider, LiveParticle, LiveSceneParams,
    LiveVolumetricCloudsParams, LiveVolumetricFogParams, OutlineVertex,
    PbrMaterialUniform, PlaytestCameraOverride, SceneObjectMaterial, VulkanLiveRenderer,
    CUSTOM_POSTFX_API_DOCS, CUSTOM_POSTFX_PASSTHROUGH_STUB, build_selection_outline_mesh,
    format_material_diag_line, validate_custom_postfx_wgsl, wrap_custom_postfx_wgsl,
};
#[cfg(not(target_os = "android"))]
pub use raw_window_handle::{RawDisplayHandle, RawWindowHandle};

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum BackendKind {
    Vulkan,
    Gles3,
}

#[derive(Debug)]
pub enum RenderError {
    NoSuitableDevice,
    ShaderCompile(String),
    Vulkan(ash::vk::Result),
    Egl(String),
    SurfaceLost,
}

pub trait RenderBackend {
    fn kind(&self) -> BackendKind;
    fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError>;
    fn render_frame(&mut self) -> Result<(), RenderError>;
}
