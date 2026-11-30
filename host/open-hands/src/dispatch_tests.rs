//! The dispatcher against the firmware simulator (SPEC 11.2). The guards read the real
//! desktop: run with the desktop unlocked, a non-elevated window in front and no key held.

use super::*;
use crate::keymap::LSHIFT;
use crate::sim::SimPort;

const F24: u8 = 0x73;

fn esp() -> (Arc<Esp>, SimPort) {
    esp_with(|_| {})
}

/// `fw` sets up the simulated firmware before HELLO (e.g. an older version).
fn esp_with(fw: impl FnOnce(&mut open_hands_proto::device::Device)) -> (Arc<Esp>, SimPort) {
    let port = SimPort::new();
    fw(&mut port.0.lock().unwrap().fw);
    let mut d = Device::with_port(Box::new(port.clone())).unwrap();
    d.hello(wd_ms()).unwrap();
    let esp = Esp::new(None);
    *esp.dev.lock().unwrap() = Some(Arc::new(d));
    (Arc::new(esp), port)
}

fn call(esp: &Esp, conn: Conn, tool: &str, args: Value) -> Result<Value, Value> {
    esp.call_tool(conn, tool, args, &Ctl::new())
}

fn begin(esp: &Esp, conn: Conn) -> String {
    let r = call(esp, conn, "esp_control", json!({"operation": "begin", "task_id": format!("task {conn}")}));
    r.unwrap()["control_id"].as_str().unwrap().to_string()
}

/// `tool` on a thread; returns its result and how long it took.
fn spawn(esp: &Arc<Esp>, conn: Conn, tool: &'static str, args: Value, ctl: Arc<Ctl>) -> std::thread::JoinHandle<(Result<Value, Value>, Duration)> {
    let esp = esp.clone();
    std::thread::spawn(move || {
        let t0 = Instant::now();
        (esp.call_tool(conn, tool, args, &ctl), t0.elapsed())
    })
}

#[test]
fn lease_belongs_to_one_connection() {
    let (esp, _) = esp();
    let a = begin(&esp, 1);
    let r = call(&esp, 2, "esp_control", json!({"operation": "begin", "task_id": "other"})).unwrap_err();
    assert_eq!((&r["error"], &r["owner"]["task_id"]), (&json!("control_busy"), &json!("task 1")));
    let r = call(&esp, 2, "esp_keys", json!({"combo": "f24", "control_id": a})).unwrap_err();
    assert_eq!(r["error"], "control_busy");
    call(&esp, 1, "esp_control", json!({"operation": "end", "control_id": a})).unwrap();
    let r = call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": a})).unwrap_err();
    assert_eq!(r["error"], "control_lost");
    let r = call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": ""})).unwrap_err();
    assert_eq!(r["error"], "control_required");
}

#[test]
fn keys_run_once_per_request_id() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    port.clear();
    let args = json!({"sequence": ["f24", "shift+f24"], "control_id": c, "request_id": "r1"});
    let r1 = call(&esp, 1, "esp_keys", args.clone()).unwrap();
    let r2 = call(&esp, 1, "esp_keys", args).unwrap();
    assert_eq!(r1, r2);
    let tap = |mods, key| Command::Tap { mods, key, hold_ms: 40 };
    assert_eq!(port.sent(), vec![tap(0, F24), tap(LSHIFT, F24)]);
}

#[test]
fn release_by_other_aborts_and_the_lease_stays() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    let t = spawn(&esp, 1, "esp_keys", json!({"combo": "f24", "hold_ms": 1500, "control_id": c}), Ctl::new());
    std::thread::sleep(Duration::from_millis(200));
    call(&esp, 2, "esp_release_all", json!({})).unwrap();
    let (r, took) = t.join().unwrap();
    assert_eq!(r.unwrap_err()["abort_reason"], "released_by_other");
    assert!(took < Duration::from_millis(800), "{took:?}");
    assert!(call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": c})).is_ok());
    assert_eq!(port.0.lock().unwrap().fw.keys, [0; 6]);
}

#[test]
fn held_button_released_by_other_tells_the_owner_once() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    call(&esp, 1, "esp_button", json!({"button": "left", "state": "down", "control_id": c})).unwrap();
    assert_eq!(port.0.lock().unwrap().fw.buttons, 1);
    call(&esp, 2, "esp_release_all", json!({})).unwrap();
    assert_eq!(port.0.lock().unwrap().fw.buttons, 0);
    let r = call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": c})).unwrap_err();
    assert_eq!((&r["error"], &r["reason"]), (&json!("held_input_released"), &json!("released_by_other")));
    assert!(call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": c})).is_ok());
}

#[test]
fn cancel_aborts_only_its_own_call() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    let ctl = Ctl::new();
    let t = spawn(&esp, 1, "esp_keys", json!({"combo": "f24", "hold_ms": 1500, "control_id": c}), ctl.clone());
    std::thread::sleep(Duration::from_millis(200));
    esp.interrupt(Some(&Ctl::new()), "cancelled"); // some other call: no effect
    std::thread::sleep(Duration::from_millis(100));
    esp.interrupt(Some(&ctl), "cancelled");
    let (r, took) = t.join().unwrap();
    assert_eq!(r.unwrap_err()["abort_reason"], "cancelled");
    assert!((Duration::from_millis(250)..Duration::from_millis(900)).contains(&took), "{took:?}");
    let sent = port.sent();
    assert!(sent.contains(&Command::Abort) && sent.ends_with(&[Command::ReleaseAll]), "{sent:?}");
}

#[test]
fn owner_disconnect_releases_then_frees_the_lease() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    call(&esp, 1, "esp_button", json!({"button": "left", "state": "down", "control_id": c})).unwrap();
    esp.disconnect(1);
    assert_eq!(port.0.lock().unwrap().fw.buttons, 0);
    begin(&esp, 2);
}

#[test]
fn type_maps_first_then_sends_frames_of_48() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    port.clear();
    let r = call(&esp, 1, "esp_type", json!({"text": "\u{1F600}a", "control_id": c})).unwrap_err();
    assert_eq!((&r["error"], &r["characters"]), (&json!("unmappable_text"), &json!(["\u{1F600}"])));
    assert!(port.sent().is_empty(), "nothing typed");
    let r = call(&esp, 1, "esp_type", json!({"text": "a".repeat(100), "per_key_ms": 2, "control_id": c})).unwrap();
    assert_eq!((&r["steps_done"], &r["characters"]), (&json!(100), &json!(100)));
    let frames: Vec<usize> = port.sent().iter().map(|c| match c {
        Command::Type { pairs, .. } => pairs.len(),
        c => panic!("{c:?}"),
    }).collect();
    assert_eq!(frames, [48, 48, 4]);
}

#[test]
fn type_aborted_mid_frame_counts_the_keys_sent() {
    let (esp, _) = esp();
    let c = begin(&esp, 1);
    let t = spawn(&esp, 1, "esp_type", json!({"text": "a".repeat(100), "per_key_ms": 20, "control_id": c}), Ctl::new());
    std::thread::sleep(Duration::from_millis(1200)); // into the second frame (48 keys = 960 ms)
    call(&esp, 2, "esp_release_all", json!({})).unwrap();
    let r = t.join().unwrap().0.unwrap_err();
    assert_eq!((&r["outcome"], &r["steps_total"]), (&json!("aborted"), &json!(100)));
    let done = r["steps_done"].as_u64().unwrap();
    assert!((50..=70).contains(&done), "{r}");
}

#[test]
fn screenshot_coordinates_for_another_display_layout_do_not_run() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    port.clear();
    let r = call(&esp, 1, "esp_move", json!({"x": 5, "y": 5, "control_id": c, "display_check": "0123456789abcdef"})).unwrap_err();
    assert_eq!(r["error"], "stale_screenshot");
    assert!(port.sent().is_empty(), "nothing moved");
    let r = call(&esp, 1, "esp_move", json!({"x": 1, "y": 1, "coords": "screenshot", "control_id": c})).unwrap_err();
    assert_eq!(r["error"], "bad_args", "the leader never takes untranslated screenshot coordinates");
}

#[test]
fn force_release_ends_any_lease_and_releases() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    call(&esp, 1, "esp_button", json!({"button": "left", "state": "down", "control_id": c})).unwrap();
    let r = call(&esp, 2, "cli_release_force", json!({})).unwrap();
    assert_eq!(r["lease_ended"]["task_id"], "task 1");
    assert_eq!(port.0.lock().unwrap().fw.buttons, 0);
    assert_eq!(call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": c})).unwrap_err()["error"], "control_lost");
    begin(&esp, 2);
}

#[test]
fn receipts_name_the_foreground_window() {
    let (esp, _) = esp();
    let c = begin(&esp, 1);
    let r = call(&esp, 1, "esp_keys", json!({"combo": "f24", "control_id": c})).unwrap();
    assert_eq!(r["foreground_before"], json!(win::foreground_info()));
}

#[test]
fn media_is_one_consumer_command_and_needs_firmware_0_3() {
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    port.clear();
    let r = call(&esp, 1, "esp_media", json!({"key": "volume_up", "count": 3, "control_id": c})).unwrap();
    assert_eq!((&r["key"], &r["count"]), (&json!("volume_up"), &json!(3)));
    assert_eq!(port.sent(), vec![Command::Consumer { usage: 0xE9, count: 3, hold_ms: 30 }]);
    let r = call(&esp, 1, "esp_media", json!({"key": "mute", "count": 51, "control_id": c})).unwrap_err();
    assert_eq!(r["error"], "bad_args");

    let (old, port) = esp_with(|fw| {
        fw.fw = [0, 2, 0];
        fw.caps = open_hands_proto::cmd::CAPS_V1;
    });
    let c = begin(&old, 1);
    port.clear();
    let r = call(&old, 1, "esp_media", json!({"key": "mute", "control_id": c})).unwrap_err();
    assert_eq!(r["error"], "firmware_incompatible");
    assert!(port.sent().is_empty(), "nothing sent to the old firmware");
}

#[test]
fn paste_is_off_unless_enabled() {
    // config.toml default (the tests never write the real clipboard)
    assert!(!crate::config::get().paste_enabled, "run the tests without OPEN_HANDS_PASTE_ENABLED");
    let (esp, port) = esp();
    let c = begin(&esp, 1);
    port.clear();
    let r = call(&esp, 1, "esp_paste", json!({"text": "x", "control_id": c})).unwrap_err();
    assert_eq!(r["error"], "paste_disabled");
    assert!(port.sent().is_empty());
}

/// A file with a valid ESP-IDF app image layout: 0xE9, the version at 0x30, the SHA-256 of the
/// rest in the last 32 bytes.
fn test_image(version: &str, len: usize) -> (std::path::PathBuf, [u8; 32]) {
    let mut img = vec![0u8; len];
    img[0] = 0xE9;
    img[0x30..0x30 + version.len()].copy_from_slice(version.as_bytes());
    let digest = crate::audit::sha256(&img[..len - 32]).unwrap();
    img[len - 32..].copy_from_slice(&digest);
    static N: AtomicUsize = AtomicUsize::new(0); // tests run in parallel: one file each
    let n = N.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("open_hands-test-{version}-{}-{n}.bin", std::process::id()));
    std::fs::write(&path, &img).unwrap();
    (path, digest)
}

#[test]
fn image_info_checks_the_digest() {
    let (path, digest) = test_image("0.4.1", 600);
    let mut img = std::fs::read(&path).unwrap();
    assert_eq!(image_info(&img), Ok(("0.4.1".to_string(), digest)));
    img[100] ^= 1;
    assert!(image_info(&img).unwrap_err().contains("damaged"));
    img[0] = 0;
    assert!(image_info(&img).is_err());
    let _ = std::fs::remove_file(path);
}

#[test]
fn firmware_update_sends_the_image_and_blocks_input_until_the_board_decides() {
    let (esp, port) = esp();
    let c = begin(&esp, 2);
    call(&esp, 2, "esp_control", json!({"operation": "end", "control_id": c})).unwrap();
    let (path, digest) = test_image("0.4.1", 1000);
    port.clear();
    let r = call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    assert_eq!((r["from"].as_str(), r["to"].as_str()), (Some("0.4.0"), Some("0.4.1")));
    let sent = port.sent();
    assert_eq!(sent.first(), Some(&Command::OtaBegin { size: 1000, sha256: digest }));
    assert_eq!(sent.iter().filter(|c| matches!(c, Command::OtaData { .. })).count(), 5); // 1000 B in 240 B chunks
    assert_eq!(sent.last(), Some(&Command::OtaEnd));
    // agents wait while the board waits for the gesture
    let c = begin(&esp, 2);
    let e = call(&esp, 2, "esp_keys", json!({"combo": "f24", "control_id": c})).unwrap_err();
    assert_eq!(e["error"], "firmware_updating");
    // a single press of BOOT cancels: the outcome comes back to the CLI
    port.firmware(|fw| fw.ota_single_press());
    let r = call(&esp, 7, "cli_update_wait", json!({})).unwrap();
    assert_eq!(r["updated"], false);
    assert_eq!(port.sent().last(), Some(&Command::OtaAbort), "the board stops waiting whatever the event was");
    assert!(esp.st.lock().unwrap().update.is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn firmware_update_needs_a_board_that_can_update_itself() {
    let (esp, port) = esp_with(|fw| fw.caps = open_hands_proto::cmd::CAPS_V1 | CAPS_CONSUMER);
    let (path, _) = test_image("0.4.1", 600);
    let e = call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap_err();
    assert_eq!(e["error"], "firmware_incompatible");
    assert!(!port.sent().iter().any(|c| matches!(c, Command::OtaBegin { .. })));
    assert!(esp.st.lock().unwrap().update.is_none(), "input tools work again");
    let _ = std::fs::remove_file(path);
}

#[test]
fn firmware_update_wait_ends_when_its_cli_call_is_cancelled() {
    let (esp, port) = esp();
    let (path, _) = test_image("0.4.1", 600);
    call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    port.clear();
    let ctl = Ctl::new();
    let h = spawn(&esp, 7, "cli_update_wait", json!({}), ctl.clone());
    std::thread::sleep(Duration::from_millis(300));
    ctl.set("disconnected"); // what EOF on the pipe does to a running call
    let (r, took) = h.join().unwrap();
    assert_eq!(r.unwrap_err()["outcome"], "aborted");
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert!(port.sent().contains(&Command::OtaAbort));
    assert!(esp.st.lock().unwrap().update.is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn firmware_update_ends_when_its_cli_connection_does() {
    let (esp, port) = esp();
    let (path, _) = test_image("0.4.1", 600);
    call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    port.clear();
    esp.disconnect(7);
    assert_eq!(port.sent(), vec![Command::OtaAbort]);
    assert!(esp.st.lock().unwrap().update.is_none());
    let _ = std::fs::remove_file(path);
}

#[test]
fn firmware_update_waits_for_its_own_outcome_not_an_earlier_one() {
    let (esp, port) = esp();
    let (path, _) = test_image("0.4.1", 600);
    // the first CLI goes away while the board waits: OTA_ABORT, and the board sends EVT_OTA 0
    call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    let ctl = Ctl::new();
    let h = spawn(&esp, 7, "cli_update_wait", json!({}), ctl.clone());
    std::thread::sleep(Duration::from_millis(300));
    ctl.set("disconnected");
    assert_eq!(h.join().unwrap().0.unwrap_err()["outcome"], "aborted");
    // the next update must not take that event as its own outcome
    call(&esp, 8, "cli_update_firmware", json!({"path": path})).unwrap();
    let h = spawn(&esp, 8, "cli_update_wait", json!({}), Ctl::new());
    std::thread::sleep(Duration::from_millis(400));
    assert!(!h.is_finished(), "took the earlier update's EVT_OTA");
    port.firmware(|fw| fw.ota_single_press());
    assert_eq!(h.join().unwrap().0.unwrap()["updated"], false);
    let _ = std::fs::remove_file(path);
}

#[test]
fn a_late_cancel_event_does_not_leave_the_board_waiting() {
    let (esp, port) = esp();
    let (path, _) = test_image("0.4.1", 600);
    call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    // EVT_OTA 0 of an earlier update arrives after this one's OTA_END: the board still waits
    port.firmware(|_| vec![Event::Ota { result: 0 }.to_frame(0)]);
    let r = call(&esp, 7, "cli_update_wait", json!({})).unwrap();
    assert_eq!(r["updated"], false);
    // the host ended the board's wait too: input works again
    let c = begin(&esp, 2);
    call(&esp, 2, "esp_keys", json!({"combo": "f24", "control_id": c})).unwrap();
    let _ = std::fs::remove_file(path);
}

#[test]
fn an_unanswered_abort_ends_the_boards_wait_with_a_dtr_drop() {
    let (esp, port) = esp();
    let (path, _) = test_image("0.4.1", 600);
    call(&esp, 7, "cli_update_firmware", json!({"path": path})).unwrap();
    let held = esp.dev.lock().unwrap().clone(); // another call still holds the device
    port.0.lock().unwrap().lose_ota_abort = true;
    esp.disconnect(7);
    assert!(esp.st.lock().unwrap().update.is_none());
    assert!(!port.0.lock().unwrap().fw.ota_pending(), "the board still waits for the gesture");
    drop(held);
    let _ = std::fs::remove_file(path);
}
