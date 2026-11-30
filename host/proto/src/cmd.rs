//! Commands, replies and events (SPEC.md 6.2-6.4, limits from 5.6).

use crate::frame::Frame;

pub mod code {
    pub const HELLO: u8 = 0x01;
    pub const PING: u8 = 0x02;
    pub const STATUS: u8 = 0x03;
    pub const ABORT: u8 = 0x04;
    pub const RELEASE_ALL: u8 = 0x05;
    pub const MOVE_ABS: u8 = 0x10;
    pub const MOVE_REL: u8 = 0x11;
    pub const BUTTONS: u8 = 0x12;
    pub const CLICK: u8 = 0x13;
    pub const WHEEL: u8 = 0x14;
    pub const DRAG: u8 = 0x15;
    pub const KEYS: u8 = 0x20;
    pub const TAP: u8 = 0x21;
    pub const TYPE: u8 = 0x22;
    pub const CONSUMER: u8 = 0x23;
    pub const OTA_BEGIN: u8 = 0x30;
    pub const OTA_DATA: u8 = 0x31;
    pub const OTA_END: u8 = 0x32;
    pub const OTA_COMMIT: u8 = 0x33;
    pub const OTA_ABORT: u8 = 0x34;

    pub const REPLY: u8 = 0x80;

    pub const EVT_KILL: u8 = 0xE0;
    pub const EVT_WATCHDOG: u8 = 0xE1;
    pub const EVT_MAX_HOLD: u8 = 0xE2;
    pub const EVT_USB: u8 = 0xE3;
    pub const EVT_KBD_LEDS: u8 = 0xE4;
    pub const EVT_FAULT: u8 = 0xE5;
    pub const EVT_OTA: u8 = 0xE6;
}

/// Protocol version in HELLO (equals the frame `ver` byte).
pub const PROTO: u8 = 2;
/// `caps` bits: abs mouse, rel mouse, keyboard, h-wheel, BOOT stop.
pub const CAPS_V1: u32 = 0b11_0111;
/// `caps` bit 3: Consumer Control report and the CONSUMER command (firmware 0.3.0+).
pub const CAPS_CONSUMER: u32 = 1 << 3;
/// Highest Consumer Control usage the report descriptor declares.
pub const CONSUMER_MAX: u16 = 0x3FF;
/// `caps` bit 8: firmware update over USB, OTA_BEGIN..OTA_ABORT (firmware 0.4.0+, SPEC 16 M12).
pub const CAPS_OTA: u32 = 1 << 8;
/// Largest OTA_DATA chunk: offset u32 + data fits the 248-byte payload.
pub const OTA_CHUNK_MAX: usize = 240;
pub const TYPE_MAX_PAIRS: usize = 48;
pub const HID_MAX: u16 = 32767;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Status {
    Ok = 0x00,
    InProgress = 0x02,
    Busy = 0x10,
    Disarmed = 0x11,
    Aborted = 0x12,
    BadArgs = 0x13,
    UnknownCmd = 0x14,
    UsbNotReady = 0x16,
    StaleSession = 0x18,
    SeqReuse = 0x19,
    Fault = 0x1A,
    OtaFailed = 0x1B,
}

impl Status {
    pub fn from_u8(v: u8) -> Option<Status> {
        use Status::*;
        Some(match v {
            0x00 => Ok,
            0x02 => InProgress,
            0x10 => Busy,
            0x11 => Disarmed,
            0x12 => Aborted,
            0x13 => BadArgs,
            0x14 => UnknownCmd,
            0x16 => UsbNotReady,
            0x18 => StaleSession,
            0x19 => SeqReuse,
            0x1A => Fault,
            0x1B => OtaFailed,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum AbortReason {
    AbortCmd = 1,
    Boot = 2,
    Watchdog = 3,
    MaxHold = 4,
    Usb = 5,
    NewSession = 6,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Hello { proto_min: u8, proto_max: u8, wd_ms: u16, flags: u8 },
    Ping,
    GetStatus,
    Abort,
    ReleaseAll,
    MoveAbs { x: u16, y: u16 },
    MoveRel { dx: i16, dy: i16 },
    Buttons { mask: u8 },
    Click { button: u8, count: u8, hold_ms: u16, gap_ms: u16 },
    Wheel { v: i8, h: i8, count: u8, interval_ms: u16 },
    Drag { button: u8, x0: u16, y0: u16, x1: u16, y1: u16, steps: u16, duration_ms: u16, pre_ms: u16, post_ms: u16 },
    Keys { mods: u8, keys: [u8; 6] },
    Tap { mods: u8, key: u8, hold_ms: u16 },
    Type { per_key_ms: u16, pairs: Vec<(u8, u8)> },
    Consumer { usage: u16, count: u8, hold_ms: u16 },
    OtaBegin { size: u32, sha256: [u8; 32] },
    OtaData { offset: u32, data: Vec<u8> },
    OtaEnd,
    OtaCommit { digest: [u8; 32] },
    OtaAbort,
}

struct Reader<'a> {
    p: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> u8 {
        let v = self.p[self.i];
        self.i += 1;
        v
    }
    fn i8(&mut self) -> i8 {
        self.u8() as i8
    }
    fn u16(&mut self) -> u16 {
        let v = u16::from_le_bytes([self.p[self.i], self.p[self.i + 1]]);
        self.i += 2;
        v
    }
    fn i16(&mut self) -> i16 {
        self.u16() as i16
    }
    fn u32(&mut self) -> u32 {
        let v = u32::from_le_bytes(self.p[self.i..self.i + 4].try_into().unwrap());
        self.i += 4;
        v
    }
}

fn check(ok: bool) -> Result<(), Status> {
    if ok {
        Ok(())
    } else {
        Err(Status::BadArgs)
    }
}

/// Exact request payload length for fixed-size commands; TYPE is 3 + 2n, OTA_DATA 5..=244.
pub fn payload_len(cmd: u8) -> Option<usize> {
    Some(match cmd {
        code::HELLO => 5,
        code::PING | code::STATUS | code::ABORT | code::RELEASE_ALL => 0,
        code::MOVE_ABS | code::MOVE_REL => 4,
        code::BUTTONS => 1,
        code::CLICK => 6,
        code::WHEEL => 5,
        code::DRAG => 17,
        code::KEYS => 7,
        code::TAP => 4,
        code::TYPE => 3, // minimum; checked against n in parse
        code::CONSUMER => 5,
        code::OTA_BEGIN => 36,
        code::OTA_DATA => 5, // minimum; up to 4 + OTA_CHUNK_MAX
        code::OTA_COMMIT => 32,
        code::OTA_END | code::OTA_ABORT => 0,
        _ => return None,
    })
}

pub fn is_action(cmd: u8) -> bool {
    (code::MOVE_ABS..=code::DRAG).contains(&cmd) || (code::KEYS..=code::CONSUMER).contains(&cmd)
}

impl Command {
    pub fn code(&self) -> u8 {
        use Command::*;
        match self {
            Hello { .. } => code::HELLO,
            Ping => code::PING,
            GetStatus => code::STATUS,
            Abort => code::ABORT,
            ReleaseAll => code::RELEASE_ALL,
            MoveAbs { .. } => code::MOVE_ABS,
            MoveRel { .. } => code::MOVE_REL,
            Buttons { .. } => code::BUTTONS,
            Click { .. } => code::CLICK,
            Wheel { .. } => code::WHEEL,
            Drag { .. } => code::DRAG,
            Keys { .. } => code::KEYS,
            Tap { .. } => code::TAP,
            Type { .. } => code::TYPE,
            Consumer { .. } => code::CONSUMER,
            OtaBegin { .. } => code::OTA_BEGIN,
            OtaData { .. } => code::OTA_DATA,
            OtaEnd => code::OTA_END,
            OtaCommit { .. } => code::OTA_COMMIT,
            OtaAbort => code::OTA_ABORT,
        }
    }

    pub fn is_action(&self) -> bool {
        is_action(self.code())
    }

    /// Parse and validate a request payload. `UnknownCmd` for an unknown code,
    /// `BadArgs` for a wrong length or a value outside the SPEC 5.6 limits.
    pub fn parse(cmd: u8, p: &[u8]) -> Result<Command, Status> {
        let want = payload_len(cmd).ok_or(Status::UnknownCmd)?;
        if cmd == code::TYPE {
            check(p.len() >= 3 && p.len() == 3 + 2 * p[2] as usize)?;
        } else if cmd == code::OTA_DATA {
            check((5..=4 + OTA_CHUNK_MAX).contains(&p.len()))?;
        } else {
            check(p.len() == want)?;
        }
        let mut r = Reader { p, i: 0 };
        let c = match cmd {
            code::HELLO => {
                let (proto_min, proto_max, wd_ms, flags) = (r.u8(), r.u8(), r.u16(), r.u8());
                check(proto_min <= proto_max && (500..=10_000).contains(&wd_ms))?;
                Command::Hello { proto_min, proto_max, wd_ms, flags }
            }
            code::PING => Command::Ping,
            code::STATUS => Command::GetStatus,
            code::ABORT => Command::Abort,
            code::RELEASE_ALL => Command::ReleaseAll,
            code::MOVE_ABS => {
                let (x, y) = (r.u16(), r.u16());
                check(x <= HID_MAX && y <= HID_MAX)?;
                Command::MoveAbs { x, y }
            }
            code::MOVE_REL => {
                let (dx, dy) = (r.i16(), r.i16());
                check(dx != i16::MIN && dy != i16::MIN)?;
                Command::MoveRel { dx, dy }
            }
            code::BUTTONS => {
                let mask = r.u8();
                check(mask <= 0x1F)?;
                Command::Buttons { mask }
            }
            code::CLICK => {
                let (button, count, hold_ms, gap_ms) = (r.u8(), r.u8(), r.u16(), r.u16());
                check((1..=5).contains(&button) && (1..=3).contains(&count))?;
                check((1..=2000).contains(&hold_ms) && (1..=2000).contains(&gap_ms))?;
                Command::Click { button, count, hold_ms, gap_ms }
            }
            code::WHEEL => {
                let (v, h, count, interval_ms) = (r.i8(), r.i8(), r.u8(), r.u16());
                check(v != i8::MIN && h != i8::MIN)?;
                check((1..=50).contains(&count) && (1..=1000).contains(&interval_ms))?;
                Command::Wheel { v, h, count, interval_ms }
            }
            code::DRAG => {
                let button = r.u8();
                let (x0, y0, x1, y1) = (r.u16(), r.u16(), r.u16(), r.u16());
                let (steps, duration_ms, pre_ms, post_ms) = (r.u16(), r.u16(), r.u16(), r.u16());
                check((1..=5).contains(&button))?;
                check([x0, y0, x1, y1].iter().all(|&v| v <= HID_MAX))?;
                check((1..=1000).contains(&steps) && duration_ms <= 10_000 && pre_ms <= 2000 && post_ms <= 2000)?;
                Command::Drag { button, x0, y0, x1, y1, steps, duration_ms, pre_ms, post_ms }
            }
            code::KEYS => {
                let mods = r.u8();
                let mut keys = [0u8; 6];
                keys.iter_mut().for_each(|k| *k = r.u8());
                Command::Keys { mods, keys }
            }
            code::TAP => {
                let (mods, key, hold_ms) = (r.u8(), r.u8(), r.u16());
                check((1..=2000).contains(&hold_ms))?;
                Command::Tap { mods, key, hold_ms }
            }
            code::TYPE => {
                let (per_key_ms, n) = (r.u16(), r.u8() as usize);
                check((2..=200).contains(&per_key_ms) && (1..=TYPE_MAX_PAIRS).contains(&n))?;
                let pairs = (0..n).map(|_| (r.u8(), r.u8())).collect();
                Command::Type { per_key_ms, pairs }
            }
            code::CONSUMER => {
                let (usage, count, hold_ms) = (r.u16(), r.u8(), r.u16());
                check((1..=CONSUMER_MAX).contains(&usage) && (1..=50).contains(&count) && (1..=2000).contains(&hold_ms))?;
                Command::Consumer { usage, count, hold_ms }
            }
            code::OTA_BEGIN => {
                let size = r.u32();
                check(size >= 1)?;
                Command::OtaBegin { size, sha256: p[4..36].try_into().unwrap() }
            }
            code::OTA_DATA => Command::OtaData { offset: r.u32(), data: p[4..].to_vec() },
            code::OTA_END => Command::OtaEnd,
            code::OTA_COMMIT => Command::OtaCommit { digest: p.try_into().unwrap() },
            code::OTA_ABORT => Command::OtaAbort,
            _ => return Err(Status::UnknownCmd),
        };
        Ok(c)
    }

    pub fn payload(&self) -> Vec<u8> {
        use Command::*;
        let mut b = Vec::new();
        let w16 = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_le_bytes());
        match self {
            Hello { proto_min, proto_max, wd_ms, flags } => {
                b.extend([*proto_min, *proto_max]);
                w16(&mut b, *wd_ms);
                b.push(*flags);
            }
            Ping | GetStatus | Abort | ReleaseAll => {}
            MoveAbs { x, y } => {
                w16(&mut b, *x);
                w16(&mut b, *y);
            }
            MoveRel { dx, dy } => {
                w16(&mut b, *dx as u16);
                w16(&mut b, *dy as u16);
            }
            Buttons { mask } => b.push(*mask),
            Click { button, count, hold_ms, gap_ms } => {
                b.extend([*button, *count]);
                w16(&mut b, *hold_ms);
                w16(&mut b, *gap_ms);
            }
            Wheel { v, h, count, interval_ms } => {
                b.extend([*v as u8, *h as u8, *count]);
                w16(&mut b, *interval_ms);
            }
            Drag { button, x0, y0, x1, y1, steps, duration_ms, pre_ms, post_ms } => {
                b.push(*button);
                for v in [*x0, *y0, *x1, *y1, *steps, *duration_ms, *pre_ms, *post_ms] {
                    w16(&mut b, v);
                }
            }
            Keys { mods, keys } => {
                b.push(*mods);
                b.extend_from_slice(keys);
            }
            Tap { mods, key, hold_ms } => {
                b.extend([*mods, *key]);
                w16(&mut b, *hold_ms);
            }
            Type { per_key_ms, pairs } => {
                w16(&mut b, *per_key_ms);
                b.push(pairs.len() as u8);
                for (m, k) in pairs {
                    b.extend([*m, *k]);
                }
            }
            Consumer { usage, count, hold_ms } => {
                w16(&mut b, *usage);
                b.push(*count);
                w16(&mut b, *hold_ms);
            }
            OtaBegin { size, sha256 } => {
                b.extend_from_slice(&size.to_le_bytes());
                b.extend_from_slice(sha256);
            }
            OtaData { offset, data } => {
                b.extend_from_slice(&offset.to_le_bytes());
                b.extend_from_slice(data);
            }
            OtaCommit { digest } => b.extend_from_slice(digest),
            OtaEnd | OtaAbort => {}
        }
        b
    }

    pub fn to_frame(&self, session: u16, seq: u16) -> Frame {
        Frame::new(self.code(), session, seq, self.payload())
    }

    /// Firmware-side duration of an action in ms (host uses it for timeouts, SPEC 6.5).
    pub fn estimated_ms(&self) -> u32 {
        use Command::*;
        match self {
            MoveAbs { .. } | Buttons { .. } | Keys { .. } => 1,
            MoveRel { dx, dy } => {
                let m = dx.unsigned_abs().max(dy.unsigned_abs()) as u32;
                m.div_ceil(127).max(1) * 8
            }
            Click { count, hold_ms, gap_ms, .. } => *count as u32 * (*hold_ms as u32 + *gap_ms as u32),
            Wheel { count, interval_ms, .. } => *count as u32 * *interval_ms as u32,
            Drag { duration_ms, pre_ms, post_ms, .. } => *pre_ms as u32 + *duration_ms as u32 + *post_ms as u32,
            Tap { hold_ms, .. } => *hold_ms as u32,
            Type { per_key_ms, pairs } => pairs.len() as u32 * *per_key_ms as u32,
            Consumer { count, hold_ms, .. } => *count as u32 * 2 * *hold_ms as u32,
            // flash work: a sector erase within a chunk, the image check in OTA_END (SPEC 16 M12)
            OtaBegin { .. } | OtaData { .. } | OtaCommit { .. } | OtaAbort => 500,
            OtaEnd => 1000,
            Hello { .. } | Ping | GetStatus | Abort | ReleaseAll => 0,
        }
    }

    /// Canonical text form; the C++ side prints the same string for the same fields
    /// (cross-language check in testvectors).
    pub fn describe(&self) -> String {
        use Command::*;
        match self {
            Hello { proto_min, proto_max, wd_ms, flags } => {
                format!("hello min={proto_min} max={proto_max} wd={wd_ms} flags={flags}")
            }
            Ping => "ping".into(),
            GetStatus => "status".into(),
            Abort => "abort".into(),
            ReleaseAll => "release_all".into(),
            MoveAbs { x, y } => format!("move_abs x={x} y={y}"),
            MoveRel { dx, dy } => format!("move_rel dx={dx} dy={dy}"),
            Buttons { mask } => format!("buttons mask={mask}"),
            Click { button, count, hold_ms, gap_ms } => {
                format!("click button={button} count={count} hold={hold_ms} gap={gap_ms}")
            }
            Wheel { v, h, count, interval_ms } => format!("wheel v={v} h={h} count={count} interval={interval_ms}"),
            Drag { button, x0, y0, x1, y1, steps, duration_ms, pre_ms, post_ms } => format!(
                "drag button={button} x0={x0} y0={y0} x1={x1} y1={y1} steps={steps} duration={duration_ms} pre={pre_ms} post={post_ms}"
            ),
            Keys { mods, keys } => format!(
                "keys mods={mods} keys={}",
                keys.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(",")
            ),
            Tap { mods, key, hold_ms } => format!("tap mods={mods} key={key} hold={hold_ms}"),
            Type { per_key_ms, pairs } => format!(
                "type per_key={per_key_ms} n={} pairs={}",
                pairs.len(),
                pairs.iter().map(|(m, k)| format!("{m}:{k}")).collect::<Vec<_>>().join(",")
            ),
            Consumer { usage, count, hold_ms } => format!("consumer usage={usage} count={count} hold={hold_ms}"),
            OtaBegin { size, sha256 } => format!("ota_begin size={size} digest={}", hex(sha256)),
            OtaData { offset, data } => format!("ota_data offset={offset} n={}", data.len()),
            OtaEnd => "ota_end".into(),
            OtaCommit { digest } => format!("ota_commit digest={}", hex(digest)),
            OtaAbort => "ota_abort".into(),
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Reply payload: `status u8, flags u8 (b0 DUPLICATE)` + command data (SPEC 6.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    pub cmd: u8,
    pub status: Status,
    pub duplicate: bool,
    pub data: Vec<u8>,
}

pub const FLAG_DUPLICATE: u8 = 0x01;

impl Reply {
    pub fn new(cmd: u8, status: Status, data: Vec<u8>) -> Self {
        Reply { cmd, status, duplicate: false, data }
    }

    pub fn to_frame(&self, session: u16, seq: u16) -> Frame {
        let mut p = vec![self.status as u8, if self.duplicate { FLAG_DUPLICATE } else { 0 }];
        p.extend_from_slice(&self.data);
        Frame::new(code::REPLY | self.cmd, session, seq, p)
    }

    pub fn from_frame(f: &Frame) -> Option<Reply> {
        // replies are 0x80|cmd (0x80..=0xDF), events start at 0xE0
        if !(code::REPLY..code::EVT_KILL).contains(&f.kind) || f.payload.len() < 2 {
            return None;
        }
        Some(Reply {
            cmd: f.kind & 0x7F,
            status: Status::from_u8(f.payload[0])?,
            duplicate: f.payload[1] & FLAG_DUPLICATE != 0,
            data: f.payload[2..].to_vec(),
        })
    }
}

/// HELLO reply data (24 bytes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HelloInfo {
    pub proto: u8,
    pub fw: [u8; 3],
    pub caps: u32,
    pub mac: [u8; 6],
    pub max_payload: u16,
    pub armed: bool,
    pub boot_id: u32,
    pub session: u16,
    pub reset_reason: u8,
}

impl HelloInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![self.proto];
        b.extend_from_slice(&self.fw);
        b.extend_from_slice(&self.caps.to_le_bytes());
        b.extend_from_slice(&self.mac);
        b.extend_from_slice(&self.max_payload.to_le_bytes());
        b.push(self.armed as u8);
        b.extend_from_slice(&self.boot_id.to_le_bytes());
        b.extend_from_slice(&self.session.to_le_bytes());
        b.push(self.reset_reason);
        b
    }

    pub fn decode(d: &[u8]) -> Option<HelloInfo> {
        if d.len() != 24 {
            return None;
        }
        Some(HelloInfo {
            proto: d[0],
            fw: [d[1], d[2], d[3]],
            caps: u32::from_le_bytes(d[4..8].try_into().ok()?),
            mac: d[8..14].try_into().ok()?,
            max_payload: u16::from_le_bytes([d[14], d[15]]),
            armed: d[16] != 0,
            boot_id: u32::from_le_bytes(d[17..21].try_into().ok()?),
            session: u16::from_le_bytes([d[21], d[22]]),
            reset_reason: d[23],
        })
    }
}

/// STATUS reply data (25 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusInfo {
    pub armed: bool,
    pub buttons: u8,
    pub mods: u8,
    pub keys: [u8; 6],
    pub kbd_leds: u8,
    /// b0 mounted, b1 suspended
    pub usb: u8,
    pub slot_seq: u16,
    /// 0 empty, 1 running, 2 done
    pub slot_state: u8,
    pub slot_status: u8,
    pub last_evt: u8,
    pub uptime_ms: u32,
    pub boot_id: u32,
    pub reset_reason: u8,
}

impl StatusInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut b = vec![self.armed as u8, self.buttons, self.mods];
        b.extend_from_slice(&self.keys);
        b.extend([self.kbd_leds, self.usb]);
        b.extend_from_slice(&self.slot_seq.to_le_bytes());
        b.extend([self.slot_state, self.slot_status, self.last_evt]);
        b.extend_from_slice(&self.uptime_ms.to_le_bytes());
        b.extend_from_slice(&self.boot_id.to_le_bytes());
        b.push(self.reset_reason);
        b
    }

    pub fn decode(d: &[u8]) -> Option<StatusInfo> {
        if d.len() != 25 {
            return None;
        }
        Some(StatusInfo {
            armed: d[0] != 0,
            buttons: d[1],
            mods: d[2],
            keys: d[3..9].try_into().ok()?,
            kbd_leds: d[9],
            usb: d[10],
            slot_seq: u16::from_le_bytes([d[11], d[12]]),
            slot_state: d[13],
            slot_status: d[14],
            last_evt: d[15],
            uptime_ms: u32::from_le_bytes(d[16..20].try_into().ok()?),
            boot_id: u32::from_le_bytes(d[20..24].try_into().ok()?),
            reset_reason: d[24],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Kill { armed: bool },
    Watchdog { held_buttons: u8, held_mods: u8 },
    MaxHold { held_buttons: u8, held_mods: u8 },
    Usb { mounted: bool, suspended: bool },
    KbdLeds { leds: u8 },
    Fault { code: u8 },
    /// 0: the update was dropped (cancelled, timed out, interrupted); 1: confirmed, restarting;
    /// 2: confirmed but the boot partition could not be set, dropped (SPEC 16 M12)
    Ota { result: u8 },
}

impl Event {
    pub fn kind(&self) -> u8 {
        match self {
            Event::Kill { .. } => code::EVT_KILL,
            Event::Watchdog { .. } => code::EVT_WATCHDOG,
            Event::MaxHold { .. } => code::EVT_MAX_HOLD,
            Event::Usb { .. } => code::EVT_USB,
            Event::KbdLeds { .. } => code::EVT_KBD_LEDS,
            Event::Fault { .. } => code::EVT_FAULT,
            Event::Ota { .. } => code::EVT_OTA,
        }
    }

    pub fn payload(&self) -> Vec<u8> {
        match *self {
            Event::Kill { armed } => vec![armed as u8],
            Event::Watchdog { held_buttons, held_mods } | Event::MaxHold { held_buttons, held_mods } => {
                vec![held_buttons, held_mods]
            }
            Event::Usb { mounted, suspended } => vec![mounted as u8, suspended as u8],
            Event::KbdLeds { leds } => vec![leds],
            Event::Fault { code } => vec![code],
            Event::Ota { result } => vec![result],
        }
    }

    /// Events carry seq 0 and the current session (SPEC 6.4).
    pub fn to_frame(&self, session: u16) -> Frame {
        Frame::new(self.kind(), session, 0, self.payload())
    }

    pub fn from_frame(f: &Frame) -> Option<Event> {
        let p = &f.payload;
        let len_ok = |n: usize| (p.len() == n).then_some(());
        Some(match f.kind {
            code::EVT_KILL => {
                len_ok(1)?;
                Event::Kill { armed: p[0] != 0 }
            }
            code::EVT_WATCHDOG => {
                len_ok(2)?;
                Event::Watchdog { held_buttons: p[0], held_mods: p[1] }
            }
            code::EVT_MAX_HOLD => {
                len_ok(2)?;
                Event::MaxHold { held_buttons: p[0], held_mods: p[1] }
            }
            code::EVT_USB => {
                len_ok(2)?;
                Event::Usb { mounted: p[0] != 0, suspended: p[1] != 0 }
            }
            code::EVT_KBD_LEDS => {
                len_ok(1)?;
                Event::KbdLeds { leds: p[0] }
            }
            code::EVT_FAULT => {
                len_ok(1)?;
                Event::Fault { code: p[0] }
            }
            code::EVT_OTA => {
                len_ok(1)?;
                Event::Ota { result: p[0] }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_valid() -> Vec<Command> {
        vec![
            Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 },
            Command::Ping,
            Command::GetStatus,
            Command::Abort,
            Command::ReleaseAll,
            Command::MoveAbs { x: 32767, y: 0 },
            Command::MoveRel { dx: -32767, dy: 300 },
            Command::Buttons { mask: 0x1F },
            Command::Click { button: 1, count: 2, hold_ms: 40, gap_ms: 80 },
            Command::Wheel { v: -3, h: 127, count: 5, interval_ms: 20 },
            Command::Drag { button: 1, x0: 1, y0: 2, x1: 3, y1: 4, steps: 10, duration_ms: 300, pre_ms: 50, post_ms: 50 },
            Command::Keys { mods: 0x02, keys: [4, 5, 0, 0, 0, 0] },
            Command::Tap { mods: 0x01, key: 0x06, hold_ms: 30 },
            Command::Type { per_key_ms: 12, pairs: vec![(0, 4), (2, 4), (0x40, 0x1E)] },
            Command::Consumer { usage: 0xE2, count: 2, hold_ms: 30 },
            Command::OtaBegin { size: 264_368, sha256: [0xAB; 32] },
            Command::OtaData { offset: 240, data: vec![0xE9; OTA_CHUNK_MAX] },
            Command::OtaData { offset: 0, data: vec![1] },
            Command::OtaEnd,
            Command::OtaCommit { digest: [0x5A; 32] },
            Command::OtaAbort,
        ]
    }

    #[test]
    fn roundtrip_all_commands() {
        for c in all_valid() {
            assert_eq!(Command::parse(c.code(), &c.payload()), Ok(c.clone()), "{}", c.describe());
            if c.code() != code::TYPE && c.code() != code::OTA_DATA {
                assert_eq!(Some(c.payload().len()), payload_len(c.code()));
            }
        }
    }

    #[test]
    fn rejects() {
        use Status::*;
        let bad: &[(u8, &[u8], Status)] = &[
            (0x40, &[], UnknownCmd),
            (code::PING, &[0], BadArgs),
            (code::MOVE_ABS, &[0, 0x80, 0, 0], BadArgs),     // x = 32768
            (code::MOVE_REL, &[0, 0x80, 0, 0], BadArgs),     // dx = -32768
            (code::BUTTONS, &[0x20], BadArgs),
            (code::CLICK, &[0, 1, 40, 0, 80, 0], BadArgs),   // button 0
            (code::CLICK, &[1, 4, 40, 0, 80, 0], BadArgs),   // count 4
            (code::CLICK, &[1, 1, 0, 0, 80, 0], BadArgs),    // hold 0
            (code::WHEEL, &[0x80, 0, 1, 10, 0], BadArgs),    // v = -128
            (code::WHEEL, &[1, 0, 51, 10, 0], BadArgs),      // count 51
            (code::TAP, &[0, 4, 0xD1, 0x07], BadArgs),       // hold 2001
            (code::TYPE, &[12, 0, 0], BadArgs),              // n 0
            (code::TYPE, &[12, 0, 2, 0, 4], BadArgs),        // n 2, one pair
            (code::TYPE, &[1, 0, 1, 0, 4], BadArgs),         // per_key 1
            (code::CONSUMER, &[0, 0, 1, 30, 0], BadArgs),    // usage 0
            (code::CONSUMER, &[0, 4, 1, 30, 0], BadArgs),    // usage 0x400
            (code::CONSUMER, &[0xE2, 0, 51, 30, 0], BadArgs), // count 51
            (code::CONSUMER, &[0xE2, 0, 1, 0, 0], BadArgs),  // hold 0
            (code::CONSUMER, &[0xE2, 0, 1, 30], BadArgs),    // short
            (code::OTA_DATA, &[0, 0, 0, 0], BadArgs),        // no data
            (code::OTA_BEGIN, &[0; 36], BadArgs),            // size 0
            (code::OTA_END, &[0], BadArgs),
        ];
        for (c, p, want) in bad {
            assert_eq!(Command::parse(*c, p), Err(*want), "cmd {c:#x} {p:?}");
        }
        // HELLO wd_ms 499 and 10001 rejected, 500 accepted
        assert_eq!(Command::parse(code::HELLO, &[2, 2, 0xF3, 0x01, 0]), Err(BadArgs));
        assert_eq!(Command::parse(code::HELLO, &[2, 2, 0x11, 0x27, 0]), Err(BadArgs));
        assert!(Command::parse(code::HELLO, &[2, 2, 0xF4, 0x01, 0]).is_ok());
        let n49: Vec<u8> = [12u8, 0, 49].into_iter().chain(std::iter::repeat_n(4, 98)).collect();
        assert_eq!(Command::parse(code::TYPE, &n49), Err(BadArgs));
        assert_eq!(Command::parse(code::OTA_DATA, &[0u8; 4 + OTA_CHUNK_MAX + 1]), Err(BadArgs));
    }

    #[test]
    fn estimates() {
        assert_eq!(Command::MoveRel { dx: 0, dy: 0 }.estimated_ms(), 8);
        assert_eq!(Command::MoveRel { dx: 128, dy: -10 }.estimated_ms(), 16);
        assert_eq!(Command::Click { button: 1, count: 2, hold_ms: 40, gap_ms: 80 }.estimated_ms(), 240);
        assert_eq!(Command::Type { per_key_ms: 12, pairs: vec![(0, 4); 48] }.estimated_ms(), 576);
        assert_eq!(Command::Consumer { usage: 0xE9, count: 3, hold_ms: 30 }.estimated_ms(), 180);
    }

    #[test]
    fn replies_and_events_roundtrip() {
        let r = Reply { cmd: code::TYPE, status: Status::Aborted, duplicate: true, data: vec![3, 17] };
        assert_eq!(Reply::from_frame(&r.to_frame(5, 9)), Some(r));
        let h = HelloInfo {
            proto: 2, fw: [0, 1, 0], caps: CAPS_V1, mac: [1, 2, 3, 4, 5, 6], max_payload: 248,
            armed: true, boot_id: 0xDEADBEEF, session: 77, reset_reason: 1,
        };
        assert_eq!(HelloInfo::decode(&h.encode()), Some(h));
        let s = StatusInfo {
            armed: false, buttons: 1, mods: 2, keys: [4, 0, 0, 0, 0, 0], kbd_leds: 2, usb: 1, slot_seq: 513,
            slot_state: 2, slot_status: 0x12, last_evt: 0xE1, uptime_ms: 123456, boot_id: 7, reset_reason: 4,
        };
        assert_eq!(StatusInfo::decode(&s.encode()), Some(s));
        for e in [
            Event::Kill { armed: false },
            Event::Watchdog { held_buttons: 1, held_mods: 0 },
            Event::MaxHold { held_buttons: 0, held_mods: 2 },
            Event::Usb { mounted: true, suspended: false },
            Event::KbdLeds { leds: 2 },
            Event::Fault { code: 1 },
            Event::Ota { result: 1 },
        ] {
            assert_eq!(Event::from_frame(&e.to_frame(3)), Some(e));
        }
    }
}
