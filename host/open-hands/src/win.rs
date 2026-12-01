//! Windows bits the host needs: physical-pixel cursor position and monitor geometry
//! (SPEC 7.4; the process declares PER_MONITOR_AWARE_V2 so both are in physical pixels),
//! and the guards of SPEC 7.3: input desktop, foreground integrity level, OS key state,
//! WinEvent hooks and Raw Input on a hidden message-only window.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows_sys::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TokenIntegrityLevel, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::StationsAndDesktops::{
    CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, DESKTOP_READOBJECTS, UOI_NAME,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForMonitor, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, MDT_EFFECTIVE_DPI,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MBUTTON, VK_RBUTTON, VK_RCONTROL,
    VK_RMENU, VK_RSHIFT, VK_RWIN, VK_XBUTTON1, VK_XBUTTON2,
};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, GetRawInputDeviceInfoW, RegisterRawInputDevices, HRAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RIDI_DEVICENAME, RID_HEADER,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetAncestor, GetCursorPos, GetForegroundWindow, GetMessageW,
    GetWindowRect, GetWindowTextW, WindowFromPoint, GA_ROOT,
    GetSystemMetrics, GetWindowThreadProcessId, RegisterClassW, EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_FOREGROUND,
    HWND_MESSAGE, MSG, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    WINEVENT_OUTOFCONTEXT, WM_INPUT, WNDCLASSW,
};

pub use crate::screen::{Monitor, Rect};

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

// ---- guards (SPEC 7.3) --------------------------------------------------------------------

/// Name of the input desktop; None when it cannot be opened (Winlogon, UAC secure desktop).
pub fn input_desktop() -> Option<String> {
    unsafe {
        let h = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 64];
        let mut need = 0u32;
        let ok = GetUserObjectInformationW(h, UOI_NAME, buf.as_mut_ptr().cast(), 2 * buf.len() as u32, &mut need);
        CloseDesktop(h);
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        (ok != 0).then(|| String::from_utf16_lossy(&buf[..n]))
    }
}

/// Mandatory integrity level RID of a process token (0x2000 medium, 0x3000 high, ...).
fn integrity(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        let mut buf = [0u64; 16]; // TOKEN_MANDATORY_LABEL + SID, 8-byte aligned
        let mut need = 0u32;
        let ok = GetTokenInformation(tok, TokenIntegrityLevel, buf.as_mut_ptr().cast(), 128, &mut need);
        CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let sid = (*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
        let n = *GetSidSubAuthorityCount(sid) as u32;
        Some(*GetSidSubAuthority(sid, n.checked_sub(1)?))
    }
}

/// The foreground window belongs to a process with a higher integrity level than ours, or
/// one whose level cannot be read (SPEC 7.3 elevated_foreground). No foreground window: false.
pub fn foreground_elevated() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return true;
        }
        let theirs = integrity(p);
        CloseHandle(p);
        match (theirs, integrity(GetCurrentProcess())) {
            (Some(t), Some(o)) => t > o,
            _ => true,
        }
    }
}

/// Foreground window: pid, exe name, title and rect (physical px); None when there is none.
pub fn foreground_info() -> Option<serde_json::Value> {
    window_info(unsafe { GetForegroundWindow() })
}

/// Top-level window under a screen point (receipt `window_under_cursor`).
pub fn window_at(x: i32, y: i32) -> Option<serde_json::Value> {
    window_info(unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) })
}

fn window_info(hwnd: HWND) -> Option<serde_json::Value> {
    unsafe {
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut t = [0u16; 512];
        let n = GetWindowTextW(hwnd, t.as_mut_ptr(), t.len() as i32).max(0) as usize;
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(hwnd, &mut r);
        let mut exe = None;
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !p.is_null() {
            let mut b = [0u16; 1024];
            let mut len = b.len() as u32;
            if QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, b.as_mut_ptr(), &mut len) != 0 {
                let path = String::from_utf16_lossy(&b[..len as usize]);
                exe = path.rsplit('\\').next().map(String::from);
            }
            CloseHandle(p);
        }
        Some(serde_json::json!({
            "pid": pid,
            "exe": exe,
            "title": String::from_utf16_lossy(&t[..n]),
            "rect": Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top },
        }))
    }
}

/// Foreground window handle (0 = none), for focus checks between steps.
pub fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}

/// Modifiers and mouse buttons the OS sees as held, in firmware bit layout
/// (HID modifier byte, button mask b0 L .. b4 forward). Mouse buttons are physical, not swapped.
pub fn os_held() -> (u8, u8) {
    let down = |vk: u16| unsafe { GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0 };
    let mods = [VK_LCONTROL, VK_LSHIFT, VK_LMENU, VK_LWIN, VK_RCONTROL, VK_RSHIFT, VK_RMENU, VK_RWIN];
    let btns = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_XBUTTON1, VK_XBUTTON2];
    let bits = |vks: &[u16]| vks.iter().enumerate().fold(0u8, |m, (i, &vk)| m | (down(vk) as u8) << i);
    (bits(&mods), bits(&btns))
}

#[derive(Debug, Clone, Copy)]
pub enum Guard {
    DesktopSwitch,
    Foreground,
    /// Raw Input from a keyboard or mouse that is not open_hands (synthetic input is ignored).
    UserInput,
}

static GUARD: OnceLock<Box<dyn Fn(Guard) + Send + Sync>> = OnceLock::new();

/// Guard trace on stderr when OPEN_HANDS_GUARD_LOG is set (HIL debugging).
fn log(a: std::fmt::Arguments) {
    static ON: OnceLock<bool> = OnceLock::new();
    if *ON.get_or_init(|| std::env::var_os("OPEN_HANDS_GUARD_LOG").is_some()) {
        eprintln!("[guard] {a}");
    }
}

/// Start the guard thread (once per process): WinEvent hooks for desktop switch and foreground
/// change, Raw Input sink for mice and keyboards. `on` runs on that thread and must be quick.
pub fn start_guards(on: impl Fn(Guard) + Send + Sync + 'static) {
    if GUARD.set(Box::new(on)).is_err() {
        return;
    }
    std::thread::spawn(|| unsafe {
        let name: Vec<u16> = "open_hands_guard\0".encode_utf16().collect();
        let inst = GetModuleHandleW(std::ptr::null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(guard_wndproc);
        wc.hInstance = inst;
        wc.lpszClassName = name.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), inst, std::ptr::null());
        let dev = |usage| RAWINPUTDEVICE { usUsagePage: 1, usUsage: usage, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
        let rid = [dev(2), dev(6)]; // generic desktop mouse, keyboard
        let ok = RegisterRawInputDevices(rid.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32);
        log(format_args!("guard window {hwnd:?}, raw input registered: {ok} (error {})", GetLastError()));
        for ev in [EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_DESKTOPSWITCH] {
            SetWinEventHook(ev, ev, std::ptr::null_mut(), Some(guard_winevent), 0, 0, WINEVENT_OUTOFCONTEXT);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}

unsafe extern "system" fn guard_winevent(_: HWINEVENTHOOK, event: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    let g = if event == EVENT_SYSTEM_DESKTOPSWITCH { Guard::DesktopSwitch } else { Guard::Foreground };
    if let Some(on) = GUARD.get() {
        on(g);
    }
}

thread_local! {
    /// Raw Input device handle -> is open_hands (by VID/PID in the device name).
    static OURS: std::cell::RefCell<HashMap<usize, bool>> = Default::default();
}

fn is_open_hands(h: HANDLE) -> bool {
    OURS.with(|m| {
        *m.borrow_mut().entry(h as usize).or_insert_with(|| {
            let mut buf = [0u16; 512];
            let mut n = buf.len() as u32;
            let got = unsafe { GetRawInputDeviceInfoW(h, RIDI_DEVICENAME, buf.as_mut_ptr().cast(), &mut n) };
            let name = String::from_utf16_lossy(&buf[..(got as usize).min(buf.len())]).to_uppercase();
            let ours = name.contains(&format!("VID_{:04X}&PID_{:04X}", crate::device::VID, crate::device::PID));
            log(format_args!("raw input device {h:?} = {name} (open_hands: {ours})"));
            ours
        })
    })
}

unsafe extern "system" fn guard_wndproc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_INPUT {
        let mut hdr: RAWINPUTHEADER = unsafe { std::mem::zeroed() };
        let mut size = size_of::<RAWINPUTHEADER>() as u32;
        let got = unsafe { GetRawInputData(l as HRAWINPUT, RID_HEADER, (&mut hdr as *mut RAWINPUTHEADER).cast(), &mut size, size) };
        log(format_args!("WM_INPUT type {} device {:?}", hdr.dwType, hdr.hDevice));
        if got != u32::MAX && !hdr.hDevice.is_null() && !is_open_hands(hdr.hDevice) {
            if let Some(on) = GUARD.get() {
                on(Guard::UserInput);
            }
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, w, l) }
}

/// `area` of the screen as w x h BGRA, top-down.
pub fn grab(area: Rect, w: i32, h: i32) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
        SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
        DIB_RGB_COLORS, HALFTONE, SRCCOPY,
    };
    unsafe {
        let src = GetDC(std::ptr::null_mut());
        let mem = CreateCompatibleDC(src);
        let bmp = CreateCompatibleBitmap(src, w, h);
        let old = SelectObject(mem, bmp);
        let ok = if (w, h) == (area.w, area.h) {
            BitBlt(mem, 0, 0, w, h, src, area.x, area.y, SRCCOPY | CAPTUREBLT)
        } else {
            SetStretchBltMode(mem, HALFTONE);
            SetBrushOrgEx(mem, 0, 0, std::ptr::null_mut());
            StretchBlt(mem, 0, 0, w, h, src, area.x, area.y, area.w, area.h, SRCCOPY | CAPTUREBLT)
        };
        SelectObject(mem, old); // GetDIBits wants the bitmap out of the DC
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };
        let mut buf = vec![0u8; (w * h * 4) as usize];
        let rows = GetDIBits(mem, bmp, 0, h as u32, buf.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), src);
        (ok != 0 && rows == h).then_some(buf)
    }
}
