//! Audit log (SPEC 7.3): `%LOCALAPPDATA%\open_hands\audit.jsonl`, one line per tool call that
//! the leader runs (esp_status excepted): time, client, tool, arguments, outcome, duration.
//! With `redact_text` on, every argument that can carry text is replaced by its length and
//! SHA-256: esp_type and esp_paste text, keys, task_id, and any field, at any depth, that is not
//! an id or enum field of that tool holding a short token. Rotation:
//! past 10 MB the file becomes .1 (.1 becomes .2, the old .2 goes), so at most 3 files.

use crate::dispatch::data_dir;
use serde_json::{json, Value};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

const MAX: u64 = 10 * 1024 * 1024;

static LOCK: Mutex<()> = Mutex::new(());

/// Append one line for a finished call. Best effort: a full disk never stops an action.
pub fn record(client: u64, tool: &str, args: &Value, result: &Result<Value, Value>, took: Duration) {
    if tool == "esp_status" {
        return;
    }
    let outcome = match result {
        Ok(v) => v["outcome"].as_str().unwrap_or("ok").to_string(),
        Err(e) => format!("{}:{}", e["outcome"].as_str().unwrap_or("refused"), e["error"].as_str().unwrap_or("?")),
    };
    let line = json!({
        "time": utc(SystemTime::now()),
        "client": client,
        "tool": tool,
        "args": redact(tool, args, crate::config::get().redact_text),
        "outcome": outcome,
        "ms": took.as_millis() as u64,
    });
    let _one = LOCK.lock().unwrap();
    let _ = append(&data_dir().join("audit.jsonl"), &(line.to_string() + "\n"));
}

fn append(path: &Path, line: &str) -> std::io::Result<()> {
    if std::fs::metadata(path).is_ok_and(|m| m.len() + line.len() as u64 > MAX) {
        let with = |n: u32| path.with_extension(format!("jsonl.{n}"));
        let _ = std::fs::remove_file(with(2));
        let _ = std::fs::rename(with(1), with(2));
        // a reader holding the file blocks the rename: keep writing past 10 MB, lose nothing
        let _ = std::fs::rename(path, with(1));
    }
    std::fs::OpenOptions::new().create(true).append(true).open(path)?.write_all(line.as_bytes())
}

/// The top-level fields of `tool` that hold ids or enum names. Such a field keeps its value only
/// when it is a short token or a list of them; every other field with a string in it, at any
/// depth, is hashed whole, so a new or unexpected field (also one of these names sent to another
/// tool) is redacted by default.
fn plain(tool: &str, field: &str) -> bool {
    let own: &[&str] = match tool {
        "esp_control" => &["operation"],
        "esp_move" => &["coords", "screenshot_id", "display_check"],
        "esp_click" | "esp_drag" => &["coords", "screenshot_id", "display_check", "button", "modifiers"],
        "esp_scroll" => &["coords", "screenshot_id", "display_check", "direction"],
        "esp_button" => &["button", "state"],
        "esp_media" => &["key"],
        "esp_screenshot" => &["format"],
        _ => &[],
    };
    field == "control_id" || field == "request_id" || own.contains(&field)
}

fn strings(v: &Value) -> Vec<&str> {
    match v {
        Value::String(s) => vec![s],
        Value::Array(a) => a.iter().flat_map(strings).collect(),
        Value::Object(o) => o.values().flat_map(strings).collect(),
        _ => vec![],
    }
}

fn token(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.:+".contains(&b))
}

fn hashed(v: &Value) -> Value {
    let s = v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string());
    json!({"chars": s.chars().count(), "sha256": sha256_hex(s.as_bytes())})
}

fn redact(tool: &str, args: &Value, on: bool) -> Value {
    if !on || strings(args).is_empty() {
        return args.clone();
    }
    let Some(m) = args.as_object() else { return hashed(args) };
    let tokens = |v: &Value| match v {
        Value::String(s) => token(s),
        Value::Array(a) => a.iter().all(|x| x.as_str().is_some_and(token)),
        _ => false,
    };
    let keep = |k: &str, v: &Value| strings(v).is_empty() || (plain(tool, k) && tokens(v));
    Value::Object(m.iter().map(|(k, v)| (k.clone(), if keep(k, v) { v.clone() } else { hashed(v) })).collect())
}

fn sha256_hex(data: &[u8]) -> String {
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    if st != 0 {
        return "unavailable".into();
    }
    out.iter().map(|b| format!("{b:02x}")).collect()
}

/// RFC 3339 UTC with milliseconds, e.g. 2026-11-29T23:05:01.123Z.
fn utc(t: SystemTime) -> String {
    let d = t.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, secs) = ((d.as_secs() / 86_400) as i64, d.as_secs() % 86_400);
    // civil from days (H. Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z", secs / 3600, secs / 60 % 60, secs % 60, d.subsec_millis())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_hash_and_redaction() {
        assert_eq!(utc(UNIX_EPOCH + Duration::from_millis(1_795_993_501_123)), "2026-11-29T23:05:01.123Z");
        assert_eq!(utc(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29T00:00:00.000Z");
        assert_eq!(sha256_hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let a = redact("esp_type", &json!({"text": "zażółć", "control_id": "c"}), true);
        assert_eq!((&a["text"]["chars"], &a["control_id"]), (&json!(6), &json!("c")));
        assert_eq!(redact("esp_type", &json!({"text": "x"}), false)["text"], "x");
        // keys, task descriptions and unknown string fields are hashed; ids, enums, numbers stay
        let a = redact(
            "esp_click",
            &json!({"combo": "ctrl+s", "sequence": ["h", "i"], "task_id": "send the report", "note": "x",
                    "modifiers": ["ctrl"], "button": "left", "x": 10, "region": {"x": 1, "w": 2}, "request_id": "r1"}),
            true,
        );
        for k in ["combo", "sequence", "task_id", "note"] {
            assert!(a[k]["sha256"].is_string(), "{k}: {a}");
        }
        assert_eq!(a["sequence"]["chars"], json!(r#"["h","i"]"#.len()));
        for (k, v) in [("modifiers", json!(["ctrl"])), ("button", json!("left")), ("x", json!(10)), ("region", json!({"x": 1, "w": 2})), ("request_id", json!("r1"))] {
            assert_eq!(a[k], v, "{k}");
        }
        // text under a plain name or nested in an unknown field is hashed too
        let a = redact("esp_move", &json!({"request_id": "send the report to Ann", "key": "x y", "extra": {"text": "secret"}, "coords": "screen"}), true);
        for k in ["request_id", "key", "extra"] {
            assert!(a[k]["sha256"].is_string(), "{k}: {a}");
        }
        assert_eq!(a["coords"], "screen");
        assert!(redact("esp_move", &json!("loose text"), true)["sha256"].is_string());
        // a field another tool owns, or an object under an owned name, is hashed
        let a = redact("esp_control", &json!({"operation": "begin", "key": "word", "button": {"t": "x"}}), true);
        assert_eq!(a["operation"], "begin");
        assert!(a["key"]["sha256"].is_string() && a["button"]["sha256"].is_string(), "{a}");
        assert_eq!(redact("esp_media", &json!({"key": "mute"}), true)["key"], "mute");
    }

    #[test]
    fn rotation_keeps_three_files() {
        let dir = std::env::temp_dir().join(format!("open_hands-audit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("audit.jsonl");
        let big = "x".repeat(MAX as usize / 2) + "\n";
        for _ in 0..7 {
            append(&p, &big).unwrap();
        }
        let n = |s: &str| std::fs::metadata(dir.join(s)).map(|m| m.len()).ok();
        assert!(n("audit.jsonl").is_some() && n("audit.jsonl.1").is_some() && n("audit.jsonl.2").is_some());
        assert!(n("audit.jsonl.3").is_none() && n("audit.jsonl").unwrap() <= MAX);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
