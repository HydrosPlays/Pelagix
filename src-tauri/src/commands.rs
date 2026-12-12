//! The Tauri commands behind `window.api` (src/renderer/src/bridge/tauri.ts), one per call of
//! `PelagixApi`. Everything that arrives from the page is validated here, as src/main/ipc.ts did,
//! and only the app's own page in the main window may call them.

use crate::frame::{self, FrameState};
use crate::game_save::{self, GameSaveResult};
use crate::main_text::{main_text, Key};
use crate::save::{export_file_name, local_now, read_import_file, write_export_file};
use crate::sprites::SpriteCacheInfo;
use crate::updates::model::UpdateState;
use crate::validate::{self, Theme};
use crate::AppState;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use tauri::{AppHandle, Manager, State, Webview};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};

pub const MAX_SHINYDEX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_FILE_NAME: usize = 255;

type CommandResult<T> = Result<T, String>;

/// True for the app's own page: the dev server in development, the bundled files otherwise.
pub fn is_app_url(app: &AppHandle, url: &url::Url) -> bool {
    if tauri::is_dev() {
        if let Some(dev) = &app.config().build.dev_url {
            return url.origin() == dev.origin();
        }
    }
    // tauri://localhost elsewhere; http://tauri.localhost on Windows.
    (url.scheme() == "tauri" && url.host_str() == Some("localhost")) || (url.scheme() == "http" && url.host_str() == Some("tauri.localhost") && url.port().is_none())
}

/// Only the app's own page in the main window may talk to these commands.
fn require_app_page(webview: &Webview) -> CommandResult<()> {
    let trusted = webview.label() == "main" && webview.url().is_ok_and(|url| is_app_url(webview.app_handle(), &url));
    if trusted {
        Ok(())
    } else {
        Err("IPC call from an untrusted sender".into())
    }
}

fn text(state: &AppState, key: Key) -> &'static str {
    main_text(&state.language.lock().unwrap(), key)
}

fn dialog(webview: &Webview, title: &str) -> FileDialogBuilder<tauri::Wry> {
    let mut builder = webview.app_handle().dialog().file().set_title(title);
    if let Some(window) = webview.app_handle().get_webview_window("main") {
        builder = builder.set_parent(&window);
    }
    builder
}

/// The open dialog, as a path; None when it was cancelled.
async fn pick_file(builder: FileDialogBuilder<tauri::Wry>) -> Option<PathBuf> {
    let (send, receive) = tokio::sync::oneshot::channel();
    builder.pick_file(move |file| {
        let _ = send.send(file.and_then(|f| f.into_path().ok()));
    });
    receive.await.ok().flatten()
}

// ── The save ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn load_save(webview: Webview, state: State<'_, AppState>) -> CommandResult<Option<Value>> {
    require_app_page(&webview)?;
    let saves = state.saves.clone();
    let loaded = tauri::async_runtime::spawn_blocking(move || saves.load()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    if state.smoke {
        let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string();
        return Ok(Some(validate::with_smoke_language(loaded, &now)));
    }
    Ok(loaded)
}

#[tauri::command]
pub async fn write_save(webview: Webview, state: State<'_, AppState>, save: Option<Value>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let save = validate::expect_save("writeSave", save.as_ref())?.clone();
    let saves = state.saves.clone();
    tauri::async_runtime::spawn_blocking(move || saves.write(&save)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[derive(Serialize)]
pub struct ExportResult {
    canceled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
}

#[tauri::command]
pub async fn export_save(webview: Webview, state: State<'_, AppState>, save: Option<Value>) -> CommandResult<ExportResult> {
    require_app_page(&webview)?;
    let save = validate::expect_save("exportSave", save.as_ref())?.clone();
    let mut builder = dialog(&webview, text(&state, Key::ExportSave))
        .set_file_name(export_file_name(&local_now()))
        .add_filter(text(&state, Key::FilterPelagixSave), &["json"])
        .add_filter(text(&state, Key::FilterAllFiles), &["*"]);
    if let Ok(documents) = webview.app_handle().path().document_dir() {
        builder = builder.set_directory(documents);
    }
    let (send, receive) = tokio::sync::oneshot::channel();
    builder.save_file(move |file| {
        let _ = send.send(file.and_then(|f| f.into_path().ok()));
    });
    let Some(path) = receive.await.ok().flatten() else { return Ok(ExportResult { canceled: true, path: None }) };
    let target = path.clone();
    tauri::async_runtime::spawn_blocking(move || write_export_file(&target, &save)).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())?;
    Ok(ExportResult { canceled: false, path: Some(path.to_string_lossy().into_owned()) })
}

#[tauri::command]
pub async fn import_save(webview: Webview, state: State<'_, AppState>) -> CommandResult<Option<Value>> {
    require_app_page(&webview)?;
    let builder = dialog(&webview, text(&state, Key::ImportSave))
        .add_filter(text(&state, Key::FilterPelagixSave), &["json"])
        .add_filter(text(&state, Key::FilterAllFiles), &["*"]);
    let Some(path) = pick_file(builder).await else { return Ok(None) };
    tauri::async_runtime::spawn_blocking(move || read_import_file(&path)).await.map_err(|e| e.to_string())?.map(Some)
}

// ── Imports from other programs ──────────────────────────────────────────────

#[tauri::command]
pub async fn read_game_save(webview: Webview, state: State<'_, AppState>) -> CommandResult<Option<GameSaveResult>> {
    require_app_page(&webview)?;
    // Saves of the Switch games are called "main", without an extension, so no filter by extension is offered.
    let builder = dialog(&webview, text(&state, Key::ImportGameSave)).add_filter(text(&state, Key::FilterAllFiles), &["*"]);
    let Some(path) = pick_file(builder).await else { return Ok(None) };
    // Beside the exe for the installed copy; unpacked and checked for the portable exe, and held
    // open until the reader has run (portable_reader.rs).
    let info = webview.app_handle().package_info();
    let (product, version) = (info.name.clone(), info.version.to_string());
    let reader = tauri::async_runtime::spawn_blocking(move || crate::portable_reader::reader_for_this_copy(&product, &version)).await.map_err(|e| e.to_string())?;
    let reader = match reader {
        Ok(reader) => reader,
        Err(err) => {
            log::error!("save reader: {err}");
            return Ok(Some(game_save::reader_missing()));
        }
    };
    Ok(Some(game_save::read_game_save(reader.path(), &path).await))
}

/// What the page gets for a picked ShinyDex file: its text, which the page parses
/// (src/renderer/src/bridge/shinydex.ts), or why it could not be read.
#[derive(Serialize, Debug, PartialEq)]
#[serde(untagged)]
pub enum ShinyDexFile {
    #[serde(rename_all = "camelCase")]
    Read { file_name: String, text: String },
    Failed { reason: &'static str },
}

/// Reads the picked file: no more than `MAX_SHINYDEX_BYTES`, as UTF-8. Never fails.
pub fn read_shinydex_file(path: &std::path::Path) -> ShinyDexFile {
    let meta = match std::fs::metadata(path) {
        Ok(meta) if meta.is_file() => meta,
        _ => return ShinyDexFile::Failed { reason: "unreadable" },
    };
    if meta.len() > MAX_SHINYDEX_BYTES {
        return ShinyDexFile::Failed { reason: "too-large" };
    }
    match std::fs::read(path) {
        Ok(bytes) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            ShinyDexFile::Read { file_name: crate::fs_util::slice_utf16(&name, MAX_FILE_NAME).to_string(), text: String::from_utf8_lossy(&bytes).into_owned() }
        }
        Err(_) => ShinyDexFile::Failed { reason: "unreadable" },
    }
}

#[tauri::command]
pub async fn read_shinydex(webview: Webview, state: State<'_, AppState>) -> CommandResult<Option<ShinyDexFile>> {
    require_app_page(&webview)?;
    let builder = dialog(&webview, text(&state, Key::ImportShinyDex))
        .add_filter(text(&state, Key::FilterShinyDex), &["json", "html", "htm"])
        .add_filter(text(&state, Key::FilterAllFiles), &["*"]);
    let Some(path) = pick_file(builder).await else { return Ok(None) };
    Ok(Some(tauri::async_runtime::spawn_blocking(move || read_shinydex_file(&path)).await.map_err(|e| e.to_string())?))
}

// ── Sprites, app, links, theme, language ────────────────────────────────────

#[tauri::command]
pub async fn sprite_cache_info(webview: Webview, state: State<'_, AppState>) -> CommandResult<SpriteCacheInfo> {
    require_app_page(&webview)?;
    let sprites = state.sprites.clone();
    tauri::async_runtime::spawn_blocking(move || sprites.cache_info()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_sprite_cache(webview: Webview, state: State<'_, AppState>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let sprites = state.sprites.clone();
    tauri::async_runtime::spawn_blocking(move || sprites.clear()).await.map_err(|e| e.to_string())?.map_err(|e| e.to_string())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    /// The shape of the Electron build's `AppInfo`: here the Tauri version.
    electron: String,
    /// The WebView2 runtime, which is Chromium: its version is Chromium's.
    chrome: String,
    user_data: String,
}

#[tauri::command]
pub fn app_info(webview: Webview, state: State<'_, AppState>) -> CommandResult<AppInfo> {
    require_app_page(&webview)?;
    Ok(AppInfo {
        version: webview.app_handle().package_info().version.to_string(),
        electron: tauri::VERSION.to_string(),
        chrome: tauri::webview_version().unwrap_or_default(),
        user_data: state.data_dir.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn open_external(webview: Webview, url: Option<Value>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let url = validate::expect_https_url(url.as_ref())?;
    crate::open_https(webview.app_handle(), &url)
}

#[tauri::command]
pub fn set_theme(webview: Webview, state: State<'_, AppState>, theme: Option<Value>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let theme: Theme = validate::expect_theme(theme.as_ref())?;
    crate::apply_theme(webview.app_handle(), &state, theme);
    Ok(())
}

#[tauri::command]
pub fn set_language(webview: Webview, state: State<'_, AppState>, language: Option<Value>) -> CommandResult<()> {
    require_app_page(&webview)?;
    *state.language.lock().unwrap() = validate::expect_language(language.as_ref())?.to_string();
    Ok(())
}

// ── Updates ──────────────────────────────────────────────────────────────────

#[tauri::command]
pub async fn update_state(webview: Webview, state: State<'_, AppState>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    Ok(state.updates.state().await)
}

#[tauri::command]
pub async fn update_check(webview: Webview, state: State<'_, AppState>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    Ok(state.updates.check().await)
}

#[tauri::command]
pub async fn update_download(webview: Webview, state: State<'_, AppState>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    Ok(state.updates.download().await)
}

#[tauri::command]
pub async fn update_cancel(webview: Webview, state: State<'_, AppState>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    Ok(state.updates.cancel_download().await)
}

#[tauri::command]
pub async fn update_install(webview: Webview, state: State<'_, AppState>) -> CommandResult<()> {
    require_app_page(&webview)?;
    state.updates.install().await
}

#[tauri::command]
pub async fn update_set_auto_check(webview: Webview, state: State<'_, AppState>, enabled: Option<Value>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    let enabled = validate::expect_boolean("setUpdateAutoCheck", enabled.as_ref())?;
    state.updates.set_auto_check(enabled).await
}

#[tauri::command]
pub async fn update_announced(webview: Webview, state: State<'_, AppState>, version: Option<Value>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    let version = validate::expect_version("markUpdateAnnounced", version.as_ref())?;
    Ok(state.updates.mark_announced(&version).await)
}

#[tauri::command]
pub async fn update_whats_new_seen(webview: Webview, state: State<'_, AppState>) -> CommandResult<UpdateState> {
    require_app_page(&webview)?;
    Ok(state.updates.dismiss_whats_new().await)
}

// ── The window frame (the page draws the title bar; see frame.rs) ───────────

fn main_window(webview: &Webview) -> CommandResult<tauri::WebviewWindow> {
    webview.app_handle().get_webview_window("main").ok_or_else(|| "The window is gone".to_string())
}

/// Runs `f` with the window on the thread that owns it (Win32 window calls must).
fn on_window_thread(webview: &Webview, f: impl FnOnce(tauri::WebviewWindow) + Send + 'static) -> CommandResult<()> {
    let window = main_window(webview)?;
    let app = webview.app_handle().clone();
    app.run_on_main_thread(move || f(window)).map_err(|e| e.to_string())
}

/// The boot screen of index.html has been laid out: show the window now, before the app's scripts.
#[tauri::command]
pub fn boot_ready(webview: Webview, state: State<'_, AppState>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let window = main_window(&webview)?;
    crate::reveal(&window, &state);
    Ok(())
}

#[tauri::command]
pub fn frame_minimize(webview: Webview) -> CommandResult<()> {
    require_app_page(&webview)?;
    main_window(&webview)?.minimize().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn frame_toggle_maximize(webview: Webview) -> CommandResult<()> {
    require_app_page(&webview)?;
    let window = main_window(&webview)?;
    if window.is_maximized().unwrap_or(false) {
        window.unmaximize().map_err(|e| e.to_string())
    } else {
        window.maximize().map_err(|e| e.to_string())
    }
}

/// The close button: the same as closing from the taskbar, so the page saves first.
#[tauri::command]
pub fn frame_close(webview: Webview) -> CommandResult<()> {
    require_app_page(&webview)?;
    main_window(&webview)?.close().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn frame_system_menu(webview: Webview) -> CommandResult<()> {
    require_app_page(&webview)?;
    on_window_thread(&webview, |window| frame::show_system_menu(&window))
}

/// Where the page's maximise button is (physical pixels), for the native one over it; null hides it.
#[tauri::command]
pub fn frame_max_button(webview: Webview, rect: Option<Value>) -> CommandResult<()> {
    require_app_page(&webview)?;
    let rect = frame::parse_button_rect(rect.as_ref())?;
    on_window_thread(&webview, move |window| frame::place_overlay(&window, rect))
}

#[tauri::command]
pub fn frame_state(webview: Webview) -> CommandResult<FrameState> {
    require_app_page(&webview)?;
    let window = main_window(&webview)?;
    let (hover, pressed) = frame::pointer_state();
    Ok(FrameState { maximized: window.is_maximized().unwrap_or(false), hover, pressed })
}

// ── Closing ──────────────────────────────────────────────────────────────────

/// The page has written its last save after the window was asked to close: close it now.
#[tauri::command]
pub async fn close_ready(webview: Webview, state: State<'_, AppState>) -> CommandResult<()> {
    require_app_page(&webview)?;
    crate::finish_close(webview.app_handle(), &state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_shinydex_file_or_says_why_not() {
        let dir = tempfile::tempdir().unwrap();
        let good = dir.path().join("History _ ShinyDex.html");
        std::fs::write(&good, "<button>Pichu</button>").unwrap();
        assert_eq!(read_shinydex_file(&good), ShinyDexFile::Read { file_name: "History _ ShinyDex.html".into(), text: "<button>Pichu</button>".into() });
        assert_eq!(
            serde_json::to_value(read_shinydex_file(&good)).unwrap(),
            serde_json::json!({ "fileName": "History _ ShinyDex.html", "text": "<button>Pichu</button>" })
        );
        let big = dir.path().join("big.html");
        std::fs::write(&big, vec![b' '; MAX_SHINYDEX_BYTES as usize + 1]).unwrap();
        assert_eq!(read_shinydex_file(&big), ShinyDexFile::Failed { reason: "too-large" });
        assert_eq!(read_shinydex_file(&dir.path().join("missing.html")), ShinyDexFile::Failed { reason: "unreadable" });
        assert_eq!(read_shinydex_file(dir.path()), ShinyDexFile::Failed { reason: "unreadable" });
        assert_eq!(serde_json::to_value(read_shinydex_file(dir.path())).unwrap(), serde_json::json!({ "reason": "unreadable" }));
    }
}
