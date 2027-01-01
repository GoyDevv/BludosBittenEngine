use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};

use bbe_engine::{MobileQualityPreset, load_atomic_json, save_atomic_json};
use jni::EnvUnowned;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};

static ACTIVE_QUALITY_PRESET: AtomicU8 = AtomicU8::new(2); // Native full-res default (no silent downgrade)

pub fn set_quality_preset(preset_id: u8) -> String {
    let preset = MobileQualityPreset::from_u8(preset_id);
    ACTIVE_QUALITY_PRESET.store(preset_id.min(3), Ordering::Relaxed);
    let s = preset.settings();
    format!(
        "{{\"render_scale\":{:.2},\"target_fps\":{},\"shadow_distance\":{:.1},\"max_dynamic_lights\":{},\"texture_lod_bias\":{:.2}}}",
        s.render_scale, s.target_fps, s.shadow_distance, s.max_dynamic_lights, s.texture_lod_bias
    )
}

pub fn active_quality_preset() -> MobileQualityPreset {
    MobileQualityPreset::from_u8(ACTIVE_QUALITY_PRESET.load(Ordering::Relaxed))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineSetQualityPreset<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    preset_id: jint,
) -> jstring {
    crate::crash_guard::run_guarded(
        "BbeNativeBridge.engineSetQualityPreset",
        std::ptr::null_mut(),
        || {
            let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jstring> {
                let json = set_quality_preset(preset_id.clamp(0, 3) as u8);
                let jstr = env.new_string(json)?;
                Ok(jstr.into_raw())
            });
            outcome.resolve::<jni::errors::LogErrorAndDefault>()
        },
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineSaveProfileJson<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
    payload_json: JString<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("BbeNativeBridge.engineSaveProfileJson", false, || {
        let outcome = unowned_env.with_env(|_env| -> jni::errors::Result<jboolean> {
            let p = path.to_string();
            let payload = payload_json.to_string();
            Ok(save_atomic_json(Path::new(&p), &payload).is_ok())
        });
        outcome.resolve::<jni::errors::LogErrorAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_engineLoadProfileJson<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) -> jstring {
    crate::crash_guard::run_guarded(
        "BbeNativeBridge.engineLoadProfileJson",
        std::ptr::null_mut(),
        || {
            let outcome = unowned_env.with_env(|env| -> jni::errors::Result<jstring> {
                let p = path.to_string();
                let payload = load_atomic_json(Path::new(&p)).unwrap_or_default();
                let jstr = env.new_string(payload)?;
                Ok(jstr.into_raw())
            });
            outcome.resolve::<jni::errors::LogErrorAndDefault>()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_bridge_sets_mobile_quality_preset_and_persists_profile() {
        let json = set_quality_preset(0);
        assert!(json.contains("\"render_scale\":0.70"));
        assert_eq!(active_quality_preset(), MobileQualityPreset::LowEndMobile);

        let path = std::env::temp_dir().join("bbe_android_engine_bridge_test.json");
        let _ = std::fs::remove_file(&path);
        assert!(save_atomic_json(&path, r#"{"audio_vol":0.9}"#).is_ok());
        assert_eq!(load_atomic_json(&path).unwrap(), r#"{"audio_vol":0.9}"#);
        let _ = std::fs::remove_file(&path);
    }
}
