//! `espmouse mcp`: MCP server over stdio (SPEC 8), first slice.
//!
//! Tools: esp_status, esp_control, esp_move, esp_click, esp_calibrate, esp_release_all.
//! One process owns the COM port (no leader election yet), coordinates are physical screen
//! pixels, positioning is absolute only (out of reach -> out_of_bounds).
// ponytail: no request_id cache, MCP cancellation, guards (secure desktop, focus, user input)
// or persisted calibration yet - they come with the rest of M3.

use crate::device::{find_port, Device, Error as DevError};
use crate::screen::{self, Axis, GRID};
use crate::win::{self, Rect};
use espmouse_proto::cmd::{Command, Event, Reply, Status, StatusInfo};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::{tool, tool_router, ServiceExt};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};
use std::hash::BuildHasher;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const WD_MS: u16 = 1500;
const LEASE_IDLE: Duration = Duration::from_secs(300);
const RECEIPT_HINT: &str = "The receipt does not confirm the effect on screen; verify it before the next step.";

// ---- errors (SPEC 10) -------------------------------------------------------------------

struct Fail(Value);

fn fail(code: &str, message: impl Into<String>, retryable: bool) -> Fail {
    Fail(json!({"error": code, "message": message.into(), "retryable": retryable}))
}

impl Fail {
    fn with(mut self, k: &str, v: impl serde::Serialize) -> Self {
        self.0[k] = json!(v);
        self
    }
    fn hint(self, h: &str) -> Self {
        self.with("hint", h)
    }
}

fn uncertain(message: String) -> Fail {
    fail("device_timeout", message, false)
        .with("outcome", "uncertain")
        .hint("The action may have run fully, partly or not at all. Check the screen before retrying.")
}

fn dev_fail(e: DevError) -> Fail {
    match e {
        DevError::NotFound | DevError::Io(_) => fail("device_not_found", e.to_string(), true)
            .hint("Connect the espmouse board (or close the program holding its COM port)."),
        DevError::Incompatible(_) => fail("firmware_incompatible", e.to_string(), false).hint("Update the firmware."),
        DevError::Uncertain => uncertain(e.to_string()),
    }
}

fn abort_reason(code: Option<&u8>) -> &'static str {
    match code {
        Some(1) => "released",
        Some(2) => "user_stop",
        Some(3) => "watchdog",
        Some(4) => "max_hold",
        Some(5) => "usb",
        Some(6) => "new_session",
        _ => "unknown",
    }
}

/// Firmware status -> success or the SPEC 10 error.
fn fw(r: Reply) -> Result<Reply, Fail> {
    match r.status {
        Status::Ok => Ok(r),
        Status::Aborted => Err(fail("aborted", "the device aborted the action", false)
            .with("outcome", "aborted")
            .with("abort_reason", abort_reason(r.data.first()))),
        Status::Disarmed => Err(fail("disarmed", "the user pressed the stop button on the device", false)
            .hint("Do not retry. Ask the user; holding the BOOT button for 2 s re-arms the device.")),
        Status::UsbNotReady => Err(fail("usb_not_mounted", "the USB host has not mounted the device (or it is suspended)", true)),
        s => Err(fail("device_error", format!("firmware status {s:?}"), false)),
    }
}

// ---- state ------------------------------------------------------------------------------

struct Lease {
    control_id: String,
    task_id: String,
    since: Instant,
    last: Instant,
}

#[derive(Clone, Copy)]
struct Calib {
    x: Axis,
    y: Axis,
    reach: Rect,
    geometry: u64,
    mac: [u8; 6],
    residual: f64,
}

impl Calib {
    fn json(&self) -> Value {
        json!({"x": self.x, "y": self.y, "reachable_rect": self.reach, "residual_px": self.residual})
    }
}

#[derive(Default)]
struct State {
    lease: Option<Lease>,
    calib: Option<Calib>,
    events: Vec<String>,
}

pub struct Esp {
    port: Option<String>,
    dev: Mutex<Option<Arc<Device>>>,
    act: Mutex<()>, // one input action at a time; esp_release_all does not take it
    st: Mutex<State>,
}

fn token() -> String {
    let s = std::collections::hash_map::RandomState::new();
    format!("{:016x}{:016x}", s.hash_one(Instant::now()), s.hash_one(std::process::id()))
}

fn xy(p: (i32, i32)) -> Value {
    json!({"x": p.0, "y": p.1})
}

impl Esp {
    fn device(&self) -> Result<Arc<Device>, Fail> {
        let mut g = self.dev.lock().unwrap();
        if let Some(d) = g.as_ref() {
            return Ok(d.clone());
        }
        let name = match &self.port {
            Some(p) => p.clone(),
            None => find_port().map_err(dev_fail)?,
        };
        let mut d = Device::open(&name).map_err(dev_fail)?;
        d.hello(WD_MS).map_err(dev_fail)?;
        let d = Arc::new(d);
        *g = Some(d.clone());
        Ok(d)
    }

    fn call(&self, d: &Device, cmd: &Command) -> Result<Reply, Fail> {
        match d.call(cmd) {
            Ok(r) => fw(r),
            Err(DevError::Io(e)) => {
                *self.dev.lock().unwrap() = None; // reconnect on the next call
                Err(uncertain(format!("device link lost: {e}")))
            }
            Err(e) => Err(dev_fail(e)),
        }
    }

    fn abs(&self, d: &Device, x: u16, y: u16) -> Result<(), Fail> {
        self.call(d, &Command::MoveAbs { x, y }).map(|_| ())
    }

    fn note_events(&self, d: &Device) {
        let evs = d.events();
        let mut st = self.st.lock().unwrap();
        for e in evs {
            if !matches!(e, Event::KbdLeds { .. }) {
                st.events.push(format!("{e:?}"));
            }
        }
        let n = st.events.len();
        st.events.drain(..n.saturating_sub(10));
    }

    fn check_lease(&self, control_id: &str) -> Result<(), Fail> {
        let mut st = self.st.lock().unwrap();
        match &st.lease {
            Some(l) if l.last.elapsed() > LEASE_IDLE => {
                st.lease = None;
                Err(fail("control_lost", "the lease expired", true).hint("Call esp_control begin again and check the screen."))
            }
            Some(l) if l.control_id == control_id => Ok(()),
            Some(_) => Err(fail("control_token_invalid", "control_id does not match the lease", false)),
            None => Err(fail("control_required", "no control lease", true).hint("Call esp_control begin first.")),
        }
    }

    /// Lease check, action lock, device, then `f`; the lease idle timer restarts after it.
    fn action(&self, control_id: &str, f: impl FnOnce(&Device) -> Result<Value, Fail>) -> CallToolResult {
        let r = (|| {
            self.check_lease(control_id)?;
            let _one = self.act.lock().unwrap();
            let d = self.device()?;
            self.note_events(&d);
            let t0 = Instant::now();
            let mut v = f(&d);
            let info = json!({
                "boot_id": d.hello.as_ref().map(|h| format!("{:08x}", h.boot_id)),
                "session": d.session,
                "duration_ms": t0.elapsed().as_millis() as u64,
            });
            match &mut v {
                Ok(v) => v["device"] = info,
                Err(Fail(v)) => v["device"] = info,
            }
            v
        })();
        if let Some(l) = &mut self.st.lock().unwrap().lease {
            l.last = Instant::now();
        }
        match r {
            Ok(v) => CallToolResult::structured(v),
            Err(Fail(v)) => CallToolResult::structured_error(v),
        }
    }

    /// Calibration for the current device and monitor layout; measured when missing (SPEC 7.4).
    fn calib(&self, d: &Device, force: bool) -> Result<Calib, Fail> {
        let geometry = win::geometry_hash(&win::monitors());
        let mac = d.hello.as_ref().map(|h| h.mac).unwrap_or_default();
        if let Some(c) = self.st.lock().unwrap().calib {
            if !force && c.geometry == geometry && c.mac == mac {
                return Ok(c);
            }
        }
        let before = win::cursor();
        let (mut xs, mut ys, mut pts) = (vec![], vec![], vec![]);
        for &hy in &GRID {
            for &hx in &GRID {
                self.abs(d, hx, hy)?;
                let (px, py) = win::settled_cursor();
                xs.push((hx as f64, px as f64));
                ys.push((hy as f64, py as f64));
                pts.push([hx as i32, hy as i32, px, py]);
            }
        }
        let bad = |why: String| {
            fail("calibration_failed", why, true)
                .with("points_hid_px", &pts)
                .hint("Something confines or moves the cursor (ClipCursor, remote session, the user). Check the screen.")
        };
        let Some(((x, rx), (y, ry))) = screen::fit(&xs).zip(screen::fit(&ys)) else {
            return Err(bad("the cursor did not follow the absolute reports".into()));
        };
        let residual = rx.max(ry);
        if residual > 1.0 {
            return Err(bad(format!("grid residual {residual:.2} px > 1 px")));
        }
        // edges of the HID range (SPEC 7.4 step 2): what the reports reach, measured
        let mid = GRID[1];
        let edge = |hx, hy| -> Result<(i32, i32), Fail> {
            self.abs(d, hx, hy)?;
            Ok(win::settled_cursor())
        };
        let (x0, x1) = (edge(0, mid)?.0, edge(screen::HID_MAX, mid)?.0);
        let (y0, y1) = (edge(mid, 0)?.1, edge(mid, screen::HID_MAX)?.1);
        let reach = screen::reachable(x0, x1, y0, y1, win::virtual_screen());
        let c = Calib { x, y, reach, geometry, mac, residual };
        self.st.lock().unwrap().calib = Some(c);
        if c.reach.contains(before.0, before.1) {
            self.goto(d, &c, before.0, before.1)?; // cursor back where it was
        }
        Ok(c)
    }

    /// Absolute move with up to 2 corrections; returns the settled cursor (SPEC 7.4).
    fn goto(&self, d: &Device, c: &Calib, x: i32, y: i32) -> Result<(i32, i32), Fail> {
        if !c.reach.contains(x, y) {
            return Err(fail("out_of_bounds", format!("({x}, {y}) is outside the reachable area"), false)
                .with("reachable_rect", c.reach));
        }
        let (mut ax, mut ay) = (screen::Aim::new(c.x.inv(x)), screen::Aim::new(c.y.inv(y)));
        let mut p = (0, 0);
        for i in 0..3 {
            self.abs(d, ax.h, ay.h)?;
            p = win::settled_cursor();
            let (ex, ey) = (x - p.0, y - p.1);
            if (ex, ey) == (0, 0) || i == 2 {
                break;
            }
            ax.next(ex, c.x.a);
            ay.next(ey, c.y.a);
        }
        Ok(p)
    }

    /// Move to (x, y) and build the positional part of the receipt; residual > tolerance fails.
    fn move_to(&self, d: &Device, action: &str, x: i32, y: i32, tol: i32) -> Result<Value, Fail> {
        let before = win::cursor();
        let c = self.calib(d, false)?;
        let after = self.goto(d, &c, x, y)?;
        let (dx, dy) = (after.0 - x, after.1 - y);
        let v = json!({
            "outcome": "completed",
            "action": action,
            "target": {"x": x, "y": y, "coords": "screen"},
            "cursor_before": xy(before),
            "cursor_after": xy(after),
            "residual": {"dx": dx, "dy": dy},
            "positioning": "absolute",
            "reachable_rect": c.reach,
            "effect_confirmed": false,
            "hint": RECEIPT_HINT,
        });
        if dx.abs() > tol || dy.abs() > tol {
            if !c.reach.contains(after.0, after.1) || dx.abs() > 4 || dy.abs() > 4 {
                self.st.lock().unwrap().calib = None; // suspicious: measure again next time
            }
            return Err(fail("position_mismatch", "the cursor did not reach the target", true)
                .with("cursor_after", xy(after))
                .with("residual", json!({"dx": dx, "dy": dy})));
        }
        Ok(v)
    }

    pub fn new(port: Option<String>) -> Self {
        Esp { port, dev: Mutex::new(None), act: Mutex::new(()), st: Mutex::default() }
    }
}

// ---- tool arguments -----------------------------------------------------------------------

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Operation {
    Begin,
    End,
    Status,
}

#[derive(Deserialize, JsonSchema)]
struct ControlArgs {
    /// begin: take the input lease; end: give it back; status: who holds it.
    operation: Operation,
    /// begin: short description of your task, shown to other agents.
    task_id: Option<String>,
    /// end: the control_id returned by begin.
    control_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
struct MoveArgs {
    /// Target X in physical screen pixels (virtual desktop, may be negative).
    x: i32,
    /// Target Y in physical screen pixels.
    y: i32,
    /// Allowed distance from the target in px per axis (default 1).
    tolerance_px: Option<i32>,
    /// From esp_control begin.
    control_id: String,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Win,
}

#[derive(Deserialize, JsonSchema)]
struct ClickArgs {
    /// Optional target X (physical screen px); give both x and y or neither (click in place).
    x: Option<i32>,
    /// Optional target Y.
    y: Option<i32>,
    /// Default left.
    button: Option<Button>,
    /// 1..3 (double click = 2). Default 1.
    count: Option<u8>,
    /// Keys held during the click, e.g. ["ctrl"]; released in the same call.
    modifiers: Option<Vec<Modifier>>,
    /// Allowed distance from the target in px per axis (default 1); farther = no click.
    tolerance_px: Option<i32>,
    /// From esp_control begin.
    control_id: String,
}

#[derive(Deserialize, JsonSchema)]
struct CalibrateArgs {
    /// From esp_control begin (calibration moves the cursor).
    control_id: String,
}

// ---- tools --------------------------------------------------------------------------------

#[tool_router(server_handler)]
impl Esp {
    #[tool(description = "State of the espmouse hardware mouse/keyboard: device (firmware, armed = stop button not pressed, USB), \
        calibration, control lease, monitors and cursor position (physical screen pixels), recent safety events. No lease needed.")]
    async fn esp_status(&self) -> CallToolResult {
        let device = match self.device() {
            Ok(d) => {
                self.note_events(&d);
                let st = self.call(&d, &Command::GetStatus).ok().and_then(|r| StatusInfo::decode(&r.data));
                let h = d.hello.clone().unwrap_or_default();
                json!({
                    "firmware": format!("{}.{}.{}", h.fw[0], h.fw[1], h.fw[2]),
                    "proto": h.proto,
                    "mac": h.mac.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(":"),
                    "boot_id": format!("{:08x}", h.boot_id),
                    "session": d.session,
                    "reset_reason": h.reset_reason,
                    "armed": st.as_ref().map(|s| s.armed),
                    "usb_ready": st.as_ref().map(|s| s.usb != 0),
                    "buttons_held": st.as_ref().map(|s| s.buttons),
                    "mods_held": st.as_ref().map(|s| s.mods),
                    "caps_lock": st.as_ref().map(|s| s.kbd_leds & 2 != 0),
                })
            }
            Err(Fail(e)) => e,
        };
        let st = self.st.lock().unwrap();
        let lease = st.lease.as_ref().filter(|l| l.last.elapsed() <= LEASE_IDLE).map(|l| {
            json!({"task_id": l.task_id, "since_s": l.since.elapsed().as_secs(), "idle_s": l.last.elapsed().as_secs()})
        });
        CallToolResult::structured(json!({
            "device": device,
            "calibration": st.calib.map(|c| c.json()),
            "lease": lease,
            "monitors": win::monitors(),
            "virtual_screen": win::virtual_screen(),
            "cursor": xy(win::cursor()),
            "recent_events": st.events,
        }))
    }

    #[tool(description = "Input lease. Every input tool needs the control_id from `begin`. control_busy means another \
        task holds it: do not retry in a loop. The lease expires after 300 s without actions.")]
    async fn esp_control(&self, Parameters(a): Parameters<ControlArgs>) -> CallToolResult {
        let mut st = self.st.lock().unwrap();
        if st.lease.as_ref().is_some_and(|l| l.last.elapsed() > LEASE_IDLE) {
            st.lease = None;
        }
        let r = match a.operation {
            Operation::Begin => match (&st.lease, a.task_id) {
                (_, None) => Err(fail("bad_args", "begin needs task_id", false)),
                (Some(l), _) => Err(fail("control_busy", "another task holds the control lease", false)
                    .with("owner", json!({"task_id": l.task_id, "since_s": l.since.elapsed().as_secs(), "idle_s": l.last.elapsed().as_secs()}))
                    .hint("Do not retry in a loop; ask the user or wait.")),
                (None, Some(task_id)) => {
                    let control_id = token();
                    let now = Instant::now();
                    st.lease = Some(Lease { control_id: control_id.clone(), task_id: task_id.clone(), since: now, last: now });
                    Ok(json!({"control_id": control_id, "task_id": task_id, "lease_idle_s": LEASE_IDLE.as_secs()}))
                }
            },
            Operation::End => match &st.lease {
                Some(l) if Some(&l.control_id) == a.control_id.as_ref() => {
                    st.lease = None;
                    Ok(json!({"released": true}))
                }
                Some(_) => Err(fail("control_token_invalid", "control_id does not match the lease", false)),
                None => Ok(json!({"released": false})),
            },
            Operation::Status => Ok(json!({"lease": st.lease.as_ref().map(|l| {
                json!({"task_id": l.task_id, "since_s": l.since.elapsed().as_secs(), "idle_s": l.last.elapsed().as_secs()})
            })})),
        };
        match r {
            Ok(v) => CallToolResult::structured(v),
            Err(Fail(v)) => CallToolResult::structured_error(v),
        }
    }

    #[tool(description = "Move the mouse cursor to (x, y) in physical screen pixels through the hardware mouse, then read \
        the real cursor position. Fails with position_mismatch when it lands farther than tolerance_px.")]
    async fn esp_move(&self, Parameters(a): Parameters<MoveArgs>) -> CallToolResult {
        tokio::task::block_in_place(|| {
            self.action(&a.control_id, |d| self.move_to(d, "move", a.x, a.y, a.tolerance_px.unwrap_or(1)))
        })
    }

    #[tool(description = "Click through the hardware mouse. With x and y it first moves there and verifies the cursor; \
        when the cursor misses by more than tolerance_px it does NOT click (position_mismatch). Coordinates are physical \
        screen pixels. The receipt does not confirm what the click did: check the screen.")]
    async fn esp_click(&self, Parameters(a): Parameters<ClickArgs>) -> CallToolResult {
        tokio::task::block_in_place(|| {
            self.action(&a.control_id, |d| {
                let count = a.count.unwrap_or(1);
                if !(1..=3).contains(&count) {
                    return Err(fail("bad_args", "count must be 1..3", false));
                }
                let button = match a.button.unwrap_or(Button::Left) {
                    Button::Left => 1,
                    Button::Right => 2,
                    Button::Middle => 3,
                };
                let mods = a.modifiers.iter().flatten().fold(0u8, |m, k| {
                    m | match k {
                        Modifier::Ctrl => 0x01,
                        Modifier::Shift => 0x02,
                        Modifier::Alt => 0x04,
                        Modifier::Win => 0x08,
                    }
                });
                let mut v = match (a.x, a.y) {
                    (Some(x), Some(y)) => self.move_to(d, "click", x, y, a.tolerance_px.unwrap_or(1))?,
                    (None, None) => {
                        let p = xy(win::cursor());
                        json!({"outcome": "completed", "action": "click", "cursor_before": p, "cursor_after": p,
                               "effect_confirmed": false, "hint": RECEIPT_HINT})
                    }
                    _ => return Err(fail("bad_args", "give both x and y or neither", false)),
                };
                if mods != 0 {
                    self.call(d, &Command::Keys { mods, keys: [0; 6] })?;
                }
                let r = self.call(d, &Command::Click { button, count, hold_ms: 30, gap_ms: 80 });
                if mods != 0 {
                    let _ = self.call(d, &Command::Keys { mods: 0, keys: [0; 6] });
                }
                r?;
                v["button"] = json!(button);
                v["count"] = json!(count);
                Ok(v)
            })
        })
    }

    #[tool(description = "Measure the mapping from the hardware mouse to screen pixels (moves the cursor over a 3x3 grid \
        and puts it back). Done automatically before the first positional action and after a display change.")]
    async fn esp_calibrate(&self, Parameters(a): Parameters<CalibrateArgs>) -> CallToolResult {
        tokio::task::block_in_place(|| self.action(&a.control_id, |d| self.calib(d, true).map(|c| c.json())))
    }

    #[tool(description = "Release every button and key on the device and abort the action in progress. Always allowed, \
        for anyone, no lease needed.")]
    async fn esp_release_all(&self) -> CallToolResult {
        tokio::task::block_in_place(|| {
            let r = self.device().and_then(|d| {
                let _ = self.call(&d, &Command::Abort);
                self.call(&d, &Command::ReleaseAll)
            });
            match r {
                Ok(_) => CallToolResult::structured(json!({"released": true})),
                Err(Fail(v)) => CallToolResult::structured_error(v),
            }
        })
    }
}

pub fn run(port: Option<String>) -> Result<bool, DevError> {
    win::set_dpi_aware();
    let io = |e: std::io::Error| DevError::Io(e.to_string());
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(io)?;
    rt.block_on(async {
        let svc = Esp::new(port).serve(rmcp::transport::stdio()).await.map_err(|e| DevError::Io(e.to_string()))?;
        svc.waiting().await.map_err(|e| DevError::Io(e.to_string()))?;
        Ok(true)
    })
}
