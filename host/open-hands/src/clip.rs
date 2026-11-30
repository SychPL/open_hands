//! Clipboard for esp_paste (SPEC 7.7): CF_UNICODETEXT with the data rendered at once, plus
//! the formats that keep it out of clipboard history and cloud sync. The owner window exists
//! only while the clipboard is open, so nothing else waits on this process.

use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GlobalFree, HGLOBAL, HWND};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE};

#[derive(Debug, PartialEq)]
pub enum ClipError {
    /// Another program keeps the clipboard open.
    Busy,
    /// A clipboard call failed (named).
    Failed(&'static str),
}

/// "\r\n" and a lone "\n" both become "\r\n", the CF_UNICODETEXT convention.
pub fn crlf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

fn sequence() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.0) };
    }
}

struct Open;
impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

/// OpenClipboard, retried for 500 ms while another program has it open.
fn open(owner: HWND) -> Result<Open, ClipError> {
    let end = Instant::now() + Duration::from_millis(500);
    while unsafe { OpenClipboard(owner) } == 0 {
        if Instant::now() >= end {
            return Err(ClipError::Busy);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(Open)
}

/// A movable global block with `data`, ours until the clipboard takes it (freed on drop).
struct Block(HGLOBAL);
impl Drop for Block {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { GlobalFree(self.0) };
        }
    }
}

fn block(data: &[u8]) -> Result<Block, ClipError> {
    unsafe {
        let b = Block(GlobalAlloc(GMEM_MOVEABLE, data.len()));
        if b.0.is_null() {
            return Err(ClipError::Failed("GlobalAlloc"));
        }
        let p = GlobalLock(b.0) as *mut u8;
        if p.is_null() {
            return Err(ClipError::Failed("GlobalLock"));
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        GlobalUnlock(b.0);
        Ok(b)
    }
}

/// Replaces the clipboard with `text` (CRLF line ends). Everything is prepared before the
/// clipboard is emptied, so a failure there leaves the user's clipboard as it was.
pub fn put(text: &str) -> Result<(), ClipError> {
    let data: Vec<u8> = wide(&crlf(text)).iter().flat_map(|c| c.to_le_bytes()).collect();
    let mut blocks = vec![(CF_UNICODETEXT as u32, block(&data)?)];
    // Windows clipboard history, cloud clipboard and well-behaved clipboard managers skip it
    for name in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] {
        let f = unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
        if f == 0 {
            return Err(ClipError::Failed("RegisterClipboardFormatW"));
        }
        blocks.push((f, block(&0u32.to_le_bytes())?));
    }
    let class = wide("STATIC");
    // EmptyClipboard needs an owner window (with none, SetClipboardData fails)
    let hwnd = unsafe {
        CreateWindowExW(0, class.as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
    };
    if hwnd.is_null() {
        return Err(ClipError::Failed("CreateWindowExW"));
    }
    let _window = Window(hwnd); // dropped after `_open`: the clipboard is closed first
    let _open = open(hwnd)?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err(ClipError::Failed("EmptyClipboard"));
    }
    for (f, mut b) in blocks {
        if unsafe { SetClipboardData(f, b.0) }.is_null() {
            return Err(ClipError::Failed("SetClipboardData")); // `b` and the rest are freed
        }
        b.0 = std::ptr::null_mut(); // owned by the clipboard now
    }
    Ok(())
}

/// Whether the clipboard holds exactly `text` (as `put` wrote it) right now: the text is read
/// back and the sequence number is the same before and after, so nobody changed it between.
pub fn holds(text: &str) -> Result<bool, ClipError> {
    let want = wide(&crlf(text));
    let before = sequence();
    let open = open(std::ptr::null_mut())?;
    let same = unsafe {
        let h = GetClipboardData(CF_UNICODETEXT as u32);
        let p = if h.is_null() { std::ptr::null() } else { GlobalLock(h) as *const u16 };
        if p.is_null() {
            false
        } else {
            let n = GlobalSize(h) / 2;
            let same = n >= want.len() && std::slice::from_raw_parts(p, want.len()) == want.as_slice();
            GlobalUnlock(h);
            same
        }
    };
    drop(open);
    Ok(same && sequence() == before)
}

#[cfg(test)]
mod tests {
    use super::crlf;

    #[test]
    fn line_ends_become_crlf() {
        assert_eq!(crlf("a\nb\r\nc\n"), "a\r\nb\r\nc\r\n");
        assert_eq!(crlf("no newline"), "no newline");
        assert_eq!(crlf("\r\n\r\n"), "\r\n\r\n");
        assert_eq!(crlf("lone\rcr"), "lone\rcr");
    }
}
