#![deny(warnings)]

pub mod gles;
pub mod quirks;
pub mod shader;
pub mod vulkan;

pub use quirks::{DeviceQuirks, DeviceTier};
pub use shader::{CompiledShader, compile_wgsl};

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
