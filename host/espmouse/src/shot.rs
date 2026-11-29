//! esp_screenshot and the screenshot coordinate space (SPEC 7.5). Both live in the MCP front
//! process: the image never crosses the leader's pipe, and each client resolves its own
//! screenshot_ids. Capture is GDI in physical pixels, scaled down with HALFTONE StretchBlt.

use crate::dispatch::{fail, Fail};
use crate::win::{self, Monitor, Rect};
use base64::Engine;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC,
    SelectObject, SetBrushOrgEx, SetStretchBltMode, StretchBlt, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT,
    DIB_RGB_COLORS, HALFTONE, SRCCOPY,
};

const KEEP: usize = 16;

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Jpeg,
    Png,
}

#[derive(Deserialize, JsonSchema)]
pub struct ScreenshotArgs {
    /// Index into `monitors` of esp_status (default: the primary monitor).
    monitor: Option<usize>,
    /// Or a region in physical screen pixels; it must lie on one monitor.
    region: Option<Rect>,
    /// Largest image width in px, 100..3840 (default 1568, config screenshot_max_width). Never scaled up.
    max_width: Option<u32>,
    /// jpeg (default) or png.
    format: Option<Format>,
    /// JPEG quality 1..100 (default 80).
    quality: Option<u8>,
}

struct Shot {
    id: String,
    origin: (i32, i32),
    /// image px per screen px, per axis: the height is rounded, so they differ slightly
    scale: (f64, f64),
    w: i32,
    h: i32,
    monitors: Vec<Monitor>,
}

/// The last 16 screenshots of this client (SPEC 7.5), newest last.
#[derive(Default)]
pub struct Shots(Mutex<VecDeque<Shot>>);

fn generation(m: &[Monitor]) -> u64 {
    let mut h = DefaultHasher::new();
    m.hash(&mut h);
    h.finish()
}

/// Fingerprint of the current monitor layout (`display_generation` of a screenshot).
pub fn display_generation() -> String {
    format!("{:016x}", generation(&win::monitors()))
}

impl Shots {
    /// Capture; returns the receipt and the image as (base64, mime type).
    pub fn take(&self, a: ScreenshotArgs) -> Result<(Value, String, &'static str), Fail> {
        if !win::input_desktop().is_some_and(|n| n.eq_ignore_ascii_case("Default")) {
            return Err(fail("secure_desktop", "a lock screen or UAC prompt is up: nothing to capture", false)
                .hint("Ask the user."));
        }
        let monitors = win::monitors();
        let area = match (a.monitor, a.region) {
            (Some(_), Some(_)) => return Err(fail("bad_args", "give monitor or region, not both", false)),
            (Some(i), None) => monitors.get(i).map(|m| m.rect).ok_or_else(|| {
                fail("bad_args", format!("monitor {i} does not exist ({} monitors)", monitors.len()), false)
            })?,
            (None, Some(r)) => {
                let inside = |m: &&Monitor| {
                    m.rect.contains(r.x, r.y) && m.rect.contains(r.x + r.w - 1, r.y + r.h - 1)
                };
                if r.w < 1 || r.h < 1 || !monitors.iter().any(|m| inside(&m)) {
                    return Err(fail("bad_args", "the region must be non-empty and lie on one monitor", false));
                }
                r
            }
            (None, None) => monitors.iter().find(|m| m.rect.contains(0, 0)).or(monitors.first()).map(|m| m.rect).ok_or_else(|| fail("device_error", "no monitor found", false))?,
        };
        let max_w = a.max_width.unwrap_or(crate::config::get().screenshot_max_width);
        if !(100..=3840).contains(&max_w) {
            return Err(fail("bad_args", "max_width must be 100..3840", false));
        }
        let quality = a.quality.unwrap_or(80);
        if !(1..=100).contains(&quality) {
            return Err(fail("bad_args", "quality must be 1..100", false));
        }
        let w = area.w.min(max_w as i32);
        let scale = w as f64 / area.w as f64;
        let h = ((area.h as f64 * scale).round() as i32).max(1);
        let bgra = grab(area, w, h).ok_or_else(|| fail("device_error", "screen capture failed", true))?;
        let format = a.format.unwrap_or(Format::Jpeg);
        let (bytes, mime) = encode(&bgra, w as u32, h as u32, format, quality)?;
        let id = format!("s{:x}", generation(&monitors) ^ rand());
        let v = json!({
            "screenshot_id": id,
            "origin_x": area.x,
            "origin_y": area.y,
            "scale": scale,
            "width": w,
            "height": h,
            "display_generation": format!("{:016x}", generation(&monitors)),
            "hint": "Pass coords \"screenshot\" and this screenshot_id to position tools to use image pixels.",
        });
        let mut q = self.0.lock().unwrap();
        q.push_back(Shot { id, origin: (area.x, area.y), scale: (scale, h as f64 / area.h as f64), w, h, monitors });
        if q.len() > KEEP {
            q.pop_front();
        }
        Ok((v, base64::engine::general_purpose::STANDARD.encode(bytes), mime))
    }

    /// Rewrite screenshot coordinates in tool arguments to screen pixels (SPEC 7.5):
    /// image pixel i covers screen [i/scale, (i+1)/scale); its centre is taken.
    /// Returns what the call aimed at in image space, for the receipt.
    pub fn to_screen(&self, args: &mut Value) -> Result<Option<Value>, Fail> {
        if args["coords"] != "screenshot" {
            return Ok(None);
        }
        let Some(id) = args["screenshot_id"].as_str().map(String::from) else {
            return Err(fail("bad_args", "coords \"screenshot\" needs screenshot_id", false));
        };
        let q = self.0.lock().unwrap();
        let s = q.iter().find(|s| s.id == id).ok_or_else(|| {
            fail("unknown_screenshot", format!("no screenshot {id} (only the last {KEEP} are kept)"), false)
                .hint("Take a new screenshot.")
        })?;
        if s.monitors != win::monitors() {
            return Err(fail("stale_screenshot", "the display layout changed since the screenshot", false)
                .hint("Take a new screenshot."));
        }
        let mut aimed = json!({"coords": "screenshot", "screenshot_id": id});
        for (kx, ky) in [("x", "y"), ("from_x", "from_y"), ("to_x", "to_y")] {
            let (Some(x), Some(y)) = (args[kx].as_i64(), args[ky].as_i64()) else { continue };
            if !(0..s.w as i64).contains(&x) || !(0..s.h as i64).contains(&y) {
                return Err(fail("bad_args", format!("({x}, {y}) is outside the {}x{} screenshot", s.w, s.h), false));
            }
            let px = |i: i64, o: i32, scale: f64| o + ((i as f64 + 0.5) / scale).floor() as i32;
            aimed[kx] = json!(x);
            aimed[ky] = json!(y);
            args[kx] = json!(px(x, s.origin.0, s.scale.0));
            args[ky] = json!(px(y, s.origin.1, s.scale.1));
        }
        let o = args.as_object_mut().unwrap();
        o.remove("coords");
        o.remove("screenshot_id");
        // the leader checks it again right before the action, after any wait for its turn
        o.insert("display_check".into(), json!(format!("{:016x}", generation(&s.monitors))));
        Ok(Some(aimed))
    }
}

fn rand() -> u64 {
    use std::hash::BuildHasher;
    std::collections::hash_map::RandomState::new().hash_one(std::time::Instant::now())
}

/// `area` of the screen as w x h BGRA, top-down.
fn grab(area: Rect, w: i32, h: i32) -> Option<Vec<u8>> {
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

fn encode(bgra: &[u8], w: u32, h: u32, f: Format, quality: u8) -> Result<(Vec<u8>, &'static str), Fail> {
    let err = |e: String| fail("device_error", format!("image encoding failed: {e}"), false);
    let mut out = Vec::new();
    match f {
        Format::Jpeg => {
            jpeg_encoder::Encoder::new(&mut out, quality)
                .encode(bgra, w as u16, h as u16, jpeg_encoder::ColorType::Bgra)
                .map_err(|e| err(e.to_string()))?;
            Ok((out, "image/jpeg"))
        }
        Format::Png => {
            let rgb: Vec<u8> = bgra.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect();
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Rgb);
            e.set_depth(png::BitDepth::Eight);
            e.set_compression(png::Compression::Fast);
            e.write_header().and_then(|mut wr| wr.write_image_data(&rgb)).map_err(|e| err(e.to_string()))?;
            Ok((out, "image/png"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_shot(origin: (i32, i32), scale: f64, w: i32, h: i32) -> Shots {
        let s = Shots::default();
        s.0.lock().unwrap().push_back(Shot { id: "s1".into(), origin, scale: (scale, scale), w, h, monitors: win::monitors() });
        s
    }

    #[test]
    fn screenshot_pixels_map_to_the_centre_of_their_screen_area() {
        let s = with_shot((-1920, 100), 0.5, 960, 540);
        let mut a = json!({"x": 10, "y": 0, "coords": "screenshot", "screenshot_id": "s1", "control_id": "c"});
        let aimed = s.to_screen(&mut a).unwrap().unwrap();
        assert_eq!(a, json!({"x": -1920 + 21, "y": 101, "control_id": "c", "display_check": display_generation()}));
        assert_eq!((&aimed["x"], &aimed["screenshot_id"]), (&json!(10), &json!("s1")));
        let mut d = json!({"from_x": 0, "from_y": 0, "to_x": 959, "to_y": 539, "coords": "screenshot", "screenshot_id": "s1"});
        s.to_screen(&mut d).unwrap();
        assert_eq!((&d["to_x"], &d["to_y"]), (&json!(-1920 + 1919), &json!(100 + 1079)));
        let one = with_shot((0, 0), 1.0, 100, 100);
        let mut a = json!({"x": 7, "y": 99, "coords": "screenshot", "screenshot_id": "s1"});
        one.to_screen(&mut a).unwrap();
        assert_eq!((&a["x"], &a["y"]), (&json!(7), &json!(99)));
    }

    #[test]
    fn rounded_height_has_its_own_scale() {
        // 3840x2160 at width 100: height 56 (not 56.25), so the last row centres near y 2140
        let s = Shots::default();
        s.0.lock().unwrap().push_back(Shot { id: "s1".into(), origin: (0, 0), scale: (100.0 / 3840.0, 56.0 / 2160.0), w: 100, h: 56, monitors: win::monitors() });
        let mut a = json!({"x": 99, "y": 55, "coords": "screenshot", "screenshot_id": "s1"});
        s.to_screen(&mut a).unwrap();
        assert_eq!((&a["x"], &a["y"]), (&json!(3820), &json!(2140)));
    }

    #[test]
    fn screenshot_space_errors() {
        let s = with_shot((0, 0), 1.0, 100, 100);
        let code = |mut a: Value| s.to_screen(&mut a).err().map(|Fail(e)| e["error"].clone());
        assert_eq!(code(json!({"x": 1, "y": 1})), None, "screen coords pass through");
        assert_eq!(code(json!({"x": 1, "y": 1, "coords": "screenshot"})), Some(json!("bad_args")));
        assert_eq!(code(json!({"x": 1, "y": 1, "coords": "screenshot", "screenshot_id": "nope"})), Some(json!("unknown_screenshot")));
        assert_eq!(code(json!({"x": 100, "y": 1, "coords": "screenshot", "screenshot_id": "s1"})), Some(json!("bad_args")));
        s.0.lock().unwrap()[0].monitors.clear();
        assert_eq!(code(json!({"x": 1, "y": 1, "coords": "screenshot", "screenshot_id": "s1"})), Some(json!("stale_screenshot")));
    }

    #[test]
    fn capture_a_scaled_screenshot() {
        let s = Shots::default();
        let a = ScreenshotArgs { monitor: None, region: None, max_width: Some(400), format: Some(Format::Png), quality: None };
        let (v, b64, mime) = s.take(a).unwrap_or_else(|Fail(e)| panic!("{e}"));
        assert_eq!((v["width"].as_i64(), mime), (Some(400), "image/png"));
        let png = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        assert_eq!(&png[1..4], b"PNG");
        let id = v["screenshot_id"].as_str().unwrap();
        let mut a = json!({"x": 0, "y": 0, "coords": "screenshot", "screenshot_id": id});
        assert!(s.to_screen(&mut a).unwrap().is_some());
    }
}
