//! `oh install` / `uninstall [--dry-run]` (SPEC 9.1): copy this binary to the user's
//! bin folder and register it as the MCP server "open_hands" in the clients found (Claude Code
//! through its CLI, Claude Desktop and Cursor in their JSON, Codex CLI by appending a table).
//! The edits are pure functions over the file contents (tested); `write` adds the backup, the
//! conflict check and the atomic replace.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, PartialEq)]
enum Outcome {
    Added,
    Updated,
    Unchanged,
    Removed,
    NotFound,
    Manual(String),
    Failed(String),
}

fn env_path(var: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(var).unwrap_or_default())
}

/// Where the installed binary lives (what the clients run).
fn target() -> PathBuf {
    env_path("LOCALAPPDATA").join("open_hands").join("bin").join("oh.exe")
}

fn same_path(a: &str, b: &Path) -> bool {
    a.eq_ignore_ascii_case(&b.to_string_lossy())
}

// ---- JSON clients (Claude Desktop, Cursor) -------------------------------------------------

const BOM: &[u8] = b"\xEF\xBB\xBF";

fn ours_json(v: &Value, exe: &Path) -> bool {
    v["command"].as_str().is_some_and(|c| same_path(c, exe)) && v["args"] == json!(["mcp"])
}

/// The new file contents, or None when nothing changes. Other keys and their order stay.
fn json_edit(before: Option<&[u8]>, install: bool, exe: &Path) -> Result<(Outcome, Option<Vec<u8>>), String> {
    let (bom, body) = match before {
        Some(b) if b.starts_with(BOM) => (true, &b[3..]),
        Some(b) => (false, b),
        None if !install => return Ok((Outcome::NotFound, None)),
        None => (false, &b"{}"[..]),
    };
    let mut root: Value = serde_json::from_slice(body).map_err(|e| format!("not valid JSON ({e}); left as it is"))?;
    let Some(obj) = root.as_object_mut() else { return Err("the top level is not a JSON object; left as it is".into()) };
    let servers = obj.entry("mcpServers").or_insert_with(|| json!({}));
    let Some(servers) = servers.as_object_mut() else { return Err("mcpServers is not an object; left as it is".into()) };
    let outcome = match (install, servers.get("open_hands")) {
        (true, Some(v)) if ours_json(v, exe) => return Ok((Outcome::Unchanged, None)),
        (true, had) => {
            let o = if had.is_some() { Outcome::Updated } else { Outcome::Added };
            servers.insert("open_hands".into(), json!({"command": exe.to_string_lossy(), "args": ["mcp"]}));
            o
        }
        (false, None) => return Ok((Outcome::NotFound, None)),
        (false, Some(v)) if !ours_json(v, exe) => {
            return Ok((Outcome::Manual("the open_hands entry runs another command; left as it is".into()), None))
        }
        (false, Some(_)) => {
            servers.remove("open_hands");
            Outcome::Removed
        }
    };
    let mut out = if bom { BOM.to_vec() } else { vec![] };
    out.extend(serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?);
    out.push(b'\n');
    Ok((outcome, Some(out)))
}

// ---- Codex CLI (~/.codex/config.toml) ------------------------------------------------------

const CODEX_HEADER: &str = "[mcp_servers.open_hands]";

fn codex_snippet(exe: &Path) -> String {
    format!("{CODEX_HEADER}\ncommand = {}\nargs = [\"mcp\"]\n", toml::Value::String(exe.to_string_lossy().into_owned()))
}

fn codex_entry(t: &toml::Table) -> Option<&toml::Value> {
    t.get("mcp_servers")?.get("open_hands")
}

fn ours_toml(v: &toml::Value, exe: &Path) -> bool {
    v.get("command").and_then(|c| c.as_str()).is_some_and(|c| same_path(c, exe))
        && v.get("args").and_then(|a| a.as_array()).is_some_and(|a| a.len() == 1 && a[0].as_str() == Some("mcp"))
}

/// Appends or removes the [mcp_servers.open_hands] table as text, so comments and formatting
/// elsewhere stay; anything it cannot do safely is `Manual` with the snippet.
fn codex_edit(text: &str, install: bool, exe: &Path) -> Result<(Outcome, Option<String>), String> {
    let t: toml::Table = text.parse().map_err(|e| format!("not valid TOML ({e}); left as it is"))?;
    let manual = |why: &str| Outcome::Manual(format!("{why}; add by hand:\n{}", codex_snippet(exe)));
    match (install, codex_entry(&t)) {
        (true, Some(v)) if ours_toml(v, exe) => Ok((Outcome::Unchanged, None)),
        (true, Some(_)) => Ok((manual("[mcp_servers.open_hands] runs another command"), None)),
        (true, None) => {
            let sep = if text.is_empty() || text.ends_with("\n\n") { "" } else if text.ends_with('\n') { "\n" } else { "\n\n" };
            let new = format!("{text}{sep}{}", codex_snippet(exe));
            match new.parse::<toml::Table>() {
                Ok(n) if codex_entry(&n).is_some_and(|v| ours_toml(v, exe)) => Ok((Outcome::Added, Some(new))),
                _ => Ok((manual("mcp_servers is written in a form a table cannot be appended to"), None)),
            }
        }
        (false, None) => Ok((Outcome::NotFound, None)),
        (false, Some(v)) if !ours_toml(v, exe) => Ok((Outcome::Manual("the open_hands entry runs another command; left as it is".into()), None)),
        (false, Some(_)) => {
            // from the header line to the next table header (or the end)
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            let Some(start) = lines.iter().position(|l| l.trim() == CODEX_HEADER) else {
                return Ok((Outcome::Manual("the open_hands entry is not a [mcp_servers.open_hands] table; remove it by hand".into()), None));
            };
            let end = (start + 1..lines.len()).find(|&i| lines[i].trim_start().starts_with('[')).unwrap_or(lines.len());
            let start = if start > 0 && lines[start - 1].trim().is_empty() { start - 1 } else { start };
            let new: String = lines[..start].iter().chain(&lines[end..]).copied().collect();
            match new.parse::<toml::Table>() {
                Ok(n) if codex_entry(&n).is_none() => Ok((Outcome::Removed, Some(new))),
                _ => Ok((Outcome::Manual("could not remove the table safely; remove it by hand".into()), None)),
            }
        }
    }
}

// ---- files ---------------------------------------------------------------------------------

/// Backup, conflict check, atomic replace. `before` is what the edit was computed from.
fn write(path: &Path, before: Option<&[u8]>, new: &[u8]) -> Result<(), String> {
    let side = |ext: &str| {
        let mut p = path.as_os_str().to_owned();
        p.push(ext);
        PathBuf::from(p)
    };
    if let Some(b) = before {
        std::fs::write(side(".bak"), b).map_err(|e| format!("backup: {e}"))?;
    } else if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = side(".tmp");
    std::fs::write(&tmp, new).map_err(|e| e.to_string())?;
    // the client may have saved the file since we read it: never overwrite that
    if std::fs::read(path).ok().as_deref() != before {
        let _ = std::fs::remove_file(&tmp);
        return Err("the file changed while installing (the client saved it); close the client and run again".into());
    }
    std::fs::rename(&tmp, path).map_err(|e| e.to_string())
}

fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

fn json_client(path: &Path, install: bool, dry: bool, exe: &Path) -> Outcome {
    let run = || -> Result<Outcome, String> {
        let before = read(path)?;
        let (o, new) = json_edit(before.as_deref(), install, exe)?;
        if let (Some(new), false) = (new, dry) {
            write(path, before.as_deref(), &new)?;
        }
        Ok(o)
    };
    run().unwrap_or_else(Outcome::Failed)
}

fn codex(path: &Path, install: bool, dry: bool, exe: &Path) -> Outcome {
    let run = || -> Result<Outcome, String> {
        let Some(before) = read(path)? else { return Ok(Outcome::NotFound) };
        let text = String::from_utf8(before.clone()).map_err(|_| "not UTF-8; left as it is".to_string())?;
        let (o, new) = codex_edit(&text, install, exe)?;
        if let (Some(new), false) = (new, dry) {
            write(path, Some(&before), new.as_bytes())?;
        }
        Ok(o)
    };
    run().unwrap_or_else(Outcome::Failed)
}

/// Claude Desktop reads %APPDATA%\Claude, the Store (MSIX) build may read a private copy.
fn claude_desktop_files() -> Vec<PathBuf> {
    let main = env_path("APPDATA").join("Claude").join("claude_desktop_config.json");
    let mut found: Vec<PathBuf> = std::fs::read_dir(env_path("LOCALAPPDATA").join("Packages"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("Claude_"))
        .map(|e| e.path().join("LocalCache").join("Roaming").join("Claude").join("claude_desktop_config.json"))
        .filter(|p| p.exists())
        .collect();
    if main.exists() || (found.is_empty() && main.parent().is_some_and(Path::exists)) {
        found.insert(0, main);
    }
    found
}

// ---- Claude Code (through its CLI) ---------------------------------------------------------

/// `claude` from PATH (claude.exe, or claude.cmd from npm).
fn claude_cli() -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?)
        .flat_map(|d| ["claude.exe", "claude.cmd"].map(|n| d.join(n)))
        .find(|p| p.is_file())
}

/// From `claude mcp get open_hands` output: (a user-scope entry, that entry runs `exe mcp`).
fn claude_get(stdout: &str, exe: &Path) -> (bool, bool) {
    let field = |name: &str| stdout.lines().find_map(|l| l.trim().strip_prefix(name)).map(str::trim);
    let user = field("Scope:").is_some_and(|s| s.starts_with("User"));
    let ours = field("Command:").is_some_and(|c| same_path(c, exe)) && field("Args:") == Some("mcp");
    (user, user && ours)
}

fn claude_code(install: bool, dry: bool, exe: &Path) -> Outcome {
    let Some(cli) = claude_cli() else { return Outcome::NotFound };
    let home = env_path("USERPROFILE");
    let run = |args: &[&str]| Command::new(&cli).args(args).current_dir(&home).output();
    let get = match run(&["mcp", "get", "open_hands"]) {
        Ok(o) => o,
        Err(e) => return Outcome::Failed(format!("claude mcp get: {e}")),
    };
    let (user, ours) = if get.status.success() { claude_get(&String::from_utf8_lossy(&get.stdout), exe) } else { (false, false) };
    let exe_s = exe.to_string_lossy();
    match (install, user, ours) {
        (true, _, true) => Outcome::Unchanged,
        (false, false, _) => Outcome::NotFound,
        (false, true, false) => Outcome::Manual("the open_hands entry runs another command; left as it is".into()),
        _ if dry => if install { if user { Outcome::Updated } else { Outcome::Added } } else { Outcome::Removed },
        _ => {
            if user {
                match run(&["mcp", "remove", "open_hands", "-s", "user"]) {
                    Ok(o) if o.status.success() => {}
                    Ok(o) => return Outcome::Failed(format!("claude mcp remove: {}", String::from_utf8_lossy(&o.stderr).trim())),
                    Err(e) => return Outcome::Failed(format!("claude mcp remove: {e}")),
                }
            }
            if !install {
                return Outcome::Removed;
            }
            match run(&["mcp", "add", "-s", "user", "open_hands", "--", &exe_s, "mcp"]) {
                Ok(o) if o.status.success() => if user { Outcome::Updated } else { Outcome::Added },
                Ok(o) => Outcome::Failed(format!("claude mcp add: {}", String::from_utf8_lossy(&o.stderr).trim())),
                Err(e) => Outcome::Failed(format!("claude mcp add: {e}")),
            }
        }
    }
}

// ---- binary --------------------------------------------------------------------------------

fn copy_binary(dry: bool) -> Outcome {
    let exe = target();
    let me = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return Outcome::Failed(e.to_string()),
    };
    if std::fs::canonicalize(&me).ok() == std::fs::canonicalize(&exe).ok() {
        return Outcome::Unchanged;
    }
    let had = exe.exists();
    if dry {
        return if had { Outcome::Updated } else { Outcome::Added };
    }
    let (old, new) = (exe.with_extension("exe.old"), exe.with_extension("exe.new"));
    let run = || -> std::io::Result<()> {
        std::fs::create_dir_all(exe.parent().unwrap())?;
        // the whole copy first: a full disk leaves the installed binary as it was
        std::fs::copy(&me, &new)?;
        if had {
            match std::fs::remove_file(&old) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    let _ = std::fs::remove_file(&new);
                    return Err(e);
                }
                _ => {}
            }
            std::fs::rename(&exe, &old)?; // works while a leader still runs the old file
        }
        std::fs::rename(&new, &exe).inspect_err(|_| {
            if had {
                let _ = std::fs::rename(&old, &exe); // put the old one back
            }
        })
    };
    match run() {
        Ok(()) => if had { Outcome::Updated } else { Outcome::Added },
        Err(e) => Outcome::Failed(format!("{e} (an open_hands process may still run {}: close its MCP host)", old.display())),
    }
}

/// The release bundle's firmware folder goes next to the installed binary, so `oh
/// update-firmware` always has the image of its own version (SPEC 16 M12).
fn copy_firmware(dry: bool, exe: &Path) -> Outcome {
    let Some(src) = std::env::current_exe().ok().and_then(|me| me.parent().map(|p| p.join("firmware"))) else { return Outcome::NotFound };
    let dst = exe.with_file_name("firmware");
    if !src.join("open_hands.bin").is_file() || std::fs::canonicalize(&src).ok() == std::fs::canonicalize(&dst).ok() {
        return Outcome::NotFound;
    }
    if dry {
        return if dst.exists() { Outcome::Updated } else { Outcome::Added };
    }
    let had = dst.exists();
    let run = || -> std::io::Result<()> {
        std::fs::create_dir_all(&dst)?;
        for e in std::fs::read_dir(&src)? {
            let e = e?;
            if e.file_type()?.is_file() {
                std::fs::copy(e.path(), dst.join(e.file_name()))?;
            }
        }
        Ok(())
    };
    match run() {
        Ok(()) => if had { Outcome::Updated } else { Outcome::Added },
        Err(e) => Outcome::Failed(e.to_string()),
    }
}

pub fn run(uninstall: bool, dry: bool) -> Result<bool, crate::device::Error> {
    let exe = target();
    let install = !uninstall;
    let mut rows: Vec<(String, Outcome)> = vec![];
    if install {
        let o = copy_binary(dry);
        let failed = matches!(o, Outcome::Failed(_));
        rows.push((format!("binary {}", exe.display()), o));
        if failed {
            // the clients would point at a missing or old binary: register nothing
            rows.push(("clients".into(), Outcome::Manual("not registered because the binary could not be installed".into())));
            return Ok(report(&rows, dry, install, &exe));
        }
    }
    if install {
        rows.push((format!("firmware {}", exe.with_file_name("firmware").display()), copy_firmware(dry, &exe)));
    }
    rows.push(("Claude Code (user scope)".into(), claude_code(install, dry, &exe)));
    let desktop = claude_desktop_files();
    if desktop.is_empty() {
        rows.push(("Claude Desktop".into(), Outcome::NotFound));
    }
    for p in desktop {
        rows.push((format!("Claude Desktop {}", p.display()), json_client(&p, install, dry, &exe)));
    }
    let cursor = env_path("USERPROFILE").join(".cursor");
    rows.push(("Cursor".into(), if cursor.is_dir() { json_client(&cursor.join("mcp.json"), install, dry, &exe) } else { Outcome::NotFound }));
    rows.push(("Codex CLI".into(), codex(&env_path("USERPROFILE").join(".codex").join("config.toml"), install, dry, &exe)));
    Ok(report(&rows, dry, install, &exe))
}

/// Prints one line per row; false when anything failed.
fn report(rows: &[(String, Outcome)], dry: bool, install: bool, exe: &Path) -> bool {
    let mut ok = true;
    for (what, o) in rows {
        let (word, detail) = match o {
            Outcome::Added => ("added", ""),
            Outcome::Updated => ("updated", ""),
            Outcome::Unchanged => ("unchanged", ""),
            Outcome::Removed => ("removed", ""),
            Outcome::NotFound => ("not_found", ""),
            Outcome::Manual(d) => ("manual", d.as_str()),
            Outcome::Failed(d) => {
                ok = false;
                ("failed", d.as_str())
            }
        };
        println!("{word:10} {what}{}{detail}", if detail.is_empty() { "" } else { ": " });
    }
    if dry {
        println!("(dry run: nothing was written)");
    } else if install {
        println!("Restart the MCP clients to load open_hands.");
    } else {
        println!("The binary stays in {} (a running open_hands may hold it); delete it by hand.", exe.parent().unwrap().display());
    }
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe() -> PathBuf {
        PathBuf::from(r"C:\Users\u\AppData\Local\open_hands\bin\oh.exe")
    }

    fn edit(before: &str, install: bool) -> (Outcome, Option<String>) {
        let (o, new) = json_edit(Some(before.as_bytes()), install, &exe()).unwrap();
        (o, new.map(|b| String::from_utf8(b).unwrap()))
    }

    #[test]
    fn json_add_update_unchanged_keep_other_keys_in_order() {
        let before = r#"{"zeta": 1, "mcpServers": {"b": {"command": "b.exe"}, "a": {}}, "alpha": [1, 2]}"#;
        let (o, new) = edit(before, true);
        assert_eq!(o, Outcome::Added);
        let new = new.unwrap();
        let v: Value = serde_json::from_str(&new).unwrap();
        assert!(ours_json(&v["mcpServers"]["open_hands"], &exe()));
        // order of the keys as in the file, the new entry last
        let keys = |s: &str, ks: &[&str]| ks.iter().map(|k| s.find(&format!("\"{k}\"")).unwrap()).collect::<Vec<_>>();
        let pos = keys(&new, &["zeta", "mcpServers", "b", "a", "open_hands", "alpha"]);
        assert!(pos.windows(2).all(|w| w[0] < w[1]), "{new}");
        assert_eq!(edit(&new, true), (Outcome::Unchanged, None));
        let other = r#"{"mcpServers": {"open_hands": {"command": "C:\\old\\oh.exe", "args": ["mcp"]}}}"#;
        assert_eq!(edit(other, true).0, Outcome::Updated);
        // a missing file becomes one with just the entry
        let (o, new) = json_edit(None, true, &exe()).unwrap();
        assert_eq!(o, Outcome::Added);
        assert!(ours_json(&serde_json::from_slice::<Value>(&new.unwrap()).unwrap()["mcpServers"]["open_hands"], &exe()));
    }

    #[test]
    fn json_bad_files_are_left_alone_and_bom_kept() {
        assert!(json_edit(Some(b"{not json"), true, &exe()).is_err());
        assert!(json_edit(Some(b"[1]"), true, &exe()).is_err());
        assert!(json_edit(Some(br#"{"mcpServers": 3}"#), true, &exe()).is_err());
        let (_, new) = json_edit(Some(b"\xEF\xBB\xBF{}"), true, &exe()).unwrap();
        assert!(new.unwrap().starts_with(BOM));
    }

    #[test]
    fn json_uninstall_removes_only_our_entry() {
        let ours = format!(r#"{{"mcpServers": {{"x": {{}}, "open_hands": {{"command": {}, "args": ["mcp"]}}}}}}"#, json!(exe().to_string_lossy()));
        let (o, new) = edit(&ours, false);
        assert_eq!(o, Outcome::Removed);
        assert_eq!(serde_json::from_str::<Value>(&new.unwrap()).unwrap(), json!({"mcpServers": {"x": {}}}));
        let manual = r#"{"mcpServers": {"open_hands": {"command": "D:\\dev\\oh.exe", "args": ["mcp"]}}}"#;
        assert!(matches!(edit(manual, false), (Outcome::Manual(_), None)));
        assert_eq!(edit("{}", false), (Outcome::NotFound, None));
        assert_eq!(json_edit(None, false, &exe()).unwrap(), (Outcome::NotFound, None));
    }

    #[test]
    fn codex_append_and_remove_keep_the_rest() {
        let text = "# my settings\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"o\" # keep\n";
        let (o, new) = codex_edit(text, true, &exe()).unwrap();
        assert_eq!(o, Outcome::Added);
        let new = new.unwrap();
        assert!(new.starts_with(text) && new.contains(CODEX_HEADER), "{new}");
        assert_eq!(codex_edit(&new, true, &exe()).unwrap(), (Outcome::Unchanged, None));
        let (o, back) = codex_edit(&new, false, &exe()).unwrap();
        assert_eq!((o, back.as_deref()), (Outcome::Removed, Some(text)));
        // a table after ours stays
        let mid = format!("{}\n[profiles.a]\nmodel = \"y\"\n", new.trim_end());
        let (_, back) = codex_edit(&mid, false, &exe()).unwrap();
        assert_eq!(back.unwrap(), format!("{}\n[profiles.a]\nmodel = \"y\"\n", text.trim_end()));
    }

    #[test]
    fn codex_cases_it_does_not_rewrite() {
        let inline = "mcp_servers = { other = { command = \"o\" } }\n";
        assert!(matches!(codex_edit(inline, true, &exe()).unwrap(), (Outcome::Manual(_), None)));
        let foreign = "[mcp_servers.open_hands]\ncommand = \"D:/x.exe\"\nargs = [\"mcp\"]\n";
        assert!(matches!(codex_edit(foreign, true, &exe()).unwrap(), (Outcome::Manual(_), None)));
        assert!(matches!(codex_edit(foreign, false, &exe()).unwrap(), (Outcome::Manual(_), None)));
        assert!(codex_edit("not = = toml", true, &exe()).is_err());
        assert_eq!(codex_edit("", false, &exe()).unwrap(), (Outcome::NotFound, None));
    }

    #[test]
    fn claude_get_needs_user_scope_and_our_command() {
        let out = |scope: &str, cmd: &str| {
            format!("open_hands:\n  Scope: {scope}\n  Status: ok\n  Type: stdio\n  Command: {cmd}\n  Args: mcp\n  Environment:\n")
        };
        let e = exe();
        let me = e.to_string_lossy();
        assert_eq!(claude_get(&out("User config (available in all your projects)", &me), &e), (true, true));
        assert_eq!(claude_get(&out("Local config (private to you in this project)", &me), &e), (false, false));
        assert_eq!(claude_get(&out("User config", r"D:\other.exe"), &e), (true, false));
    }
}
