#![deny(warnings)]

use bbe_bb::heap::ObjKind;
use bbe_bb::{LineIndex, Value, Vm, compile_source};
use bbe_engine::scene::SkyMode;
use bbe_renderer::LiveSceneParams;
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jfloat, jint};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};

const BACKEND_NONE: u8 = 0;
const BACKEND_VULKAN: u8 = 1;
const BACKEND_GLES3: u8 = 2;

static ACTIVE_BACKEND: AtomicU8 = AtomicU8::new(BACKEND_NONE);

enum RenderCmd {
    Create {
        window: usize,
        width: u32,
        height: u32,
    },
    Resize {
        width: u32,
        height: u32,
    },
    UpdateEnvironment {
        sky_mode: SkyMode,
        time_of_day_hours: f32,
        turbidity: f32,
        gi_intensity: f32,
        exposure: f32,
    },
    UpdateSunLight {
        enabled: bool,
        intensity: f32,
        cast_shadows: bool,
    },
    OrbitCamera {
        delta_yaw: f32,
        delta_pitch: f32,
        delta_zoom: f32,
    },
    Destroy,
}

#[cfg(target_os = "android")]
enum LiveBackend {
    Vulkan(Box<bbe_renderer::VulkanLiveRenderer>),
    Gles(Box<bbe_renderer::gles::GlesFallbackRenderer>),
}

#[cfg(target_os = "android")]
impl LiveBackend {
    fn set_params(&mut self, params: LiveSceneParams) {
        if let Self::Vulkan(v) = self {
            v.set_params(params);
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        use bbe_renderer::RenderBackend;
        match self {
            Self::Vulkan(v) => {
                let _ = v.resize(width, height);
            }
            Self::Gles(g) => {
                let _ = g.resize(width, height);
            }
        }
    }

    fn render_frame(&mut self) {
        use bbe_renderer::RenderBackend;
        match self {
            Self::Vulkan(v) => {
                let _ = v.render_frame();
            }
            Self::Gles(g) => {
                let _ = g.render_frame();
            }
        }
    }
}

struct RenderThreadHost {
    tx: Sender<RenderCmd>,
    _handle: JoinHandle<()>,
}

static HOST: OnceLock<Mutex<RenderThreadHost>> = OnceLock::new();

fn ensure_host() -> &'static Mutex<RenderThreadHost> {
    HOST.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<RenderCmd>();
        let handle = thread::Builder::new()
            .name("bbe-render".into())
            .spawn(move || render_thread_main(rx))
            .expect("failed to spawn render thread");
        Mutex::new(RenderThreadHost {
            tx,
            _handle: handle,
        })
    })
}

pub fn active_backend_label() -> &'static str {
    match ACTIVE_BACKEND.load(Ordering::Relaxed) {
        BACKEND_VULKAN => "Vulkan 1.1+",
        BACKEND_GLES3 => "GLES 3.0",
        _ => "None",
    }
}

fn sky_mode_from_jint(mode: jint) -> SkyMode {
    match mode {
        0 => SkyMode::Procedural,
        2 => SkyMode::CustomTexture,
        _ => SkyMode::AtmosphericRayleighMie,
    }
}

fn sky_mode_to_u32(mode: SkyMode) -> u32 {
    match mode {
        SkyMode::Procedural => 0,
        SkyMode::AtmosphericRayleighMie => 1,
        SkyMode::CustomTexture => 2,
    }
}

fn format_bb_value(val: Value, vm: &Vm) -> String {
    if val == Value::NIL {
        "nil".to_string()
    } else if val.is_bool() {
        val.as_bool_unchecked().to_string()
    } else if val.is_i32() {
        val.as_i32_unchecked().to_string()
    } else if val.is_f64() {
        format!("{}", val.as_f64_unchecked())
    } else if let Some(handle) = val.as_handle() {
        match vm.heap.get(handle) {
            Some(ObjKind::String(s)) => s.clone(),
            Some(ObjKind::List(items)) => {
                let parts: Vec<String> = items.iter().map(|&v| format_bb_value(v, vm)).collect();
                format!("[{}]", parts.join(", "))
            }
            None => "<dangling>".to_string(),
        }
    } else {
        format!("{:?}", val)
    }
}

pub fn execute_bb_script(source: &str) -> String {
    match compile_source(source) {
        Ok(module) => {
            let mut vm = Vm::new(module);
            match vm.call("main", &[]) {
                Ok(val) => format!("OK: {}", format_bb_value(val, &vm)),
                Err(err) => format!("Runtime error: {:?}", err),
            }
        }
        Err(diags) => {
            let lines = LineIndex::new(source);
            let mut out = String::new();
            for (idx, d) in diags.iter().enumerate() {
                if idx > 0 {
                    out.push('\n');
                }
                let (line, col) = lines.line_col(d.span.start);
                out.push_str(&format!("{}:{}: {}", line, col, d.message));
            }
            if out.is_empty() {
                "Compile error".to_string()
            } else {
                out
            }
        }
    }
}

fn render_thread_main(rx: mpsc::Receiver<RenderCmd>) {
    let mut scene_params = LiveSceneParams::default();
    #[cfg(target_os = "android")]
    let mut renderer: Option<LiveBackend> = None;
    #[cfg(target_os = "android")]
    let mut active_window: *mut ndk_sys::ANativeWindow = std::ptr::null_mut();

    loop {
        while let Ok(cmd) = rx.try_recv() {
            match cmd {
                RenderCmd::Create {
                    window,
                    width,
                    height,
                } => {
                    #[cfg(target_os = "android")]
                    {
                        renderer = None;
                        ACTIVE_BACKEND.store(BACKEND_NONE, Ordering::Relaxed);
                        if !active_window.is_null() {
                            unsafe { ndk_sys::ANativeWindow_release(active_window) };
                        }
                        active_window = window as *mut ndk_sys::ANativeWindow;
                        if !active_window.is_null() {
                            let win_ptr = active_window as *mut std::ffi::c_void;
                            let vk_res = unsafe {
                                bbe_renderer::VulkanLiveRenderer::new_android(
                                    win_ptr,
                                    width,
                                    height,
                                    scene_params,
                                )
                            };
                            match vk_res {
                                Ok(vk_r) => {
                                    ACTIVE_BACKEND.store(BACKEND_VULKAN, Ordering::Relaxed);
                                    renderer = Some(LiveBackend::Vulkan(Box::new(vk_r)));
                                }
                                Err(_) => {
                                    if let Ok(shader) = bbe_renderer::compile_wgsl(
                                        bbe_renderer::shader::TRIANGLE_WGSL,
                                        "vs_main",
                                        "fs_main",
                                    ) {
                                        let gl_res = unsafe {
                                            bbe_renderer::gles::GlesFallbackRenderer::new_android(
                                                win_ptr,
                                                width,
                                                height,
                                                &shader.glsl_vs,
                                                &shader.glsl_fs,
                                            )
                                        };
                                        if let Ok(gl_r) = gl_res {
                                            ACTIVE_BACKEND.store(BACKEND_GLES3, Ordering::Relaxed);
                                            renderer = Some(LiveBackend::Gles(Box::new(gl_r)));
                                        }
                                    }
                                }
                            }
                        }
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = (window, width, height);
                    }
                }
                RenderCmd::Resize { width, height } => {
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.resize(width, height);
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = (width, height);
                    }
                }
                RenderCmd::UpdateEnvironment {
                    sky_mode,
                    time_of_day_hours,
                    turbidity,
                    gi_intensity,
                    exposure,
                } => {
                    scene_params.sky_mode = sky_mode_to_u32(sky_mode);
                    scene_params.time_of_day_hours = time_of_day_hours.rem_euclid(24.0);
                    scene_params.turbidity = turbidity.clamp(1.0, 10.0);
                    scene_params.gi_intensity = gi_intensity.clamp(0.0, 4.0);
                    scene_params.exposure = exposure.clamp(0.05, 4.0);
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.set_params(scene_params);
                    }
                }
                RenderCmd::UpdateSunLight {
                    enabled,
                    intensity,
                    cast_shadows,
                } => {
                    scene_params.sun_enabled = enabled;
                    scene_params.sun_intensity = intensity.clamp(0.0, 4.0);
                    scene_params.cast_shadows = cast_shadows;
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.set_params(scene_params);
                    }
                }
                RenderCmd::OrbitCamera {
                    delta_yaw,
                    delta_pitch,
                    delta_zoom,
                } => {
                    scene_params.orbit(delta_yaw, delta_pitch, delta_zoom);
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.set_params(scene_params);
                    }
                }
                RenderCmd::Destroy => {
                    #[cfg(target_os = "android")]
                    {
                        renderer = None;
                        ACTIVE_BACKEND.store(BACKEND_NONE, Ordering::Relaxed);
                        if !active_window.is_null() {
                            unsafe { ndk_sys::ANativeWindow_release(active_window) };
                            active_window = std::ptr::null_mut();
                        }
                    }
                }
            }
        }

        #[cfg(target_os = "android")]
        if let Some(r) = renderer.as_mut() {
            r.render_frame();
            continue;
        }

        thread::sleep(std::time::Duration::from_millis(4));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineVersion<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    unowned_env
        .with_env(|env| env.new_string("0.1.0"))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_activeBackendName<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    unowned_env
        .with_env(|env| env.new_string(active_backend_label()))
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceCreated<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    width: jint,
    height: jint,
) {
    #[cfg(target_os = "android")]
    let window_addr = unsafe {
        let win = ndk_sys::ANativeWindow_fromSurface(
            unowned_env.as_raw() as *mut _,
            surface.as_raw() as _,
        );
        win as usize
    };
    #[cfg(not(target_os = "android"))]
    let window_addr = {
        let _ = (unowned_env, surface);
        0usize
    };

    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::Create {
            window: window_addr,
            width: width.max(1) as u32,
            height: height.max(1) as u32,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceChanged<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::Resize {
            width: width.max(1) as u32,
            height: height.max(1) as u32,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceDestroyed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::Destroy);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updateEnvironment<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    sky_mode: jint,
    time_of_day_hours: jfloat,
    turbidity: jfloat,
    gi_intensity: jfloat,
    exposure: jfloat,
) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::UpdateEnvironment {
            sky_mode: sky_mode_from_jint(sky_mode),
            time_of_day_hours,
            turbidity,
            gi_intensity,
            exposure,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_updateSunLight<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    enabled: jboolean,
    intensity: jfloat,
    cast_shadows: jboolean,
) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::UpdateSunLight {
            enabled,
            intensity,
            cast_shadows,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_orbitCamera<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    delta_yaw: jfloat,
    delta_pitch: jfloat,
    delta_zoom: jfloat,
) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::OrbitCamera {
            delta_yaw,
            delta_pitch,
            delta_zoom,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_runBbScript<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    source: JString<'local>,
) -> JString<'local> {
    unowned_env
        .with_env(|env| {
            let src = source.try_to_string(env)?;
            let output = execute_bb_script(&src);
            env.new_string(output)
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[cfg(test)]
mod tests {
    use super::{active_backend_label, execute_bb_script};

    #[test]
    fn execute_bb_script_runs_main_and_reports_errors() {
        let ok = execute_bb_script("fn main() -> i32 {
    bite x: i32 = 40
    return x + 2
}
");
        assert_eq!(ok, "OK: 42");

        let err = execute_bb_script("fn main() -> i32 {
    return true
}
");
        assert!(!err.starts_with("OK:"));
        assert!(err.contains("2:"));
    }

    #[test]
    fn active_backend_label_is_valid() {
        let label = active_backend_label();
        assert!(matches!(label, "None" | "Vulkan 1.1+" | "GLES 3.0"));
    }
}
