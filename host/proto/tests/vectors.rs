//! Shared protocol test vectors (SPEC.md 11.1). This test renders the vectors from the
//! Rust implementation and checks that `testvectors/frames.json` and
//! `testvectors/frames_vectors.h` (used by the C++ tests) are up to date.
//! Regenerate after an intended protocol change:
//!     UPDATE_VECTORS=1 cargo test -p open-hands-proto --test vectors

use open_hands_proto::cmd::{code, Command, Event, HelloInfo, Reply, Status, StatusInfo, CAPS_V1};
use open_hands_proto::frame::{Decoder, Frame, FrameError};
use open_hands_proto::{cobs, crc::crc16};
use std::fmt::Write as _;
use std::path::PathBuf;

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

struct Vectors {
    crc: Vec<(Vec<u8>, u16)>,
    cobs: Vec<(Vec<u8>, Vec<u8>)>,
    /// name, frame, describe, estimated_ms
    requests: Vec<(String, Frame, String, u32)>,
    /// name, wire bytes, expectation ("drop:<error>" or "status:0x..")
    invalid: Vec<(String, Vec<u8>, String)>,
    /// name, frame (replies and events the firmware builds)
    outbound: Vec<(String, Frame)>,
}

fn wire_with_raw(raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; cobs::max_encoded_len(raw.len()) + 1];
    let n = cobs::encode(raw, &mut out).unwrap();
    out.truncate(n);
    out.push(0);
    out
}

fn build() -> Vectors {
    let crc = vec![
        (b"123456789".to_vec(), 0x29B1),
        (vec![], 0xFFFF),
        (vec![0x02, 0x13, 0x34, 0x12, 0xCD, 0xAB], crc16(&[0x02, 0x13, 0x34, 0x12, 0xCD, 0xAB])),
    ];
    let mut cobs_in: Vec<Vec<u8>> = vec![
        vec![],
        vec![0x00],
        vec![0x00, 0x00],
        vec![0x11, 0x22, 0x00, 0x33],
        vec![0x11, 0x00, 0x00, 0x00],
    ];
    cobs_in.push((1..=254).collect());
    cobs_in.push((1..=255).collect());
    cobs_in.push((0..256).map(|i| (i % 256) as u8).collect());
    let cobs = cobs_in
        .into_iter()
        .map(|d| {
            let mut e = vec![0u8; cobs::max_encoded_len(d.len())];
            let n = cobs::encode(&d, &mut e).unwrap();
            e.truncate(n);
            (d, e)
        })
        .collect();

    let s = 0x1234; // session used in all request vectors
    let cmds: Vec<(&str, Command)> = vec![
        ("hello", Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 }),
        ("ping", Command::Ping),
        ("status", Command::GetStatus),
        ("abort", Command::Abort),
        ("release_all", Command::ReleaseAll),
        ("move_abs", Command::MoveAbs { x: 16384, y: 32767 }),
        ("move_abs_zero", Command::MoveAbs { x: 0, y: 0 }),
        ("move_rel", Command::MoveRel { dx: -32767, dy: 300 }),
        ("buttons", Command::Buttons { mask: 0x1F }),
        ("click", Command::Click { button: 1, count: 2, hold_ms: 40, gap_ms: 80 }),
        ("wheel", Command::Wheel { v: -3, h: 127, count: 5, interval_ms: 20 }),
        ("drag", Command::Drag { button: 3, x0: 1, y0: 2, x1: 32767, y1: 4, steps: 1000, duration_ms: 10000, pre_ms: 2000, post_ms: 0 }),
        ("keys", Command::Keys { mods: 0x22, keys: [4, 5, 6, 7, 8, 9] }),
        ("tap", Command::Tap { mods: 0x40, key: 0x1E, hold_ms: 2000 }),
        ("type_1", Command::Type { per_key_ms: 2, pairs: vec![(0, 4)] }),
        ("type_48", Command::Type { per_key_ms: 200, pairs: (0..48).map(|i| (i as u8 & 0x42, 4 + i as u8)).collect() }),
        ("consumer", Command::Consumer { usage: 0x3FF, count: 50, hold_ms: 2000 }),
        ("ota_begin", Command::OtaBegin { size: 264_368, sha256: std::array::from_fn(|i| i as u8) }),
        ("ota_data_1", Command::OtaData { offset: 0, data: vec![0xE9] }),
        ("ota_data_240", Command::OtaData { offset: 0x0001_0000, data: (0..240).map(|i| i as u8).collect() }),
        ("ota_end", Command::OtaEnd),
        ("ota_commit", Command::OtaCommit { digest: std::array::from_fn(|i| 0xFF - i as u8) }),
        ("ota_abort", Command::OtaAbort),
    ];
    let requests = cmds
        .into_iter()
        .enumerate()
        .map(|(i, (name, c))| {
            let session = if name == "hello" { 0 } else { s };
            let f = c.to_frame(session, 0x0100 + i as u16);
            (name.to_string(), f, c.describe(), c.estimated_ms())
        })
        .collect();

    let mut invalid = Vec::new();
    let good = Command::Ping.to_frame(s, 7).to_bytes().unwrap();
    let mut bad_crc = good.clone();
    *bad_crc.last_mut().unwrap() ^= 0x01;
    invalid.push(("bad_crc".into(), wire_with_raw(&bad_crc), "drop:BadCrc".into()));
    let mut v1 = good.clone();
    v1[0] = 0x01;
    let n = v1.len();
    let c = crc16(&v1[..n - 2]).to_le_bytes();
    v1[n - 2..].copy_from_slice(&c);
    invalid.push(("bad_version".into(), wire_with_raw(&v1), "drop:BadVersion".into()));
    invalid.push(("too_short".into(), wire_with_raw(&good[..7]), "drop:TooShort".into()));
    invalid.push(("bad_cobs".into(), vec![0x05, 0x11, 0x00], "drop:BadCobs".into()));
    invalid.push(("too_long".into(), [vec![0x55u8; 261], vec![0]].concat(), "drop:TooLong".into()));
    let bad_args: &[(&str, u8, &[u8], Status)] = &[
        ("unknown_cmd", 0x40, &[], Status::UnknownCmd),
        ("ping_with_payload", code::PING, &[0], Status::BadArgs),
        ("move_abs_x_32768", code::MOVE_ABS, &[0x00, 0x80, 0, 0], Status::BadArgs),
        ("move_rel_dx_min", code::MOVE_REL, &[0x00, 0x80, 0, 0], Status::BadArgs),
        ("buttons_mask_0x20", code::BUTTONS, &[0x20], Status::BadArgs),
        ("click_button_0", code::CLICK, &[0, 1, 40, 0, 80, 0], Status::BadArgs),
        ("click_count_4", code::CLICK, &[1, 4, 40, 0, 80, 0], Status::BadArgs),
        ("click_hold_0", code::CLICK, &[1, 1, 0, 0, 80, 0], Status::BadArgs),
        ("click_gap_2001", code::CLICK, &[1, 1, 40, 0, 0xD1, 0x07], Status::BadArgs),
        ("wheel_v_min", code::WHEEL, &[0x80, 0, 1, 10, 0], Status::BadArgs),
        ("wheel_count_0", code::WHEEL, &[1, 0, 0, 10, 0], Status::BadArgs),
        ("wheel_interval_1001", code::WHEEL, &[1, 0, 1, 0xE9, 0x03], Status::BadArgs),
        ("drag_steps_0", code::DRAG, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x2C, 1, 0, 0, 0, 0], Status::BadArgs),
        ("drag_duration_10001", code::DRAG, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0x11, 0x27, 0, 0, 0, 0], Status::BadArgs),
        ("tap_hold_0", code::TAP, &[0, 4, 0, 0], Status::BadArgs),
        ("type_n_0", code::TYPE, &[12, 0, 0], Status::BadArgs),
        ("type_len_mismatch", code::TYPE, &[12, 0, 2, 0, 4], Status::BadArgs),
        ("type_per_key_1", code::TYPE, &[1, 0, 1, 0, 4], Status::BadArgs),
        ("hello_wd_499", code::HELLO, &[2, 2, 0xF3, 0x01, 0], Status::BadArgs),
        ("hello_min_gt_max", code::HELLO, &[3, 2, 0xDC, 0x05, 0], Status::BadArgs),
        ("consumer_usage_0", code::CONSUMER, &[0, 0, 1, 30, 0], Status::BadArgs),
        ("consumer_usage_0x400", code::CONSUMER, &[0, 4, 1, 30, 0], Status::BadArgs),
        ("consumer_count_51", code::CONSUMER, &[0xE2, 0, 51, 30, 0], Status::BadArgs),
        ("consumer_hold_2001", code::CONSUMER, &[0xE2, 0, 1, 0xD1, 0x07], Status::BadArgs),
        ("ota_begin_size_0", code::OTA_BEGIN, &[0; 36], Status::BadArgs),
        ("ota_begin_short", code::OTA_BEGIN, &[1, 0, 0, 0], Status::BadArgs),
        ("ota_data_empty", code::OTA_DATA, &[0, 0, 0, 0], Status::BadArgs),
        ("ota_end_with_payload", code::OTA_END, &[0], Status::BadArgs),
    ];
    for (name, c, p, st) in bad_args {
        let f = Frame::new(*c, s, 9, p.to_vec());
        invalid.push((name.to_string(), f.to_wire().unwrap(), format!("status:0x{:02x}", *st as u8)));
    }
    let type49: Vec<u8> = [12u8, 0, 49].into_iter().chain(std::iter::repeat_n(4, 98)).collect();
    invalid.push(("type_n_49".into(), Frame::new(code::TYPE, s, 9, type49).to_wire().unwrap(), "status:0x13".into()));
    let ota241 = vec![0u8; 4 + 241];
    invalid.push(("ota_data_241".into(), Frame::new(code::OTA_DATA, s, 9, ota241).to_wire().unwrap(), "status:0x13".into()));

    let hello = HelloInfo {
        proto: 2, fw: [0, 1, 0], caps: CAPS_V1, mac: [0x10, 0xB4, 0x1D, 0xCD, 0x73, 0xBC], max_payload: 248,
        armed: true, boot_id: 0x9F3A12C4, session: 0x1235, reset_reason: 11,
    };
    let status = StatusInfo {
        armed: true, buttons: 0x01, mods: 0x02, keys: [4, 0, 0, 0, 0, 0], kbd_leds: 0x02, usb: 0x01,
        slot_seq: 0x0105, slot_state: 2, slot_status: 0x12, last_evt: 0xE1, uptime_ms: 324997,
        boot_id: 0x9F3A12C4, reset_reason: 11,
    };
    let mut dup = Reply::new(code::CLICK, Status::Ok, vec![]);
    dup.duplicate = true;
    let outbound = vec![
        ("reply_hello".into(), Reply::new(code::HELLO, Status::Ok, hello.encode()).to_frame(0x1235, 0x0100)),
        ("reply_ping".into(), Reply::new(code::PING, Status::Ok, 324997u32.to_le_bytes().to_vec()).to_frame(s, 0x0101)),
        ("reply_status".into(), Reply::new(code::STATUS, Status::Ok, status.encode()).to_frame(s, 0x0102)),
        ("reply_click_ok".into(), Reply::new(code::CLICK, Status::Ok, vec![]).to_frame(s, 0x0109)),
        ("reply_click_duplicate".into(), dup.to_frame(s, 0x0109)),
        ("reply_type_ok".into(), Reply::new(code::TYPE, Status::Ok, vec![48]).to_frame(s, 0x010F)),
        ("reply_type_aborted".into(), Reply::new(code::TYPE, Status::Aborted, vec![3, 17]).to_frame(s, 0x010F)),
        ("reply_in_progress".into(), Reply::new(code::DRAG, Status::InProgress, vec![]).to_frame(s, 0x010B)),
        ("reply_stale_session".into(), Reply::new(code::PING, Status::StaleSession, vec![]).to_frame(0x0999, 0x0101)),
        ("evt_kill".into(), Event::Kill { armed: false }.to_frame(s)),
        ("evt_watchdog".into(), Event::Watchdog { held_buttons: 1, held_mods: 2 }.to_frame(s)),
        ("evt_max_hold".into(), Event::MaxHold { held_buttons: 0, held_mods: 0x40 }.to_frame(s)),
        ("evt_usb".into(), Event::Usb { mounted: true, suspended: true }.to_frame(s)),
        ("evt_kbd_leds".into(), Event::KbdLeds { leds: 0x02 }.to_frame(s)),
        ("evt_fault".into(), Event::Fault { code: 1 }.to_frame(s)),
        ("evt_ota".into(), Event::Ota { result: 1 }.to_frame(s)),
    ];
    Vectors { crc, cobs, requests, invalid, outbound }
}

fn render_json(v: &Vectors) -> String {
    let mut s = String::from("{\n  \"_comment\": \"generated by host/proto/tests/vectors.rs - do not edit\",\n");
    let list = |items: Vec<String>| format!("[\n    {}\n  ]", items.join(",\n    "));
    s += &format!(
        "  \"crc16\": {},\n",
        list(v.crc.iter().map(|(d, c)| format!("{{\"data\": \"{}\", \"crc\": {c}}}", hex(d))).collect())
    );
    s += &format!(
        "  \"cobs\": {},\n",
        list(v.cobs.iter().map(|(d, e)| format!("{{\"decoded\": \"{}\", \"encoded\": \"{}\"}}", hex(d), hex(e))).collect())
    );
    s += &format!(
        "  \"requests\": {},\n",
        list(
            v.requests
                .iter()
                .map(|(n, f, d, ms)| {
                    format!(
                        "{{\"name\": \"{n}\", \"wire\": \"{}\", \"kind\": {}, \"session\": {}, \"seq\": {}, \"payload\": \"{}\", \"describe\": \"{}\", \"estimated_ms\": {ms}}}",
                        hex(&f.to_wire().unwrap()), f.kind, f.session, f.seq, hex(&f.payload), esc(d)
                    )
                })
                .collect()
        )
    );
    s += &format!(
        "  \"invalid\": {},\n",
        list(v.invalid.iter().map(|(n, w, e)| format!("{{\"name\": \"{n}\", \"wire\": \"{}\", \"expect\": \"{e}\"}}", hex(w))).collect())
    );
    s += &format!(
        "  \"outbound\": {}\n}}\n",
        list(
            v.outbound
                .iter()
                .map(|(n, f)| {
                    format!(
                        "{{\"name\": \"{n}\", \"kind\": {}, \"session\": {}, \"seq\": {}, \"payload\": \"{}\", \"wire\": \"{}\"}}",
                        f.kind, f.session, f.seq, hex(&f.payload), hex(&f.to_wire().unwrap())
                    )
                })
                .collect()
        )
    );
    s
}

fn render_header(v: &Vectors) -> String {
    let mut h = String::new();
    h += "// generated by host/proto/tests/vectors.rs - do not edit\n";
    h += "// regenerate: UPDATE_VECTORS=1 cargo test -p open-hands-proto --test vectors\n#pragma once\n#include <stdint.h>\n\n";
    h += "struct EvCrc { const char *data_hex; uint16_t crc; };\n";
    h += "struct EvCobs { const char *decoded_hex; const char *encoded_hex; };\n";
    h += "struct EvRequest { const char *name; const char *wire_hex; uint8_t kind; uint16_t session; uint16_t seq; const char *payload_hex; const char *describe; uint32_t estimated_ms; };\n";
    h += "struct EvInvalid { const char *name; const char *wire_hex; const char *expect; };\n";
    h += "struct EvOutbound { const char *name; uint8_t kind; uint16_t session; uint16_t seq; const char *payload_hex; const char *wire_hex; };\n\n";
    h += "static const EvCrc kEvCrc[] = {\n";
    for (d, c) in &v.crc {
        let _ = writeln!(h, "    {{\"{}\", 0x{c:04x}}},", hex(d));
    }
    h += "};\n\nstatic const EvCobs kEvCobs[] = {\n";
    for (d, e) in &v.cobs {
        let _ = writeln!(h, "    {{\"{}\", \"{}\"}},", hex(d), hex(e));
    }
    h += "};\n\nstatic const EvRequest kEvRequests[] = {\n";
    for (n, f, d, ms) in &v.requests {
        let _ = writeln!(
            h,
            "    {{\"{n}\", \"{}\", 0x{:02x}, 0x{:04x}, 0x{:04x}, \"{}\", \"{}\", {ms}}},",
            hex(&f.to_wire().unwrap()), f.kind, f.session, f.seq, hex(&f.payload), esc(d)
        );
    }
    h += "};\n\nstatic const EvInvalid kEvInvalid[] = {\n";
    for (n, w, e) in &v.invalid {
        let _ = writeln!(h, "    {{\"{n}\", \"{}\", \"{e}\"}},", hex(w));
    }
    h += "};\n\nstatic const EvOutbound kEvOutbound[] = {\n";
    for (n, f) in &v.outbound {
        let _ = writeln!(
            h,
            "    {{\"{n}\", 0x{:02x}, 0x{:04x}, 0x{:04x}, \"{}\", \"{}\"}},",
            f.kind, f.session, f.seq, hex(&f.payload), hex(&f.to_wire().unwrap())
        );
    }
    h += "};\n";
    h
}

/// The Rust implementation itself must agree with every vector.
fn self_check(v: &Vectors) {
    for (d, c) in &v.crc {
        assert_eq!(crc16(d), *c);
    }
    for (d, e) in &v.cobs {
        let mut buf = vec![0u8; 600];
        let n = cobs::decode(e, &mut buf).unwrap();
        assert_eq!(&buf[..n], &d[..]);
    }
    for (name, f, describe, ms) in &v.requests {
        let got = Decoder::new().feed(&f.to_wire().unwrap());
        assert_eq!(got, vec![Ok(f.clone())], "{name}");
        let c = Command::parse(f.kind, &f.payload).unwrap();
        assert_eq!((&c.describe(), c.estimated_ms()), (describe, *ms), "{name}");
    }
    for (name, wire, expect) in &v.invalid {
        let got = Decoder::new().feed(wire);
        assert_eq!(got.len(), 1, "{name}");
        let actual = match &got[0] {
            Err(e) => format!("drop:{e:?}"),
            Ok(f) => match Command::parse(f.kind, &f.payload) {
                Err(st) => format!("status:0x{:02x}", st as u8),
                Ok(c) => format!("ok:{}", c.describe()),
            },
        };
        assert_eq!(&actual, expect, "{name}");
    }
    assert!(matches!(Decoder::new().feed(&v.invalid.iter().find(|i| i.0 == "too_long").unwrap().1)[0], Err(FrameError::TooLong)));
}

#[test]
fn vectors_up_to_date() {
    let v = build();
    self_check(&v);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../testvectors");
    let files = [("frames.json", render_json(&v)), ("frames_vectors.h", render_header(&v))];
    if std::env::var_os("UPDATE_VECTORS").is_some() {
        std::fs::create_dir_all(&root).unwrap();
        for (name, body) in &files {
            std::fs::write(root.join(name), body).unwrap();
        }
        return;
    }
    for (name, body) in &files {
        let on_disk = std::fs::read_to_string(root.join(name)).unwrap_or_default().replace("\r\n", "\n");
        assert!(on_disk == *body, "testvectors/{name} is stale: run UPDATE_VECTORS=1 cargo test -p open-hands-proto --test vectors");
    }
}
