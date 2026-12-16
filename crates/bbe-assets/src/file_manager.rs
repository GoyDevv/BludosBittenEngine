use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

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
            "glb" | "gltf" | "obj" | "fbx" => Self::Mesh,
            "bb" => Self::Script,
            "json" | "bbscene" => Self::Scene,
            "wav" | "ogg" | "mp3" => Self::Audio,
            "mat" | "bbmat" => Self::Material,
            "toml" | "txt" | "md" => Self::Config,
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
        let canonical_root = match fs::canonicalize(&self.root) {
            Ok(p) => p,
            Err(_) => return Vec::new(),
        };
        let mut results = Vec::new();
        let mut visited_dirs = HashSet::new();
        visited_dirs.insert(canonical_root.clone());
        collect_textures_recursive(
            &canonical_root,
            &canonical_root,
            "",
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
        fs::write(&dst_path, bytes)
            .map_err(|e| format!("failed to write imported file '{dst_rel}': {e}"))?;
        Ok(dst_rel)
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
        let meta = fs::metadata(&src_child)
            .map_err(|e| format!("failed to read metadata '{}': {e}", src_child.display()))?;
        if meta.is_dir() {
            copy_dir_recursive(&src_child, &dst_child)?;
        } else {
            fs::copy(&src_child, &dst_child)
                .map_err(|e| format!("failed to copy file '{}': {e}", src_child.display()))?;
        }
    }
    Ok(())
}

fn collect_textures_recursive(
    canonical_root: &Path,
    current_dir: &Path,
    current_rel: &str,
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
                    collect_textures_recursive(
                        canonical_root,
                        &effective,
                        &rel,
                        visited_dirs,
                        out,
                    );
                }
            }
        } else if AssetFileKind::from_path(&effective, false) == AssetFileKind::Texture {
            out.push(rel);
        }
    }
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
        for ext in ["glb", "gltf", "obj", "fbx"] {
            assert_eq!(AssetFileKind::from_extension(ext), AssetFileKind::Mesh);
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
}
