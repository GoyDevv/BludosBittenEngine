#![deny(warnings)]

pub mod csm;
pub mod gi;
pub mod gles;
pub mod mesh;
pub mod pbr;
pub mod pbr_shader;
pub mod quirks;
pub mod shader;
pub mod skybox;
pub mod vulkan;
pub mod vulkan_live;

pub use gi::{DFG_LUT_SIZE, DfgLut, IrradianceProbeGrid, ShL2};
pub use mesh::{AttributeVertex, PositionVertex, SplitMesh};
pub use pbr::VulkanPbrOffscreenRenderer;
pub use quirks::{DeviceQuirks, DeviceTier};
pub use shader::{CompiledShader, compile_wgsl};
pub use skybox::{
    ATMOSPHERIC_SKYBOX_WGSL, AtmosphereParams, AtmosphereUniform, SKY_LUT_HEIGHT, SKY_LUT_WIDTH,
    SKYBOX_LUT_WGSL, SkyLut, bake_atmosphere_sh, bake_sky_sh, evaluate_sky_radiance,
};
pub use vulkan_live::{LiveSceneParams, VulkanLiveRenderer};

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
