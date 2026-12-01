//! `oh mcp`: MCP server over stdio (SPEC 8). Tool schemas come from the argument types
//! in dispatch.rs. Calls run in the dispatcher of this process when it is the leader, else
//! in the leader's over its pipe (leader.rs); MCP cancellation (`notifications/cancelled`)
//! aborts the running call either way.

use crate::device::Error as DevError;
use crate::dispatch::{
    fail, names, ButtonArgs, CalibrateArgs, ClickArgs, Conn, ControlArgs, Ctl, DragArgs, Esp, KeysArgs, MediaArgs, MoveArgs,
    PasteArgs, ScrollArgs, TypeArgs, BUTTON_NAMES, MOD_NAMES,
};
use crate::keymap;
use crate::shot::{ScreenshotArgs, Shots};
use crate::leader::{self, ConnectError, Remote};
use crate::win;
use rmcp::handler::server::common::{schema_for_empty_input, schema_for_type};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde_json::{json, Value};
use std::hash::BuildHasher;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

fn tool<T: JsonSchema + 'static>(name: &'static str, description: &'static str) -> Tool {
    Tool::new(name, description, schema_for_type::<T>())
}

/// The JSON types a tool's input schema allows for `field` ("integer", "string", ...; an enum
/// given by reference has none), or None when the tool does not declare the field. The audit
/// keeps only declared fields, and a number or boolean only where the schema allows one.
pub fn field_types(tool: &str, field: &str) -> Option<&'static [String]> {
    type Fields = std::collections::HashMap<String, Vec<String>>;
    static ALL: std::sync::OnceLock<std::collections::HashMap<String, Fields>> = std::sync::OnceLock::new();
    fn types(v: &Value) -> Vec<String> {
        let own = match &v["type"] {
            Value::String(t) => vec![t.clone()],
            Value::Array(a) => a.iter().filter_map(|t| t.as_str().map(String::from)).collect(),
            _ => vec![],
        };
        let alt = ["anyOf", "oneOf"].iter().filter_map(|k| v[*k].as_array()).flatten().flat_map(types);
        own.into_iter().chain(alt).collect()
    }
    let all = ALL.get_or_init(|| {
        tools()
            .into_iter()
            .map(|t| {
                let props = t.input_schema.get("properties").and_then(|p| p.as_object());
                (t.name.to_string(), props.map(|o| o.iter().map(|(k, v)| (k.clone(), types(v))).collect()).unwrap_or_default())
            })
            .collect()
    });
    all.get(tool)?.get(field).map(Vec::as_slice)
}

fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "esp_status",
            "State of the open_hands hardware mouse/keyboard: device (firmware, armed = stop button not pressed, USB), \
             calibration, control lease, monitors and cursor position (physical screen pixels), input desktop, recent \
             safety events. No lease needed.",
            schema_for_empty_input(),
        ),
        tool::<ControlArgs>(
            "esp_control",
            "Input lease. Every input tool needs the control_id from `begin`. control_busy means another task holds it: \
             do not retry in a loop. The lease expires after 300 s without actions.",
        ),
        tool::<MoveArgs>(
            "esp_move",
            "Move the mouse cursor to (x, y) in physical screen pixels through the hardware mouse, then read the real \
             cursor position. Fails with position_mismatch when it lands farther than tolerance_px. Input tools refuse \
             to run on a lock screen or UAC prompt, over an administrator window, or while the user holds a key; \
             user_interrupt means the user took over: ask before resuming. Positions are physical screen pixels, \
             or with coords \"screenshot\" and a screenshot_id pixels of that esp_screenshot image.",
        ),
        tool::<ClickArgs>(
            "esp_click",
            "Click through the hardware mouse. With x and y it first moves there and verifies the cursor; when the \
             cursor misses by more than tolerance_px it does NOT click (position_mismatch). Coordinates are physical \
             screen pixels. The receipt does not confirm what the click did: check the screen.",
        ),
        tool::<DragArgs>(
            "esp_drag",
            "Drag with a mouse button: moves to the start and verifies it (no press on a miss), presses, moves to the \
             end over duration_ms, verifies the end with the button still down, then releases. A miss at the end \
             still releases and fails with position_mismatch. Physical screen pixels.",
        ),
        tool::<ScrollArgs>(
            "esp_scroll",
            "Scroll the mouse wheel (up/down) or the horizontal wheel (left/right) by `amount` notches, at the cursor \
             or first at (x, y) with the same verification as esp_click.",
        ),
        tool::<ButtonArgs>(
            "esp_button",
            "Press and hold (down) or release (up) a mouse button, e.g. for a drag made of several esp_move calls. \
             The device releases it after 30 s; held_input_released or user_interrupt on a later call means it was \
             released: start over. Other tools refuse a button held this way (button_held).",
        ),
        tool::<KeysArgs>(
            "esp_keys",
            "Press a keyboard shortcut (combo) or a sequence of shortcuts on the hardware keyboard, e.g. \"ctrl+s\" or \
             [\"ctrl+a\", \"delete\"]. Letters follow the layout of the foreground window. The keyboard is never left \
             held. In a sequence a foreground window change stops it (focus_changed, with steps_done) unless \
             allow_focus_change. For text use esp_type.",
        ),
        tool::<TypeArgs>(
            "esp_type",
            "Type text on the hardware keyboard through the layout of the foreground window (Caps Lock is \
             compensated, never toggled). The whole text is checked first: unmappable_text lists characters that \
             cannot be typed and nothing is typed. Stops with focus_changed or layout_changed (steps_done = keys \
             sent) when the foreground window or its layout changes. Click into the target field first and check \
             the screen afterwards.",
        ),
        tool::<PasteArgs>(
            "esp_paste",
            "Paste text through the clipboard: any Unicode (emoji, other scripts), as fast as one shortcut. Puts the \
             text on the clipboard (excluded from clipboard history) and presses ctrl+v once in the foreground \
             window. The text replaces the user's clipboard and stays there. Off unless the user enabled it \
             (paste_disabled: use esp_type). Nothing is pasted when the clipboard or the foreground window changes \
             first (clipboard_changed, focus_changed). Click into the target field first and check the screen.",
        ),
        tool::<MediaArgs>(
            "esp_media",
            "Press a media key on the hardware device: mute, volume_up, volume_down, play_pause, next_track, \
             previous_track, stop; count presses (e.g. 5 volume steps). Works whatever window is in front. Needs \
             firmware 0.3.0 (firmware_incompatible otherwise).",
        ),
        tool::<ScreenshotArgs>(
            "esp_screenshot",
            "Screenshot of a monitor (default the primary one) or a region, scaled to max_width. The result gives \
             screenshot_id, origin and scale: pass coords \"screenshot\" with that screenshot_id to the position \
             tools to click what you see in the image. No lease needed.",
        ),
        Tool::new(
            "esp_input_status",
            "Input state without acting: cursor, foreground window (pid, exe, title, rect), keys and buttons held \
             in Windows and on the device, Caps Lock, keyboard layout, input desktop. No lease needed.",
            schema_for_empty_input(),
        ),
        tool::<CalibrateArgs>(
            "esp_calibrate",
            "Measure the mapping from the hardware mouse to screen pixels (moves the cursor over a 3x3 grid and puts it \
             back). Done automatically before the first positional action and after a display change.",
        ),
        Tool::new(
            "esp_release_all",
            "Release every button and key on the device and abort the action in progress. Always allowed, for anyone, \
             no lease needed.",
            schema_for_empty_input(),
        ),
    ]
}

#[derive(Clone)]
enum Backend {
    /// This process is the leader: the dispatcher runs here (stdio client = connection 0).
    Local(Arc<Esp>),
    /// Another process is the leader: calls go over its pipe.
    Remote(Arc<Remote>),
}

pub struct Front {
    port: Option<String>,
    backend: tokio::sync::Mutex<Option<Backend>>,
    shots: Arc<Shots>,
}

/// SPEC 7.3: take the lock and lead, or connect to the leader; retried for a few seconds
/// while a leader is starting (lock taken, leader.json not written yet).
async fn elect(port: Option<String>) -> Result<Backend, Value> {
    let end = Instant::now() + Duration::from_secs(3);
    loop {
        if let Some(lock) = leader::try_lock() {
            Box::leak(Box::new(lock)); // held until the process exits; the OS frees it then
            let esp = Arc::new(Esp::new(port));
            let guard = esp.clone();
            win::start_guards(move |g| guard.on_guard(g));
            leader::serve(esp.clone()).map_err(|e| fail("device_error", format!("cannot serve other clients: {e}"), false).0)?;
            return Ok(Backend::Local(esp));
        }
        match Remote::connect().await {
            Ok(r) => return Ok(Backend::Remote(Arc::new(r))),
            Err(ConnectError::Untrusted(m)) => return Err(fail("ipc_untrusted_server", m, false).0),
            Err(ConnectError::NoLeader) if Instant::now() < end => tokio::time::sleep(Duration::from_millis(100)).await,
            Err(ConnectError::NoLeader) => {
                return Err(fail("device_not_found", "another open_hands holds the leader lock but serves no pipe", true).0)
            }
        }
    }
}

impl Front {
    async fn backend(&self) -> Result<Backend, Value> {
        let mut g = self.backend.lock().await;
        if matches!(&*g, Some(Backend::Remote(r)) if !r.alive()) {
            *g = None;
            // the leader is gone: spread the new election over 0..250 ms (SPEC 7.3)
            let jitter = std::collections::hash_map::RandomState::new().hash_one(Instant::now()) % 250;
            tokio::time::sleep(Duration::from_millis(jitter)).await;
        }
        if g.is_none() {
            *g = Some(elect(self.port.clone()).await?);
        }
        Ok(g.clone().unwrap())
    }
}

/// CLI status / release [--force] / calibrate (SPEC 7.3): through the leader, or as a
/// temporary leader when none runs. Prints the result as JSON.
pub fn cli(port: Option<String>, cmd: &str, force: bool) -> Result<bool, DevError> {
    win::set_dpi_aware();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| DevError::Io(e.to_string()))?;
    rt.block_on(async {
        let b = elect(port).await.map_err(|v| DevError::Io(v.to_string()))?;
        match &b {
            Backend::Local(_) => eprintln!("oh: no leader running, acting as a temporary leader"),
            Backend::Remote(r) => eprintln!("oh: through the leader, PID {}", r.leader_pid),
        }
        let r = match (cmd, force) {
            ("status", _) => call(&b, "esp_status", json!({}), None).await,
            ("release", true) => call(&b, "cli_release_force", json!({}), None).await,
            ("release", false) => call(&b, "esp_release_all", json!({}), None).await,
            _ => {
                let begin = json!({"operation": "begin", "task_id": "oh calibrate (CLI)"});
                match call(&b, "esp_control", begin, None).await {
                    Ok(v) => {
                        let id = v["control_id"].clone();
                        let r = call(&b, "esp_calibrate", json!({"control_id": id}), None).await;
                        let _ = call(&b, "esp_control", json!({"operation": "end", "control_id": id}), None).await;
                        r
                    }
                    Err(e) => Err(e),
                }
            }
        };
        let ok = r.is_ok();
        println!("{}", serde_json::to_string_pretty(&r.unwrap_or_else(|e| e)).unwrap_or_default());
        Ok(ok)
    })
}

/// CLI `update-firmware [path]` (SPEC 16 M12): through the leader like `release`.
pub fn update_firmware(port: Option<String>, path: std::path::PathBuf) -> Result<bool, DevError> {
    win::set_dpi_aware();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| DevError::Io(e.to_string()))?;
    rt.block_on(async {
        let b = elect(port).await.map_err(|v| DevError::Io(v.to_string()))?;
        eprintln!("oh: sending {} to the board...", path.display());
        let r = call(&b, "cli_update_firmware", json!({"path": path}), None).await;
        let r = match r {
            Ok(v) => {
                eprintln!(
                    "oh: firmware {} -> {} is on the board. Press BOOT twice quickly within 60 s to install it (once = cancel).",
                    v["from"].as_str().unwrap_or("?"),
                    v["to"].as_str().unwrap_or("?")
                );
                call(&b, "cli_update_wait", json!({}), None).await
            }
            Err(e) => Err(e),
        };
        let ok = r.as_ref().is_ok_and(|v| v["updated"] == true);
        println!("{}", serde_json::to_string_pretty(&r.unwrap_or_else(|e| e)).unwrap_or_default());
        Ok(ok)
    })
}

impl ServerHandler for Front {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("open_hands", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(tools()))
    }

    async fn call_tool(
        &self,
        req: CallToolRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let (name, mut args) = (req.name.to_string(), Value::Object(req.arguments.unwrap_or_default()));
        if !tools().iter().any(|t| t.name == name) {
            // the leader also serves CLI-only calls (cli_release_force): not for agents
            return Ok(CallToolResult::structured_error(fail("bad_args", format!("unknown tool {name}"), false).0).into());
        }
        if cfg!(not(windows)) {
            // the tools are listed (MCP registries check that), but the host runs on Windows only
            let e = fail("unsupported_platform", "open_hands drives the board from Windows only for now", false)
                .hint("Run the open_hands host on the Windows PC the board is plugged into; a Linux host is planned (ROADMAP).");
            return Ok(CallToolResult::structured_error(e.0).into());
        }
        if name == "esp_screenshot" {
            // needs neither the device nor the leader
            let shots = self.shots.clone();
            // GDI capture and encoding block for tens of ms: not on a runtime worker
            let r = tokio::task::spawn_blocking(move || {
                serde_json::from_value(args).map_err(|e| fail("bad_args", e.to_string(), false)).and_then(|a: ScreenshotArgs| shots.take(a))
            })
            .await
            .unwrap_or_else(|e| Err(fail("device_error", e.to_string(), false)));
            return Ok(match r {
                Ok((v, b64, mime)) => {
                    let mut r = CallToolResult::structured(v);
                    r.content.insert(0, ContentBlock::image(b64, mime));
                    r
                }
                Err(e) => CallToolResult::structured_error(e.0),
            }
            .into());
        }
        let aimed = match self.shots.to_screen(&mut args) {
            Ok(a) => a,
            Err(e) => return Ok(CallToolResult::structured_error(e.0).into()),
        };
        let backend = self.backend().await;
        let (role, leader_pid) = match &backend {
            Err(_) => ("none", 0),
            Ok(Backend::Remote(remote)) => ("client", remote.leader_pid),
            Ok(Backend::Local(_)) => ("leader", std::process::id() as u64),
        };
        let r = match &backend {
            _ if name == "esp_input_status" => Ok(input_status(backend.as_ref().ok()).await),
            Err(v) => Err(v.clone()),
            Ok(b) => call(b, &name, args.clone(), Some(&ctx.ct)).await,
        };
        // A cancel that lands after the call finished makes rmcp drop this reply, so the client
        // never learns what it got. For the two calls that leave state behind (a lease, a held
        // button) wait a moment for a cancel already on its way, then undo (SPEC 8).
        // ponytail: a cancel later than the grace period but processed before rmcp sends the
        // reply is not covered (microseconds inside rmcp's event loop).
        if let (Ok(b), Ok(v)) = (&backend, &r) {
            if let Some((tool, undo)) = undo_for(&name, &args, v) {
                let late = tokio::time::timeout(Duration::from_millis(50), ctx.ct.cancelled()).await.is_ok();
                if late {
                    let _ = call(b, tool, undo, None).await;
                }
            }
        }
        Ok(match r {
            Ok(mut v) => {
                if let Some(a) = aimed {
                    v["target_screenshot"] = a;
                }
                if name == "esp_status" {
                    v["ipc"] = json!({"role": role, "pid": std::process::id(), "leader_pid": leader_pid});
                }
                CallToolResult::structured(v)
            }
            Err(v) => CallToolResult::structured_error(v),
        }
        .into())
    }
}

/// esp_input_status: Windows state from this process, the device part from the leader.
async fn input_status(b: Option<&Backend>) -> Value {
    let dev = match b {
        Some(b) => call(b, "esp_status", json!({}), None).await.map(|s| s["device"].clone()).unwrap_or_else(|e| e),
        None => json!({"error": "device_not_found"}),
    };
    let (m, bt) = win::os_held();
    let c = win::cursor();
    json!({
        "cursor": {"x": c.0, "y": c.1},
        "foreground": win::foreground_info(),
        "foreground_elevated": win::foreground_elevated(),
        "windows_held": {"keys": names(m, &MOD_NAMES), "buttons": names(bt, &BUTTON_NAMES)},
        "device_held": {"keys": dev["mods_held"], "buttons": dev["buttons_held"]},
        "caps_lock": dev["caps_lock"],
        "layout": format!("{:08x}", keymap::foreground_layout() as usize),
        "input_desktop": win::input_desktop(),
        "device": dev,
    })
}

/// The leader's own stdio client.
const LOCAL: Conn = 0;

/// One tool call through the backend; `ct` = MCP cancellation of this call.
async fn call(b: &Backend, name: &str, args: Value, ct: Option<&CancellationToken>) -> Result<Value, Value> {
    let ct = ct.cloned().unwrap_or_default();
    match b {
        Backend::Remote(remote) => remote.call(name, args, ct.cancelled()).await,
        Backend::Local(esp) => {
            let ctl = Ctl::new();
            let watch = {
                let (esp, ctl) = (esp.clone(), ctl.clone());
                tokio::spawn(async move {
                    ct.cancelled().await;
                    esp.interrupt(Some(&ctl), "cancelled");
                })
            };
            let (esp, name) = (esp.clone(), name.to_string());
            let r = tokio::task::spawn_blocking(move || esp.call_tool(LOCAL, &name, args, &ctl)).await;
            watch.abort();
            r.unwrap_or_else(|e| Err(json!({"error": "internal", "message": e.to_string(), "retryable": false})))
        }
    }
}

/// The call that undoes a successful call whose reply the client will not see: a granted
/// lease or a button left down.
fn undo_for(name: &str, args: &Value, result: &Value) -> Option<(&'static str, Value)> {
    match (name, args["operation"].as_str(), args["state"].as_str()) {
        ("esp_control", Some("begin"), _) => Some(("esp_control", json!({"operation": "end", "control_id": result["control_id"]}))),
        ("esp_button", _, Some("down")) if result["changed"] == true => {
            Some(("esp_button", json!({"button": args["button"], "state": "up", "control_id": args["control_id"]})))
        }
        _ => None,
    }
}

pub fn run(port: Option<String>) -> Result<bool, DevError> {
    win::set_dpi_aware();
    let io = |e: std::io::Error| DevError::Io(e.to_string());
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(io)?;
    rt.block_on(async {
        let front = Front { port, backend: tokio::sync::Mutex::new(None), shots: Arc::default() };
        let svc = front.serve(rmcp::transport::stdio()).await.map_err(|e| DevError::Io(e.to_string()))?;
        svc.waiting().await.map_err(|e| DevError::Io(e.to_string()))?;
        Ok(true)
    })
}
