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
    } else {
        AssetKind::Script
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
    compile_source(script_source)
        .map_err(|diags| ExportError::InvalidScript(format_diagnostics(script_source, &diags)))?;

    for asset in extra_assets {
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
        .add_asset(MANIFEST_ASSET_PATH, AssetKind::Script, manifest_bytes.to_vec())
        .map_err(ExportError::ArchiveBuild)?;
    writer
        .add_asset(SCENE_ASSET_PATH, AssetKind::Script, scene_bytes.to_vec())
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


/// Target platform for exporting a BBE project.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportTarget {
    AndroidApk,
    WindowsExe,
    BbpakArchive,
}

/// Metadata written alongside/inside exported builds.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ExportBuildSpec {
    pub app_name: String,
    pub package_id: String,
    pub version_code: u32,
    pub version_name: String,
    pub permissions: Vec<String>,
    pub orientation: String,
    pub renderer_preference: String,
    pub target_fps: u32,
    pub use_gradle: bool,
}

/// Outcome of an APK / Windows / Gradle export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlatformExportReport {
    pub target: ExportTarget,
    pub output_path: std::path::PathBuf,
    pub pak_bytes: usize,
    pub total_bytes: u64,
    pub entries_written: usize,
    pub signing_fingerprint: Option<String>,
    pub signing_key_vault_path: Option<String>,
}

/// Standard IEEE CRC-32 (used for ZIP local headers and central directory).
fn zip_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[derive(Clone)]
struct RawZipEntry {
    name: String,
    method: u16,
    flags: u16,
    mod_time: u16,
    mod_date: u16,
    crc32: u32,
    comp_size: u32,
    uncomp_size: u32,
    extra: Vec<u8>,
    data: Vec<u8>,
}

fn read_u16_le(b: &[u8], off: usize) -> Result<u16, String> {
    let s: [u8; 2] = b
        .get(off..off + 2)
        .ok_or_else(|| "truncated zip u16".to_string())?
        .try_into()
        .map_err(|_| "zip u16 slice".to_string())?;
    Ok(u16::from_le_bytes(s))
}

fn read_u32_le(b: &[u8], off: usize) -> Result<u32, String> {
    let s: [u8; 4] = b
        .get(off..off + 4)
        .ok_or_else(|| "truncated zip u32".to_string())?
        .try_into()
        .map_err(|_| "zip u32 slice".to_string())?;
    Ok(u32::from_le_bytes(s))
}

/// Parses a standard ZIP / APK archive into raw entries without recompressing payloads.
fn parse_zip_entries(zip_bytes: &[u8]) -> Result<Vec<RawZipEntry>, String> {
    // Locate End of Central Directory (0x06054b50) scanning backwards from the end.
    let min_eocd = 22usize;
    if zip_bytes.len() < min_eocd {
        return Err("template APK is too small to be a valid ZIP archive".to_string());
    }
    let search_start = zip_bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    for i in (search_start..=zip_bytes.len() - min_eocd).rev() {
        if zip_bytes[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
            eocd_pos = Some(i);
            break;
        }
    }
    let eocd = eocd_pos.ok_or_else(|| "template APK missing ZIP EOCD record".to_string())?;
    let total_entries = read_u16_le(zip_bytes, eocd + 10)? as usize;
    let cd_offset = read_u32_le(zip_bytes, eocd + 16)? as usize;

    let mut entries = Vec::with_capacity(total_entries);
    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if zip_bytes.get(pos..pos + 4) != Some(&[0x50, 0x4B, 0x01, 0x02]) {
            return Err("corrupt ZIP central directory header".to_string());
        }
        let flags = read_u16_le(zip_bytes, pos + 8)?;
        let method = read_u16_le(zip_bytes, pos + 10)?;
        let mod_time = read_u16_le(zip_bytes, pos + 12)?;
        let mod_date = read_u16_le(zip_bytes, pos + 14)?;
        let crc32 = read_u32_le(zip_bytes, pos + 16)?;
        let comp_size = read_u32_le(zip_bytes, pos + 20)?;
        let uncomp_size = read_u32_le(zip_bytes, pos + 24)?;
        let name_len = read_u16_le(zip_bytes, pos + 28)? as usize;
        let extra_len = read_u16_le(zip_bytes, pos + 30)? as usize;
        let comment_len = read_u16_le(zip_bytes, pos + 32)? as usize;
        let local_off = read_u32_le(zip_bytes, pos + 42)? as usize;

        let name_bytes = zip_bytes
            .get(pos + 46..pos + 46 + name_len)
            .ok_or_else(|| "truncated ZIP entry name".to_string())?;
        let name = String::from_utf8_lossy(name_bytes).to_string();
        pos += 46 + name_len + extra_len + comment_len;

        if zip_bytes.get(local_off..local_off + 4) != Some(&[0x50, 0x4B, 0x03, 0x04]) {
            return Err(format!("missing local file header for '{name}'"));
        }
        let l_name_len = read_u16_le(zip_bytes, local_off + 26)? as usize;
        let l_extra_len = read_u16_le(zip_bytes, local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name_len + l_extra_len;
        let data_end = data_start + comp_size as usize;
        let data = zip_bytes
            .get(data_start..data_end)
            .ok_or_else(|| format!("truncated payload for '{name}'"))?
            .to_vec();
        let extra = zip_bytes
            .get(local_off + 30 + l_name_len..data_start)
            .unwrap_or(&[])
            .to_vec();

        entries.push(RawZipEntry {
            name,
            method,
            flags: flags & !0x0008, // clear data-descriptor bit since we write exact sizes
            mod_time,
            mod_date,
            crc32,
            comp_size,
            uncomp_size,
            extra,
            data,
        });
    }
    Ok(entries)
}

/// Writes ZIP entries with 4-byte (and 4096/16384-byte for stored .so) alignment for Android APKs.
fn write_aligned_zip(entries: &[RawZipEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();

    for e in entries {
        let name_bytes = e.name.as_bytes();
        let mut extra = e.extra.clone();
        // Preserve page alignment for stored native libs (.so) and 4-byte alignment for stored assets
        if e.method == 0 {
            let align: usize = if e.name.ends_with(".so") { 16384 } else { 4 };
            let header_end = out.len() + 30 + name_bytes.len() + extra.len();
            let rem = header_end % align;
            if rem != 0 {
                let pad = align - rem;
                extra.resize(extra.len() + pad, 0);
            }
        }
        let local_offset = out.len() as u32;

        // Local File Header
        out.extend_from_slice(&[0x50, 0x4B, 0x03, 0x04]);
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed
        out.extend_from_slice(&e.flags.to_le_bytes());
        out.extend_from_slice(&e.method.to_le_bytes());
        out.extend_from_slice(&e.mod_time.to_le_bytes());
        out.extend_from_slice(&e.mod_date.to_le_bytes());
        out.extend_from_slice(&e.crc32.to_le_bytes());
        out.extend_from_slice(&e.comp_size.to_le_bytes());
        out.extend_from_slice(&e.uncomp_size.to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&extra);
        out.extend_from_slice(&e.data);

        // Central Directory Header
        cd.extend_from_slice(&[0x50, 0x4B, 0x01, 0x02]);
        cd.extend_from_slice(&20u16.to_le_bytes()); // version made by
        cd.extend_from_slice(&20u16.to_le_bytes()); // version needed
        cd.extend_from_slice(&e.flags.to_le_bytes());
        cd.extend_from_slice(&e.method.to_le_bytes());
        cd.extend_from_slice(&e.mod_time.to_le_bytes());
        cd.extend_from_slice(&e.mod_date.to_le_bytes());
        cd.extend_from_slice(&e.crc32.to_le_bytes());
        cd.extend_from_slice(&e.comp_size.to_le_bytes());
        cd.extend_from_slice(&e.uncomp_size.to_le_bytes());
        cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes()); // extra len in CD
        cd.extend_from_slice(&0u16.to_le_bytes()); // comment len
        cd.extend_from_slice(&0u16.to_le_bytes()); // disk number
        cd.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        cd.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        cd.extend_from_slice(&local_offset.to_le_bytes());
        cd.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = cd.len() as u32;
    let count = entries.len() as u16;
    out.extend_from_slice(&cd);

    // End of Central Directory
    out.extend_from_slice(&[0x50, 0x4B, 0x05, 0x06]);
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn make_stored_zip_entry(name: &str, data: Vec<u8>) -> RawZipEntry {
    let crc = zip_crc32(&data);
    let len = data.len() as u32;
    RawZipEntry {
        name: name.to_string(),
        method: 0, // STORED for zero-decompression mmap access on Android
        flags: 0,
        mod_time: 0,
        mod_date: 0x5421,
        crc32: crc,
        comp_size: len,
        uncomp_size: len,
        extra: Vec::new(),
        data,
    }
}

/// Fast ~5s Android APK exporter (no Gradle required):
/// Takes a prebuilt `bbe-android-template.apk`, strips template signatures, injects
/// `assets/game.bbpak` + `assets/bbe_export_meta.json`, preserves 16KB `.so` alignment,
/// and writes the finished APK into `<output_apk_path>`.
pub fn export_android_apk_from_template(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk_path: &std::path::Path,
) -> Result<PlatformExportReport, String> {
    if !template_apk_path.is_file() {
        return Err(format!(
            "Android export template not found at '{}'. Download bbe-android-template.apk from GitHub Releases into your templates folder.",
            template_apk_path.display()
        ));
    }
    let template_bytes = std::fs::read(template_apk_path)
        .map_err(|e| format!("failed to read Android template APK: {e}"))?;
    let mut entries = parse_zip_entries(&template_bytes)?;

    // Strip old signatures and any previous game.bbpak / export metadata
    entries.retain(|e| {
        let up = e.name.to_ascii_uppercase();
        !up.starts_with("META-INF/")
            && e.name != "assets/game.bbpak"
            && e.name != "assets/bbe_export_meta.json"
    });

    let meta_json = serde_json::to_vec_pretty(spec)
        .map_err(|e| format!("failed to serialize export metadata: {e}"))?;
    entries.push(make_stored_zip_entry("assets/game.bbpak", pak_bytes.to_vec()));
    entries.push(make_stored_zip_entry("assets/bbe_export_meta.json", meta_json));

    let manifest_mf = format!(
        "Manifest-Version: 1.0\r\nCreated-By: BludosBittenEngine Export Packer\r\nX-BBE-App-Name: {}\r\nX-BBE-Package: {}\r\nX-BBE-Version-Code: {}\r\nX-BBE-Version-Name: {}\r\n\r\n",
        spec.app_name, spec.package_id, spec.version_code, spec.version_name
    );
    entries.push(make_stored_zip_entry(
        "META-INF/MANIFEST.MF",
        manifest_mf.into_bytes(),
    ));

    let apk_bytes = write_aligned_zip(&entries);
    if let Some(parent) = output_apk_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("failed to create exports dir: {e}"))?;
    }
    std::fs::write(output_apk_path, &apk_bytes)
        .map_err(|e| format!("failed to write exported APK: {e}"))?;

    Ok(PlatformExportReport {
        target: ExportTarget::AndroidApk,
        output_path: output_apk_path.to_path_buf(),
        pak_bytes: pak_bytes.len(),
        total_bytes: apk_bytes.len() as u64,
        entries_written: entries.len(),
        signing_fingerprint: None,
        signing_key_vault_path: None,
    })
}


/// Fast signed Android APK exporter:
/// Packs `assets/game.bbpak` + metadata into the template APK with 16 KB `.so` alignment,
/// loads or generates a unique per-project ECDSA P-256 signing key stored in `key_vault_dir`
/// (outside app-private data), signs the APK using **Android APK Signature Scheme v2**,
/// cryptographically verifies the v2 signature, and writes the signed APK to `output_apk_path`.
pub fn export_android_apk_from_template_signed(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk_path: &std::path::Path,
    key_vault_dir: &std::path::Path,
    stored_outside_app_data: bool,
) -> Result<PlatformExportReport, String> {
    let mut report =
        export_android_apk_from_template(template_apk_path, pak_bytes, spec, output_apk_path)?;
    let unsigned_apk = std::fs::read(output_apk_path)
        .map_err(|e| format!("failed to read packed unsigned APK for signing: {e}"))?;
    let (key, _created) = crate::signing::ensure_project_signing_key(
        key_vault_dir,
        &spec.package_id,
        &spec.app_name,
        None,
        stored_outside_app_data,
    )?;
    let signed_apk = crate::signing::sign_apk_v2(&unsigned_apk, &key)?;
    let verified = crate::signing::verify_apk_v2(&signed_apk)?;
    std::fs::write(output_apk_path, &signed_apk)
        .map_err(|e| format!("failed to write v2-signed APK: {e}"))?;
    report.total_bytes = signed_apk.len() as u64;
    report.signing_fingerprint = Some(verified.sha256_fingerprint);
    report.signing_key_vault_path = Some(key.info.vault_file_path.clone());
    Ok(report)
}

/// Generates a ready-to-build Gradle Android project scaffold inside `<output_dir>`
/// for users who opt into full Gradle builds (`export_use_gradle = true`).
pub fn export_android_gradle_project(
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_dir: &std::path::Path,
) -> Result<PlatformExportReport, String> {
    let assets_dir = output_dir.join("app/src/main/assets");
    std::fs::create_dir_all(&assets_dir)
        .map_err(|e| format!("failed to create Gradle assets dir: {e}"))?;
    std::fs::write(assets_dir.join("game.bbpak"), pak_bytes)
        .map_err(|e| format!("failed to write game.bbpak: {e}"))?;
    let meta_json = serde_json::to_string_pretty(spec)
        .map_err(|e| format!("failed to serialize export metadata: {e}"))?;
    std::fs::write(assets_dir.join("bbe_export_meta.json"), &meta_json)
        .map_err(|e| format!("failed to write bbe_export_meta.json: {e}"))?;

    let mut perms_xml = String::new();
    for perm in &spec.permissions {
        perms_xml.push_str(&format!(
            "    <uses-permission android:name=\"{perm}\" />\n"
        ));
    }
    let manifest_xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{}">
{}    <application
        android:label="{}"
        android:appCategory="game"
        android:extractNativeLibs="false"
        android:theme="@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen">
        <activity
            android:name="com.bludosdev.bbe.MainActivity"
            android:exported="true"
            android:screenOrientation="sensorLandscape">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
        spec.package_id, perms_xml, spec.app_name
    );
    std::fs::write(output_dir.join("app/src/main/AndroidManifest.xml"), manifest_xml)
        .map_err(|e| format!("failed to write AndroidManifest.xml: {e}"))?;

    let gradle_kts = format!(
        r#"plugins {{
    id("com.android.application")
}}
android {{
    namespace = "{}"
    compileSdk = 36
    defaultConfig {{
        applicationId = "{}"
        minSdk = 30
        targetSdk = 36
        versionCode = {}
        versionName = "{}"
    }}
}}
"#,
        spec.package_id, spec.package_id, spec.version_code, spec.version_name
    );
    std::fs::write(output_dir.join("app/build.gradle.kts"), gradle_kts)
        .map_err(|e| format!("failed to write app/build.gradle.kts: {e}"))?;

    Ok(PlatformExportReport {
        target: ExportTarget::AndroidApk,
        output_path: output_dir.to_path_buf(),
        pak_bytes: pak_bytes.len(),
        total_bytes: pak_bytes.len() as u64,
        entries_written: 4,
        signing_fingerprint: None,
        signing_key_vault_path: None,
    })
}

/// Fast Windows desktop exporter: copies `bbe-windows-template.exe` + `game.bbpak` + metadata
/// into `<output_dir>/<safe_name>.exe`.
pub fn export_windows_bundle_from_template(
    template_exe_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_dir: &std::path::Path,
) -> Result<PlatformExportReport, String> {
    if !template_exe_path.is_file() {
        return Err(format!(
            "Windows export template not found at '{}'. Download bbe-windows-template.exe from GitHub Releases into your templates folder.",
            template_exe_path.display()
        ));
    }
    std::fs::create_dir_all(output_dir)
        .map_err(|e| format!("failed to create Windows export dir: {e}"))?;
    let safe_exe: String = spec
        .app_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    let exe_name = format!("{}.exe", if safe_exe.is_empty() { "BbeGame" } else { &safe_exe });
    let dst_exe = output_dir.join(&exe_name);
    let exe_bytes = std::fs::copy(template_exe_path, &dst_exe)
        .map_err(|e| format!("failed to copy Windows template EXE: {e}"))?;
    std::fs::write(output_dir.join("game.bbpak"), pak_bytes)
        .map_err(|e| format!("failed to write game.bbpak: {e}"))?;
    let meta_json = serde_json::to_string_pretty(spec)
        .map_err(|e| format!("failed to serialize export metadata: {e}"))?;
    std::fs::write(output_dir.join("bbe_export_meta.json"), &meta_json)
        .map_err(|e| format!("failed to write bbe_export_meta.json: {e}"))?;

    Ok(PlatformExportReport {
        target: ExportTarget::WindowsExe,
        output_path: dst_exe,
        pak_bytes: pak_bytes.len(),
        total_bytes: exe_bytes + pak_bytes.len() as u64 + meta_json.len() as u64,
        entries_written: 3,
        signing_fingerprint: None,
        signing_key_vault_path: None,
    })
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
    fn fast_template_apk_and_windows_exporter_produce_valid_outputs() {
        let root = std::env::temp_dir().join(format!("bbe_tier_d_export_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        // Build a minimal valid template APK ZIP with a dummy .so + AndroidManifest.xml + old signature
        let tpl_entries = vec![
            make_stored_zip_entry("AndroidManifest.xml", b"AXML_DUMMY".to_vec()),
            make_stored_zip_entry("lib/arm64-v8a/libbbe_android.so", vec![0x7F, b'E', b'L', b'F']),
            make_stored_zip_entry("META-INF/OLD.SF", b"old_sig".to_vec()),
        ];
        let tpl_apk = root.join("bbe-android-template.apk");
        std::fs::write(&tpl_apk, write_aligned_zip(&tpl_entries)).unwrap();

        let pak_bytes = b"BBPAK_TEST_PAYLOAD_12345";
        let spec = ExportBuildSpec {
            app_name: "HotelHorror".to_string(),
            package_id: "com.goydevv.hotelhorror".to_string(),
            version_code: 3,
            version_name: "0.1.0-beta".to_string(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            orientation: "Landscape".to_string(),
            renderer_preference: "Vulkan".to_string(),
            target_fps: 60,
            use_gradle: false,
        };

        let out_apk = root.join("exports/HotelHorror-v0.1.0-beta.apk");
        let rep = export_android_apk_from_template(&tpl_apk, pak_bytes, &spec, &out_apk)
            .expect("export APK from template");
        assert!(out_apk.is_file());
        assert_eq!(rep.pak_bytes, pak_bytes.len());

        // Re-parse exported APK and verify old signature stripped + game.bbpak injected + .so preserved
        let parsed = parse_zip_entries(&std::fs::read(&out_apk).unwrap()).unwrap();
        assert!(!parsed.iter().any(|e| e.name == "META-INF/OLD.SF"));
        let pak_entry = parsed.iter().find(|e| e.name == "assets/game.bbpak").unwrap();
        assert_eq!(pak_entry.data, pak_bytes);
        assert!(parsed.iter().any(|e| e.name == "assets/bbe_export_meta.json"));
        assert!(parsed.iter().any(|e| e.name == "lib/arm64-v8a/libbbe_android.so"));

        // Test Windows template exporter
        let tpl_exe = root.join("bbe-windows-template.exe");
        std::fs::write(&tpl_exe, b"MZ_DUMMY_EXE").unwrap();
        let win_out = root.join("exports/HotelHorror-win64");
        let win_rep = export_windows_bundle_from_template(&tpl_exe, pak_bytes, &spec, &win_out)
            .expect("export Windows bundle");
        assert!(win_rep.output_path.is_file());
        assert!(win_out.join("game.bbpak").is_file());

        // Test Gradle scaffold exporter
        let gradle_out = root.join("exports/HotelHorror-gradle");
        let _ = export_android_gradle_project(pak_bytes, &spec, &gradle_out)
            .expect("export Gradle project");
        assert!(gradle_out.join("app/src/main/assets/game.bbpak").is_file());
        assert!(gradle_out.join("app/src/main/AndroidManifest.xml").is_file());
        assert!(gradle_out.join("app/build.gradle.kts").is_file());

        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn signed_apk_export_creates_unique_keys_per_project_and_verifies_v2_signature() {
        let root = std::env::temp_dir().join(format!(
            "bbe_signed_apk_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let vault_dir = root.join("Documents/BludosBittenKeys");
        std::fs::create_dir_all(&root).unwrap();

        let tpl_entries = vec![
            make_stored_zip_entry("AndroidManifest.xml", b"AXML_DUMMY".to_vec()),
            make_stored_zip_entry("classes.dex", b"dex\n035\0".to_vec()),
        ];
        let tpl_apk = root.join("bbe-android-template.apk");
        std::fs::write(&tpl_apk, write_aligned_zip(&tpl_entries)).unwrap();

        let spec_a = ExportBuildSpec {
            app_name: "HotelHorror".to_string(),
            package_id: "com.bludosdev.hotel_horror".to_string(),
            version_code: 1,
            version_name: "1.0.0".to_string(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            orientation: "Landscape".to_string(),
            renderer_preference: "Vulkan".to_string(),
            target_fps: 60,
            use_gradle: false,
        };
        let spec_b = ExportBuildSpec {
            app_name: "NeonDrift".to_string(),
            package_id: "com.bludosdev.neon_drift".to_string(),
            version_code: 1,
            version_name: "1.0.0".to_string(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            orientation: "Landscape".to_string(),
            renderer_preference: "Vulkan".to_string(),
            target_fps: 60,
            use_gradle: false,
        };

        let apk_a = root.join("exports/hotel.apk");
        let apk_b = root.join("exports/neon.apk");
        let rep_a = export_android_apk_from_template_signed(
            &tpl_apk,
            b"BBPK_GAME_A",
            &spec_a,
            &apk_a,
            &vault_dir,
            true,
        )
        .expect("signed APK A");
        let rep_b = export_android_apk_from_template_signed(
            &tpl_apk,
            b"BBPK_GAME_B",
            &spec_b,
            &apk_b,
            &vault_dir,
            true,
        )
        .expect("signed APK B");

        let fp_a = rep_a.signing_fingerprint.clone().expect("fingerprint A");
        let fp_b = rep_b.signing_fingerprint.clone().expect("fingerprint B");
        assert_ne!(fp_a, fp_b, "Each exported APK must have its own unique signing key");

        let bytes_a = std::fs::read(&apk_a).unwrap();
        let bytes_b = std::fs::read(&apk_b).unwrap();
        let ver_a = crate::signing::verify_apk_v2(&bytes_a).expect("verify APK A");
        let ver_b = crate::signing::verify_apk_v2(&bytes_b).expect("verify APK B");
        assert_eq!(ver_a.sha256_fingerprint, fp_a);
        assert_eq!(ver_b.sha256_fingerprint, fp_b);

        let apk_a2 = root.join("exports/hotel_v2.apk");
        let rep_a2 = export_android_apk_from_template_signed(
            &tpl_apk,
            b"BBPK_GAME_A_V2",
            &spec_a,
            &apk_a2,
            &vault_dir,
            true,
        )
        .expect("signed APK A v2");
        assert_eq!(rep_a2.signing_fingerprint.as_deref(), Some(fp_a.as_str()));

        let rotated = crate::signing::rotate_project_signing_key(
            &vault_dir,
            &spec_a.package_id,
            &spec_a.app_name,
            None,
            true,
        )
        .expect("rotate key");
        assert_ne!(rotated.info.sha256_fingerprint, fp_a);
        let has_backup = std::fs::read_dir(&vault_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .any(|e| e.file_name().to_string_lossy().contains(".bbkey.bak."));
        assert!(has_backup, "Rotating key must back up previous key file");

        let _ = std::fs::remove_dir_all(&root);
    }
}
