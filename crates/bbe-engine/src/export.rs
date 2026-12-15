use crate::playtest::format_diagnostics;
use bbe_assets::{AssetKind, BBPAK_PAGE_SIZE, BbpakArchive, BbpakError, BbpakWriter, fnv1a_64};
use bbe_bb::compile_source;
use std::fmt;

const MANIFEST_ASSET_PATH: &str = "manifest.json";
const SCENE_ASSET_PATH: &str = "scenes/main.bbscene";
const SCRIPT_ASSET_PATH: &str = "scripts/main.bb";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportConfig {
    pub app_name: String,
    pub package_id: String,
    pub version_name: String,
    pub target_abis: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportReport {
    pub total_bytes: usize,
    pub asset_count: usize,
    pub manifest_hash: u64,
    pub scene_hash: u64,
    pub script_hash: u64,
    pub page_aligned_16kb: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportError {
    EmptyAppName,
    InvalidPackageId(String),
    EmptyVersionName,
    EmptyTargetAbis,
    InvalidScript(String),
    ArchiveBuild(BbpakError),
    ArchiveVerification(BbpakError),
    MissingVerifiedAsset(&'static str),
    ChecksumVerificationFailed(&'static str),
    AlignmentCheckFailed,
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyAppName => write!(f, "app_name must not be empty"),
            Self::InvalidPackageId(id) => {
                write!(
                    f,
                    "invalid package_id '{id}': must contain dot-separated identifier segments"
                )
            }
            Self::EmptyVersionName => write!(f, "version_name must not be empty"),
            Self::EmptyTargetAbis => write!(f, "target_abis must contain at least one non-empty ABI"),
            Self::InvalidScript(msg) => write!(f, "script validation failed: {msg}"),
            Self::ArchiveBuild(err) => write!(f, "failed to pack .bbpak archive: {err}"),
            Self::ArchiveVerification(err) => write!(f, "failed to verify .bbpak archive: {err}"),
            Self::MissingVerifiedAsset(name) => {
                write!(f, "verified .bbpak archive is missing required asset '{name}'")
            }
            Self::ChecksumVerificationFailed(name) => {
                write!(f, "verified .bbpak archive checksum mismatch for '{name}'")
            }
            Self::AlignmentCheckFailed => {
                write!(f, "verified .bbpak archive failed 16 KB page alignment check")
            }
        }
    }
}

impl std::error::Error for ExportError {}

pub fn export_project_bbpak(
    config: &ExportConfig,
    scene_json: &str,
    script_source: &str,
) -> Result<(Vec<u8>, ExportReport), ExportError> {
    validate_config(config)?;
    compile_source(script_source)
        .map_err(|diags| ExportError::InvalidScript(format_diagnostics(script_source, &diags)))?;

    let manifest_json = build_manifest_json(config);
    let manifest_bytes = manifest_json.as_bytes();
    let scene_bytes = scene_json.as_bytes();
    let script_bytes = script_source.as_bytes();

    let expected_manifest_hash = fnv1a_64(manifest_bytes);
    let expected_scene_hash = fnv1a_64(scene_bytes);
    let expected_script_hash = fnv1a_64(script_bytes);

    let mut writer = BbpakWriter::new();
    writer
        .add_asset(MANIFEST_ASSET_PATH, AssetKind::Script, manifest_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;
    writer
        .add_asset(SCENE_ASSET_PATH, AssetKind::Script, scene_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;
    writer
        .add_asset(SCRIPT_ASSET_PATH, AssetKind::Script, script_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;

    let bytes = writer.finish();
    let archive = BbpakArchive::from_bytes(&bytes).map_err(ExportError::ArchiveVerification)?;

    let page_aligned_16kb = bytes.len().is_multiple_of(BBPAK_PAGE_SIZE)
        && archive
            .entries()
            .iter()
            .all(|entry| entry.offset.is_multiple_of(BBPAK_PAGE_SIZE));
    if !page_aligned_16kb {
        return Err(ExportError::AlignmentCheckFailed);
    }

    let manifest_entry = archive
        .get_asset(MANIFEST_ASSET_PATH)
        .ok_or(ExportError::MissingVerifiedAsset(MANIFEST_ASSET_PATH))?;
    let scene_entry = archive
        .get_asset(SCENE_ASSET_PATH)
        .ok_or(ExportError::MissingVerifiedAsset(SCENE_ASSET_PATH))?;
    let script_entry = archive
        .get_asset(SCRIPT_ASSET_PATH)
        .ok_or(ExportError::MissingVerifiedAsset(SCRIPT_ASSET_PATH))?;

    if manifest_entry.checksum != expected_manifest_hash || manifest_entry.data != manifest_bytes {
        return Err(ExportError::ChecksumVerificationFailed(MANIFEST_ASSET_PATH));
    }
    if scene_entry.checksum != expected_scene_hash || scene_entry.data != scene_bytes {
        return Err(ExportError::ChecksumVerificationFailed(SCENE_ASSET_PATH));
    }
    if script_entry.checksum != expected_script_hash || script_entry.data != script_bytes {
        return Err(ExportError::ChecksumVerificationFailed(SCRIPT_ASSET_PATH));
    }

    let report = ExportReport {
        total_bytes: bytes.len(),
        asset_count: archive.len(),
        manifest_hash: manifest_entry.checksum,
        scene_hash: scene_entry.checksum,
        script_hash: script_entry.checksum,
        page_aligned_16kb,
    };

    Ok((bytes, report))
}

fn validate_config(config: &ExportConfig) -> Result<(), ExportError> {
    if config.app_name.trim().is_empty() {
        return Err(ExportError::EmptyAppName);
    }
    if !is_valid_package_id(&config.package_id) {
        return Err(ExportError::InvalidPackageId(config.package_id.clone()));
    }
    if config.version_name.trim().is_empty() {
        return Err(ExportError::EmptyVersionName);
    }
    if config.target_abis.is_empty() || config.target_abis.iter().any(|abi| abi.trim().is_empty()) {
        return Err(ExportError::EmptyTargetAbis);
    }
    Ok(())
}

fn is_valid_package_id(package_id: &str) -> bool {
    if !package_id.contains('.') {
        return false;
    }
    let mut segment_count = 0usize;
    for segment in package_id.split('.') {
        let mut chars = segment.chars();
        let Some(first) = chars.next() else {
            return false;
        };
        if !first.is_ascii_alphabetic() {
            return false;
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return false;
        }
        segment_count += 1;
    }
    segment_count >= 2
}

fn build_manifest_json(config: &ExportConfig) -> String {
    let abis = config
        .target_abis
        .iter()
        .map(|abi| format!("\"{}\"", escape_json_string(abi)))
        .collect::<Vec<_>>()
        .join(",");

    format!(
        "{{\"app_name\":\"{}\",\"package_id\":\"{}\",\"version_name\":\"{}\",\"target_abis\":[{}],\"entry_scene\":\"{}\",\"entry_script\":\"{}\",\"page_size_bytes\":{}}}",
        escape_json_string(&config.app_name),
        escape_json_string(&config.package_id),
        escape_json_string(&config.version_name),
        abis,
        SCENE_ASSET_PATH,
        SCRIPT_ASSET_PATH,
        BBPAK_PAGE_SIZE,
    )
}

fn escape_json_string(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> ExportConfig {
        ExportConfig {
            app_name: "Bludos \"Arena\" 3D".to_owned(),
            package_id: "com.bludosdev.arena_3d".to_owned(),
            version_name: "1.0.0".to_owned(),
            target_abis: vec!["arm64-v8a".to_owned(), "armeabi-v7a".to_owned()],
        }
    }

    fn sample_scene_json() -> &'static str {
        "{\"name\":\"MainScene\",\"nodes\":[{\"id\":1,\"kind\":\"Mesh\"}]}"
    }

    fn sample_script() -> &'static str {
        "fn main() -> i32 {\n    bite score = 42\n    return score\n}\n"
    }

    #[test]
    fn round_trip_bbpak_export_verifies_checksums_and_16kb_alignment() {
        let config = sample_config();
        let scene_json = sample_scene_json();
        let script = sample_script();

        let (bytes, report) = export_project_bbpak(&config, scene_json, script).unwrap();
        assert!(report.page_aligned_16kb);
        assert_eq!(report.asset_count, 3);
        assert_eq!(report.total_bytes, bytes.len());
        assert_eq!(bytes.len() % BBPAK_PAGE_SIZE, 0);
        assert_eq!(report.scene_hash, fnv1a_64(scene_json.as_bytes()));
        assert_eq!(report.script_hash, fnv1a_64(script.as_bytes()));

        let archive = BbpakArchive::from_bytes(&bytes).unwrap();
        assert_eq!(archive.len(), 3);
        for entry in archive.entries() {
            assert_eq!(entry.offset % BBPAK_PAGE_SIZE, 0);
        }

        let manifest = archive.get_asset(MANIFEST_ASSET_PATH).unwrap();
        let manifest_text = std::str::from_utf8(manifest.data).unwrap();
        assert_eq!(manifest.checksum, report.manifest_hash);
        assert!(manifest_text.contains("\"app_name\":\"Bludos \\\"Arena\\\" 3D\""));
        assert!(manifest_text.contains("\"package_id\":\"com.bludosdev.arena_3d\""));
        assert!(manifest_text.contains("\"version_name\":\"1.0.0\""));
        assert!(manifest_text.contains("\"target_abis\":[\"arm64-v8a\",\"armeabi-v7a\"]"));
        assert!(manifest_text.contains("\"page_size_bytes\":16384"));

        let scene = archive.get_asset(SCENE_ASSET_PATH).unwrap();
        assert_eq!(scene.data, scene_json.as_bytes());
        assert_eq!(scene.checksum, report.scene_hash);

        let script_entry = archive.get_asset(SCRIPT_ASSET_PATH).unwrap();
        assert_eq!(script_entry.data, script.as_bytes());
        assert_eq!(script_entry.checksum, report.script_hash);

        let (bytes_second, report_second) =
            export_project_bbpak(&config, scene_json, script).unwrap();
        assert_eq!(bytes, bytes_second);
        assert_eq!(report, report_second);
    }

    #[test]
    fn invalid_package_ids_are_rejected() {
        for bad_id in [
            "",
            "nodot",
            ".leading.dot",
            "trailing.dot.",
            "com..empty",
            "com.123bad.app",
            "com.bad-dash.app",
            "com.bad space.app",
        ] {
            let mut config = sample_config();
            config.package_id = bad_id.to_owned();
            let err = export_project_bbpak(&config, sample_scene_json(), sample_script())
                .unwrap_err();
            assert!(
                matches!(err, ExportError::InvalidPackageId(_)),
                "expected InvalidPackageId for '{bad_id}', got {err:?}"
            );
        }
    }

    #[test]
    fn empty_app_name_is_rejected() {
        let mut config = sample_config();
        config.app_name = "   ".to_owned();
        let err =
            export_project_bbpak(&config, sample_scene_json(), sample_script()).unwrap_err();
        assert_eq!(err, ExportError::EmptyAppName);
    }

    #[test]
    fn broken_bb_script_is_rejected() {
        let config = sample_config();
        let broken_syntax = "fn main() -> i32 {\n    bite x = \n}\n";
        let err = export_project_bbpak(&config, sample_scene_json(), broken_syntax).unwrap_err();
        match err {
            ExportError::InvalidScript(msg) => assert!(msg.contains(':')),
            other => panic!("expected InvalidScript, got {other:?}"),
        }

        let broken_type = "fn main() -> i32 {\n    bite x = 1\n    x = 2\n    return x\n}\n";
        let err2 = export_project_bbpak(&config, sample_scene_json(), broken_type).unwrap_err();
        match err2 {
            ExportError::InvalidScript(msg) => {
                assert!(msg.starts_with("3:"));
                assert!(msg.contains("cannot assign to immutable binding"));
            }
            other => panic!("expected InvalidScript, got {other:?}"),
        }
    }
}
