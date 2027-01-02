use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "failed to create parent directory {}: {e}",
                parent.display()
            )
        })?;
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .unwrap_or("tmp");
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(".{file_name}.tmp.{}.{seq}", std::process::id());
    let tmp_path = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(&tmp_name),
        _ => PathBuf::from(&tmp_name),
    };

    let write_result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "failed to write temporary file {}: {err}",
            tmp_path.display()
        ));
    }

    if let Err(err) = replace_file_safely(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "failed to rename temporary file {} to {}: {err}",
            tmp_path.display(),
            path.display()
        ));
    }

    Ok(())
}


fn replace_file_safely(from: &Path, to: &Path) -> std::io::Result<()> {
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(err) => {
            #[cfg(windows)]
            {
                if to.exists() {
                    let backup = to.with_extension("bbe_bak");
                    let _ = fs::remove_file(&backup);
                    fs::rename(to, &backup)?;
                    match fs::rename(from, to) {
                        Ok(()) => {
                            let _ = fs::remove_file(&backup);
                            return Ok(());
                        }
                        Err(e2) => {
                            let _ = fs::rename(&backup, to);
                            return Err(e2);
                        }
                    }
                }
            }
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_test_dir(tag: &str) -> PathBuf {
        static DIR_COUNTER: AtomicU64 = AtomicU64::new(0);
        let seq = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "bbe_core_fs_util_{tag}_{}_{seq}",
            std::process::id()
        ))
    }

    #[test]
    fn atomic_create_writes_exact_bytes_without_leftover_tmp() {
        let dir = unique_test_dir("create");
        let target = dir.join("state.bin");
        let payload = b"hello atomic world";

        write_atomic_bytes(&target, payload).expect("atomic create failed");

        let read_back = fs::read(&target).expect("read back failed");
        assert_eq!(read_back, payload);

        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read_dir failed")
            .collect::<Result<Vec<_>, _>>()
            .expect("dir entry error");
        assert_eq!(entries.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_overwrite_replaces_existing_file() {
        let dir = unique_test_dir("overwrite");
        let target = dir.join("config.dat");

        write_atomic_bytes(&target, b"initial longer payload contents")
            .expect("initial write failed");
        write_atomic_bytes(&target, b"short").expect("overwrite shorter failed");
        assert_eq!(fs::read(&target).expect("read failed"), b"short");

        write_atomic_bytes(&target, b"updated even longer replacement payload")
            .expect("overwrite longer failed");
        assert_eq!(
            fs::read(&target).expect("read failed"),
            b"updated even longer replacement payload"
        );

        let entries: Vec<_> = fs::read_dir(&dir)
            .expect("read_dir failed")
            .collect::<Result<Vec<_>, _>>()
            .expect("dir entry error");
        assert_eq!(entries.len(), 1);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_creates_missing_parent_directories() {
        let dir = unique_test_dir("parents");
        let target = dir.join("nested").join("deep").join("asset.bin");
        let payload = [0xDEu8, 0xAD, 0xBE, 0xEF];

        assert!(!target.parent().unwrap().exists());
        write_atomic_bytes(&target, &payload).expect("nested parent create failed");

        assert!(target.exists());
        assert_eq!(fs::read(&target).expect("read failed"), payload);

        let _ = fs::remove_dir_all(&dir);
    }
}
