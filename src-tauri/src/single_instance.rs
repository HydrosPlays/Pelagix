//! One running copy per data folder, as Electron's requestSingleInstanceLock() had it (its lock
//! lives in the userData folder): a second start with the same folder brings the first window to
//! the front and exits, while a run on a scratch folder (PELAGIX_DATA_DIR) can sit beside it.

use std::path::Path;

/// FNV-1a of the folder, lower-cased: the same folder always gives the same name.
fn folder_key(data_dir: &Path) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in data_dir.to_string_lossy().to_lowercase().bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub enum Instance {
    /// This is the first copy; it keeps the lock until it exits.
    First,
    /// Another copy runs on this folder and has been asked to come to the front.
    Second,
}

#[cfg(windows)]
mod imp {
    use super::Instance;
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Takes the lock, or signals the copy that holds it. `on_signal` runs on a thread of its own
    /// each time a later copy starts.
    pub fn acquire(key: &str, on_signal: impl Fn() + Send + 'static) -> Instance {
        let mutex_name = wide(&format!("Local\\Pelagix-{key}"));
        let event_name = wide(&format!("Local\\Pelagix-{key}-show"));
        unsafe {
            let mutex: HANDLE = CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr());
            if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
                let event = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                if !event.is_null() {
                    // This process was started by the user, so it may hand the foreground on.
                    AllowSetForegroundWindow(ASFW_ANY);
                    SetEvent(event);
                    CloseHandle(event);
                }
                CloseHandle(mutex);
                return Instance::Second;
            }
            // The mutex handle is kept open (leaked on purpose) for as long as the process lives.
            let event: HANDLE = CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr());
            if !event.is_null() {
                let event = event as usize;
                std::thread::spawn(move || loop {
                    if WaitForSingleObject(event as HANDLE, INFINITE) != 0 {
                        break;
                    }
                    on_signal();
                });
            }
        }
        Instance::First
    }
}

#[cfg(windows)]
pub fn acquire(data_dir: &Path, on_signal: impl Fn() + Send + 'static) -> Instance {
    imp::acquire(&folder_key(data_dir), on_signal)
}

#[cfg(not(windows))]
pub fn acquire(_data_dir: &Path, _on_signal: impl Fn() + Send + 'static) -> Instance {
    Instance::First
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_lock_after_the_folder_whatever_its_case() {
        assert_eq!(folder_key(Path::new("C:\\Users\\A\\AppData\\Roaming\\Pelagix")), folder_key(Path::new("c:\\users\\a\\appdata\\roaming\\pelagix")));
        assert_ne!(folder_key(Path::new("C:\\a")), folder_key(Path::new("C:\\b")));
    }

    #[cfg(windows)]
    #[test]
    fn a_second_copy_on_the_same_folder_signals_the_first() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;
        let dir = tempfile::tempdir().unwrap();
        let signals = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&signals);
        assert!(matches!(acquire(dir.path(), move || {
            seen.fetch_add(1, Ordering::SeqCst);
        }), Instance::First));
        assert!(matches!(acquire(dir.path(), || {}), Instance::Second));
        let other = tempfile::tempdir().unwrap();
        assert!(matches!(acquire(other.path(), || {}), Instance::First));
        for _ in 0..50 {
            if signals.load(Ordering::SeqCst) == 1 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(signals.load(Ordering::SeqCst), 1);
    }
}
