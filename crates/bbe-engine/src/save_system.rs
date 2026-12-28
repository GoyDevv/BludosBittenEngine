use bbe_core::write_atomic_bytes;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const SAVE_SCHEMA_VERSION: u32 = 1;

#[derive(Copy, Clone, Eq, PartialEq, Debug, Serialize, Deserialize)]
pub enum MobileQualityPreset {
    LowEndMobile,
    BalancedMobile,
    HighEndMobile,
    DesktopUltra,
}

impl MobileQualityPreset {
    pub fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::LowEndMobile,
            1 => Self::BalancedMobile,
            2 => Self::HighEndMobile,
            _ => Self::DesktopUltra,
        }
    }

    pub fn settings(self) -> QualitySettings {
        match self {
            Self::LowEndMobile => QualitySettings {
                preset: self,
                render_scale: 0.70,
                target_fps: 30,
                shadow_distance: 16.0,
                max_dynamic_lights: 4,
                texture_lod_bias: 1.0,
            },
            Self::BalancedMobile => QualitySettings {
                preset: self,
                render_scale: 0.85,
                target_fps: 60,
                shadow_distance: 28.0,
                max_dynamic_lights: 8,
                texture_lod_bias: 0.5,
            },
            Self::HighEndMobile => QualitySettings {
                preset: self,
                render_scale: 1.0,
                target_fps: 60,
                shadow_distance: 45.0,
                max_dynamic_lights: 16,
                texture_lod_bias: 0.0,
            },
            Self::DesktopUltra => QualitySettings {
                preset: self,
                render_scale: 1.0,
                target_fps: 120,
                shadow_distance: 80.0,
                max_dynamic_lights: 32,
                texture_lod_bias: 0.0,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct QualitySettings {
    pub preset: MobileQualityPreset,
    pub render_scale: f32,
    pub target_fps: u16,
    pub shadow_distance: f32,
    pub max_dynamic_lights: u8,
    pub texture_lod_bias: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveEnvelope {
    pub schema_version: u32,
    pub checksum_fnv1a: u64,
    pub payload_json: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SaveError {
    Io(String),
    Serialization(String),
    ChecksumMismatch { expected: u64, actual: u64 },
    UnsupportedSchema(u32),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "save IO error: {e}"),
            Self::Serialization(e) => write!(f, "save serialization error: {e}"),
            Self::ChecksumMismatch { expected, actual } => {
                write!(f, "save checksum mismatch (expected {expected:#x}, got {actual:#x})")
            }
            Self::UnsupportedSchema(v) => write!(f, "unsupported save schema version {v}"),
        }
    }
}

impl std::error::Error for SaveError {}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Writes any JSON payload atomically with a schema version and FNV-1a integrity checksum,
/// keeping a `.bak` copy of the prior valid save before replacing.
pub fn save_atomic_json(path: &Path, payload_json: &str) -> Result<(), SaveError> {
    if path.exists() {
        let bak_path = path.with_extension("json.bak");
        let _ = std::fs::copy(path, bak_path);
    }
    let envelope = SaveEnvelope {
        schema_version: SAVE_SCHEMA_VERSION,
        checksum_fnv1a: fnv1a_64(payload_json.as_bytes()),
        payload_json: payload_json.to_string(),
    };
    let bytes =
        serde_json::to_vec_pretty(&envelope).map_err(|e| SaveError::Serialization(e.to_string()))?;
    write_atomic_bytes(path, &bytes).map_err(|e| SaveError::Io(e.to_string()))
}

/// Loads and verifies a versioned atomic JSON save, automatically falling back to `.json.bak`
/// if the primary file was corrupted.
pub fn load_atomic_json(path: &Path) -> Result<String, SaveError> {
    match load_single(path) {
        Ok(json) => Ok(json),
        Err(primary_err) => {
            let bak = path.with_extension("json.bak");
            if bak.exists() {
                load_single(&bak)
            } else {
                Err(primary_err)
            }
        }
    }
}

fn load_single(path: &Path) -> Result<String, SaveError> {
    let bytes = std::fs::read(path).map_err(|e| SaveError::Io(e.to_string()))?;
    let envelope: SaveEnvelope =
        serde_json::from_slice(&bytes).map_err(|e| SaveError::Serialization(e.to_string()))?;
    if envelope.schema_version > SAVE_SCHEMA_VERSION {
        return Err(SaveError::UnsupportedSchema(envelope.schema_version));
    }
    let actual = fnv1a_64(envelope.payload_json.as_bytes());
    if actual != envelope.checksum_fnv1a {
        return Err(SaveError::ChecksumMismatch {
            expected: envelope.checksum_fnv1a,
            actual,
        });
    }
    Ok(envelope.payload_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_save_verifies_checksum_and_recovers_from_corrupt_primary_via_backup() {
        let dir = std::env::temp_dir().join("bbe_save_test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("profile.json");
        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(file.with_extension("json.bak"));

        save_atomic_json(&file, r#"{"level":1,"sensitivity":0.8}"#).unwrap();
        assert_eq!(
            load_atomic_json(&file).unwrap(),
            r#"{"level":1,"sensitivity":0.8}"#
        );

        // Save v2 so v1 is archived to .json.bak, then corrupt primary.
        save_atomic_json(&file, r#"{"level":2,"sensitivity":0.9}"#).unwrap();
        std::fs::write(&file, b"{corrupted json").unwrap();

        // Loader automatically falls back to verified backup.
        let recovered = load_atomic_json(&file).unwrap();
        assert_eq!(recovered, r#"{"level":1,"sensitivity":0.8}"#);

        let _ = std::fs::remove_file(&file);
        let _ = std::fs::remove_file(file.with_extension("json.bak"));
    }

    #[test]
    fn mobile_quality_presets_scale_render_scale_and_lights() {
        let low = MobileQualityPreset::LowEndMobile.settings();
        let high = MobileQualityPreset::HighEndMobile.settings();
        assert!(low.render_scale < high.render_scale);
        assert!(low.max_dynamic_lights < high.max_dynamic_lights);
    }
}
