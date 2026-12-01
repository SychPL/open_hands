//! The dispatcher behind every esp_* tool (SPEC 7.3, 8): lease, guards, receipts and the
//! device actions. Each call names its connection (0 = the process's own stdio client) and
//! carries a `Ctl` through which guards and MCP cancellation abort it.
// ponytail: positioning is absolute only (out of reach -> out_of_bounds); the relative
// regulator of SPEC 7.4 comes when a monitor outside the abs range shows up.

use crate::device::{find_port, Device, Error as DevError};
use crate::screen::{self, Axis, GRID};
use crate::keymap;
use crate::win::{self, Guard, Monitor, Rect};
use open_hands_proto::cmd::{Command, Event, Reply, Status, StatusInfo, CAPS_CONSUMER, CAPS_OTA, OTA_CHUNK_MAX, TYPE_MAX_PAIRS};
use schemars::JsonSchema;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn wd_ms() -> u16 {
    crate::config::get().watchdog_ms
}
fn lease_idle() -> Duration {
    Duration::from_secs(crate::config::get().lease_idle_s)
}
fn tolerance(t: Option<i32>) -> i32 {
    t.unwrap_or(crate::config::get().tolerance_px)
}
const RECEIPT_TTL: Duration = Duration::from_secs(300);
/// How long a key or button the user holds may delay an action (SPEC 7.3 user_input_active).
const USER_INPUT_WAIT: Duration = Duration::from_millis(500);
const RECEIPT_HINT: &str = "The receipt does not confirm the effect on screen; verify it before the next step.";

pub type Conn = u64;
type Hid = (u16, u16);

/// Result of `goto`: settled cursor, HID position last sent, miss of the first report in px.
struct Shot {
    p: (i32, i32),
    hid: Hid,
    first_miss: i32,
}

// ---- errors (SPEC 10) -------------------------------------------------------------------

#[derive(Debug)]
pub struct Fail(pub Value);

pub fn fail(code: &str, message: impl Into<String>, retryable: bool) -> Fail {
    Fail(json!({"error": code, "message": message.into(), "retryable": retryable}))
}

impl Fail {
    pub fn with(mut self, k: &str, v: impl serde::Serialize) -> Self {
        self.0[k] = json!(v);
        self
    }
    pub fn hint(self, h: &str) -> Self {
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
            .hint("Connect the open_hands board (or close the program holding its COM port)."),
        DevError::Incompatible(_) => fail("firmware_incompatible", e.to_string(), false).hint("Update the firmware."),
        DevError::Uncertain => uncertain(e.to_string()),
    }
}

/// An action stopped by a guard, MCP cancellation or esp_release_all (`why` = abort_reason).
fn aborted(why: &str) -> Fail {
    let (code, hint) = match why {
        "user_interrupt" => ("user_interrupt", "The user took over the mouse or keyboard. Ask before resuming."),
        "secure_desktop" => ("secure_desktop", "A lock screen or UAC prompt is up. Ask the user."),
        "elevated_foreground" => ("elevated_foreground", "An administrator window is in the foreground. Ask the user."),
        "focus_changed" => ("focus_changed", "The foreground window changed. Check the screen."),
        "layout_changed" => ("layout_changed", "The keyboard layout changed during the sequence. Check the screen."),
        _ => ("aborted", "Check the screen before the next step."),
    };
    fail(code, format!("the action was aborted: {why}"), false).with("outcome", "aborted").with("abort_reason", why).hint(hint)
}

fn device_abort_reason(code: Option<&u8>) -> &'static str {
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
        Status::Aborted => Err(aborted(device_abort_reason(r.data.first()))),
        Status::Disarmed => Err(fail("disarmed", "the user pressed the stop button on the device", false)
            .hint("Do not retry. Ask the user; holding the BOOT button for 2 s re-arms the device.")),
        Status::UsbNotReady => Err(fail("usb_not_mounted", "the USB host has not mounted the device (or it is suspended)", true)),
        Status::OtaFailed => {
            let code = r.data.first().copied().unwrap_or(0);
            let why = match code {
                1 => "the board cannot start writing (an earlier update may still wait for its commit: reset the board)",
                2 => "writing to flash failed",
                3 => "the image arrived incomplete or with another digest",
                4 => "the board rejected the image",
                6 => "the running firmware is not a new image waiting for its commit",
                7 => "the board runs another image than the one sent",
                8 => "the new firmware takes no input until its update is committed: press RESET on the board (it returns to the previous firmware), then run `oh update-firmware` again",
                _ => "unknown error",
            };
            Err(fail("ota_failed", format!("firmware update: {why}"), false).with("code", code))
        }
        s => Err(fail("device_error", format!("firmware status {s:?}"), false)),
    }
}

pub const MOD_NAMES: [&str; 8] = ["lctrl", "lshift", "lalt", "lwin", "rctrl", "rshift", "ralt", "rwin"];
pub const BUTTON_NAMES: [&str; 5] = ["left", "right", "middle", "back", "forward"];

pub fn names(mask: u8, table: &[&'static str]) -> Vec<&'static str> {
    table.iter().enumerate().filter(|(i, _)| mask & (1 << i) != 0).map(|(_, n)| *n).collect()
}

// ---- state ------------------------------------------------------------------------------

/// Abort switch of one tool call: the first reason set wins.
#[derive(Default)]
pub struct Ctl {
    why: Mutex<Option<&'static str>>,
    /// The ABORT sent for this call; the action joins it before the next one may start.
    abort: Mutex<Option<std::thread::JoinHandle<()>>>,
    /// Foreground window this call types into (esp_type): another one in front aborts it.
    fg: AtomicUsize,
    /// Monitor layout the screenshot coordinates of this call were translated for.
    display: Mutex<Option<String>>,
}

impl Ctl {
    pub fn new() -> Arc<Ctl> {
        Arc::default()
    }
    fn set(&self, why: &'static str) -> bool {
        let mut g = self.why.lock().unwrap();
        g.is_none() && g.replace(why).is_none()
    }
    fn get(&self) -> Option<&'static str> {
        *self.why.lock().unwrap()
    }
}

struct Lease {
    conn: Conn,
    control_id: String,
    task_id: String,
    since: Instant,
    last: Instant,
}

impl Lease {
    fn json(&self) -> Value {
        json!({"task_id": self.task_id, "client": self.conn, "since_s": self.since.elapsed().as_secs(), "idle_s": self.last.elapsed().as_secs()})
    }
}

/// Per (device, monitor layout); saved to calibration.json and checked by the first
/// positional action of each device session (`verified`).
#[derive(Clone, Serialize, Deserialize)]
struct Calib {
    x: Axis,
    y: Axis,
    reach: Rect,
    monitors: Vec<Monitor>,
    mac: [u8; 6],
    residual: f64,
    #[serde(skip)]
    verified: bool,
}

/// `%LOCALAPPDATA%\open_hands` (SPEC 7.3): calibration, leader lock and leader.json.
pub fn data_dir() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("open_hands")
}

fn load_calibs() -> Vec<Calib> {
    std::fs::read(data_dir().join("calibration.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Write `bytes` to `name` in the data dir atomically (temp file + rename).
pub fn save_atomic(name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let dir = data_dir();
    std::fs::create_dir_all(&dir)?;
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, dir.join(name))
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
    generation: u64,
    /// Buttons the lease owner holds between calls (esp_button down).
    held: u8,
    /// One-shot error for the owner's next call: its held input was released (SPEC 7.3).
    note: Option<Fail>,
    /// Calibrations from calibration.json, newest first.
    saved: Vec<Calib>,
    /// (connection, request_id) -> receipt of an action that ran, kept RECEIPT_TTL (SPEC 8).
    receipts: HashMap<(Conn, String), (Instant, Result<Value, Value>)>,
    /// A firmware update in progress (SPEC 16 M12): input tools get firmware_updating.
    update: Option<Update>,
}

#[derive(Clone)]
struct Update {
    conn: Conn,
    digest: [u8; 32],
    version: String,
    boot_id: u32,
    /// OTA_END succeeded: the board waits for the gesture
    sent: bool,
}

/// Version and digest of an ESP-IDF app image (SPEC 16 M12): byte 0 is 0xE9, the version is in
/// esp_app_desc_t at 0x30, and the last 32 bytes are the SHA-256 of everything before them.
pub fn image_info(img: &[u8]) -> Result<(String, [u8; 32]), String> {
    if img.len() < 0x100 || img[0] != 0xE9 {
        return Err("not an ESP32 app image (open_hands.bin)".into());
    }
    let version: String = img[0x30..0x50].iter().take_while(|&&b| b != 0).map(|&b| b as char).collect();
    let (body, tail) = img.split_at(img.len() - 32);
    let digest: [u8; 32] = tail.try_into().unwrap();
    match crate::audit::sha256(body) {
        Some(h) if h == digest => Ok((version, digest)),
        Some(_) => Err("the image is damaged: its SHA-256 does not match the digest at its end".into()),
        None => Err("cannot compute SHA-256".into()),
    }
}

#[derive(Deserialize)]
pub struct UpdateArgs {
    path: String,
}

fn held_released(held: u8, reason: &str) -> Fail {
    fail("held_input_released", format!("held buttons were released: {reason}"), true)
        .with("released", names(held, &BUTTON_NAMES))
        .with("reason", reason)
        .hint("Check the screen and start the sequence again.")
}

pub struct Esp {
    port: Option<String>,
    dev: Mutex<Option<Arc<Device>>>,
    act: Mutex<()>, // one input action at a time; esp_release_all does not take it
    running: Mutex<Option<Arc<Ctl>>>,
    st: Mutex<State>,
}

pub fn token() -> String {
    let s = std::collections::hash_map::RandomState::new();
    format!("{:016x}{:016x}", s.hash_one(Instant::now()), s.hash_one(std::process::id()))
}

fn xy(p: (i32, i32)) -> Value {
    json!({"x": p.0, "y": p.1})
}

impl Esp {
    pub fn new(port: Option<String>) -> Self {
        Esp {
            port,
            dev: Mutex::default(),
            act: Mutex::default(),
            running: Mutex::default(),
            st: Mutex::new(State { saved: load_calibs(), ..State::default() }),
        }
    }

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
        d.hello(wd_ms()).map_err(dev_fail)?;
        let d = Arc::new(d);
        *g = Some(d.clone());
        drop(g); // lock order: `dev` is never held while taking another lock
        let mut st = self.st.lock().unwrap();
        st.generation += 1;
        if let Some(c) = &mut st.calib {
            c.verified = false; // SPEC 6.5: checked again by the first positional action
        }
        drop(st);
        self.held_lost("reconnect"); // the new session started with everything released
        Ok(d)
    }

    /// Abort reason of the running action, if a guard or a cancellation stopped it.
    fn why(&self) -> Option<&'static str> {
        self.running.lock().unwrap().as_ref().and_then(|c| c.get())
    }

    fn call(&self, d: &Device, cmd: &Command) -> Result<Reply, Fail> {
        if cmd.is_action() {
            if let Some(why) = self.why() {
                return Err(aborted(why)); // a guard or a cancel stopped this call: no further steps
            }
        }
        match d.call(cmd) {
            // reason 1 = our ABORT: report why we sent it; TYPE also says how many pairs ran
            Ok(r) if r.status == Status::Aborted => {
                let done = r.data.get(1).copied().filter(|_| matches!(cmd, Command::Type { .. }));
                let e = if r.data.first() == Some(&1) { aborted(self.why().unwrap_or("released")) } else { fw(r).err().unwrap() };
                Err(match done {
                    Some(n) => e.with("done", n),
                    None => e,
                })
            }
            Ok(r) => fw(r),
            Err(DevError::Io(e)) => {
                *self.dev.lock().unwrap() = None; // reconnect on the next call
                Err(uncertain(format!("device link lost: {e}")))
            }
            Err(DevError::Uncertain) => {
                let _ = d.call(&Command::ReleaseAll); // SPEC 6.5: give up, release, report uncertain
                self.held_lost("device_timeout");
                Err(dev_fail(DevError::Uncertain))
            }
            Err(e) => Err(dev_fail(e)),
        }
    }

    /// Input the owner held was released outside its control: tell it on its next call.
    fn held_lost(&self, reason: &str) {
        let mut st = self.st.lock().unwrap();
        if st.held != 0 {
            st.note = Some(held_released(st.held, reason));
            st.held = 0;
        }
    }

    fn abs(&self, d: &Device, x: u16, y: u16) -> Result<(), Fail> {
        self.call(d, &Command::MoveAbs { x, y }).map(|_| ())
    }

    fn status_info(&self, d: &Device) -> Result<StatusInfo, Fail> {
        let r = self.call(d, &Command::GetStatus)?;
        StatusInfo::decode(&r.data).ok_or_else(|| fail("device_error", "bad STATUS reply", false))
    }

    fn note_events(&self, d: &Device) {
        let evs = d.events();
        for e in evs {
            let reason = match e {
                Event::KbdLeds { .. } => continue,
                Event::Watchdog { .. } => Some("watchdog"),
                Event::MaxHold { .. } => Some("max_hold"),
                Event::Kill { armed: false } => Some("user_stop"),
                Event::Usb { mounted, suspended } if !mounted || suspended => Some("usb"),
                _ => None,
            };
            if let Some(r) = reason {
                self.held_lost(r);
            }
            let mut st = self.st.lock().unwrap();
            st.events.push(format!("{e:?}"));
            let n = st.events.len();
            st.events.drain(..n.saturating_sub(10));
        }
    }

    /// Stop the running action (target None) or the call `target` (MCP cancellation; when it
    /// is still waiting for its turn it stops as soon as it starts). Sends ABORT to the device
    /// only for the action that is running, and only once.
    pub fn interrupt(&self, target: Option<&Arc<Ctl>>, why: &'static str) {
        let run = self.running.lock().unwrap();
        let hit = match (target, run.as_ref()) {
            (Some(t), Some(c)) => Arc::ptr_eq(t, c),
            (None, c) => c.is_some(),
            _ => false,
        };
        // set under the `running` lock: either the action sees the reason when it ends, or
        // it has already ended and gets no ABORT
        let first = target.or(run.as_ref()).is_some_and(|c| c.set(why));
        if hit && first {
            let d = self.dev.lock().unwrap().clone();
            if let (Some(c), Some(d)) = (run.as_ref(), d) {
                // recorded under the lock too: the action's end joins it, so this ABORT
                // cannot land in the next action
                *c.abort.lock().unwrap() = Some(std::thread::spawn(move || {
                    let _ = d.call(&Command::Abort);
                }));
            }
        }
    }

    /// Guard events from the hook thread (SPEC 7.3); must return quickly. During an action:
    /// abort it. Between calls, while the owner holds a button: release it and tell the owner.
    pub fn on_guard(&self, g: Guard) {
        let run = self.running.lock().unwrap();
        if let Some(c) = run.clone() {
            drop(run);
            let why = match g {
                Guard::Foreground if win::foreground_elevated() && !crate::config::get().allow_elevated_foreground => {
                    "elevated_foreground"
                }
                Guard::Foreground => match c.fg.load(Ordering::SeqCst) {
                    0 => return,
                    fg if fg == win::foreground() => return,
                    _ => "focus_changed",
                },
                Guard::DesktopSwitch if crate::config::get().allow_secure_desktop => return,
                Guard::DesktopSwitch => "secure_desktop",
                Guard::UserInput => "user_interrupt",
            };
            self.interrupt(Some(&c), why); // this action only, even if the next one started meanwhile
            return;
        }
        let note: fn(u8) -> Fail = match g {
            Guard::Foreground => return,
            Guard::DesktopSwitch => |h| held_released(h, "secure_desktop"),
            Guard::UserInput => |h| aborted("user_interrupt").with("released", names(h, &BUTTON_NAMES)),
        };
        // the note is set under the `running` lock and an action sets `running` before it
        // looks at the note: the next action is either aborted above or gets the note
        let mut st = self.st.lock().unwrap();
        if st.held == 0 {
            return;
        }
        st.note = Some(note(st.held));
        st.held = 0;
        drop(st);
        // released while `running` is still locked: no action starts before the release, so
        // it cannot undo a press made after the owner got the note (a rare, short wait here)
        if let Some(d) = self.dev.lock().unwrap().clone() {
            let _ = d.call(&Command::ReleaseAll);
        }
        drop(run);
    }

    /// Checks before every input action (SPEC 7.3): input desktop, foreground integrity
    /// level, keys or buttons held in the OS by another device. Returns the firmware STATUS.
    fn guards(&self, d: &Device) -> Result<StatusInfo, Fail> {
        let cfg = crate::config::get();
        match win::input_desktop() {
            Some(n) if n.eq_ignore_ascii_case("Default") => {}
            _ if cfg.allow_secure_desktop => {}
            n => {
                return Err(fail("secure_desktop", format!("input desktop: {}", n.as_deref().unwrap_or("not accessible")), false)
                    .hint("A lock screen or UAC prompt is up. Ask the user."))
            }
        }
        if win::foreground_elevated() && !cfg.allow_elevated_foreground {
            return Err(fail("elevated_foreground", "the foreground window runs at a higher integrity level", false)
                .hint("An administrator window is in the foreground; its input is hidden from the guards. Ask the user."));
        }
        let st = self.status_info(d)?;
        let end = Instant::now() + USER_INPUT_WAIT;
        loop {
            let (m, b) = win::os_held();
            let (m, b) = (m & !st.mods, b & !st.buttons);
            if m == 0 && b == 0 {
                return Ok(st);
            }
            if Instant::now() >= end {
                return Err(fail("user_input_active", "a key or mouse button is held on another device", true)
                    .with("keys", names(m, &MOD_NAMES))
                    .with("buttons", names(b, &BUTTON_NAMES))
                    .hint("The user holds a key or button. Wait and retry, or ask."));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn check_lease(&self, conn: Conn, control_id: &str) -> Result<(), Fail> {
        let mut st = self.st.lock().unwrap();
        if st.lease.as_ref().is_some_and(|l| l.last.elapsed() > lease_idle()) {
            st.lease = None;
        }
        match &mut st.lease {
            Some(l) if l.control_id == control_id && l.conn == conn => {
                l.last = Instant::now(); // never expires during an action
                Ok(())
            }
            Some(l) => Err(fail("control_busy", "another task holds the control lease", false)
                .with("owner", l.json())
                .hint("Do not retry in a loop; ask the user or wait.")),
            None if control_id.is_empty() => Err(fail("control_required", "no control lease", true).hint("Call esp_control begin first.")),
            None => Err(fail("control_lost", "the lease is gone (expired or the leader changed)", true)
                .hint("Call esp_control begin again and check the screen.")),
        }
    }

    /// Lease, one action at a time, guards, then `f`; the receipt gets the device part.
    /// A repeated request_id gets the stored receipt instead of running again (SPEC 8).
    fn replay(&self, conn: Conn, who: &Who) -> Option<Result<Value, Fail>> {
        let rid = who.request_id.as_ref()?;
        let mut st = self.st.lock().unwrap();
        st.receipts.retain(|_, (t, _)| t.elapsed() < RECEIPT_TTL);
        st.receipts.get(&(conn, rid.clone())).map(|(_, r)| r.clone().map_err(Fail))
    }

    /// Lease, request_id, one action at a time, guards, then `f`; the receipt gets the
    /// device part. Receipts of actions that ran (completed, or with an outcome) are kept
    /// for their request_id.
    fn action(
        &self,
        conn: Conn,
        who: &Who,
        ctl: &Arc<Ctl>,
        f: impl FnOnce(&Device, &StatusInfo) -> Result<Value, Fail>,
    ) -> Result<Value, Fail> {
        if let Some(r) = self.replay(conn, who) {
            return r;
        }
        if self.st.lock().unwrap().update.is_some() {
            return Err(fail("firmware_updating", "the board's firmware is being updated", true)
                .hint("Wait about a minute and try again; the user confirms the update on the board."));
        }
        self.check_lease(conn, &who.control_id)?;
        let _one = self.act.lock().unwrap();
        if let Some(r) = self.replay(conn, who) {
            return r; // the same request_id ran while this call waited for its turn
        }
        self.check_lease(conn, &who.control_id)?; // the lease may have ended while it waited
        let mut r = self.run(ctl, f);
        if let Some(rid) = &who.request_id {
            match &mut r {
                Ok(v) | Err(Fail(v)) => v["request_id"] = json!(rid),
            }
            let ran = match &r {
                Ok(_) => true,
                Err(Fail(v)) => v.get("outcome").is_some(),
            };
            if ran {
                let kept = r.as_ref().map(Value::clone).map_err(|Fail(v)| v.clone());
                self.st.lock().unwrap().receipts.insert((conn, rid.clone()), (Instant::now(), kept));
            }
        }
        r
    }

    fn run(&self, ctl: &Arc<Ctl>, f: impl FnOnce(&Device, &StatusInfo) -> Result<Value, Fail>) -> Result<Value, Fail> {
        if let Some(why) = ctl.get() {
            return Err(aborted(why)); // cancelled while waiting for its turn
        }
        let d = self.device()?;
        self.note_events(&d);
        let t0 = Instant::now();
        let fg_before = win::foreground_info();
        *self.running.lock().unwrap() = Some(ctl.clone()); // before the note: see on_guard
        let note = self.st.lock().unwrap().note.take();
        let mut r = match note {
            Some(n) => {
                let _ = d.call(&Command::ReleaseAll); // released before anything else may run
                Err(n) // once, and the action does not run
            }
            None => self.guards(&d).and_then(|st| f(&d, &st)),
        };
        let mut run = self.running.lock().unwrap();
        *run = None;
        let (why, abort) = (ctl.get(), ctl.abort.lock().unwrap().take());
        drop(run);
        if let Some(why) = why {
            if let Some(h) = abort {
                let _ = h.join(); // our ABORT is done before the next action can start
            }
            // a report sent between our last check and the ABORT would stay: neutral again
            let _ = d.call(&Command::ReleaseAll);
            if let Ok(v) = &r {
                // ABORT went out after the last report: report the abort, keep the progress
                let mut e = aborted(why);
                for k in ["steps_done", "steps_total"] {
                    if let Some(n) = v.get(k) {
                        e = e.with(k, n);
                    }
                }
                r = Err(e);
            }
        }
        if let Err(Fail(v)) = &mut r {
            let held = self.st.lock().unwrap().held;
            if v["outcome"] == "aborted" && held != 0 {
                // the abort released them; the error says so, and the next call once more
                v["held_released"] = json!(names(held, &BUTTON_NAMES));
                self.held_lost(v["abort_reason"].as_str().unwrap_or("aborted"));
            }
        }
        let info = json!({
            "boot_id": d.hello.as_ref().map(|h| format!("{:08x}", h.boot_id)),
            "session": d.session,
            "generation": self.st.lock().unwrap().generation,
            "duration_ms": t0.elapsed().as_millis() as u64,
        });
        let cfg = crate::config::get();
        match &mut r {
            Ok(v) | Err(Fail(v)) => {
                v["device"] = info;
                v["foreground_before"] = json!(fg_before);
                if cfg.allow_secure_desktop || cfg.allow_elevated_foreground {
                    v["guards_degraded"] = json!(true); // SPEC 7.3: a guard is switched off in config.toml
                }
            }
        }
        if let Some(l) = &mut self.st.lock().unwrap().lease {
            l.last = Instant::now();
        }
        r
    }

    /// Calibration for the current device and monitor layout; measured when missing (SPEC 7.4).
    fn calib(&self, d: &Device, force: bool) -> Result<Calib, Fail> {
        let monitors = win::monitors();
        let mac = d.hello.as_ref().map(|h| h.mac).unwrap_or_default();
        if !force {
            let mut st = self.st.lock().unwrap();
            let same = |c: &&Calib| c.monitors == monitors && c.mac == mac;
            if let Some(c) = st.calib.as_ref().filter(same) {
                return Ok(c.clone());
            }
            if let Some(c) = st.saved.iter().find(same).cloned() {
                st.calib = Some(c.clone()); // from the file: unverified until a move hits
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
        if win::monitors() != monitors {
            return Err(bad("the display layout changed during the calibration".into()));
        }
        let reach = screen::reachable(x0, x1, y0, y1, win::virtual_screen());
        let c = Calib { x, y, reach, monitors, mac, residual, verified: true };
        let mut st = self.st.lock().unwrap();
        st.calib = Some(c.clone());
        st.saved.retain(|s| s.mac != c.mac || s.monitors != c.monitors);
        st.saved.insert(0, c.clone());
        st.saved.truncate(8);
        if let Ok(b) = serde_json::to_vec_pretty(&st.saved) {
            let _ = save_atomic("calibration.json", &b); // a lost file only costs a recalibration
        }
        drop(st);
        if c.reach.contains(before.0, before.1) {
            self.goto(d, &c, before.0, before.1)?; // cursor back where it was
        }
        Ok(c)
    }

    /// Absolute move with up to 2 corrections (SPEC 7.4).
    fn goto(&self, d: &Device, c: &Calib, x: i32, y: i32) -> Result<Shot, Fail> {
        if !c.reach.contains(x, y) {
            return Err(fail("out_of_bounds", format!("({x}, {y}) is outside the reachable area"), false)
                .with("reachable_rect", c.reach));
        }
        let (mut ax, mut ay) = (screen::Aim::new(c.x.inv(x)), screen::Aim::new(c.y.inv(y)));
        let (mut p, mut first_miss) = ((0, 0), 0);
        for i in 0..3 {
            self.abs(d, ax.h, ay.h)?;
            p = win::settled_cursor();
            let (ex, ey) = (x - p.0, y - p.1);
            if i == 0 {
                first_miss = ex.abs().max(ey.abs());
            }
            if (ex, ey) == (0, 0) || i == 2 {
                break;
            }
            ax.next(ex, c.x.a);
            ay.next(ey, c.y.a);
        }
        Ok(Shot { p, hid: (ax.h, ay.h), first_miss })
    }

    /// Move to (x, y) and build the positional part of the receipt; residual > tolerance fails.
    fn move_to(&self, d: &Device, action: &str, x: i32, y: i32, tol: i32) -> Result<Value, Fail> {
        self.move_hid(d, action, x, y, tol).map(|(v, ..)| v)
    }

    /// `move_to` that also returns the calibration and the HID position that hit the target.
    fn move_hid(&self, d: &Device, action: &str, x: i32, y: i32, tol: i32) -> Result<(Value, Calib, Hid), Fail> {
        // screenshot coordinates: the calibration used must be for the monitor layout they
        // were translated for, also when the layout changes while this call waits or measures
        let ctl = self.running.lock().unwrap().clone();
        let same_layout = |c: &Calib| ctl.as_ref().map_or(Ok(()), |k| display_unchanged(k, &c.monitors));
        if let Some(k) = &ctl {
            display_unchanged(k, &win::monitors())?; // before anything moves (a calibration would)
        }
        let before = win::cursor();
        let mut c = self.calib(d, false)?;
        same_layout(&c)?;
        let mut shot = self.goto(d, &c, x, y)?;
        if !c.verified {
            // a saved or pre-reconnect mapping must hit on the first report; the corrections
            // would hide a stale one
            if shot.first_miss > 1 {
                c = self.calib(d, true)?;
                same_layout(&c)?;
                shot = self.goto(d, &c, x, y)?;
            } else if let Some(cur) = &mut self.st.lock().unwrap().calib {
                cur.verified = true;
            }
        }
        if let Some(k) = &ctl {
            display_unchanged(k, &win::monitors())?; // once more, right before the caller clicks
        }
        let (after, hid) = (shot.p, shot.hid);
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
            "window_under_cursor": win::window_at(after.0, after.1),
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
        Ok((v, c, hid))
    }

    // ---- tools ------------------------------------------------------------------------------

    /// Run one tool call from connection `conn`; Err is the SPEC 10 error object.
    pub fn call_tool(&self, conn: Conn, tool: &str, args: Value, ctl: &Arc<Ctl>) -> Result<Value, Value> {
        let (t0, logged) = (Instant::now(), args.clone());
        let r = self.run_tool(conn, tool, args, ctl);
        crate::audit::record(conn, tool, &logged, &r, t0.elapsed());
        r
    }

    fn run_tool(&self, conn: Conn, tool: &str, args: Value, ctl: &Arc<Ctl>) -> Result<Value, Value> {
        *ctl.display.lock().unwrap() = args["display_check"].as_str().map(String::from);
        fn arg<T: DeserializeOwned>(v: Value) -> Result<T, Fail> {
            serde_json::from_value(v).map_err(|e| fail("bad_args", e.to_string(), false))
        }
        if args["coords"] == "screenshot" {
            // the MCP front translates screenshot coordinates; it never forwards them
            return Err(fail("bad_args", "screenshot coordinates must be translated by the MCP front", false).0);
        }
        let r = match tool {
            "esp_status" => Ok(self.status()),
            "esp_control" => arg(args).and_then(|a: ControlArgs| {
                // end waits for the running action, so a button it presses cannot outlive the lease
                let _one = (a.operation == Operation::End).then(|| self.act.lock().unwrap());
                if let Some(why) = ctl.get() {
                    return Err(aborted(why)); // cancelled before it ran: no lease nobody will see
                }
                self.control(conn, a)
            }),
            "esp_move" => arg(args).and_then(|a: MoveArgs| {
                self.action(conn, &a.who, ctl, |d, _| self.move_to(d, "move", a.x, a.y, tolerance(a.tolerance_px)))
            }),
            "esp_click" => arg(args).and_then(|a: ClickArgs| self.action(conn, &a.who.clone(), ctl, |d, s| self.click(d, s, a))),
            "esp_drag" => arg(args).and_then(|a: DragArgs| self.action(conn, &a.who.clone(), ctl, |d, s| self.drag(d, s, a))),
            "esp_scroll" => arg(args).and_then(|a: ScrollArgs| self.action(conn, &a.who.clone(), ctl, |d, _| self.scroll(d, a))),
            "esp_keys" => arg(args).and_then(|a: KeysArgs| self.action(conn, &a.who.clone(), ctl, |d, _| self.keys(d, a))),
            "esp_type" => arg(args).and_then(|a: TypeArgs| self.action(conn, &a.who.clone(), ctl, |d, s| self.type_text(d, s, ctl, a))),
            "esp_paste" => arg(args).and_then(|a: PasteArgs| self.action(conn, &a.who.clone(), ctl, |d, _| self.paste(d, ctl, a))),
            "esp_media" => arg(args).and_then(|a: MediaArgs| self.action(conn, &a.who.clone(), ctl, |d, _| self.media(d, a))),
            "esp_button" => arg(args).and_then(|a: ButtonArgs| {
                self.action(conn, &Who::control(a.control_id.clone()), ctl, |d, s| self.button(d, s, a))
            }),
            "esp_calibrate" => arg(args).and_then(|a: CalibrateArgs| {
                self.action(conn, &Who::control(a.control_id), ctl, |d, _| self.calib(d, true).map(|c| c.json()))
            }),
            "esp_release_all" => self.release_all(conn),
            "cli_release_force" => self.force_release(conn),
            "cli_update_firmware" => arg(args).and_then(|a: UpdateArgs| self.update_firmware(conn, a, ctl)),
            "cli_update_wait" => self.update_wait(conn, ctl),
            _ => Err(fail("bad_args", format!("unknown tool {tool}"), false)),
        };
        r.map_err(|Fail(v)| v)
    }

    fn status(&self) -> Value {
        let device = match self.device() {
            Ok(d) => {
                self.note_events(&d);
                let st = self.status_info(&d).ok();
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
                    "buttons_held": st.as_ref().map(|s| names(s.buttons, &BUTTON_NAMES)),
                    "mods_held": st.as_ref().map(|s| names(s.mods, &MOD_NAMES)),
                    "caps_lock": st.as_ref().filter(|s| caps_known(&d, s) != Some(false)).map(|s| s.kbd_leds & 2 != 0),
                })
            }
            Err(Fail(e)) => e,
        };
        let st = self.st.lock().unwrap();
        json!({
            "host": env!("CARGO_PKG_VERSION"),
            "device": device,
            "generation": st.generation,
            "calibration": st.calib.as_ref().map(|c| c.json()),
            "lease": st.lease.as_ref().filter(|l| l.last.elapsed() <= lease_idle()).map(|l| l.json()),
            "monitors": win::monitors(),
            "virtual_screen": win::virtual_screen(),
            "cursor": xy(win::cursor()),
            "input_desktop": win::input_desktop(),
            "foreground_elevated": win::foreground_elevated(),
            "recent_events": st.events,
            "config": {"path": crate::config::path(), "error": crate::config::error(), "values": crate::config::get()},
        })
    }

    fn control(&self, conn: Conn, a: ControlArgs) -> Result<Value, Fail> {
        let mut st = self.st.lock().unwrap();
        if st.lease.as_ref().is_some_and(|l| l.last.elapsed() > lease_idle()) {
            st.lease = None;
        }
        match a.operation {
            Operation::Begin => match (&st.lease, a.task_id) {
                (_, None) => Err(fail("bad_args", "begin needs task_id", false)),
                (Some(l), _) => Err(fail("control_busy", "another task holds the control lease", false)
                    .with("owner", l.json())
                    .hint("Do not retry in a loop; ask the user or wait.")),
                (None, Some(task_id)) => {
                    let control_id = token();
                    let now = Instant::now();
                    st.lease = Some(Lease { conn, control_id: control_id.clone(), task_id: task_id.clone(), since: now, last: now });
                    Ok(json!({"control_id": control_id, "task_id": task_id, "lease_idle_s": lease_idle().as_secs()}))
                }
            },
            Operation::End => match st.lease.as_ref().map(|l| Some(&l.control_id) == a.control_id.as_ref() && l.conn == conn) {
                Some(true) => {
                    st.lease = None;
                    let held = std::mem::take(&mut st.held);
                    drop(st);
                    if held != 0 {
                        // nobody owns the held buttons any more
                        if let Some(d) = self.dev.lock().unwrap().clone() {
                            let _ = d.call(&Command::ReleaseAll);
                        }
                    }
                    Ok(json!({"released": true}))
                }
                Some(false) => Err(fail("control_token_invalid", "control_id does not match the lease", false)),
                None => Ok(json!({"released": false})),
            },
            Operation::Status => Ok(json!({"lease": st.lease.as_ref().map(|l| l.json())})),
        }
    }

    fn click(&self, d: &Device, st: &StatusInfo, a: ClickArgs) -> Result<Value, Fail> {
        let count = a.count.unwrap_or(1);
        if !(1..=3).contains(&count) {
            return Err(fail("bad_args", "count must be 1..3", false));
        }
        let button = not_held(a.button.unwrap_or(Button::Left), st)?;
        let mods = mod_mask(a.modifiers.as_deref());
        let mut v = match (a.x, a.y) {
            (Some(x), Some(y)) => self.move_to(d, "click", x, y, tolerance(a.tolerance_px))?,
            (None, None) => {
                let c = win::cursor();
                json!({"outcome": "completed", "action": "click", "cursor_before": xy(c), "cursor_after": xy(c),
                       "window_under_cursor": win::window_at(c.0, c.1), "effect_confirmed": false, "hint": RECEIPT_HINT})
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
        v["button"] = json!(BUTTON_NAMES[button as usize - 1]);
        v["count"] = json!(count);
        Ok(v)
    }

    /// SPEC 8 esp_drag: verified start, DRAG (ends with the button down), verified end with
    /// the button still down (max 2 corrections), then release.
    fn drag(&self, d: &Device, st: &StatusInfo, a: DragArgs) -> Result<Value, Fail> {
        let button = not_held(a.button.unwrap_or(Button::Left), st)?;
        let duration_ms = a.duration_ms.unwrap_or(300);
        if duration_ms > 10_000 {
            return Err(fail("bad_args", "duration_ms must be 0..10000", false));
        }
        let tol = tolerance(a.tolerance_px);
        let (mut v, c, (x0, y0)) = self.move_hid(d, "drag", a.from_x, a.from_y, tol)?;
        if !c.reach.contains(a.to_x, a.to_y) {
            return Err(fail("out_of_bounds", format!("({}, {}) is outside the reachable area", a.to_x, a.to_y), false)
                .with("reachable_rect", c.reach));
        }
        let mods = mod_mask(a.modifiers.as_deref());
        let (x1, y1) = (c.x.inv(a.to_x), c.y.inv(a.to_y));
        let steps = (duration_ms / 8).clamp(1, 1000);
        let pressed = || -> Result<(i32, i32), Fail> {
            if mods != 0 {
                self.call(d, &Command::Keys { mods, keys: [0; 6] })?;
            }
            self.call(d, &Command::Drag { button, x0, y0, x1, y1, steps, duration_ms, pre_ms: 60, post_ms: 60 })?;
            let p = win::settled_cursor();
            if p == (a.to_x, a.to_y) {
                return Ok(p);
            }
            Ok(self.goto(d, &c, a.to_x, a.to_y)?.p) // corrections with the button still down
        };
        let r = pressed();
        // an abort already sent the neutral reports; re-sending BUTTONS would press back
        // what the abort released
        if !matches!(&r, Err(Fail(e)) if e["outcome"] == "aborted" || e["outcome"] == "uncertain") {
            self.call(d, &Command::Buttons { mask: st.buttons })?;
            if mods != 0 {
                self.call(d, &Command::Keys { mods: 0, keys: [0; 6] })?;
            }
        }
        let after = r?;
        let (dx, dy) = (after.0 - a.to_x, after.1 - a.to_y);
        v["target"] = json!({"from": xy((a.from_x, a.from_y)), "to": xy((a.to_x, a.to_y)), "coords": "screen"});
        v["cursor_after"] = xy(after);
        v["window_under_cursor"] = json!(win::window_at(after.0, after.1));
        v["residual"] = json!({"dx": dx, "dy": dy});
        v["button"] = json!(BUTTON_NAMES[button as usize - 1]);
        if dx.abs() > tol || dy.abs() > tol {
            self.st.lock().unwrap().calib = None; // e.g. ClipCursor since the calibration
            return Err(fail("position_mismatch", "the drag did not end on the target; the button was released anyway", true)
                .with("outcome", "failed")
                .with("cursor_after", xy(after))
                .with("residual", json!({"dx": dx, "dy": dy})));
        }
        Ok(v)
    }

    fn scroll(&self, d: &Device, a: ScrollArgs) -> Result<Value, Fail> {
        let amount = a.amount.unwrap_or(3);
        if !(1..=20).contains(&amount) {
            return Err(fail("bad_args", "amount must be 1..20", false));
        }
        let mut v = match (a.x, a.y) {
            (Some(x), Some(y)) => self.move_to(d, "scroll", x, y, tolerance(a.tolerance_px))?,
            (None, None) => json!({"outcome": "completed", "action": "scroll", "cursor_after": xy(win::cursor()),
                                   "effect_confirmed": false, "hint": RECEIPT_HINT}),
            _ => return Err(fail("bad_args", "give both x and y or neither", false)),
        };
        // HID wheel: + = away from the user (up); AC Pan: + = right
        let (wv, wh) = match a.direction {
            Direction::Up => (1, 0),
            Direction::Down => (-1, 0),
            Direction::Left => (0, -1),
            Direction::Right => (0, 1),
        };
        self.call(d, &Command::Wheel { v: wv, h: wh, count: amount, interval_ms: 15 })?;
        v["direction"] = json!(a.direction);
        v["amount"] = json!(amount);
        Ok(v)
    }

    fn button(&self, d: &Device, st: &StatusInfo, a: ButtonArgs) -> Result<Value, Fail> {
        let bit = 1u8 << (a.button as u8 - 1);
        let mask = match a.state {
            Press::Down => st.buttons | bit,
            Press::Up => st.buttons & !bit,
        };
        self.call(d, &Command::Buttons { mask })?;
        self.st.lock().unwrap().held = mask;
        Ok(json!({
            "outcome": "completed",
            "action": "button",
            "buttons_held": names(mask, &BUTTON_NAMES),
            "changed": mask != st.buttons, // mcp.rs undoes only a press this call made
            "cursor_after": xy(win::cursor()),
            "hint": "A held button is released after 30 s (max hold), on esp_release_all and when the user takes over.",
        }))
    }

    /// SPEC 7.6 esp_keys: each step is one TAP; from the second step on, a foreground
    /// change aborts (focus_changed) unless allow_focus_change.
    fn keys(&self, d: &Device, a: KeysArgs) -> Result<Value, Fail> {
        let steps = match (a.combo, a.sequence) {
            (Some(c), None) => vec![c],
            (None, Some(s)) if (1..=50).contains(&s.len()) => s,
            _ => return Err(fail("bad_args", "give combo or sequence (1..50 steps), not both", false)),
        };
        let hold_ms = a.hold_ms.unwrap_or(40);
        if !(1..=2000).contains(&hold_ms) {
            return Err(fail("bad_args", "hold_ms must be 1..2000", false));
        }
        let hkl = keymap::foreground_layout();
        let taps = steps.iter().map(|s| keymap::parse(s, hkl)).collect::<Result<Vec<_>, _>>().map_err(|e| fail("bad_args", e, false))?;
        let fg = win::foreground();
        for (i, step) in steps.iter().enumerate() {
            let (mut mods, mut key) = taps[i];
            if i > 0 {
                std::thread::sleep(Duration::from_millis(30)); // let the app react to the last step
                if !a.allow_focus_change.unwrap_or(false) && win::foreground() != fg {
                    return Err(aborted("focus_changed").with("steps_done", i).with("steps_total", taps.len()));
                }
                // a window reached with allow_focus_change may have another layout
                (mods, key) = keymap::parse(step, keymap::foreground_layout()).map_err(|e| {
                    aborted("layout_changed").with("detail", e).with("steps_done", i).with("steps_total", taps.len())
                })?;
            }
            self.call(d, &Command::Tap { mods, key, hold_ms }).map_err(|Fail(mut e)| {
                e["steps_done"] = json!(i);
                if i > 0 && e.get("outcome").is_none() {
                    e["outcome"] = json!("failed"); // earlier steps ran: a receipt for request_id
                }
                Fail(e)
            })?;
        }
        Ok(json!({
            "outcome": "completed",
            "action": "keys",
            "steps_done": taps.len(),
            "steps_total": taps.len(),
            "effect_confirmed": false,
            "hint": RECEIPT_HINT,
        }))
    }

    /// SPEC 7.6 esp_type: the whole text is mapped and verified before anything is typed,
    /// then sent in TYPE frames of up to 48 keys. Between frames: input desktop, foreground
    /// window and its layout; a foreground change during a frame aborts it (on_guard).
    fn type_text(&self, d: &Device, st: &StatusInfo, ctl: &Ctl, a: TypeArgs) -> Result<Value, Fail> {
        let chars = a.text.chars().count();
        if !(1..=10_000).contains(&chars) {
            return Err(fail("bad_args", "text must have 1..10000 characters", false));
        }
        let per_key_ms = a.per_key_ms.unwrap_or(crate::config::get().type_per_key_ms);
        if !(2..=200).contains(&per_key_ms) {
            return Err(fail("bad_args", "per_key_ms must be 2..200", false));
        }
        if caps_known(d, st) == Some(false) {
            return Err(fail("caps_state_unknown", "Windows has not sent the keyboard LED state to the device yet", true)
                .hint("Ask the user to press Caps Lock twice, then retry."));
        }
        let caps = st.kbd_leds & 2 != 0; // the LED state Windows sent to the device (SPEC 5.2)
        // the window and layout the text is meant for; from here a foreground change aborts
        let fg = win::foreground();
        ctl.fg.store(fg, Ordering::SeqCst);
        let hkl = keymap::foreground_layout();
        let pairs = keymap::text(&a.text, hkl, caps).map_err(|bad| {
            fail("unmappable_text", format!("{} character(s) cannot be typed on the current layout", bad.len()), false)
                .with("characters", bad.iter().map(|c| c.to_string()).collect::<Vec<_>>())
                .hint("Nothing was typed. Leave those characters out or ask the user to switch the layout.")
        })?;
        let total = pairs.len();
        let stop = |why: &str, done: usize| aborted(why).with("steps_done", done).with("steps_total", total);
        for (i, frame) in pairs.chunks(TYPE_MAX_PAIRS).enumerate() {
            let done = i * TYPE_MAX_PAIRS;
            // before every frame, the first one too (mapping a long text takes a moment)
            let desk = win::input_desktop().is_some_and(|n| n.eq_ignore_ascii_case("Default"));
            if !desk && !crate::config::get().allow_secure_desktop {
                return Err(stop("secure_desktop", done));
            }
            if win::foreground() != fg {
                return Err(stop("focus_changed", done));
            }
            if keymap::foreground_layout() != hkl {
                return Err(stop("layout_changed", done));
            }
            self.call(d, &Command::Type { per_key_ms, pairs: frame.to_vec() }).map_err(|Fail(mut e)| {
                let n = e.as_object_mut().and_then(|o| o.remove("done")).and_then(|v| v.as_u64()).unwrap_or(0) as usize;
                e["steps_done"] = json!(done + n);
                e["steps_total"] = json!(total);
                if done + n > 0 && e.get("outcome").is_none() {
                    e["outcome"] = json!("failed"); // part of the text went out: a receipt for request_id
                }
                Fail(e)
            })?;
        }
        Ok(json!({
            "outcome": "completed",
            "action": "type",
            "characters": chars,
            "steps_done": total,
            "steps_total": total,
            "caps_lock": caps,
            "layout": format!("{:08x}", hkl as usize),
            "effect_confirmed": false,
            "hint": RECEIPT_HINT,
        }))
    }

    /// SPEC 7.7 esp_paste (opt-in): the text goes onto the clipboard, then the paste shortcut
    /// is pressed once, unless the clipboard, the foreground window or the desktop changed
    /// in between. The clipboard is not restored (R12).
    fn paste(&self, d: &Device, ctl: &Ctl, a: PasteArgs) -> Result<Value, Fail> {
        if !crate::config::get().paste_enabled {
            return Err(fail("paste_disabled", "esp_paste is off (paste_enabled = false in config.toml)", false)
                .hint("Use esp_type, or ask the user to set paste_enabled = true (pasting replaces their clipboard)."));
        }
        let chars = a.text.chars().count();
        if !(1..=100_000).contains(&chars) || a.text.contains('\0') {
            return Err(fail("bad_args", "text must have 1..100000 characters and no NUL", false));
        }
        let combo = a.combo.unwrap_or_else(|| "ctrl+v".into());
        // the window the text is meant for; from here a foreground change aborts (on_guard)
        let fg = win::foreground();
        ctl.fg.store(fg, Ordering::SeqCst);
        let (mods, key) = keymap::parse(&combo, keymap::foreground_layout()).map_err(|e| fail("bad_args", e, false))?;
        let busy = |e: crate::clip::ClipError| {
            let why = match e {
                crate::clip::ClipError::Busy => "another program keeps the clipboard open".to_string(),
                crate::clip::ClipError::Failed(call) => format!("{call} failed"),
            };
            fail("clipboard_busy", why, true).hint("Retry in a moment. Nothing was pasted.")
        };
        crate::clip::put(&a.text).map_err(busy)?;
        let desk = win::input_desktop().is_some_and(|n| n.eq_ignore_ascii_case("Default"));
        if !desk && !crate::config::get().allow_secure_desktop {
            return Err(aborted("secure_desktop"));
        }
        if win::foreground() != fg {
            return Err(aborted("focus_changed"));
        }
        // last, right before the shortcut: our text is what the target will read (SPEC 7.7)
        if !crate::clip::holds(&a.text).map_err(busy)? {
            return Err(fail("clipboard_changed", "another program changed the clipboard before the paste", true)
                .hint("Nothing was pasted. Retry."));
        }
        self.call(d, &Command::Tap { mods, key, hold_ms: 40 })?;
        Ok(json!({
            "outcome": "completed",
            "action": "paste",
            "characters": chars,
            "combo": combo,
            "clipboard": "replaced",
            "effect_confirmed": false,
            "hint": "The text stays on the clipboard. The receipt does not confirm the paste; check the screen.",
        }))
    }

    /// SPEC 7.8 esp_media: one CONSUMER command; firmware 0.3.0+ (caps bit 3).
    fn media(&self, d: &Device, a: MediaArgs) -> Result<Value, Fail> {
        let count = a.count.unwrap_or(1);
        if !(1..=50).contains(&count) {
            return Err(fail("bad_args", "count must be 1..50", false));
        }
        if d.hello.as_ref().is_none_or(|h| h.caps & CAPS_CONSUMER == 0) {
            return Err(fail("firmware_incompatible", "the firmware has no media keys (Consumer Control)", false)
                .hint("Ask the user to flash open_hands firmware 0.3.0 or newer."));
        }
        self.call(d, &Command::Consumer { usage: a.key.usage(), count, hold_ms: 30 })?;
        Ok(json!({
            "outcome": "completed",
            "action": "media",
            "key": a.key,
            "count": count,
            "effect_confirmed": false,
            "hint": RECEIPT_HINT,
        }))
    }

    /// A client connection closed (SPEC 7.3): its receipts go; when it owned the lease, the
    /// lease ends, its action is aborted and everything is released.
    /// Blocking: the release is done before the lease is free for anyone else.
    pub fn disconnect(&self, conn: Conn) {
        // an update belongs to the CLI connection that started it: gone before the gesture -> dropped
        let mine = self.st.lock().unwrap().update.as_ref().is_some_and(|u| u.conn == conn);
        if mine {
            let dev = self.dev.lock().unwrap().clone(); // not held: ota_abort may clear it
            if let Some(d) = dev {
                self.ota_abort(&d);
            }
            self.st.lock().unwrap().update = None;
        }
        {
            let mut st = self.st.lock().unwrap();
            st.receipts.retain(|(c, _), _| *c != conn);
            if !st.lease.as_ref().is_some_and(|l| l.conn == conn) {
                return;
            }
        }
        self.interrupt(None, "disconnected"); // only the owner runs input actions
        let _one = self.act.lock().unwrap(); // after the aborted action ends
        if let Some(d) = self.dev.lock().unwrap().clone() {
            let _ = d.call(&Command::ReleaseAll);
        }
        let mut st = self.st.lock().unwrap();
        st.lease = None;
        st.held = 0;
    }

    /// Ends the board's transfer or wait. Unconfirmed: the port closes, and the DTR drop (or the
    /// HELLO of the next connection) ends it on the board instead.
    fn ota_abort(&self, d: &Device) {
        if !d.call(&Command::OtaAbort).is_ok_and(|r| r.status == Status::Ok) {
            // explicitly: another call may still hold this device, and the port with it
            let _ = d.set_dtr(false);
            *self.dev.lock().unwrap() = None;
        }
    }

    /// CLI `update-firmware`, first half (SPEC 16 M12): the image goes to the board, which then
    /// waits for the user's gesture. `update_wait` does the rest.
    fn update_firmware(&self, conn: Conn, a: UpdateArgs, ctl: &Arc<Ctl>) -> Result<Value, Fail> {
        let img = std::fs::read(&a.path).map_err(|e| fail("bad_args", format!("cannot read {}: {e}", a.path), false))?;
        let (version, digest) = image_info(&img).map_err(|m| fail("bad_args", m, false))?;
        {
            let mut st = self.st.lock().unwrap();
            if let Some(l) = st.lease.as_ref().filter(|l| l.last.elapsed() <= lease_idle()) {
                return Err(fail("control_busy", "an agent holds the lease", true)
                    .with("owner", l.json())
                    .hint("Wait until it finishes, or run `oh release --force` first."));
            }
            if st.update.is_some() {
                return Err(fail("firmware_updating", "another firmware update is in progress", true));
            }
            st.update = Some(Update { conn, digest, version: version.clone(), boot_id: 0, sent: false });
        }
        let r = (|| {
            let _one = self.act.lock().unwrap(); // after a running action
            let d = self.device()?;
            let h = d.hello.clone().unwrap_or_default();
            if h.caps & CAPS_OTA == 0 {
                return Err(fail("firmware_incompatible", "this firmware cannot update itself over USB", false)
                    .with("firmware", format!("{}.{}.{}", h.fw[0], h.fw[1], h.fw[2]))
                    .hint("Flash firmware 0.4.0 or newer once in download mode (https://sychpl.github.io/open_hands/); later versions update with `oh update-firmware`."));
            }
            let from = format!("{}.{}.{}", h.fw[0], h.fw[1], h.fw[2]);
            self.note_events(&d); // an earlier update's EVT_OTA must not end this one
            self.call(&d, &Command::OtaBegin { size: img.len() as u32, sha256: digest })?;
            let local = std::io::IsTerminal::is_terminal(&std::io::stderr());
            for (i, chunk) in img.chunks(OTA_CHUNK_MAX).enumerate() {
                if let Some(why) = ctl.get() {
                    return Err(aborted(why)); // the CLI went away or was cancelled
                }
                let r = d.call(&Command::OtaData { offset: (i * OTA_CHUNK_MAX) as u32, data: chunk.to_vec() }).map_err(dev_fail)?;
                if r.status == Status::BadArgs {
                    // OTA_DATA outside a transfer: the board dropped it (SPEC 16 M12)
                    return Err(fail("transfer_dropped", "the board dropped the transfer: BOOT was pressed while the image was sent, or no data came for 5 s", true)
                        .hint("Leave BOOT alone until the LED blinks white, then run `oh update-firmware` again."));
                }
                fw(r)?;
                if local && i % 128 == 0 {
                    eprint!("\r  sent {} of {} KB", i * OTA_CHUNK_MAX / 1024, img.len() / 1024);
                }
            }
            if local {
                eprintln!("\r  sent {0} of {0} KB", img.len() / 1024);
            }
            match d.call(&Command::OtaEnd) {
                Ok(r) if r.status == Status::Busy => {
                    return Err(fail("boot_held", "the BOOT button was held when the transfer ended", true)
                        .hint("Release BOOT and run `oh update-firmware` again."));
                }
                Ok(r) => {
                    fw(r)?;
                }
                Err(e) => return Err(dev_fail(e)),
            }
            if let Some(u) = &mut self.st.lock().unwrap().update {
                u.boot_id = h.boot_id;
                u.sent = true;
            }
            Ok(json!({"from": from, "to": version, "bytes": img.len(), "waiting_for_confirmation_s": 60}))
        })();
        if r.is_err() {
            let dev = self.dev.lock().unwrap().clone(); // not held: ota_abort may clear it
            if let Some(d) = dev {
                self.ota_abort(&d);
            }
            self.st.lock().unwrap().update = None;
        }
        r
    }

    /// CLI `update-firmware`, second half: the outcome comes from the board, not from the event,
    /// which can be lost in the USB restart (SPEC 16 M12).
    fn update_wait(&self, conn: Conn, ctl: &Arc<Ctl>) -> Result<Value, Fail> {
        let u = match self.st.lock().unwrap().update.clone() {
            Some(u) if u.conn == conn && u.sent => u,
            _ => return Err(fail("bad_args", "no firmware update waits for this connection", false)),
        };
        let r = self.finish_update(&u, ctl);
        self.st.lock().unwrap().update = None;
        r
    }

    fn finish_update(&self, u: &Update, ctl: &Arc<Ctl>) -> Result<Value, Fail> {
        let d = self.device()?;
        // in short slices: a CLI that goes away (EOF cancels its call) must not leave the board
        // waiting for a gesture someone else could make
        let t0 = Instant::now();
        let end = t0 + Duration::from_secs(65);
        let mut ev = None;
        let mut presses = Vec::new(); // EVT_KILL 0 comes with every press of BOOT: why it was cancelled
        // the port goes away in the restart, sometimes before EVT_OTA 1 arrives: reconnect at once
        while ev.is_none() && Instant::now() < end && d.is_alive() {
            if let Some(why) = ctl.get() {
                self.ota_abort(&d);
                return Err(aborted(why));
            }
            match d.wait_event(Duration::from_millis(200), |e| matches!(e, Event::Ota { .. } | Event::Kill { armed: false })) {
                Some(Event::Kill { .. }) => presses.push(t0.elapsed().as_millis() as u64),
                e => ev = e,
            }
        }
        match ev {
            Some(Event::Ota { result: 0 }) => {
                // the event carries no transfer id: should it be a late one from an earlier
                // update, this one must not keep waiting for a gesture once the host says no
                self.ota_abort(&d);
                let reason = match presses.as_slice() {
                    [] => "no gesture within 60 s".to_string(),
                    [_] => "a single press of BOOT (cancel), or one held longer than 0.5 s".to_string(),
                    [a, b, ..] => format!(
                        "BOOT pressed {} times, the second {} ms after the first: install needs two short presses (each under 0.5 s, the second within 1 s of the first release)",
                        presses.len(),
                        b - a
                    ),
                };
                return Ok(json!({"updated": false, "reason": reason, "boot_presses_ms": presses}));
            }
            Some(Event::Ota { result: 2 }) => {
                return Err(fail("ota_failed", "the board could not switch to the new image; nothing changed", false));
            }
            _ => {} // confirmed, or the event was lost in the restart: ask the board
        }
        *self.dev.lock().unwrap() = None;
        drop(d);
        let end = Instant::now() + Duration::from_secs(20);
        let d = loop {
            std::thread::sleep(Duration::from_millis(500));
            match self.device() {
                Ok(d) if d.hello.as_ref().is_some_and(|h| h.boot_id != u.boot_id) => break d,
                Ok(_) if ev.is_none() => {
                    return Ok(json!({"updated": false, "reason": "the board did not restart: no gesture within 60 s"}));
                }
                Ok(_) | Err(_) if Instant::now() < end => {
                    *self.dev.lock().unwrap() = None;
                }
                _ => {
                    return Err(fail("device_not_found", "the board did not come back within 20 s after the update", true)
                        .hint("Plug it in again. If it does not start, press RESET: it returns to the previous firmware."));
                }
            }
        };
        let h = d.hello.clone().unwrap_or_default();
        let now = format!("{}.{}.{}", h.fw[0], h.fw[1], h.fw[2]);
        if now != u.version {
            return Err(fail("update_check_failed", format!("the board runs {now}, the image is {}", u.version), false)
                .hint("Press RESET on the board: it returns to the previous firmware."));
        }
        // the check before the commit: replies to commands that send nothing anyone sees
        let st = self.status_info(&d).ok().filter(|s| s.armed && s.usb & 1 == 1);
        if st.is_none() {
            return Err(fail("update_check_failed", format!("the new firmware {now} gave no valid STATUS"), false)
                .hint("Press RESET on the board: it returns to the previous firmware."));
        }
        let check = [
            Command::MoveRel { dx: 0, dy: 0 },
            Command::Buttons { mask: 0 },
            Command::Keys { mods: 0, keys: [0; 6] },
        ];
        for c in &check {
            if let Err(Fail(e)) = self.call(&d, c) {
                return Err(fail("update_check_failed", format!("the new firmware {now} failed its check ({})", c.describe()), false)
                    .with("detail", e)
                    .hint("Press RESET on the board: it returns to the previous firmware."));
            }
        }
        let r = self.call(&d, &Command::OtaCommit { digest: u.digest })?;
        if r.data.as_slice() != u.digest {
            return Err(fail("ota_failed", "the board reports another image after the commit", false));
        }
        Ok(json!({"updated": true, "firmware": now, "expected": u.version}))
    }

    /// CLI `release --force` (SPEC 7.3): esp_release_all, and the lease ends whoever holds
    /// it (the owner's next call gets control_lost).
    fn force_release(&self, _conn: Conn) -> Result<Value, Fail> {
        self.interrupt(None, "released_by_other");
        let d = self.device()?;
        let _ = self.call(&d, &Command::Abort);
        // release and end the lease in one act section: the owner cannot press in between
        let _one = self.act.lock().unwrap();
        self.call(&d, &Command::ReleaseAll)?;
        let mut st = self.st.lock().unwrap();
        let ended = st.lease.take().map(|l| l.json());
        st.held = 0;
        st.note = None;
        Ok(json!({"released": true, "lease_ended": ended}))
    }

    /// Always allowed, for anyone (SPEC 7.3): ABORT + RELEASE_ALL; the lease stays.
    fn release_all(&self, conn: Conn) -> Result<Value, Fail> {
        let by_owner = |me: &Self| me.st.lock().unwrap().lease.as_ref().is_none_or(|l| l.conn == conn);
        self.interrupt(None, if by_owner(self) { "released" } else { "released_by_other" });
        let d = self.device()?;
        let _ = self.call(&d, &Command::Abort); // at once, without waiting for anything
        // then serialized with the actions: what an action presses after this point is its
        // own, and the held state below matches what was really released
        let _one = self.act.lock().unwrap();
        self.call(&d, &Command::ReleaseAll)?;
        if by_owner(self) {
            self.st.lock().unwrap().held = 0;
        } else {
            self.held_lost("released_by_other");
        }
        Ok(json!({"released": true}))
    }
}

/// Screenshot coordinates (translated by the MCP front) need the monitor layout of the
/// screenshot: `monitors` (those of the calibration in use) must be that layout (SPEC 7.5).
fn display_unchanged(ctl: &Ctl, monitors: &[Monitor]) -> Result<(), Fail> {
    match ctl.display.lock().unwrap().as_deref() {
        Some(g) if g != crate::shot::generation(monitors) => {
            Err(fail("stale_screenshot", "the display layout changed since the screenshot", false).hint("Take a new screenshot."))
        }
        _ => Ok(()),
    }
}

/// Whether the device has the LED state from Windows: firmware 0.2.0+ sets kbd_leds bit 7
/// once a LED report arrived since mount; older firmware cannot tell (None).
fn caps_known(d: &Device, st: &StatusInfo) -> Option<bool> {
    let fw = d.hello.as_ref()?.fw;
    (fw >= [0, 2, 0]).then_some(st.kbd_leds & 0x80 != 0)
}

fn mod_mask(m: Option<&[Modifier]>) -> u8 {
    m.into_iter().flatten().fold(0u8, |m, k| m | *k as u8)
}

/// Firmware button number, unless esp_button holds it (SPEC 8 button_held).
fn not_held(b: Button, st: &StatusInfo) -> Result<u8, Fail> {
    let n = b as u8;
    if st.buttons & (1 << (n - 1)) != 0 {
        return Err(fail("button_held", format!("the {} button is held by esp_button", BUTTON_NAMES[n as usize - 1]), false)
            .hint("Release it first with esp_button up."));
    }
    Ok(n)
}

// ---- tool arguments (schemas for mcp.rs) ----------------------------------------------------

#[derive(Deserialize, JsonSchema, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Operation {
    Begin,
    End,
    Status,
}

#[derive(Deserialize, JsonSchema)]
pub struct ControlArgs {
    /// begin: take the input lease; end: give it back; status: who holds it.
    operation: Operation,
    /// begin: short description of your task, shown to other agents.
    task_id: Option<String>,
    /// end: the control_id returned by begin.
    control_id: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
pub struct MoveArgs {
    /// Target X in physical screen pixels (virtual desktop, may be negative).
    x: i32,
    /// Target Y in physical screen pixels.
    y: i32,
    /// Allowed distance from the target in px per axis (default 1).
    tolerance_px: Option<i32>,
    #[serde(flatten)]
    #[allow(dead_code)] // in the schema only: the MCP front translates it
    space: Space,
    #[serde(flatten)]
    who: Who,
}

/// Firmware button numbers (SPEC 6.3).
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left = 1,
    Right = 2,
    Middle = 3,
    Back = 4,
    Forward = 5,
}

/// HID modifier bits (left keys).
#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Modifier {
    Ctrl = 0x01,
    Shift = 0x02,
    Alt = 0x04,
    Win = 0x08,
}

#[derive(Deserialize, JsonSchema)]
pub struct ClickArgs {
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
    #[serde(flatten)]
    #[allow(dead_code)] // in the schema only: the MCP front translates it
    space: Space,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema)]
pub struct DragArgs {
    /// Start X (physical screen px). The button is pressed only when the cursor lands there.
    from_x: i32,
    /// Start Y.
    from_y: i32,
    /// End X.
    to_x: i32,
    /// End Y.
    to_y: i32,
    /// Default left.
    button: Option<Button>,
    /// Time of the movement between the ends, 0..10000 ms (default 300).
    duration_ms: Option<u16>,
    /// Keys held during the drag, e.g. ["shift"]; released in the same call.
    modifiers: Option<Vec<Modifier>>,
    /// Allowed distance from both ends in px per axis (default 1).
    tolerance_px: Option<i32>,
    #[serde(flatten)]
    #[allow(dead_code)] // in the schema only: the MCP front translates it
    space: Space,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema, Serialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Deserialize, JsonSchema)]
pub struct ScrollArgs {
    /// up/down = wheel, left/right = horizontal wheel.
    direction: Direction,
    /// Wheel notches, 1..20 (default 3).
    amount: Option<u8>,
    /// Optional position (physical screen px) to scroll at; give both or neither. When the
    /// cursor misses it by more than tolerance_px nothing is scrolled.
    x: Option<i32>,
    /// Optional Y.
    y: Option<i32>,
    /// Default 1.
    tolerance_px: Option<i32>,
    #[serde(flatten)]
    #[allow(dead_code)] // in the schema only: the MCP front translates it
    space: Space,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Press {
    Down,
    Up,
}

#[derive(Deserialize, JsonSchema)]
pub struct ButtonArgs {
    button: Button,
    /// down = press and keep holding, up = release.
    state: Press,
    /// From esp_control begin.
    control_id: String,
}

#[derive(Deserialize, JsonSchema)]
pub struct KeysArgs {
    /// One shortcut: modifiers (ctrl, shift, alt, win) and at most one key joined with "+",
    /// e.g. "ctrl+shift+esc", "alt+f4", "win+r", "ctrl+z". Keys: letters, digits, punctuation
    /// (through the current layout), enter, esc, tab, space, backspace, delete, insert, home,
    /// end, pageup, pagedown, up, down, left, right, f1..f24, printscreen, menu, plus, minus.
    combo: Option<String>,
    /// Several shortcuts pressed one after another, e.g. ["ctrl+a", "delete"].
    sequence: Option<Vec<String>>,
    /// How long each shortcut is held, 1..2000 ms (default 40).
    hold_ms: Option<u16>,
    /// Allow the foreground window to change between steps (e.g. alt+tab in a sequence).
    /// Default false: a change stops the sequence with focus_changed.
    allow_focus_change: Option<bool>,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema)]
pub struct TypeArgs {
    /// Text to type, 1..10000 characters, through the keyboard layout of the foreground
    /// window. "\n" = Enter, "\t" = Tab. Characters the layout cannot type (emoji, dead-key
    /// combinations, other scripts) fail the whole call before anything is typed.
    text: String,
    /// Time per key, 2..200 ms (default 12). Use 30 or more for remote desktops, virtual
    /// machines and Electron apps.
    per_key_ms: Option<u16>,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema)]
pub struct PasteArgs {
    /// Text to paste, 1..100000 characters, any Unicode (emoji, other scripts). "\n" becomes
    /// a line break. It replaces the user's clipboard and stays there.
    text: String,
    /// The paste shortcut (esp_keys notation), default "ctrl+v"; e.g. "shift+insert" or
    /// "ctrl+shift+v" for terminals that need it.
    combo: Option<String>,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema, Serialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    Mute,
    VolumeUp,
    VolumeDown,
    PlayPause,
    NextTrack,
    PreviousTrack,
    Stop,
}

impl MediaKey {
    /// HID Consumer page usage (SPEC 7.8).
    fn usage(self) -> u16 {
        match self {
            MediaKey::Mute => 0xE2,
            MediaKey::VolumeUp => 0xE9,
            MediaKey::VolumeDown => 0xEA,
            MediaKey::PlayPause => 0xCD,
            MediaKey::NextTrack => 0xB5,
            MediaKey::PreviousTrack => 0xB6,
            MediaKey::Stop => 0xB7,
        }
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct MediaArgs {
    /// The media key.
    key: MediaKey,
    /// How many presses, 1..50 (default 1), e.g. 5 for five volume steps.
    count: Option<u8>,
    #[serde(flatten)]
    who: Who,
}

#[derive(Deserialize, JsonSchema)]
pub struct CalibrateArgs {
    /// From esp_control begin (calibration moves the cursor).
    control_id: String,
}

#[derive(Deserialize, JsonSchema, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Coords {
    Screen,
    Screenshot,
}

/// Coordinate space of the position fields (SPEC 7.5); the MCP front translates them.
#[derive(Deserialize, JsonSchema)]
#[allow(dead_code)]
pub struct Space {
    /// "screen" (default): physical screen pixels. "screenshot": pixels of the image from
    /// esp_screenshot named by screenshot_id.
    coords: Option<Coords>,
    /// With coords "screenshot": the screenshot_id the coordinates refer to.
    screenshot_id: Option<String>,
}

/// Lease and idempotency fields of the input tools.
#[derive(Deserialize, JsonSchema, Clone)]
pub struct Who {
    /// From esp_control begin.
    control_id: String,
    /// Optional idempotency key: repeating a call with the same request_id within 5 min
    /// returns the first receipt (also an uncertain one) without running the action again.
    request_id: Option<String>,
}

impl Who {
    fn control(control_id: String) -> Who {
        Who { control_id, request_id: None }
    }
}

#[cfg(all(test, windows))]
#[path = "dispatch_tests.rs"]
mod tests;
