//! The frameless window's title-bar behaviour (the page draws the bar; see
//! src/renderer/src/bridge/frame.ts and shell/WindowControls.tsx).
//!
//! - Dragging, double-click to maximise and Aero Snap by dragging: Tauri's drag region
//!   (`data-tauri-drag-region` in the page, `core:window:allow-start-dragging`).
//! - Resizing at the edges: Tauri's own handling of undecorated windows (the invisible resize
//!   borders outside the window, which its shadow keeps, plus a strip along the top edge).
//! - Windows 11 snap layouts on the maximise button: Windows only offers them when the window
//!   under the pointer says "this is a maximise button" (`HTMAXBUTTON` from `WM_NCHITTEST`). The
//!   page cannot, because WebView2 runs in another process; so an invisible native child window
//!   (layered, with no surface of its own) sits exactly over the page's maximise button and says
//!   it. It takes the mouse there, tells the page when it is hovered or held so the page can draw
//!   that, and maximises or restores on click. This is how Windows Terminal does it over its XAML
//!   title bar.
//! - Right click on the bar: the window's system menu, as on a native title bar.

use serde::Serialize;
use serde_json::Value;

/// Sent to the page whenever the window's state or the native maximise button's changes.
pub const FRAME_EVENT: &str = "pelagix:frame";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct FrameState {
    pub maximized: bool,
    /// The pointer is over the maximise button.
    pub hover: bool,
    /// The maximise button is held down.
    pub pressed: bool,
}

/// Where the page's maximise button is, in physical pixels of the window's client area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Largest sensible value for any edge: no window is wider than this many pixels.
const MAX_COORD: i64 = 32_000;
const MAX_SIDE: i64 = 2_000;

/// The `rect` argument of `frame_max_button`: an object with four whole, non-negative numbers, or
/// null for "no maximise button on screen".
pub fn parse_button_rect(value: Option<&Value>) -> Result<Option<ButtonRect>, String> {
    let Some(value) = value else { return Ok(None) };
    if value.is_null() {
        return Ok(None);
    }
    let Some(object) = value.as_object() else { return Err("frame_max_button: rect must be an object or null".into()) };
    let field = |name: &str, max: i64, min: i64| -> Result<i32, String> {
        let n = object.get(name).and_then(Value::as_i64).ok_or_else(|| format!("frame_max_button: rect.{name} must be a whole number"))?;
        if n < min || n > max {
            return Err(format!("frame_max_button: rect.{name} is out of range"));
        }
        Ok(n as i32)
    };
    Ok(Some(ButtonRect { x: field("x", MAX_COORD, 0)?, y: field("y", MAX_COORD, 0)?, width: field("width", MAX_SIDE, 1)?, height: field("height", MAX_SIDE, 1)? }))
}

#[cfg(windows)]
pub use native::{create_overlay, place_overlay, pointer_state, show_system_menu};

#[cfg(not(windows))]
pub fn create_overlay(_window: &tauri::WebviewWindow) {}
#[cfg(not(windows))]
pub fn place_overlay(_window: &tauri::WebviewWindow, _rect: Option<ButtonRect>) {}
#[cfg(not(windows))]
pub fn show_system_menu(_window: &tauri::WebviewWindow) {}
#[cfg(not(windows))]
pub fn pointer_state() -> (bool, bool) {
    (false, false)
}

#[cfg(windows)]
mod native {
    use super::{ButtonRect, FrameState, FRAME_EVENT};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use std::sync::Once;
    use tauri::{Emitter, WebviewWindow};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// The overlay window, once created (0 before).
    static OVERLAY: AtomicIsize = AtomicIsize::new(0);
    static HOVER: AtomicBool = AtomicBool::new(false);
    static PRESSED: AtomicBool = AtomicBool::new(false);
    static TRACKING: AtomicBool = AtomicBool::new(false);
    static REGISTER: Once = Once::new();
    /// The window whose events the page listens to.
    static WINDOW: std::sync::OnceLock<WebviewWindow> = std::sync::OnceLock::new();

    const CLASS_NAME: &str = "PELAGIX_MAX_BUTTON";
    /// In windows-sys's Controls module, which this crate does not otherwise need.
    const WM_MOUSELEAVE: u32 = 0x02A3;
    /// Tauri's own child window for resizing along the top edge (tauri-runtime-wry).
    const TAURI_RESIZE_CLASS: &str = "TAURI_DRAG_RESIZE_BORDERS";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn parent_of(window: &WebviewWindow) -> Option<HWND> {
        window.hwnd().ok().map(|h| h.0 as HWND)
    }

    pub fn pointer_state() -> (bool, bool) {
        (HOVER.load(Ordering::SeqCst), PRESSED.load(Ordering::SeqCst))
    }

    fn emit_state() {
        if let Some(window) = WINDOW.get() {
            let state = FrameState { maximized: window.is_maximized().unwrap_or(false), hover: HOVER.load(Ordering::SeqCst), pressed: PRESSED.load(Ordering::SeqCst) };
            let _ = window.emit(FRAME_EVENT, state);
        }
    }

    fn set_pointer(hover: bool, pressed: bool) {
        let changed = HOVER.swap(hover, Ordering::SeqCst) != hover;
        let changed = (PRESSED.swap(pressed, Ordering::SeqCst) != pressed) || changed;
        if changed {
            emit_state();
        }
    }

    unsafe extern "system" fn overlay_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            // The one thing this window is for: Windows sees a maximise button here.
            WM_NCHITTEST => HTMAXBUTTON as LRESULT,
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
                1
            }
            WM_NCMOUSEMOVE | WM_MOUSEMOVE => {
                if !TRACKING.swap(true, Ordering::SeqCst) {
                    let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                }
                set_pointer(true, PRESSED.load(Ordering::SeqCst));
                0
            }
            WM_NCMOUSELEAVE | WM_MOUSELEAVE => {
                TRACKING.store(false, Ordering::SeqCst);
                set_pointer(false, false);
                0
            }
            // Handled here: the default would draw an old-style caption button and run its own loop.
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK => {
                set_pointer(true, true);
                0
            }
            WM_NCLBUTTONUP => {
                if PRESSED.load(Ordering::SeqCst) {
                    set_pointer(true, false);
                    let parent = GetParent(hwnd);
                    if !parent.is_null() {
                        let command = if IsZoomed(parent) != 0 { SC_RESTORE } else { SC_MAXIMIZE };
                        PostMessageW(parent, WM_SYSCOMMAND, command as WPARAM, 0);
                    }
                }
                0
            }
            WM_NCRBUTTONUP => {
                let parent = GetParent(hwnd);
                if !parent.is_null() {
                    system_menu(parent);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    /// Creates the (hidden) overlay over the window; it shows once the page says where its button is.
    pub fn create_overlay(window: &WebviewWindow) {
        let _ = WINDOW.set(window.clone());
        let Some(parent) = parent_of(window) else { return };
        let class = wide(CLASS_NAME);
        unsafe {
            let instance = GetModuleHandleW(std::ptr::null());
            REGISTER.call_once(|| {
                let spec = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(overlay_proc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: instance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: class.as_ptr(),
                    hIconSm: std::ptr::null_mut(),
                };
                RegisterClassExW(&spec);
            });
            // Layered without a surface of its own: it draws nothing, so the page shows through,
            // but it still takes the mouse. A layered child needs the Windows 8+ manifest (build.rs).
            let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP, class.as_ptr(), std::ptr::null(), WS_CHILD | WS_CLIPSIBLINGS, 0, 0, 0, 0, parent, std::ptr::null_mut(), instance, std::ptr::null());
            if hwnd.is_null() {
                log::warn!("frame: no native maximise button (CreateWindowExW failed); the page's button works without snap layouts");
                return;
            }
            SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
            OVERLAY.store(hwnd as isize, Ordering::SeqCst);
        }
    }

    /// Puts the overlay over the page's maximise button, or hides it when there is none.
    pub fn place_overlay(window: &WebviewWindow, rect: Option<ButtonRect>) {
        let overlay = OVERLAY.load(Ordering::SeqCst) as HWND;
        if overlay.is_null() {
            return;
        }
        unsafe {
            let Some(rect) = rect else {
                ShowWindow(overlay, SW_HIDE);
                set_pointer(false, false);
                return;
            };
            // Just under Tauri's top-edge resize strip, so the top border still resizes over the
            // button as it does on a native window; above the webview.
            let parent = parent_of(window).unwrap_or(std::ptr::null_mut());
            let class = wide(TAURI_RESIZE_CLASS);
            let resize = FindWindowExW(parent, std::ptr::null_mut(), class.as_ptr(), std::ptr::null());
            let after = if resize.is_null() { HWND_TOP } else { resize };
            SetWindowPos(overlay, after, rect.x, rect.y, rect.width, rect.height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }

    /// The window's system menu at the pointer, with the entries a native window enables.
    fn system_menu(parent: HWND) {
        unsafe {
            let menu = GetSystemMenu(parent, 0);
            if menu.is_null() {
                return;
            }
            let maximized = IsZoomed(parent) != 0;
            let set = |item: u32, on: bool| {
                EnableMenuItem(menu, item, MF_BYCOMMAND | if on { MF_ENABLED } else { MF_GRAYED });
            };
            set(SC_RESTORE, maximized);
            set(SC_MOVE, !maximized);
            set(SC_SIZE, !maximized);
            set(SC_MINIMIZE, true);
            set(SC_MAXIMIZE, !maximized);
            set(SC_CLOSE, true);
            let mut point = POINT { x: 0, y: 0 };
            GetCursorPos(&mut point);
            let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, point.x, point.y, 0, parent, std::ptr::null());
            if command != 0 {
                PostMessageW(parent, WM_SYSCOMMAND, command as WPARAM, 0);
            }
        }
    }

    pub fn show_system_menu(window: &WebviewWindow) {
        if let Some(parent) = parent_of(window) {
            system_menu(parent);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_button_rectangle() {
        assert_eq!(parse_button_rect(Some(&json!({ "x": 1302, "y": 0, "width": 46, "height": 32 }))), Ok(Some(ButtonRect { x: 1302, y: 0, width: 46, height: 32 })));
        assert_eq!(parse_button_rect(Some(&json!(null))), Ok(None));
        assert_eq!(parse_button_rect(None), Ok(None));
    }

    #[test]
    fn refuses_what_it_cannot_place() {
        for bad in [json!([1, 2, 3, 4]), json!({ "x": 1.5, "y": 0, "width": 46, "height": 32 }), json!({ "x": -1, "y": 0, "width": 46, "height": 32 }), json!({ "x": 0, "y": 0, "width": 0, "height": 32 }), json!({ "x": 0, "y": 0, "width": 46 }), json!({ "x": 0, "y": 0, "width": 46, "height": 99_999 }), json!("x")] {
            assert!(parse_button_rect(Some(&bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn state_reaches_the_page_in_its_shape() {
        let state = FrameState { maximized: true, hover: false, pressed: false };
        assert_eq!(serde_json::to_value(state).unwrap(), json!({ "maximized": true, "hover": false, "pressed": false }));
    }
}
