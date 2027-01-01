use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use bbe_core::EngineClock;
use bbe_input::{GamepadAxis, GamepadButton, KeyCode, MouseButton};

use crate::player::{PlayerError, StandalonePlayer};
use crate::playtest::{PlaytestTickOutput, TransformSnapshot};

/// Configuration for the standalone desktop player runner.
#[derive(Debug, Clone)]
pub struct DesktopRunnerConfig {
    pub target_fps: u32,
    pub audio_sample_rate: u32,
    pub max_frames: Option<u64>,
    pub realtime_pacing: bool,
}

impl Default for DesktopRunnerConfig {
    fn default() -> Self {
        Self {
            target_fps: 60,
            audio_sample_rate: 48_000,
            max_frames: None,
            realtime_pacing: true,
        }
    }
}

/// Platform-agnostic input and lifecycle events fed into `DesktopRunner`.
#[derive(Debug, Clone)]
pub enum DesktopEvent {
    Key { key: KeyCode, pressed: bool },
    MouseDelta { dx: f32, dy: f32 },
    MouseButton { button: MouseButton, pressed: bool },
    MouseScroll { dx: f32, dy: f32 },
    GamepadAxis { axis: GamepadAxis, value: f32 },
    GamepadButton { button: GamepadButton, pressed: bool },
    PointerLock(bool),
    FocusLost,
    SetPaused(bool),
    HotReloadMainScript(String),
    HotReloadNodeScript { node_id: u64, source: String },
    Quit,
}

/// Summary telemetry produced when a `DesktopRunner` session finishes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DesktopRunSummary {
    pub frames_executed: u64,
    pub elapsed_secs: f32,
    pub total_audio_samples: usize,
    pub total_script_errors: usize,
}

/// Optional host bridge for windowing (`winit`) and audio device (`cpal`) integration.
pub trait PlatformHost {
    fn poll_events(&mut self, out: &mut Vec<DesktopEvent>);
    fn on_frame_rendered(&mut self, _output: &PlaytestTickOutput) {}
    fn on_audio_pcm_i16(&mut self, _interleaved_stereo: &[i16]) {}
}

/// Standalone desktop runtime driving a `.bbpak` game with `EngineClock`, input routing, and audio mixing.
pub struct DesktopRunner {
    player: StandalonePlayer,
    clock: EngineClock,
    config: DesktopRunnerConfig,
    running: bool,
    pending_events: Vec<DesktopEvent>,
    frames_executed: u64,
    total_audio_samples: usize,
    total_script_errors: usize,
}

impl DesktopRunner {
    pub fn from_bbpak_file(
        path: impl AsRef<Path>,
        initial_snapshots: Vec<TransformSnapshot>,
        config: DesktopRunnerConfig,
    ) -> Result<Self, String> {
        let bytes = fs::read(path.as_ref())
            .map_err(|e| format!("failed to read '{}': {e}", path.as_ref().display()))?;
        Self::from_bbpak_bytes(&bytes, initial_snapshots, config).map_err(|e| e.to_string())
    }

    pub fn from_bbpak_bytes(
        bytes: &[u8],
        initial_snapshots: Vec<TransformSnapshot>,
        config: DesktopRunnerConfig,
    ) -> Result<Self, PlayerError> {
        let player =
            StandalonePlayer::from_bbpak(bytes, initial_snapshots, config.audio_sample_rate)?;
        Ok(Self {
            player,
            clock: EngineClock::new(),
            config,
            running: true,
            pending_events: Vec::new(),
            frames_executed: 0,
            total_audio_samples: 0,
            total_script_errors: 0,
        })
    }

    pub fn player(&self) -> &StandalonePlayer {
        &self.player
    }

    pub fn player_mut(&mut self) -> &mut StandalonePlayer {
        &mut self.player
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn push_event(&mut self, event: DesktopEvent) {
        self.pending_events.push(event);
    }

    fn apply_pending_events(&mut self) -> Result<(), String> {
        let events = std::mem::take(&mut self.pending_events);
        for ev in events {
            match ev {
                DesktopEvent::Key { key, pressed } => {
                    self.player.session_mut().set_key(key, pressed);
                }
                DesktopEvent::MouseDelta { dx, dy } => {
                    self.player.session_mut().set_mouse_delta(dx, dy);
                }
                DesktopEvent::MouseButton { button, pressed } => {
                    self.player
                        .session_mut()
                        .input_mut()
                        .mouse
                        .set_button(button, pressed);
                }
                DesktopEvent::MouseScroll { dx, dy } => {
                    self.player
                        .session_mut()
                        .input_mut()
                        .mouse
                        .push_scroll(dx, dy);
                }
                DesktopEvent::GamepadAxis { axis, value } => {
                    self.player
                        .session_mut()
                        .input_mut()
                        .gamepad
                        .set_axis(axis, value);
                }
                DesktopEvent::GamepadButton { button, pressed } => {
                    self.player
                        .session_mut()
                        .input_mut()
                        .gamepad
                        .set_button(button, pressed);
                }
                DesktopEvent::PointerLock(locked) => {
                    self.player.session_mut().set_pointer_locked(locked);
                }
                DesktopEvent::FocusLost => {
                    self.player.session_mut().input_mut().clear();
                }
                DesktopEvent::SetPaused(paused) => {
                    self.clock.set_paused(paused);
                    self.player.session_mut().set_paused(paused);
                }
                DesktopEvent::HotReloadMainScript(src) => {
                    self.player.session_mut().hot_reload_main_script(&src)?;
                }
                DesktopEvent::HotReloadNodeScript { node_id, source } => {
                    self.player
                        .session_mut()
                        .hot_reload_node_script(node_id, &source)?;
                }
                DesktopEvent::Quit => {
                    self.running = false;
                }
            }
        }
        Ok(())
    }

    /// Executes a single frame of input, simulation, and audio mixing.
    pub fn step_frame(&mut self, raw_dt: f32) -> Result<(PlaytestTickOutput, Vec<i16>), String> {
        self.apply_pending_events()?;
        let dt = self.clock.tick_with_dt(raw_dt);
        let output = self.player.step(dt)?;
        self.total_script_errors += output.script_errors.len();
        self.frames_executed += 1;

        let audio_frames = ((self.config.audio_sample_rate as f32) * dt.max(1.0 / 240.0))
            .round()
            .clamp(64.0, 4096.0) as usize;
        let pcm = self.player.render_audio_i16(audio_frames);
        self.total_audio_samples += pcm.len();

        if let Some(limit) = self.config.max_frames
            && self.frames_executed >= limit
        {
            self.running = false;
        }
        Ok((output, pcm))
    }

    /// Runs the standalone game loop driven by a `PlatformHost` until `Quit` or `max_frames`.
    pub fn run_with_host<H: PlatformHost>(
        &mut self,
        host: &mut H,
    ) -> Result<DesktopRunSummary, String> {
        let target_fps = self.config.target_fps.max(1);
        let target_dt = Duration::from_secs_f64(1.0 / f64::from(target_fps));
        let mut last = Instant::now();

        while self.running {
            host.poll_events(&mut self.pending_events);
            let now = Instant::now();
            let raw_dt = if self.config.realtime_pacing {
                now.saturating_duration_since(last).as_secs_f32()
            } else {
                target_dt.as_secs_f32()
            };
            last = now;

            let (output, pcm) = self.step_frame(if raw_dt > 0.0 {
                raw_dt
            } else {
                target_dt.as_secs_f32()
            })?;
            host.on_frame_rendered(&output);
            host.on_audio_pcm_i16(&pcm);

            if self.config.realtime_pacing && self.running {
                let spent = Instant::now().saturating_duration_since(now);
                if spent < target_dt {
                    std::thread::sleep(target_dt - spent);
                }
            }
        }

        Ok(DesktopRunSummary {
            frames_executed: self.frames_executed,
            elapsed_secs: self.player.session().elapsed_secs(),
            total_audio_samples: self.total_audio_samples,
            total_script_errors: self.total_script_errors,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{ExportConfig, export_project_bbpak};

    struct HeadlessTestHost {
        rendered: usize,
        audio_chunks: usize,
    }

    impl PlatformHost for HeadlessTestHost {
        fn poll_events(&mut self, out: &mut Vec<DesktopEvent>) {
            if self.rendered == 0 {
                out.push(DesktopEvent::Key {
                    key: KeyCode::W,
                    pressed: true,
                });
            }
            if self.rendered == 4 {
                out.push(DesktopEvent::Quit);
            }
        }

        fn on_frame_rendered(&mut self, _output: &PlaytestTickOutput) {
            self.rendered += 1;
        }

        fn on_audio_pcm_i16(&mut self, pcm: &[i16]) {
            if !pcm.is_empty() {
                self.audio_chunks += 1;
            }
        }
    }

    #[test]
    fn desktop_runner_executes_bbpak_with_host_events_and_audio() {
        let cfg = ExportConfig {
            app_name: "Hotel Zero Desktop".to_owned(),
            package_id: "com.goydevv.hotelzero".to_owned(),
            version_name: "0.1.0".to_owned(),
            target_abis: vec!["x86_64".to_owned()],
        };
        let (pak, _) = export_project_bbpak(&cfg, "{}", "fn on_update(dt: float) {}").expect("pak");
        let mut runner = DesktopRunner::from_bbpak_bytes(
            &pak,
            Vec::new(),
            DesktopRunnerConfig {
                target_fps: 60,
                audio_sample_rate: 48_000,
                max_frames: Some(10),
                realtime_pacing: false,
            },
        )
        .expect("runner");
        let mut host = HeadlessTestHost {
            rendered: 0,
            audio_chunks: 0,
        };
        let summary = runner.run_with_host(&mut host).expect("run");
        assert_eq!(summary.frames_executed, 5);
        assert_eq!(host.rendered, 5);
        assert_eq!(host.audio_chunks, 5);
        assert_eq!(summary.total_script_errors, 0);
        assert!(summary.total_audio_samples > 0);
    }
}
