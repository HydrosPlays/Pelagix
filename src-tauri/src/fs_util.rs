//! File helpers shared by the save, the sprite cache and the updater's files.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const RETRY_DELAYS_MS: [u64; 6] = [25, 50, 100, 200, 400, 800];

/// Windows reports these while another process (antivirus, indexer, sync client) holds the file:
/// ERROR_ACCESS_DENIED (Node's EPERM / EACCES), ERROR_SHARING_VIOLATION and ERROR_LOCK_VIOLATION (EBUSY).
pub fn is_transient(err: &io::Error) -> bool {
    matches!(err.raw_os_error(), Some(5 | 32 | 33)) || err.kind() == io::ErrorKind::PermissionDenied
}

/// Runs `op`, retrying with backoff while it fails with a transient Windows sharing error.
pub fn retry_transient<T>(mut op: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let mut attempt = 0;
    loop {
        match op() {
            Ok(value) => return Ok(value),
            Err(err) if attempt < RETRY_DELAYS_MS.len() && is_transient(&err) => {
                sleep(Duration::from_millis(RETRY_DELAYS_MS[attempt]));
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// `<file>.<pid>.<ms>.<seq>.tmp`, the same pattern the Electron build used, so either sweeps the other's leftovers.
fn temp_name(file: &Path) -> std::path::PathBuf {
    let millis = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let mut name = file.as_os_str().to_owned();
    name.push(format!(".{}.{}.{}.tmp", std::process::id(), millis, seq));
    name.into()
}

/// Writes `data` to a sibling temp file and renames it over `file`, so readers only ever see the
/// old or the new content. `fsync` flushes the data to disk before the rename; turn it off for
/// caches, where a torn file after a power cut is detected and refetched anyway.
pub fn atomic_write(file: &Path, data: &[u8], fsync: bool) -> io::Result<()> {
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = temp_name(file);
    let result = (|| {
        {
            let mut handle = fs::File::create(&tmp)?;
            handle.write_all(data)?;
            if fsync {
                handle.sync_all()?;
            }
        }
        retry_transient(|| fs::rename(&tmp, file))
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// File content, or None when the file does not exist.
pub fn read_if_exists(file: &Path) -> io::Result<Option<Vec<u8>>> {
    match retry_transient(|| fs::read(file)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

/// Text as JavaScript's `Buffer#toString('utf8')` reads it (broken sequences become U+FFFD), without a leading BOM.
pub fn utf8_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    text.strip_prefix('\u{FEFF}').unwrap_or(&text).to_string()
}

/// `text.slice(0, max)` as JavaScript counts: in UTF-16 code units. Never splits a character.
pub fn slice_utf16(text: &str, max: usize) -> &str {
    let mut units = 0;
    for (index, ch) in text.char_indices() {
        units += ch.len_utf16();
        if units > max {
            return &text[..index];
        }
    }
    text
}

/// `text.length` as JavaScript counts it.
pub fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_atomically_and_leaves_no_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested").join("a.json");
        atomic_write(&file, b"one", true).unwrap();
        atomic_write(&file, b"two", false).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(file.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("a.json")]);
        assert_eq!(read_if_exists(&dir.path().join("missing")).unwrap(), None);
    }

    #[test]
    fn counts_and_cuts_like_javascript() {
        assert_eq!(slice_utf16("abcdef", 3), "abc");
        assert_eq!(slice_utf16("ab", 3), "ab");
        // An astral character is two units: it is left out rather than cut in half.
        assert_eq!(slice_utf16("a\u{1F600}b", 2), "a");
        assert_eq!(utf16_len("a\u{1F600}"), 3);
        assert_eq!(utf8_text("\u{FEFF}{}".as_bytes()), "{}");
    }
}
