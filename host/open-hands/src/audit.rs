//! Audit log (SPEC 7.3): `%LOCALAPPDATA%\open_hands\audit.jsonl`, one line per tool call that
//! the leader runs (esp_status excepted): time, client, tool, arguments, outcome, duration.
//! esp_type and esp_paste text is replaced by its length and SHA-256 when `redact_text` is on. Rotation:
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
        "args": redact(args, crate::config::get().redact_text),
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

fn redact(args: &Value, on: bool) -> Value {
    let mut a = args.clone();
    if let (true, Some(t)) = (on, args["text"].as_str()) {
        a["text"] = json!({"chars": t.chars().count(), "sha256": sha256_hex(t.as_bytes())});
    }
    a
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
        let a = redact(&json!({"text": "zażółć", "control_id": "c"}), true);
        assert_eq!((&a["text"]["chars"], &a["control_id"]), (&json!(6), &json!("c")));
        assert_eq!(redact(&json!({"text": "x"}), false)["text"], "x");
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
