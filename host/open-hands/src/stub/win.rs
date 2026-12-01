//! Desktop access on systems other than Windows: not implemented yet (ROADMAP, Linux host).
//! The MCP front refuses every tool call on these systems before anything here runs; the values
//! below are the ones that make the guards refuse an action, should one get this far.

pub use crate::screen::{Monitor, Rect};

pub fn set_dpi_aware() {}

pub fn cursor() -> (i32, i32) {
    (0, 0)
}

pub fn settled_cursor() -> (i32, i32) {
    (0, 0)
}

pub fn virtual_screen() -> Rect {
    Rect { x: 0, y: 0, w: 0, h: 0 }
}

pub fn monitors() -> Vec<Monitor> {
    Vec::new()
}

/// None: the input desktop is unknown, so the `secure_desktop` guard refuses.
pub fn input_desktop() -> Option<String> {
    None
}

/// true: the `elevated_foreground` guard refuses.
pub fn foreground_elevated() -> bool {
    true
}

pub fn foreground_info() -> Option<serde_json::Value> {
    None
}

pub fn window_at(_x: i32, _y: i32) -> Option<serde_json::Value> {
    None
}

pub fn foreground() -> usize {
    0
}

pub fn os_held() -> (u8, u8) {
    (0, 0)
}

#[derive(Debug, Clone, Copy)]
pub enum Guard {
    DesktopSwitch,
    Foreground,
    UserInput,
}

pub fn start_guards(_on: impl Fn(Guard) + Send + Sync + 'static) {}

pub fn grab(_area: Rect, _w: i32, _h: i32) -> Option<Vec<u8>> {
    None
}
