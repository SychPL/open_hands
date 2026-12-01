//! Calibration math (SPEC 7.4): per-axis linear fit px = a*hid + b from measured points,
//! and its inverse for MOVE_ABS targets.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Monitor {
    pub rect: Rect,
    pub dpi: u32,
}

pub const HID_MAX: u16 = 32767;
/// 10/50/90 % of the HID range: the 3x3 calibration grid.
pub const GRID: [u16; 3] = [3277, 16384, 29491];

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Axis {
    pub a: f64,
    pub b: f64,
}

impl Axis {
    pub fn map(&self, hid: f64) -> f64 {
        self.a * hid + self.b
    }
    pub fn inv(&self, px: i32) -> u16 {
        ((px as f64 - self.b) / self.a).round().clamp(0.0, HID_MAX as f64) as u16
    }
}

/// One axis of an absolute move (SPEC 7.4 step 1): after a miss of `err` px, step by err/a
/// counts until the target pixel is bracketed, then bisect. A plain err/a step can oscillate
/// around a pixel narrower than one rounded step.
pub struct Aim {
    pub h: u16,
    lo: Option<u16>,
    hi: Option<u16>,
}

impl Aim {
    pub fn new(h: u16) -> Self {
        Aim { h, lo: None, hi: None }
    }
    pub fn next(&mut self, err: i32, a: f64) -> u16 {
        match err.signum() {
            1 => self.lo = Some(self.lo.map_or(self.h, |l| l.max(self.h))),
            -1 => self.hi = Some(self.hi.map_or(self.h, |h| h.min(self.h))),
            _ => return self.h,
        }
        self.h = match (self.lo, self.hi) {
            (Some(l), Some(h)) => ((l as u32 + h as u32).div_ceil(2)) as u16,
            _ => (self.h as f64 + (err as f64 / a).round()).clamp(0.0, HID_MAX as f64) as u16,
        };
        self.h
    }
}

/// Least squares over (hid, px) points; returns the axis and the largest residual in px.
pub fn fit(pts: &[(f64, f64)]) -> Option<(Axis, f64)> {
    let n = pts.len() as f64;
    let (sx, sy) = pts.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
    let (mx, my) = (sx / n, sy / n);
    let sxx: f64 = pts.iter().map(|(x, _)| (x - mx) * (x - mx)).sum();
    let sxy: f64 = pts.iter().map(|(x, y)| (x - mx) * (y - my)).sum();
    if sxx == 0.0 || sxy <= 0.0 {
        return None; // the cursor did not follow the HID axis
    }
    let ax = Axis { a: sxy / sxx, b: my - sxy / sxx * mx };
    let res = pts.iter().map(|&(x, y)| (ax.map(x) - y).abs()).fold(0.0, f64::max);
    Some((ax, res))
}

/// Screen area the absolute reports reach: measured edge pixels clipped to the virtual desktop.
pub fn reachable(x0: i32, x1: i32, y0: i32, y1: i32, desk: Rect) -> Rect {
    let (x0, y0) = (x0.max(desk.x), y0.max(desk.y));
    let (x1, y1) = (x1.min(desk.x + desk.w - 1), y1.min(desk.y + desk.h - 1));
    Rect { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What Windows does for one monitor (measured, SPEC 16 S0): px = floor(hid * W / 32768).
    fn os(hid: u16, w: i32) -> i32 {
        (hid as i64 * w as i64 / 32768) as i32
    }

    #[test]
    fn inverse_plus_two_corrections_hits_every_pixel() {
        for w in [1920, 2560, 5120, 1440, 1080] {
            let pts: Vec<(f64, f64)> = GRID.iter().map(|&h| (h as f64, os(h, w) as f64)).collect();
            let (ax, res) = fit(&pts).unwrap();
            assert!(res < 1.0, "w={w} res={res}");
            for px in 0..w {
                let mut aim = Aim::new(ax.inv(px));
                for _ in 0..2 {
                    aim.next(px - os(aim.h, w), ax.a);
                }
                assert_eq!(os(aim.h, w), px, "w={w} px={px}");
            }
        }
    }

    #[test]
    fn fit_rejects_a_cursor_that_does_not_move() {
        assert!(fit(&[(3277.0, 10.0), (16384.0, 10.0), (29491.0, 10.0)]).is_none());
    }
}
