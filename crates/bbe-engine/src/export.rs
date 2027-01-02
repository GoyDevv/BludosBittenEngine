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
    LinuxTarGz,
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
    #[serde(default)]
    pub custom_icon_path: Option<String>,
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


// ============================================================================
// Android Binary XML (AXML) Manifest Patcher (RFC-clean pure Rust)
// ============================================================================

const RES_STRING_POOL_TYPE: u16 = 0x0001;
const RES_TABLE_TYPE: u16 = 0x0002;
const RES_XML_TYPE: u16 = 0x0003;
const RES_XML_START_ELEMENT_TYPE: u16 = 0x0102;
const RES_XML_RESOURCE_MAP_TYPE: u16 = 0x0180;
const AXML_SORTED_FLAG: u32 = 0x0001;
const AXML_UTF8_FLAG: u32 = 0x0100;
const ATTR_TYPE_STRING: u8 = 0x03;
const ATTR_TYPE_INT_DEC: u8 = 0x10;
const ATTR_TYPE_INT_HEX: u8 = 0x11;

const ANDROID_ATTR_LABEL: u32 = 0x0101_0001;
const ANDROID_ATTR_NAME: u32 = 0x0101_0003;
const ANDROID_ATTR_AUTHORITIES: u32 = 0x0101_0018;
const ANDROID_ATTR_SCREEN_ORIENTATION: u32 = 0x0101_001e;
const ANDROID_ATTR_VERSION_CODE: u32 = 0x0101_021b;
const ANDROID_ATTR_VERSION_NAME: u32 = 0x0101_021c;

/// Maps a user-facing orientation name to Android's `ActivityInfo.SCREEN_ORIENTATION_*` constant.
pub fn android_screen_orientation_code(orientation: &str) -> Option<i32> {
    let norm: String = orientation
        .trim()
        .chars()
        .filter(|c| !matches!(c, '_' | '-' | ' '))
        .map(|c| c.to_ascii_lowercase())
        .collect();
    match norm.as_str() {
        "landscape" | "sensorlandscape" => Some(6),      // SCREEN_ORIENTATION_SENSOR_LANDSCAPE
        "landscapelocked" | "fixedlandscape" => Some(0), // SCREEN_ORIENTATION_LANDSCAPE
        "portrait" | "sensorportrait" => Some(7),        // SCREEN_ORIENTATION_SENSOR_PORTRAIT
        "portraitlocked" | "fixedportrait" => Some(1),   // SCREEN_ORIENTATION_PORTRAIT
        "auto" | "fullsensor" | "sensor" => Some(10),    // SCREEN_ORIENTATION_FULL_SENSOR
        "unspecified" => Some(-1),                       // SCREEN_ORIENTATION_UNSPECIFIED
        "user" => Some(2),                               // SCREEN_ORIENTATION_USER
        "reverselandscape" => Some(8),                   // SCREEN_ORIENTATION_REVERSE_LANDSCAPE
        "reverseportrait" => Some(9),                    // SCREEN_ORIENTATION_REVERSE_PORTRAIT
        "locked" => Some(14),                            // SCREEN_ORIENTATION_LOCKED
        _ => None,
    }
}

/// Maps a user-facing orientation name to the `android:screenOrientation` XML attribute value.
pub fn android_screen_orientation_xml_name(orientation: &str) -> &'static str {
    match android_screen_orientation_code(orientation) {
        Some(0) => "landscape",
        Some(1) => "portrait",
        Some(2) => "user",
        Some(6) => "sensorLandscape",
        Some(7) => "sensorPortrait",
        Some(8) => "reverseLandscape",
        Some(9) => "reversePortrait",
        Some(10) => "fullSensor",
        Some(14) => "locked",
        Some(-1) => "unspecified",
        _ => "sensorLandscape",
    }
}

fn axml_u16(b: &[u8], off: usize) -> Result<u16, String> {
    b.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| format!("AXML truncated u16 at offset {off}"))
}

fn axml_u32(b: &[u8], off: usize) -> Result<u32, String> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| format!("AXML truncated u32 at offset {off}"))
}

fn axml_i32(b: &[u8], off: usize) -> Result<i32, String> {
    Ok(axml_u32(b, off)? as i32)
}

fn decode_utf8_len(data: &[u8], pos: &mut usize) -> Result<usize, String> {
    let b0 = *data.get(*pos).ok_or_else(|| "AXML truncated UTF-8 length".to_string())?;
    *pos += 1;
    if (b0 & 0x80) == 0 {
        Ok(b0 as usize)
    } else {
        let b1 = *data.get(*pos).ok_or_else(|| "AXML truncated UTF-8 length2".to_string())?;
        *pos += 1;
        Ok((((b0 & 0x7F) as usize) << 8) | (b1 as usize))
    }
}

fn encode_utf8_len(out: &mut Vec<u8>, len: usize) {
    if len < 0x80 {
        out.push(len as u8);
    } else {
        out.push(((len >> 8) as u8) | 0x80);
        out.push((len & 0xFF) as u8);
    }
}

fn decode_utf16_len(data: &[u8], pos: &mut usize) -> Result<usize, String> {
    let w0 = axml_u16(data, *pos)?;
    *pos += 2;
    if (w0 & 0x8000) == 0 {
        Ok(w0 as usize)
    } else {
        let w1 = axml_u16(data, *pos)?;
        *pos += 2;
        Ok((((w0 & 0x7FFF) as usize) << 16) | (w1 as usize))
    }
}

fn encode_utf16_len(out: &mut Vec<u8>, len: usize) {
    if len < 0x8000 {
        out.extend_from_slice(&(len as u16).to_le_bytes());
    } else {
        let hi = ((len >> 16) as u16) | 0x8000;
        let lo = (len & 0xFFFF) as u16;
        out.extend_from_slice(&hi.to_le_bytes());
        out.extend_from_slice(&lo.to_le_bytes());
    }
}

fn decode_axml_string(data: &[u8], offset: usize, is_utf8: bool) -> Result<String, String> {
    let mut pos = offset;
    if is_utf8 {
        let _utf16_len = decode_utf8_len(data, &mut pos)?;
        let byte_len = decode_utf8_len(data, &mut pos)?;
        let slice = data
            .get(pos..pos + byte_len)
            .ok_or_else(|| "AXML UTF-8 string out of bounds".to_string())?;
        Ok(String::from_utf8_lossy(slice).into_owned())
    } else {
        let char_len = decode_utf16_len(data, &mut pos)?;
        let byte_len = char_len.saturating_mul(2);
        let slice = data
            .get(pos..pos + byte_len)
            .ok_or_else(|| "AXML UTF-16 string out of bounds".to_string())?;
        let mut units = Vec::with_capacity(char_len);
        for chunk in slice.chunks_exact(2) {
            units.push(u16::from_le_bytes([chunk[0], chunk[1]]));
        }
        Ok(String::from_utf16_lossy(&units))
    }
}

fn encode_axml_string(out: &mut Vec<u8>, s: &str, is_utf8: bool) {
    if is_utf8 {
        let utf16_len = s.encode_utf16().count();
        let bytes = s.as_bytes();
        encode_utf8_len(out, utf16_len);
        encode_utf8_len(out, bytes.len());
        out.extend_from_slice(bytes);
        out.push(0);
    } else {
        let units: Vec<u16> = s.encode_utf16().collect();
        encode_utf16_len(out, units.len());
        for u in units {
            out.extend_from_slice(&u.to_le_bytes());
        }
        out.extend_from_slice(&0u16.to_le_bytes());
    }
}

/// Patches a compiled Android Binary XML (`AndroidManifest.xml`) in place for standalone APK export:
/// - `<manifest package="...">` -> `spec.package_id`
/// - `<manifest android:versionCode="...">` -> `spec.version_code`
/// - `<manifest android:versionName="...">` -> `spec.version_name`
/// - `<application android:label="...">` -> `spec.app_name` (works for both literal & `@string/` refs)
/// - `<provider android:authorities="<old_pkg>.*">` -> `<spec.package_id>.*`
/// - `<permission>` / `<uses-permission android:name="<old_pkg>.*">` -> `<spec.package_id>.*`
///
/// Activity/Service/Receiver class names (e.g. `com.bludosdev.bbe.MainActivity`) are never rewritten,
/// so the compiled Kotlin classes in `classes.dex` remain directly launchable under the new package ID.
pub fn patch_android_binary_manifest(
    axml: &[u8],
    spec: &ExportBuildSpec,
) -> Result<Vec<u8>, String> {
    if axml.len() < 8 {
        return Ok(axml.to_vec());
    }
    let root_type = axml_u16(axml, 0)?;
    let root_hdr_size = axml_u16(axml, 2)? as usize;
    if root_type != RES_XML_TYPE || root_hdr_size < 8 || root_hdr_size > axml.len() {
        // Non-binary placeholder manifest (e.g. synthetic test fixture) — leave untouched.
        return Ok(axml.to_vec());
    }

    let sp_offset = root_hdr_size;
    if sp_offset + 28 > axml.len() || axml_u16(axml, sp_offset)? != RES_STRING_POOL_TYPE {
        return Err("AXML missing leading string pool chunk".to_string());
    }
    let sp_hdr_size = axml_u16(axml, sp_offset + 2)? as usize;
    let sp_chunk_size = axml_u32(axml, sp_offset + 4)? as usize;
    if sp_hdr_size < 28 || sp_offset + sp_chunk_size > axml.len() {
        return Err("AXML string pool chunk header out of bounds".to_string());
    }
    let sp_chunk = &axml[sp_offset..sp_offset + sp_chunk_size];
    let string_count = axml_u32(sp_chunk, 8)? as usize;
    let style_count = axml_u32(sp_chunk, 12)? as usize;
    let sp_flags = axml_u32(sp_chunk, 16)?;
    let strings_start = axml_u32(sp_chunk, 20)? as usize;
    let styles_start = axml_u32(sp_chunk, 24)? as usize;
    let is_utf8 = (sp_flags & AXML_UTF8_FLAG) != 0;

    let mut strings = Vec::with_capacity(string_count + 8);
    let strings_end = if style_count > 0 && styles_start >= strings_start {
        styles_start.min(sp_chunk.len())
    } else {
        sp_chunk.len()
    };
    if strings_start > strings_end {
        return Err("AXML string pool strings_start invalid".to_string());
    }
    let strings_blob = &sp_chunk[strings_start..strings_end];
    for i in 0..string_count {
        let rel_off = axml_u32(sp_chunk, sp_hdr_size + i * 4)? as usize;
        strings.push(decode_axml_string(strings_blob, rel_off, is_utf8)?);
    }

    let style_offsets_start = sp_hdr_size + string_count * 4;
    let style_offsets_end = style_offsets_start + style_count * 4;
    let style_offsets_raw = if style_count > 0 && style_offsets_end <= sp_chunk.len() {
        &sp_chunk[style_offsets_start..style_offsets_end]
    } else {
        &[]
    };
    let styles_raw = if style_count > 0 && styles_start > 0 && styles_start <= sp_chunk.len() {
        &sp_chunk[styles_start..]
    } else {
        &[]
    };

    // Copy remaining chunks (resource map + XML element stream) into a mutable buffer
    let rest_start = sp_offset + sp_chunk_size;
    let mut rest = axml[rest_start..].to_vec();

    // First pass over rest: locate RES_XML_RESOURCE_MAP_TYPE and detect original package ID
    let mut res_map: Vec<u32> = Vec::new();
    let mut old_package_id: Option<String> = None;
    {
        let mut cursor = 0usize;
        while cursor + 8 <= rest.len() {
            let ctype = axml_u16(&rest, cursor)?;
            let chdr = axml_u16(&rest, cursor + 2)? as usize;
            let csize = axml_u32(&rest, cursor + 4)? as usize;
            if csize < 8 || cursor + csize > rest.len() {
                break;
            }
            if ctype == RES_XML_RESOURCE_MAP_TYPE && chdr <= csize {
                let count = (csize - chdr) / 4;
                res_map.reserve(count);
                for i in 0..count {
                    res_map.push(axml_u32(&rest, cursor + chdr + i * 4)?);
                }
            } else if ctype == RES_XML_START_ELEMENT_TYPE && cursor + 36 <= rest.len() {
                let elem_name_idx = axml_i32(&rest, cursor + 20)?;
                let elem_name = usize::try_from(elem_name_idx)
                    .ok()
                    .and_then(|i| strings.get(i))
                    .map(|s| s.as_str())
                    .unwrap_or("");
                if elem_name == "manifest" {
                    let attr_start = axml_u16(&rest, cursor + 24)? as usize;
                    let attr_size = axml_u16(&rest, cursor + 26)? as usize;
                    let attr_count = axml_u16(&rest, cursor + 28)? as usize;
                    let attrs_base = cursor + 16 + attr_start;
                    for a in 0..attr_count {
                        let aoff = attrs_base + a * attr_size;
                        if aoff + 20 > cursor + csize {
                            break;
                        }
                        let aname_idx = axml_i32(&rest, aoff + 4)?;
                        let aname = usize::try_from(aname_idx)
                            .ok()
                            .and_then(|i| strings.get(i))
                            .map(|s| s.as_str())
                            .unwrap_or("");
                        if aname == "package" {
                            let dtype = rest[aoff + 15];
                            let dval = axml_u32(&rest, aoff + 16)? as usize;
                            if dtype == ATTR_TYPE_STRING {
                                if let Some(pkg) = strings.get(dval) {
                                    old_package_id = Some(pkg.clone());
                                }
                            }
                        }
                    }
                }
            }
            cursor += csize;
        }
    }

    let old_pkg_prefix = old_package_id
        .as_deref()
        .filter(|s| !s.is_empty())
        .map(|s| format!("{s}."));

    fn push_str(strings: &mut Vec<String>, val: String) -> u32 {
        let idx = strings.len() as u32;
        strings.push(val);
        idx
    }

    // Second pass: patch target attributes in place (pointing string attributes at appended indices
    // so existing string pool indices, resource map indices, and style indices remain untouched).
    let mut cursor = 0usize;
    while cursor + 8 <= rest.len() {
        let ctype = axml_u16(&rest, cursor)?;
        let csize = axml_u32(&rest, cursor + 4)? as usize;
        if csize < 8 || cursor + csize > rest.len() {
            break;
        }
        if ctype == RES_XML_START_ELEMENT_TYPE && cursor + 36 <= rest.len() {
            let elem_name_idx = axml_i32(&rest, cursor + 20)?;
            let elem_name = usize::try_from(elem_name_idx)
                .ok()
                .and_then(|i| strings.get(i))
                .cloned()
                .unwrap_or_default();
            let attr_start = axml_u16(&rest, cursor + 24)? as usize;
            let attr_size = axml_u16(&rest, cursor + 26)? as usize;
            let attr_count = axml_u16(&rest, cursor + 28)? as usize;
            let attrs_base = cursor + 16 + attr_start;

            for a in 0..attr_count {
                let aoff = attrs_base + a * attr_size;
                if aoff + 20 > cursor + csize {
                    break;
                }
                let aname_idx = axml_i32(&rest, aoff + 4)?;
                let aname_u = usize::try_from(aname_idx).ok();
                let res_id = aname_u.and_then(|i| res_map.get(i).copied()).unwrap_or(0);
                let aname = aname_u
                    .and_then(|i| strings.get(i))
                    .cloned()
                    .unwrap_or_default();
                let dtype = rest[aoff + 15];
                let dval = axml_u32(&rest, aoff + 16)?;

                if elem_name == "manifest" {
                    if aname == "package" && !spec.package_id.is_empty() {
                        let new_idx = push_str(&mut strings, spec.package_id.clone());
                        rest[aoff + 8..aoff + 12].copy_from_slice(&(new_idx as i32).to_le_bytes());
                        rest[aoff + 15] = ATTR_TYPE_STRING;
                        rest[aoff + 16..aoff + 20].copy_from_slice(&new_idx.to_le_bytes());
                    } else if (res_id == ANDROID_ATTR_VERSION_CODE || aname == "versionCode")
                        && (dtype == ATTR_TYPE_INT_DEC || dtype == ATTR_TYPE_INT_HEX)
                    {
                        rest[aoff + 16..aoff + 20].copy_from_slice(&spec.version_code.to_le_bytes());
                    } else if (res_id == ANDROID_ATTR_VERSION_NAME || aname == "versionName")
                        && !spec.version_name.is_empty()
                    {
                        let new_idx = push_str(&mut strings, spec.version_name.clone());
                        rest[aoff + 8..aoff + 12].copy_from_slice(&(new_idx as i32).to_le_bytes());
                        rest[aoff + 15] = ATTR_TYPE_STRING;
                        rest[aoff + 16..aoff + 20].copy_from_slice(&new_idx.to_le_bytes());
                    }
                } else if elem_name == "application"
                    && (res_id == ANDROID_ATTR_LABEL || aname == "label")
                    && !spec.app_name.is_empty()
                {
                    let new_idx = push_str(&mut strings, spec.app_name.clone());
                    rest[aoff + 8..aoff + 12].copy_from_slice(&(new_idx as i32).to_le_bytes());
                    rest[aoff + 15] = ATTR_TYPE_STRING;
                    rest[aoff + 16..aoff + 20].copy_from_slice(&new_idx.to_le_bytes());
                } else if elem_name == "provider"
                    && (res_id == ANDROID_ATTR_AUTHORITIES || aname == "authorities")
                    && dtype == ATTR_TYPE_STRING
                {
                    if let Some(new_auth) = old_pkg_prefix.as_deref().and_then(|prefix| {
                        strings
                            .get(dval as usize)
                            .and_then(|cur| cur.strip_prefix(prefix))
                            .map(|suffix| format!("{}.{}", spec.package_id, suffix))
                    }) {
                        let new_idx = push_str(&mut strings, new_auth);
                        rest[aoff + 8..aoff + 12]
                            .copy_from_slice(&(new_idx as i32).to_le_bytes());
                        rest[aoff + 16..aoff + 20].copy_from_slice(&new_idx.to_le_bytes());
                    }
                } else if (elem_name == "permission" || elem_name == "uses-permission")
                    && (res_id == ANDROID_ATTR_NAME || aname == "name")
                    && dtype == ATTR_TYPE_STRING
                {
                    if let Some(new_perm) = old_pkg_prefix.as_deref().and_then(|prefix| {
                        strings
                            .get(dval as usize)
                            .and_then(|cur| cur.strip_prefix(prefix))
                            .map(|suffix| format!("{}.{}", spec.package_id, suffix))
                    }) {
                        let new_idx = push_str(&mut strings, new_perm);
                        rest[aoff + 8..aoff + 12]
                            .copy_from_slice(&(new_idx as i32).to_le_bytes());
                        rest[aoff + 16..aoff + 20].copy_from_slice(&new_idx.to_le_bytes());
                    }
                } else if elem_name == "activity"
                    && (res_id == ANDROID_ATTR_SCREEN_ORIENTATION || aname == "screenOrientation")
                    && (dtype == ATTR_TYPE_INT_DEC || dtype == ATTR_TYPE_INT_HEX)
                {
                    if let Some(code) = android_screen_orientation_code(&spec.orientation) {
                        rest[aoff + 8..aoff + 12].copy_from_slice(&(-1i32).to_le_bytes());
                        rest[aoff + 16..aoff + 20].copy_from_slice(&(code as u32).to_le_bytes());
                    }
                }
            }
        }
        cursor += csize;
    }

    // Rebuild RES_STRING_POOL_TYPE chunk
    let mut new_offsets: Vec<u32> = Vec::with_capacity(strings.len());
    let mut new_strings_blob: Vec<u8> = Vec::with_capacity(strings_blob.len() + 256);
    for s in &strings {
        new_offsets.push(new_strings_blob.len() as u32);
        encode_axml_string(&mut new_strings_blob, s, is_utf8);
    }
    while (new_strings_blob.len() % 4) != 0 {
        new_strings_blob.push(0);
    }

    let new_sp_hdr_size: u16 = 28;
    let new_strings_start =
        (new_sp_hdr_size as usize) + new_offsets.len() * 4 + style_offsets_raw.len();
    let new_styles_start = if style_count > 0 && !styles_raw.is_empty() {
        new_strings_start + new_strings_blob.len()
    } else {
        0
    };
    let mut new_sp_chunk = Vec::with_capacity(
        new_strings_start + new_strings_blob.len() + styles_raw.len(),
    );
    let new_sp_size =
        (new_strings_start + new_strings_blob.len() + styles_raw.len()) as u32;
    let new_sp_flags = sp_flags & !AXML_SORTED_FLAG;

    new_sp_chunk.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_hdr_size.to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_size.to_le_bytes());
    new_sp_chunk.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&(style_count as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_flags.to_le_bytes());
    new_sp_chunk.extend_from_slice(&(new_strings_start as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&(new_styles_start as u32).to_le_bytes());
    for off in &new_offsets {
        new_sp_chunk.extend_from_slice(&off.to_le_bytes());
    }
    new_sp_chunk.extend_from_slice(style_offsets_raw);
    new_sp_chunk.extend_from_slice(&new_strings_blob);
    new_sp_chunk.extend_from_slice(styles_raw);

    let total_size = (root_hdr_size + new_sp_chunk.len() + rest.len()) as u32;
    let mut out = Vec::with_capacity(total_size as usize);
    out.extend_from_slice(&axml[..root_hdr_size]);
    out[4..8].copy_from_slice(&total_size.to_le_bytes());
    out.extend_from_slice(&new_sp_chunk);
    out.extend_from_slice(&rest);
    Ok(out)
}

fn patch_manifest_zip_entry(entry: &mut RawZipEntry, spec: &ExportBuildSpec) -> Result<(), String> {
    use std::io::{Read, Write};
    let raw_xml = match entry.method {
        0 => entry.data.clone(),
        8 => {
            let mut decoder = flate2::read::DeflateDecoder::new(entry.data.as_slice());
            let mut buf = Vec::with_capacity(entry.uncomp_size as usize);
            decoder
                .read_to_end(&mut buf)
                .map_err(|e| format!("failed to inflate template AndroidManifest.xml: {e}"))?;
            buf
        }
        other => {
            return Err(format!(
                "unsupported compression method {other} on template AndroidManifest.xml"
            ));
        }
    };

    let patched = patch_android_binary_manifest(&raw_xml, spec)?;
    let crc = zip_crc32(&patched);
    let uncomp_len = patched.len() as u32;

    if entry.method == 8 {
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        encoder
            .write_all(&patched)
            .map_err(|e| format!("failed to deflate patched AndroidManifest.xml: {e}"))?;
        let deflated = encoder
            .finish()
            .map_err(|e| format!("failed to finish deflating AndroidManifest.xml: {e}"))?;
        entry.comp_size = deflated.len() as u32;
        entry.uncomp_size = uncomp_len;
        entry.crc32 = crc;
        entry.flags &= !0x0008;
        entry.data = deflated;
    } else {
        entry.comp_size = uncomp_len;
        entry.uncomp_size = uncomp_len;
        entry.crc32 = crc;
        entry.flags &= !0x0008;
        entry.data = patched;
    }
    Ok(())
}

/// Validates raw PNG icon bytes (PNG magic, IHDR dimensions 1..=4096, <= 8 MiB).
pub fn validate_png_icon_bytes(bytes: &[u8]) -> Result<(u32, u32), String> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    const MAX_ICON_BYTES: usize = 8 * 1024 * 1024;
    if bytes.len() < 24 || &bytes[..8] != PNG_SIG {
        return Err("custom app icon must be a valid PNG file".to_string());
    }
    if bytes.len() > MAX_ICON_BYTES {
        return Err(format!(
            "custom app icon is too large ({} bytes; max 8 MiB)",
            bytes.len()
        ));
    }
    let ihdr_len = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
    if ihdr_len < 13 || &bytes[12..16] != b"IHDR" {
        return Err("custom app icon PNG is missing a valid IHDR chunk".to_string());
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err(format!(
            "custom app icon PNG dimensions {width}x{height} out of supported range (1..=4096)"
        ));
    }
    Ok((width, height))
}

/// Rewrites adaptive icon XML paths (`res/mipmap-anydpi*/ic_launcher*.xml`) inside Android's
/// compiled `resources.arsc` global string pool to point at the replaced PNG launcher icons so
/// Android 8+ / 11+ devices display the custom PNG icon instead of the template's vector adaptive icon.
///
/// String pool indices remain unchanged, so all `ResTable_package` entries remain valid.
pub fn patch_resources_arsc_icon_paths(
    arsc: &[u8],
    fallback_icon_path: &str,
    fallback_round_path: Option<&str>,
) -> Result<(Vec<u8>, bool), String> {
    if arsc.len() < 12 {
        return Ok((arsc.to_vec(), false));
    }
    let root_type = axml_u16(arsc, 0)?;
    let root_hdr_size = axml_u16(arsc, 2)? as usize;
    if root_type != RES_TABLE_TYPE || root_hdr_size < 12 || root_hdr_size > arsc.len() {
        return Ok((arsc.to_vec(), false));
    }
    let sp_offset = root_hdr_size;
    if sp_offset + 28 > arsc.len() || axml_u16(arsc, sp_offset)? != RES_STRING_POOL_TYPE {
        return Err("resources.arsc missing global string pool chunk".to_string());
    }
    let sp_hdr_size = axml_u16(arsc, sp_offset + 2)? as usize;
    let sp_chunk_size = axml_u32(arsc, sp_offset + 4)? as usize;
    if sp_hdr_size < 28 || sp_offset + sp_chunk_size > arsc.len() {
        return Err("resources.arsc global string pool out of bounds".to_string());
    }
    let sp_chunk = &arsc[sp_offset..sp_offset + sp_chunk_size];
    let string_count = axml_u32(sp_chunk, 8)? as usize;
    let style_count = axml_u32(sp_chunk, 12)? as usize;
    let sp_flags = axml_u32(sp_chunk, 16)?;
    let strings_start = axml_u32(sp_chunk, 20)? as usize;
    let styles_start = axml_u32(sp_chunk, 24)? as usize;
    let is_utf8 = (sp_flags & AXML_UTF8_FLAG) != 0;

    let strings_end = if style_count > 0 && styles_start >= strings_start {
        styles_start.min(sp_chunk.len())
    } else {
        sp_chunk.len()
    };
    if strings_start > strings_end {
        return Err("resources.arsc string pool strings_start invalid".to_string());
    }
    let strings_blob = &sp_chunk[strings_start..strings_end];
    let mut strings = Vec::with_capacity(string_count);
    let mut modified = false;
    let round_target = fallback_round_path.unwrap_or(fallback_icon_path);
    for i in 0..string_count {
        let rel_off = axml_u32(sp_chunk, sp_hdr_size + i * 4)? as usize;
        let mut s = decode_axml_string(strings_blob, rel_off, is_utf8)?;
        if s.starts_with("res/mipmap-anydpi") && s.ends_with("/ic_launcher.xml") {
            s = fallback_icon_path.to_string();
            modified = true;
        } else if s.starts_with("res/mipmap-anydpi") && s.ends_with("/ic_launcher_round.xml") {
            s = round_target.to_string();
            modified = true;
        }
        strings.push(s);
    }
    if !modified {
        return Ok((arsc.to_vec(), false));
    }

    let style_offsets_start = sp_hdr_size + string_count * 4;
    let style_offsets_end = style_offsets_start + style_count * 4;
    let style_offsets_raw = if style_count > 0 && style_offsets_end <= sp_chunk.len() {
        &sp_chunk[style_offsets_start..style_offsets_end]
    } else {
        &[]
    };
    let styles_raw = if style_count > 0 && styles_start > 0 && styles_start <= sp_chunk.len() {
        &sp_chunk[styles_start..]
    } else {
        &[]
    };

    let mut new_offsets: Vec<u32> = Vec::with_capacity(strings.len());
    let mut new_strings_blob: Vec<u8> = Vec::with_capacity(strings_blob.len() + 128);
    for s in &strings {
        new_offsets.push(new_strings_blob.len() as u32);
        encode_axml_string(&mut new_strings_blob, s, is_utf8);
    }
    while (new_strings_blob.len() % 4) != 0 {
        new_strings_blob.push(0);
    }

    let new_sp_hdr_size: u16 = 28;
    let new_strings_start =
        (new_sp_hdr_size as usize) + new_offsets.len() * 4 + style_offsets_raw.len();
    let new_styles_start = if style_count > 0 && !styles_raw.is_empty() {
        new_strings_start + new_strings_blob.len()
    } else {
        0
    };
    let new_sp_size =
        (new_strings_start + new_strings_blob.len() + styles_raw.len()) as u32;
    let new_sp_flags = sp_flags & !AXML_SORTED_FLAG;

    let mut new_sp_chunk = Vec::with_capacity(new_sp_size as usize);
    new_sp_chunk.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_hdr_size.to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_size.to_le_bytes());
    new_sp_chunk.extend_from_slice(&(strings.len() as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&(style_count as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&new_sp_flags.to_le_bytes());
    new_sp_chunk.extend_from_slice(&(new_strings_start as u32).to_le_bytes());
    new_sp_chunk.extend_from_slice(&(new_styles_start as u32).to_le_bytes());
    for off in &new_offsets {
        new_sp_chunk.extend_from_slice(&off.to_le_bytes());
    }
    new_sp_chunk.extend_from_slice(style_offsets_raw);
    new_sp_chunk.extend_from_slice(&new_strings_blob);
    new_sp_chunk.extend_from_slice(styles_raw);

    let trailing = &arsc[sp_offset + sp_chunk_size..];
    let total_size = (root_hdr_size + new_sp_chunk.len() + trailing.len()) as u32;
    let mut out = Vec::with_capacity(total_size as usize);
    out.extend_from_slice(&arsc[..root_hdr_size]);
    out[4..8].copy_from_slice(&total_size.to_le_bytes());
    out.extend_from_slice(&new_sp_chunk);
    out.extend_from_slice(trailing);
    Ok((out, true))
}

fn mipmap_density_rank(path: &str) -> u8 {
    if path.contains("xxxhdpi") {
        5
    } else if path.contains("xxhdpi") {
        4
    } else if path.contains("xhdpi") {
        3
    } else if path.contains("hdpi") {
        2
    } else if path.contains("mdpi") {
        1
    } else {
        0
    }
}

fn is_launcher_icon_png(path: &str) -> bool {
    (path.starts_with("res/mipmap") || path.starts_with("res/drawable"))
        && (path.ends_with("/ic_launcher.png") || path.ends_with("/ic_launcher_round.png"))
}

fn apply_custom_apk_icon(entries: &mut Vec<RawZipEntry>, icon_png: &[u8]) -> Result<usize, String> {
    let _ = validate_png_icon_bytes(icon_png)?;
    let crc = zip_crc32(icon_png);
    let len = icon_png.len() as u32;
    let mut replaced = 0usize;
    let mut best_icon: Option<(u8, String)> = None;
    let mut best_round: Option<(u8, String)> = None;

    for entry in entries.iter_mut() {
        if is_launcher_icon_png(&entry.name) {
            entry.method = 0; // STORED (standard for PNGs in APKs)
            entry.flags &= !0x0008;
            entry.crc32 = crc;
            entry.comp_size = len;
            entry.uncomp_size = len;
            entry.data = icon_png.to_vec();
            replaced += 1;

            let rank = mipmap_density_rank(&entry.name);
            if entry.name.ends_with("/ic_launcher_round.png") {
                if best_round.as_ref().is_none_or(|(r, _)| rank >= *r) {
                    best_round = Some((rank, entry.name.clone()));
                }
            } else if best_icon.as_ref().is_none_or(|(r, _)| rank >= *r) {
                best_icon = Some((rank, entry.name.clone()));
            }
        }
    }

    if let Some((_, fallback_icon)) = best_icon {
        let fallback_round = best_round.map(|(_, p)| p);
        let mut arsc_redirected = false;
        for entry in entries.iter_mut() {
            if entry.name == "resources.arsc" {
                use std::io::{Read, Write};
                let raw_arsc = match entry.method {
                    0 => entry.data.clone(),
                    8 => {
                        let mut dec = flate2::read::DeflateDecoder::new(entry.data.as_slice());
                        let mut buf = Vec::with_capacity(entry.uncomp_size as usize);
                        dec.read_to_end(&mut buf)
                            .map_err(|e| format!("failed to inflate resources.arsc: {e}"))?;
                        buf
                    }
                    other => {
                        return Err(format!(
                            "unsupported compression method {other} on template resources.arsc"
                        ));
                    }
                };
                let (patched, changed) = patch_resources_arsc_icon_paths(
                    &raw_arsc,
                    &fallback_icon,
                    fallback_round.as_deref(),
                )?;
                if changed {
                    let arsc_crc = zip_crc32(&patched);
                    let uncomp_len = patched.len() as u32;
                    if entry.method == 8 {
                        let mut enc = flate2::write::DeflateEncoder::new(
                            Vec::new(),
                            flate2::Compression::default(),
                        );
                        enc.write_all(&patched)
                            .map_err(|e| format!("failed to deflate resources.arsc: {e}"))?;
                        let deflated = enc
                            .finish()
                            .map_err(|e| format!("failed to finish deflating resources.arsc: {e}"))?;
                        entry.comp_size = deflated.len() as u32;
                        entry.uncomp_size = uncomp_len;
                        entry.crc32 = arsc_crc;
                        entry.flags &= !0x0008;
                        entry.data = deflated;
                    } else {
                        entry.comp_size = uncomp_len;
                        entry.uncomp_size = uncomp_len;
                        entry.crc32 = arsc_crc;
                        entry.flags &= !0x0008;
                        entry.data = patched;
                    }
                    arsc_redirected = true;
                }
                break;
            }
        }
        if arsc_redirected {
            entries.retain(|e| {
                !(e.name.starts_with("res/mipmap-anydpi")
                    && (e.name.ends_with("/ic_launcher.xml")
                        || e.name.ends_with("/ic_launcher_round.xml")))
            });
        }
    }
    Ok(replaced)
}

/// Packs the unsigned Android APK in memory: patches `AndroidManifest.xml` (package ID, app name,
/// versionCode, versionName, FileProvider authorities & app-scoped permissions), strips template
/// signatures, injects `assets/game.bbpak` + `assets/bbe_export_meta.json`, and preserves
/// 4-byte / 16 KB `.so` alignment.
fn pack_android_apk_bytes(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
) -> Result<(Vec<u8>, usize), String> {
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

    // Patch AndroidManifest.xml so exported games install side-by-side with Studio
    // under their own package_id, app_name, version_code, version_name, and provider authorities.
    for entry in &mut entries {
        if entry.name == "AndroidManifest.xml" {
            patch_manifest_zip_entry(entry, spec)?;
            break;
        }
    }

    // Replace launcher PNG icons & redirect adaptive icon XML paths when a custom PNG icon is set.
    if let Some(icon_path) = spec
        .custom_icon_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let icon_bytes = std::fs::read(icon_path)
            .map_err(|e| format!("failed to read custom app icon '{icon_path}': {e}"))?;
        let _ = apply_custom_apk_icon(&mut entries, &icon_bytes)?;
    }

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

    let entries_written = entries.len();
    let apk_bytes = write_aligned_zip(&entries);
    Ok((apk_bytes, entries_written))
}

/// Fast ~5s Android APK exporter (no Gradle required):
/// Takes a prebuilt `bbe-android-template.apk`, patches `AndroidManifest.xml` for the target
/// `package_id`/`app_name`/`versionCode`/`versionName`/authorities, strips template signatures,
/// injects `assets/game.bbpak` + `assets/bbe_export_meta.json`, preserves 16KB `.so` alignment,
/// and writes the finished APK into `<output_apk_path>`.
pub fn export_android_apk_from_template(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk_path: &std::path::Path,
) -> Result<PlatformExportReport, String> {
    let (apk_bytes, entries_written) = pack_android_apk_bytes(template_apk_path, pak_bytes, spec)?;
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
        entries_written,
        signing_fingerprint: None,
        signing_key_vault_path: None,
    })
}

/// Fast signed Android APK exporter (single-write in-memory pipeline):
/// Patches `AndroidManifest.xml`, packs `assets/game.bbpak` + metadata into the template APK in
/// memory with 16 KB `.so` alignment, loads or generates a unique per-project ECDSA P-256 signing
/// key stored in `key_vault_dir` (outside app-private data), signs the APK using **Android APK
/// Signature Scheme v2**, cryptographically verifies the v2 signature, and writes the signed APK
/// once to `output_apk_path`.
pub fn export_android_apk_from_template_signed(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk_path: &std::path::Path,
    key_vault_dir: &std::path::Path,
    stored_outside_app_data: bool,
) -> Result<PlatformExportReport, String> {
    export_android_apk_from_template_signed_as(
        template_apk_path,
        pak_bytes,
        spec,
        output_apk_path,
        key_vault_dir,
        stored_outside_app_data,
        &spec.package_id,
        &spec.app_name,
        None,
    )
}

pub fn export_android_apk_from_template_signed_as(
    template_apk_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_apk_path: &std::path::Path,
    key_vault_dir: &std::path::Path,
    stored_outside_app_data: bool,
    signing_package_id: &str,
    signing_app_name: &str,
    signing_passphrase: Option<&str>,
) -> Result<PlatformExportReport, String> {
    let (unsigned_apk, entries_written) =
        pack_android_apk_bytes(template_apk_path, pak_bytes, spec)?;
    let (key, _created) = crate::signing::ensure_project_signing_key(
        key_vault_dir,
        signing_package_id,
        signing_app_name,
        signing_passphrase,
        stored_outside_app_data,
    )?;
    let signed_apk = crate::signing::sign_apk_v2(&unsigned_apk, &key)?;
    let verified = crate::signing::verify_apk_v2(&signed_apk)?;
    if let Some(parent) = output_apk_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("failed to create exports dir: {e}"))?;
    }
    std::fs::write(output_apk_path, &signed_apk)
        .map_err(|e| format!("failed to write v2-signed APK: {e}"))?;

    Ok(PlatformExportReport {
        target: ExportTarget::AndroidApk,
        output_path: output_apk_path.to_path_buf(),
        pak_bytes: pak_bytes.len(),
        total_bytes: signed_apk.len() as u64,
        entries_written,
        signing_fingerprint: Some(verified.sha256_fingerprint),
        signing_key_vault_path: Some(key.info.vault_file_path.clone()),
    })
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
    let mut icon_attr = String::new();
    let mut extra_entries = 0usize;
    if let Some(icon_path) = spec
        .custom_icon_path
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        let icon_bytes = std::fs::read(icon_path)
            .map_err(|e| format!("failed to read custom app icon '{icon_path}': {e}"))?;
        let _ = validate_png_icon_bytes(&icon_bytes)?;
        let mipmap_dir = output_dir.join("app/src/main/res/mipmap-xxxhdpi");
        std::fs::create_dir_all(&mipmap_dir)
            .map_err(|e| format!("failed to create Gradle mipmap dir: {e}"))?;
        std::fs::write(mipmap_dir.join("ic_launcher.png"), &icon_bytes)
            .map_err(|e| format!("failed to write Gradle ic_launcher.png: {e}"))?;
        std::fs::write(mipmap_dir.join("ic_launcher_round.png"), &icon_bytes)
            .map_err(|e| format!("failed to write Gradle ic_launcher_round.png: {e}"))?;
        icon_attr = "\n        android:icon=\"@mipmap/ic_launcher\"\n        android:roundIcon=\"@mipmap/ic_launcher_round\"".to_string();
        extra_entries = 2;
    }
    let orientation_xml = android_screen_orientation_xml_name(&spec.orientation);
    let manifest_xml = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="{}">
{}    <application
        android:label="{}"{}
        android:appCategory="game"
        android:extractNativeLibs="false"
        android:theme="@android:style/Theme.DeviceDefault.NoActionBar.Fullscreen">
        <activity
            android:name="com.bludosdev.bbe.MainActivity"
            android:exported="true"
            android:screenOrientation="{}">
            <intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>
        </activity>
    </application>
</manifest>
"#,
        spec.package_id, perms_xml, spec.app_name, icon_attr, orientation_xml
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
        entries_written: 4 + extra_entries,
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

pub fn export_linux_bundle_from_template(
    template_bin_path: &std::path::Path,
    pak_bytes: &[u8],
    spec: &ExportBuildSpec,
    output_dir: &std::path::Path,
) -> Result<PlatformExportReport, String> {
    if !template_bin_path.is_file() {
        return Err(format!(
            "Linux export template not found at '{}'. Place bbe-linux-template next to the editor or in the templates folder.",
            template_bin_path.display()
        ));
    }
    std::fs::create_dir_all(output_dir)
        .map_err(|e| format!("failed to create Linux export dir: {e}"))?;
    let safe_bin: String = spec
        .app_name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
        .collect();
    let bin_name = if safe_bin.is_empty() {
        "BbeGame".to_string()
    } else {
        safe_bin
    };
    let dst_bin = output_dir.join(&bin_name);
    std::fs::copy(template_bin_path, &dst_bin)
        .map_err(|e| format!("failed to copy Linux template binary: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&dst_bin)
            .map_err(|e| format!("failed to stat Linux game binary: {e}"))?
            .permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&dst_bin, perms)
            .map_err(|e| format!("failed to mark Linux game binary executable: {e}"))?;
    }
    std::fs::write(output_dir.join("game.bbpak"), pak_bytes)
        .map_err(|e| format!("failed to write game.bbpak: {e}"))?;
    let meta_json = serde_json::to_string_pretty(spec)
        .map_err(|e| format!("failed to serialize export metadata: {e}"))?;
    std::fs::write(output_dir.join("bbe_export_meta.json"), &meta_json)
        .map_err(|e| format!("failed to write bbe_export_meta.json: {e}"))?;
    let readme = format!(
        "{}\n\nRun ./{} from this folder. Keep game.bbpak next to the executable.\n",
        spec.app_name, bin_name
    );
    std::fs::write(output_dir.join("README.txt"), readme)
        .map_err(|e| format!("failed to write README.txt: {e}"))?;
    let total = dir_total_bytes(output_dir)?;
    Ok(PlatformExportReport {
        target: ExportTarget::LinuxTarGz,
        output_path: dst_bin,
        pak_bytes: pak_bytes.len(),
        total_bytes: total,
        entries_written: 4,
        signing_fingerprint: None,
        signing_key_vault_path: None,
    })
}

fn dir_total_bytes(dir: &std::path::Path) -> Result<u64, String> {
    let mut total = 0u64;
    let walker = std::fs::read_dir(dir).map_err(|e| format!("failed to read export dir: {e}"))?;
    for entry in walker {
        let entry = entry.map_err(|e| format!("failed to read export dir entry: {e}"))?;
        let meta = entry
            .metadata()
            .map_err(|e| format!("failed to stat export file: {e}"))?;
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

pub(crate) fn zip_store_named_files(
    files: &[(String, Vec<u8>)],
) -> Vec<u8> {
    let entries: Vec<RawZipEntry> = files
        .iter()
        .map(|(name, data)| make_stored_zip_entry(name, data.clone()))
        .collect();
    write_aligned_zip(&entries)
}

pub(crate) fn parse_zip_named_entries(zip_bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let entries = parse_zip_entries(zip_bytes)?;
    Ok(entries.into_iter().map(|e| (e.name, e.data)).collect())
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
            custom_icon_path: None,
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
            custom_icon_path: None,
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
            custom_icon_path: None,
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

    fn build_synthetic_axml(is_utf8: bool) -> Vec<u8> {
        let strings: Vec<&str> = vec![
            "label",                                                    // 0 -> 0x01010001
            "name",                                                     // 1 -> 0x01010003
            "authorities",                                              // 2 -> 0x01010018
            "versionCode",                                              // 3 -> 0x0101021b
            "versionName",                                              // 4 -> 0x0101021c
            "screenOrientation",                                        // 5 -> 0x0101001e
            "manifest",                                                 // 6
            "package",                                                  // 6
            "com.bludosdev.bbe",                                        // 7
            "1.0.0",                                                    // 8
            "application",                                              // 9
            "BludosBittenEngine",                                       // 10
            "activity",                                                 // 11
            "com.bludosdev.bbe.MainActivity",                           // 12
            "provider",                                                 // 13
            "com.bludosdev.bbe.fileprovider",                           // 14
            "permission",                                               // 15
            "com.bludosdev.bbe.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION", // 16
        ];
        let mut offsets = Vec::new();
        let mut blob = Vec::new();
        for s in &strings {
            offsets.push(blob.len() as u32);
            encode_axml_string(&mut blob, s, is_utf8);
        }
        while blob.len() % 4 != 0 {
            blob.push(0);
        }
        let sp_hdr: u16 = 28;
        let strings_start = sp_hdr as u32 + (offsets.len() * 4) as u32;
        let sp_size = strings_start + blob.len() as u32;
        let mut sp = Vec::new();
        sp.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        sp.extend_from_slice(&sp_hdr.to_le_bytes());
        sp.extend_from_slice(&sp_size.to_le_bytes());
        sp.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        sp.extend_from_slice(&0u32.to_le_bytes()); // style_count
        sp.extend_from_slice(&(if is_utf8 { AXML_UTF8_FLAG } else { 0 }).to_le_bytes());
        sp.extend_from_slice(&strings_start.to_le_bytes());
        sp.extend_from_slice(&0u32.to_le_bytes()); // styles_start
        for off in &offsets {
            sp.extend_from_slice(&off.to_le_bytes());
        }
        sp.extend_from_slice(&blob);

        let res_ids: [u32; 6] = [
            ANDROID_ATTR_LABEL,
            ANDROID_ATTR_NAME,
            ANDROID_ATTR_AUTHORITIES,
            ANDROID_ATTR_VERSION_CODE,
            ANDROID_ATTR_VERSION_NAME,
            ANDROID_ATTR_SCREEN_ORIENTATION,
        ];
        let mut rmap = Vec::new();
        rmap.extend_from_slice(&RES_XML_RESOURCE_MAP_TYPE.to_le_bytes());
        rmap.extend_from_slice(&8u16.to_le_bytes());
        rmap.extend_from_slice(&(8 + res_ids.len() as u32 * 4).to_le_bytes());
        for id in res_ids {
            rmap.extend_from_slice(&id.to_le_bytes());
        }

        let make_elem = |name_idx: i32, attrs: &[(i32, i32, u8, u32)]| -> Vec<u8> {
            let chunk_size = 36 + attrs.len() * 20;
            let mut c = Vec::with_capacity(chunk_size);
            c.extend_from_slice(&RES_XML_START_ELEMENT_TYPE.to_le_bytes());
            c.extend_from_slice(&16u16.to_le_bytes());
            c.extend_from_slice(&(chunk_size as u32).to_le_bytes());
            c.extend_from_slice(&1u32.to_le_bytes()); // line
            c.extend_from_slice(&(-1i32).to_le_bytes()); // comment
            c.extend_from_slice(&(-1i32).to_le_bytes()); // ns
            c.extend_from_slice(&name_idx.to_le_bytes());
            c.extend_from_slice(&20u16.to_le_bytes()); // attr_start
            c.extend_from_slice(&20u16.to_le_bytes()); // attr_size
            c.extend_from_slice(&(attrs.len() as u16).to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes());
            c.extend_from_slice(&0u16.to_le_bytes());
            for &(aname, raw_val, dtype, data) in attrs {
                c.extend_from_slice(&(-1i32).to_le_bytes());
                c.extend_from_slice(&aname.to_le_bytes());
                c.extend_from_slice(&raw_val.to_le_bytes());
                c.extend_from_slice(&8u16.to_le_bytes());
                c.push(0);
                c.push(dtype);
                c.extend_from_slice(&data.to_le_bytes());
            }
            c
        };

        let mut rest = Vec::new();
        rest.extend_from_slice(&rmap);
        rest.extend_from_slice(&make_elem(
            6, // manifest
            &[
                (7, 8, ATTR_TYPE_STRING, 8),
                (3, -1, ATTR_TYPE_INT_DEC, 1),
                (4, 9, ATTR_TYPE_STRING, 9),
            ],
        ));
        rest.extend_from_slice(&make_elem(10, &[(0, 11, ATTR_TYPE_STRING, 11)])); // application
        rest.extend_from_slice(&make_elem(
            12, // activity
            &[
                (1, 13, ATTR_TYPE_STRING, 13),
                (5, -1, ATTR_TYPE_INT_DEC, 6), // sensorLandscape
            ],
        ));
        rest.extend_from_slice(&make_elem(14, &[(2, 15, ATTR_TYPE_STRING, 15)])); // provider
        rest.extend_from_slice(&make_elem(16, &[(1, 17, ATTR_TYPE_STRING, 17)])); // permission

        let total_size = (8 + sp.len() + rest.len()) as u32;
        let mut out = Vec::with_capacity(total_size as usize);
        out.extend_from_slice(&RES_XML_TYPE.to_le_bytes());
        out.extend_from_slice(&8u16.to_le_bytes());
        out.extend_from_slice(&total_size.to_le_bytes());
        out.extend_from_slice(&sp);
        out.extend_from_slice(&rest);
        out
    }

    #[test]
    fn axml_manifest_patcher_rewrites_identity_and_preserves_activity_class_in_utf8_and_utf16() {
        let spec = ExportBuildSpec {
            app_name: "Rotting Hotel".to_string(),
            package_id: "com.goydevv.rottinghotel".to_string(),
            version_code: 42,
            version_name: "2.3.1".to_string(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            orientation: "Landscape".to_string(),
            renderer_preference: "Vulkan".to_string(),
            target_fps: 60,
            use_gradle: false,
            custom_icon_path: None,
        };

        for is_utf8 in [false, true] {
            let orig = build_synthetic_axml(is_utf8);
            let patched = patch_android_binary_manifest(&orig, &spec).expect("patch AXML");
            assert_eq!(axml_u32(&patched, 4).unwrap() as usize, patched.len());

            // Decode patched string pool
            let sp_size = axml_u32(&patched, 12).unwrap() as usize;
            let sp = &patched[8..8 + sp_size];
            let scount = axml_u32(sp, 8).unwrap() as usize;
            let sflags = axml_u32(sp, 16).unwrap();
            let sstart = axml_u32(sp, 20).unwrap() as usize;
            let utf8 = (sflags & AXML_UTF8_FLAG) != 0;
            let mut decoded = Vec::with_capacity(scount);
            for i in 0..scount {
                let off = axml_u32(sp, 28 + i * 4).unwrap() as usize;
                decoded.push(decode_axml_string(&sp[sstart..], off, utf8).unwrap());
            }

            assert!(decoded.contains(&"com.goydevv.rottinghotel".to_string()));
            assert!(decoded.contains(&"Rotting Hotel".to_string()));
            assert!(decoded.contains(&"2.3.1".to_string()));
            assert!(decoded.contains(&"com.goydevv.rottinghotel.fileprovider".to_string()));
            assert!(decoded.contains(
                &"com.goydevv.rottinghotel.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION".to_string()
            ));
            // Activity class name MUST stay untouched!
            assert!(decoded.contains(&"com.bludosdev.bbe.MainActivity".to_string()));

            // Verify versionCode integer attribute updated to 42 and activity still points to MainActivity
            let rest = &patched[8 + sp_size..];
            let mut cursor = 0usize;
            let mut saw_version_code = false;
            let mut saw_activity_unchanged = false;
            while cursor + 8 <= rest.len() {
                let ctype = axml_u16(rest, cursor).unwrap();
                let csize = axml_u32(rest, cursor + 4).unwrap() as usize;
                if ctype == RES_XML_START_ELEMENT_TYPE {
                    let ename = &decoded[axml_i32(rest, cursor + 20).unwrap() as usize];
                    let acount = axml_u16(rest, cursor + 28).unwrap() as usize;
                    for a in 0..acount {
                        let aoff = cursor + 36 + a * 20;
                        let aname = &decoded[axml_i32(rest, aoff + 4).unwrap() as usize];
                        let dval = axml_u32(rest, aoff + 16).unwrap();
                        if ename == "manifest" && aname == "versionCode" {
                            assert_eq!(dval, 42);
                            saw_version_code = true;
                        }
                        if ename == "activity" && aname == "name" {
                            assert_eq!(decoded[dval as usize], "com.bludosdev.bbe.MainActivity");
                            saw_activity_unchanged = true;
                        }
                    }
                }
                cursor += csize;
            }
            assert!(saw_version_code);
            assert!(saw_activity_unchanged);
        }
    }

    fn build_synthetic_arsc(strings: &[&str], is_utf8: bool) -> Vec<u8> {
        let mut offsets = Vec::new();
        let mut blob = Vec::new();
        for s in strings {
            offsets.push(blob.len() as u32);
            encode_axml_string(&mut blob, s, is_utf8);
        }
        while blob.len() % 4 != 0 {
            blob.push(0);
        }
        let sp_hdr: u16 = 28;
        let strings_start = sp_hdr as u32 + (offsets.len() * 4) as u32;
        let sp_size = strings_start + blob.len() as u32;
        let mut sp = Vec::new();
        sp.extend_from_slice(&RES_STRING_POOL_TYPE.to_le_bytes());
        sp.extend_from_slice(&sp_hdr.to_le_bytes());
        sp.extend_from_slice(&sp_size.to_le_bytes());
        sp.extend_from_slice(&(strings.len() as u32).to_le_bytes());
        sp.extend_from_slice(&0u32.to_le_bytes());
        sp.extend_from_slice(&(if is_utf8 { AXML_UTF8_FLAG } else { 0 }).to_le_bytes());
        sp.extend_from_slice(&strings_start.to_le_bytes());
        sp.extend_from_slice(&0u32.to_le_bytes());
        for off in &offsets {
            sp.extend_from_slice(&off.to_le_bytes());
        }
        sp.extend_from_slice(&blob);

        let dummy_pkg = [0x00u8, 0x02, 0x00, 0x00, 0x08, 0x00, 0x00, 0x00];
        let total_size = (12 + sp.len() + dummy_pkg.len()) as u32;
        let mut out = Vec::with_capacity(total_size as usize);
        out.extend_from_slice(&RES_TABLE_TYPE.to_le_bytes());
        out.extend_from_slice(&12u16.to_le_bytes());
        out.extend_from_slice(&total_size.to_le_bytes());
        out.extend_from_slice(&1u32.to_le_bytes()); // packageCount
        out.extend_from_slice(&sp);
        out.extend_from_slice(&dummy_pkg);
        out
    }

    fn minimal_valid_png_1x1() -> Vec<u8> {
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&64u32.to_be_bytes()); // width
        png.extend_from_slice(&64u32.to_be_bytes()); // height
        png.extend_from_slice(&[8, 6, 0, 0, 0]);     // 8-bit RGBA
        png.extend_from_slice(&0u32.to_be_bytes());  // dummy CRC for header check
        png.extend_from_slice(&0u32.to_be_bytes());
        png.extend_from_slice(b"IEND");
        png.extend_from_slice(&0xAE42_6082u32.to_be_bytes());
        png
    }

    #[test]
    fn axml_manifest_patcher_updates_activity_screen_orientation() {
        for (orientation_str, expected_code) in [
            ("Portrait", 7i32),
            ("Landscape", 6i32),
            ("Auto", 10i32),
            ("Unspecified", -1i32),
        ] {
            let spec = ExportBuildSpec {
                app_name: "OrientGame".to_string(),
                package_id: "com.goydevv.orientgame".to_string(),
                version_code: 2,
                version_name: "1.1.0".to_string(),
                permissions: vec![],
                orientation: orientation_str.to_string(),
                renderer_preference: "Vulkan".to_string(),
                target_fps: 60,
                use_gradle: false,
                custom_icon_path: None,
            };
            for is_utf8 in [false, true] {
                let orig = build_synthetic_axml(is_utf8);
                let patched = patch_android_binary_manifest(&orig, &spec).expect("patch AXML");
                let sp_size = axml_u32(&patched, 12).unwrap() as usize;
                let sp = &patched[8..8 + sp_size];
                let scount = axml_u32(sp, 8).unwrap() as usize;
                let sflags = axml_u32(sp, 16).unwrap();
                let sstart = axml_u32(sp, 20).unwrap() as usize;
                let utf8 = (sflags & AXML_UTF8_FLAG) != 0;
                let decoded: Vec<String> = (0..scount)
                    .map(|i| {
                        let off = axml_u32(sp, 28 + i * 4).unwrap() as usize;
                        decode_axml_string(&sp[sstart..], off, utf8).unwrap()
                    })
                    .collect();

                let rest = &patched[8 + sp_size..];
                let mut cursor = 0usize;
                let mut saw_orient = false;
                while cursor + 8 <= rest.len() {
                    let ctype = axml_u16(rest, cursor).unwrap();
                    let csize = axml_u32(rest, cursor + 4).unwrap() as usize;
                    if ctype == RES_XML_START_ELEMENT_TYPE {
                        let ename = &decoded[axml_i32(rest, cursor + 20).unwrap() as usize];
                        let acount = axml_u16(rest, cursor + 28).unwrap() as usize;
                        for a in 0..acount {
                            let aoff = cursor + 36 + a * 20;
                            let aname = &decoded[axml_i32(rest, aoff + 4).unwrap() as usize];
                            if ename == "activity" && aname == "screenOrientation" {
                                let dval = axml_i32(rest, aoff + 16).unwrap();
                                assert_eq!(dval, expected_code, "orientation={orientation_str}");
                                saw_orient = true;
                            }
                        }
                    }
                    cursor += csize;
                }
                assert!(saw_orient, "expected patched screenOrientation attribute");
            }
        }
    }

    #[test]
    fn apk_export_patches_custom_png_icon_and_redirects_adaptive_arsc_paths() {
        let root = std::env::temp_dir().join(format!(
            "bbe_custom_icon_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let vault_dir = root.join("keys");

        let custom_png = minimal_valid_png_1x1();
        let icon_file = root.join("my_icon.png");
        std::fs::write(&icon_file, &custom_png).unwrap();

        let arsc = build_synthetic_arsc(
            &[
                "res/mipmap-anydpi-v26/ic_launcher.xml",
                "res/mipmap-anydpi-v26/ic_launcher_round.xml",
                "res/mipmap-hdpi-v4/ic_launcher.png",
                "res/mipmap-xxxhdpi-v4/ic_launcher.png",
                "res/mipmap-xxxhdpi-v4/ic_launcher_round.png",
            ],
            true,
        );
        let tpl_entries = vec![
            make_stored_zip_entry("AndroidManifest.xml", build_synthetic_axml(true)),
            make_stored_zip_entry("resources.arsc", arsc),
            make_stored_zip_entry("res/mipmap-anydpi-v26/ic_launcher.xml", b"ADAPTIVE_XML".to_vec()),
            make_stored_zip_entry("res/mipmap-anydpi-v26/ic_launcher_round.xml", b"ADAPTIVE_ROUND".to_vec()),
            make_stored_zip_entry("res/mipmap-hdpi-v4/ic_launcher.png", b"OLD_HDPI_PNG".to_vec()),
            make_stored_zip_entry("res/mipmap-xxxhdpi-v4/ic_launcher.png", b"OLD_XXXHDPI_PNG".to_vec()),
            make_stored_zip_entry("res/mipmap-xxxhdpi-v4/ic_launcher_round.png", b"OLD_ROUND_PNG".to_vec()),
            make_stored_zip_entry("classes.dex", b"dex\n035\0".to_vec()),
        ];
        let tpl_apk = root.join("template.apk");
        std::fs::write(&tpl_apk, write_aligned_zip(&tpl_entries)).unwrap();

        let spec = ExportBuildSpec {
            app_name: "IconGame".to_string(),
            package_id: "com.goydevv.icongame".to_string(),
            version_code: 5,
            version_name: "1.2.0".to_string(),
            permissions: vec!["android.permission.INTERNET".to_string()],
            orientation: "Portrait".to_string(),
            renderer_preference: "Vulkan".to_string(),
            target_fps: 60,
            use_gradle: false,
            custom_icon_path: Some(icon_file.to_string_lossy().into_owned()),
        };
        let out_apk = root.join("exports/icongame.apk");
        let rep = export_android_apk_from_template_signed(
            &tpl_apk,
            b"BBPK_ICON_TEST",
            &spec,
            &out_apk,
            &vault_dir,
            true,
        )
        .expect("signed APK with custom icon");
        assert!(rep.signing_fingerprint.is_some());

        let apk_bytes = std::fs::read(&out_apk).unwrap();
        let _ = crate::signing::verify_apk_v2(&apk_bytes).expect("v2 sig valid after icon patch");
        let parsed = parse_zip_entries(&apk_bytes).unwrap();

        // Adaptive XML entries should be removed once resources.arsc redirects to the PNGs
        assert!(!parsed.iter().any(|e| e.name == "res/mipmap-anydpi-v26/ic_launcher.xml"));
        assert!(!parsed.iter().any(|e| e.name == "res/mipmap-anydpi-v26/ic_launcher_round.xml"));

        // All mipmap PNG entries should now contain the custom PNG bytes
        for name in [
            "res/mipmap-hdpi-v4/ic_launcher.png",
            "res/mipmap-xxxhdpi-v4/ic_launcher.png",
            "res/mipmap-xxxhdpi-v4/ic_launcher_round.png",
        ] {
            let entry = parsed.iter().find(|e| e.name == name).expect("mipmap icon present");
            assert_eq!(entry.data, custom_png, "entry {name} should match custom PNG");
        }

        // Verify resources.arsc global string pool was redirected cleanly
        let arsc_entry = parsed.iter().find(|e| e.name == "resources.arsc").unwrap();
        let sp_size = axml_u32(&arsc_entry.data, 16).unwrap() as usize;
        let sp = &arsc_entry.data[12..12 + sp_size];
        let scount = axml_u32(sp, 8).unwrap() as usize;
        let sstart = axml_u32(sp, 20).unwrap() as usize;
        let decoded: Vec<String> = (0..scount)
            .map(|i| {
                let off = axml_u32(sp, 28 + i * 4).unwrap() as usize;
                decode_axml_string(&sp[sstart..], off, true).unwrap()
            })
            .collect();
        assert_eq!(decoded[0], "res/mipmap-xxxhdpi-v4/ic_launcher.png");
        assert_eq!(decoded[1], "res/mipmap-xxxhdpi-v4/ic_launcher_round.png");

        // Invalid non-PNG icon must fail cleanly
        let bad_icon = root.join("not_a_png.png");
        std::fs::write(&bad_icon, b"NOT_PNG_DATA").unwrap();
        let mut bad_spec = spec.clone();
        bad_spec.custom_icon_path = Some(bad_icon.to_string_lossy().into_owned());
        let err = export_android_apk_from_template(&tpl_apk, b"BBPK", &bad_spec, &root.join("bad.apk"))
            .unwrap_err();
        assert!(err.contains("PNG"), "unexpected error: {err}");

        let _ = std::fs::remove_dir_all(&root);
    }
}
