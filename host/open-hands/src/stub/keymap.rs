//! Keyboard layouts on systems other than Windows: not implemented yet (ROADMAP, Linux host).
//! Nothing maps, so `esp_type` and `esp_keys` refuse.

/// The layout of the window in front (a Windows HKL there).
pub type Layout = isize;

pub fn foreground_layout() -> Layout {
    0
}

pub fn text(text: &str, _layout: Layout, _caps: bool) -> Result<Vec<(u8, u8)>, Vec<char>> {
    Err(text.chars().collect())
}

pub fn parse(_combo: &str, _layout: Layout) -> Result<(u8, u8), String> {
    Err("no keyboard layout support on this system".into())
}
