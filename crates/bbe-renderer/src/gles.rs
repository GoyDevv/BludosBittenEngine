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
    program: Option<glow::Program>,
    vao: Option<glow::VertexArray>,
    width: u32,
    height: u32,
    #[cfg(target_os = "android")]
    egl: Option<AndroidEglState>,
}

#[cfg(target_os = "android")]
struct AndroidEglState {
    instance: khronos_egl::DynamicInstance<khronos_egl::EGL1_4>,
    display: khronos_egl::Display,
    surface: khronos_egl::Surface,
    context: khronos_egl::Context,
}

impl GlesFallbackRenderer {
    pub fn from_glow(gl: glow::Context, width: u32, height: u32) -> Self {
        Self {
            gl,
            program: None,
            vao: None,
            width,
            height,
            #[cfg(target_os = "android")]
            egl: None,
        }
    }

    #[cfg(target_os = "android")]
    pub unsafe fn new_android(
        native_window: *mut std::ffi::c_void,
        width: u32,
        height: u32,
        glsl_vs: &str,
        glsl_fs: &str,
    ) -> Result<Self, RenderError> {
        let instance = unsafe {
            khronos_egl::DynamicInstance::<khronos_egl::EGL1_4>::load_required()
                .map_err(|e| RenderError::Egl(format!("{:?}", e)))?
        };
        let display = unsafe {
            instance
                .get_display(khronos_egl::DEFAULT_DISPLAY)
                .ok_or_else(|| RenderError::Egl("no default EGL display".to_string()))?
        };
        instance
            .initialize(display)
            .map_err(|e| RenderError::Egl(format!("{:?}", e)))?;

        let cfg_attribs = [
            khronos_egl::RED_SIZE,
            8,
            khronos_egl::GREEN_SIZE,
            8,
            khronos_egl::BLUE_SIZE,
            8,
            khronos_egl::ALPHA_SIZE,
            8,
            khronos_egl::DEPTH_SIZE,
            24,
            khronos_egl::RENDERABLE_TYPE,
            khronos_egl::OPENGL_ES3_BIT,
            khronos_egl::NONE,
        ];
        let config = instance
            .choose_first_config(display, &cfg_attribs)
            .map_err(|e| RenderError::Egl(format!("{:?}", e)))?
            .ok_or_else(|| RenderError::Egl("no matching EGL ES3 config".to_string()))?;

        let ctx_attribs = [
            khronos_egl::CONTEXT_CLIENT_VERSION,
            3,
            khronos_egl::NONE,
        ];
        let context = instance
            .create_context(display, config, None, &ctx_attribs)
            .map_err(|e| RenderError::Egl(format!("{:?}", e)))?;

        let surface = unsafe {
            instance
                .create_window_surface(display, config, native_window, None)
                .map_err(|e| RenderError::Egl(format!("{:?}", e)))?
        };

        instance
            .make_current(display, Some(surface), Some(surface), Some(context))
            .map_err(|e| RenderError::Egl(format!("{:?}", e)))?;

        let gl = unsafe {
            glow::Context::from_loader_function(|name| {
                instance
                    .get_proc_address(name)
                    .map(|f| f as *const std::ffi::c_void)
                    .unwrap_or(std::ptr::null())
            })
        };

        let (program, vao) = unsafe { compile_gles_program(&gl, glsl_vs, glsl_fs)? };
        unsafe {
            gl.viewport(0, 0, width.max(1) as i32, height.max(1) as i32);
        }

        Ok(Self {
            gl,
            program: Some(program),
            vao: Some(vao),
            width: width.max(1),
            height: height.max(1),
            egl: Some(AndroidEglState {
                instance,
                display,
                surface,
                context,
            }),
        })
    }
}

#[cfg(target_os = "android")]
unsafe fn compile_gles_program(
    gl: &glow::Context,
    vs_src: &str,
    fs_src: &str,
) -> Result<(glow::Program, glow::VertexArray), RenderError> {
    unsafe {
        let program = gl
            .create_program()
            .map_err(RenderError::ShaderCompile)?;
        let vs = gl
            .create_shader(glow::VERTEX_SHADER)
            .map_err(RenderError::ShaderCompile)?;
        gl.shader_source(vs, vs_src);
        gl.compile_shader(vs);
        if !gl.get_shader_compile_status(vs) {
            let log = gl.get_shader_info_log(vs);
            gl.delete_shader(vs);
            gl.delete_program(program);
            return Err(RenderError::ShaderCompile(log));
        }

        let fs = gl
            .create_shader(glow::FRAGMENT_SHADER)
            .map_err(RenderError::ShaderCompile)?;
        gl.shader_source(fs, fs_src);
        gl.compile_shader(fs);
        if !gl.get_shader_compile_status(fs) {
            let log = gl.get_shader_info_log(fs);
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            gl.delete_program(program);
            return Err(RenderError::ShaderCompile(log));
        }

        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);
        gl.link_program(program);
        gl.delete_shader(vs);
        gl.delete_shader(fs);
        if !gl.get_program_link_status(program) {
            let log = gl.get_program_info_log(program);
            gl.delete_program(program);
            return Err(RenderError::ShaderCompile(log));
        }

        let vao = gl
            .create_vertex_array()
            .map_err(RenderError::ShaderCompile)?;
        Ok((program, vao))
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
            if let (Some(prog), Some(vao)) = (self.program, self.vao) {
                self.gl.use_program(Some(prog));
                self.gl.bind_vertex_array(Some(vao));
                self.gl.draw_arrays(glow::TRIANGLES, 0, 3);
            }
        }
        #[cfg(target_os = "android")]
        if let Some(egl) = &self.egl {
            egl.instance
                .swap_buffers(egl.display, egl.surface)
                .map_err(|e| RenderError::Egl(format!("{:?}", e)))?;
        }
        Ok(())
    }
}

impl Drop for GlesFallbackRenderer {
    fn drop(&mut self) {
        unsafe {
            if let Some(vao) = self.vao.take() {
                self.gl.delete_vertex_array(vao);
            }
            if let Some(prog) = self.program.take() {
                self.gl.delete_program(prog);
            }
        }
        #[cfg(target_os = "android")]
        if let Some(egl) = self.egl.take() {
            let _ = egl.instance.make_current(egl.display, None, None, None);
            let _ = egl.instance.destroy_surface(egl.display, egl.surface);
            let _ = egl.instance.destroy_context(egl.display, egl.context);
            let _ = egl.instance.terminate(egl.display);
        }
    }
}
