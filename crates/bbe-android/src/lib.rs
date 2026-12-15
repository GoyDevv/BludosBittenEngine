#![deny(warnings)]

use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::jint;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};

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
    Destroy,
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

fn render_thread_main(rx: mpsc::Receiver<RenderCmd>) {
    #[cfg(target_os = "android")]
    let mut renderer: Option<Box<dyn bbe_renderer::RenderBackend>> = None;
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
                        if !active_window.is_null() {
                            unsafe { ndk_sys::ANativeWindow_release(active_window) };
                        }
                        active_window = window as *mut ndk_sys::ANativeWindow;
                        if !active_window.is_null() {
                            if let Ok(shader) = bbe_renderer::compile_wgsl(
                                bbe_renderer::shader::TRIANGLE_WGSL,
                                "vs_main",
                                "fs_main",
                            ) {
                                let win_ptr = active_window as *mut std::ffi::c_void;
                                let vk_res = unsafe {
                                    bbe_renderer::vulkan::VulkanTriangleRenderer::new_android(
                                        win_ptr,
                                        width,
                                        height,
                                        &shader.spirv,
                                    )
                                };
                                renderer = match vk_res {
                                    Ok(vk_r) => Some(Box::new(vk_r)),
                                    Err(_) => unsafe {
                                        bbe_renderer::gles::GlesFallbackRenderer::new_android(
                                            win_ptr,
                                            width,
                                            height,
                                            &shader.glsl_vs,
                                            &shader.glsl_fs,
                                        )
                                        .ok()
                                        .map(|gl_r| Box::new(gl_r) as Box<dyn bbe_renderer::RenderBackend>)
                                    },
                                };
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
                        let _ = r.resize(width, height);
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = (width, height);
                    }
                }
                RenderCmd::Destroy => {
                    #[cfg(target_os = "android")]
                    {
                        renderer = None;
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
            let _ = r.render_frame();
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
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onSurfaceCreated<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    width: jint,
    height: jint,
) {
    #[cfg(target_os = "android")]
    let window_addr = unsafe {
        let win = ndk_sys::ANativeWindow_fromSurface(unowned_env.as_raw() as *mut _, surface.as_raw() as _);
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
