//! Pelagix's Rust core: the one window, the `sprite` protocol, and the commands behind the page's
//! `window.api` (see commands.rs). The page itself is the Electron build's renderer, unchanged but
//! for the bridge in src/renderer/src/bridge.

pub mod commands;
pub mod distribution;
pub mod frame;
pub mod fs_util;
pub mod game_save;
pub mod main_text;
pub mod paths;
pub mod portable_reader;
#[cfg(test)]
mod release;
pub mod save;
pub mod single_instance;
pub mod sprite_request;
pub mod sprites;
pub mod updates;
pub mod validate;
pub mod window_state;

use save::SaveStore;
use sprites::SpriteService;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tauri::webview::{NewWindowResponse, PageLoadEvent};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, RunEvent, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_opener::OpenerExt;
use updates::model::{detect_update_mode, uninstaller_path, ModeInput, UpdateMode};
use updates::releases::{fetch_release_list, http_get, releases_api_url, REPO_SLUG};
use updates::service::{ServiceDeps, UpdateService};
use updates::store::{UpdateLog, UpdateStore, UPDATES_FILE, UPDATES_LOG_FILE};
use validate::Theme;
use window_state::{Display, WindowState, MIN_HEIGHT, MIN_WIDTH};

/// The page's update listener (`onUpdateState`).
pub const UPDATE_EVENT: &str = "pelagix:update-changed";
/// Sent when the window is asked to close; the page writes its save and answers with `close_ready`.
pub const CLOSE_EVENT: &str = "pelagix:close-requested";
/// How long a close waits for the page before it goes ahead anyway.
const CLOSE_GRACE: Duration = Duration::from_secs(5);

pub struct AppState {
    pub data_dir: PathBuf,
    pub saves: Arc<SaveStore>,
    pub sprites: Arc<SpriteService>,
    pub updates: Arc<UpdateService>,
    /// The language the page last reported (`setLanguage`), for the dialog texts.
    pub language: Mutex<String>,
    pub window: Mutex<WindowState>,
    /// PELAGIX_SMOKE=1: print SMOKE_OK once the page has loaded, then quit.
    pub smoke: bool,
    /// PELAGIX_TEST_OFFSCREEN=1, for test runs only: the window opens outside every display, without
    /// taking the focus or a taskbar button, so a test drive never covers what the user is doing.
    /// Its size and position are then not remembered either.
    pub offscreen: bool,
    /// Test-identity builds only (--test-cdp-port): WebView2's DevTools protocol on this port.
    pub cdp_port: Option<u16>,
    /// The page has loaded at least once, so it can be asked to save before a close.
    page_loaded: AtomicBool,
    /// Set once a close may go through.
    closing: AtomicBool,
    /// Size and position are recorded from the moment the window is on screen in its restored state.
    tracking: AtomicBool,
    /// The window was maximised at the last move or resize (frame.rs tells the page when it changes).
    maximized: AtomicBool,
    bounds_generation: AtomicU64,
}

static APP: OnceLock<AppHandle> = OnceLock::new();

/// Log lines go to the console of a debug build; a release build has none.
struct ConsoleLog;
impl log::Log for ConsoleLog {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        metadata.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata()) && record.target().starts_with("pelagix") {
            eprintln!("[{}] {}", record.level(), record.args());
        }
    }
    fn flush(&self) {}
}
static LOGGER: ConsoleLog = ConsoleLog;

pub fn open_https(app: &AppHandle, url: &str) -> Result<(), String> {
    app.opener().open_url(url, None::<&str>).map_err(|e| e.to_string())
}

fn tauri_theme(theme: Theme) -> tauri::Theme {
    match theme {
        Theme::Dark => tauri::Theme::Dark,
        Theme::Light => tauri::Theme::Light,
    }
}

fn background(theme: Theme) -> Color {
    let (r, g, b) = window_state::background(theme);
    Color(r, g, b, 255)
}

/// Recolours the native title bar and the window background, and remembers the theme for the
/// next start's first paint.
pub fn apply_theme(app: &AppHandle, state: &AppState, theme: Theme) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_theme(Some(tauri_theme(theme)));
        let _ = window.set_background_color(Some(background(theme)));
    }
    let mut remembered = state.window.lock().unwrap();
    if remembered.theme != theme {
        remembered.theme = theme;
        window_state::write(&state.data_dir, &remembered);
    }
}

fn focus_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Records the window's size and position, unless it is minimised. While it is maximised only that
/// is recorded, and the size it returns to stays what it was.
fn capture_bounds(window: &WebviewWindow, state: &AppState) {
    if !state.tracking.load(Ordering::SeqCst) || window.is_minimized().unwrap_or(true) {
        return;
    }
    let maximized = window.is_maximized().unwrap_or(false);
    let mut remembered = state.window.lock().unwrap();
    remembered.maximized = maximized;
    if !maximized {
        if let (Ok(position), Ok(size), Ok(scale)) = (window.outer_position(), window.inner_size(), window.scale_factor()) {
            remembered.bounds = Some(window_state::Bounds {
                x: position.x as f64 / scale,
                y: position.y as f64 / scale,
                width: size.width as f64 / scale,
                height: size.height as f64 / scale,
            });
        }
    }
    window_state::write(&state.data_dir, &remembered);
}

/// Lets the close go through: waits for a save still being written, then closes the window, which ends the app.
pub fn finish_close(app: &AppHandle, state: &AppState) {
    if state.closing.swap(true, Ordering::SeqCst) {
        return;
    }
    state.saves.idle();
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.destroy();
    }
}

/// Shows the window: as soon as index.html's boot screen is laid out (`boot_ready`), else when the
/// page has loaded, else after a few seconds. Until then it stays hidden, so it never shows blank.
pub fn reveal(window: &WebviewWindow, state: &AppState) {
    if window.is_visible().unwrap_or(true) {
        return;
    }
    // The second test hook: when the window first appeared (measure scripts read it).
    if state.smoke {
        println!("SMOKE_SHOWN");
    }
    if state.offscreen {
        let _ = window.show();
        return;
    }
    if state.window.lock().unwrap().maximized {
        let _ = window.maximize();
    }
    let _ = window.show();
    let _ = window.set_focus();
    // Only from here on: bounds seen before the window is restored would overwrite the remembered state.
    state.tracking.store(true, Ordering::SeqCst);
}

/// What the packaged Electron app, which had no menu and no context-menu handler, did not offer
/// either: WebView2's own context menu (Back, Refresh, Save as, Print, ...) and its browser
/// shortcuts (F5, Ctrl+R, Ctrl+P, Ctrl+F, ...). Debug builds keep both for the developer tools.
#[cfg(windows)]
fn lock_down_webview(window: &WebviewWindow) {
    if cfg!(debug_assertions) {
        return;
    }
    let _ = window.with_webview(|webview| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
        use windows_core::Interface;
        let Ok(core) = webview.controller().CoreWebView2() else { return };
        let Ok(settings) = core.Settings() else { return };
        let _ = settings.SetAreDefaultContextMenusEnabled(false);
        if let Ok(settings) = settings.cast::<ICoreWebView2Settings3>() {
            let _ = settings.SetAreBrowserAcceleratorKeysEnabled(false);
        }
    });
}

#[cfg(not(windows))]
fn lock_down_webview(_window: &WebviewWindow) {}

fn create_main_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let state = app.state::<AppState>();
    let saved = state.window.lock().unwrap().clone();
    let display = |m: &tauri::Monitor| {
        let area = m.work_area();
        Display { x: area.position.x as f64, y: area.position.y as f64, width: area.size.width as f64, height: area.size.height as f64, scale: m.scale_factor() }
    };
    let displays: Vec<Display> = app.available_monitors().unwrap_or_default().iter().map(display).collect();
    let primary = app.primary_monitor().ok().flatten().map(|m| display(&m));
    let (mut position, width, height) = window_state::initial_bounds(saved.bounds, &displays, primary);
    if state.offscreen {
        position = Some((-20000.0, -20000.0));
    }

    let nav_app = app.clone();
    let new_window_app = app.clone();
    let mut builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Pelagix")
        // No native title bar: the page draws the Smart Dex frame with its own window buttons (frame.rs).
        .decorations(false)
        .shadow(true)
        .inner_size(width, height)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .visible(false)
        .theme(Some(tauri_theme(saved.theme)))
        .background_color(background(saved.theme))
        .data_directory(state.data_dir.clone())
        // The app is a single page with hash routing; anything else is blocked, and https links open in the system browser.
        .on_navigation(move |url| {
            if commands::is_app_url(&nav_app, url) {
                return true;
            }
            if url.scheme() == "https" {
                let _ = open_https(&nav_app, url.as_str());
            }
            false
        })
        // No child windows: links that ask for one go to the system browser instead.
        .on_new_window(move |url, _features| {
            if url.scheme() == "https" {
                let _ = open_https(&new_window_app, url.as_str());
            }
            NewWindowResponse::Deny
        })
        // The taskbar and Alt+Tab show the page's title, as they did in Electron.
        .on_document_title_changed(|window, title| {
            let _ = window.set_title(&title);
        })
        .on_page_load(|window, payload| {
            if payload.event() != PageLoadEvent::Finished {
                return;
            }
            let app = window.app_handle().clone();
            let state = app.state::<AppState>();
            reveal(&window, &state);
            if state.page_loaded.swap(true, Ordering::SeqCst) {
                return;
            }
            // Update checks wait for the page, so they never compete with start-up.
            state.updates.start();
            // The one test hook: lets a script confirm the built app boots, then exits on its own.
            if state.smoke {
                println!("SMOKE_OK {}", window.title().unwrap_or_default());
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                    app.exit(0);
                });
            }
        });
    if position.is_none() {
        builder = builder.center();
    }
    if state.offscreen {
        builder = builder.focused(false).skip_taskbar(true);
    }
    if let Some(port) = state.cdp_port {
        // wry's own arguments, which this replaces, the DevTools port, and for a window kept off
        // screen the switches that keep Chromium drawing it (else screenshots stall).
        builder = builder.additional_browser_args(&format!(
            "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion --disable-backgrounding-occluded-windows --disable-renderer-backgrounding --disable-background-timer-throttling --remote-debugging-port={port}"
        ));
    }
    let window = builder.build()?;
    lock_down_webview(&window);
    frame::create_overlay(&window);
    if let Some((x, y)) = position {
        let _ = window.set_position(PhysicalPosition::new(x.round() as i32, y.round() as i32));
    }

    let events_window = window.clone();
    window.on_window_event(move |event| {
        let app = events_window.app_handle();
        let state = app.state::<AppState>();
        match event {
            WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
                // The page draws maximise or restore; tell it when that flips.
                let maximized = events_window.is_maximized().unwrap_or(false);
                if state.maximized.swap(maximized, Ordering::SeqCst) != maximized {
                    let (hover, pressed) = frame::pointer_state();
                    let _ = events_window.emit(frame::FRAME_EVENT, frame::FrameState { maximized, hover, pressed });
                }
                if !state.tracking.load(Ordering::SeqCst) {
                    return;
                }
                let generation = state.bounds_generation.fetch_add(1, Ordering::SeqCst) + 1;
                let window = events_window.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let state = window.app_handle().state::<AppState>();
                    if state.bounds_generation.load(Ordering::SeqCst) == generation {
                        capture_bounds(&window, &state);
                    }
                });
            }
            WindowEvent::CloseRequested { api, .. } => {
                state.bounds_generation.fetch_add(1, Ordering::SeqCst);
                capture_bounds(&events_window, &state);
                if state.closing.load(Ordering::SeqCst) {
                    return;
                }
                // The page writes what it has not saved yet (see the bridge), then answers with close_ready.
                api.prevent_close();
                if !state.page_loaded.load(Ordering::SeqCst) || events_window.emit(CLOSE_EVENT, ()).is_err() {
                    finish_close(app, &state);
                    return;
                }
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(CLOSE_GRACE).await;
                    let state = app.state::<AppState>();
                    finish_close(&app, &state);
                });
            }
            _ => {}
        }
    });

    // Never leave an invisible process behind if the page cannot load.
    let fallback = window.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let state = fallback.app_handle().state::<AppState>();
        reveal(&fallback, &state);
    });
    Ok(window)
}

/// GitHub's release list, for the notes and for the manual check. A test-identity build asks the
/// release tests' local server instead (the same one as its update manifest, manifest.rs).
fn releases_list_url() -> String {
    if distribution::TEST_IDENTITY {
        format!("http://{}:47613/repos/{REPO_SLUG}/releases?per_page=20", updates::manifest::TEST_HOST)
    } else {
        releases_api_url(REPO_SLUG, 20).expect("repository")
    }
}

pub fn run() {
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Info));
    let context = tauri::generate_context!();
    if let Err(err) = distribution::check_identity(&context.config().identifier, distribution::TEST_IDENTITY) {
        eprintln!("Pelagix cannot start: {err}");
        std::process::exit(1);
    }
    let version = context.package_info().version.to_string();
    let data_dir = match paths::data_dir() {
        Ok(dir) => dir,
        Err(err) => {
            eprintln!("Pelagix cannot start: {err}");
            std::process::exit(1);
        }
    };
    if let Err(err) = std::fs::create_dir_all(&data_dir) {
        eprintln!("Pelagix cannot create {}: {err}", data_dir.display());
        std::process::exit(1);
    }
    // One copy per data folder; a second start brings the first window to the front.
    if let single_instance::Instance::Second = single_instance::acquire(&data_dir, || {
        if let Some(app) = APP.get() {
            focus_main(app);
        }
    }) {
        return;
    }
    log::info!("data folder {}", data_dir.display());

    let smoke = std::env::var("PELAGIX_SMOKE").as_deref() == Ok("1");
    let test_args = distribution::test_args();
    let offscreen = std::env::var("PELAGIX_TEST_OFFSCREEN").as_deref() == Ok("1") || test_args.offscreen;
    // Looked at before the page can write a first save: that is how the updater tells a fresh install from an upgrade.
    let had_save_file = data_dir.join("save.json").exists();
    let had_updates_file = data_dir.join(UPDATES_FILE).exists();
    let saves = Arc::new(SaveStore::new(&data_dir));
    let sprites = SpriteService::new(&data_dir, sprites::http_fetcher(&version));
    let protocol_sprites = Arc::clone(&sprites);
    let window = window_state::read(&data_dir);

    // Which kind of copy this is, for the updater: see updates/model.rs.
    let updater_config = context.config().plugins.0.get("updater").cloned().unwrap_or_default();
    let manifest_url = updates::manifest::manifest_url(&updater_config, distribution::TEST_IDENTITY);
    let installed = std::env::current_exe().is_ok_and(|exe| uninstaller_path(&exe).is_file());
    let mode = detect_update_mode(&ModeInput {
        smoke,
        windows: cfg!(windows),
        packaged: !tauri::is_dev(),
        portable: distribution::PORTABLE,
        installed,
        updater_configured: manifest_url.is_some(),
    });

    let mut builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_opener::init());
    // Only the copy that installs updates has the updater. The page cannot call it (capabilities/default.json).
    if mode == UpdateMode::Auto {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }
    let app = builder
        .register_asynchronous_uri_scheme_protocol(sprite_request::SPRITE_SCHEME, move |ctx, request, responder| {
            let sprites = Arc::clone(&protocol_sprites);
            let from_main = ctx.webview_label() == "main";
            tauri::async_runtime::spawn(async move {
                let response = if from_main {
                    sprites.handle(request.method(), &request.uri().to_string()).await
                } else {
                    tauri::http::Response::builder().status(403).body(Vec::new()).unwrap()
                };
                responder.respond(response);
            });
        })
        .invoke_handler(tauri::generate_handler![
            commands::load_save,
            commands::write_save,
            commands::export_save,
            commands::import_save,
            commands::read_game_save,
            commands::read_shinydex,
            commands::sprite_cache_info,
            commands::clear_sprite_cache,
            commands::app_info,
            commands::open_external,
            commands::set_theme,
            commands::set_language,
            commands::update_state,
            commands::update_check,
            commands::update_download,
            commands::update_cancel,
            commands::update_install,
            commands::update_set_auto_check,
            commands::update_announced,
            commands::update_whats_new_seen,
            commands::close_ready,
            commands::boot_ready,
            commands::frame_minimize,
            commands::frame_toggle_maximize,
            commands::frame_close,
            commands::frame_system_menu,
            commands::frame_max_button,
            commands::frame_state,
        ])
        .setup(move |app| {
            let handle = app.handle().clone();
            let get = http_get();
            let url = releases_list_url();
            let fetch_version = version.clone();
            let list_get = get.clone();
            let check_manifest = match (mode, manifest_url) {
                (UpdateMode::Auto, Some(url)) => Some(updates::installer::manifest_checker(handle.clone(), get.clone(), url, version.clone())),
                _ => None,
            };
            if mode == UpdateMode::Auto {
                // The setup of the update that brought this version has ended by then.
                let product = app.package_info().name.clone();
                let local_data = app.path().local_data_dir().ok();
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_secs(30));
                    let temp = std::env::temp_dir();
                    let removed = updates::installer::remove_old_setups(&temp, &product);
                    if removed > 0 {
                        log::info!("removed {removed} folder(s) of earlier setups");
                    }
                    // What a 0.x copy's updater left: the setup of this version, which ran from there.
                    if let Some(local_data) = local_data {
                        let cache = updates::installer::electron_updater_cache(&local_data, &temp, distribution::TEST_IDENTITY);
                        if updates::installer::remove_electron_updater_cache(&cache) {
                            log::info!("removed {}", cache.display());
                        }
                    }
                });
            }
            let idle_saves = Arc::clone(&saves);
            let updates = UpdateService::new(ServiceDeps {
                mode,
                current_version: version.clone(),
                had_updates_file,
                had_save_file,
                store: UpdateStore::new(&data_dir),
                log: UpdateLog::new(&data_dir.join(UPDATES_LOG_FILE)),
                fetch_releases: Arc::new(move || {
                    let (get, url, version) = (list_get.clone(), url.clone(), fetch_version.clone());
                    Box::pin(async move { fetch_release_list(&get, &url, &version, chrono::Utc::now().timestamp_millis()).await })
                }),
                check_manifest,
                save_idle: Arc::new(move || idle_saves.idle()),
                on_state: Arc::new(move |state| {
                    let _ = handle.emit(UPDATE_EVENT, state);
                }),
                now: Arc::new(|| chrono::Utc::now().timestamp_millis()),
            });
            app.manage(AppState {
                data_dir: data_dir.clone(),
                saves,
                sprites,
                updates,
                language: Mutex::new("en".into()),
                window: Mutex::new(window),
                smoke,
                offscreen,
                cdp_port: test_args.cdp_port,
                page_loaded: AtomicBool::new(false),
                closing: AtomicBool::new(false),
                tracking: AtomicBool::new(false),
                maximized: AtomicBool::new(false),
                bounds_generation: AtomicU64::new(0),
            });
            let _ = APP.set(app.handle().clone());
            create_main_window(app.handle())?;
            Ok(())
        })
        .build(context)
        .expect("error while building the Pelagix app");

    app.run(|app: &AppHandle<Wry>, event| {
        // Let a save that is still being written reach the disk before the process goes away.
        if let RunEvent::Exit = event {
            if let Some(state) = app.try_state::<AppState>() {
                state.saves.idle();
            }
        }
    });
}
