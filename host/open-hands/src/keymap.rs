//! Key names for esp_keys (SPEC 7.6): "ctrl+shift+esc" -> (HID modifier bits, HID usage).
//! Letters, digits and punctuation go through the keyboard layout of the foreground window
//! (VkKeyScanExW), so ctrl+z hits the key that types z; vk -> scancode -> usage is the
//! layout-independent part. esp_type text goes the same way, each character verified with
//! ToUnicodeEx (SPEC 7.6).
// ponytail: scancode table covers the main block only; characters elsewhere (numpad) are
// unmappable, which VkKeyScanExW never prefers for printable text anyway.

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, MapVirtualKeyExW, ToUnicodeEx, VkKeyScanExW, HKL, MAPVK_VK_TO_VSC_EX, VK_CAPITAL, VK_CONTROL,
    VK_LCONTROL, VK_LSHIFT, VK_MENU, VK_RMENU, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub const LCTRL: u8 = 0x01;
pub const LSHIFT: u8 = 0x02;
pub const LALT: u8 = 0x04;
pub const LWIN: u8 = 0x08;
pub const RALT: u8 = 0x40;

/// Keyboard layout of the foreground window's thread (SPEC 7.6 step 1).
pub fn foreground_layout() -> HKL {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), std::ptr::null_mut())) }
}

fn modifier(name: &str) -> Option<u8> {
    Some(match name {
        "ctrl" | "control" => LCTRL,
        "shift" => LSHIFT,
        "alt" => LALT,
        "win" | "windows" => LWIN,
        _ => return None,
    })
}

fn named(name: &str) -> Option<u8> {
    Some(match name {
        "enter" | "return" => 0x28,
        "esc" | "escape" => 0x29,
        "backspace" => 0x2A,
        "tab" => 0x2B,
        "space" => 0x2C,
        "printscreen" => 0x46,
        "scrolllock" => 0x47,
        "pause" => 0x48,
        "insert" => 0x49,
        "home" => 0x4A,
        "pageup" => 0x4B,
        "delete" | "del" => 0x4C,
        "end" => 0x4D,
        "pagedown" => 0x4E,
        "right" => 0x4F,
        "left" => 0x50,
        "down" => 0x51,
        "up" => 0x52,
        "menu" | "apps" => 0x65,
        _ => {
            let n: u8 = name.strip_prefix('f')?.parse().ok()?;
            match n {
                1..=12 => 0x3A + n - 1,
                13..=24 => 0x68 + n - 13,
                _ => return None,
            }
        }
    })
}

/// Set-1 scancode of the main block -> HID usage (keyboard page).
pub fn usage(scancode: u32) -> Option<u8> {
    const ROW1: [u8; 12] = [0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2D, 0x2E]; // 1..0 - =
    const ROW2: [u8; 12] = [0x14, 0x1A, 0x08, 0x15, 0x17, 0x1C, 0x18, 0x0C, 0x12, 0x13, 0x2F, 0x30]; // q..p [ ]
    const ROW3: [u8; 12] = [0x04, 0x16, 0x07, 0x09, 0x0A, 0x0B, 0x0D, 0x0E, 0x0F, 0x33, 0x34, 0x35]; // a..l ; ' `
    const ROW4: [u8; 11] = [0x31, 0x1D, 0x1B, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38]; // \ z..m , . /
    let s = scancode as usize;
    match s {
        0x02..=0x0D => Some(ROW1[s - 0x02]),
        0x10..=0x1B => Some(ROW2[s - 0x10]),
        0x1E..=0x29 => Some(ROW3[s - 0x1E]),
        0x2B..=0x35 => Some(ROW4[s - 0x2B]),
        0x39 => Some(0x2C),
        0x56 => Some(0x64), // ISO key between left shift and z
        _ => None,
    }
}

/// One character through the layout: HID usage plus the modifiers the layout needs for it.
fn char_key(c: char, hkl: HKL) -> Result<(u8, u8), String> {
    // letters and digits: the key itself, case-insensitive (ctrl+Z is ctrl+z, ctrl+1 is the
    // digit-row key even where the layout needs Shift for the digit)
    let alnum = c.is_ascii_alphanumeric();
    let c = c.to_ascii_lowercase();
    let r = if c.is_ascii() { unsafe { VkKeyScanExW(c as u16, hkl) } } else { -1 };
    let (vk, shift) = if r == -1 {
        if !c.is_ascii_alphanumeric() {
            return Err(format!("'{c}' is not on the current keyboard layout"));
        }
        (c.to_ascii_uppercase() as u32, 0) // VK_A..VK_Z, VK_0..VK_9: same key on every layout
    } else {
        ((r & 0xFF) as u32, (r >> 8) & 0x7)
    };
    let mods = if alnum {
        0
    } else {
        match shift {
            0 => 0,
            1 => LSHIFT,
            6 => LCTRL | RALT, // AltGr, as Windows generates it
            7 => LSHIFT | LCTRL | RALT,
            s => return Err(format!("'{c}' needs modifier state {s}")),
        }
    };
    let sc = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, hkl) };
    usage(sc).map(|u| (mods, u)).ok_or_else(|| format!("'{c}' (scancode {sc:#x}) has no HID usage"))
}

/// SPEC 7.6: text -> TYPE pairs (HID modifiers, usage) for layout `hkl` with Caps Lock
/// `caps`. Every character is checked with ToUnicodeEx; Err lists the ones that cannot be
/// typed (not on the layout, dead keys, outside the BMP, control characters).
pub fn text(text: &str, hkl: HKL, caps: bool) -> Result<Vec<(u8, u8)>, Vec<char>> {
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for c in text.replace("\r\n", "\n").chars() {
        let p = match c {
            '\n' | '\r' => Some(vec![(0, 0x28)]),
            '\t' => Some(vec![(0, 0x2B)]),
            c if c.is_control() => None,
            c => type_char(c, hkl, caps),
        };
        match p {
            Some(p) => out.extend(p),
            None if !bad.contains(&c) => bad.push(c),
            None => {}
        }
    }
    if bad.is_empty() {
        Ok(out)
    } else {
        Err(bad)
    }
}

fn type_char(c: char, hkl: HKL, caps: bool) -> Option<Vec<(u8, u8)>> {
    let mut u = [0u16; 2];
    if c.encode_utf16(&mut u).len() != 1 {
        return None;
    }
    let r = unsafe { VkKeyScanExW(u[0], hkl) };
    if r == -1 {
        return None;
    }
    let (vk, state) = ((r & 0xFF) as u32, (r >> 8) & 0xFF);
    let mods = match state {
        0 => 0,
        1 => LSHIFT,
        6 => LCTRL | RALT, // AltGr, as Windows generates it
        7 => LSHIFT | LCTRL | RALT,
        _ => return None,
    };
    let sc = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, hkl) };
    let usage = usage(sc)?;
    // Caps Lock may flip the case: keep the Shift that ToUnicodeEx confirms types `c`
    for m in [mods, mods ^ LSHIFT] {
        match typed(vk, sc, m, caps, hkl) {
            (1, t) if t == u[0] => return Some(vec![(m, usage)]),
            // a dead key whose own character is `c` (e.g. ~ on Polish programmer's): it
            // types `c` when followed by Space
            (-1, t) if t == u[0] => return Some(vec![(m, usage), (0, 0x2C)]),
            _ => {}
        }
    }
    None
}

/// ToUnicodeEx result and first unit for the key with these modifiers, without touching
/// the keyboard state (flag 4).
fn typed(vk: u32, sc: u32, mods: u8, caps: bool, hkl: HKL) -> (i32, u16) {
    let mut ks = [0u8; 256];
    let mut set = |vks: &[u16]| vks.iter().for_each(|&v| ks[v as usize] = 0x80);
    if mods & LSHIFT != 0 {
        set(&[VK_SHIFT, VK_LSHIFT]);
    }
    if mods & LCTRL != 0 {
        set(&[VK_CONTROL, VK_LCONTROL]);
    }
    if mods & RALT != 0 {
        set(&[VK_MENU, VK_RMENU]);
    }
    if caps {
        ks[VK_CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 4];
    let n = unsafe { ToUnicodeEx(vk, sc & 0xFF, ks.as_ptr(), buf.as_mut_ptr(), 4, 0x4, hkl) };
    (n, buf[0])
}

/// Parse one combo: modifiers plus at most one key, e.g. "ctrl+shift+esc", "win", "alt+f4".
/// `plus` and `minus` name the + and - keys.
pub fn parse(combo: &str, hkl: HKL) -> Result<(u8, u8), String> {
    let (mut mods, mut key) = (0u8, None);
    for part in combo.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        if let Some(m) = modifier(&part) {
            mods |= m;
            continue;
        }
        if key.is_some() {
            return Err(format!("'{combo}': more than one non-modifier key"));
        }
        let mut cs = part.chars();
        key = Some(match (named(&part), cs.next(), cs.next()) {
            (Some(u), ..) => (0, u),
            (None, Some(c), None) => char_key(c, hkl)?,
            _ if part == "plus" => char_key('+', hkl)?,
            _ if part == "minus" => char_key('-', hkl)?,
            _ => return Err(format!("'{combo}': unknown key '{part}'")),
        });
    }
    let (extra, usage) = key.unwrap_or((0, 0));
    Ok((mods | extra, usage))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_modifiers() {
        let hkl = unsafe { GetKeyboardLayout(0) };
        assert_eq!(parse("ctrl+shift+esc", hkl), Ok((LCTRL | LSHIFT, 0x29)));
        assert_eq!(parse("Alt+F4", hkl), Ok((LALT, 0x3D)));
        assert_eq!(parse("win", hkl), Ok((LWIN, 0)));
        assert_eq!(parse("f24", hkl), Ok((0, 0x73)));
        assert_eq!(parse("ctrl+pagedown", hkl), Ok((LCTRL, 0x4E)));
        assert!(parse("ctrl+a+b", hkl).is_err());
        assert!(parse("ctrl+bogus", hkl).is_err());
        assert!(parse("f25", hkl).is_err());
    }

    #[test]
    fn letters_and_digits_hit_distinct_keys_on_the_current_layout() {
        let hkl = unsafe { GetKeyboardLayout(0) };
        let mut seen = std::collections::HashSet::new();
        for c in ('a'..='z').chain('0'..='9') {
            let (mods, u) = parse(&format!("ctrl+{c}"), hkl).unwrap();
            assert_eq!(mods, LCTRL, "{c}");
            assert!(seen.insert(u), "{c} -> {u:#x} twice");
            assert_eq!(parse(&format!("ctrl+{}", c.to_ascii_uppercase()), hkl).unwrap(), (mods, u));
        }
    }

    /// Installed layouts only: loading another one would add it to the user's language bar.
    fn installed(klid: u32) -> Option<HKL> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutList;
        let mut l = [std::ptr::null_mut(); 32];
        let n = unsafe { GetKeyboardLayoutList(32, l.as_mut_ptr()) } as usize;
        l[..n].iter().copied().find(|&h| h as usize as u32 == klid)
    }

    #[test]
    fn text_on_polish_programmers_and_us_layouts() {
        let ascii: String = (' '..='~').collect();
        let pl = "ąćęłńóśźżĄĆĘŁŃÓŚŹŻ";
        let mut tested = 0;
        for (klid, extra) in [(0x0415_0415u32, pl), (0x0409_0409, "")] {
            let Some(hkl) = installed(klid) else { continue };
            tested += 1;
            for caps in [false, true] {
                let all = format!("{ascii}{extra}\n\t");
                let p = text(&all, hkl, caps).unwrap_or_else(|bad| panic!("{klid:08x} caps={caps}: {bad:?}"));
                assert!(p.len() >= all.chars().count());
            }
            assert_eq!(text("a", hkl, false), Ok(vec![(0, 0x04)]));
            assert_eq!(text("a", hkl, true), Ok(vec![(LSHIFT, 0x04)]), "Caps Lock compensated");
            assert_eq!(text("A", hkl, true), Ok(vec![(0, 0x04)]));
            assert_eq!(text("@", hkl, false), Ok(vec![(LSHIFT, 0x1F)]));
            assert_eq!(text("x\r\ny", hkl, false).map(|p| p.len()), Ok(3), "CRLF is one Enter");
        }
        if let Some(hkl) = installed(0x0415_0415) {
            assert_eq!(text("ą", hkl, false), Ok(vec![(LCTRL | RALT, 0x04)]));
            assert_eq!(text("Ż", hkl, false), Ok(vec![(LSHIFT | LCTRL | RALT, 0x1D)]));
            assert_eq!(text("~", hkl, false), Ok(vec![(LSHIFT, 0x35), (0, 0x2C)]), "dead key + space");
        }
        assert!(tested > 0, "neither layout installed");
    }

    #[test]
    fn unmappable_characters_are_listed_once() {
        let hkl = unsafe { GetKeyboardLayout(0) };
        assert_eq!(text("a\u{1F600}b\u{1F600}\u{7}", hkl, false), Err(vec!['\u{1F600}', '\u{7}']));
    }

    #[test]
    fn scancode_table_matches_hid_order() {
        assert_eq!(usage(0x1E), Some(0x04)); // a
        assert_eq!(usage(0x2C), Some(0x1D)); // z
        assert_eq!(usage(0x0B), Some(0x27)); // 0
        assert_eq!(usage(0x02), Some(0x1E)); // 1
        assert_eq!(usage(0x1C), None); // enter goes by name
    }
}
