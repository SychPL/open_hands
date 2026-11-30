//! Firmware state machine simulator (SPEC.md 5.4-5.6, 6.2, 6.5). Pure logic: time is
//! passed in as milliseconds, outputs are returned as frames. Host tests drive it like
//! the real device; the C++ firmware ports the same rules (M2).
//!
//! Model: an accepted action is "running" for its estimated duration, then `tick` emits its
//! reply. Immediate commands reply at once. Every path that releases input calls
//! `release_all`, which counts neutral sequences (`neutral_count`) for tests.
//!
//! Known limit: HID state is modelled at action boundaries only. The press/release phases
//! inside CLICK, TAP or TYPE are not visible in STATUS while the action runs (the host never
//! relies on them: its guards read STATUS before an action). Those phases are covered by
//! HIL tests of the real firmware (SPEC 11.4).

use crate::cmd::{code, AbortReason, Command, Event, HelloInfo, Reply, Status, StatusInfo, CAPS_CONSUMER, CAPS_OTA, CAPS_V1, PROTO};
use crate::crc::crc16;
use crate::frame::{Frame, MAX_PAYLOAD};

pub const DEFAULT_WD_MS: u16 = 1500;
pub const DEFAULT_MAX_HOLD_MS: u32 = 30_000;
/// Size of an OTA slot (firmware/partitions.csv).
pub const OTA_SLOT: u32 = 0xF0000;

/// Firmware update state (SPEC 16 M12).
#[derive(Debug, Clone, PartialEq, Eq)]
enum Ota {
    Idle,
    Transfer { size: u32, digest: [u8; 32], image: Vec<u8>, last: Option<(u32, Vec<u8>)> },
    Await { digest: [u8; 32] },
    Committed { digest: [u8; 32] },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SlotState {
    Running { cmd: Command, started: u32, duration: u32 },
    Done { status: Status, data: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Slot {
    seq: u16,
    crc_p: u16,
    session: u16,
    state: SlotState,
}

#[derive(Debug)]
pub struct Device {
    /// Version and `caps` reported in HELLO: firmware 0.3.0 by default; tests set older ones.
    pub fw: [u8; 3],
    pub caps: u32,
    pub boot_id: u32,
    pub armed: bool,
    pub reset_reason: u8,
    pub mac: [u8; 6],
    pub session: u16,
    pub session_active: bool,
    pub wd_ms: u16,
    pub max_hold_ms: u32,
    last_rx: u32,
    slot: Option<Slot>,
    // HID state (what the OS currently sees as held)
    pub buttons: u8,
    pub mods: u8,
    pub keys: [u8; 6],
    /// Held inputs with the time each was pressed: 0x100+bit buttons, 0x200+bit mods,
    /// 0x300+usage keys. Max hold counts from the oldest input that is still held.
    held: Vec<(u16, u32)>,
    pub kbd_leds: u8,
    pub usb_mounted: bool,
    pub usb_suspended: bool,
    pub last_evt: u8,
    /// Number of neutral sequences sent (release_all calls that had a mounted USB).
    pub neutral_count: u32,
    ota: Ota,
    /// The running image waits for OTA_COMMIT (its digest); a reset would roll it back.
    pub pending_verify: Option<[u8; 32]>,
    ota_end_memo: Option<(u16, u16)>,
    ota_commit_memo: Option<(u16, u16, Reply)>,
}

impl Device {
    /// `session_seed`: random start of the session counter (SPEC 5.5).
    pub fn new(boot_id: u32, session_seed: u16) -> Device {
        Device {
            fw: [0, 4, 0],
            caps: CAPS_V1 | CAPS_CONSUMER | CAPS_OTA,
            boot_id,
            armed: true,
            reset_reason: 1,
            mac: [0x10, 0xB4, 0x1D, 0xCD, 0x73, 0xBC],
            session: session_seed,
            session_active: false,
            wd_ms: DEFAULT_WD_MS,
            max_hold_ms: DEFAULT_MAX_HOLD_MS,
            last_rx: 0,
            slot: None,
            buttons: 0,
            mods: 0,
            keys: [0; 6],
            held: Vec::new(),
            kbd_leds: 0x80, // fw 0.2.0+: Windows sent the LED state after mount (SPEC 5.2)
            usb_mounted: true,
            usb_suspended: false,
            last_evt: 0,
            neutral_count: 0,
            ota: Ota::Idle,
            pending_verify: None,
            ota_end_memo: None,
            ota_commit_memo: None,
        }
    }

    fn held(&self) -> bool {
        self.buttons != 0 || self.mods != 0 || self.keys.iter().any(|&k| k != 0)
    }

    fn running(&self) -> bool {
        matches!(self.slot, Some(Slot { state: SlotState::Running { .. }, .. }))
    }

    fn usb_ready(&self) -> bool {
        self.usb_mounted && !self.usb_suspended
    }

    fn set_held_state(&mut self, now: u32) {
        let mut ids: Vec<u16> = Vec::new();
        ids.extend((0..5).filter(|b| self.buttons & (1 << b) != 0).map(|b| 0x100 + b));
        ids.extend((0..8).filter(|b| self.mods & (1 << b) != 0).map(|b| 0x200 + b));
        ids.extend(self.keys.iter().filter(|&&k| k != 0).map(|&k| 0x300 + k as u16));
        let old = std::mem::take(&mut self.held);
        self.held = ids
            .into_iter()
            .map(|id| (id, old.iter().find(|(o, _)| *o == id).map_or(now, |&(_, t)| t)))
            .collect();
    }

    /// Longest time any still-held input has been held (wrap-safe ms arithmetic).
    fn longest_hold(&self, now: u32) -> Option<u32> {
        self.held.iter().map(|&(_, t)| now.wrapping_sub(t)).max()
    }

    fn release_all(&mut self) {
        self.buttons = 0;
        self.mods = 0;
        self.keys = [0; 6];
        self.held.clear();
        if self.usb_ready() {
            self.neutral_count += 1;
        }
    }

    fn event(&mut self, out: &mut Vec<Frame>, e: Event) {
        self.last_evt = e.kind();
        out.push(e.to_frame(self.session));
    }

    /// Cancel the running action: neutral, then its ABORTED reply (written to the slot
    /// only when the slot still belongs to the current session).
    fn cancel(&mut self, now: u32, reason: AbortReason, out: &mut Vec<Frame>) {
        self.release_all();
        let Some(slot) = self.slot.as_mut() else { return };
        let SlotState::Running { cmd, started, .. } = &slot.state else { return };
        let mut data = vec![reason as u8];
        if let Command::Type { per_key_ms, pairs } = cmd {
            let done = (now.wrapping_sub(*started) / *per_key_ms as u32).min(pairs.len() as u32);
            data.push(done as u8);
        }
        let (cmd_code, seq, session) = (cmd.code(), slot.seq, slot.session);
        slot.state = SlotState::Done { status: Status::Aborted, data: data.clone() };
        out.push(Reply::new(cmd_code, Status::Aborted, data).to_frame(session, seq));
    }

    /// Handle one decoded frame from the host. Returns frames to send back
    /// (an aborted action's reply can precede the reply to this frame).
    pub fn receive(&mut self, now: u32, f: &Frame) -> Vec<Frame> {
        let mut out = Vec::new();
        let cmd_code = f.kind;
        let reply = |out: &mut Vec<Frame>, session: u16, r: Reply| out.push(r.to_frame(session, f.seq));

        let current = self.session_active && f.session == self.session;
        let cmd = match Command::parse(cmd_code, &f.payload) {
            Ok(c) => c,
            Err(st) => {
                if cmd_code == code::HELLO {
                    // a rejected HELLO is not a frame of the current session: no watchdog refresh
                    reply(&mut out, f.session, Reply::new(cmd_code, st, vec![]));
                } else if !current {
                    reply(&mut out, f.session, Reply::new(cmd_code, Status::StaleSession, vec![]));
                } else {
                    self.last_rx = now; // valid frame of the current session, only its args are bad
                    reply(&mut out, f.session, Reply::new(cmd_code, st, vec![]));
                }
                return out;
            }
        };

        if let Command::Hello { wd_ms, .. } = cmd {
            // new session: cancel + neutral first, then the reply (SPEC 5.4, r2)
            // the old action ends with ABORTED (reason 6) in the old session, before the
            // HELLO reply: the host waiting on it gets a definite outcome (as the firmware does)
            self.cancel(now, AbortReason::NewSession, &mut out);
            self.release_all();
            if matches!(self.ota, Ota::Transfer { .. } | Ota::Await { .. }) {
                self.ota = Ota::Idle; // a new session drops an update that is not confirmed
            }
            self.session = self.session.wrapping_add(1).max(1);
            self.session_active = true;
            self.slot = None;
            self.wd_ms = wd_ms;
            self.last_rx = now;
            let info = HelloInfo {
                proto: PROTO,
                fw: self.fw,
                caps: self.caps,
                mac: self.mac,
                max_payload: MAX_PAYLOAD as u16,
                armed: self.armed,
                boot_id: self.boot_id,
                session: self.session,
                reset_reason: self.reset_reason,
            };
            reply(&mut out, self.session, Reply::new(code::HELLO, Status::Ok, info.encode()));
            return out;
        }

        if !current {
            reply(&mut out, f.session, Reply::new(cmd_code, Status::StaleSession, vec![]));
            return out; // does not refresh the watchdog
        }
        self.last_rx = now;
        let s = self.session;

        match cmd {
            Command::Ping => reply(&mut out, s, Reply::new(code::PING, Status::Ok, now.to_le_bytes().to_vec())),
            Command::GetStatus => {
                let info = self.status_info(now);
                reply(&mut out, s, Reply::new(code::STATUS, Status::Ok, info.encode()))
            }
            Command::Abort | Command::ReleaseAll => {
                self.cancel(now, AbortReason::AbortCmd, &mut out);
                self.release_all();
                reply(&mut out, s, Reply::new(cmd_code, Status::Ok, vec![]));
            }
            ota @ (Command::OtaBegin { .. } | Command::OtaData { .. } | Command::OtaEnd | Command::OtaCommit { .. } | Command::OtaAbort) => {
                let r = self.receive_ota(f, ota, &mut out);
                reply(&mut out, s, r);
            }
            action => self.receive_action(now, f, action, &mut out),
        }
        out
    }

    /// OTA_BEGIN..OTA_ABORT, as the firmware handles them (SPEC 16 M12).
    fn receive_ota(&mut self, f: &Frame, cmd: Command, out: &mut Vec<Frame>) -> Reply {
        let (s, k) = (self.session, f.kind);
        let failed = |err: u8| Reply::new(k, Status::OtaFailed, vec![err]);
        let ok = || Reply::new(k, Status::Ok, vec![]);
        let dup = |mut r: Reply| {
            r.duplicate = true;
            r
        };
        match cmd {
            Command::OtaBegin { size, sha256 } => {
                if matches!(self.ota, Ota::Committed { .. }) || self.running() || self.held() {
                    return Reply::new(k, Status::Busy, vec![]);
                }
                if !self.armed {
                    return Reply::new(k, Status::Disarmed, vec![]);
                }
                self.ota = Ota::Idle;
                self.ota_end_memo = None;
                if !(32..=OTA_SLOT).contains(&size) {
                    return Reply::new(k, Status::BadArgs, vec![]);
                }
                if self.pending_verify.is_some() {
                    return failed(1); // ESP-IDF refuses esp_ota_begin before the running image is committed
                }
                self.ota = Ota::Transfer { size, digest: sha256, image: Vec::new(), last: None };
                Reply::new(k, Status::Ok, OTA_SLOT.to_le_bytes().to_vec())
            }
            Command::OtaData { offset, data } => {
                let Ota::Transfer { size, image, last, .. } = &mut self.ota else { return Reply::new(k, Status::BadArgs, vec![]) };
                if last.as_ref().is_some_and(|(o, d)| *o == offset && *d == data) {
                    return dup(ok());
                }
                if offset as usize != image.len() || image.len() + data.len() > *size as usize {
                    return Reply::new(k, Status::BadArgs, vec![]);
                }
                image.extend_from_slice(&data);
                *last = Some((offset, data));
                ok()
            }
            Command::OtaEnd => {
                if matches!(self.ota, Ota::Await { .. } | Ota::Committed { .. }) && self.ota_end_memo == Some((s, f.seq)) {
                    return dup(ok());
                }
                let Ota::Transfer { size, digest, image, .. } = &self.ota else { return Reply::new(k, Status::BadArgs, vec![]) };
                let (size, digest) = (*size, *digest);
                let complete = image.len() == size as usize && image[image.len() - 32..] == digest;
                let looks_like_an_image = image.first() == Some(&0xE9);
                if !complete || !looks_like_an_image {
                    self.ota = Ota::Idle;
                    return failed(if complete { 4 } else { 3 });
                }
                self.ota = Ota::Await { digest };
                self.ota_end_memo = Some((s, f.seq));
                ok()
            }
            Command::OtaCommit { digest } => {
                if let Some((ms, mq, r)) = &self.ota_commit_memo {
                    if (*ms, *mq) == (s, f.seq) {
                        return dup(r.clone());
                    }
                }
                let r = match self.pending_verify {
                    Some(d) if d == digest => {
                        self.pending_verify = None;
                        Reply::new(k, Status::Ok, d.to_vec())
                    }
                    Some(_) => failed(7), // another image runs: not committed, a reset rolls it back
                    None => failed(6),
                };
                self.ota_commit_memo = Some((s, f.seq, r.clone()));
                r
            }
            _ => {
                if matches!(self.ota, Ota::Await { .. }) {
                    self.event(out, Event::Ota { result: 0 });
                }
                if matches!(self.ota, Ota::Transfer { .. } | Ota::Await { .. }) {
                    self.ota = Ota::Idle;
                }
                ok()
            }
        }
    }

    /// Test hook: the double press of BOOT. EVT_OTA 1 when an update waits (it is committed).
    pub fn ota_gesture(&mut self) -> Vec<Frame> {
        let mut out = Vec::new();
        if let Ota::Await { digest } = self.ota {
            self.release_all();
            self.ota = Ota::Committed { digest };
            self.event(&mut out, Event::Ota { result: 1 });
        }
        out
    }

    /// Test hook: a single press of BOOT while an update waits: it is cancelled (and, as any
    /// press, the device disarms).
    pub fn ota_single_press(&mut self) -> Vec<Frame> {
        let mut out = Vec::new();
        self.armed = false;
        if matches!(self.ota, Ota::Await { .. }) {
            self.ota = Ota::Idle;
            self.event(&mut out, Event::Ota { result: 0 });
        }
        out
    }

    /// Test hook: a reset (RESET button, crash, power). An image that still waits for OTA_COMMIT
    /// is rolled back by the bootloader: the previous one runs again.
    pub fn reset(&mut self, boot_id: u32) {
        self.pending_verify = None;
        self.ota = Ota::Idle;
        self.boot_id = boot_id;
        self.session_active = false;
        self.slot = None;
        self.release_all();
    }

    /// Test hook: the restart after a confirmed update. The new image runs (new boot id, no
    /// session) and waits for OTA_COMMIT.
    pub fn ota_restart(&mut self, boot_id: u32) {
        if let Ota::Committed { digest } = self.ota {
            self.pending_verify = Some(digest);
        }
        self.ota = Ota::Idle;
        self.boot_id = boot_id;
        self.session_active = false;
        self.slot = None;
        self.armed = true; // a software reset starts armed
        self.release_all();
    }

    fn receive_action(&mut self, now: u32, f: &Frame, cmd: Command, out: &mut Vec<Frame>) {
        let s = self.session;
        let crc_p = crc16(&f.payload);
        let reply = |out: &mut Vec<Frame>, r: Reply| out.push(r.to_frame(s, f.seq));

        if self.ota != Ota::Idle && self.slot.as_ref().is_none_or(|sl| sl.seq != f.seq) {
            return reply(out, Reply::new(f.kind, Status::Busy, vec![])); // a firmware update runs
        }
        // slot rules first: a retransmission must get the stored outcome (SPEC 6.2)
        if let Some(slot) = &self.slot {
            if slot.seq == f.seq {
                if slot.crc_p != crc_p {
                    return reply(out, Reply::new(f.kind, Status::SeqReuse, vec![]));
                }
                match &slot.state {
                    SlotState::Running { .. } => return reply(out, Reply::new(f.kind, Status::InProgress, vec![])),
                    SlotState::Done { status, data } => {
                        let mut r = Reply::new(f.kind, *status, data.clone());
                        r.duplicate = true;
                        return reply(out, r);
                    }
                }
            }
            if matches!(slot.state, SlotState::Running { .. }) {
                return reply(out, Reply::new(f.kind, Status::Busy, vec![]));
            }
        }
        // a new image takes only the host's check until OTA_COMMIT (SPEC 16 M12)
        if self.pending_verify.is_some() && !no_effect(&cmd) {
            return reply(out, Reply::new(f.kind, Status::OtaFailed, vec![8]));
        }
        if !self.armed {
            return reply(out, Reply::new(f.kind, Status::Disarmed, vec![]));
        }
        if !self.usb_ready() {
            return reply(out, Reply::new(f.kind, Status::UsbNotReady, vec![]));
        }
        // conflicts with held state (SPEC 5.6)
        let kbd_held = self.mods != 0 || self.keys.iter().any(|&k| k != 0);
        let conflict = match &cmd {
            Command::Click { button, .. } | Command::Drag { button, .. } => self.buttons & (1 << (button - 1)) != 0,
            Command::Tap { .. } | Command::Type { .. } => kbd_held,
            _ => false,
        };
        if conflict {
            return reply(out, Reply::new(f.kind, Status::BadArgs, vec![]));
        }

        // start: state changes visible to the OS at the beginning of the action
        match &cmd {
            Command::Buttons { mask } => self.buttons = *mask,
            Command::Keys { mods, keys } => {
                self.mods = *mods;
                self.keys = *keys;
            }
            Command::Drag { button, .. } => self.buttons |= 1 << (button - 1),
            _ => {}
        }
        self.set_held_state(now);
        let duration = cmd.estimated_ms();
        self.slot = Some(Slot {
            seq: f.seq,
            crc_p,
            session: s,
            state: SlotState::Running { cmd, started: now, duration },
        });
    }

    /// How long ago (ms) the running action finished, if it has.
    fn action_overdue(&self, now: u32) -> Option<u32> {
        match &self.slot {
            Some(Slot { state: SlotState::Running { started, duration, .. }, .. }) => {
                now.wrapping_sub(*started).checked_sub(*duration)
            }
            _ => None,
        }
    }

    /// How long ago the watchdog deadline passed, if it applies (held input or running action).
    fn watchdog_overdue(&self, now: u32) -> Option<u32> {
        if !self.session_active || !(self.held() || self.running()) {
            return None;
        }
        now.wrapping_sub(self.last_rx).checked_sub(self.wd_ms as u32)
    }

    fn max_hold_overdue(&self, now: u32) -> Option<u32> {
        self.longest_hold(now)?.checked_sub(self.max_hold_ms)
    }

    fn complete_action(&mut self, out: &mut Vec<Frame>) {
        let Some(slot) = self.slot.as_mut() else { return };
        let SlotState::Running { cmd, .. } = &slot.state else { return };
        let data = match cmd {
            Command::Type { pairs, .. } => vec![pairs.len() as u8],
            _ => vec![],
        };
        let (c, seq, session) = (cmd.code(), slot.seq, slot.session);
        slot.state = SlotState::Done { status: Status::Ok, data: data.clone() };
        out.push(Reply::new(c, Status::Ok, data).to_frame(session, seq));
    }

    /// Advance time: completes the running action, runs watchdog and max hold. When time
    /// jumps past several deadlines at once, they are resolved in the order they happened
    /// (on a tie the safety deadline wins), so a test can skip time without changing outcomes.
    pub fn tick(&mut self, now: u32) -> Vec<Frame> {
        let mut out = Vec::new();
        loop {
            // (overdue_ms, priority): larger overdue = happened earlier; priority breaks ties
            let due = [
                self.watchdog_overdue(now).map(|ago| (ago, 2, 0)),
                self.max_hold_overdue(now).map(|ago| (ago, 1, 1)),
                self.action_overdue(now).map(|ago| (ago, 0, 2)),
            ];
            let Some((_, _, which)) = due.iter().flatten().max_by_key(|(ago, prio, _)| (*ago, *prio)).copied() else {
                break;
            };
            let (b, m) = (self.buttons, self.mods);
            match which {
                0 => {
                    self.cancel(now, AbortReason::Watchdog, &mut out);
                    self.release_all();
                    self.event(&mut out, Event::Watchdog { held_buttons: b, held_mods: m });
                }
                1 => {
                    // max hold also applies while another action runs: it is aborted (reason 4)
                    self.cancel(now, AbortReason::MaxHold, &mut out);
                    self.release_all();
                    self.event(&mut out, Event::MaxHold { held_buttons: b, held_mods: m });
                }
                _ => self.complete_action(&mut out),
            }
        }
        out
    }

    /// Short press of BOOT: stop + disarm.
    pub fn boot_press(&mut self, now: u32) -> Vec<Frame> {
        let mut out = Vec::new();
        self.cancel(now, AbortReason::Boot, &mut out);
        self.release_all();
        self.armed = false;
        self.event(&mut out, Event::Kill { armed: false });
        out
    }

    /// BOOT held for 2 s: physical re-arm, the only way to arm.
    pub fn boot_hold(&mut self) -> Vec<Frame> {
        let mut out = Vec::new();
        self.armed = true;
        self.event(&mut out, Event::Kill { armed: true });
        out
    }

    /// CDC port closed by the host: like a watchdog now, and the session ends.
    pub fn dtr_drop(&mut self, now: u32) -> Vec<Frame> {
        let mut out = Vec::new();
        self.cancel(now, AbortReason::NewSession, &mut out);
        self.release_all();
        self.session_active = false;
        if matches!(self.ota, Ota::Transfer { .. } | Ota::Await { .. }) {
            self.ota = Ota::Idle; // the host is gone: a transfer or a waiting update ends with it
        }
        out.clear(); // nobody is listening any more
        out
    }

    /// A transfer runs or an update waits for the gesture (a committed one restarts anyway).
    pub fn ota_pending(&self) -> bool {
        matches!(self.ota, Ota::Transfer { .. } | Ota::Await { .. })
    }

    pub fn usb_suspend(&mut self, now: u32) -> Vec<Frame> {
        let mut out = Vec::new();
        self.cancel(now, AbortReason::Usb, &mut out);
        self.release_all();
        self.usb_suspended = true;
        self.event(&mut out, Event::Usb { mounted: self.usb_mounted, suspended: true });
        out
    }

    pub fn usb_resume(&mut self) -> Vec<Frame> {
        let mut out = Vec::new();
        self.usb_suspended = false;
        self.release_all(); // first report after resume is neutral
        self.event(&mut out, Event::Usb { mounted: self.usb_mounted, suspended: false });
        out
    }

    /// Firmware restart: everything volatile is gone, a new boot id.
    /// `reset_reason` uses `esp_reset_reason_t` values.
    pub fn reboot(&mut self, boot_id: u32, reset_reason: u8) {
        // POWERON 1, EXT (RESET button) 2, SW 3, USB 11 -> armed; anything else
        // (PANIC 4, INT_WDT 5, TASK_WDT 6, WDT 7, BROWNOUT 9, ...) -> disarmed (SPEC 5.5)
        let armed_after = matches!(reset_reason, 1 | 2 | 3 | 11);
        *self = Device { armed: armed_after, reset_reason, mac: self.mac, ..Device::new(boot_id, self.session) };
    }

    pub fn status_info(&self, now: u32) -> StatusInfo {
        let (slot_seq, slot_state, slot_status) = match &self.slot {
            None => (0, 0, 0),
            Some(Slot { seq, state: SlotState::Running { .. }, .. }) => (*seq, 1, 0),
            Some(Slot { seq, state: SlotState::Done { status, .. }, .. }) => (*seq, 2, *status as u8),
        };
        StatusInfo {
            armed: self.armed,
            buttons: self.buttons,
            mods: self.mods,
            keys: self.keys,
            kbd_leds: self.kbd_leds,
            usb: self.usb_mounted as u8 | (self.usb_suspended as u8) << 1,
            slot_seq,
            slot_state,
            slot_status,
            last_evt: self.last_evt,
            uptime_ms: now,
            boot_id: self.boot_id,
            reset_reason: self.reset_reason,
        }
    }
}

/// Small host-side helper for tests: builds frames with a running seq.
/// Applies the SPEC 6.1 rule: a new action never reuses the seq of the last action.
pub struct Host {
    pub session: u16,
    pub seq: u16,
    last_action_seq: Option<u16>,
}

impl Host {
    pub fn new() -> Host {
        Host { session: 0, seq: 0, last_action_seq: None }
    }

    pub fn next(&mut self, cmd: &Command) -> Frame {
        loop {
            self.seq = self.seq.wrapping_add(1).max(1);
            if !cmd.is_action() || Some(self.seq) != self.last_action_seq {
                break;
            }
        }
        if cmd.is_action() {
            self.last_action_seq = Some(self.seq);
        }
        let session = if matches!(cmd, Command::Hello { .. }) { 0 } else { self.session };
        cmd.to_frame(session, self.seq)
    }

    /// Call with the session from an accepted HELLO reply: a new session has a new slot.
    pub fn set_session(&mut self, session: u16) {
        if session != self.session {
            self.last_action_seq = None;
        }
        self.session = session;
    }
}

impl Default for Host {
    fn default() -> Self {
        Self::new()
    }
}

/// The reports the host's check sends to a new image before OTA_COMMIT: nothing on the desktop.
fn no_effect(c: &Command) -> bool {
    match c {
        Command::MoveRel { dx: 0, dy: 0 } | Command::Buttons { mask: 0 } => true,
        Command::Keys { mods: 0, keys } => keys.iter().all(|&k| k == 0),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::code;

    fn hello() -> Command {
        Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }
    }

    fn connect(dev: &mut Device, host: &mut Host, now: u32) {
        let out = dev.receive(now, &host.next(&hello()));
        let r = out.iter().filter_map(Reply::from_frame).find(|r| r.cmd == code::HELLO).unwrap();
        assert_eq!(r.status, Status::Ok);
        host.set_session(HelloInfo::decode(&r.data).unwrap().session);
    }

    fn replies(frames: &[Frame]) -> Vec<(u8, u16, Status, bool)> {
        frames
            .iter()
            .filter_map(|f| Reply::from_frame(f).map(|r| (r.cmd, f.seq, r.status, r.duplicate)))
            .collect()
    }

    #[test]
    fn action_runs_then_replies_and_retransmission_is_deduplicated() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let click = Command::Click { button: 1, count: 1, hold_ms: 40, gap_ms: 80 };
        let f = h.next(&click);
        assert!(d.receive(10, &f).is_empty()); // accepted, running
        assert_eq!(replies(&d.receive(50, &f)), [(code::CLICK, f.seq, Status::InProgress, false)]);
        assert_eq!(replies(&d.tick(130)), [(code::CLICK, f.seq, Status::Ok, false)]);
        assert_eq!(replies(&d.receive(140, &f)), [(code::CLICK, f.seq, Status::Ok, true)]);
        // same seq, different payload
        let other = Command::Click { button: 2, count: 1, hold_ms: 40, gap_ms: 80 }.to_frame(h.session, f.seq);
        assert_eq!(replies(&d.receive(150, &other)), [(code::CLICK, f.seq, Status::SeqReuse, false)]);
        // a different action while one runs
        let a = h.next(&Command::MoveRel { dx: 1000, dy: 0 });
        d.receive(200, &a);
        let b = h.next(&Command::MoveAbs { x: 1, y: 1 });
        assert_eq!(replies(&d.receive(201, &b)), [(code::MOVE_ABS, b.seq, Status::Busy, false)]);
    }

    #[test]
    fn stale_session_does_not_feed_watchdog() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(10, &h.next(&Command::Buttons { mask: 1 }));
        d.tick(11);
        assert_eq!(d.buttons, 1);
        let stale = Command::Ping.to_frame(h.session.wrapping_add(5), 99);
        for t in [500, 1000, 1400] {
            assert_eq!(replies(&d.receive(t, &stale))[0].2, Status::StaleSession);
        }
        let out = d.tick(1600);
        assert_eq!(d.buttons, 0, "watchdog released the button");
        assert!(out.iter().any(|f| Event::from_frame(f) == Some(Event::Watchdog { held_buttons: 1, held_mods: 0 })));
    }

    #[test]
    fn ping_keeps_watchdog_quiet_and_max_hold_releases() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Keys { mods: 2, keys: [4, 0, 0, 0, 0, 0] }));
        d.tick(1);
        let mut t = 0;
        while t < 31_000 {
            t += 375;
            d.receive(t, &h.next(&Command::Ping));
            let out = d.tick(t);
            if !out.is_empty() {
                assert_eq!(Event::from_frame(&out[0]), Some(Event::MaxHold { held_buttons: 0, held_mods: 2 }));
                assert!(t >= 30_000);
                assert_eq!((d.mods, d.keys), (0, [0; 6]));
                return;
            }
        }
        panic!("max hold never fired");
    }

    #[test]
    fn abort_mid_type_reports_done_and_neutral_before_reply() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let t = h.next(&Command::Type { per_key_ms: 10, pairs: vec![(0, 4); 20] });
        d.receive(0, &t);
        let neutral_before = d.neutral_count;
        let out = d.receive(55, &h.next(&Command::Abort));
        assert_eq!(d.neutral_count, neutral_before + 2); // cancel + explicit release
        let r = Reply::from_frame(&out[0]).unwrap();
        assert_eq!((r.cmd, r.status, r.data.clone()), (code::TYPE, Status::Aborted, vec![AbortReason::AbortCmd as u8, 5]));
        assert_eq!(Reply::from_frame(&out[1]).unwrap().cmd, code::ABORT);
        // retransmission of the aborted TYPE gets the stored outcome, never runs again
        let again = replies(&d.receive(60, &t));
        assert_eq!(again, [(code::TYPE, t.seq, Status::Aborted, true)]);
    }

    #[test]
    fn usb_suspend_keeps_result_in_slot() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let drag = h.next(&Command::Drag { button: 1, x0: 0, y0: 0, x1: 9, y1: 9, steps: 5, duration_ms: 300, pre_ms: 0, post_ms: 0 });
        d.receive(0, &drag);
        d.usb_suspend(100);
        d.usb_resume();
        assert_eq!(d.buttons, 0);
        assert_eq!(replies(&d.receive(200, &drag)), [(code::DRAG, drag.seq, Status::Aborted, true)]);
    }

    #[test]
    fn new_hello_cancels_old_session_and_clears_slot() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let old_session = h.session;
        let rel = h.next(&Command::MoveRel { dx: 2000, dy: 0 });
        d.receive(0, &rel);
        let out = d.receive(5, &h.next(&hello()));
        let r = replies(&out);
        assert_eq!(r[0], (code::MOVE_REL, rel.seq, Status::Aborted, false), "old action: ABORTED first");
        assert_eq!(Reply::from_frame(&out[0]).unwrap().data, vec![AbortReason::NewSession as u8]);
        assert_eq!(out[0].session, old_session);
        let hello_reply = out.iter().filter_map(Reply::from_frame).find(|r| r.cmd == code::HELLO).unwrap();
        h.set_session(HelloInfo::decode(&hello_reply.data).unwrap().session);
        assert_ne!(h.session, old_session);
        assert!(d.tick(1000).is_empty(), "old action never completes into the new session");
        let late = Command::MoveRel { dx: 2000, dy: 0 }.to_frame(old_session, rel.seq);
        assert_eq!(replies(&d.receive(1001, &late))[0].2, Status::StaleSession);
    }

    #[test]
    fn boot_disarms_and_only_physical_hold_arms() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Buttons { mask: 1 }));
        d.tick(1);
        let out = d.boot_press(10);
        assert_eq!(d.buttons, 0);
        assert!(out.iter().any(|f| Event::from_frame(f) == Some(Event::Kill { armed: false })));
        let m = h.next(&Command::MoveAbs { x: 5, y: 5 });
        assert_eq!(replies(&d.receive(20, &m))[0].2, Status::Disarmed);
        connect(&mut d, &mut h, 30); // a new HELLO does not re-arm
        assert!(!d.armed);
        d.boot_hold();
        let m = h.next(&Command::MoveAbs { x: 5, y: 5 });
        assert!(d.receive(40, &m).is_empty());
    }

    #[test]
    fn conflicts_with_held_state() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Buttons { mask: 1 }));
        d.tick(1);
        let c = h.next(&Command::Click { button: 1, count: 1, hold_ms: 10, gap_ms: 10 });
        assert_eq!(replies(&d.receive(2, &c))[0].2, Status::BadArgs);
        let c2 = h.next(&Command::Click { button: 2, count: 1, hold_ms: 10, gap_ms: 10 });
        assert!(d.receive(3, &c2).is_empty(), "other button is fine");
    }

    #[test]
    fn rejected_hello_does_not_feed_watchdog() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Buttons { mask: 1 }));
        d.tick(1);
        let bad_hello = Frame::new(code::HELLO, 0, 77, vec![2, 2, 0xF3, 0x01, 0]); // wd_ms 499
        for t in [500, 1000, 1400] {
            assert_eq!(replies(&d.receive(t, &bad_hello))[0].2, Status::BadArgs);
        }
        d.tick(1600);
        assert_eq!(d.buttons, 0, "watchdog must fire despite rejected HELLOs");
    }

    #[test]
    fn max_hold_aborts_a_running_action() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Buttons { mask: 1 }));
        d.tick(1);
        let mut click = None;
        let mut t = 0;
        while t < 31_000 {
            t += 375;
            d.receive(t, &h.next(&Command::Ping));
            if click.is_none() && t >= 29_000 {
                let f = h.next(&Command::Click { button: 2, count: 3, hold_ms: 2000, gap_ms: 2000 });
                assert!(d.receive(t, &f).is_empty());
                click = Some(f);
            }
            let out = d.tick(t);
            if !out.is_empty() {
                let r = Reply::from_frame(&out[0]).unwrap();
                assert_eq!((r.cmd, r.status, r.data[0]), (code::CLICK, Status::Aborted, AbortReason::MaxHold as u8));
                assert!(out.iter().any(|f| Event::from_frame(f) == Some(Event::MaxHold { held_buttons: 1, held_mods: 0 })));
                assert_eq!(d.buttons, 0);
                assert!((30_000..30_400).contains(&t));
                return;
            }
        }
        panic!("max hold never fired");
    }

    #[test]
    fn host_skips_last_action_seq_after_wrap() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let a = h.next(&Command::MoveAbs { x: 1, y: 1 });
        d.receive(0, &a);
        d.tick(1);
        h.seq = a.seq - 1; // as if ~65k PINGs wrapped the counter right before the old action seq
        let b = h.next(&Command::MoveAbs { x: 2, y: 2 });
        assert_ne!(b.seq, a.seq);
        assert!(d.receive(2, &b).is_empty(), "executed, not a DUPLICATE/SEQ_REUSE");
    }

    #[test]
    fn max_hold_counts_from_oldest_input_still_held() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        d.receive(0, &h.next(&Command::Buttons { mask: 1 }));
        let mut t = 0;
        let mut fired_at = None;
        while t < 52_000 && fired_at.is_none() {
            t += 375;
            if (20_000..20_375).contains(&t) {
                d.receive(t, &h.next(&Command::Buttons { mask: 2 })); // left up, right down
            } else {
                d.receive(t, &h.next(&Command::Ping));
            }
            if d.tick(t).iter().any(|f| matches!(Event::from_frame(f), Some(Event::MaxHold { .. }))) {
                fired_at = Some(t);
            }
        }
        let fired_at = fired_at.expect("max hold never fired");
        assert!(fired_at >= 20_000 + 30_000, "fired at {fired_at}, right button was pressed at ~20 s");
    }

    #[test]
    fn timers_survive_u32_wraparound() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        let t0 = u32::MAX - 100;
        connect(&mut d, &mut h, t0);
        let c = h.next(&Command::Click { button: 1, count: 1, hold_ms: 40, gap_ms: 80 });
        assert!(d.receive(t0, &c).is_empty());
        assert!(d.tick(t0.wrapping_add(50)).is_empty(), "not done after 50 ms");
        assert_eq!(replies(&d.tick(t0.wrapping_add(130))), [(code::CLICK, c.seq, Status::Ok, false)]);
        d.receive(t0.wrapping_add(200), &h.next(&Command::Buttons { mask: 1 }));
        d.tick(t0.wrapping_add(1699)); // last frame at +200, wd 1500 ms
        assert_eq!(d.buttons, 1, "watchdog not due yet");
        d.tick(t0.wrapping_add(1700));
        assert_eq!(d.buttons, 0, "watchdog fired across the wrap");
    }

    #[test]
    fn rejected_hello_keeps_last_action_seq() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let a = h.next(&Command::MoveAbs { x: 1, y: 1 });
        d.receive(0, &a);
        d.tick(1);
        // HELLO with wd_ms 16 is rejected: the host stays in its session and slot
        let bad = h.next(&Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 16, flags: 0 });
        assert_eq!(replies(&d.receive(2, &bad))[0].2, Status::BadArgs);
        h.seq = a.seq - 1;
        let b = h.next(&Command::MoveAbs { x: 2, y: 2 });
        assert_ne!(b.seq, a.seq);
        assert!(d.receive(3, &b).is_empty());
    }

    #[test]
    fn time_jump_resolves_watchdog_before_a_later_completion() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let c = h.next(&Command::Click { button: 1, count: 3, hold_ms: 2000, gap_ms: 2000 });
        d.receive(0, &c);
        let out = d.tick(12_000); // no PING at all: the watchdog (1500 ms) comes first
        let r = Reply::from_frame(&out[0]).unwrap();
        assert_eq!((r.status, r.data[0]), (Status::Aborted, AbortReason::Watchdog as u8));
        assert!(out.iter().any(|f| matches!(Event::from_frame(f), Some(Event::Watchdog { .. }))));
    }

    #[test]
    fn time_jump_resolves_completion_before_a_later_watchdog() {
        let (mut d, mut h) = (Device::new(1, 100), Host::new());
        connect(&mut d, &mut h, 0);
        let k = h.next(&Command::Keys { mods: 0x02, keys: [4, 0, 0, 0, 0, 0] });
        d.receive(0, &k);
        let out = d.tick(5000);
        assert_eq!(Reply::from_frame(&out[0]).map(|r| r.status), Some(Status::Ok), "KEYS done at 1 ms");
        assert_eq!(Event::from_frame(&out[1]), Some(Event::Watchdog { held_buttons: 0, held_mods: 0x02 }));
        assert_eq!(d.mods, 0);
    }

    #[test]
    fn reboot_after_crash_starts_disarmed() {
        let mut d = Device::new(1, 100);
        d.reboot(2, 4); // PANIC
        assert!(!d.armed && d.boot_id == 2 && !d.session_active);
        d.reboot(3, 1); // POWERON
        assert!(d.armed);
    }
}

#[cfg(test)]
mod ota_tests {
    use super::*;

    fn frame(d: &Device, seq: u16, c: &Command) -> Frame {
        c.to_frame(d.session, seq)
    }

    fn status(out: &[Frame]) -> (Status, bool, Vec<u8>) {
        let r = out.iter().rev().find_map(Reply::from_frame).unwrap();
        (r.status, r.duplicate, r.data)
    }

    fn image() -> (Vec<u8>, [u8; 32]) {
        let mut img = vec![0xE9u8; 1000];
        let digest = [7u8; 32];
        img[1000 - 32..].copy_from_slice(&digest);
        (img, digest)
    }

    #[test]
    fn transfer_confirm_restart_commit() {
        let mut d = Device::new(1, 10);
        d.receive(0, &Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }.to_frame(0, 1));
        let (img, digest) = image();
        let out = d.receive(1, &frame(&d, 2, &Command::OtaBegin { size: img.len() as u32, sha256: digest }));
        assert_eq!(status(&out), (Status::Ok, false, OTA_SLOT.to_le_bytes().to_vec()));
        let mut seq = 3;
        for (i, c) in img.chunks(240).enumerate() {
            let f = frame(&d, seq, &Command::OtaData { offset: (i * 240) as u32, data: c.to_vec() });
            assert_eq!(status(&d.receive(2, &f)).0, Status::Ok);
            if i == 1 {
                assert_eq!(status(&d.receive(2, &f)), (Status::Ok, true, vec![]), "retransmission of the last chunk");
                let other = frame(&d, seq, &Command::OtaData { offset: 240, data: vec![0; c.len()] });
                assert_eq!(status(&d.receive(2, &other)).0, Status::BadArgs, "other bytes at the same offset");
            }
            seq += 1;
        }
        // actions wait while an update runs
        let click = frame(&d, seq, &Command::Click { button: 1, count: 1, hold_ms: 40, gap_ms: 80 });
        assert_eq!(status(&d.receive(3, &click)).0, Status::Busy);
        let end = frame(&d, seq + 1, &Command::OtaEnd);
        assert_eq!(status(&d.receive(4, &end)), (Status::Ok, false, vec![]));
        assert_eq!(status(&d.receive(4, &end)), (Status::Ok, true, vec![]), "lost OTA_END reply");
        assert_eq!(d.ota_gesture().iter().filter_map(Event::from_frame).collect::<Vec<_>>(), vec![Event::Ota { result: 1 }]);
        d.ota_restart(2);
        d.receive(5, &Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }.to_frame(0, 1));
        let wrong = frame(&d, 2, &Command::OtaCommit { digest: [9; 32] });
        assert_eq!(status(&d.receive(6, &wrong)), (Status::OtaFailed, false, vec![7]), "another image runs");
        assert!(d.pending_verify.is_some(), "not committed: a reset rolls it back");
        // until the commit the new image takes only the host's check
        let moving = Command::MoveRel { dx: 5, dy: 0 };
        assert_eq!(status(&d.receive(6, &frame(&d, 10, &moving))), (Status::OtaFailed, false, vec![8]));
        // actions reply when they end: the clock has to run
        let run = |d: &mut Device, seq: u16, c: &Command, now: u32| {
            let mut out = d.receive(now, &frame(d, seq, c));
            out.extend(d.tick(now + 100));
            status(&out).0
        };
        assert_eq!(run(&mut d, 11, &Command::MoveRel { dx: 0, dy: 0 }, 6), Status::Ok);
        assert_eq!(run(&mut d, 12, &Command::Keys { mods: 0, keys: [0; 6] }, 200), Status::Ok);
        let mut rolled = Device::new(1, 10);
        rolled.pending_verify = d.pending_verify;
        rolled.reset(3);
        rolled.receive(7, &Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }.to_frame(0, 1));
        let after = frame(&rolled, 2, &Command::OtaCommit { digest });
        assert_eq!(status(&rolled.receive(8, &after)), (Status::OtaFailed, false, vec![6]), "rolled back: nothing to commit");
        let commit = frame(&d, 3, &Command::OtaCommit { digest });
        assert_eq!(status(&d.receive(6, &commit)), (Status::Ok, false, digest.to_vec()));
        assert_eq!(status(&d.receive(6, &commit)), (Status::Ok, true, digest.to_vec()), "lost OTA_COMMIT reply");
        assert_eq!(status(&d.receive(6, &frame(&d, 4, &Command::OtaCommit { digest }))), (Status::OtaFailed, false, vec![6]));
        assert_eq!(run(&mut d, 13, &moving, 400), Status::Ok, "committed: input works");
    }

    #[test]
    fn bad_digest_single_press_and_disarmed() {
        let mut d = Device::new(1, 10);
        d.receive(0, &Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }.to_frame(0, 1));
        let (img, _) = image();
        d.receive(1, &frame(&d, 2, &Command::OtaBegin { size: img.len() as u32, sha256: [1; 32] }));
        for (i, c) in img.chunks(240).enumerate() {
            d.receive(2, &frame(&d, 3 + i as u16, &Command::OtaData { offset: (i * 240) as u32, data: c.to_vec() }));
        }
        assert_eq!(status(&d.receive(3, &frame(&d, 20, &Command::OtaEnd))), (Status::OtaFailed, false, vec![3]));
        let (img, digest) = image();
        d.receive(4, &frame(&d, 21, &Command::OtaBegin { size: img.len() as u32, sha256: digest }));
        for (i, c) in img.chunks(240).enumerate() {
            d.receive(5, &frame(&d, 22 + i as u16, &Command::OtaData { offset: (i * 240) as u32, data: c.to_vec() }));
        }
        d.receive(6, &frame(&d, 40, &Command::OtaEnd));
        let evs: Vec<_> = d.ota_single_press().iter().filter_map(Event::from_frame).collect();
        assert_eq!(evs, vec![Event::Ota { result: 0 }]);
        let begin = frame(&d, 41, &Command::OtaBegin { size: img.len() as u32, sha256: digest });
        assert_eq!(status(&d.receive(7, &begin)).0, Status::Disarmed);
    }
}
