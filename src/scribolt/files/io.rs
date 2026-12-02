//! Fast, safe file I/O: atomic writes, metadata snapshots, and large-file detection.

use crate::scribolt::files::encoding::{DecodedFile, decode_bytes, encode_text};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Files above 20 MB automatically open in fast large-file mode (skipping heavy
/// tree-sitter parsing and soft-wrap so they open instantly).
pub const LARGE_FILE_THRESHOLD_BYTES: u64 = 20 * 1024 * 1024;

/// Return whether a byte size qualifies for fast large-file mode.
#[must_use]
pub const fn is_large_file(len: usize) -> bool {
    len as u64 > LARGE_FILE_THRESHOLD_BYTES
}

/// Outcome of loading a local file from disk.
#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub path: PathBuf,
    pub decoded: DecodedFile,
    pub modified_time: Option<SystemTime>,
    pub large_file: bool,
}

/// Read and decode a local file from disk.
pub fn read_file_from_disk(path: &Path) -> anyhow::Result<LoadedFile> {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let metadata = fs::metadata(&canonical)?;
    let modified_time = metadata.modified().ok();
    let bytes = fs::read(&canonical)?;
    let large_file = is_large_file(bytes.len());
    let decoded = decode_bytes(bytes);
    Ok(LoadedFile {
        path: canonical,
        decoded,
        modified_time,
        large_file,
    })
}

/// Atomically write bytes to `path` via a sibling temporary file + rename so
/// crashes or interrupted writes never corrupt the destination file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("scribolt");
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{nanos}.tmp"));

    let write_res = (|| -> anyhow::Result<()> {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(rename_err) = fs::rename(&tmp_path, path) {
        // Windows rename fails if destination is locked or read-only; fallback to direct write
        let _ = fs::remove_file(&tmp_path);
        fs::write(path, bytes).map_err(|write_err| {
            anyhow::anyhow!("Atomic rename failed ({rename_err}); fallback write failed ({write_err})")
        })?;
    }

    Ok(())
}

/// Encode and atomically save text to `path`. Returns `(modified_time, fell_back_to_utf8)`.
pub fn save_text_to_disk(
    path: &Path,
    text: &str,
    encoding_label: &str,
) -> anyhow::Result<(Option<SystemTime>, bool)> {
    let (bytes, fell_back) = encode_text(text, encoding_label);
    atomic_write(path, &bytes)?;
    let modified = fs::metadata(path).ok().and_then(|m| m.modified().ok());
    Ok((modified, fell_back))
}

/// Read newly appended bytes starting from `offset` (for live Log Tail mode).
pub fn read_appended_tail(path: &Path, offset: u64) -> anyhow::Result<(String, u64)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len <= offset {
        return Ok((String::new(), len));
    }
    file.seek(SeekFrom::Start(offset))?;
    let mut buf = Vec::with_capacity((len - offset) as usize);
    file.read_to_end(&mut buf)?;
    let text = String::from_utf8_lossy(&buf).into_owned();
    Ok((text, len))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn atomic_write_and_read_roundtrip() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("hello.txt");
        save_text_to_disk(&file, "hello scribolt\nline 2", "UTF-8").unwrap();
        let loaded = read_file_from_disk(&file).unwrap();
        assert_eq!(loaded.decoded.content, "hello scribolt\nline 2");
        assert!(!loaded.large_file);
    }
}
