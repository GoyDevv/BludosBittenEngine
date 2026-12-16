#![deny(warnings)]

pub mod csm;
pub mod egui_pass;
pub mod gi;
pub mod gizmo_mesh;
pub mod gles;
pub mod mesh;
pub mod pbr;
pub mod pbr_shader;
pub mod postfx_pass;
pub mod quirks;
pub mod shader;
pub mod skybox;
pub mod texture_cache;
pub mod vulkan;
pub mod vulkan_live;

pub use egui_pass::{EGUI_WGSL, EguiVulkanPass};
pub use gi::{DFG_LUT_SIZE, DfgLut, IrradianceProbeGrid, ShL2};
pub use gizmo_mesh::{
    GIZMO_WGSL, GizmoUniform, GizmoVertex, build_rotate_gizmo, build_scale_gizmo,
    build_translate_gizmo,
};
pub use mesh::{
    AttributeVertex, CpuMesh, LiveLight, LiveSceneObject, PositionVertex, PrimitiveShape,
    SplitMesh,
};
pub use pbr::VulkanPbrOffscreenRenderer;
pub use pbr_shader::{OUTLINE_WGSL, PBR_TEXTURED_WGSL};
pub use postfx_pass::{POSTFX_WGSL, PostFxUniform};
pub use quirks::{DeviceQuirks, DeviceTier};
pub use shader::{CompiledShader, compile_wgsl};
pub use skybox::{
    ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, AtmosphereUniform, SKY_LUT_HEIGHT, SKY_LUT_WIDTH,
    SKYBOX_LUT_WGSL, SkyLut, bake_atmosphere_sh, bake_sky_sh, evaluate_sky_radiance,
};
pub use texture_cache::{
    DecodedTexture, GpuTexture, GpuTextureCache, MAX_TEXTURE_DIM, decode_image_bytes,
    decode_image_file,
};
pub use vulkan_live::{
    LiveSceneParams, OutlineVertex, PbrMaterialUniform, PlaytestCameraOverride,
    SceneObjectMaterial, VulkanLiveRenderer, build_selection_outline_mesh,
};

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
