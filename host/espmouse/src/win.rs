//! Windows bits the host needs: physical-pixel cursor position and monitor geometry
//! (SPEC 7.4). The process declares PER_MONITOR_AWARE_V2 so both are in physical pixels.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize)]
pub struct Monitor {
    pub rect: Rect,
    pub dpi: u32,
}

pub fn set_dpi_aware() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

/// Cursor position once it stops moving: 2 equal reads 5 ms apart, at most 50 ms (SPEC 7.4).
pub fn settled_cursor() -> (i32, i32) {
    let end = Instant::now() + Duration::from_millis(50);
    let mut last = cursor();
    while Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
        let p = cursor();
        if p == last {
            return p;
        }
        last = p;
    }
    last
}

pub fn virtual_screen() -> Rect {
    unsafe {
        Rect {
            x: GetSystemMetrics(SM_XVIRTUALSCREEN),
            y: GetSystemMetrics(SM_YVIRTUALSCREEN),
            w: GetSystemMetrics(SM_CXVIRTUALSCREEN),
            h: GetSystemMetrics(SM_CYVIRTUALSCREEN),
        }
    }
}

pub fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn cb(m: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        let out = unsafe { &mut *(data as *mut Vec<Monitor>) };
        let r = unsafe { &*r };
        let (mut dx, mut dy) = (96u32, 96u32);
        unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) };
        out.push(Monitor { rect: Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }, dpi: dx });
        1
    }
    let mut out: Vec<Monitor> = Vec::new();
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(cb), &mut out as *mut _ as LPARAM) };
    out
}

/// Hash of monitor rectangles and DPI: a change invalidates the calibration (SPEC 7.4).
pub fn geometry_hash(mons: &[Monitor]) -> u64 {
    let mut h = DefaultHasher::new();
    mons.hash(&mut h);
    h.finish()
}
