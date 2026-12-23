use bbe_audio::aaudio::AudioRuntime;
use std::sync::{Mutex, OnceLock};

fn audio_state() -> &'static Mutex<Option<AudioRuntime>> {
    static STATE: OnceLock<Mutex<Option<AudioRuntime>>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(None))
}

fn lock_audio() -> std::sync::MutexGuard<'static, Option<AudioRuntime>> {
    audio_state().lock().unwrap_or_else(|e| {
        crate::crash_guard::push_log("WARN", "recovered poisoned audio_bridge mutex");
        e.into_inner()
    })
}

pub fn audio_init(sample_rate: u32) -> bool {
    let mut guard = lock_audio();
    if let Some(ref mut rt) = *guard {
        rt.poll_device_recovery();
        return rt.is_hardware_active() || cfg!(not(target_os = "android"));
    }
    let rt = AudioRuntime::new_system(sample_rate);
    if let Some(err) = rt.last_error() {
        crate::crash_guard::push_log(
            "WARN",
            &format!("bbe-audio hardware stream init fallback ({}): {err}", rt.backend_kind().as_str()),
        );
    }
    let active = rt.is_hardware_active();
    *guard = Some(rt);
    active || cfg!(not(target_os = "android"))
}

pub fn audio_load_clip_bytes(sound_id: u32, bytes: &[u8]) -> Result<(), String> {
    let mut guard = lock_audio();
    let rt = guard.get_or_insert_with(|| AudioRuntime::new_system(0));
    rt.load_auto_clip(sound_id, bytes).map_err(|e| e.to_string())
}

pub fn audio_play_cue(sound_id: u32, volume: f32, pitch: f32, looping: bool) -> bool {
    if !volume.is_finite() || volume <= 0.001 {
        return false;
    }
    let mut guard = lock_audio();
    let rt = guard.get_or_insert_with(|| AudioRuntime::new_system(0));
    rt.play_cue(sound_id, volume, pitch, looping).is_ok()
}

pub fn audio_stop_all() {
    let mut guard = lock_audio();
    if let Some(ref mut rt) = *guard {
        rt.stop_all();
    }
}

pub fn audio_pause() {
    let mut guard = lock_audio();
    if let Some(ref mut rt) = *guard {
        rt.pause();
    }
}

pub fn audio_resume() {
    let mut guard = lock_audio();
    if let Some(ref mut rt) = *guard {
        rt.resume();
    }
}

pub fn audio_set_master_volume(volume: f32) {
    let mut guard = lock_audio();
    if let Some(ref mut rt) = *guard {
        rt.set_master_gain(volume);
    }
}

pub fn audio_is_native_active() -> bool {
    let guard = lock_audio();
    match *guard {
        Some(ref rt) => rt.is_hardware_active() || cfg!(not(target_os = "android")),
        None => false,
    }
}

pub fn audio_shutdown() {
    let mut guard = lock_audio();
    if let Some(mut rt) = guard.take() {
        rt.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_bridge_lifecycle_play_pause_resume_duck_and_shutdown() {
        audio_shutdown();
        assert!(!audio_is_native_active());

        assert!(audio_init(48_000));
        assert!(audio_is_native_active());
        assert!(audio_load_clip_bytes(10, b"invalid").is_err());

        assert!(audio_play_cue(1, 0.8, 1.0, false));
        assert!(!audio_play_cue(1, 0.0, 1.0, false));
        assert!(!audio_play_cue(1, f32::NAN, 1.0, false));

        {
            let mut guard = lock_audio();
            let rt = guard.as_mut().expect("runtime initialized");
            let mut buf = vec![0.0f32; 128];
            assert!(rt.pull_interleaved_f32(&mut buf));
            let peak = buf.iter().map(|s| s.abs()).fold(0.0f32, f32::max);
            assert!(peak > 0.01, "expected mixed audio signal, got peak {peak}");
        }

        audio_pause();
        {
            let mut guard = lock_audio();
            let rt = guard.as_mut().expect("runtime initialized");
            let mut buf = vec![0.0f32; 64];
            assert!(rt.pull_interleaved_f32(&mut buf));
            assert!(buf.iter().all(|&s| s == 0.0));
        }

        audio_set_master_volume(0.25);
        audio_resume();
        audio_stop_all();
        assert!(audio_init(48_000));
        assert!(audio_is_native_active());
        audio_shutdown();
        assert!(!audio_is_native_active());
    }
}
