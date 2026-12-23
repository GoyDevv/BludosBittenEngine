#![deny(warnings)]

pub(crate) mod gltf_backend;
pub(crate) mod ufbx_backend;
pub mod file_manager;
pub(crate) mod import_guard;
pub mod mesh_import;

pub use mesh_import::{
    ExtractedTexture, ImportedFilterMode, ImportedLight, ImportedLightKind, ImportedMaterial,
    ImportedMesh, ImportedWrapMode,
    ImportedScene, ImportedSceneNode, ImportedSubMesh, load_glb_scene_bytes, load_gltf_scene_str,
    load_model_file, load_model_scene, load_model_scene_with_progress,
    load_obj_scene_str_with_base,
};

use std::collections::HashMap;
use std::fmt;

pub const BBPAK_MAGIC: [u8; 4] = *b"BBPK";
pub const BBPAK_VERSION: u32 = 1;
pub const BBPAK_PAGE_SIZE: usize = 16 * 1024;

const HEADER_SIZE: usize = 32;
const TOC_ENTRY_FIXED_SIZE: usize = 32;
const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u16)]
pub enum AssetKind {
    Mesh = 1,
    Texture = 2,
    Shader = 3,
    Audio = 4,
    Script = 5,
    Scene = 6,
    Manifest = 7,
    Raw = 8,
}

impl AssetKind {
    pub fn to_u16(self) -> u16 {
        self as u16
    }

    pub fn from_u16(raw: u16) -> Result<Self, BbpakError> {
        match raw {
            1 => Ok(Self::Mesh),
            2 => Ok(Self::Texture),
            3 => Ok(Self::Shader),
            4 => Ok(Self::Audio),
            5 => Ok(Self::Script),
            6 => Ok(Self::Scene),
            7 => Ok(Self::Manifest),
            8 => Ok(Self::Raw),
            _ => Err(BbpakError::InvalidAssetKind(raw)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BbpakError {
    EmptyAssetName,
    AssetNameTooLong(usize),
    DuplicateAssetName(String),
    TruncatedHeader(usize),
    InvalidMagic([u8; 4]),
    UnsupportedVersion(u32),
    InvalidPageSize(u32),
    TruncatedToc,
    TocChecksumMismatch { expected: u64, actual: u64 },
    InvalidAssetKind(u16),
    InvalidUtf8Name,
    UnalignedPayloadOffset { name: String, offset: u64 },
    PayloadOutOfBounds { name: String, offset: u64, len: u64 },
    PayloadChecksumMismatch { name: String, expected: u64, actual: u64 },
}

impl fmt::Display for BbpakError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyAssetName => write!(f, "asset name must not be empty"),
            Self::AssetNameTooLong(len) => write!(f, "asset name length {len} exceeds u16::MAX"),
            Self::DuplicateAssetName(name) => write!(f, "duplicate asset name: {name}"),
            Self::TruncatedHeader(len) => write!(f, "archive header truncated: {len} bytes"),
            Self::InvalidMagic(magic) => write!(f, "invalid archive magic: {magic:?}"),
            Self::UnsupportedVersion(version) => write!(f, "unsupported archive version: {version}"),
            Self::InvalidPageSize(size) => write!(f, "invalid archive page size: {size}"),
            Self::TruncatedToc => write!(f, "archive table of contents is truncated"),
            Self::TocChecksumMismatch { expected, actual } => {
                write!(f, "TOC checksum mismatch: expected {expected:#018x}, got {actual:#018x}")
            }
            Self::InvalidAssetKind(raw) => write!(f, "invalid asset kind discriminant: {raw}"),
            Self::InvalidUtf8Name => write!(f, "asset name is not valid UTF-8"),
            Self::UnalignedPayloadOffset { name, offset } => {
                write!(f, "asset '{name}' payload offset {offset} is not 16 KB aligned")
            }
            Self::PayloadOutOfBounds { name, offset, len } => {
                write!(f, "asset '{name}' payload range {offset}..+({len}) exceeds archive size")
            }
            Self::PayloadChecksumMismatch {
                name,
                expected,
                actual,
            } => write!(
                f,
                "asset '{name}' checksum mismatch: expected {expected:#018x}, got {actual:#018x}"
            ),
        }
    }
}

impl std::error::Error for BbpakError {}

pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash = FNV1A_64_OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_64_PRIME);
    }
    hash
}

pub const fn align_up_page(offset: usize) -> usize {
    let mask = BBPAK_PAGE_SIZE - 1;
    (offset + mask) & !mask
}

struct PendingAsset {
    name: String,
    kind: AssetKind,
    data: Vec<u8>,
}

#[derive(Default)]
pub struct BbpakWriter {
    assets: Vec<PendingAsset>,
    name_index: HashMap<String, usize>,
}

impl BbpakWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add_asset(
        &mut self,
        name: impl Into<String>,
        kind: AssetKind,
        data: impl Into<Vec<u8>>,
    ) -> Result<(), BbpakError> {
        let name = name.into();
        if name.is_empty() {
            return Err(BbpakError::EmptyAssetName);
        }
        if name.len() > usize::from(u16::MAX) {
            return Err(BbpakError::AssetNameTooLong(name.len()));
        }
        if self.name_index.contains_key(&name) {
            return Err(BbpakError::DuplicateAssetName(name));
        }
        let idx = self.assets.len();
        self.name_index.insert(name.clone(), idx);
        self.assets.push(PendingAsset {
            name,
            kind,
            data: data.into(),
        });
        Ok(())
    }

    pub fn asset_count(&self) -> usize {
        self.assets.len()
    }

    pub fn build(&self) -> Vec<u8> {
        let toc_size: usize = self
            .assets
            .iter()
            .map(|asset| TOC_ENTRY_FIXED_SIZE + asset.name.len())
            .sum();

        let first_payload_offset = align_up_page(HEADER_SIZE + toc_size);
        let mut payload_offsets = Vec::with_capacity(self.assets.len());
        let mut cursor = first_payload_offset;

        for asset in &self.assets {
            debug_assert!(cursor.is_multiple_of(BBPAK_PAGE_SIZE));
            payload_offsets.push(cursor);
            let next_start = cursor + asset.data.len();
            cursor = align_up_page(next_start);
            if asset.data.is_empty() {
                cursor += BBPAK_PAGE_SIZE;
            }
        }

        let total_size = cursor;
        let mut toc = Vec::with_capacity(toc_size);

        for (asset, &offset) in self.assets.iter().zip(payload_offsets.iter()) {
            let name_bytes = asset.name.as_bytes();
            let payload_checksum = fnv1a_64(&asset.data);
            toc.extend_from_slice(&asset.kind.to_u16().to_le_bytes());
            toc.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            toc.extend_from_slice(&0u32.to_le_bytes());
            toc.extend_from_slice(&(offset as u64).to_le_bytes());
            toc.extend_from_slice(&(asset.data.len() as u64).to_le_bytes());
            toc.extend_from_slice(&payload_checksum.to_le_bytes());
            toc.extend_from_slice(name_bytes);
        }

        debug_assert_eq!(toc.len(), toc_size);
        let toc_checksum = fnv1a_64(&toc);

        let mut output = vec![0u8; total_size];
        output[0..4].copy_from_slice(&BBPAK_MAGIC);
        output[4..8].copy_from_slice(&BBPAK_VERSION.to_le_bytes());
        output[8..12].copy_from_slice(&(BBPAK_PAGE_SIZE as u32).to_le_bytes());
        output[12..16].copy_from_slice(&(self.assets.len() as u32).to_le_bytes());
        output[16..24].copy_from_slice(&(toc_size as u64).to_le_bytes());
        output[24..32].copy_from_slice(&toc_checksum.to_le_bytes());
        output[HEADER_SIZE..HEADER_SIZE + toc_size].copy_from_slice(&toc);

        for (asset, &offset) in self.assets.iter().zip(payload_offsets.iter()) {
            let end = offset + asset.data.len();
            output[offset..end].copy_from_slice(&asset.data);
        }

        output
    }

    pub fn finish(self) -> Vec<u8> {
        self.build()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetRecord<'a> {
    pub name: &'a str,
    pub kind: AssetKind,
    pub offset: usize,
    pub checksum: u64,
    pub data: &'a [u8],
}

#[derive(Debug)]
pub struct BbpakArchive<'a> {
    entries: Vec<AssetRecord<'a>>,
    lookup: HashMap<&'a str, usize>,
}

impl<'a> BbpakArchive<'a> {
    pub fn from_bytes(bytes: &'a [u8]) -> Result<Self, BbpakError> {
        if bytes.len() < HEADER_SIZE {
            return Err(BbpakError::TruncatedHeader(bytes.len()));
        }

        let magic: [u8; 4] = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if magic != BBPAK_MAGIC {
            return Err(BbpakError::InvalidMagic(magic));
        }

        let version = read_u32_le(bytes, 4);
        if version != BBPAK_VERSION {
            return Err(BbpakError::UnsupportedVersion(version));
        }

        let page_size = read_u32_le(bytes, 8);
        if page_size as usize != BBPAK_PAGE_SIZE {
            return Err(BbpakError::InvalidPageSize(page_size));
        }

        let entry_count = read_u32_le(bytes, 12) as usize;
        let toc_size_u64 = read_u64_le(bytes, 16);
        let expected_toc_checksum = read_u64_le(bytes, 24);

        let toc_size = usize::try_from(toc_size_u64).map_err(|_| BbpakError::TruncatedToc)?;
        let toc_end = HEADER_SIZE
            .checked_add(toc_size)
            .ok_or(BbpakError::TruncatedToc)?;
        if toc_end > bytes.len() {
            return Err(BbpakError::TruncatedToc);
        }

        let toc_bytes = &bytes[HEADER_SIZE..toc_end];
        let actual_toc_checksum = fnv1a_64(toc_bytes);
        if actual_toc_checksum != expected_toc_checksum {
            return Err(BbpakError::TocChecksumMismatch {
                expected: expected_toc_checksum,
                actual: actual_toc_checksum,
            });
        }

        let max_possible_entries = toc_bytes.len() / TOC_ENTRY_FIXED_SIZE;
        if entry_count > max_possible_entries {
            return Err(BbpakError::TruncatedToc);
        }
        let mut entries = Vec::with_capacity(entry_count);
        let mut lookup = HashMap::with_capacity(entry_count);
        let mut cursor = 0usize;

        for _ in 0..entry_count {
            let fixed_end = cursor
                .checked_add(TOC_ENTRY_FIXED_SIZE)
                .ok_or(BbpakError::TruncatedToc)?;
            if fixed_end > toc_bytes.len() {
                return Err(BbpakError::TruncatedToc);
            }

            let kind = AssetKind::from_u16(read_u16_le(toc_bytes, cursor))?;
            let name_len = usize::from(read_u16_le(toc_bytes, cursor + 2));
            let payload_offset_u64 = read_u64_le(toc_bytes, cursor + 8);
            let payload_len_u64 = read_u64_le(toc_bytes, cursor + 16);
            let expected_checksum = read_u64_le(toc_bytes, cursor + 24);

            let name_end = fixed_end
                .checked_add(name_len)
                .ok_or(BbpakError::TruncatedToc)?;
            if name_end > toc_bytes.len() {
                return Err(BbpakError::TruncatedToc);
            }

            let name = std::str::from_utf8(&toc_bytes[fixed_end..name_end])
                .map_err(|_| BbpakError::InvalidUtf8Name)?;
            if name.is_empty() {
                return Err(BbpakError::EmptyAssetName);
            }
            if lookup.contains_key(name) {
                return Err(BbpakError::DuplicateAssetName(name.to_owned()));
            }

            if payload_offset_u64 % (BBPAK_PAGE_SIZE as u64) != 0 {
                return Err(BbpakError::UnalignedPayloadOffset {
                    name: name.to_owned(),
                    offset: payload_offset_u64,
                });
            }

            let offset = usize::try_from(payload_offset_u64).map_err(|_| {
                BbpakError::PayloadOutOfBounds {
                    name: name.to_owned(),
                    offset: payload_offset_u64,
                    len: payload_len_u64,
                }
            })?;
            let len = usize::try_from(payload_len_u64).map_err(|_| {
                BbpakError::PayloadOutOfBounds {
                    name: name.to_owned(),
                    offset: payload_offset_u64,
                    len: payload_len_u64,
                }
            })?;
            let payload_end = offset
                .checked_add(len)
                .ok_or_else(|| BbpakError::PayloadOutOfBounds {
                    name: name.to_owned(),
                    offset: payload_offset_u64,
                    len: payload_len_u64,
                })?;

            if payload_end > bytes.len() || offset < toc_end {
                return Err(BbpakError::PayloadOutOfBounds {
                    name: name.to_owned(),
                    offset: payload_offset_u64,
                    len: payload_len_u64,
                });
            }

            let data = &bytes[offset..payload_end];
            let actual_checksum = fnv1a_64(data);
            if actual_checksum != expected_checksum {
                return Err(BbpakError::PayloadChecksumMismatch {
                    name: name.to_owned(),
                    expected: expected_checksum,
                    actual: actual_checksum,
                });
            }

            let idx = entries.len();
            lookup.insert(name, idx);
            entries.push(AssetRecord {
                name,
                kind,
                offset,
                checksum: expected_checksum,
                data,
            });
            cursor = name_end;
        }

        if cursor != toc_bytes.len() {
            return Err(BbpakError::TruncatedToc);
        }

        Ok(Self { entries, lookup })
    }

    pub fn get_asset(&self, name: &str) -> Option<AssetRecord<'a>> {
        self.lookup.get(name).map(|&idx| self.entries[idx])
    }

    pub fn entries(&self) -> &[AssetRecord<'a>] {
        &self.entries
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn read_u16_le(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn read_u32_le(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
    ])
}

fn read_u64_le(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes([
        bytes[offset],
        bytes[offset + 1],
        bytes[offset + 2],
        bytes[offset + 3],
        bytes[offset + 4],
        bytes[offset + 5],
        bytes[offset + 6],
        bytes[offset + 7],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_asset_round_trip_and_zero_copy_alignment() {
        let mut writer = BbpakWriter::new();
        let mesh_data = vec![0xABu8; 321];
        let tex_data = vec![0x5Cu8; BBPAK_PAGE_SIZE + 77];
        let shader_data = b"void main() {}".to_vec();
        let audio_data = vec![0x11u8; 4096];
        let script_data = b"bite health = 100;".to_vec();

        writer
            .add_asset("meshes/hero.bbmesh", AssetKind::Mesh, mesh_data.clone())
            .unwrap();
        writer
            .add_asset("textures/hero_albedo.ktx2", AssetKind::Texture, tex_data.clone())
            .unwrap();
        writer
            .add_asset("shaders/pbr.spv", AssetKind::Shader, shader_data.clone())
            .unwrap();
        writer
            .add_asset("audio/step.pcm", AssetKind::Audio, audio_data.clone())
            .unwrap();
        writer
            .add_asset("scripts/player.bb", AssetKind::Script, script_data.clone())
            .unwrap();

        let pak = writer.finish();
        assert_eq!(pak.len() % BBPAK_PAGE_SIZE, 0);

        let archive = BbpakArchive::from_bytes(&pak).unwrap();
        assert_eq!(archive.len(), 5);
        assert!(!archive.is_empty());

        let pak_base = pak.as_ptr() as usize;
        let pak_end = pak_base + pak.len();

        for entry in archive.entries() {
            assert_eq!(entry.offset % BBPAK_PAGE_SIZE, 0);
            let slice_ptr = entry.data.as_ptr() as usize;
            assert!(slice_ptr >= pak_base && slice_ptr < pak_end);
            assert_eq!(slice_ptr - pak_base, entry.offset);
        }

        let mesh = archive.get_asset("meshes/hero.bbmesh").unwrap();
        assert_eq!(mesh.kind, AssetKind::Mesh);
        assert_eq!(mesh.data, mesh_data.as_slice());

        let tex = archive.get_asset("textures/hero_albedo.ktx2").unwrap();
        assert_eq!(tex.kind, AssetKind::Texture);
        assert_eq!(tex.data, tex_data.as_slice());

        let shader = archive.get_asset("shaders/pbr.spv").unwrap();
        assert_eq!(shader.kind, AssetKind::Shader);
        assert_eq!(shader.data, shader_data.as_slice());

        let audio = archive.get_asset("audio/step.pcm").unwrap();
        assert_eq!(audio.kind, AssetKind::Audio);
        assert_eq!(audio.data, audio_data.as_slice());

        let script = archive.get_asset("scripts/player.bb").unwrap();
        assert_eq!(script.kind, AssetKind::Script);
        assert_eq!(script.data, script_data.as_slice());

        assert!(archive.get_asset("missing.asset").is_none());
    }

    #[test]
    fn corrupt_payload_checksum_is_rejected() {
        let mut writer = BbpakWriter::new();
        writer
            .add_asset("meshes/cube.bbmesh", AssetKind::Mesh, vec![1, 2, 3, 4, 5])
            .unwrap();
        let mut pak = writer.finish();

        let archive = BbpakArchive::from_bytes(&pak).unwrap();
        let offset = archive.get_asset("meshes/cube.bbmesh").unwrap().offset;

        pak[offset + 2] ^= 0xFF;

        let err = BbpakArchive::from_bytes(&pak).unwrap_err();
        match err {
            BbpakError::PayloadChecksumMismatch { name, .. } => {
                assert_eq!(name, "meshes/cube.bbmesh");
            }
            other => panic!("expected PayloadChecksumMismatch, got {other:?}"),
        }
    }

    #[test]
    fn corrupt_toc_checksum_is_rejected() {
        let mut writer = BbpakWriter::new();
        writer
            .add_asset("scripts/boot.bb", AssetKind::Script, b"bite x = 1;".to_vec())
            .unwrap();
        let mut pak = writer.finish();

        pak[HEADER_SIZE] ^= 0x01;

        let err = BbpakArchive::from_bytes(&pak).unwrap_err();
        assert!(matches!(err, BbpakError::TocChecksumMismatch { .. }));
    }

    #[test]
    fn duplicate_name_and_empty_name_rejected() {
        let mut writer = BbpakWriter::new();
        assert_eq!(
            writer.add_asset("", AssetKind::Script, Vec::new()),
            Err(BbpakError::EmptyAssetName)
        );
        writer
            .add_asset("shaders/sky.spv", AssetKind::Shader, vec![9, 8, 7])
            .unwrap();
        assert_eq!(
            writer.add_asset("shaders/sky.spv", AssetKind::Shader, vec![1]),
            Err(BbpakError::DuplicateAssetName("shaders/sky.spv".to_owned()))
        );
    }

    #[test]
    fn fnv1a_64_matches_reference_vectors() {
        assert_eq!(fnv1a_64(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a_64(b"foobar"), 0x8594_4171_f739_67e8);
    }

    #[test]
    fn bbpak_rejects_forged_u32_max_entry_count_without_oom() {
        let mut bytes = Vec::with_capacity(HEADER_SIZE);
        bytes.extend_from_slice(&BBPAK_MAGIC);
        bytes.extend_from_slice(&BBPAK_VERSION.to_le_bytes());
        bytes.extend_from_slice(&(BBPAK_PAGE_SIZE as u32).to_le_bytes());
        bytes.extend_from_slice(&u32::MAX.to_le_bytes());
        bytes.extend_from_slice(&0u64.to_le_bytes());
        let empty_checksum = fnv1a_64(&[]);
        bytes.extend_from_slice(&empty_checksum.to_le_bytes());
        let err = BbpakArchive::from_bytes(&bytes).unwrap_err();
        assert_eq!(err, BbpakError::TruncatedToc);
    }
}
