use flate2::read::{GzDecoder, ZlibDecoder};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const MAX_DECOMPRESSED_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_VERTICES: usize = 2_000_000;
pub const MAX_INDICES: usize = 6_000_000;
#[allow(dead_code)]
pub const MAX_TEXTURES: usize = 256;
pub const MAX_NESTING_DEPTH: usize = 64;

pub fn read_bounded_zlib(input: &[u8], max_bytes: u64) -> Result<Vec<u8>, String> {
    read_bounded(ZlibDecoder::new(input), max_bytes, "zlib")
}

pub fn read_bounded_gzip(input: &[u8], max_bytes: u64) -> Result<Vec<u8>, String> {
    read_bounded(GzDecoder::new(input), max_bytes, "gzip")
}

fn read_bounded<R: Read>(reader: R, max_bytes: u64, label: &str) -> Result<Vec<u8>, String> {
    let limit = max_bytes.saturating_add(1);
    let mut out = Vec::new();
    reader
        .take(limit)
        .read_to_end(&mut out)
        .map_err(|err| format!("{label}: decompression failed: {err}"))?;
    if (out.len() as u64) > max_bytes {
        return Err(format!(
            "{label}: decompressed size exceeds limit of {max_bytes} bytes"
        ));
    }
    Ok(out)
}

pub fn checked_alloc_count(
    count: usize,
    elem_size: usize,
    max_bytes: usize,
    label: &str,
) -> Result<usize, String> {
    let total = count
        .checked_mul(elem_size)
        .ok_or_else(|| format!("{label}: allocation size exceeds limit"))?;
    if total > max_bytes {
        return Err(format!("{label}: allocation size exceeds limit"));
    }
    Ok(count)
}

pub fn safe_resolve_companion_path(base_dir: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() || rel.as_bytes().contains(&0) {
        return None;
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return None;
    }
    let bytes = rel.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return None;
    }

    let normalized_rel = rel.replace('\\', "/");
    let mut candidate = base_dir.to_path_buf();
    let mut has_normal = false;

    for component in Path::new(&normalized_rel).components() {
        match component {
            Component::Normal(part) => {
                if part.is_empty() {
                    return None;
                }
                candidate.push(part);
                has_normal = true;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return None;
            }
        }
    }

    if !has_normal {
        return None;
    }

    if base_dir.exists() {
        let canon_base = base_dir.canonicalize().ok()?;
        let mut prefix = base_dir.to_path_buf();
        let rel = candidate.strip_prefix(base_dir).ok()?;
        for comp in rel.components() {
            prefix.push(comp);
            match std::fs::symlink_metadata(&prefix) {
                Ok(meta) => {
                    if meta.file_type().is_symlink() {
                        return None;
                    }
                    let canon_prefix = prefix.canonicalize().ok()?;
                    if !canon_prefix.starts_with(&canon_base) {
                        return None;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                Err(_) => return None,
            }
        }
    }

    Some(candidate)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::{GzEncoder, ZlibEncoder};
    use std::io::Write;

    fn compress_zlib(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    fn compress_gzip(data: &[u8]) -> Vec<u8> {
        let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn bounded_zlib_accepts_normal_and_rejects_bomb() {
        let normal = b"bbe-asset-payload-normal";
        let compressed = compress_zlib(normal);
        let decoded = read_bounded_zlib(&compressed, normal.len() as u64).unwrap();
        assert_eq!(decoded, normal);

        let bomb_raw = vec![0u8; 64 * 1024];
        let bomb_compressed = compress_zlib(&bomb_raw);
        assert!(bomb_compressed.len() < 1024);
        let err = read_bounded_zlib(&bomb_compressed, 1024).unwrap_err();
        assert!(err.contains("exceeds limit"));
    }

    #[test]
    fn bounded_gzip_accepts_normal_and_rejects_bomb() {
        let normal = b"bbe-asset-gzip-payload";
        let compressed = compress_gzip(normal);
        let decoded = read_bounded_gzip(&compressed, normal.len() as u64).unwrap();
        assert_eq!(decoded, normal);

        let bomb_raw = vec![0u8; 64 * 1024];
        let bomb_compressed = compress_gzip(&bomb_raw);
        assert!(bomb_compressed.len() < 1024);
        let err = read_bounded_gzip(&bomb_compressed, 1024).unwrap_err();
        assert!(err.contains("exceeds limit"));
    }

    #[test]
    fn checked_alloc_count_validates_overflow_and_bounds() {
        assert_eq!(checked_alloc_count(128, 16, 4096, "vertices"), Ok(128));
        assert_eq!(checked_alloc_count(256, 16, 4096, "vertices"), Ok(256));

        let overflow = checked_alloc_count(usize::MAX, 16, 4096, "vertices").unwrap_err();
        assert_eq!(overflow, "vertices: allocation size exceeds limit");

        let oversized = checked_alloc_count(257, 16, 4096, "indices").unwrap_err();
        assert_eq!(oversized, "indices: allocation size exceeds limit");
    }

    #[test]
    fn safe_resolve_companion_path_validates_and_blocks_escapes() {
        let base = PathBuf::from("/tmp/bbe_virtual_base");
        assert_eq!(
            safe_resolve_companion_path(&base, "textures/albedo.png"),
            Some(base.join("textures").join("albedo.png"))
        );
        assert_eq!(
            safe_resolve_companion_path(&base, "./materials/metal.mtl"),
            Some(base.join("materials").join("metal.mtl"))
        );
        assert_eq!(
            safe_resolve_companion_path(&base, "sub\\tex.png"),
            Some(base.join("sub").join("tex.png"))
        );

        assert!(safe_resolve_companion_path(&base, "").is_none());
        assert!(safe_resolve_companion_path(&base, ".").is_none());
        assert!(safe_resolve_companion_path(&base, "../secret.txt").is_none());
        assert!(safe_resolve_companion_path(&base, "a/../../secret.txt").is_none());
        assert!(safe_resolve_companion_path(&base, "..\\secret.txt").is_none());
        assert!(safe_resolve_companion_path(&base, "/etc/passwd").is_none());
        assert!(safe_resolve_companion_path(&base, "\\etc\\passwd").is_none());
        assert!(safe_resolve_companion_path(&base, "C:\\foo").is_none());
        assert!(safe_resolve_companion_path(&base, "c:/foo/bar.png").is_none());
        assert!(safe_resolve_companion_path(&base, "tex\0.png").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn safe_resolve_companion_path_blocks_symlink_escape() {
        use std::sync::atomic::{AtomicU64, Ordering};

        static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "bbe_import_guard_test_{}_{}",
            std::process::id(),
            id
        ));
        let base = root.join("base");
        std::fs::create_dir_all(&base).unwrap();

        let outside = root.join("outside.txt");
        std::fs::write(&outside, b"secret").unwrap();

        let inside = base.join("inside.txt");
        std::fs::write(&inside, b"ok").unwrap();

        let link = base.join("escape.txt");
        std::os::unix::fs::symlink(&outside, &link).unwrap();

        assert_eq!(
            safe_resolve_companion_path(&base, "inside.txt"),
            Some(inside)
        );
        assert!(safe_resolve_companion_path(&base, "escape.txt").is_none());

        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn companion_path_rejects_intermediate_symlink_for_missing_leaf() {
        use std::os::unix::fs::symlink;
        let tmp = std::env::temp_dir().join(format!(
            "bbe_ig_sym_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let base = tmp.join("base");
        let outside = tmp.join("outside");
        std::fs::create_dir_all(&base).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        symlink(&outside, base.join("escape")).unwrap();
        assert!(safe_resolve_companion_path(&base, "escape/nonexistent.bin").is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
