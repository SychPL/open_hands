//! Audit log (SPEC 7.3): `%LOCALAPPDATA%\open_hands\audit.jsonl`, one line per tool call that
//! the leader runs (esp_status excepted): time, client, tool, arguments, outcome, duration.
//! With `redact_text` on, only the arguments a tool declares (its MCP input schema) are logged by
//! name; any other field, name included, goes into one `unknown_fields` hash. Every declared
//! argument that can carry text is replaced by its length and SHA-256: esp_type and esp_paste
//! text, keys, task_id, and any field, at any depth, that is not an id or enum field of that tool
//! holding a short token. Arguments the tool rejected as bad_args are hashed whole. Rotation:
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
        "args": logged(tool, args, result, crate::config::get().redact_text),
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
        "esp_move" => &["coords", "screenshot_id"],
        "esp_click" | "esp_drag" => &["coords", "screenshot_id", "button", "modifiers"],
        "esp_scroll" => &["coords", "screenshot_id", "direction"],
        "esp_button" => &["button", "state"],
        "esp_media" => &["key"],
        "esp_screenshot" => &["format"],
        _ => &[],
    };
    field == "control_id" || field == "request_id" || own.contains(&field)
}

fn token(s: &str) -> bool {
    (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.:+".contains(&b))
}

fn hashed(v: &Value) -> Value {
    let s = v.as_str().map(str::to_owned).unwrap_or_else(|| v.to_string());
    json!({"chars": s.chars().count(), "sha256": sha256_hex(s.as_bytes())})
}

/// Arguments of `tool`: those of its schema, plus display_check, which the MCP front adds to
/// screenshot coordinates.
fn declared(tool: &str, field: &str) -> bool {
    crate::mcp::field_types(tool, field).is_some()
        || (field == "display_check" && matches!(tool, "esp_move" | "esp_click" | "esp_drag" | "esp_scroll"))
}

/// The schema of `tool` allows `ty` for `field`.
fn allows(tool: &str, field: &str, ty: &str) -> bool {
    crate::mcp::field_types(tool, field).is_some_and(|t| t.iter().any(|x| x == ty || (ty == "number" && x == "integer")))
}

/// The arguments as the audit line keeps them. Arguments the tool rejected (bad_args) may have
/// any shape, so they are never kept in clear.
fn logged(tool: &str, args: &Value, result: &Result<Value, Value>, on: bool) -> Value {
    match result {
        Err(e) if on && e["error"] == "bad_args" => hashed(args),
        _ => redact(tool, args, on),
    }
}

fn redact(tool: &str, args: &Value, on: bool) -> Value {
    if !on {
        return args.clone();
    }
    let Some(m) = args.as_object() else { return if args.is_null() { args.clone() } else { hashed(args) } };
    let (known, other): (serde_json::Map<String, Value>, serde_json::Map<String, Value>) =
        m.iter().map(|(k, v)| (k.clone(), v.clone())).partition(|(k, _)| declared(tool, k));
    let mut out = redact_known(tool, &known);
    if !other.is_empty() {
        let all = Value::Object(other).to_string();
        out.insert("unknown_fields".into(), json!({"chars": all.chars().count(), "sha256": sha256_hex(all.as_bytes())}));
    }
    Value::Object(out)
}

/// A declared argument stays in clear only in the shape its type allows: a number or a boolean
/// where the schema allows one, a token (id or enum) or a list of tokens for the fields of
/// `plain`, or the numeric screenshot region. Anything else (text, a number in a text field, an
/// object whose keys could carry text) is hashed whole.
fn redact_known(tool: &str, m: &serde_json::Map<String, Value>) -> serde_json::Map<String, Value> {
    let keep = |k: &str, v: &Value| match v {
        Value::Null => true,
        Value::Number(_) => allows(tool, k, "number"),
        Value::Bool(_) => allows(tool, k, "boolean"),
        // display_check is the host's 16-hex-digit layout hash; anything else in it is not ours
        Value::String(s) if k == "display_check" => s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()),
        Value::String(s) => plain(tool, k) && token(s),
        Value::Array(a) => plain(tool, k) && a.iter().all(|x| x.as_str().is_some_and(token)),
        Value::Object(o) => k == "region" && o.iter().all(|(n, x)| ["x", "y", "w", "h"].contains(&n.as_str()) && x.is_number()),
    };
    m.iter().map(|(k, v)| (k.clone(), if keep(k, v) { v.clone() } else { hashed(v) })).collect()
}

/// SHA-256 through Windows CNG; None if the call fails.
pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, std::ptr::null(), 0, data.as_ptr(), data.len() as u32, out.as_mut_ptr(), 32) };
    (st == 0).then_some(out)
}

fn sha256_hex(data: &[u8]) -> String {
    match sha256(data) {
        Some(h) => h.iter().map(|b| format!("{b:02x}")).collect(),
        None => "unavailable".into(),
    }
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
        // keys and task descriptions are hashed; declared ids, enums and numbers stay
        let a = redact("esp_keys", &json!({"combo": "ctrl+s", "sequence": ["h", "i"], "control_id": "c1", "request_id": "r1"}), true);
        assert!(a["combo"]["sha256"].is_string() && a["sequence"]["sha256"].is_string(), "{a}");
        assert_eq!(a["sequence"]["chars"], json!(r#"["h","i"]"#.len()));
        assert_eq!((&a["control_id"], &a["request_id"]), (&json!("c1"), &json!("r1")));
        assert!(redact("esp_control", &json!({"operation": "begin", "task_id": "send the report"}), true)["task_id"]["sha256"].is_string());
        let a = redact("esp_click", &json!({"modifiers": ["ctrl"], "button": "left", "x": 10, "coords": "screen", "display_check": "0123abcd0123abcd"}), true);
        assert_eq!(a, json!({"modifiers": ["ctrl"], "button": "left", "x": 10, "coords": "screen", "display_check": "0123abcd0123abcd"}));
        // display_check stays in clear only as the host's 16 hex digits
        assert_eq!(redact("esp_move", &json!({"display_check": "0123456789abcdef"}), true)["display_check"], "0123456789abcdef");
        assert!(redact("esp_move", &json!({"display_check": "sekret123"}), true)["display_check"]["sha256"].is_string());
        assert!(redact("esp_move", &json!({"display_check": ["tajne", "dane"]}), true)["display_check"]["sha256"].is_string());
        let a = redact("esp_screenshot", &json!({"region": {"x": 1, "w": 2}, "format": "png"}), true);
        assert_eq!(a, json!({"region": {"x": 1, "w": 2}, "format": "png"}));
        // text under a declared plain name is hashed; undeclared fields, names included, are one hash
        let a = redact("esp_move", &json!({"request_id": "send the report to Ann", "x": 1, "key": "word", "secret name": 0, "extra": {"text": "s"}}), true);
        assert!(a["request_id"]["sha256"].is_string(), "{a}");
        assert_eq!(a["x"], 1);
        assert!(a["unknown_fields"]["sha256"].is_string() && a.get("key").is_none() && a.get("secret name").is_none(), "{a}");
        // esp_control declares no request_id: a token there is not kept in clear
        let a = redact("esp_control", &json!({"operation": "begin", "request_id": "secret123"}), true);
        assert!(a.get("request_id").is_none() && a["unknown_fields"]["sha256"].is_string(), "{a}");
        assert!(redact("esp_move", &json!("loose text"), true)["sha256"].is_string());
        assert_eq!(redact("esp_media", &json!({"key": "mute"}), true)["key"], "mute");
        // a declared field in a shape its type does not allow is hashed, nested names included
        let a = redact("esp_move", &json!({"x": {"secret name": 0}, "y": [1]}), true);
        assert!(a["x"]["sha256"].is_string() && a["y"]["sha256"].is_string(), "{a}");
        let a = redact("esp_screenshot", &json!({"region": {"x": 1, "secret": 2}}), true);
        assert!(a["region"]["sha256"].is_string(), "{a}");
        // a number or boolean only where the schema allows one
        let a = redact("esp_type", &json!({"text": 123456789, "per_key_ms": 30}), true);
        assert!(a["text"]["sha256"].is_string(), "{a}");
        assert_eq!(a["per_key_ms"], 30);
        let a = redact("esp_control", &json!({"task_id": 42, "operation": true}), true);
        assert!(a["task_id"]["sha256"].is_string() && a["operation"]["sha256"].is_string(), "{a}");
        assert_eq!(redact("esp_keys", &json!({"allow_focus_change": true}), true)["allow_focus_change"], true);
    }

    #[test]
    fn rejected_arguments_are_hashed_whole() {
        let args = json!({"modifiers": ["client", "secret"], "x": 1.5});
        let l = logged("esp_click", &args, &Err(json!({"error": "bad_args"})), true);
        assert!(l["sha256"].is_string() && !l.to_string().contains("secret"), "{l}");
        // other errors and results keep the usual redaction; off keeps everything
        let ok = json!({"modifiers": ["ctrl"], "x": 1});
        assert_eq!(logged("esp_click", &ok, &Err(json!({"error": "user_interrupt"})), true), ok);
        assert_eq!(logged("esp_click", &args, &Err(json!({"error": "bad_args"})), false), args);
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
