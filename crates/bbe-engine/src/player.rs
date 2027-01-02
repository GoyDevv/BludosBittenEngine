use std::collections::HashMap;
use std::fmt;

use bbe_assets::{AssetKind, BbpakArchive, BbpakError};
use bbe_audio::{AudioBus, AudioEngine};
use bbe_bb::HostCommand;

use crate::playtest::{PlaytestSession, PlaytestTickOutput, TransformSnapshot};

const MANIFEST_ASSET_PATH: &str = "manifest.json";
const SCENE_ASSET_PATH: &str = "scenes/main.bbscene";
const SCRIPT_ASSET_PATH: &str = "scripts/main.bb";

/// Parsed metadata extracted from `manifest.json` inside a `.bbpak` archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerManifest {
    pub app_name: String,
    pub package_id: String,
    pub version_name: String,
    pub raw_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerError {
    Archive(BbpakError),
    MissingAsset(&'static str),
    InvalidUtf8(&'static str),
    SessionInit(String),
}

impl fmt::Display for PlayerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Archive(err) => write!(f, "failed to load .bbpak archive: {err}"),
            Self::MissingAsset(path) => write!(f, ".bbpak archive missing required asset '{path}'"),
            Self::InvalidUtf8(path) => write!(f, ".bbpak asset '{path}' is not valid UTF-8"),
            Self::SessionInit(msg) => write!(f, "failed to initialize standalone session: {msg}"),
        }
    }
}

impl std::error::Error for PlayerError {}

/// Editor-free standalone game player runtime that boots directly from a `.bbpak` archive.
pub struct StandalonePlayer {
    manifest: PlayerManifest,
    scene_json: String,
    session: PlaytestSession,
    audio: AudioEngine,
    /// Maps 1-based numeric sound IDs (used by `.bb` `play_sound(id)`) to loaded `ClipId`s.
    sound_id_to_clip: HashMap<u64, u32>,
    /// Maps archive asset paths to their loaded `ClipId`s.
    path_to_clip: HashMap<String, u32>,
    /// Count of extra non-audio assets discovered in the archive.
    extra_asset_paths: Vec<String>,
}

impl StandalonePlayer {
    /// Boots a standalone player runtime directly from packed `.bbpak` bytes.
    pub fn from_bbpak(
        bytes: &[u8],
        initial_snapshots: Vec<TransformSnapshot>,
        audio_sample_rate: u32,
    ) -> Result<Self, PlayerError> {
        let archive = BbpakArchive::from_bytes(bytes).map_err(PlayerError::Archive)?;

        let manifest_entry = archive
            .get_asset(MANIFEST_ASSET_PATH)
            .ok_or(PlayerError::MissingAsset(MANIFEST_ASSET_PATH))?;
        let manifest_json = std::str::from_utf8(manifest_entry.data)
            .map_err(|_| PlayerError::InvalidUtf8(MANIFEST_ASSET_PATH))?
            .to_owned();

        let scene_entry = archive
            .get_asset(SCENE_ASSET_PATH)
            .ok_or(PlayerError::MissingAsset(SCENE_ASSET_PATH))?;
        let scene_json = std::str::from_utf8(scene_entry.data)
            .map_err(|_| PlayerError::InvalidUtf8(SCENE_ASSET_PATH))?
            .to_owned();

        let script_entry = archive
            .get_asset(SCRIPT_ASSET_PATH)
            .ok_or(PlayerError::MissingAsset(SCRIPT_ASSET_PATH))?;
        let script_source = std::str::from_utf8(script_entry.data)
            .map_err(|_| PlayerError::InvalidUtf8(SCRIPT_ASSET_PATH))?;

        let manifest = PlayerManifest {
            app_name: extract_json_string_field(&manifest_json, "app_name").unwrap_or_default(),
            package_id: extract_json_string_field(&manifest_json, "package_id").unwrap_or_default(),
            version_name: extract_json_string_field(&manifest_json, "version_name")
                .unwrap_or_default(),
            raw_json: manifest_json,
        };

        let mut audio = AudioEngine::new(audio_sample_rate.max(8_000), 64);
        let mut sound_id_to_clip = HashMap::new();
        let mut path_to_clip = HashMap::new();
        let mut extra_asset_paths = Vec::new();
        let mut next_sound_id = 1u32;

        for entry in archive.entries() {
            if entry.name == MANIFEST_ASSET_PATH
                || entry.name == SCENE_ASSET_PATH
                || entry.name == SCRIPT_ASSET_PATH
            {
                continue;
            }
            if entry.kind == AssetKind::Audio {
                let lower = entry.name.to_ascii_lowercase();
                let clip_res = if lower.ends_with(".wav") {
                    audio.load_wav_clip(next_sound_id, entry.data)
                } else if lower.ends_with(".ogg") {
                    audio.load_ogg_clip(next_sound_id, entry.data)
                } else {
                    continue;
                };
                if clip_res.is_ok() {
                    sound_id_to_clip.insert(u64::from(next_sound_id), next_sound_id);
                    path_to_clip.insert(entry.name.to_owned(), next_sound_id);
                    next_sound_id += 1;
                }
            } else {
                extra_asset_paths.push(entry.name.to_owned());
            }
        }

        let mut session = PlaytestSession::start(script_source, initial_snapshots)
            .map_err(PlayerError::SessionInit)?;
        let project = if manifest.app_name.is_empty() {
            "game"
        } else {
            manifest.app_name.as_str()
        };
        session.use_default_user_data_dir(project);

        Ok(Self {
            manifest,
            scene_json,
            session,
            audio,
            sound_id_to_clip,
            path_to_clip,
            extra_asset_paths,
        })
    }

    pub fn manifest(&self) -> &PlayerManifest {
        &self.manifest
    }

    pub fn scene_json(&self) -> &str {
        &self.scene_json
    }

    pub fn session(&self) -> &PlaytestSession {
        &self.session
    }

    pub fn session_mut(&mut self) -> &mut PlaytestSession {
        &mut self.session
    }

    pub fn audio(&self) -> &AudioEngine {
        &self.audio
    }

    pub fn audio_mut(&mut self) -> &mut AudioEngine {
        &mut self.audio
    }

    pub fn clip_for_path(&self, path: &str) -> Option<u32> {
        self.path_to_clip.get(path).copied()
    }

    pub fn extra_asset_paths(&self) -> &[String] {
        &self.extra_asset_paths
    }

    /// Advances the standalone game simulation by `dt` seconds and routes audio host commands.
    pub fn step(&mut self, dt: f32) -> Result<PlaytestTickOutput, String> {
        let output = self.session.step(dt)?;
        for cmd in &output.host_commands {
            if let HostCommand::PlaySound { id } = cmd {
                if let Some(&clip_id) = self.sound_id_to_clip.get(id) {
                    let _ = self.audio.play_clip(clip_id, 1.0, 1.0, false, AudioBus::Sfx, None);
                }
            }
        }
        Ok(output)
    }

    /// Renders stereo 16-bit PCM audio frames ready for Android `AudioTrack`/AAudio or desktop audio.
    pub fn render_audio_i16(&mut self, frames: usize) -> Vec<i16> {
        let mut out = vec![0i16; frames * 2];
        self.audio.render_pcm_i16(&mut out);
        out
    }
}

fn extract_json_string_field(json: &str, key: &str) -> Option<String> {
    let needle = format!("\"{key}\"");
    let idx = json.find(&needle)?;
    let rest = &json[idx + needle.len()..];
    let colon = rest.find(':')?;
    let after_colon = rest[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let mut out = String::new();
    let mut escaped = false;
    for ch in after_colon[1..].chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return Some(out);
        } else {
            out.push(ch);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{ExportConfig, ExtraPakAsset, export_project_bbpak_with_assets};
    use crate::playtest::NodeScriptAttachment;
    use bbe_input::KeyCode;

    fn make_test_wav_pcm16(sample_rate: u32, frames: usize) -> Vec<u8> {
        let data_bytes = (frames * 2) as u32;
        let riff_size = 36 + data_bytes;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&riff_size.to_le_bytes());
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
            let s = if (i / 16) % 2 == 0 { 16_000i16 } else { -16_000i16 };
            buf.extend_from_slice(&s.to_le_bytes());
        }
        buf
    }

    #[test]
    fn standalone_player_boots_exported_bbpak_and_plays_bundled_audio() {
        let cfg = ExportConfig {
            app_name: "Hotel Zero".to_owned(),
            package_id: "com.goydevv.hotelzero".to_owned(),
            version_name: "0.1.0".to_owned(),
            target_abis: vec!["arm64-v8a".to_owned()],
        };
        let scene_json = r#"{"scene":"hotel_floor_1"}"#;
        let script = r#"
fn on_update(dt: float) {
    play_sound(1);
}
"#;
        let wav = make_test_wav_pcm16(48_000, 1024);
        let extra = vec![ExtraPakAsset {
            path: "audio/creak.wav".to_owned(),
            kind: AssetKind::Audio,
            bytes: wav,
        }];
        let (pak_bytes, report) =
            export_project_bbpak_with_assets(&cfg, scene_json, script, &extra).expect("export");
        assert!(report.page_aligned_16kb);

        let mut player =
            StandalonePlayer::from_bbpak(&pak_bytes, Vec::new(), 48_000).expect("boot player");
        assert_eq!(player.manifest().app_name, "Hotel Zero");
        assert_eq!(player.manifest().package_id, "com.goydevv.hotelzero");
        assert!(player.clip_for_path("audio/creak.wav").is_some());

        let out = player.step(1.0 / 60.0).expect("step");
        assert!(out.script_errors.is_empty());

        let pcm = player.render_audio_i16(256);
        assert_eq!(pcm.len(), 512);
        assert!(
            pcm.iter().any(|&s| s.abs() > 100),
            "bundled WAV triggered by PlaySound must produce audible PCM samples"
        );
    }

    #[test]
    fn node_script_crash_is_isolated_and_recoverable_via_hot_reload() {
        let mut session = PlaytestSession::start("fn on_update(dt: float) {}", Vec::new())
            .expect("session");
        session
            .attach_node_scripts(vec![
                NodeScriptAttachment {
                    node_id: 1,
                    source: r#"
fn on_update(dt: float) {
    let z: int = 0;
    let bad: int = 10 / z;
}
"#
                    .to_owned(),
                },
                NodeScriptAttachment {
                    node_id: 2,
                    source: r#"
fn on_update(dt: float) {
    log(99.0);
}
"#
                    .to_owned(),
                },
            ])
            .expect("attach");

        // Tick 1: Node #1 faults with line number, Node #2 still runs!
        let out1 = session.step(1.0 / 60.0).expect("step must not abort");
        assert_eq!(out1.script_errors.len(), 1);
        assert!(out1.script_errors[0].contains("Node #1"));
        assert!(out1.script_errors[0].contains("line 4"));
        assert!(
            out1.host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 99.0).abs() < 1e-6))
        );

        // Hot-reload Node #1 with fixed script -> clears fault and runs cleanly!
        let new_ver = session
            .hot_reload_node_script(
                1,
                r#"
fn on_update(dt: float) {
    log(42.0);
}
"#,
            )
            .expect("hot reload");
        assert_eq!(new_ver, 2);

        let out2 = session.step(1.0 / 60.0).expect("step after hot reload");
        assert!(out2.script_errors.is_empty());
        assert!(
            out2.host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 42.0).abs() < 1e-6))
        );
    }

    #[test]
    fn playtest_session_routes_keyboard_and_mouse_input_to_scripts() {
        let script = r#"
fn on_update(dt: float) {
    log(input_x());
}
"#;
        let mut session = PlaytestSession::start(script, Vec::new()).expect("session");
        session.set_key(KeyCode::D, true);
        session.set_pointer_locked(true);
        session.set_mouse_delta(12.0, -4.0);
        let (dx, dy) = session.mouse_look_delta();
        assert!(dx > 0.0 && dy < 0.0);

        let out = session.step(1.0 / 60.0).expect("step");
        assert!(
            out.host_commands
                .iter()
                .any(|c| matches!(c, HostCommand::LogValue { value } if (*value - 1.0).abs() < 1e-6))
        );
        // After step(), end_frame() clears per-frame mouse delta
        assert_eq!(session.mouse_look_delta(), (0.0, 0.0));
    }
}
