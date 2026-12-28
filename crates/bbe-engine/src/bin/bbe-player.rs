use std::env;
use std::process;

use bbe_engine::desktop::{DesktopEvent, DesktopRunner, DesktopRunnerConfig, PlatformHost};
use bbe_engine::playtest::PlaytestTickOutput;

struct CliHost;

impl PlatformHost for CliHost {
    fn poll_events(&mut self, _out: &mut Vec<DesktopEvent>) {}

    fn on_frame_rendered(&mut self, output: &PlaytestTickOutput) {
        for err in &output.script_errors {
            eprintln!("[bbe-player][script-error] {err}");
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: bbe-player <path/to/game.bbpak> [--frames N] [--fps 60] [--fast]");
        process::exit(2);
    }

    let pak_path = &args[1];
    let mut max_frames: Option<u64> = None;
    let mut target_fps: u32 = 60;
    let mut realtime_pacing = true;

    let mut i = 2;
    while i < args.len() {
        match args[i].as_str() {
            "--frames" if i + 1 < args.len() => {
                max_frames = args[i + 1].parse::<u64>().ok();
                i += 2;
            }
            "--fps" if i + 1 < args.len() => {
                if let Ok(fps) = args[i + 1].parse::<u32>() {
                    target_fps = fps.max(1);
                }
                i += 2;
            }
            "--fast" => {
                realtime_pacing = false;
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }

    let config = DesktopRunnerConfig {
        target_fps,
        audio_sample_rate: 48_000,
        max_frames,
        realtime_pacing,
    };

    let mut runner = match DesktopRunner::from_bbpak_file(pak_path, Vec::new(), config) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("[bbe-player] Failed to boot '{pak_path}': {err}");
            process::exit(1);
        }
    };

    let manifest = runner.player().manifest();
    println!(
        "[bbe-player] Booted '{}' ({} v{})",
        manifest.app_name, manifest.package_id, manifest.version_name
    );

    let mut host = CliHost;
    match runner.run_with_host(&mut host) {
        Ok(summary) => {
            println!(
                "[bbe-player] Finished {} frames ({:.2}s simulated, {} PCM samples, {} script errors)",
                summary.frames_executed,
                summary.elapsed_secs,
                summary.total_audio_samples,
                summary.total_script_errors
            );
        }
        Err(err) => {
            eprintln!("[bbe-player] Runtime error: {err}");
            process::exit(1);
        }
    }
}
