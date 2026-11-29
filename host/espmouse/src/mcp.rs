//! `espmouse mcp`: MCP server over stdio (SPEC 8). Tool schemas come from the argument types
//! in dispatch.rs; calls run in the dispatcher with an abort switch that MCP cancellation
//! (`notifications/cancelled`) flips.

use crate::device::Error as DevError;
use crate::dispatch::{
    ButtonArgs, CalibrateArgs, ClickArgs, Conn, ControlArgs, Ctl, DragArgs, Esp, KeysArgs, MoveArgs, ScrollArgs,
};
use crate::win;
use rmcp::handler::server::common::{schema_for_empty_input, schema_for_type};
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult, PaginatedRequestParams,
    ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use schemars::JsonSchema;
use serde_json::{json, Value};
use std::sync::Arc;

fn tool<T: JsonSchema + 'static>(name: &'static str, description: &'static str) -> Tool {
    Tool::new(name, description, schema_for_type::<T>())
}

fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "esp_status",
            "State of the espmouse hardware mouse/keyboard: device (firmware, armed = stop button not pressed, USB), \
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
             user_interrupt means the user took over: ask before resuming.",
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

pub struct Front {
    esp: Arc<Esp>,
    conn: Conn,
}

impl ServerHandler for Front {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("espmouse", env!("CARGO_PKG_VERSION")))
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
        let ctl = Ctl::new();
        let (esp, conn) = (self.esp.clone(), self.conn);
        let watch = {
            let (esp, ctl, ct) = (esp.clone(), ctl.clone(), ctx.ct.clone());
            tokio::spawn(async move {
                ct.cancelled().await;
                esp.interrupt(Some(&ctl), "cancelled");
            })
        };
        let (name, args) = (req.name.to_string(), Value::Object(req.arguments.unwrap_or_default()));
        let r = tokio::task::spawn_blocking(move || esp.call_tool(conn, &name, args, &ctl)).await;
        watch.abort();
        let r = r.unwrap_or_else(|e| Err(json!({"error": "internal", "message": e.to_string(), "retryable": false})));
        Ok(match r {
            Ok(v) => CallToolResult::structured(v),
            Err(v) => CallToolResult::structured_error(v),
        }
        .into())
    }
}

pub fn run(port: Option<String>) -> Result<bool, DevError> {
    win::set_dpi_aware();
    let esp = Arc::new(Esp::new(port));
    let guard = esp.clone();
    win::start_guards(move |g| guard.on_guard(g));
    let io = |e: std::io::Error| DevError::Io(e.to_string());
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(io)?;
    rt.block_on(async {
        let svc = Front { esp, conn: 0 }.serve(rmcp::transport::stdio()).await.map_err(|e| DevError::Io(e.to_string()))?;
        svc.waiting().await.map_err(|e| DevError::Io(e.to_string()))?;
        Ok(true)
    })
}
