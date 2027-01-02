use std::env;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, ModifiersState, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

pub struct DesktopPaths {
    pub storage_root: PathBuf,
    pub config_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub crash_dir: PathBuf,
}

pub fn resolve_desktop_paths() -> DesktopPaths {
    #[cfg(windows)]
    {
        let roaming = env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Roaming")))
            .unwrap_or_else(std::env::temp_dir)
            .join("BludosBittenEngine");
        let local = env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .or_else(|| env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("AppData").join("Local")))
            .unwrap_or_else(|| roaming.clone())
            .join("BludosBittenEngine");
        return DesktopPaths {
            storage_root: roaming.clone(),
            config_dir: roaming.join("config"),
            cache_dir: local.join("cache"),
            crash_dir: local.join("crashes"),
        };
    }
    #[cfg(not(windows))]
    {
        let home = env::var_os("HOME").map(PathBuf::from);
        let data = env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")))
            .unwrap_or_else(std::env::temp_dir)
            .join("BludosBittenEngine");
        let config = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".config")))
            .unwrap_or_else(std::env::temp_dir)
            .join("BludosBittenEngine");
        let cache = env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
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
        KeyCode::Comma => 55,
        KeyCode::Period => 56,
        KeyCode::Backquote => 68,
        KeyCode::Minus => 69,
        KeyCode::Equal => 70,
        KeyCode::BracketLeft => 71,
        KeyCode::BracketRight => 72,
        KeyCode::Backslash => 73,
        KeyCode::Semicolon => 74,
        KeyCode::Quote => 75,
        KeyCode::Slash => 76,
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

const ENGINE_AUDIO_HZ: u32 = 48_000;

pub struct DesktopAudio {
    _stream: Option<cpal::Stream>,
}

impl DesktopAudio {
    pub fn start() -> Self {
        let host = cpal::default_host();
        let mut devices = Vec::new();
        if let Some(device) = host.default_output_device() {
            devices.push(device);
        }
        if let Ok(extra) = host.output_devices() {
            for device in extra {
                devices.push(device);
            }
        }
        if devices.is_empty() {
            eprintln!("bbe-desktop: no audio output device; mixer will stay silent");
            return Self { _stream: None };
        }
        let mut last_err = String::from("no usable output config");
        for device in devices {
            match open_output_stream(&device) {
                Ok(stream) => {
                    if let Err(err) = stream.play() {
                        last_err = format!("audio play failed: {err}");
                        continue;
                    }
                    return Self {
                        _stream: Some(stream),
                    };
                }
                Err(err) => last_err = err,
            }
        }
        eprintln!("bbe-desktop: audio unavailable ({last_err}); mixer will stay silent");
        Self { _stream: None }
    }
}

fn open_output_stream(device: &cpal::Device) -> Result<cpal::Stream, String> {
    let supported = device
        .supported_output_configs()
        .map_err(|err| format!("audio config query failed: {err}"))?;
    let mut chosen: Option<cpal::SupportedStreamConfig> = None;
    for range in supported {
        let rate = ENGINE_AUDIO_HZ.clamp(range.min_sample_rate().0, range.max_sample_rate().0);
        let candidate = range.with_sample_rate(cpal::SampleRate(rate));
        let better = match &chosen {
            None => true,
            Some(current) => {
                audio_config_score(&candidate) > audio_config_score(current)
            }
        };
        if better {
            chosen = Some(candidate);
        }
    }
    let config = match chosen {
        Some(config) => config,
        None => device
            .default_output_config()
            .map_err(|err| format!("audio config failed: {err}"))?,
    };
    let channels = config.channels() as usize;
    let sample_rate = config.sample_rate().0.max(1);
    let sample_format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();
    let err_fn = |err| eprintln!("bbe-desktop: audio stream error: {err}");
    let mut mixer = AudioMixer::new(channels, sample_rate);
    match sample_format {
        cpal::SampleFormat::I16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [i16], _| mixer.fill(data, |s| s),
            err_fn,
            None,
        ),
        cpal::SampleFormat::U16 => device.build_output_stream(
            &stream_config,
            move |data: &mut [u16], _| mixer.fill(data, |s| (s as i32 + 32768) as u16),
            err_fn,
            None,
        ),
        cpal::SampleFormat::F32 => device.build_output_stream(
            &stream_config,
            move |data: &mut [f32], _| mixer.fill(data, |s| s as f32 / 32767.0),
            err_fn,
            None,
        ),
        cpal::SampleFormat::I32 => device.build_output_stream(
            &stream_config,
            move |data: &mut [i32], _| mixer.fill(data, |s| (s as i32) << 16),
            err_fn,
            None,
        ),
        other => return Err(format!("unsupported audio sample format {other:?}")),
    }
    .map_err(|err| format!("audio stream build failed: {err}"))
}

fn audio_config_score(config: &cpal::SupportedStreamConfig) -> i32 {
    let mut score = 0;
    if config.sample_rate().0 == ENGINE_AUDIO_HZ {
        score += 4;
    }
    if config.channels() >= 2 {
        score += 2;
    }
    if matches!(
        config.sample_format(),
        cpal::SampleFormat::F32 | cpal::SampleFormat::I16
    ) {
        score += 1;
    }
    score
}

struct AudioMixer {
    channels: usize,
    sample_rate: u32,
    stereo: Vec<i16>,
    read: usize,
    cursor: f32,
}

impl AudioMixer {
    fn new(channels: usize, sample_rate: u32) -> Self {
        Self {
            channels,
            sample_rate,
            stereo: Vec::new(),
            read: 0,
            cursor: 0.0,
        }
    }

    fn ensure_engine_frames(&mut self, frames: usize) {
        let available = self.stereo.len() / 2 - self.read;
        if available >= frames {
            return;
        }
        if self.read > 0 {
            self.stereo.drain(..self.read * 2);
            self.read = 0;
        }
        let start = self.stereo.len();
        self.stereo.resize(start + frames.saturating_mul(2), 0);
        bbe_android::desktop_api::render_audio_i16(&mut self.stereo[start..]);
    }

    fn sample_pair(&self, index: usize) -> (i16, i16) {
        let i = (self.read + index) * 2;
        if i + 1 < self.stereo.len() {
            (self.stereo[i], self.stereo[i + 1])
        } else {
            (0, 0)
        }
    }

    fn fill<T: Copy>(&mut self, data: &mut [T], convert: impl Fn(i16) -> T) {
        if self.channels == 0 {
            return;
        }
        let frames = data.len() / self.channels;
        if frames == 0 {
            return;
        }
        let step = ENGINE_AUDIO_HZ as f32 / self.sample_rate as f32;
        let needed = if self.sample_rate == ENGINE_AUDIO_HZ {
            frames
        } else {
            (self.cursor + frames as f32 * step).ceil() as usize + 1
        };
        self.ensure_engine_frames(needed);
        for frame in 0..frames {
            let (l, r) = if self.sample_rate == ENGINE_AUDIO_HZ {
                let pair = self.sample_pair(frame);
                self.read += 1;
                pair
            } else {
                let idx = self.cursor.floor() as usize;
                let frac = self.cursor - idx as f32;
                let (l0, r0) = self.sample_pair(idx);
                let (l1, r1) = self.sample_pair(idx + 1);
                self.cursor += step;
                (
                    lerp_i16(l0, l1, frac),
                    lerp_i16(r0, r1, frac),
                )
            };
            let base = frame * self.channels;
            data[base] = convert(l);
            if self.channels > 1 {
                data[base + 1] = convert(r);
            }
            for ch in 2..self.channels {
                data[base + ch] = convert(0);
            }
        }
        if self.sample_rate != ENGINE_AUDIO_HZ {
            let consumed = self.cursor.floor() as usize;
            self.read += consumed;
            self.cursor -= consumed as f32;
        }
    }
}

fn lerp_i16(a: i16, b: i16, t: f32) -> i16 {
    let v = a as f32 + (b as f32 - a as f32) * t.clamp(0.0, 1.0);
    v.round().clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

pub struct GamepadPump {
    gilrs: Option<gilrs::Gilrs>,
    held: Arc<Mutex<Vec<i32>>>,
    axis_keys: [bool; 4],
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
                axis_keys: [false; 4],
            },
            Err(err) => {
                eprintln!("bbe-desktop: gamepad init skipped: {err}");
                Self {
                    gilrs: None,
                    held: Arc::new(Mutex::new(Vec::new())),
                    axis_keys: [false; 4],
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
                    apply_axis(axis, value, &mut self.axis_keys);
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

fn apply_axis(axis: gilrs::Axis, value: f32, axis_keys: &mut [bool; 4]) {
    let dead = 0.35;
    match axis {
        gilrs::Axis::LeftStickX => {
            set_axis_key(axis_keys, 0, 29, value < -dead);
            set_axis_key(axis_keys, 1, 32, value > dead);
        }
        gilrs::Axis::LeftStickY => {
            set_axis_key(axis_keys, 2, 51, value > dead);
            set_axis_key(axis_keys, 3, 47, value < -dead);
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

fn set_axis_key(axis_keys: &mut [bool; 4], slot: usize, code: i32, pressed: bool) {
    if axis_keys[slot] == pressed {
        return;
    }
    axis_keys[slot] = pressed;
    bbe_android::desktop_api::key(code, pressed, 0);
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
    pub fullscreen: bool,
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
            fullscreen: false,
        }
    }
}

pub fn parse_launch_options(default_title: &str) -> LaunchOptions {
    parse_launch_options_from(default_title, env::args().skip(1))
}

fn parse_launch_options_from<I, S>(default_title: &str, args: I) -> LaunchOptions
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut opts = LaunchOptions {
        title: default_title.to_string(),
        ..LaunchOptions::default()
    };
    let mut args = args.into_iter().map(|arg| arg.as_ref().to_string());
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
            "--fullscreen" => {
                opts.fullscreen = true;
            }
            "--help" | "-h" => {
                print_launch_help(default_title);
                std::process::exit(0);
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

fn print_launch_help(title: &str) {
    println!(
        "{title}\n\nUsage:\n  --width N --height N\n  --frames N\n  --project NAME\n  --play PATH\n  --playtest\n  --fullscreen\n\nF11 or Alt+Enter toggles borderless fullscreen."
    );
}

struct DesktopApp {
    opts: LaunchOptions,
    window: Option<Arc<Window>>,
    audio: Option<DesktopAudio>,
    gamepads: GamepadPump,
    start: Instant,
    frames: u64,
    cursor: [f32; 2],
    cursor_seen: bool,
    button_state: i32,
    modifiers: ModifiersState,
    attached: bool,
    fullscreen: bool,
    pointer_captured: bool,
    focused: bool,
    last_size: (u32, u32, u32),
    cursor_grabbed: bool,
}

impl DesktopApp {
    fn new(opts: LaunchOptions) -> Self {
        let fullscreen = opts.fullscreen;
        Self {
            opts,
            window: None,
            audio: None,
            gamepads: GamepadPump::new(),
            start: Instant::now(),
            frames: 0,
            cursor: [0.0, 0.0],
            cursor_seen: false,
            button_state: 0,
            modifiers: ModifiersState::empty(),
            attached: false,
            fullscreen,
            pointer_captured: false,
            focused: true,
            last_size: (0, 0, 0),
            cursor_grabbed: false,
        }
    }

    fn boot_engine(&self) {
        let paths = resolve_desktop_paths();
        bbe_android::desktop_api::boot(paths.storage_root, paths.config_dir, paths.crash_dir);
        if let Some(project) = &self.opts.project {
            let _ = bbe_android::desktop_api::open_project(project);
        }
        if let Some(pak) = &self.opts.play_pak {
            bbe_android::desktop_api::set_standalone_pak(pak.clone());
        }
    }
}

impl DesktopApp {
    fn set_pointer_capture(&mut self, capture: bool) {
        if self.pointer_captured == capture {
            return;
        }
        if let Some(window) = &self.window {
            if capture {
                let grabbed = window
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined))
                    .is_ok();
                if grabbed {
                    window.set_cursor_visible(false);
                    self.pointer_captured = true;
                }
            } else {
                let _ = window.set_cursor_grab(CursorGrabMode::None);
                window.set_cursor_visible(true);
                self.pointer_captured = false;
            }
        } else {
            self.pointer_captured = false;
        }
    }

    fn apply_window_size(&mut self, width: u32, height: u32, scale: Option<f32>) {
        if width == 0 || height == 0 {
            return;
        }
        let scale = scale.unwrap_or_else(|| {
            self.window
                .as_ref()
                .map(|window| window.scale_factor() as f32)
                .unwrap_or(1.0)
        });
        let key = (width, height, (scale * 1000.0).round() as u32);
        if key == self.last_size {
            return;
        }
        self.last_size = key;
        bbe_android::desktop_api::resize(width, height, scale);
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    fn apply_fullscreen(&mut self) {
        let Some(window) = self.window.clone() else {
            return;
        };
        window.set_fullscreen(if self.fullscreen {
            Some(winit::window::Fullscreen::Borderless(None))
        } else {
            None
        });
        if self.fullscreen {
            if let Some(monitor) = window.current_monitor().or_else(|| window.primary_monitor()) {
                let size = monitor.size();
                if size.width > 0 && size.height > 0 {
                    let _ = window.request_inner_size(size);
                }
            }
        } else {
            let _ = window.request_inner_size(LogicalSize::new(
                self.opts.width as f64,
                self.opts.height as f64,
            ));
        }
        let size = window.inner_size();
        self.apply_window_size(size.width, size.height, None);
    }

    fn toggle_fullscreen(&mut self) {
        self.fullscreen = !self.fullscreen;
        self.apply_fullscreen();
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
        let mut attrs = Window::default_attributes()
            .with_title(self.opts.title.clone())
            .with_visible(false)
            .with_resizable(true)
            .with_min_inner_size(LogicalSize::new(640.0, 360.0))
            .with_inner_size(LogicalSize::new(
                self.opts.width as f64,
                self.opts.height as f64,
            ));
        if self.fullscreen {
            attrs = attrs.with_fullscreen(Some(winit::window::Fullscreen::Borderless(None)));
        }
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
        self.last_size = (
            size.width.max(1),
            size.height.max(1),
            (scale * 1000.0).round() as u32,
        );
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
                self.apply_window_size(size.width, size.height, None);
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    self.apply_window_size(size.width, size.height, Some(scale_factor as f32));
                }
            }
            WindowEvent::CursorLeft { .. } => {
                bbe_android::desktop_api::cursor_left();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let next = [position.x as f32, position.y as f32];
                if self.cursor_seen && !self.cursor_grabbed {
                    let dx = next[0] - self.cursor[0];
                    let dy = next[1] - self.cursor[1];
                    if dx.abs() > 0.0 || dy.abs() > 0.0 {
                        bbe_android::desktop_api::mouse_relative(dx, dy, self.button_state);
                    }
                }
                self.cursor = next;
                self.cursor_seen = true;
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
                    let alt_enter = code == KeyCode::Enter && self.modifiers.alt_key();
                    if event.state == ElementState::Pressed
                        && !event.repeat
                        && (code == KeyCode::F11 || alt_enter)
                    {
                        self.toggle_fullscreen();
                        return;
                    }
                    if code == KeyCode::Escape
                        && event.state == ElementState::Pressed
                        && !event.repeat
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
            WindowEvent::Focused(is_focused) => {
                self.focused = is_focused;
                if !is_focused {
                    self.button_state = 0;
                    self.set_pointer_capture(false);
                    bbe_android::desktop_api::focus_lost();
                }
            }
            WindowEvent::RedrawRequested => {
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    if size.width == 0 || size.height == 0 {
                        return;
                    }
                    self.apply_window_size(size.width, size.height, None);
                }
                self.gamepads.poll();
                let nanos = self.start.elapsed().as_nanos() as i64;
                let status = bbe_android::desktop_api::render(nanos);
                if status < 0 {
                    eprintln!("bbe-desktop: render failed with status {status}");
                }
                let mut reveal = false;
                if let Some(window) = &self.window
                    && !window.is_visible().unwrap_or(true)
                {
                    window.set_visible(true);
                    reveal = true;
                }
                if reveal && self.fullscreen {
                    self.apply_fullscreen();
                }
                let want_grab = (status & bbe_android::desktop_api::FRAME_STATUS_WANTS_POINTER_CAPTURE) != 0
                    && self.opts.start_playtest;
                if want_grab != self.cursor_grabbed {
                    if let Some(window) = &self.window {
                        if want_grab {
                            let locked = window.set_cursor_grab(CursorGrabMode::Locked).is_ok()
                                || window.set_cursor_grab(CursorGrabMode::Confined).is_ok();
                            window.set_cursor_visible(!locked);
                            self.cursor_grabbed = locked;
                        } else {
                            let _ = window.set_cursor_grab(CursorGrabMode::None);
                            window.set_cursor_visible(true);
                            self.cursor_grabbed = false;
                        }
                    }
                }
                if (status & bbe_android::desktop_api::FRAME_STATUS_SHOULD_STOP_AUDIO) != 0 {
                    bbe_android::desktop_api::stop_audio();
                }
                let wants_capture = self.focused
                    && (status & bbe_android::desktop_api::FRAME_STATUS_WANTS_POINTER_CAPTURE) != 0;
                self.set_pointer_capture(wants_capture);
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

    fn device_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        _device_id: DeviceId,
        event: DeviceEvent,
    ) {
        if let DeviceEvent::MouseMotion { delta } = event
            && self.cursor_grabbed
        {
            let dx = delta.0 as f32;
            let dy = delta.1 as f32;
            if dx.abs() > 0.0 || dy.abs() > 0.0 {
                bbe_android::desktop_api::mouse_relative(dx, dy, self.button_state);
            }
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            let size = window.inner_size();
            if size.width > 0 && size.height > 0 && !window.is_minimized().unwrap_or(false) {
                window.request_redraw();
            }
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
    // Configure process-wide env vars before spawning EventLoop or worker threads.
    let paths = resolve_desktop_paths();
    apply_runtime_env(&paths);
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
        assert_eq!(android_key_from_winit(KeyCode::Slash), Some(76));
        assert_eq!(android_key_from_winit(KeyCode::Minus), Some(69));
    }

    #[test]
    fn parses_fullscreen_flag() {
        let opts = parse_launch_options_from(
            "Studio",
            ["--fullscreen", "--width", "1600", "--height", "900"],
        );
        assert!(opts.fullscreen);
        assert_eq!(opts.width, 1600);
        assert_eq!(opts.height, 900);
    }
}
