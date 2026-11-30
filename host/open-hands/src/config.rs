//! `%APPDATA%\open_hands\config.toml` plus `OPEN_HANDS_<KEY>` environment overrides (SPEC 9).
//! A missing file means the defaults. A file or override that does not parse, has an
//! unknown key or a value out of range is reported (esp_status `config_error`) and the
//! defaults are used, so a typo can never switch a guard off.

use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

#[derive(Deserialize, Serialize, Debug, Clone, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// "auto" (by USB VID/PID) or a port name such as "COM7"; `--port` wins.
    pub port: String,
    /// Firmware watchdog: no frame for this long releases everything (500..10000).
    pub watchdog_ms: u16,
    /// The control lease ends after this long without actions (10..86400).
    pub lease_idle_s: u64,
    /// Act on a lock screen or UAC prompt (SPEC 7.3). Dangerous: see SPEC 12.
    pub allow_secure_desktop: bool,
    /// Act over an administrator window; its input is hidden from the guards.
    pub allow_elevated_foreground: bool,
    /// The audit log keeps only the length and SHA-256 of typed text.
    pub redact_text: bool,
    /// Default per_key_ms of esp_type (2..200).
    pub type_per_key_ms: u16,
    /// Default tolerance_px of the position tools (0..50).
    pub tolerance_px: i32,
    /// Default max_width of esp_screenshot (100..3840).
    pub screenshot_max_width: u32,
    /// esp_paste (SPEC 7.7): pasting replaces the user's clipboard, so it is opt-in.
    pub paste_enabled: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            port: "auto".into(),
            watchdog_ms: 1500,
            lease_idle_s: 300,
            allow_secure_desktop: false,
            allow_elevated_foreground: false,
            redact_text: true,
            type_per_key_ms: 12,
            tolerance_px: 1,
            screenshot_max_width: 1568,
            paste_enabled: false,
        }
    }
}

const KEYS: [&str; 10] = [
    "port",
    "watchdog_ms",
    "lease_idle_s",
    "allow_secure_desktop",
    "allow_elevated_foreground",
    "redact_text",
    "type_per_key_ms",
    "tolerance_px",
    "screenshot_max_width",
    "paste_enabled",
];

pub fn path() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("open_hands").join("config.toml")
}

/// OPEN_HANDS_* variables that are not configuration keys.
const OTHER_VARS: [&str; 4] = ["OPEN_HANDS_GUARD_LOG", "OPEN_HANDS_FUZZ_SECS", "OPEN_HANDS_FUZZ_SEED", "OPEN_HANDS_ESPTOOL_DIR"];

/// Parse a file's text and the overrides `env(KEY)`; `vars` are the names of all OPEN_HANDS_*
/// variables set, so that a misspelt one is an error too. Err names what is wrong.
fn parse(file: Option<&str>, env: impl Fn(&str) -> Option<String>, vars: &[String]) -> Result<Config, String> {
    let known = |v: &String| OTHER_VARS.contains(&v.as_str()) || KEYS.iter().any(|k| *v == format!("OPEN_HANDS_{}", k.to_ascii_uppercase()));
    if let Some(v) = vars.iter().find(|v| !known(v)) {
        return Err(format!("unknown variable {v}"));
    }
    let mut t: toml::Table = match file {
        Some(s) => s.parse().map_err(|e| format!("{}: {e}", path().display()))?,
        None => toml::Table::new(),
    };
    for k in KEYS {
        let Some(v) = env(&format!("OPEN_HANDS_{}", k.to_ascii_uppercase())) else { continue };
        // a bare word that is not a TOML value is a string (OPEN_HANDS_PORT=COM7)
        let v = format!("v = {v}").parse::<toml::Table>().ok().and_then(|mut t| t.remove("v")).unwrap_or(toml::Value::String(v));
        t.insert(k.into(), v);
    }
    let c: Config = t.try_into().map_err(|e: toml::de::Error| e.message().to_string())?;
    let bad = |k: &str, range: &str| Err(format!("{k} must be {range}"));
    if !(500..=10_000).contains(&c.watchdog_ms) {
        return bad("watchdog_ms", "500..10000");
    }
    if !(10..=86_400).contains(&c.lease_idle_s) {
        return bad("lease_idle_s", "10..86400");
    }
    if !(2..=200).contains(&c.type_per_key_ms) {
        return bad("type_per_key_ms", "2..200");
    }
    if !(0..=50).contains(&c.tolerance_px) {
        return bad("tolerance_px", "0..50");
    }
    if !(100..=3840).contains(&c.screenshot_max_width) {
        return bad("screenshot_max_width", "100..3840");
    }
    Ok(c)
}

static CONFIG: OnceLock<(Config, Option<String>)> = OnceLock::new();

fn loaded() -> &'static (Config, Option<String>) {
    CONFIG.get_or_init(|| {
        let file = std::fs::read_to_string(path()).ok();
        let vars: Vec<String> = std::env::vars_os()
            .filter_map(|(k, _)| k.into_string().ok())
            .filter(|k| k.to_ascii_uppercase().starts_with("OPEN_HANDS_"))
            .collect();
        match parse(file.as_deref(), |k| std::env::var(k).ok(), &vars) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e)),
        }
    })
}

/// The configuration of this process, read once.
pub fn get() -> &'static Config {
    &loaded().0
}

/// Why the configuration was not used, if it was not.
pub fn error() -> Option<&'static str> {
    loaded().1.as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
    }

    fn parse(file: Option<&str>, e: impl Fn(&str) -> Option<String>) -> Result<Config, String> {
        super::parse(file, e, &[])
    }

    #[test]
    fn a_misspelt_variable_is_an_error() {
        let vars = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let e = super::parse(None, env(&[]), &vars(&["OPEN_HANDS_ALLOW_SECURE_DESTKOP"])).unwrap_err();
        assert!(e.contains("OPEN_HANDS_ALLOW_SECURE_DESTKOP"), "{e}");
        assert!(super::parse(None, env(&[]), &vars(&["OPEN_HANDS_GUARD_LOG", "OPEN_HANDS_PORT"])).is_ok());
    }

    #[test]
    fn defaults_file_and_overrides() {
        assert_eq!(parse(None, env(&[])), Ok(Config::default()));
        let c = parse(Some("lease_idle_s = 60\nport = \"COM7\""), env(&[("OPEN_HANDS_LEASE_IDLE_S", "120")])).unwrap();
        assert_eq!((c.lease_idle_s, c.port.as_str(), c.tolerance_px), (120, "COM7", 1));
        let c = parse(None, env(&[("OPEN_HANDS_PORT", "COM9"), ("OPEN_HANDS_ALLOW_ELEVATED_FOREGROUND", "true")])).unwrap();
        assert_eq!((c.port.as_str(), c.allow_elevated_foreground), ("COM9", true));
    }

    #[test]
    fn typos_and_ranges_are_errors() {
        assert!(parse(Some("allow_secure_destkop = true"), env(&[])).unwrap_err().contains("allow_secure_destkop"));
        assert!(parse(Some("watchdog_ms = 100"), env(&[])).unwrap_err().contains("watchdog_ms"));
        assert!(parse(Some("redact_text = \"no\""), env(&[])).is_err());
        assert!(parse(None, env(&[("OPEN_HANDS_TOLERANCE_PX", "-1")])).is_err());
        assert!(parse(Some("lease_idle_s = "), env(&[])).is_err());
    }
}
