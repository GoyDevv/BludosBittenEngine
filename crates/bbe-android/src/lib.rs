#![deny(warnings)]

use bbe_bb::heap::ObjKind;
use bbe_bb::{LineIndex, Value, Vm, compile_source};
use bbe_core::Vec3;
use bbe_engine::gizmo::{
    CameraRay, GizmoAxis, GizmoMode, PickableNode, camera_ray_from_norm, drag_gizmo,
    pick_gizmo_axis, pick_scene_node,
};
use bbe_engine::scene::SkyMode;
use bbe_renderer::{LiveLight, LiveSceneObject, LiveSceneParams, PrimitiveShape};
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString, JFloatArray};
use jni::sys::{jboolean, jfloat, jint, jlong};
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
        params: Box<LiveSceneParams>,
    },
    Resize {
        width: u32,
        height: u32,
    },
    SyncParams(Box<LiveSceneParams>),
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

struct ActiveDrag {
    node_id: u64,
    axis: GizmoAxis,
    mode: GizmoMode,
    prev_ray: CameraRay,
}

struct SharedEditorScene {
    params: LiveSceneParams,
    aspect: f32,
    drag: Option<ActiveDrag>,
}

impl Default for SharedEditorScene {
    fn default() -> Self {
        Self {
            params: LiveSceneParams::default(),
            aspect: 16.0 / 9.0,
            drag: None,
        }
    }
}

impl SharedEditorScene {
    fn gizmo_scale_for(&self, origin: [f32; 3]) -> f32 {
        let cam_pos = self.params.camera_position();
        ((cam_pos - Vec3::from_array(origin)).length() * 0.16).clamp(0.4, 3.0)
    }

    fn cast_ray(&self, norm_x: f32, norm_y: f32) -> CameraRay {
        let inv_vp = self.params.inv_view_proj_matrix(self.aspect);
        camera_ray_from_norm(norm_x, norm_y, inv_vp)
    }

    fn pick_node(&self, norm_x: f32, norm_y: f32) -> Option<u64> {
        let ray = self.cast_ray(norm_x, norm_y);
        let mut pickables = Vec::with_capacity(self.params.objects.len() + self.params.lights.len());
        for obj in &self.params.objects {
            if obj.id == 0 {
                continue;
            }
            pickables.push(PickableNode {
                id: obj.id,
                position: obj.position,
                half_extents: [
                    (obj.scale[0].abs() * 0.5).max(0.25),
                    (obj.scale[1].abs() * 0.5).max(0.25),
                    (obj.scale[2].abs() * 0.5).max(0.25),
                ],
            });
        }
        for light in &self.params.lights {
            pickables.push(PickableNode {
                id: light.id,
                position: light.position,
                half_extents: [0.35, 0.35, 0.35],
            });
        }
        pick_scene_node(ray, &pickables)
    }

    fn start_drag(&mut self, norm_x: f32, norm_y: f32) -> i32 {
        self.drag = None;
        let Some(node_id) = self.params.selected_node_id else {
            return 0;
        };
        let Some(origin) = self.params.selected_origin() else {
            return 0;
        };
        let ray = self.cast_ray(norm_x, norm_y);
        let mode = GizmoMode::from_u32(self.params.gizmo_mode);
        let scale = self.gizmo_scale_for(origin);
        let axis = pick_gizmo_axis(ray, origin, scale, mode);
        if axis == GizmoAxis::None {
            self.params.active_gizmo_axis = 0;
            return 0;
        }
        self.params.active_gizmo_axis = axis as u32;
        self.drag = Some(ActiveDrag {
            node_id,
            axis,
            mode,
            prev_ray: ray,
        });
        axis as i32
    }

    fn move_drag(&mut self, norm_x: f32, norm_y: f32) -> Option<[f32; 9]> {
        let drag = self.drag.as_ref()?;
        let node_id = drag.node_id;
        let axis = drag.axis;
        let mode = drag.mode;
        let prev_ray = drag.prev_ray;
        let curr_ray = self.cast_ray(norm_x, norm_y);

        if let Some(obj) = self.params.objects.iter_mut().find(|o| o.id == node_id) {
            let (new_pos, new_rot, new_scale) = drag_gizmo(
                axis,
                mode,
                prev_ray,
                curr_ray,
                obj.position,
                obj.position,
                obj.rotation_deg,
                obj.scale,
            );
            obj.position = new_pos;
            obj.rotation_deg = new_rot;
            obj.scale = new_scale;
            if let Some(d) = self.drag.as_mut() {
                d.prev_ray = curr_ray;
            }
            return Some([
                new_pos[0],
                new_pos[1],
                new_pos[2],
                new_rot[0],
                new_rot[1],
                new_rot[2],
                new_scale[0],
                new_scale[1],
                new_scale[2],
            ]);
        }

        if let Some(light) = self.params.lights.iter_mut().find(|l| l.id == node_id) {
            let (new_pos, _, _) = drag_gizmo(
                axis,
                GizmoMode::Translate,
                prev_ray,
                curr_ray,
                light.position,
                light.position,
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 1.0],
            );
            light.position = new_pos;
            if let Some(d) = self.drag.as_mut() {
                d.prev_ray = curr_ray;
            }
            return Some([
                new_pos[0],
                new_pos[1],
                new_pos[2],
                0.0,
                0.0,
                0.0,
                1.0,
                1.0,
                1.0,
            ]);
        }

        None
    }

    fn end_drag(&mut self) {
        self.drag = None;
        self.params.active_gizmo_axis = 0;
    }

    #[allow(clippy::too_many_arguments)]
    fn upsert_node(
        &mut self,
        node_id: u64,
        kind: i32,
        pos: [f32; 3],
        rot: [f32; 3],
        scale: [f32; 3],
        color: [f32; 3],
        metallic: f32,
        roughness: f32,
        intensity: f32,
        range: f32,
        enabled: bool,
    ) {
        match kind {
            0 | 1 | 2 => {
                if !enabled {
                    self.params.objects.retain(|o| o.id != node_id);
                    return;
                }
                let shape = PrimitiveShape::from_u32(kind as u32);
                let obj = LiveSceneObject {
                    id: node_id,
                    shape,
                    position: pos,
                    rotation_deg: rot,
                    scale: [scale[0].max(0.05), scale[1].max(0.05), scale[2].max(0.05)],
                    base_color: color,
                    metallic: metallic.clamp(0.0, 1.0),
                    roughness: roughness.clamp(0.04, 1.0),
                };
                if let Some(existing) = self.params.objects.iter_mut().find(|o| o.id == node_id) {
                    *existing = obj;
                } else {
                    self.params.objects.push(obj);
                }
            }
            3 | 4 => {
                if !enabled {
                    self.params.lights.retain(|l| l.id != node_id);
                    return;
                }
                let light = LiveLight {
                    id: node_id,
                    position: pos,
                    color,
                    intensity: intensity.max(0.0),
                    range: range.max(0.5),
                };
                if let Some(existing) = self.params.lights.iter_mut().find(|l| l.id == node_id) {
                    *existing = light;
                } else {
                    self.params.lights.push(light);
                }
            }
            _ => {}
        }
    }

    fn remove_node(&mut self, node_id: u64) {
        if node_id != 0 {
            self.params.objects.retain(|o| o.id != node_id);
            self.params.lights.retain(|l| l.id != node_id);
        }
        if self.params.selected_node_id == Some(node_id) {
            self.params.selected_node_id = None;
        }
    }
}

struct RenderThreadHost {
    tx: Sender<RenderCmd>,
    _handle: JoinHandle<()>,
}

static HOST: OnceLock<Mutex<RenderThreadHost>> = OnceLock::new();
static SCENE: OnceLock<Mutex<SharedEditorScene>> = OnceLock::new();

fn scene_state() -> &'static Mutex<SharedEditorScene> {
    SCENE.get_or_init(|| Mutex::new(SharedEditorScene::default()))
}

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

fn send_params_snapshot(params: LiveSceneParams) {
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::SyncParams(Box::new(params)));
    }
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
                    params,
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
                                    *params,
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
                        let _ = (window, width, height, params);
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
                RenderCmd::SyncParams(params) => {
                    #[cfg(target_os = "android")]
                    if let Some(r) = renderer.as_mut() {
                        r.set_params(*params);
                    }
                    #[cfg(not(target_os = "android"))]
                    {
                        let _ = params;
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

    let w = width.max(1) as u32;
    let h = height.max(1) as u32;
    let params = if let Ok(mut scene) = scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
        scene.params.clone()
    } else {
        LiveSceneParams::default()
    };

    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::Create {
            window: window_addr,
            width: w,
            height: h,
            params: Box::new(params),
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
    let w = width.max(1) as u32;
    let h = height.max(1) as u32;
    if let Ok(mut scene) = scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
    }
    if let Ok(host) = ensure_host().lock() {
        let _ = host.tx.send(RenderCmd::Resize { width: w, height: h });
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
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.sky_mode = sky_mode_to_u32(sky_mode_from_jint(sky_mode));
        scene.params.time_of_day_hours = time_of_day_hours.rem_euclid(24.0);
        scene.params.turbidity = turbidity.clamp(1.0, 10.0);
        scene.params.gi_intensity = gi_intensity.clamp(0.0, 4.0);
        scene.params.exposure = exposure.clamp(0.05, 4.0);
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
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
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.sun_enabled = enabled;
        scene.params.sun_intensity = intensity.clamp(0.0, 4.0);
        scene.params.cast_shadows = cast_shadows;
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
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
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.orbit(delta_yaw, delta_pitch, delta_zoom);
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_panCamera<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    delta_right: jfloat,
    delta_up: jfloat,
) {
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.pan_camera(delta_right, delta_up);
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setGizmoMode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    mode: jint,
) {
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.gizmo_mode = (mode.clamp(0, 2)) as u32;
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_setSelectedNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
) {
    if let Ok(mut scene) = scene_state().lock() {
        scene.params.selected_node_id = if node_id >= 0 {
            Some(node_id as u64)
        } else {
            None
        };
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportTap<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> jlong {
    if let Ok(mut scene) = scene_state().lock() {
        if let Some(hit_id) = scene.pick_node(norm_x, norm_y) {
            scene.params.selected_node_id = Some(hit_id);
            let snapshot = scene.params.clone();
            drop(scene);
            send_params_snapshot(snapshot);
            return hit_id as jlong;
        }
    }
    -1
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragStart<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> jint {
    if let Ok(mut scene) = scene_state().lock() {
        let axis = scene.start_drag(norm_x, norm_y);
        if axis != 0 {
            let snapshot = scene.params.clone();
            drop(scene);
            send_params_snapshot(snapshot);
        }
        return axis;
    }
    0
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragMove<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    norm_x: jfloat,
    norm_y: jfloat,
) -> JFloatArray<'local> {
    let updated = if let Ok(mut scene) = scene_state().lock() {
        let res = scene.move_drag(norm_x, norm_y);
        if res.is_some() {
            let snapshot = scene.params.clone();
            drop(scene);
            send_params_snapshot(snapshot);
        }
        res
    } else {
        None
    };

    unowned_env
        .with_env(|env| match updated {
            Some(vals) => {
                let arr = env.new_float_array(9)?;
                arr.set_region(env, 0, &vals)?;
                Ok(arr)
            }
            None => env.new_float_array(0),
        })
        .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_onViewportDragEnd<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    if let Ok(mut scene) = scene_state().lock() {
        scene.end_drag();
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_upsertSceneNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
    kind: jint,
    px: jfloat,
    py: jfloat,
    pz: jfloat,
    rx: jfloat,
    ry: jfloat,
    rz: jfloat,
    sx: jfloat,
    sy: jfloat,
    sz: jfloat,
    r: jfloat,
    g: jfloat,
    b: jfloat,
    metallic: jfloat,
    roughness: jfloat,
    intensity: jfloat,
    range: jfloat,
    enabled: jboolean,
) {
    if node_id < 0 {
        return;
    }
    if let Ok(mut scene) = scene_state().lock() {
        scene.upsert_node(
            node_id as u64,
            kind,
            [px, py, pz],
            [rx, ry, rz],
            [sx, sy, sz],
            [r, g, b],
            metallic,
            roughness,
            intensity,
            range,
            enabled,
        );
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_removeSceneNode<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    node_id: jlong,
) {
    if node_id < 0 {
        return;
    }
    if let Ok(mut scene) = scene_state().lock() {
        scene.remove_node(node_id as u64);
        let snapshot = scene.params.clone();
        drop(scene);
        send_params_snapshot(snapshot);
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
    use super::{SharedEditorScene, active_backend_label, execute_bb_script};

    #[test]
    fn execute_bb_script_runs_main_and_reports_errors() {
        let ok = execute_bb_script(
            "fn main() -> i32 {
    bite x: i32 = 40
    return x + 2
}
",
        );
        assert_eq!(ok, "OK: 42");

        let err = execute_bb_script(
            "fn main() -> i32 {
    return true
}
",
        );
        assert!(!err.starts_with("OK:"));
        assert!(err.contains("2:"));
    }

    #[test]
    fn active_backend_label_is_valid() {
        let label = active_backend_label();
        assert!(matches!(label, "None" | "Vulkan 1.1+" | "GLES 3.0"));
    }

    #[test]
    fn shared_scene_tap_pick_and_gizmo_drag_update_node() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            3,
            0,
            [0.0, 0.5, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.8, 0.2, 0.2],
            0.2,
            0.4,
            0.0,
            0.0,
            true,
        );
        let picked = scene.pick_node(0.5, 0.5);
        assert_eq!(picked, Some(3));

        scene.params.selected_node_id = picked;
        let vp = bbe_core::Mat4::from_cols_array_2d(&scene.params.view_proj_matrix(scene.aspect));
        let clip = vp * bbe_core::Vec4::new(0.7, 0.5, 0.0, 1.0);
        let nx = (clip.x / clip.w) * 0.5 + 0.5;
        let ny = (1.0 - (clip.y / clip.w)) * 0.5;
        let axis = scene.start_drag(nx, ny);
        assert_eq!(axis, 1);
        let moved = scene.move_drag(nx + 0.08, ny);
        let vals = moved.expect("gizmo drag should return updated TRS");
        assert!(vals[0] > 0.1);
        scene.end_drag();
        assert_eq!(scene.params.active_gizmo_axis, 0);
    }

    #[test]
    fn shared_scene_upsert_and_remove_lights() {
        let mut scene = SharedEditorScene::default();
        scene.upsert_node(
            10,
            3,
            [2.0, 1.5, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.8, 0.5],
            0.0,
            0.0,
            4.5,
            8.0,
            true,
        );
        assert_eq!(scene.params.lights.len(), 1);
        scene.remove_node(10);
        assert!(scene.params.lights.is_empty());
    }
}
