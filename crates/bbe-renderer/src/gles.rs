use crate::{BackendKind, RenderBackend, RenderError};
use glow::HasContext;

pub struct GlesContextConfig {
    pub major: i32,
    pub minor: i32,
}

impl Default for GlesContextConfig {
    fn default() -> Self {
        Self { major: 3, minor: 0 }
    }
}

pub struct GlesFallbackRenderer {
    gl: glow::Context,
    width: u32,
    height: u32,
}

impl GlesFallbackRenderer {
    pub fn from_glow(gl: glow::Context, width: u32, height: u32) -> Self {
        Self { gl, width, height }
    }
}

impl RenderBackend for GlesFallbackRenderer {
    fn kind(&self) -> BackendKind {
        BackendKind::Gles3
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.width = width.max(1);
        self.height = height.max(1);
        unsafe {
            self.gl.viewport(0, 0, self.width as i32, self.height as i32);
        }
        Ok(())
    }

    fn render_frame(&mut self) -> Result<(), RenderError> {
        unsafe {
            self.gl.clear_color(0.06, 0.07, 0.09, 1.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
        }
        Ok(())
    }
}
