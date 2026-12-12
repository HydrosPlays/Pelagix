//! The two files the updater keeps in the data folder, as the Electron build wrote them:
//!
//!   <dir>/updates.json   what this computer knows about updates (see StoredUpdates)
//!   <dir>/updates.log    the updater's own log lines, newest last, capped in size
//!
//! Neither is part of the save: both describe this computer, not the collection.

use super::model::{parse_stored_updates, rescue_stored_updates, serialize_stored_updates, StoredUpdates, MAX_UPDATES_BYTES, RESCUE_SCAN_LENGTH};
use crate::fs_util::{atomic_write, read_if_exists, utf8_text};
use regex::Regex;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

pub const UPDATES_FILE: &str = "updates.json";
pub const UPDATES_LOG_FILE: &str = "updates.log";
pub const MAX_LOG_BYTES: u64 = 256 * 1024;
/// One entry is one line; a stack trace or a dump of response headers is cut here.
const MAX_LOG_LINE: usize = 2000;
static STALE_TMP_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^updates\.(?:json|log)\.[0-9]+\.[0-9]+\.[0-9]+\.tmp$").unwrap());

/// Where the result of a read comes from.
/// - `File`: updates.json, read and understood.
/// - `None`: there is no updates.json. The defaults.
/// - `Damaged`: the file is there but is not something this app wrote. The defaults, except that
///   a switched-off automatic check is rescued. The next write replaces the file.
/// - `Unreadable`: the file is there and could not be opened. The defaults, but the file may be
///   perfectly good: the caller must not take them for what the user chose, nor write over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredSource {
    File,
    None,
    Damaged,
    Unreadable,
}

pub struct UpdateStore {
    pub dir: PathBuf,
    pub file: PathBuf,
    /// Serialises the writes; holds the sequence number of the last snapshot written.
    written: Mutex<u64>,
}

impl UpdateStore {
    pub fn new(dir: &Path) -> Self {
        UpdateStore { dir: dir.to_path_buf(), file: dir.join(UPDATES_FILE), written: Mutex::new(0) }
    }

    /// Removes temp files a crashed write left behind.
    fn sweep_temps(&self) {
        if let Ok(entries) = fs::read_dir(&self.dir) {
            for entry in entries.filter_map(|e| e.ok()) {
                if entry.file_name().to_str().is_some_and(|name| STALE_TMP_NAME.is_match(name)) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    /// What the file holds, and how far that can be trusted. Never fails.
    pub fn read(&self) -> (StoredUpdates, StoredSource) {
        self.sweep_temps();
        let meta = match fs::metadata(&self.file) {
            Ok(meta) => meta,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return (StoredUpdates::default(), StoredSource::None),
            Err(err) => {
                log::warn!("[updates] updates.json could not be read: {err}");
                return (StoredUpdates::default(), StoredSource::Unreadable);
            }
        };
        if !meta.is_file() {
            log::warn!("[updates] updates.json is not a file, so it is neither read nor replaced");
            return (StoredUpdates::default(), StoredSource::Unreadable);
        }
        // Checked before reading: nothing this app writes is ever that large.
        if meta.len() > MAX_UPDATES_BYTES as u64 {
            let mut head = vec![0u8; RESCUE_SCAN_LENGTH];
            let read = fs::File::open(&self.file).and_then(|mut f| f.read(&mut head));
            return match read {
                Ok(n) => (rescue_stored_updates(&String::from_utf8_lossy(&head[..n])), StoredSource::Damaged),
                Err(_) => (StoredUpdates::default(), StoredSource::Unreadable),
            };
        }
        let bytes = match read_if_exists(&self.file) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => return (StoredUpdates::default(), StoredSource::None),
            Err(err) => {
                log::warn!("[updates] updates.json could not be read: {err}");
                return (StoredUpdates::default(), StoredSource::Unreadable);
            }
        };
        let text = utf8_text(&bytes);
        match serde_json::from_str(&text) {
            Ok(raw) => (parse_stored_updates(&raw), StoredSource::File),
            Err(_) => {
                log::warn!("[updates] updates.json is damaged, starting over");
                (rescue_stored_updates(&text), StoredSource::Damaged)
            }
        }
    }

    /// Replaces the file with snapshot number `seq`. A snapshot older than one already written is
    /// skipped, so the file always ends up with the newest one, whatever order the writes ran in.
    pub fn write(&self, data: &StoredUpdates, seq: u64) -> io::Result<()> {
        let json = serialize_stored_updates(data);
        let mut written = self.written.lock().unwrap_or_else(|p| p.into_inner());
        if seq < *written {
            return Ok(());
        }
        atomic_write(&self.file, json.as_bytes(), true)?;
        *written = seq;
        Ok(())
    }
}

fn one_line(message: &str) -> String {
    let head: String = message.chars().take(MAX_LOG_LINE * 4).collect();
    let flat = head.split(['\r', '\n']).map(str::trim).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" | ");
    if flat.chars().count() > MAX_LOG_LINE || head.len() < message.len() {
        format!("{}…", flat.chars().take(MAX_LOG_LINE).collect::<String>())
    } else {
        flat
    }
}

/// A built app has no console, so the updater writes here instead. Nothing is created until the
/// first line, and a log that cannot be written is dropped without a sound: it must never be the
/// reason an update fails.
pub struct UpdateLog {
    file: PathBuf,
    max_bytes: u64,
    lock: Mutex<()>,
}

impl UpdateLog {
    pub fn new(file: &Path) -> Self {
        UpdateLog { file: file.to_path_buf(), max_bytes: MAX_LOG_BYTES, lock: Mutex::new(()) }
    }

    pub fn info(&self, message: &str) {
        self.write("info", message);
    }
    pub fn warn(&self, message: &str) {
        self.write("warn", message);
    }
    pub fn error(&self, message: &str) {
        self.write("error", message);
    }

    fn write(&self, level: &str, message: &str) {
        let line = format!("{} {level} {}\n", chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ"), one_line(message));
        let _guard = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let _ = self.append(&line);
    }

    /// Keeps the newest half, cut at the start of a line, when the next line would pass the cap.
    fn append(&self, line: &str) -> io::Result<()> {
        if let Some(parent) = self.file.parent() {
            fs::create_dir_all(parent)?;
        }
        let size = fs::metadata(&self.file).map(|m| m.len()).unwrap_or(0);
        if size + line.len() as u64 > self.max_bytes {
            let bytes = read_if_exists(&self.file)?.unwrap_or_default();
            let from = bytes.len().saturating_sub((self.max_bytes / 2) as usize);
            let kept = match bytes[from..].iter().position(|b| *b == b'\n') {
                Some(cut) => &bytes[from + cut + 1..],
                None => &[][..],
            };
            atomic_write(&self.file, kept, false)?;
        }
        fs::OpenOptions::new().create(true).append(true).open(&self.file)?.write_all(line.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::model::{StoredCache, MAX_UPDATES_BYTES};
    use crate::updates::releases::GitHubRelease;

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        names
    }

    #[test]
    fn returns_the_defaults_when_there_is_no_file_without_creating_one() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        assert_eq!(store.read(), (StoredUpdates::default(), StoredSource::None));
        assert!(names(dir.path()).is_empty());
    }

    #[test]
    fn round_trips_and_leaves_no_temp_files_and_creates_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(&dir.path().join("nested"));
        let data = StoredUpdates { auto_check: false, last_run_version: Some("0.2.0".into()), ..StoredUpdates::default() };
        store.write(&data, 1).unwrap();
        assert_eq!(store.read(), (data, StoredSource::File));
        assert_eq!(names(&dir.path().join("nested")), vec!["updates.json"]);
    }

    #[test]
    fn keeps_the_newest_snapshot_whatever_order_the_writes_ran_in() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        store.write(&StoredUpdates { last_checked_at: Some(2), ..StoredUpdates::default() }, 2).unwrap();
        store.write(&StoredUpdates { last_checked_at: Some(1), ..StoredUpdates::default() }, 1).unwrap();
        assert_eq!(store.read().0.last_checked_at, Some(2));
    }

    #[test]
    fn starts_over_from_a_damaged_file_but_keeps_a_switched_off_check() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        fs::write(&store.file, "not json").unwrap();
        assert_eq!(store.read(), (StoredUpdates::default(), StoredSource::Damaged));
        fs::write(&store.file, "{\"v\":1,\"autoCheck\":false,\"lastChe").unwrap();
        assert_eq!(store.read(), (StoredUpdates { auto_check: false, ..StoredUpdates::default() }, StoredSource::Damaged));
        fs::write(&store.file, "[1,2]").unwrap();
        assert_eq!(store.read(), (StoredUpdates::default(), StoredSource::File));
        fs::write(&store.file, "\u{FEFF}{\"autoCheck\":false}").unwrap();
        assert_eq!(store.read(), (StoredUpdates { auto_check: false, ..StoredUpdates::default() }, StoredSource::File));
    }

    #[test]
    fn refuses_an_oversized_file_but_still_honours_its_switch() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        let padded = format!("{{\"v\":1,\"autoCheck\":false,\"pad\":\"{}\"}}", "x".repeat(MAX_UPDATES_BYTES));
        fs::write(&store.file, padded).unwrap();
        assert_eq!(store.read(), (StoredUpdates { auto_check: false, ..StoredUpdates::default() }, StoredSource::Damaged));
    }

    #[test]
    fn says_so_when_the_file_is_there_but_cannot_be_read() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        fs::create_dir(&store.file).unwrap();
        assert_eq!(store.read(), (StoredUpdates::default(), StoredSource::Unreadable));
    }

    #[test]
    fn removes_temp_files_left_by_a_crashed_write_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("updates.json.12.1700000000000.0.tmp"), "{").unwrap();
        fs::write(dir.path().join("updates.log.12.1700000000000.3.tmp"), "x").unwrap();
        fs::write(dir.path().join("save.json.12.1700000000000.0.tmp"), "{").unwrap();
        UpdateStore::new(dir.path()).read();
        assert_eq!(names(dir.path()), vec!["save.json.12.1700000000000.0.tmp"]);
    }

    #[test]
    fn never_writes_a_file_larger_than_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let store = UpdateStore::new(dir.path());
        let big = GitHubRelease { tag: "v1.0.0".into(), version: "1.0.0".into(), name: String::new(), published_at: None, body: "é".repeat(120_000), prerelease: false };
        let releases = (0..12).map(|i| GitHubRelease { tag: format!("v1.{i}.0"), version: format!("1.{i}.0"), ..big.clone() }).collect();
        store.write(&StoredUpdates { cache: Some(StoredCache { fetched_at: 1, releases }), ..StoredUpdates::default() }, 1).unwrap();
        assert!(fs::metadata(&store.file).unwrap().len() <= MAX_UPDATES_BYTES as u64);
    }

    #[test]
    fn logs_one_timestamped_line_per_entry_and_keeps_the_newest_half() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("updates.log");
        let log = UpdateLog { file: file.clone(), max_bytes: 400, lock: Mutex::new(()) };
        assert!(!file.exists());
        log.info("Pelagix 0.11.0, update mode manual");
        log.warn("first\r\n  second  \n\nthird");
        let text = fs::read_to_string(&file).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with(" info Pelagix 0.11.0, update mode manual"));
        assert!(lines[1].ends_with(" warn first | second | third"));
        assert!(Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9:.]+Z ").unwrap().is_match(lines[0]));
        for i in 0..20 {
            log.error(&format!("line {i}"));
        }
        let text = fs::read_to_string(&file).unwrap();
        assert!(text.len() <= 400);
        assert!(text.ends_with("error line 19\n"));
        assert!(text.lines().all(|l| l.contains(" info ") || l.contains(" warn ") || l.contains(" error ")));
        assert!(one_line(&"x".repeat(5000)).ends_with('…'));
    }
}
