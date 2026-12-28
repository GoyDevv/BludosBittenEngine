use std::sync::{Mutex, OnceLock};

use bbe_audio::{AudioBus, AudioEngine, AudioListener, ReverbPreset, SpatialParams};
use bbe_core::Vec3;
use jni::EnvUnowned;
use jni::objects::{JByteArray, JClass, JShortArray};
use jni::sys::{jboolean, jfloat, jint, jlong};

static GLOBAL_AUDIO: OnceLock<Mutex<AudioEngine>> = OnceLock::new();

pub(crate) fn with_global_audio<R>(f: impl FnOnce(&mut AudioEngine) -> R) -> Option<R> {
    let mut guard = audio_engine().lock().ok()?;
    Some(f(&mut guard))
}

fn audio_engine() -> &'static Mutex<AudioEngine> {
    GLOBAL_AUDIO.get_or_init(|| Mutex::new(AudioEngine::new(48_000, 128)))
}

fn bus_from_i32(bus: i32) -> AudioBus {
    match bus {
        0 => AudioBus::Sfx,
        1 => AudioBus::Music,
        2 => AudioBus::Voice,
        3 => AudioBus::Ambient,
        _ => AudioBus::Sfx,
    }
}

fn reverb_from_i32(preset: i32) -> ReverbPreset {
    match preset {
        1 => ReverbPreset::SmallRoom,
        2 => ReverbPreset::Hall,
        3 => ReverbPreset::Cave,
        _ => ReverbPreset::Off,
    }
}

/// Initializes or resets the global native `AudioEngine` to `sample_rate` Hz.
pub fn init_native_audio(sample_rate: u32) -> bool {
    let clamped = sample_rate.clamp(8_000, 96_000);
    if let Ok(mut guard) = audio_engine().lock() {
        *guard = AudioEngine::new(clamped, 128);
        true
    } else {
        false
    }
}

/// Decodes and registers a WAV or OGG clip into the native `AudioEngine`.
pub fn load_native_clip(clip_id: u32, bytes: &[u8], is_ogg: bool) -> bool {
    let Ok(mut guard) = audio_engine().lock() else {
        return false;
    };
    let res = if is_ogg {
        guard.load_ogg_clip(clip_id, bytes)
    } else {
        guard.load_wav_clip(clip_id, bytes)
    };
    res.is_ok()
}

/// Triggers playback of a registered clip on the native `AudioEngine`.
#[allow(clippy::too_many_arguments)]
pub fn play_native_clip(
    clip_id: u32,
    gain: f32,
    pitch: f32,
    looping: bool,
    bus: i32,
    is_spatial: bool,
    x: f32,
    y: f32,
    z: f32,
) -> u64 {
    let Ok(mut guard) = audio_engine().lock() else {
        return 0;
    };
    let spatial = if is_spatial {
        Some(SpatialParams::new(Vec3::new(x, y, z)))
    } else {
        None
    };
    match guard.play_clip(clip_id, gain, pitch, looping, bus_from_i32(bus), spatial) {
        Ok(Some(voice_id)) => voice_id.0,
        _ => 0,
    }
}

/// Updates the 3D audio listener pose on the native `AudioEngine`.
pub fn set_native_listener(px: f32, py: f32, pz: f32, fx: f32, fy: f32, fz: f32) {
    if let Ok(mut guard) = audio_engine().lock() {
        let forward = Vec3::new(fx, fy, fz)
            .try_normalize()
            .unwrap_or(Vec3::NEG_Z);
        let _ = guard.set_listener(AudioListener {
            position: Vec3::new(px, py, pz),
            forward,
            up: Vec3::Y,
            velocity: Vec3::ZERO,
        });
    }
}

/// Selects a reverb preset (`0=Off, 1=SmallRoom, 2=Hall, 3=Cave`).
pub fn set_native_reverb_preset(preset: i32) {
    if let Ok(mut guard) = audio_engine().lock() {
        let _ = guard.set_reverb_preset(reverb_from_i32(preset));
    }
}

/// Stops all active voices in the native `AudioEngine`.
pub fn stop_all_native_audio() {
    if let Ok(mut guard) = audio_engine().lock() {
        let _ = guard.stop_all();
    }
}

/// Mixes interleaved stereo 16-bit PCM samples directly into `output`.
pub fn render_native_pcm_i16(output: &mut [i16]) -> usize {
    let Ok(mut guard) = audio_engine().lock() else {
        output.fill(0);
        return output.len();
    };
    guard.render_pcm_i16(output);
    output.len()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioInit<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    sample_rate: jint,
) -> jboolean {
    crate::crash_guard::run_guarded("audioInit", false, || {
        init_native_audio(sample_rate.max(8_000) as u32)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioLoadClip<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    clip_id: jint,
    bytes: JByteArray<'local>,
    is_ogg: jboolean,
) -> jboolean {
    crate::crash_guard::run_guarded("audioLoadClip", false, || {
        unowned_env
            .with_env(|env| -> jni::errors::Result<jboolean> {
                let data = env.convert_byte_array(&bytes)?;
                Ok(load_native_clip(clip_id.max(0) as u32, &data, is_ogg))
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioPlayClip<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    clip_id: jint,
    gain: jfloat,
    pitch: jfloat,
    looping: jboolean,
    bus: jint,
    is_spatial: jboolean,
    x: jfloat,
    y: jfloat,
    z: jfloat,
) -> jlong {
    crate::crash_guard::run_guarded("audioPlayClip", 0i64, || {
        play_native_clip(
            clip_id.max(0) as u32,
            gain,
            pitch,
            looping,
            bus,
            is_spatial,
            x,
            y,
            z,
        ) as jlong
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioSetListener<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    px: jfloat,
    py: jfloat,
    pz: jfloat,
    fx: jfloat,
    fy: jfloat,
    fz: jfloat,
) {
    crate::crash_guard::run_guarded("audioSetListener", (), || {
        set_native_listener(px, py, pz, fx, fy, fz);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioSetReverbPreset<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    preset: jint,
) {
    crate::crash_guard::run_guarded("audioSetReverbPreset", (), || {
        set_native_reverb_preset(preset);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioStopAll<'local>(
    _unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("audioStopAll", (), || {
        stop_all_native_audio();
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_audioRenderPcm16<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    out_buffer: JShortArray<'local>,
) -> jint {
    crate::crash_guard::run_guarded("audioRenderPcm16", 0i32, || {
        unowned_env
            .with_env(|env| -> jni::errors::Result<jint> {
                let len = out_buffer.len(env)?;
                if len == 0 {
                    return Ok(0);
                }
                let mut pcm = vec![0i16; len];
                let written = render_native_pcm_i16(&mut pcm);
                out_buffer.set_region(env, 0, &pcm[..written])?;
                Ok(written as jint)
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wav_pcm16(sample_rate: u32, frames: usize) -> Vec<u8> {
        let data_bytes = (frames * 2) as u32;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        buf.extend_from_slice(b"WAVE");
        buf.extend_from_slice(b"fmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..frames {
            let s = if (i / 12) % 2 == 0 { 14_000i16 } else { -14_000i16 };
            buf.extend_from_slice(&s.to_le_bytes());
        }
        buf
    }

    #[test]
    fn native_audio_bridge_loads_plays_and_renders_stereo_pcm16() {
        assert!(init_native_audio(48_000));
        let wav = make_wav_pcm16(48_000, 512);
        assert!(load_native_clip(1, &wav, false));
        set_native_listener(0.0, 0.0, 0.0, 0.0, 0.0, -1.0);
        set_native_reverb_preset(1);
        let voice = play_native_clip(1, 0.9, 1.0, false, 1, true, 1.5, 0.0, -2.0);
        assert!(voice > 0);
        let mut out = vec![0i16; 512];
        let written = render_native_pcm_i16(&mut out);
        assert_eq!(written, 512);
        assert!(out.iter().any(|&s| s.abs() > 50));
        stop_all_native_audio();
    }
}
