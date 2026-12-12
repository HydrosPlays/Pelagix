//! The one window's remembered size, position and theme, in window.json in the data folder: the
//! file and shape the Electron build used, `{ bounds: { x, y, width, height }, maximized, theme }`
//! in logical pixels, so an existing window.json carries over.

use crate::fs_util::atomic_write;
use crate::validate::Theme;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const DEFAULT_WIDTH: f64 = 1360.0;
pub const DEFAULT_HEIGHT: f64 = 860.0;
pub const MIN_WIDTH: f64 = 1040.0;
pub const MIN_HEIGHT: f64 = 680.0;
const TITLE_BAR_HEIGHT: f64 = 40.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowState {
    pub bounds: Option<Bounds>,
    pub maximized: bool,
    pub theme: Theme,
}

impl Default for WindowState {
    fn default() -> Self {
        WindowState { bounds: None, maximized: false, theme: Theme::Dark }
    }
}

/// Native colours per theme: the window and page background before the page paints, the colour
/// of the Smart Dex screen (--bg in styles/smartdex.css), which covers most of the window.
pub fn background(theme: Theme) -> (u8, u8, u8) {
    match theme {
        Theme::Dark => (0x06, 0x0a, 0x13),
        Theme::Light => (0xed, 0xf3, 0xfa),
    }
}

pub fn state_file(data_dir: &Path) -> PathBuf {
    data_dir.join("window.json")
}

fn int(value: &Value) -> Option<f64> {
    let n = value.as_f64()?;
    (n.is_finite() && n.fract() == 0.0).then_some(n)
}

/// First run, or an unreadable file: the defaults.
pub fn read(data_dir: &Path) -> WindowState {
    let Ok(text) = std::fs::read_to_string(state_file(data_dir)) else { return WindowState::default() };
    let Ok(Value::Object(raw)) = serde_json::from_str::<Value>(&text) else { return WindowState::default() };
    let bounds = raw.get("bounds").and_then(Value::as_object).and_then(|b| {
        Some(Bounds { x: int(b.get("x")?)?, y: int(b.get("y")?)?, width: int(b.get("width")?)?, height: int(b.get("height")?)? })
    });
    WindowState {
        bounds,
        maximized: raw.get("maximized") == Some(&Value::Bool(true)),
        theme: if raw.get("theme").and_then(Value::as_str) == Some("light") { Theme::Light } else { Theme::Dark },
    }
}

pub fn write(data_dir: &Path, state: &WindowState) {
    let bounds = state.bounds.map(|b| json!({ "x": b.x.round() as i64, "y": b.y.round() as i64, "width": b.width.round() as i64, "height": b.height.round() as i64 }));
    let text = json!({ "bounds": bounds, "maximized": state.maximized, "theme": state.theme }).to_string();
    if let Err(err) = atomic_write(&state_file(data_dir), text.as_bytes(), false) {
        log::warn!("[window] could not save window state: {err}");
    }
}

/// A display's work area in physical pixels and its scale.
#[derive(Debug, Clone, Copy)]
pub struct Display {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// Where and how large to open: the remembered bounds when they still land on a connected display
/// (at least 160 px of the window and its title bar visible), else the defaults, centred.
/// Position in physical pixels (None: centre it), size in logical pixels.
pub fn initial_bounds(saved: Option<Bounds>, displays: &[Display], primary: Option<Display>) -> (Option<(f64, f64)>, f64, f64) {
    if let Some(saved) = saved {
        for area in displays {
            let s = area.scale;
            let (logical_w, logical_h) = (area.width / s, area.height / s);
            let width = saved.width.max(MIN_WIDTH).min(logical_w);
            let height = saved.height.max(MIN_HEIGHT).min(logical_h);
            let (x, y) = (saved.x * s, saved.y * s);
            let visible_x = (x + width * s).min(area.x + area.width) - x.max(area.x);
            let title_bar_on_screen = y >= area.y - 8.0 * s && y <= area.y + area.height - TITLE_BAR_HEIGHT * s;
            if visible_x >= 160.0 * s && title_bar_on_screen {
                return (Some((x, y)), width, height);
            }
        }
    }
    match primary {
        Some(area) => (None, DEFAULT_WIDTH.min(area.width / area.scale), DEFAULT_HEIGHT.min(area.height / area.scale)),
        None => (None, DEFAULT_WIDTH, DEFAULT_HEIGHT),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FULL_HD: Display = Display { x: 0.0, y: 0.0, width: 1920.0, height: 1040.0, scale: 1.0 };

    #[test]
    fn reads_what_the_electron_build_wrote_and_writes_the_same_shape() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(state_file(dir.path()), r#"{"bounds":{"x":80,"y":60,"width":1440,"height":900},"maximized":false,"theme":"light"}"#).unwrap();
        let state = read(dir.path());
        assert_eq!(state, WindowState { bounds: Some(Bounds { x: 80.0, y: 60.0, width: 1440.0, height: 900.0 }), maximized: false, theme: Theme::Light });
        write(dir.path(), &WindowState { maximized: true, ..state });
        assert_eq!(std::fs::read_to_string(state_file(dir.path())).unwrap(), r#"{"bounds":{"x":80,"y":60,"width":1440,"height":900},"maximized":true,"theme":"light"}"#);
    }

    #[test]
    fn starts_from_the_defaults_without_a_usable_file() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(read(dir.path()), WindowState::default());
        std::fs::write(state_file(dir.path()), r#"{"bounds":{"x":1.5,"y":0,"width":10,"height":10},"theme":"blue","maximized":"yes"}"#).unwrap();
        assert_eq!(read(dir.path()), WindowState::default());
        std::fs::write(state_file(dir.path()), "{ broken").unwrap();
        assert_eq!(read(dir.path()), WindowState::default());
    }

    #[test]
    fn opens_where_it_was_when_that_is_still_on_screen() {
        let saved = Bounds { x: 100.0, y: 50.0, width: 1400.0, height: 900.0 };
        assert_eq!(initial_bounds(Some(saved), &[FULL_HD], Some(FULL_HD)), (Some((100.0, 50.0)), 1400.0, 900.0));
        // Too small for the minimum, too large for the display.
        let odd = Bounds { x: 0.0, y: 0.0, width: 500.0, height: 5000.0 };
        assert_eq!(initial_bounds(Some(odd), &[FULL_HD], Some(FULL_HD)), (Some((0.0, 0.0)), MIN_WIDTH, 1040.0));
        // At 150 % the logical position is scaled to the display's pixels.
        let scaled = Display { x: 0.0, y: 0.0, width: 2880.0, height: 1560.0, scale: 1.5 };
        assert_eq!(initial_bounds(Some(saved), &[scaled], Some(scaled)), (Some((150.0, 75.0)), 1400.0, 900.0));
    }

    #[test]
    fn opens_centred_with_the_defaults_when_the_display_is_gone() {
        let off_screen = Bounds { x: 3000.0, y: 100.0, width: 1400.0, height: 900.0 };
        assert_eq!(initial_bounds(Some(off_screen), &[FULL_HD], Some(FULL_HD)), (None, DEFAULT_WIDTH, DEFAULT_HEIGHT));
        let title_bar_below = Bounds { x: 100.0, y: 1030.0, width: 1400.0, height: 900.0 };
        assert_eq!(initial_bounds(Some(title_bar_below), &[FULL_HD], Some(FULL_HD)).0, None);
        let small = Display { x: 0.0, y: 0.0, width: 1280.0, height: 720.0, scale: 1.0 };
        assert_eq!(initial_bounds(None, &[small], Some(small)), (None, 1280.0, 720.0));
        assert_eq!(initial_bounds(None, &[], None), (None, DEFAULT_WIDTH, DEFAULT_HEIGHT));
    }
}
