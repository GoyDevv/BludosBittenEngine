use std::env;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{Window, WindowId};

pub struct DesktopPaths {
    pub storage_root: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub crash_dir: PathBuf,
}

pub fn resolve_desktop_paths() -> DesktopPaths {
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
        .unwrap_or_else(std::env::temp_dir)
        .join("BludosBittenEngine");
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("APPDATA").map(PathBuf::from))
        .or_else(|| home.as_ref().map(|h| h.join(".config")))
        .unwrap_or_else(std::env::temp_dir)
        .join("BludosBittenEngine");
    let cache = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("LOCALAPPDATA").map(PathBuf::from))
        .or_else(|| home.as_ref().map(|h| h.join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("BludosBittenEngine");
    DesktopPaths {
        storage_root: data.clone(),
        config_dir: config,
        cache_dir: cache.clone(),
        crash_dir: data.join("crashes"),
    }
}

pub fn apply_runtime_env(paths: &DesktopPaths) {
    let _ = std::fs::create_dir_all(&paths.cache_dir);
    unsafe {
        env::set_var("BBE_PIPELINE_CACHE_DIR", &paths.cache_dir);
    }
}

pub fn android_key_from_winit(code: KeyCode) -> Option<i32> {
    Some(match code {
        KeyCode::KeyA => 29,
        KeyCode::KeyB => 30,
        KeyCode::KeyC => 31,
        KeyCode::KeyD => 32,
        KeyCode::KeyE => 33,
        KeyCode::KeyF => 34,
        KeyCode::KeyG => 35,
        KeyCode::KeyH => 36,
        KeyCode::KeyI => 37,
        KeyCode::KeyJ => 38,
        KeyCode::KeyK => 39,
        KeyCode::KeyL => 40,
        KeyCode::KeyM => 41,
        KeyCode::KeyN => 42,
        KeyCode::KeyO => 43,
        KeyCode::KeyP => 44,
        KeyCode::KeyQ => 45,
        KeyCode::KeyR => 46,
        KeyCode::KeyS => 47,
        KeyCode::KeyT => 48,
        KeyCode::KeyU => 49,
        KeyCode::KeyV => 50,
        KeyCode::KeyW => 51,
        KeyCode::KeyX => 52,
        KeyCode::KeyY => 53,
        KeyCode::KeyZ => 54,
        KeyCode::Digit0 => 7,
        KeyCode::Digit1 => 8,
        KeyCode::Digit2 => 9,
        KeyCode::Digit3 => 10,
        KeyCode::Digit4 => 11,
        KeyCode::Digit5 => 12,
        KeyCode::Digit6 => 13,
        KeyCode::Digit7 => 14,
        KeyCode::Digit8 => 15,
        KeyCode::Digit9 => 16,
        KeyCode::F1 => 131,
        KeyCode::F2 => 132,
        KeyCode::F3 => 133,
        KeyCode::F4 => 134,
        KeyCode::F5 => 135,
        KeyCode::F6 => 136,
        KeyCode::F7 => 137,
        KeyCode::F8 => 138,
        KeyCode::F9 => 139,
        KeyCode::F10 => 140,
        KeyCode::F11 => 141,
        KeyCode::F12 => 142,
        KeyCode::Space => 62,
        KeyCode::Backspace => 67,
        KeyCode::Enter => 66,
        KeyCode::Delete => 112,
        KeyCode::Tab => 61,
        KeyCode::Escape => 111,
        KeyCode::ArrowUp => 19,
        KeyCode::ArrowDown => 20,
        KeyCode::ArrowLeft => 21,
        KeyCode::ArrowRight => 22,
        KeyCode::Home => 122,
        KeyCode::End => 123,
        KeyCode::PageUp => 92,
        KeyCode::PageDown => 93,
        KeyCode::ShiftLeft | KeyCode::ShiftRight => 59,
        KeyCode::ControlLeft | KeyCode::ControlRight => 113,
        KeyCode::AltLeft | KeyCode::AltRight => 57,
        _ => return None,
    })
}

pub fn meta_state_from_modifiers(mods: ModifiersState) -> i32 {
    let mut meta = 0;
    if mods.shift_key() {
        meta |= 0xc1;
    }
    if mods.control_key() {
        meta |= 0x7000;
    }
    if mods.alt_key() {
        meta |= 0x32;
    }
    meta
}

pub fn locate_bbpak() -> Option<PathBuf> {
    if let Some(arg) = env::args_os().nth(1) {
        let p = PathBuf::from(arg);
        if p.is_file() {
            return Some(p);
        }
    }
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("game.bbpak");
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let cwd = PathBuf::from("game.bbpak");
    if cwd.is_file() {
        return Some(cwd);
    }
    None
}

pub struct DesktopAudio {
    _stream: Option<cpal::Stream>,
}

impl DesktopAudio {
    pub fn start() -> Self {
        let host = cpal::default_host();
        let Some(device) = host.default_output_device() else {
            eprintln!("bbe-desktop: no audio output device; mixer will stay silent");
            return Self { _stream: None };
        };
        let config = match device.default_output_config() {
            Ok(c) => c,
            Err(err) => {
                eprintln!("bbe-desktop: audio config failed: {err}");
                return Self { _stream: None };
            }
        };
        let channels = config.channels() as usize;
        let sample_format = config.sample_format();
        let stream_config: cpal::StreamConfig = config.into();
        let err_fn = |err| eprintln!("bbe-desktop: audio stream error: {err}");
        let stream = match sample_format {
            cpal::SampleFormat::I16 => device.build_output_stream(
                &stream_config,
                move |data: &mut [i16], _| fill_i16(data, channels),
                err_fn,
                None,
            ),
            cpal::SampleFormat::F32 => device.build_output_stream(
                &stream_config,
                move |data: &mut [f32], _| fill_f32(data, channels),
                err_fn,
                None,
            ),
            other => {
                eprintln!("bbe-desktop: unsupported audio sample format {other:?}");
                return Self { _stream: None };
            }
        };
        match stream {
            Ok(s) => {
                if let Err(err) = s.play() {
                    eprintln!("bbe-desktop: audio play failed: {err}");
                    Self { _stream: None }
                } else {
                    Self { _stream: Some(s) }
                }
            }
            Err(err) => {
                eprintln!("bbe-desktop: audio stream build failed: {err}");
                Self { _stream: None }
            }
        }
    }
}

fn fill_i16(data: &mut [i16], channels: usize) {
    if channels == 0 {
        data.fill(0);
        return;
    }
    let frames = data.len() / channels;
    let mut stereo = vec![0i16; frames * 2];
    bbe_android::desktop_api::render_audio_i16(&mut stereo);
    for frame in 0..frames {
        let l = stereo[frame * 2];
        let r = stereo[frame * 2 + 1];
        let base = frame * channels;
        data[base] = l;
        if channels > 1 {
            data[base + 1] = r;
        }
        for ch in 2..channels {
            data[base + ch] = 0;
        }
    }
}

fn fill_f32(data: &mut [f32], channels: usize) {
    if channels == 0 {
        data.fill(0.0);
        return;
    }
    let frames = data.len() / channels;
    let mut stereo = vec![0i16; frames * 2];
    bbe_android::desktop_api::render_audio_i16(&mut stereo);
    for frame in 0..frames {
        let l = stereo[frame * 2] as f32 / 32767.0;
        let r = stereo[frame * 2 + 1] as f32 / 32767.0;
        let base = frame * channels;
        data[base] = l;
        if channels > 1 {
            data[base + 1] = r;
        }
        for ch in 2..channels {
            data[base + ch] = 0.0;
        }
    }
}

pub struct GamepadPump {
    gilrs: Option<gilrs::Gilrs>,
    held: Arc<Mutex<Vec<i32>>>,
}

impl Default for GamepadPump {
    fn default() -> Self {
        Self::new()
    }
}

impl GamepadPump {
    pub fn new() -> Self {
        match gilrs::Gilrs::new() {
            Ok(g) => Self {
                gilrs: Some(g),
                held: Arc::new(Mutex::new(Vec::new())),
            },
            Err(err) => {
                eprintln!("bbe-desktop: gamepad init skipped: {err}");
                Self {
                    gilrs: None,
                    held: Arc::new(Mutex::new(Vec::new())),
                }
            }
        }
    }

    pub fn poll(&mut self) {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };
        while let Some(gilrs::Event { event, .. }) = gilrs.next_event() {
            match event {
                gilrs::EventType::ButtonPressed(btn, _) => {
                    if let Some(code) = gamepad_button_to_android(btn) {
                        bbe_android::desktop_api::key(code, true, 0);
                        if let Ok(mut held) = self.held.lock()
                            && !held.contains(&code)
                        {
                            held.push(code);
                        }
                    }
                }
                gilrs::EventType::ButtonReleased(btn, _) => {
                    if let Some(code) = gamepad_button_to_android(btn) {
                        bbe_android::desktop_api::key(code, false, 0);
                        if let Ok(mut held) = self.held.lock() {
                            held.retain(|c| *c != code);
                        }
                    }
                }
                gilrs::EventType::AxisChanged(axis, value, _) => {
                    apply_axis(axis, value);
                }
                _ => {}
            }
        }
    }
}

fn gamepad_button_to_android(btn: gilrs::Button) -> Option<i32> {
    Some(match btn {
        gilrs::Button::South => 62,
        gilrs::Button::East => 33,
        gilrs::Button::West => 34,
        gilrs::Button::North => 46,
        gilrs::Button::DPadUp => 19,
        gilrs::Button::DPadDown => 20,
        gilrs::Button::DPadLeft => 21,
        gilrs::Button::DPadRight => 22,
        gilrs::Button::Start => 66,
        gilrs::Button::Select => 111,
        _ => return None,
    })
}

fn apply_axis(axis: gilrs::Axis, value: f32) {
    let dead = 0.35;
    match axis {
        gilrs::Axis::LeftStickX => {
            bbe_android::desktop_api::key(29, value < -dead, 0);
            bbe_android::desktop_api::key(32, value > dead, 0);
        }
        gilrs::Axis::LeftStickY => {
            bbe_android::desktop_api::key(51, value > dead, 0);
            bbe_android::desktop_api::key(47, value < -dead, 0);
        }
        gilrs::Axis::RightStickX | gilrs::Axis::RightStickY => {
            let dx = if axis == gilrs::Axis::RightStickX {
                value * 12.0
            } else {
                0.0
            };
            let dy = if axis == gilrs::Axis::RightStickY {
                -value * 12.0
            } else {
                0.0
            };
            if dx.abs() > 0.4 || dy.abs() > 0.4 {
                bbe_android::desktop_api::mouse_relative(dx, dy, 2);
            }
        }
        _ => {}
    }
}

#[derive(Clone, Debug)]
pub struct LaunchOptions {
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub max_frames: Option<u64>,
    pub project: Option<String>,
    pub play_pak: Option<PathBuf>,
    pub start_playtest: bool,
}

impl Default for LaunchOptions {
    fn default() -> Self {
        Self {
            title: "BludosBittenEngine".to_string(),
            width: 1280,
            height: 720,
            max_frames: None,
            project: None,
            play_pak: None,
            start_playtest: false,
        }
    }
}

pub fn parse_launch_options(default_title: &str) -> LaunchOptions {
    let mut opts = LaunchOptions {
        title: default_title.to_string(),
        ..LaunchOptions::default()
    };
    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--width" => {
                if let Some(v) = args.next() {
                    opts.width = v.parse().unwrap_or(opts.width);
                }
            }
            "--height" => {
                if let Some(v) = args.next() {
                    opts.height = v.parse().unwrap_or(opts.height);
                }
            }
            "--frames" => {
                if let Some(v) = args.next() {
                    opts.max_frames = v.parse().ok();
                }
            }
            "--project" => {
                opts.project = args.next();
            }
            "--play" => {
                if let Some(v) = args.next() {
                    opts.play_pak = Some(PathBuf::from(v));
                    opts.start_playtest = true;
                }
            }
            "--playtest" => {
                opts.start_playtest = true;
            }
            other if !other.starts_with('-') && opts.play_pak.is_none() => {
                let p = PathBuf::from(other);
                if p.is_file() {
                    opts.play_pak = Some(p);
                    opts.start_playtest = true;
                }
            }
            _ => {}
        }
    }
    opts
}

struct DesktopApp {
    opts: LaunchOptions,
    window: Option<Arc<Window>>,
    audio: Option<DesktopAudio>,
    gamepads: GamepadPump,
    start: Instant,
    frames: u64,
    cursor: [f32; 2],
    button_state: i32,
    modifiers: ModifiersState,
    attached: bool,
}

impl DesktopApp {
    fn new(opts: LaunchOptions) -> Self {
        Self {
            opts,
            window: None,
            audio: None,
            gamepads: GamepadPump::new(),
            start: Instant::now(),
            frames: 0,
            cursor: [0.0, 0.0],
            button_state: 0,
            modifiers: ModifiersState::empty(),
            attached: false,
        }
    }

    fn boot_engine(&self) {
        let paths = resolve_desktop_paths();
        apply_runtime_env(&paths);
        bbe_android::desktop_api::boot(paths.storage_root, paths.config_dir, paths.crash_dir);
        if let Some(project) = &self.opts.project {
            let _ = bbe_android::desktop_api::open_project(project);
        }
        if let Some(pak) = &self.opts.play_pak {
            bbe_android::desktop_api::set_standalone_pak(pak.clone());
        }
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        self.boot_engine();
        let templates = resolve_desktop_paths().storage_root.join("templates");
        let _ = bbe_engine::game_export::install_bundled_templates(&templates);
        let attrs = Window::default_attributes()
            .with_title(self.opts.title.clone())
            .with_inner_size(LogicalSize::new(
                self.opts.width as f64,
                self.opts.height as f64,
            ));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                eprintln!("bbe-desktop: failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        let scale = window.scale_factor() as f32;
        let display = match window.display_handle() {
            Ok(h) => h.as_raw(),
            Err(err) => {
                eprintln!("bbe-desktop: display handle failed: {err}");
                event_loop.exit();
                return;
            }
        };
        let handle = match window.window_handle() {
            Ok(h) => h.as_raw(),
            Err(err) => {
                eprintln!("bbe-desktop: window handle failed: {err}");
                event_loop.exit();
                return;
            }
        };
        if let Err(err) = bbe_android::desktop_api::attach_window(
            display,
            handle,
            size.width.max(1),
            size.height.max(1),
            scale,
        ) {
            eprintln!("bbe-desktop: Vulkan window init failed: {err}");
            event_loop.exit();
            return;
        }
        self.attached = true;
        self.audio = Some(DesktopAudio::start());
        if self.opts.start_playtest && self.opts.play_pak.is_none() {
            let _ = bbe_android::desktop_api::start_playtest();
        }
        window.request_redraw();
        self.window = Some(window);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }
            WindowEvent::Resized(size) => {
                if let Some(window) = &self.window {
                    bbe_android::desktop_api::resize(
                        size.width.max(1),
                        size.height.max(1),
                        window.scale_factor() as f32,
                    );
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    bbe_android::desktop_api::resize(
                        size.width.max(1),
                        size.height.max(1),
                        scale_factor as f32,
                    );
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = [position.x as f32, position.y as f32];
                bbe_android::desktop_api::mouse_hover(
                    self.cursor[0],
                    self.cursor[1],
                    self.button_state,
                );
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let (code, bit) = match button {
                    MouseButton::Left => (1, 1),
                    MouseButton::Right => (2, 2),
                    MouseButton::Middle => (4, 4),
                    MouseButton::Back => (8, 8),
                    MouseButton::Forward => (16, 16),
                    MouseButton::Other(_) => (0, 0),
                };
                let pressed = state == ElementState::Pressed;
                if pressed {
                    self.button_state |= bit;
                } else {
                    self.button_state &= !bit;
                }
                if code != 0 {
                    bbe_android::desktop_api::mouse_button(
                        self.cursor[0],
                        self.cursor[1],
                        code,
                        pressed,
                        self.button_state,
                    );
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (h, v) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (x, y),
                    MouseScrollDelta::PixelDelta(p) => (p.x as f32 / 40.0, p.y as f32 / 40.0),
                };
                bbe_android::desktop_api::mouse_scroll(h, v, self.cursor[0], self.cursor[1]);
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods.state();
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if code == KeyCode::Escape
                        && event.state == ElementState::Pressed
                        && bbe_android::desktop_api::back()
                    {
                        return;
                    }
                    if let Some(android) = android_key_from_winit(code) {
                        bbe_android::desktop_api::key(
                            android,
                            event.state == ElementState::Pressed,
                            meta_state_from_modifiers(self.modifiers),
                        );
                    }
                }
                if event.state == ElementState::Pressed
                    && let Some(text) = event.text
                {
                    let s = text.to_string();
                    if !s.is_empty() && !s.chars().all(|c| c.is_control()) {
                        bbe_android::desktop_api::text(s);
                    }
                }
            }
            WindowEvent::Focused(false) => {
                bbe_android::desktop_api::focus_lost();
            }
            WindowEvent::RedrawRequested => {
                self.gamepads.poll();
                let nanos = self.start.elapsed().as_nanos() as i64;
                let status = bbe_android::desktop_api::render(nanos);
                if status < 0 {
                    eprintln!("bbe-desktop: render failed with status {status}");
                }
                if (status & bbe_android::desktop_api::FRAME_STATUS_SHOULD_STOP_AUDIO) != 0 {
                    bbe_android::desktop_api::stop_audio();
                }
                self.frames += 1;
                if let Some(limit) = self.opts.max_frames
                    && self.frames >= limit
                {
                    event_loop.exit();
                    return;
                }
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if self.attached {
            bbe_android::desktop_api::detach();
            self.attached = false;
        }
        self.audio = None;
    }
}

pub fn run_desktop(opts: LaunchOptions) -> Result<(), String> {
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = DesktopApp::new(opts);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_wasd_and_escape() {
        assert_eq!(android_key_from_winit(KeyCode::KeyW), Some(51));
        assert_eq!(android_key_from_winit(KeyCode::Escape), Some(111));
        assert_eq!(android_key_from_winit(KeyCode::Space), Some(62));
    }
}
