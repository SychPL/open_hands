//! open_hands host CLI: `mcp`, `ports`, `status`, `release`, `calibrate`, `selftest`, `install`, `uninstall`.
//! status/release/calibrate go through the running leader, or make this process a
//! temporary leader (SPEC 7.3); selftest needs the device to itself.

// ponytail: on other systems the host only lists its tools (SPEC 16 M13, step 1), so most of it is
// unused there; the Linux host (step 2) removes this
#![cfg_attr(not(windows), allow(dead_code))]

mod audit;
// Windows today; on other systems stubs that refuse (src/stub/, ROADMAP: Linux host)
#[cfg_attr(not(windows), path = "stub/clip.rs")]
mod clip;
mod config;
mod device;
mod dispatch;
mod install;
#[cfg_attr(not(windows), path = "stub/keymap.rs")]
mod keymap;
#[cfg_attr(not(windows), path = "stub/leader.rs")]
mod leader;
mod mcp;
mod screen;
mod shot;
#[cfg(all(test, windows))]
mod sim;
#[cfg_attr(not(windows), path = "stub/win.rs")]
mod win;

use device::{find_port, Device, Error};
use open_hands_proto::cmd::{AbortReason, Command, Event, Reply, Status, StatusInfo};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const F24: u8 = 0x73; // harmless key for tests: no default action on Windows

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let cfg = config::get();
    if let Some(e) = config::error() {
        eprintln!("oh: {} ignored, using the defaults: {e}", config::path().display());
    }
    if cfg!(not(windows)) && !matches!(args.first().map(String::as_str), Some("mcp" | "--version" | "-V")) {
        eprintln!("oh: open_hands drives the board from Windows only for now; on this system `oh mcp` only lists its tools");
        return ExitCode::from(1);
    }
    let port = args.windows(2).find(|w| w[0] == "--port").map(|w| w[1].clone()).or_else(|| (cfg.port != "auto").then(|| cfg.port.clone()));
    let result = match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("oh {}", env!("CARGO_PKG_VERSION"));
            return ExitCode::SUCCESS;
        }
        Some("mcp") => mcp::run(port),
        Some("ports") => ports(),
        Some(c @ ("status" | "release" | "calibrate")) => mcp::cli(port, c, flag("--force")),
        Some("update-firmware") => match firmware_path(args.get(1).filter(|a| !a.starts_with("--"))) {
            Ok(p) => mcp::update_firmware(port, p),
            Err(e) => Err(Error::Io(e)),
        },
        Some(c @ ("install" | "uninstall")) => install::run(c == "uninstall", flag("--dry-run")),
        Some("selftest") if flag("--boot") => exclusive(port).and_then(|mut d| boot_test(&mut d)),
        Some("selftest") => exclusive(port).and_then(|mut d| selftest(&mut d, flag("--long"))),
        _ => {
            eprintln!(
                "usage: oh <--version | mcp | ports | status | release [--force] | calibrate | selftest [--long | --boot]                  | update-firmware [path] | install [--dry-run] | uninstall [--dry-run]> [--port COMx]"
            );
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(1)
        }
    }
}

/// The device for the self-tests, which send raw frames: only while no leader owns it.
/// The image for `update-firmware`: a .bin, a folder with firmware\open_hands.bin or
/// open_hands.bin, or by default the firmware folder next to this program (the release bundle;
/// `oh install` copies it next to the installed binary).
fn firmware_path(arg: Option<&String>) -> Result<std::path::PathBuf, String> {
    let base = match arg {
        Some(a) => std::path::PathBuf::from(a),
        None => std::env::current_exe().map_err(|e| e.to_string())?.parent().map(|p| p.to_path_buf()).unwrap_or_default(),
    };
    let candidates = if base.is_file() { vec![base.clone()] } else { vec![base.join("firmware").join("open_hands.bin"), base.join("open_hands.bin")] };
    candidates
        .into_iter()
        .find(|p| p.is_file())
        .and_then(|p| std::path::absolute(p).ok()) // the leader has another working directory
        .ok_or_else(|| format!("no firmware image at {} (give the path to open_hands.bin)", base.display()))
}

fn exclusive(port: Option<String>) -> Result<Device, Error> {
    let lock = leader::try_lock()
        .ok_or_else(|| Error::Io("an open_hands MCP server is the leader and owns the device; close its host first".into()))?;
    std::mem::forget(lock); // no leader may start while the self-test runs
    open(port)
}

fn open(port: Option<String>) -> Result<Device, Error> {
    let name = match port {
        Some(p) => p,
        None => find_port()?,
    };
    Device::open(&name)
}

fn ports() -> Result<bool, Error> {
    for p in serialport::available_ports().map_err(|e| Error::Io(e.to_string()))? {
        match p.port_type {
            serialport::SerialPortType::UsbPort(u) => {
                let mark = if (u.vid, u.pid) == (device::VID, device::PID) { "  <- open_hands" } else { "" };
                println!("{:8} {:04X}:{:04X} {}{}", p.port_name, u.vid, u.pid, u.product.unwrap_or_default(), mark);
            }
            _ => println!("{:8} (not USB)", p.port_name),
        }
    }
    Ok(true)
}

fn get_status(d: &Device) -> Result<StatusInfo, Error> {
    let r = d.call(&Command::GetStatus)?;
    StatusInfo::decode(&r.data).ok_or_else(|| Error::Io(format!("bad STATUS reply {r:?}")))
}

struct Report {
    passed: u32,
    failed: u32,
}

impl Report {
    fn check(&mut self, name: &str, ok: bool, detail: impl std::fmt::Debug) {
        if ok {
            self.passed += 1;
            println!("  ok    {name}");
        } else {
            self.failed += 1;
            println!("  FAIL  {name}: {detail:?}");
        }
    }
}

fn status_of(r: &Result<Reply, Error>) -> Option<(Status, bool, Vec<u8>)> {
    r.as_ref().ok().map(|r| (r.status, r.duplicate, r.data.clone()))
}

/// Firmware HIL self-test (SPEC 11.4 subset that needs no person): only F24 and
/// zero-length moves, so nothing on screen is clicked or moved.
fn selftest(d: &mut Device, long: bool) -> Result<bool, Error> {
    let mut t = Report { passed: 0, failed: 0 };
    let f24 = |n: usize| (0..n).map(|_| (0u8, F24)).collect::<Vec<_>>();

    println!("session");
    let h = d.hello(1500)?;
    t.check("HELLO armed, caps", h.armed && h.caps & open_hands_proto::cmd::CAPS_V1 == open_hands_proto::cmd::CAPS_V1, &h);
    let s = get_status(d)?;
    t.check("STATUS: nothing held, slot empty", s.buttons == 0 && s.mods == 0 && s.slot_state == 0, &s);
    let r = d.call(&Command::Ping);
    t.check("PING", matches!(status_of(&r), Some((Status::Ok, false, ref data)) if data.len() == 4), &r);

    println!("slot rules (SPEC 6.2)");
    let mv = Command::MoveRel { dx: 0, dy: 0 }.to_frame(d.session, 100);
    let r1 = d.call_raw(&mv);
    t.check("action OK", matches!(status_of(&r1), Some((Status::Ok, false, _))), &r1);
    let r2 = d.call_raw(&mv);
    t.check("retransmission -> stored result + DUPLICATE", matches!(status_of(&r2), Some((Status::Ok, true, _))), &r2);
    let other = Command::MoveRel { dx: 0, dy: 0 }.to_frame(d.session, 100);
    let mut other = other;
    other.payload = Command::MoveRel { dx: 1, dy: 0 }.payload();
    let r3 = d.call_raw(&other);
    t.check("same seq, other payload -> SEQ_REUSE", matches!(status_of(&r3), Some((Status::SeqReuse, _, _))), &r3);
    let bad = d.call_raw(&open_hands_proto::frame::Frame::new(0x13, d.session, 101, vec![1, 4, 40, 0, 80, 0]));
    t.check("CLICK count 4 -> BAD_ARGS", matches!(status_of(&bad), Some((Status::BadArgs, _, _))), &bad);
    let stale = d.call_raw(&Command::Ping.to_frame(d.session.wrapping_add(7), 102));
    t.check("other session -> STALE_SESSION", matches!(status_of(&stale), Some((Status::StaleSession, _, _))), &stale);

    println!("long action: IN_PROGRESS, BUSY, completion");
    let typ = Command::Type { per_key_ms: 20, pairs: f24(30) }.to_frame(d.session, 200);
    std::thread::scope(|sc| {
        let h = sc.spawn(|| d.call_raw(&typ));
        std::thread::sleep(Duration::from_millis(150));
        let busy = d.call_raw(&Command::MoveRel { dx: 0, dy: 0 }.to_frame(d.session, 201));
        t.check("another action while TYPE runs -> BUSY", matches!(status_of(&busy), Some((Status::Busy, _, _))), &busy);
        let done = h.join().unwrap();
        t.check("TYPE 30 x F24 -> OK done=30", matches!(status_of(&done), Some((Status::Ok, false, ref d)) if d == &[30]), &done);
    });

    println!("ABORT mid-action, neutral");
    let typ = Command::Type { per_key_ms: 20, pairs: f24(48) }.to_frame(d.session, 300);
    std::thread::scope(|sc| {
        let h = sc.spawn(|| d.call_raw(&typ));
        std::thread::sleep(Duration::from_millis(250));
        let ab = d.call(&Command::Abort);
        t.check("ABORT -> OK", matches!(status_of(&ab), Some((Status::Ok, _, _))), &ab);
        let r = h.join().unwrap();
        let ok = matches!(status_of(&r), Some((Status::Aborted, false, ref data))
            if data.len() == 2 && data[0] == AbortReason::AbortCmd as u8 && (5..=20).contains(&data[1]));
        t.check("TYPE -> ABORTED reason 1 with done count", ok, &r);
    });
    let s = get_status(d)?;
    t.check("after ABORT: keyboard empty", s.mods == 0 && s.keys == [0; 6], &s);

    println!("watchdog (SPEC 5.5)");
    let r = d.call(&Command::Keys { mods: 0, keys: [F24, 0, 0, 0, 0, 0] });
    t.check("KEYS F24 held", matches!(status_of(&r), Some((Status::Ok, _, _))), &r);
    d.pinging.store(false, std::sync::atomic::Ordering::Relaxed);
    let t0 = Instant::now();
    let ev = d.wait_event(Duration::from_millis(2500), |e| matches!(e, Event::Watchdog { .. }));
    let after = t0.elapsed().as_millis();
    t.check("no frames for wd_ms -> EVT_WATCHDOG", ev.is_some() && (1300..=1800).contains(&after), (ev, after));
    d.pinging.store(true, std::sync::atomic::Ordering::Relaxed);
    // the event comes when the release starts (SPEC 5.5 orders nothing): give it 300 ms
    let mut s = get_status(d)?;
    for _ in 0..30 {
        if s.keys == [0; 6] {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
        s = get_status(d)?;
    }
    t.check("watchdog released F24", s.keys == [0; 6], &s);

    println!("new HELLO cancels the running action");
    let typ = Command::Type { per_key_ms: 50, pairs: f24(40) }.to_frame(d.session, 400);
    let old_session = d.session;
    let hello = Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }.to_frame(0, 401);
    let (typ_r, hello_r) = std::thread::scope(|sc| {
        let h = sc.spawn(|| d.call_raw(&typ));
        std::thread::sleep(Duration::from_millis(300));
        let hr = d.call_raw(&hello);
        (h.join().unwrap(), hr)
    });
    let new_session = hello_r.as_ref().ok().and_then(|r| open_hands_proto::cmd::HelloInfo::decode(&r.data)).map(|h| h.session);
    t.check("HELLO during TYPE -> new session", new_session.is_some_and(|s| s != old_session), &hello_r);
    // the old TYPE ends with ABORTED reason 6 (new session) before the HELLO reply
    let ok = matches!(status_of(&typ_r), Some((Status::Aborted, false, ref data)) if data.first() == Some(&(AbortReason::NewSession as u8)));
    t.check("old action -> ABORTED reason 6 (new session)", ok, &typ_r);
    let again = d.call_raw(&typ);
    t.check("its retransmission in the old session -> STALE_SESSION, never re-run", matches!(status_of(&again), Some((Status::StaleSession, _, _))), &again);
    d.hello(1500)?;
    let s = get_status(d)?;
    t.check("after new session: slot empty, keyboard empty", s.slot_state == 0 && s.keys == [0; 6], &s);

    println!("DTR drop = host gone (SPEC 5.5)");
    let r = d.call(&Command::Keys { mods: 0, keys: [F24, 0, 0, 0, 0, 0] });
    t.check("KEYS F24 held", matches!(status_of(&r), Some((Status::Ok, _, _))), &r);
    d.set_dtr(false)?;
    std::thread::sleep(Duration::from_millis(100));
    d.set_dtr(true)?;
    std::thread::sleep(Duration::from_millis(50));
    let r = d.call(&Command::Ping);
    t.check("after DTR drop the session is gone -> STALE_SESSION", matches!(status_of(&r), Some((Status::StaleSession, _, _))), &r);
    d.hello(1500)?;
    let s = get_status(d)?;
    t.check("DTR drop released F24", s.keys == [0; 6], &s);

    if long {
        println!("max hold (30 s, SPEC 5.5)");
        let r = d.call(&Command::Keys { mods: 0, keys: [F24, 0, 0, 0, 0, 0] });
        t.check("KEYS F24 held", matches!(status_of(&r), Some((Status::Ok, _, _))), &r);
        let t0 = Instant::now();
        let ev = d.wait_event(Duration::from_secs(35), |e| matches!(e, Event::MaxHold { .. }));
        let after = t0.elapsed().as_millis();
        t.check("EVT_MAX_HOLD after ~30 s", ev.is_some() && (29_500..=31_000).contains(&after), (ev, after));
        let s = get_status(d)?;
        t.check("max hold released F24", s.keys == [0; 6], &s);
    }

    println!("\n{} passed, {} failed", t.passed, t.failed);
    Ok(t.failed == 0)
}

/// Interactive: the emergency stop and the physical re-arm (SPEC 5.5). Needs a person.
fn boot_test(d: &mut Device) -> Result<bool, Error> {
    let mut t = Report { passed: 0, failed: 0 };
    let f24 = |n: usize| (0..n).map(|_| (0u8, F24)).collect::<Vec<_>>();
    let h = d.hello(1500)?;
    if !h.armed {
        println!(
            "Urządzenie jest rozbrojone (reset_reason {}): przytrzymaj BOOT 2 s, żeby je uzbroić, i uruchom test ponownie.",
            h.reset_reason
        );
        return Ok(false);
    }
    println!("1/2: za chwilę ruszy długie wpisywanie F24 (5 s). Wciśnij KRÓTKO przycisk BOOT w ciągu 5 s.");
    let typ = Command::Type { per_key_ms: 100, pairs: f24(48) };
    let r = d.call(&typ);
    let killed = d.wait_event(Duration::from_secs(1), |e| matches!(e, Event::Kill { armed: false }));
    let ok = matches!(status_of(&r), Some((Status::Aborted, false, ref data)) if data.first() == Some(&(AbortReason::Boot as u8)));
    t.check("BOOT: TYPE -> ABORTED reason 2", ok, &r);
    t.check("BOOT: EVT_KILL armed=0", killed.is_some(), killed);
    let s = get_status(d)?;
    t.check("BOOT: disarmed, keyboard empty", !s.armed && s.keys == [0; 6], &s);
    let m = d.call(&Command::MoveRel { dx: 0, dy: 0 });
    t.check("disarmed: action -> DISARMED", matches!(status_of(&m), Some((Status::Disarmed, _, _))), &m);
    let h2 = d.hello(1500)?;
    t.check("a new HELLO does not re-arm", !h2.armed, &h2);

    println!("2/2: PRZYTRZYMAJ BOOT przez 2 s (masz 20 s).");
    let armed = d.wait_event(Duration::from_secs(20), |e| matches!(e, Event::Kill { armed: true }));
    t.check("BOOT held 2 s: EVT_KILL armed=1", armed.is_some(), armed);
    let m = d.call(&Command::MoveRel { dx: 0, dy: 0 });
    t.check("re-armed: action -> OK", matches!(status_of(&m), Some((Status::Ok, _, _))), &m);

    println!("
{} passed, {} failed", t.passed, t.failed);
    Ok(t.failed == 0)
}
