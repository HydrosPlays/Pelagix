//! Where the save reader (tools/save-reader) is run from.
//!
//! The installed copy has it beside its exe, where the setup puts the Tauri sidecar. The portable
//! exe (the `portable` feature) carries it inside and unpacks it on first use to
//! `%LOCALAPPDATA%\<productName>\save-reader\<version>\`, never beside the exe, which may sit on a
//! stick or in Downloads. Before every run the unpacked file is opened so that nobody can change,
//! replace or delete it while it stays open, and its SHA-256 is checked against the one build.rs
//! recorded when the exe was built; a file that does not match is written again first.

use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

pub const READER_DIR: &str = "save-reader";

/// The SHA-256 of binaries/pelagix-save-reader-*.exe as this exe was built with it (build.rs).
pub const READER_SHA256: &str = env!("PELAGIX_READER_SHA256");

#[cfg(feature = "portable")]
static EMBEDDED_READER: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/binaries/pelagix-save-reader-x86_64-pc-windows-msvc.exe"));

/// An unpacked reader whose hash was checked, held open until it has run.
#[derive(Debug)]
pub struct CheckedReader {
    path: PathBuf,
    _held: File,
}

impl CheckedReader {
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// The reader to run, and for the portable copy what has to stay open while it runs.
#[derive(Debug)]
pub enum Reader {
    Beside(PathBuf),
    Unpacked(CheckedReader),
}

impl Reader {
    pub fn path(&self) -> &Path {
        match self {
            Reader::Beside(path) => path,
            Reader::Unpacked(reader) => reader.path(),
        }
    }
}

/// `%LOCALAPPDATA%\<product>\save-reader\<version>`.
pub fn reader_dir(local_app_data: &Path, product: &str, version: &str) -> PathBuf {
    local_app_data.join(product).join(READER_DIR).join(version)
}

pub fn sha256_hex(mut reader: impl Read) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Opens `path` for reading while letting others only read it: no writing, renaming or deleting
/// until the handle is closed. Windows may still run it, which reads it.
fn open_held(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x0000_0001;
        options.share_mode(FILE_SHARE_READ);
    }
    options.open(path)
}

/// The file at `path`, held, if its hash is `sha256`.
fn held_if_intact(path: &Path, sha256: &str) -> io::Result<Option<File>> {
    let mut file = match open_held(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let hash = sha256_hex(&mut file)?;
    Ok((hash == sha256).then_some(file))
}

/// The reader in `dir` with the hash `sha256`, unpacked from `bytes` when it is missing or
/// differs, and held open. Fails when it cannot be written or still does not match.
pub fn unpack(dir: &Path, bytes: &[u8], sha256: &str) -> io::Result<CheckedReader> {
    let path = dir.join(crate::game_save::READER_EXE);
    if let Some(held) = held_if_intact(&path, sha256)? {
        return Ok(CheckedReader { path, _held: held });
    }
    fs::create_dir_all(dir)?;
    // Written beside it and then put in its place, so a reader is never half there.
    let temp = dir.join(format!("{}.{}.tmp", crate::game_save::READER_EXE, std::process::id()));
    let written = (|| {
        let mut file = File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    if let Err(err) = written.and_then(|()| fs::rename(&temp, &path)) {
        let _ = fs::remove_file(&temp);
        return Err(err);
    }
    match held_if_intact(&path, sha256)? {
        Some(held) => Ok(CheckedReader { path, _held: held }),
        None => Err(io::Error::new(io::ErrorKind::InvalidData, "the unpacked save reader does not match its hash")),
    }
}

/// Removes the readers other versions unpacked beside `dir`. One still running stays.
pub fn remove_other_versions(dir: &Path) {
    let (Some(parent), Some(mine)) = (dir.parent(), dir.file_name()) else { return };
    let Ok(entries) = fs::read_dir(parent) else { return };
    for entry in entries.flatten() {
        if entry.file_name() != mine && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The reader this copy runs: the unpacked one for the portable exe, the sidecar beside the exe
/// otherwise. Blocks (the portable exe may write 17 MB and hashes it), so call it off the async threads.
pub fn reader_for_this_copy(product: &str, version: &str) -> io::Result<Reader> {
    #[cfg(feature = "portable")]
    {
        let local = dirs::data_local_dir().ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no local application data folder"))?;
        let dir = reader_dir(&local, product, version);
        let reader = unpack(&dir, EMBEDDED_READER, READER_SHA256)?;
        remove_other_versions(&dir);
        Ok(Reader::Unpacked(reader))
    }
    #[cfg(not(feature = "portable"))]
    {
        let _ = (product, version);
        let exe = std::env::current_exe()?;
        Ok(Reader::Beside(crate::game_save::reader_path(&exe)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDECAR: &str = "binaries/pelagix-save-reader-x86_64-pc-windows-msvc.exe";

    fn sha(bytes: &[u8]) -> String {
        sha256_hex(bytes).unwrap()
    }

    #[test]
    fn puts_the_reader_under_local_app_data_by_product_and_version() {
        let dir = reader_dir(Path::new("C:\\Users\\u\\AppData\\Local"), "Pelagix", "1.0.0");
        assert_eq!(dir, PathBuf::from("C:\\Users\\u\\AppData\\Local\\Pelagix\\save-reader\\1.0.0"));
    }

    #[test]
    fn hashes_like_sha256() {
        assert_eq!(sha(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn build_rs_recorded_the_hash_of_the_bundled_reader() {
        let file = File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join(SIDECAR)).unwrap();
        assert_eq!(sha256_hex(file).unwrap(), READER_SHA256);
    }

    #[test]
    fn unpacks_once_and_then_uses_what_is_there() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("Pelagix").join(READER_DIR).join("1.0.0");
        let bytes = b"reader one".to_vec();
        let reader = unpack(&dir, &bytes, &sha(&bytes)).unwrap();
        assert_eq!(reader.path(), dir.join("pelagix-save-reader.exe"));
        assert_eq!(fs::read(reader.path()).unwrap(), bytes);
        let written = fs::metadata(reader.path()).unwrap().modified().unwrap();
        drop(reader);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let again = unpack(&dir, &bytes, &sha(&bytes)).unwrap();
        assert_eq!(fs::metadata(again.path()).unwrap().modified().unwrap(), written, "not written twice");
        // No temporary file is left behind.
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    #[test]
    fn writes_again_a_reader_that_was_changed_or_damaged() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("v");
        let bytes = b"the real reader".to_vec();
        drop(unpack(&dir, &bytes, &sha(&bytes)).unwrap());
        fs::write(dir.join("pelagix-save-reader.exe"), b"something else").unwrap();
        let reader = unpack(&dir, &bytes, &sha(&bytes)).unwrap();
        assert_eq!(fs::read(reader.path()).unwrap(), bytes);
    }

    #[test]
    fn refuses_bytes_that_do_not_match_the_hash() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("v");
        let err = unpack(&dir, b"tampered", &sha(b"original")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[cfg(windows)]
    #[test]
    fn nobody_can_change_or_replace_the_reader_while_it_is_held_but_it_still_runs() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("v");
        // Any small program will do as a reader here: cmd.exe, asked to exit with a code.
        let cmd = std::path::PathBuf::from(std::env::var("SystemRoot").unwrap()).join("System32").join("cmd.exe");
        let bytes = fs::read(cmd).unwrap();
        let reader = unpack(&dir, &bytes, &sha(&bytes)).unwrap();
        assert!(OpenOptions::new().write(true).open(reader.path()).is_err(), "no writing");
        assert!(fs::remove_file(reader.path()).is_err(), "no deleting");
        assert!(fs::rename(reader.path(), dir.join("moved.exe")).is_err(), "no renaming");
        let status = std::process::Command::new(reader.path()).args(["/c", "exit 7"]).status().unwrap();
        assert_eq!(status.code(), Some(7));
        drop(reader);
        assert!(OpenOptions::new().write(true).open(dir.join("pelagix-save-reader.exe")).is_ok());
    }

    #[test]
    fn removes_the_readers_of_other_versions_only() {
        let root = tempfile::tempdir().unwrap();
        let base = root.path().join(READER_DIR);
        for version in ["0.9.0", "1.0.0", "1.0.1"] {
            fs::create_dir_all(base.join(version)).unwrap();
            fs::write(base.join(version).join("pelagix-save-reader.exe"), version).unwrap();
        }
        fs::write(base.join("note.txt"), "not a folder").unwrap();
        remove_other_versions(&base.join("1.0.1"));
        let mut left: Vec<String> = fs::read_dir(&base).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left, vec!["1.0.1", "note.txt"]);
    }

    #[cfg(feature = "portable")]
    #[test]
    fn the_portable_exe_carries_the_reader_it_was_built_with() {
        assert_eq!(sha(EMBEDDED_READER), READER_SHA256);
        assert_eq!(EMBEDDED_READER.len() as u64, fs::metadata(Path::new(env!("CARGO_MANIFEST_DIR")).join(SIDECAR)).unwrap().len());
    }
}
