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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExportManifestOptions {
    pub orientation: Option<String>,
    pub renderer_preference: Option<String>,
    pub target_fps: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtraPakAsset {
    pub path: String,
    pub kind: AssetKind,
    pub bytes: Vec<u8>,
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
    InvalidAssetPath(String),
    InvalidSceneJson(String),
    ArchiveBuild(BbpakError),
    ArchiveVerification(BbpakError),
    MissingVerifiedAsset(&'static str),
    ChecksumVerificationFailed(&'static str),
    MissingVerifiedExtraAsset(String),
    ChecksumVerificationFailedExtra(String),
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
            Self::InvalidAssetPath(path) => write!(f, "invalid or unsafe export asset path: {path}"),
            Self::InvalidSceneJson(msg) => write!(f, "invalid scene json: {msg}"),
            Self::ArchiveBuild(err) => write!(f, "failed to pack .bbpak archive: {err}"),
            Self::ArchiveVerification(err) => write!(f, "failed to verify .bbpak archive: {err}"),
            Self::MissingVerifiedAsset(name) => {
                write!(f, "verified .bbpak archive is missing required asset '{name}'")
            }
            Self::ChecksumVerificationFailed(name) => {
                write!(f, "verified .bbpak archive checksum mismatch for '{name}'")
            }
            Self::MissingVerifiedExtraAsset(name) => {
                write!(f, "verified .bbpak archive is missing extra asset '{name}'")
            }
            Self::ChecksumVerificationFailedExtra(name) => {
                write!(f, "verified .bbpak archive checksum mismatch for extra asset '{name}'")
            }
            Self::AlignmentCheckFailed => {
                write!(f, "verified .bbpak archive failed 16 KB page alignment check")
            }
        }
    }
}

impl std::error::Error for ExportError {}

pub fn infer_asset_kind(path: &str) -> AssetKind {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".glb")
        || lower.ends_with(".gltf")
        || lower.ends_with(".obj")
        || lower.ends_with(".fbx")
        || lower.ends_with(".mesh")
    {
        AssetKind::Mesh
    } else if lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".webp")
        || lower.ends_with(".ktx2")
        || lower.ends_with(".dds")
        || lower.ends_with(".hdr")
    {
        AssetKind::Texture
    } else if lower.ends_with(".wav")
        || lower.ends_with(".ogg")
        || lower.ends_with(".mp3")
        || lower.ends_with(".flac")
    {
        AssetKind::Audio
    } else if lower.ends_with(".spv")
        || lower.ends_with(".wgsl")
        || lower.ends_with(".glsl")
        || lower.ends_with(".vert")
        || lower.ends_with(".frag")
    {
        AssetKind::Shader
    } else if lower.ends_with(".bb") {
        AssetKind::Script
    } else if lower.ends_with(".bbscene") {
        AssetKind::Scene
    } else if lower.ends_with("manifest.json") {
        AssetKind::Manifest
    } else {
        AssetKind::Raw
    }
}

pub fn export_project_bbpak(
    config: &ExportConfig,
    scene_json: &str,
    script_source: &str,
) -> Result<(Vec<u8>, ExportReport), ExportError> {
    export_project_bbpak_with_assets(config, scene_json, script_source, &[])
}

pub fn export_project_bbpak_with_assets(
    config: &ExportConfig,
    scene_json: &str,
    script_source: &str,
    extra_assets: &[ExtraPakAsset],
) -> Result<(Vec<u8>, ExportReport), ExportError> {
    export_project_bbpak_with_options(
        config,
        scene_json,
        script_source,
        extra_assets,
        &ExportManifestOptions::default(),
    )
}

pub fn export_project_bbpak_with_options(
    config: &ExportConfig,
    scene_json: &str,
    script_source: &str,
    extra_assets: &[ExtraPakAsset],
    options: &ExportManifestOptions,
) -> Result<(Vec<u8>, ExportReport), ExportError> {
    validate_config(config)?;
    match serde_json::from_str::<serde_json::Value>(scene_json) {
        Ok(serde_json::Value::Object(_)) => {}
        Ok(_) => {
            return Err(ExportError::InvalidSceneJson(
                "scene payload must be a JSON object".to_string(),
            ));
        }
        Err(err) => {
            return Err(ExportError::InvalidSceneJson(err.to_string()));
        }
    }
    compile_source(script_source)
        .map_err(|diags| ExportError::InvalidScript(format_diagnostics(script_source, &diags)))?;

    for asset in extra_assets {
        if asset.path.is_empty()
            || asset.path.starts_with('/')
            || asset.path.starts_with('\\')
            || asset.path.contains('\0')
            || asset.path.contains('\\')
            || asset.path.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return Err(ExportError::InvalidAssetPath(asset.path.clone()));
        }
        if asset.kind == AssetKind::Script && asset.path.to_ascii_lowercase().ends_with(".bb") {
            let src = std::str::from_utf8(&asset.bytes).map_err(|_| {
                ExportError::InvalidScript(format!("script '{}' is not valid UTF-8", asset.path))
            })?;
            if !src.trim().is_empty() {
                compile_source(src).map_err(|diags| {
                    ExportError::InvalidScript(format!(
                        "{}: {}",
                        asset.path,
                        format_diagnostics(src, &diags)
                    ))
                })?;
            }
        }
    }

    let manifest_json = build_manifest_json(config, extra_assets, options);
    let manifest_bytes = manifest_json.as_bytes();
    let scene_bytes = scene_json.as_bytes();
    let script_bytes = script_source.as_bytes();

    let expected_manifest_hash = fnv1a_64(manifest_bytes);
    let expected_scene_hash = fnv1a_64(scene_bytes);
    let expected_script_hash = fnv1a_64(script_bytes);

    let mut writer = BbpakWriter::new();
    writer
        .add_asset(MANIFEST_ASSET_PATH, AssetKind::Manifest, manifest_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;
    writer
        .add_asset(SCENE_ASSET_PATH, AssetKind::Scene, scene_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;
    writer
        .add_asset(SCRIPT_ASSET_PATH, AssetKind::Script, script_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;

    let mut expected_extras = Vec::with_capacity(extra_assets.len());
    for asset in extra_assets {
        let hash = fnv1a_64(&asset.bytes);
        writer
            .add_asset(asset.path.clone(), asset.kind, asset.bytes.clone())
            .map_err(ExportError::ArchiveBuild)?;
        expected_extras.push((asset.path.as_str(), asset.kind, hash, asset.bytes.as_slice()));
    }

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

    for (path, expected_kind, expected_hash, expected_bytes) in expected_extras {
        let entry = archive
            .get_asset(path)
            .ok_or_else(|| ExportError::MissingVerifiedExtraAsset(path.to_owned()))?;
        if entry.kind != expected_kind
            || entry.checksum != expected_hash
            || entry.data != expected_bytes
        {
            return Err(ExportError::ChecksumVerificationFailedExtra(path.to_owned()));
        }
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

fn build_manifest_json(
    config: &ExportConfig,
    extra_assets: &[ExtraPakAsset],
    options: &ExportManifestOptions,
) -> String {
    let abis = config
        .target_abis
        .iter()
        .map(|abi| format!("\"{}\"", escape_json_string(abi)))
        .collect::<Vec<_>>()
        .join(",");

    let extra_paths = extra_assets
        .iter()
        .map(|a| format!("\"{}\"", escape_json_string(&a.path)))
        .collect::<Vec<_>>()
        .join(",");

    let mut out = format!(
        "{{\"app_name\":\"{}\",\"package_id\":\"{}\",\"version_name\":\"{}\",\"target_abis\":[{}],\"entry_scene\":\"{}\",\"entry_script\":\"{}\",\"page_size_bytes\":{},\"extra_assets\":[{}]",
        escape_json_string(&config.app_name),
        escape_json_string(&config.package_id),
        escape_json_string(&config.version_name),
        abis,
        SCENE_ASSET_PATH,
        SCRIPT_ASSET_PATH,
        BBPAK_PAGE_SIZE,
        extra_paths,
    );

    if let Some(ref orientation) = options.orientation {
        let trimmed = orientation.trim();
        if !trimmed.is_empty() {
            out.push_str(&format!(
                ",\"orientation\":\"{}\"",
                escape_json_string(trimmed)
            ));
        }
    }
    if let Some(ref renderer_preference) = options.renderer_preference {
        let trimmed = renderer_preference.trim();
        if !trimmed.is_empty() {
            out.push_str(&format!(
                ",\"renderer_preference\":\"{}\"",
                escape_json_string(trimmed)
            ));
        }
    }
    if let Some(target_fps) = options.target_fps {
        if target_fps > 0 {
            out.push_str(&format!(",\"target_fps\":{target_fps}"));
        }
    }
    out.push('}');
    out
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
        "act main()\n    bite score = 42\n    give score\nend\n"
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
    fn export_with_manifest_options_includes_orientation_renderer_and_fps() {
        let config = sample_config();
        let options = ExportManifestOptions {
            orientation: Some("landscape".to_owned()),
            renderer_preference: Some("vulkan".to_owned()),
            target_fps: Some(60),
        };
        let (bytes, report) = export_project_bbpak_with_options(
            &config,
            sample_scene_json(),
            sample_script(),
            &[],
            &options,
        )
        .unwrap();
        assert!(report.page_aligned_16kb);
        let archive = BbpakArchive::from_bytes(&bytes).unwrap();
        let manifest = archive.get_asset(MANIFEST_ASSET_PATH).unwrap();
        let manifest_text = std::str::from_utf8(manifest.data).unwrap();
        assert!(manifest_text.contains("\"orientation\":\"landscape\""));
        assert!(manifest_text.contains("\"renderer_preference\":\"vulkan\""));
        assert!(manifest_text.contains("\"target_fps\":60"));
    }

    #[test]
    fn full_asset_bbpak_packs_and_verifies_meshes_textures_audio_scenes_and_node_scripts() {
        let config = sample_config();
        let extras = vec![
            ExtraPakAsset {
                path: "assets/deck.glb".to_owned(),
                kind: infer_asset_kind("assets/deck.glb"),
                bytes: vec![0x67, 0x6C, 0x54, 0x46, 2, 0, 0, 0],
            },
            ExtraPakAsset {
                path: "assets/wood_albedo.png".to_owned(),
                kind: infer_asset_kind("assets/wood_albedo.png"),
                bytes: vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A],
            },
            ExtraPakAsset {
                path: "audio/ambient.wav".to_owned(),
                kind: infer_asset_kind("audio/ambient.wav"),
                bytes: b"RIFF\x24\x00\x00\x00WAVE".to_vec(),
            },
            ExtraPakAsset {
                path: "scenes/level2.bbscene".to_owned(),
                kind: AssetKind::Script,
                bytes: b"{\"name\":\"Level2\",\"nodes\":[]}".to_vec(),
            },
            ExtraPakAsset {
                path: "scripts/node_5.bb".to_owned(),
                kind: AssetKind::Script,
                bytes: b"on repeat(dt) {\n    rotate(0, 0.0, 45.0 * dt, 0.0)\n}\n".to_vec(),
            },
        ];

        let (bytes, report) =
            export_project_bbpak_with_assets(&config, sample_scene_json(), sample_script(), &extras)
                .unwrap();
        assert!(report.page_aligned_16kb);
        assert_eq!(report.asset_count, 8);
        assert_eq!(bytes.len() % BBPAK_PAGE_SIZE, 0);

        let archive = BbpakArchive::from_bytes(&bytes).unwrap();
        assert_eq!(archive.len(), 8);
        let mesh = archive.get_asset("assets/deck.glb").unwrap();
        assert_eq!(mesh.kind, AssetKind::Mesh);
        assert_eq!(mesh.data, extras[0].bytes.as_slice());

        let tex = archive.get_asset("assets/wood_albedo.png").unwrap();
        assert_eq!(tex.kind, AssetKind::Texture);
        assert_eq!(tex.data, extras[1].bytes.as_slice());

        let audio = archive.get_asset("audio/ambient.wav").unwrap();
        assert_eq!(audio.kind, AssetKind::Audio);
        assert_eq!(audio.data, extras[2].bytes.as_slice());

        let level2 = archive.get_asset("scenes/level2.bbscene").unwrap();
        assert_eq!(level2.kind, AssetKind::Script);
        assert_eq!(level2.data, extras[3].bytes.as_slice());

        let node_script = archive.get_asset("scripts/node_5.bb").unwrap();
        assert_eq!(node_script.kind, AssetKind::Script);
        assert_eq!(node_script.data, extras[4].bytes.as_slice());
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

        let broken_type = "act main()\n    lock x = 1\n    x = 2\n    give x\nend\n";
        let err2 = export_project_bbpak(&config, sample_scene_json(), broken_type).unwrap_err();
        match err2 {
            ExportError::InvalidScript(msg) => {
                assert!(msg.starts_with("3:"));
                assert!(msg.contains("cannot change locked constant"));
            }
            other => panic!("expected InvalidScript, got {other:?}"),
        }
    }

    #[test]
    fn wave15_export_rejects_malformed_json_and_path_traversal() {
        let cfg = sample_config();
        assert!(matches!(
            export_project_bbpak(&cfg, "{not json}", ""),
            Err(ExportError::InvalidSceneJson(_))
        ));
        assert!(matches!(
            export_project_bbpak(&cfg, "[1, 2, 3]", ""),
            Err(ExportError::InvalidSceneJson(_))
        ));
        let bad_extra = [ExtraPakAsset {
            path: "../escape.txt".to_string(),
            kind: AssetKind::Raw,
            bytes: b"nope".to_vec(),
        }];
        assert!(matches!(
            export_project_bbpak_with_assets(&cfg, "{}", "", &bad_extra),
            Err(ExportError::InvalidAssetPath(_))
        ));
    }
}
