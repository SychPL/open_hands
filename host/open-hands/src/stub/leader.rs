//! Leader election on systems other than Windows: not implemented yet (ROADMAP, Linux host).
//! There is no IPC: no process becomes a leader and none finds one.

use crate::dispatch::Esp;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn try_lock() -> Option<std::fs::File> {
    None
}

pub fn serve(_esp: Arc<Esp>) -> std::io::Result<()> {
    Err(std::io::Error::new(std::io::ErrorKind::Unsupported, "no leader IPC on this system"))
}

pub enum ConnectError {
    /// No leader yet: try the lock again.
    NoLeader,
    #[allow(dead_code)] // the Windows pipe reports a server of another user
    Untrusted(String),
}

pub struct Remote {
    pub leader_pid: u64,
}

impl Remote {
    pub async fn connect() -> Result<Remote, ConnectError> {
        Err(ConnectError::NoLeader)
    }

    pub fn alive(&self) -> bool {
        false
    }

    pub async fn call(&self, _tool: &str, _args: Value, _cancelled: impl std::future::Future<Output = ()>) -> Result<Value, Value> {
        Err(json!({"error": "unsupported_platform", "message": "no leader IPC on this system"}))
    }
}
