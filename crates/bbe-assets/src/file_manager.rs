use std::collections::HashSet;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use flate2::read::DeflateDecoder;

const ZIP_MAX_ENTRY_UNCOMPRESSED_BYTES: usize = 128 * 1024 * 1024;
const ZIP_MAX_TOTAL_UNCOMPRESSED_BYTES: usize = 512 * 1024 * 1024;
const ZIP_INITIAL_DEFLATE_ALLOC_CAP: usize = 64 * 1024;
const ZIP_EOCD_SIG: u32 = 0x0605_4B50;
const ZIP_CD_SIG: u32 = 0x0201_4B50;
const ZIP_LFH_SIG: u32 = 0x0403_4B50;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AssetFileKind {
    Folder,
    Texture,
    Mesh,
    Script,
    Scene,
    Audio,
    Material,
    Config,
    Archive,
    Unknown,
}

impl AssetFileKind {
    pub fn from_path(path: &Path, is_dir: bool) -> Self {
        if is_dir {
            return Self::Folder;
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            return Self::from_extension(ext);
        }
        if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(".bb"))
        {
            return Self::Script;
        }
        Self::Unknown
    }

    pub fn from_extension(ext: &str) -> Self {
        match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" => Self::Texture,
            "obj" | "glb" | "gltf" | "fbx" | "stl" | "ply" | "dae" | "off" | "blend" => Self::Mesh,
            "bb" => Self::Script,
            "json" | "bbscene" => Self::Scene,
            "wav" | "ogg" | "mp3" => Self::Audio,
            "mat" | "bbmat" => Self::Material,
            "toml" | "txt" | "md" => Self::Config,
            "bbpak" | "zip" => Self::Archive,
            _ => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size_bytes: u64,
    pub kind: AssetFileKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipboardMode {
    Copy,
    Cut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileClipboard {
    pub mode: ClipboardMode,
    pub source_rel_path: String,
    pub display_name: String,
    pub is_dir: bool,
}

#[derive(Debug, Clone)]
pub struct ProjectFileManager {
    pub root: PathBuf,
    pub current_rel: String,
    pub clipboard: Option<FileClipboard>,
}

impl ProjectFileManager {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self, String> {
        let root_path = root.into();
        if !root_path.exists() {
            fs::create_dir_all(&root_path)
                .map_err(|e| format!("failed to create project root: {e}"))?;
        }
        let canonical = fs::canonicalize(&root_path)
            .map_err(|e| format!("failed to canonicalize project root: {e}"))?;
        if !canonical.is_dir() {
            return Err("project root is not a directory".to_string());
        }
        Ok(Self {
            root: canonical,
            current_rel: String::new(),
            clipboard: None,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn current_rel(&self) -> &str {
        &self.current_rel
    }

    pub fn clipboard(&self) -> Option<&FileClipboard> {
        self.clipboard.as_ref()
    }

    pub fn clear_clipboard(&mut self) {
        self.clipboard = None;
    }

    pub fn resolve_safe(&self, rel: &str) -> Result<PathBuf, String> {
        let segments = parse_safe_segments(rel)?;
        let canonical_root = fs::canonicalize(&self.root)
            .map_err(|e| format!("failed to canonicalize project root: {e}"))?;

        let mut current = canonical_root.clone();
        let mut idx = 0usize;
        while idx < segments.len() {
            current.push(&segments[idx]);
            match fs::symlink_metadata(&current) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        let resolved = fs::canonicalize(&current).map_err(|e| {
                            format!("failed to resolve symlink in '{rel}': {e}")
                        })?;
                        if !resolved.starts_with(&canonical_root) {
                            return Err(format!("path escapes project root via symlink: {rel}"));
                        }
                        current = resolved;
                    }
                    idx += 1;
                }
                Err(err) if err.kind() == io::ErrorKind::NotFound => {
                    idx += 1;
                    while idx < segments.len() {
                        current.push(&segments[idx]);
                        idx += 1;
                    }
                    break;
                }
                Err(err) => {
                    return Err(format!("failed to inspect path '{rel}': {err}"));
                }
            }
        }

        if !current.starts_with(&canonical_root) {
            return Err(format!("resolved path escapes project root: {rel}"));
        }
        Ok(current)
    }

    pub fn list_current(&self) -> Result<Vec<FileEntry>, String> {
        let canonical_root = fs::canonicalize(&self.root)
            .map_err(|e| format!("failed to canonicalize project root: {e}"))?;
        let dir_path = self.resolve_safe(&self.current_rel)?;
        if !dir_path.is_dir() {
            return Err(format!("current path is not a directory: {}", self.current_rel));
        }

        let read_dir = fs::read_dir(&dir_path)
            .map_err(|e| format!("failed to read directory '{}': {e}", self.current_rel))?;

        let mut entries = Vec::new();
        for item in read_dir {
            let item = item.map_err(|e| format!("failed to read directory entry: {e}"))?;
            let name = item.file_name().to_string_lossy().into_owned();
            if is_hidden_ignored(&name) {
                continue;
            }

            let entry_path = item.path();
            let sym_meta = match fs::symlink_metadata(&entry_path) {
                Ok(meta) => meta,
                Err(_) => continue,
            };

            let effective_path = if sym_meta.file_type().is_symlink() {
                match fs::canonicalize(&entry_path) {
                    Ok(resolved) if resolved.starts_with(&canonical_root) => resolved,
                    _ => continue,
                }
            } else {
                entry_path
            };

            let meta = match fs::metadata(&effective_path) {
                Ok(meta) => meta,
                Err(_) => continue,
            };

            let is_dir = meta.is_dir();
            let size_bytes = if is_dir { 0 } else { meta.len() };
            let kind = AssetFileKind::from_path(&effective_path, is_dir);
            let rel_path = join_rel(&self.current_rel, &name);

            entries.push(FileEntry {
                name,
                rel_path,
                is_dir,
                size_bytes,
                kind,
            });
        }

        entries.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
                .then_with(|| a.name.cmp(&b.name))
        });

        Ok(entries)
    }

    pub fn list_all_textures(&self) -> Vec<String> {
        self.list_all_by_kind(AssetFileKind::Texture)
    }

    pub fn list_all_meshes(&self) -> Vec<String> {
        self.list_all_by_kind(AssetFileKind::Mesh)
    }

    pub fn list_all_audio(&self) -> Vec<String> {
        self.list_all_by_kind(AssetFileKind::Audio)
    }

    fn list_all_by_kind(&self, target_kind: AssetFileKind) -> Vec<String> {
        let canonical_root = match fs::canonicalize(&self.root) {
            Ok(p) => p,
            Err(_) => return Vec::new(),
        };
        let mut results = Vec::new();
        let mut visited_dirs = HashSet::new();
        visited_dirs.insert(canonical_root.clone());
        collect_kind_recursive(
            &canonical_root,
            &canonical_root,
            "",
            target_kind,
            &mut visited_dirs,
            &mut results,
        );
        results.sort();
        results
    }

    pub fn navigate_into(&mut self, rel: &str) -> Result<(), String> {
        let normalized = normalize_rel(rel)?;
        let target = self.resolve_safe(&normalized)?;
        if !target.is_dir() {
            return Err(format!("not a directory: {normalized}"));
        }
        self.current_rel = normalized;
        Ok(())
    }

    pub fn navigate_up(&mut self) -> bool {
        if self.current_rel.is_empty() {
            return false;
        }
        if let Some(idx) = self.current_rel.rfind('/') {
            self.current_rel.truncate(idx);
        } else {
            self.current_rel.clear();
        }
        true
    }

    pub fn breadcrumbs(&self) -> Vec<(String, String)> {
        let mut crumbs = vec![("Project".to_string(), String::new())];
        if self.current_rel.is_empty() {
            return crumbs;
        }
        let mut acc = String::new();
        for segment in self.current_rel.split('/') {
            if segment.is_empty() {
                continue;
            }
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(segment);
            crumbs.push((segment.to_string(), acc.clone()));
        }
        crumbs
    }

    pub fn create_folder(&self, name: &str) -> Result<String, String> {
        let clean_name = validate_single_name(name)?;
        let rel_path = join_rel(&self.current_rel, clean_name);
        let target = self.resolve_safe(&rel_path)?;
        if target.exists() || fs::symlink_metadata(&target).is_ok() {
            return Err(format!("folder or file already exists: {rel_path}"));
        }
        fs::create_dir(&target).map_err(|e| format!("failed to create folder '{rel_path}': {e}"))?;
        Ok(rel_path)
    }

    pub fn rename_entry(&self, rel_path: &str, new_name: &str) -> Result<String, String> {
        let normalized = normalize_rel(rel_path)?;
        if normalized.is_empty() {
            return Err("cannot rename project root".to_string());
        }
        let clean_new_name = validate_single_name(new_name)?;
        let src_path = self.resolve_safe(&normalized)?;
        if fs::symlink_metadata(&src_path).is_err() {
            return Err(format!("entry does not exist: {normalized}"));
        }

        let parent_rel = parent_of_rel(&normalized);
        let dst_rel = join_rel(parent_rel, clean_new_name);
        let dst_path = self.resolve_safe(&dst_rel)?;
        if dst_path == src_path {
            return Ok(dst_rel);
        }
        if dst_path.exists() || fs::symlink_metadata(&dst_path).is_ok() {
            return Err(format!("target already exists: {dst_rel}"));
        }
        fs::rename(&src_path, &dst_path)
            .map_err(|e| format!("failed to rename '{normalized}' to '{dst_rel}': {e}"))?;
        Ok(dst_rel)
    }

    pub fn delete_entry(&self, rel_path: &str) -> Result<(), String> {
        let normalized = normalize_rel(rel_path)?;
        if normalized.is_empty() {
            return Err("cannot delete project root".to_string());
        }
        let target = self.resolve_safe(&normalized)?;
        let meta = fs::symlink_metadata(&target)
            .map_err(|e| format!("entry does not exist '{normalized}': {e}"))?;
        if meta.is_dir() {
            fs::remove_dir_all(&target)
                .map_err(|e| format!("failed to delete directory '{normalized}': {e}"))?;
        } else {
            fs::remove_file(&target)
                .map_err(|e| format!("failed to delete file '{normalized}': {e}"))?;
        }
        Ok(())
    }

    pub fn duplicate_entry(&self, rel_path: &str) -> Result<String, String> {
        let normalized = normalize_rel(rel_path)?;
        if normalized.is_empty() {
            return Err("cannot duplicate project root".to_string());
        }
        let src_path = self.resolve_safe(&normalized)?;
        let meta = fs::metadata(&src_path)
            .map_err(|e| format!("entry does not exist '{normalized}': {e}"))?;
        let is_dir = meta.is_dir();

        let original_name = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("invalid entry name: {normalized}"))?;
        let parent_rel = parent_of_rel(&normalized);
        let parent_path = self.resolve_safe(parent_rel)?;

        let copy_name = next_copy_name(&parent_path, original_name, is_dir, true);
        let dst_rel = join_rel(parent_rel, &copy_name);
        let dst_path = self.resolve_safe(&dst_rel)?;

        if is_dir {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("failed to duplicate file '{normalized}': {e}"))?;
        }
        Ok(dst_rel)
    }

    pub fn set_clipboard(&mut self, mode: ClipboardMode, rel_path: &str) -> Result<(), String> {
        let normalized = normalize_rel(rel_path)?;
        if normalized.is_empty() {
            return Err("cannot copy or cut project root".to_string());
        }
        let src_path = self.resolve_safe(&normalized)?;
        let meta = fs::metadata(&src_path)
            .map_err(|e| format!("entry does not exist '{normalized}': {e}"))?;
        let display_name = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("invalid entry name: {normalized}"))?
            .to_string();

        self.clipboard = Some(FileClipboard {
            mode,
            source_rel_path: normalized,
            display_name,
            is_dir: meta.is_dir(),
        });
        Ok(())
    }

    pub fn paste_into_current(&mut self) -> Result<String, String> {
        let clip = self
            .clipboard
            .clone()
            .ok_or_else(|| "clipboard is empty".to_string())?;

        let src_path = self.resolve_safe(&clip.source_rel_path)?;
        let src_meta = fs::metadata(&src_path)
            .map_err(|e| format!("clipboard source no longer exists '{}': {e}", clip.source_rel_path))?;
        let is_dir = src_meta.is_dir();

        let dst_dir = self.resolve_safe(&self.current_rel)?;
        if !dst_dir.is_dir() {
            return Err(format!("destination is not a directory: {}", self.current_rel));
        }

        if is_dir && (dst_dir == src_path || dst_dir.starts_with(&src_path)) {
            return Err("cannot paste a folder into itself or its subfolder".to_string());
        }

        if clip.mode == ClipboardMode::Cut && src_path.parent() == Some(dst_dir.as_path()) {
            self.clipboard = None;
            return Ok(clip.source_rel_path);
        }

        let target_name = next_copy_name(&dst_dir, &clip.display_name, is_dir, false);
        let dst_rel = join_rel(&self.current_rel, &target_name);
        let dst_path = self.resolve_safe(&dst_rel)?;

        match clip.mode {
            ClipboardMode::Copy => {
                if is_dir {
                    copy_dir_recursive(&src_path, &dst_path)?;
                } else {
                    fs::copy(&src_path, &dst_path)
                        .map_err(|e| format!("failed to copy file to '{dst_rel}': {e}"))?;
                }
            }
            ClipboardMode::Cut => {
                if fs::rename(&src_path, &dst_path).is_err() {
                    if is_dir {
                        copy_dir_recursive(&src_path, &dst_path)?;
                        fs::remove_dir_all(&src_path)
                            .map_err(|e| format!("failed to remove moved source folder: {e}"))?;
                    } else {
                        fs::copy(&src_path, &dst_path)
                            .map_err(|e| format!("failed to copy file during move: {e}"))?;
                        fs::remove_file(&src_path)
                            .map_err(|e| format!("failed to remove moved source file: {e}"))?;
                    }
                }
                self.clipboard = None;
            }
        }

        Ok(dst_rel)
    }

    pub fn import_bytes_into_current(
        &self,
        filename: &str,
        bytes: &[u8],
    ) -> Result<String, String> {
        let sanitized = sanitize_filename(filename)?;
        let dst_dir = self.resolve_safe(&self.current_rel)?;
        if !dst_dir.is_dir() {
            return Err(format!("current path is not a directory: {}", self.current_rel));
        }
        let target_name = next_copy_name(&dst_dir, &sanitized, false, false);
        let dst_rel = join_rel(&self.current_rel, &target_name);
        let dst_path = self.resolve_safe(&dst_rel)?;
        bbe_core::write_atomic_bytes(&dst_path, bytes)
            .map_err(|e| format!("failed to write imported file '{dst_rel}': {e}"))?;
        Ok(dst_rel)
    }

    pub fn unpack_bbpak(
        &self,
        bytes: &[u8],
        target_rel_dir: &str,
    ) -> Result<Vec<String>, String> {
        let archive = crate::BbpakArchive::from_bytes(bytes)
            .map_err(|e| format!("failed to parse bbpak archive: {e}"))?;
        let base_rel = normalize_rel(target_rel_dir)?;
        let base_dir = self.resolve_safe(&base_rel)?;
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("failed to create target directory '{base_rel}': {e}"))?;

        let mut extracted = Vec::with_capacity(archive.len());
        for entry in archive.entries() {
            let clean_name = normalize_rel(entry.name)?;
            if clean_name.is_empty() {
                continue;
            }
            let out_rel = join_rel(&base_rel, &clean_name);
            let out_path = self.resolve_safe(&out_rel)?;
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create directory for '{out_rel}': {e}"))?;
            }
            bbe_core::write_atomic_bytes(&out_path, entry.data)
                .map_err(|e| format!("failed to extract '{out_rel}': {e}"))?;
            extracted.push(out_rel);
        }
        Ok(extracted)
    }

    pub fn unpack_zip(
        &self,
        bytes: &[u8],
        target_rel_dir: &str,
    ) -> Result<Vec<String>, String> {
        self.unpack_zip_with_limits(
            bytes,
            target_rel_dir,
            ZIP_MAX_ENTRY_UNCOMPRESSED_BYTES,
            ZIP_MAX_TOTAL_UNCOMPRESSED_BYTES,
        )
    }

    fn unpack_zip_with_limits(
        &self,
        bytes: &[u8],
        target_rel_dir: &str,
        max_entry_bytes: usize,
        max_total_bytes: usize,
    ) -> Result<Vec<String>, String> {
        let base_rel = normalize_rel(target_rel_dir)?;
        let base_dir = self.resolve_safe(&base_rel)?;
        fs::create_dir_all(&base_dir)
            .map_err(|e| format!("failed to create target directory '{base_rel}': {e}"))?;

        let entries = parse_zip_central_directory(bytes)?;
        let mut extracted = Vec::with_capacity(entries.len());
        let mut total_uncompressed: usize = 0;

        for entry in entries {
            if entry.name.ends_with('/') || entry.name.ends_with('\\') {
                continue;
            }
            let clean_name = normalize_rel(&entry.name)?;
            if clean_name.is_empty() {
                continue;
            }
            let out_rel = join_rel(&base_rel, &clean_name);
            let out_path = self.resolve_safe(&out_rel)?;

            if entry.uncompressed_size > max_entry_bytes {
                return Err(format!(
                    "ZIP entry '{}' exceeds maximum decompressed entry limit of {max_entry_bytes} bytes",
                    entry.name
                ));
            }
            let remaining_total = max_total_bytes.saturating_sub(total_uncompressed);
            if entry.uncompressed_size > remaining_total {
                return Err(format!(
                    "ZIP archive exceeds maximum total decompressed limit of {max_total_bytes} bytes"
                ));
            }
            let entry_cap = max_entry_bytes.min(remaining_total);

            let data_slice = extract_zip_entry_compressed_slice(bytes, &entry)?;
            let payload: Vec<u8> = match entry.compression_method {
                0 => {
                    if data_slice.len() > max_entry_bytes {
                        return Err(format!(
                            "ZIP entry '{}' exceeds maximum decompressed entry limit of {max_entry_bytes} bytes",
                            entry.name
                        ));
                    }
                    if data_slice.len() > remaining_total {
                        return Err(format!(
                            "ZIP archive exceeds maximum total decompressed limit of {max_total_bytes} bytes"
                        ));
                    }
                    total_uncompressed = total_uncompressed.saturating_add(data_slice.len());
                    data_slice.to_vec()
                }
                8 => {
                    let decoder = DeflateDecoder::new(data_slice);
                    let read_limit = (entry_cap as u64).saturating_add(1);
                    let initial_cap = entry
                        .uncompressed_size
                        .min(entry_cap)
                        .min(ZIP_INITIAL_DEFLATE_ALLOC_CAP);
                    let mut out = Vec::with_capacity(initial_cap);
                    decoder
                        .take(read_limit)
                        .read_to_end(&mut out)
                        .map_err(|e| format!("failed to deflate ZIP entry '{}': {e}", entry.name))?;
                    if out.len() > max_entry_bytes {
                        return Err(format!(
                            "ZIP entry '{}' exceeds maximum decompressed entry limit of {max_entry_bytes} bytes",
                            entry.name
                        ));
                    }
                    if out.len() > remaining_total {
                        return Err(format!(
                            "ZIP archive exceeds maximum total decompressed limit of {max_total_bytes} bytes"
                        ));
                    }
                    total_uncompressed = total_uncompressed.saturating_add(out.len());
                    out
                }
                other => {
                    return Err(format!(
                        "unsupported ZIP compression method {other} for '{}'",
                        entry.name
                    ));
                }
            };

            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create directory for '{out_rel}': {e}"))?;
            }
            bbe_core::write_atomic_bytes(&out_path, &payload)
                .map_err(|e| format!("failed to write ZIP entry '{out_rel}': {e}"))?;
            extracted.push(out_rel);
        }

        Ok(extracted)
    }

    pub fn inspect_metadata(&self, rel_path: &str) -> Result<String, String> {
        let normalized = normalize_rel(rel_path)?;
        let path = self.resolve_safe(&normalized)?;
        let meta = fs::metadata(&path)
            .map_err(|e| format!("failed to inspect '{}': {e}", normalized))?;
        let is_dir = meta.is_dir();
        let kind = AssetFileKind::from_path(&path, is_dir);
        let size_bytes = if is_dir { 0 } else { meta.len() };
        let size_label = format_byte_size(size_bytes);
        let kind_label = match kind {
            AssetFileKind::Folder => "Folder",
            AssetFileKind::Texture => "Texture",
            AssetFileKind::Mesh => "Mesh",
            AssetFileKind::Script => "Script",
            AssetFileKind::Scene => "Scene",
            AssetFileKind::Audio => "Audio",
            AssetFileKind::Material => "Material",
            AssetFileKind::Config => "Config",
            AssetFileKind::Archive => "Archive",
            AssetFileKind::Unknown => "File",
        };

        let mut parts = vec![format!("Kind: {kind_label}"), format!("Size: {size_label}")];

        match kind {
            AssetFileKind::Mesh => {
                if let Ok(mesh) = crate::mesh_import::load_model_file(&path) {
                    let verts = mesh.positions.len();
                    let tris = mesh.indices.len() / 3;
                    let bmin = mesh.bounds_min;
                    let bmax = mesh.bounds_max;
                    let tex_count = mesh.embedded_textures.len();
                    parts.push(format!("Vertices: {verts}, Triangles: {tris}"));
                    parts.push(format!(
                        "Bounds: [{:.2}, {:.2}, {:.2}] .. [{:.2}, {:.2}, {:.2}]",
                        bmin[0], bmin[1], bmin[2], bmax[0], bmax[1], bmax[2]
                    ));
                    parts.push(format!("Embedded Textures: {tex_count}"));
                }
            }
            AssetFileKind::Texture => {
                if let Ok(bytes) = fs::read(&path) {
                    if let Some((w, h)) = probe_image_dimensions(&bytes) {
                        parts.push(format!("Dimensions: {w}x{h}"));
                    }
                }
            }
            AssetFileKind::Archive => {
                if let Ok(bytes) = fs::read(&path) {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_default();
                    if ext == "bbpak" {
                        if let Ok(arc) = crate::BbpakArchive::from_bytes(&bytes) {
                            parts.push(format!("Entries: {}", arc.len()));
                        }
                    } else if ext == "zip" {
                        if let Ok(entries) = parse_zip_central_directory(&bytes) {
                            parts.push(format!("Entries: {}", entries.len()));
                        }
                    }
                }
            }
            _ => {}
        }

        Ok(parts.join(" | "))
    }
}

fn parse_safe_segments(rel: &str) -> Result<Vec<String>, String> {
    if rel.contains('\0') {
        return Err("path contains NUL byte".to_string());
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err(format!("absolute path is not allowed: {rel}"));
    }
    if Path::new(rel).is_absolute() {
        return Err(format!("absolute path is not allowed: {rel}"));
    }

    let mut segments = Vec::new();
    for raw_part in rel.split(['/', '\\']) {
        if raw_part.is_empty() || raw_part == "." {
            continue;
        }
        if raw_part == ".." {
            return Err(format!("path traversal is not allowed: {rel}"));
        }
        if raw_part.len() >= 2 && raw_part.as_bytes()[1] == b':' {
            return Err(format!("drive prefix is not allowed: {rel}"));
        }
        let part_path = Path::new(raw_part);
        let mut comps = part_path.components();
        match (comps.next(), comps.next()) {
            (Some(Component::Normal(_)), None) => segments.push(raw_part.to_string()),
            _ => return Err(format!("invalid path segment '{raw_part}' in '{rel}'")),
        }
    }
    Ok(segments)
}

fn normalize_rel(rel: &str) -> Result<String, String> {
    let segments = parse_safe_segments(rel)?;
    Ok(segments.join("/"))
}

fn join_rel(base: &str, name: &str) -> String {
    if base.is_empty() {
        name.to_string()
    } else {
        format!("{base}/{name}")
    }
}

fn parent_of_rel(rel: &str) -> &str {
    match rel.rfind('/') {
        Some(idx) => &rel[..idx],
        None => "",
    }
}

fn validate_single_name(name: &str) -> Result<&str, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("entry name must not be empty".to_string());
    }
    if trimmed == "." || trimmed == ".." {
        return Err(format!("invalid entry name: {trimmed}"));
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed.contains('\0') {
        return Err(format!("entry name contains illegal path characters: {trimmed}"));
    }
    Ok(trimmed)
}

fn sanitize_filename(filename: &str) -> Result<String, String> {
    let base = filename
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();

    let mut out = String::with_capacity(base.len());
    for ch in base.chars() {
        if ch == '\0' || ch.is_control() {
            continue;
        }
        match ch {
            ':' | '*' | '?' | '"' | '<' | '>' | '|' => out.push('_'),
            _ => out.push(ch),
        }
    }

    let cleaned = out.trim().to_string();
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        return Err(format!("invalid filename after sanitization: '{filename}'"));
    }
    Ok(cleaned)
}

fn is_hidden_ignored(name: &str) -> bool {
    if !name.starts_with('.') {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower != ".bb" && !lower.ends_with(".bb")
}

fn split_stem_ext(name: &str, is_dir: bool) -> (&str, &str) {
    if is_dir {
        return (name, "");
    }
    match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    }
}

fn next_copy_name(parent_dir: &Path, name: &str, is_dir: bool, force_suffix: bool) -> String {
    if !force_suffix {
        let direct = parent_dir.join(name);
        if !direct.exists() && fs::symlink_metadata(&direct).is_err() {
            return name.to_string();
        }
    }

    let (stem, ext) = split_stem_ext(name, is_dir);
    let first = format!("{stem}_copy{ext}");
    let first_path = parent_dir.join(&first);
    if !first_path.exists() && fs::symlink_metadata(&first_path).is_err() {
        return first;
    }

    let mut index = 2u32;
    loop {
        let candidate = format!("{stem}_copy_{index}{ext}");
        let candidate_path = parent_dir.join(&candidate);
        if !candidate_path.exists() && fs::symlink_metadata(&candidate_path).is_err() {
            return candidate;
        }
        index += 1;
    }
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst)
        .map_err(|e| format!("failed to create directory '{}': {e}", dst.display()))?;
    let entries = fs::read_dir(src)
        .map_err(|e| format!("failed to read source directory '{}': {e}", src.display()))?;

    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to iterate directory: {e}"))?;
        let src_child = entry.path();
        let dst_child = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_child)
            .map_err(|e| format!("failed to read metadata '{}': {e}", src_child.display()))?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            copy_dir_recursive(&src_child, &dst_child)?;
        } else {
            fs::copy(&src_child, &dst_child)
                .map_err(|e| format!("failed to copy file '{}': {e}", src_child.display()))?;
        }
    }
    Ok(())
}

fn collect_kind_recursive(
    canonical_root: &Path,
    current_dir: &Path,
    current_rel: &str,
    target_kind: AssetFileKind,
    visited_dirs: &mut HashSet<PathBuf>,
    out: &mut Vec<String>,
) {
    let entries = match fs::read_dir(current_dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_hidden_ignored(&name) {
            continue;
        }
        let path = entry.path();
        let sym_meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let effective = if sym_meta.file_type().is_symlink() {
            match fs::canonicalize(&path) {
                Ok(resolved) if resolved.starts_with(canonical_root) => resolved,
                _ => continue,
            }
        } else {
            path
        };

        let meta = match fs::metadata(&effective) {
            Ok(m) => m,
            Err(_) => continue,
        };

        let rel = join_rel(current_rel, &name);
        if meta.is_dir() {
            if let Ok(canon_dir) = fs::canonicalize(&effective) {
                if visited_dirs.insert(canon_dir) {
                    collect_kind_recursive(
                        canonical_root,
                        &effective,
                        &rel,
                        target_kind,
                        visited_dirs,
                        out,
                    );
                }
            }
        } else if AssetFileKind::from_path(&effective, false) == target_kind {
            out.push(rel);
        }
    }
}

struct ZipEntryHeader {
    name: String,
    compression_method: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

fn read_u16_le_zip(bytes: &[u8], off: usize) -> Result<u16, String> {
    let slice = bytes
        .get(off..off + 2)
        .ok_or_else(|| "unexpected EOF in ZIP header".to_string())?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le_zip(bytes: &[u8], off: usize) -> Result<u32, String> {
    let slice = bytes
        .get(off..off + 4)
        .ok_or_else(|| "unexpected EOF in ZIP header".to_string())?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn parse_zip_central_directory(bytes: &[u8]) -> Result<Vec<ZipEntryHeader>, String> {
    if bytes.len() < 22 {
        return Err("ZIP archive too short".to_string());
    }
    let min_eocd_pos = bytes.len().saturating_sub(22 + 65535);
    let mut eocd_pos: Option<usize> = None;
    let mut pos = bytes.len() - 22;
    loop {
        if read_u32_le_zip(bytes, pos)? == ZIP_EOCD_SIG {
            let comment_len = usize::from(read_u16_le_zip(bytes, pos + 20)?);
            if pos + 22 + comment_len == bytes.len() {
                eocd_pos = Some(pos);
                break;
            }
        }
        if pos == min_eocd_pos {
            break;
        }
        pos -= 1;
    }

    let eocd = eocd_pos.ok_or_else(|| "ZIP end-of-central-directory signature not found".to_string())?;
    let entry_count = usize::from(read_u16_le_zip(bytes, eocd + 10)?);
    let cd_size = read_u32_le_zip(bytes, eocd + 12)? as usize;
    let cd_offset = read_u32_le_zip(bytes, eocd + 16)? as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| "ZIP central directory overflow".to_string())?;
    if cd_end > bytes.len() {
        return Err("ZIP central directory out of bounds".to_string());
    }

    let mut entries = Vec::with_capacity(entry_count);
    let mut cursor = cd_offset;
    for _ in 0..entry_count {
        if cursor + 46 > cd_end {
            return Err("ZIP central directory entry truncated".to_string());
        }
        if read_u32_le_zip(bytes, cursor)? != ZIP_CD_SIG {
            return Err("invalid ZIP central directory signature".to_string());
        }
        let compression_method = read_u16_le_zip(bytes, cursor + 10)?;
        let compressed_size = read_u32_le_zip(bytes, cursor + 20)? as usize;
        let uncompressed_size = read_u32_le_zip(bytes, cursor + 24)? as usize;
        let name_len = usize::from(read_u16_le_zip(bytes, cursor + 28)?);
        let extra_len = usize::from(read_u16_le_zip(bytes, cursor + 30)?);
        let comment_len = usize::from(read_u16_le_zip(bytes, cursor + 32)?);
        let local_header_offset = read_u32_le_zip(bytes, cursor + 42)? as usize;

        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| "ZIP filename length overflow".to_string())?;
        if name_end > cd_end {
            return Err("ZIP central directory filename out of bounds".to_string());
        }
        let name = std::str::from_utf8(&bytes[name_start..name_end])
            .map_err(|_| "ZIP entry name is not valid UTF-8".to_string())?
            .to_string();

        let next_cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| "ZIP central directory cursor overflow".to_string())?;
        if next_cursor > cd_end {
            return Err("ZIP central directory extra/comment out of bounds".to_string());
        }
        cursor = next_cursor;

        entries.push(ZipEntryHeader {
            name,
            compression_method,
            compressed_size,
            uncompressed_size,
            local_header_offset,
        });
    }

    Ok(entries)
}

fn extract_zip_entry_compressed_slice<'a>(
    bytes: &'a [u8],
    entry: &ZipEntryHeader,
) -> Result<&'a [u8], String> {
    let off = entry.local_header_offset;
    if off + 30 > bytes.len() {
        return Err(format!("ZIP local header out of bounds for '{}'", entry.name));
    }
    if read_u32_le_zip(bytes, off)? != ZIP_LFH_SIG {
        return Err(format!("invalid ZIP local header signature for '{}'", entry.name));
    }
    let name_len = usize::from(read_u16_le_zip(bytes, off + 26)?);
    let extra_len = usize::from(read_u16_le_zip(bytes, off + 28)?);
    let data_start = off
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| "ZIP local header data offset overflow".to_string())?;
    let data_end = data_start
        .checked_add(entry.compressed_size)
        .ok_or_else(|| "ZIP compressed slice overflow".to_string())?;
    if data_end > bytes.len() {
        return Err(format!("ZIP entry payload out of bounds for '{}'", entry.name));
    }
    Ok(&bytes[data_start..data_end])
}

fn format_byte_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.2} MB", (bytes as f64) / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", (bytes as f64) / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn probe_image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 24 && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A] {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    if bytes.len() >= 26 && &bytes[0..2] == b"BM" {
        let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]).unsigned_abs();
        let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).unsigned_abs();
        return Some((w, h));
    }
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let w = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let h = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        return Some((w, h));
    }
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        if &bytes[12..16] == b"VP8X" {
            let w = 1 + (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16));
            let h = 1 + (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16));
            return Some((w, h));
        }
        if &bytes[12..16] == b"VP8 " {
            let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            return Some((w, h));
        }
        if &bytes[12..16] == b"VP8L" && bytes.len() >= 25 {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return Some((w, h));
        }
    }
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if i + 2 > bytes.len() {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            if matches!(marker, 0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF) && seg_len >= 7 {
                let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                return Some((w, h));
            }
            i += seg_len;
        }
    }
    if bytes.len() >= 18 && bytes[2] <= 11 && bytes[16] % 8 == 0 && bytes[16] >= 8 {
        let w = u32::from(u16::from_le_bytes([bytes[12], bytes[13]]));
        let h = u32::from(u16::from_le_bytes([bytes[14], bytes[15]]));
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempProject {
        path: PathBuf,
    }

    impl TempProject {
        fn new(label: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "bbe_file_manager_test_{}_{}_{}",
                std::process::id(),
                label,
                id
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self { path: dir }
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn classifies_all_asset_file_kinds() {
        assert_eq!(AssetFileKind::from_path(Path::new("dir"), true), AssetFileKind::Folder);
        for ext in ["png", "jpg", "jpeg", "webp", "bmp", "tga", "PNG"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Texture);
        }
        for ext in ["obj", "glb", "gltf", "fbx", "stl", "ply", "dae", "off", "blend", "GLB"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Mesh);
        }
        for ext in ["bbpak", "zip", "ZIP"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Archive);
        }
        assert_eq!(AssetFileKind::from_extension("bb"), AssetFileKind::Script);
        for ext in ["json", "bbscene"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Scene);
        }
        for ext in ["wav", "ogg", "mp3"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Audio);
        }
        for ext in ["mat", "bbmat"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Material);
        }
        for ext in ["toml", "txt", "md"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Config);
        }
        assert_eq!(AssetFileKind::from_extension("bin"), AssetFileKind::Unknown);
    }

    #[test]
    fn rejects_traversal_absolute_and_symlink_escapes() {
        let tmp = TempProject::new("sandbox");
        let outside = TempProject::new("outside");
        fs::write(outside.path.join("secret.txt"), b"top-secret").unwrap();

        let mgr = ProjectFileManager::new(&tmp.path).unwrap();
        assert!(mgr.resolve_safe("../secret.txt").is_err());
        assert!(mgr.resolve_safe("assets/../../etc/passwd").is_err());
        assert!(mgr.resolve_safe("/etc/passwd").is_err());
        assert!(mgr.resolve_safe("\\windows\\system32").is_err());
        assert!(mgr.resolve_safe("C:\\temp\\a.txt").is_err());
        assert!(mgr.resolve_safe("bad\0name").is_err());

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside.path, tmp.path.join("escape_link")).unwrap();
            assert!(mgr.resolve_safe("escape_link").is_err());
            assert!(mgr.resolve_safe("escape_link/secret.txt").is_err());
            assert!(mgr.resolve_safe("escape_link/new_file.txt").is_err());
        }
    }

    #[test]
    fn lists_sorted_entries_and_filters_hidden_except_bb() {
        let tmp = TempProject::new("list");
        fs::create_dir(tmp.path.join("zeta")).unwrap();
        fs::create_dir(tmp.path.join("Alpha")).unwrap();
        fs::create_dir(tmp.path.join(".git")).unwrap();
        fs::write(tmp.path.join(".DS_Store"), b"x").unwrap();
        fs::write(tmp.path.join(".bb"), b"bite x = 1;").unwrap();
        fs::write(tmp.path.join("player.bb"), b"bite hp = 10;").unwrap();
        fs::write(tmp.path.join("Albedo.png"), b"1234").unwrap();
        fs::write(tmp.path.join("level.bbscene"), b"{}").unwrap();

        let mgr = ProjectFileManager::new(&tmp.path).unwrap();
        let entries = mgr.list_current().unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Alpha", "zeta", ".bb", "Albedo.png", "level.bbscene", "player.bb"]);

        assert!(entries[0].is_dir);
        assert_eq!(entries[0].kind, AssetFileKind::Folder);
        assert_eq!(entries[2].kind, AssetFileKind::Script);
        assert_eq!(entries[3].kind, AssetFileKind::Texture);
        assert_eq!(entries[3].size_bytes, 4);
        assert_eq!(entries[4].kind, AssetFileKind::Scene);
    }

    #[test]
    fn navigation_and_breadcrumbs_work() {
        let tmp = TempProject::new("nav");
        let mut mgr = ProjectFileManager::new(&tmp.path).unwrap();
        assert_eq!(mgr.breadcrumbs(), vec![("Project".to_string(), String::new())]);
        assert!(!mgr.navigate_up());

        let assets = mgr.create_folder("assets").unwrap();
        assert_eq!(assets, "assets");
        mgr.navigate_into(&assets).unwrap();

        let textures = mgr.create_folder("textures").unwrap();
        assert_eq!(textures, "assets/textures");
        mgr.navigate_into(&textures).unwrap();

        assert_eq!(
            mgr.breadcrumbs(),
            vec![
                ("Project".to_string(), String::new()),
                ("assets".to_string(), "assets".to_string()),
                ("textures".to_string(), "assets/textures".to_string()),
            ]
        );

        assert!(mgr.navigate_up());
        assert_eq!(mgr.current_rel(), "assets");
        assert!(mgr.navigate_up());
        assert_eq!(mgr.current_rel(), "");
        assert!(!mgr.navigate_up());
    }

    #[test]
    fn create_rename_delete_and_duplicate_entries() {
        let tmp = TempProject::new("crud");
        let mgr = ProjectFileManager::new(&tmp.path).unwrap();

        let folder = mgr.create_folder("meshes").unwrap();
        assert_eq!(folder, "meshes");
        assert!(mgr.create_folder("meshes").is_err());

        let renamed_folder = mgr.rename_entry("meshes", "models").unwrap();
        assert_eq!(renamed_folder, "models");
        assert!(tmp.path.join("models").is_dir());
        assert!(!tmp.path.join("meshes").exists());

        fs::write(tmp.path.join("hero.png"), b"pngdata").unwrap();
        let dup1 = mgr.duplicate_entry("hero.png").unwrap();
        let dup2 = mgr.duplicate_entry("hero.png").unwrap();
        assert_eq!(dup1, "hero_copy.png");
        assert_eq!(dup2, "hero_copy_2.png");
        assert_eq!(fs::read(tmp.path.join("hero_copy.png")).unwrap(), b"pngdata");
        assert_eq!(fs::read(tmp.path.join("hero_copy_2.png")).unwrap(), b"pngdata");

        fs::write(tmp.path.join("models/cube.obj"), b"v 0 0 0").unwrap();
        let dup_dir = mgr.duplicate_entry("models").unwrap();
        assert_eq!(dup_dir, "models_copy");
        assert_eq!(fs::read(tmp.path.join("models_copy/cube.obj")).unwrap(), b"v 0 0 0");

        mgr.delete_entry("models_copy").unwrap();
        assert!(!tmp.path.join("models_copy").exists());
        mgr.delete_entry("hero_copy_2.png").unwrap();
        assert!(!tmp.path.join("hero_copy_2.png").exists());
    }

    #[test]
    fn copy_paste_file_and_recursive_folder() {
        let tmp = TempProject::new("copypaste");
        let mut mgr = ProjectFileManager::new(&tmp.path).unwrap();

        fs::write(tmp.path.join("stone.png"), b"img").unwrap();
        mgr.set_clipboard(ClipboardMode::Copy, "stone.png").unwrap();
        let pasted1 = mgr.paste_into_current().unwrap();
        let pasted2 = mgr.paste_into_current().unwrap();
        assert_eq!(pasted1, "stone_copy.png");
        assert_eq!(pasted2, "stone_copy_2.png");
        assert!(mgr.clipboard().is_some());

        fs::create_dir_all(tmp.path.join("pack/nested")).unwrap();
        fs::write(tmp.path.join("pack/nested/wood.webp"), b"webp").unwrap();
        fs::create_dir(tmp.path.join("dest")).unwrap();

        mgr.set_clipboard(ClipboardMode::Copy, "pack").unwrap();
        mgr.navigate_into("dest").unwrap();
        let pasted_folder = mgr.paste_into_current().unwrap();
        assert_eq!(pasted_folder, "dest/pack");
        assert_eq!(
            fs::read(tmp.path.join("dest/pack/nested/wood.webp")).unwrap(),
            b"webp"
        );
        assert!(tmp.path.join("pack/nested/wood.webp").exists());
    }

    #[test]
    fn cut_paste_into_subfolder_and_reject_self_paste() {
        let tmp = TempProject::new("cutpaste");
        let mut mgr = ProjectFileManager::new(&tmp.path).unwrap();

        fs::create_dir_all(tmp.path.join("src_dir/inner")).unwrap();
        fs::write(tmp.path.join("src_dir/inner/script.bb"), b"on once {}").unwrap();
        fs::create_dir(tmp.path.join("target_dir")).unwrap();

        mgr.set_clipboard(ClipboardMode::Copy, "src_dir").unwrap();
        mgr.navigate_into("src_dir").unwrap();
        assert!(mgr.paste_into_current().is_err());
        mgr.navigate_into("src_dir/inner").unwrap();
        assert!(mgr.paste_into_current().is_err());

        mgr.navigate_into("").unwrap();
        mgr.set_clipboard(ClipboardMode::Cut, "src_dir").unwrap();
        mgr.navigate_into("target_dir").unwrap();
        let moved = mgr.paste_into_current().unwrap();
        assert_eq!(moved, "target_dir/src_dir");
        assert!(mgr.clipboard().is_none());
        assert!(!tmp.path.join("src_dir").exists());
        assert_eq!(
            fs::read(tmp.path.join("target_dir/src_dir/inner/script.bb")).unwrap(),
            b"on once {}"
        );
    }

    #[test]
    fn import_bytes_sanitizes_and_resolves_collisions() {
        let tmp = TempProject::new("import");
        let mut mgr = ProjectFileManager::new(&tmp.path).unwrap();
        mgr.create_folder("textures").unwrap();
        mgr.navigate_into("textures").unwrap();

        let p1 = mgr
            .import_bytes_into_current("../../evil/albedo:1*.png", b"first")
            .unwrap();
        assert_eq!(p1, "textures/albedo_1_.png");
        assert_eq!(fs::read(tmp.path.join(&p1)).unwrap(), b"first");

        let p2 = mgr
            .import_bytes_into_current("albedo:1*.png", b"second")
            .unwrap();
        assert_eq!(p2, "textures/albedo_1__copy.png");
        assert_eq!(fs::read(tmp.path.join(&p2)).unwrap(), b"second");

        assert!(mgr.import_bytes_into_current("..", b"bad").is_err());
    }

    #[test]
    fn list_all_textures_finds_nested_textures_sorted() {
        let tmp = TempProject::new("textures");
        fs::create_dir_all(tmp.path.join("assets/materials")).unwrap();
        fs::create_dir_all(tmp.path.join("assets/ui")).unwrap();
        fs::create_dir_all(tmp.path.join(".hidden")).unwrap();

        fs::write(tmp.path.join("sky.TGA"), b"tga").unwrap();
        fs::write(tmp.path.join("assets/materials/brick_albedo.png"), b"png").unwrap();
        fs::write(tmp.path.join("assets/materials/brick.bbmat"), b"mat").unwrap();
        fs::write(tmp.path.join("assets/ui/icon.webp"), b"webp").unwrap();
        fs::write(tmp.path.join("assets/ui/banner.jpg"), b"jpg").unwrap();
        fs::write(tmp.path.join(".hidden/ignored.png"), b"png").unwrap();

        let mgr = ProjectFileManager::new(&tmp.path).unwrap();
        assert_eq!(
            mgr.list_all_textures(),
            vec![
                "assets/materials/brick_albedo.png".to_string(),
                "assets/ui/banner.jpg".to_string(),
                "assets/ui/icon.webp".to_string(),
                "sky.TGA".to_string(),
            ]
        );
    }
    #[test]
    fn list_all_meshes_and_audio_finds_nested_files_sorted() {
        let tmp = TempProject::new("meshes_audio");
        fs::create_dir_all(tmp.path.join("models/props")).unwrap();
        fs::create_dir_all(tmp.path.join("sfx")).unwrap();

        fs::write(tmp.path.join("models/hero.glb"), b"glb").unwrap();
        fs::write(tmp.path.join("models/props/crate.stl"), b"stl").unwrap();
        fs::write(tmp.path.join("models/props/statue.blend"), b"blend").unwrap();
        fs::write(tmp.path.join("sfx/jump.wav"), b"wav").unwrap();
        fs::write(tmp.path.join("bgm.ogg"), b"ogg").unwrap();

        let mgr = ProjectFileManager::new(&tmp.path).unwrap();
        assert_eq!(
            mgr.list_all_meshes(),
            vec![
                "models/hero.glb".to_string(),
                "models/props/crate.stl".to_string(),
                "models/props/statue.blend".to_string(),
            ]
        );
        assert_eq!(
            mgr.list_all_audio(),
            vec!["bgm.ogg".to_string(), "sfx/jump.wav".to_string()]
        );
    }

    #[test]
    fn unpack_bbpak_extracts_safely_and_rejects_traversal() {
        let tmp = TempProject::new("bbpak");
        let mgr = ProjectFileManager::new(&tmp.path).unwrap();

        let mut writer = crate::BbpakWriter::new();
        writer
            .add_asset("meshes/cube.obj", crate::AssetKind::Mesh, b"v 0 0 0".to_vec())
            .unwrap();
        writer
            .add_asset("textures/albedo.png", crate::AssetKind::Texture, b"png".to_vec())
            .unwrap();
        let pak = writer.finish();

        let extracted = mgr.unpack_bbpak(&pak, "imported").unwrap();
        assert_eq!(
            extracted,
            vec![
                "imported/meshes/cube.obj".to_string(),
                "imported/textures/albedo.png".to_string(),
            ]
        );
        assert_eq!(
            fs::read(tmp.path.join("imported/meshes/cube.obj")).unwrap(),
            b"v 0 0 0"
        );

        let mut evil = crate::BbpakWriter::new();
        evil.add_asset("../escape.txt", crate::AssetKind::Script, b"bad".to_vec())
            .unwrap();
        let evil_pak = evil.finish();
        assert!(mgr.unpack_bbpak(&evil_pak, "imported").is_err());
    }

    #[test]
    fn unpack_zip_supports_store_deflate_and_rejects_traversal() {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        let tmp = TempProject::new("zip");
        let mgr = ProjectFileManager::new(&tmp.path).unwrap();

        let raw_payload = b"hello stored zip entry".to_vec();
        let deflate_src = b"repeated repeated repeated repeated deflate payload!".to_vec();
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&deflate_src).unwrap();
        let deflated_payload = enc.finish().unwrap();

        let zip_bytes = build_test_zip(&[
            ("sub/stored.txt", 0u16, &raw_payload, raw_payload.len()),
            ("sub/deflated.txt", 8u16, &deflated_payload, deflate_src.len()),
        ]);

        let extracted = mgr.unpack_zip(&zip_bytes, "packs").unwrap();
        assert_eq!(
            extracted,
            vec![
                "packs/sub/stored.txt".to_string(),
                "packs/sub/deflated.txt".to_string(),
            ]
        );
        assert_eq!(
            fs::read(tmp.path.join("packs/sub/stored.txt")).unwrap(),
            raw_payload
        );
        assert_eq!(
            fs::read(tmp.path.join("packs/sub/deflated.txt")).unwrap(),
            deflate_src
        );

        let evil_zip = build_test_zip(&[("../evil.txt", 0u16, b"no", 2)]);
        assert!(mgr.unpack_zip(&evil_zip, "packs").is_err());
    }

    #[test]
    fn unpack_zip_rejects_oversized_entry_and_deflate_bomb() {
        use flate2::write::DeflateEncoder;
        use flate2::Compression;
        use std::io::Write;

        let tmp = TempProject::new("zip_bomb");
        let mgr = ProjectFileManager::new(&tmp.path).unwrap();

        let crafted_oversized_zip = build_test_zip(&[(
            "oversized.bin",
            0u16,
            b"tiny",
            ZIP_MAX_ENTRY_UNCOMPRESSED_BYTES + 1,
        )]);
        let err = mgr
            .unpack_zip(&crafted_oversized_zip, "packs")
            .unwrap_err();
        assert!(err.contains("entry limit"));
        assert!(!tmp.path.join("packs/oversized.bin").exists());

        let bomb_raw = vec![0u8; 32 * 1024];
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::best());
        enc.write_all(&bomb_raw).unwrap();
        let bomb_deflated = enc.finish().unwrap();

        let forged_deflate_bomb_zip =
            build_test_zip(&[("bomb.bin", 8u16, &bomb_deflated, 16)]);
        let bomb_err = mgr
            .unpack_zip_with_limits(&forged_deflate_bomb_zip, "packs", 4096, 16384)
            .unwrap_err();
        assert!(bomb_err.contains("entry limit"));
        assert!(!tmp.path.join("packs/bomb.bin").exists());

        let chunk_raw = vec![0x42u8; 3072];
        let mut enc_chunk = DeflateEncoder::new(Vec::new(), Compression::best());
        enc_chunk.write_all(&chunk_raw).unwrap();
        let chunk_deflated = enc_chunk.finish().unwrap();

        let total_overflow_zip = build_test_zip(&[
            ("a.bin", 8u16, &chunk_deflated, 16),
            ("b.bin", 8u16, &chunk_deflated, 16),
        ]);
        let total_err = mgr
            .unpack_zip_with_limits(&total_overflow_zip, "packs", 4096, 5000)
            .unwrap_err();
        assert!(total_err.contains("total decompressed limit"));
        assert!(!tmp.path.join("packs/b.bin").exists());
    }

    #[test]
    fn inspect_metadata_reports_mesh_and_texture_info() {
        let tmp = TempProject::new("inspect");
        let mgr = ProjectFileManager::new(&tmp.path).unwrap();

        fs::write(
            tmp.path.join("tri.obj"),
            "v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3
",
        )
        .unwrap();
        let mesh_info = mgr.inspect_metadata("tri.obj").unwrap();
        assert!(mesh_info.contains("Kind: Mesh"));
        assert!(mesh_info.contains("Vertices: 3, Triangles: 1"));

        let mut png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&256u32.to_be_bytes());
        png.extend_from_slice(&128u32.to_be_bytes());
        fs::write(tmp.path.join("tex.png"), &png).unwrap();

        let tex_info = mgr.inspect_metadata("tex.png").unwrap();
        assert!(tex_info.contains("Kind: Texture"));
        assert!(tex_info.contains("Dimensions: 256x128"));
    }

    fn build_test_zip(entries: &[(&str, u16, &[u8], usize)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut cd = Vec::new();
        for &(name, method, comp_data, uncomp_len) in entries {
            let local_off = out.len() as u32;
            let name_bytes = name.as_bytes();
            out.extend_from_slice(&ZIP_LFH_SIG.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(comp_data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(uncomp_len as u32).to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(comp_data);

            cd.extend_from_slice(&ZIP_CD_SIG.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&20u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&method.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&(comp_data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(uncomp_len as u32).to_le_bytes());
            cd.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u16.to_le_bytes());
            cd.extend_from_slice(&0u32.to_le_bytes());
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(name_bytes);
        }
        let cd_off = out.len() as u32;
        let cd_size = cd.len() as u32;
        out.extend_from_slice(&cd);

        out.extend_from_slice(&ZIP_EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }
}

