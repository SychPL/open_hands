//! Leader election and IPC (SPEC 7.3, D7, D8). The first `espmouse mcp` that opens
//! `%LOCALAPPDATA%\espmouse\leader.lock` exclusively owns the device and serves the other
//! processes over a named pipe: random name published in leader.json, DACL for the user's
//! SID only, remote clients rejected; clients check that the pipe server runs as the same
//! user. Wire format: one JSON object per line.
//!   client -> leader  {"id": n, "tool": "esp_move", "args": {...}} | {"cancel": n}
//!   leader -> client  {"id": n, "ok": true|false, "result": {...}}

use crate::dispatch::{data_dir, fail, save_atomic, token, Conn, Ctl, Esp, Fail};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeServer, ServerOptions};
use tokio::sync::{mpsc, oneshot};
use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{GetLengthSid, GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION};

/// The exclusive lock: Some = this process is the leader (keep the file open until exit).
pub fn try_lock() -> Option<std::fs::File> {
    std::fs::create_dir_all(data_dir()).ok()?;
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .share_mode(0)
        .open(data_dir().join("leader.lock"))
        .ok()
}

/// User SID of a process token, as bytes.
fn user_sid(process: HANDLE) -> Option<Vec<u8>> {
    unsafe {
        let mut tok: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(process, TOKEN_QUERY, &mut tok) == 0 {
            return None;
        }
        let mut buf = [0u64; 64];
        let mut need = 0u32;
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr().cast(), 512, &mut need);
        CloseHandle(tok);
        if ok == 0 {
            return None;
        }
        let sid = (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid;
        Some(std::slice::from_raw_parts(sid as *const u8, GetLengthSid(sid) as usize).to_vec())
    }
}

/// Security attributes whose DACL grants access to the current user only.
struct UserOnly(SECURITY_ATTRIBUTES);
unsafe impl Send for UserOnly {}
unsafe impl Sync for UserOnly {}

fn user_only() -> Option<UserOnly> {
    unsafe {
        let mut sid = user_sid(GetCurrentProcess())?;
        let mut s: *mut u16 = std::ptr::null_mut();
        if ConvertSidToStringSidW(sid.as_mut_ptr().cast(), &mut s) == 0 {
            return None;
        }
        let n = (0..).take_while(|&i| *s.add(i) != 0).count();
        let sid = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
        LocalFree(s.cast());
        let sddl: Vec<u16> = format!("D:P(A;;GA;;;{sid})\0").encode_utf16().collect();
        let mut sd = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) == 0 {
            return None;
        }
        // sd stays allocated for the life of the process: every pipe instance uses it
        Some(UserOnly(SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 }))
    }
}

fn instance(name: &str, first: bool, sa: &UserOnly) -> std::io::Result<NamedPipeServer> {
    unsafe {
        ServerOptions::new()
            .first_pipe_instance(first)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(name, &sa.0 as *const SECURITY_ATTRIBUTES as *mut _)
    }
}

/// Leader side: create the pipe, publish it in leader.json and serve clients. Connection
/// ids start at 1 (0 is the leader's own stdio client).
pub fn serve(esp: Arc<Esp>) -> std::io::Result<()> {
    let sa = user_only().ok_or_else(|| std::io::Error::other("cannot build the pipe security descriptor"))?;
    let name = format!(r"\\.\pipe\espmouse-{}", token());
    let mut server = instance(&name, true, &sa)?;
    save_atomic("leader.json", json!({"pipe": name, "pid": std::process::id()}).to_string().as_bytes())?;
    tokio::spawn(async move {
        let mut conn: Conn = 0;
        loop {
            let ok = server.connect().await.is_ok();
            let Ok(next) = instance(&name, false, &sa) else { break };
            let client = std::mem::replace(&mut server, next);
            if ok {
                conn += 1;
                tokio::spawn(serve_conn(esp.clone(), client, conn));
            }
        }
    });
    Ok(())
}

async fn serve_conn(esp: Arc<Esp>, pipe: NamedPipeServer, conn: Conn) {
    let (rd, mut wr) = tokio::io::split(pipe);
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            if wr.write_all(line.as_bytes()).await.is_err() {
                break;
            }
        }
    });
    let calls: Arc<Mutex<HashMap<u64, Arc<Ctl>>>> = Arc::default();
    let mut tasks = tokio::task::JoinSet::new();
    let mut lines = BufReader::new(rd).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else { break };
        if let Some(id) = msg["cancel"].as_u64() {
            if let Some(ctl) = calls.lock().unwrap().get(&id) {
                esp.interrupt(Some(ctl), "cancelled");
            }
            continue;
        }
        let (Some(id), Some(tool)) = (msg["id"].as_u64(), msg["tool"].as_str().map(String::from)) else { break };
        let ctl = Ctl::new();
        calls.lock().unwrap().insert(id, ctl.clone());
        let (esp, calls, tx, args) = (esp.clone(), calls.clone(), tx.clone(), msg["args"].clone());
        tasks.spawn_blocking(move || {
            let r = esp.call_tool(conn, &tool, args, &ctl);
            calls.lock().unwrap().remove(&id);
            let (ok, result) = match r {
                Ok(v) => (true, v),
                Err(v) => (false, v),
            };
            let _ = tx.send(json!({"id": id, "ok": ok, "result": result}).to_string() + "\n");
        });
    }
    // the client is gone: stop its calls (no further steps run for nobody), wait for them,
    // since they may still grant a lease to this connection, then disconnect
    for ctl in calls.lock().unwrap().values() {
        esp.interrupt(Some(ctl), "disconnected");
    }
    while tasks.join_next().await.is_some() {}
    let _ = tokio::task::spawn_blocking(move || esp.disconnect(conn)).await;
    drop(tx);
    let _ = writer.await;
}

pub enum ConnectError {
    /// No leader yet (no leader.json, or its pipe is gone): try the lock again.
    NoLeader,
    Untrusted(String),
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, Value>>>>>;

/// Client side of the pipe.
pub struct Remote {
    tx: mpsc::UnboundedSender<String>,
    pending: Pending,
    next: AtomicU64,
    alive: Arc<AtomicBool>,
    pub leader_pid: u64,
}

/// The leader exited while a call was in flight (SPEC 7.3: in-flight actions -> uncertain).
fn link_lost() -> Value {
    json!({"error": "device_timeout", "message": "the leader process exited during the call", "retryable": false,
           "outcome": "uncertain", "hint": "The action may have run fully, partly or not at all. Check the screen before retrying."})
}

impl Remote {
    pub async fn connect() -> Result<Remote, ConnectError> {
        let info: Value = std::fs::read(data_dir().join("leader.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .ok_or(ConnectError::NoLeader)?;
        let name = info["pipe"].as_str().ok_or(ConnectError::NoLeader)?;
        let client = ClientOptions::new().open(name).map_err(|_| ConnectError::NoLeader)?;
        // second line of defence after the random name (SPEC 7.3): same user as the server
        let theirs = unsafe {
            let mut pid = 0u32;
            GetNamedPipeServerProcessId(client.as_raw_handle() as HANDLE, &mut pid);
            let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            let sid = if p.is_null() { None } else { user_sid(p) };
            if !p.is_null() {
                CloseHandle(p);
            }
            sid
        };
        if theirs.is_none() || theirs != user_sid(unsafe { GetCurrentProcess() }) {
            return Err(ConnectError::Untrusted(format!("the pipe {name} is not served by this user")));
        }
        let (rd, mut wr) = tokio::io::split(client);
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        tokio::spawn(async move {
            while let Some(line) = rx.recv().await {
                if wr.write_all(line.as_bytes()).await.is_err() {
                    break;
                }
            }
        });
        let pending: Pending = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let (p, a) = (pending.clone(), alive.clone());
        tokio::spawn(async move {
            let mut lines = BufReader::new(rd).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else { break };
                let Some(id) = msg["id"].as_u64() else { continue };
                if let Some(tx) = p.lock().unwrap().remove(&id) {
                    let r = msg["result"].clone();
                    let _ = tx.send(if msg["ok"] == true { Ok(r) } else { Err(r) });
                }
            }
            a.store(false, Ordering::SeqCst);
            for (_, tx) in p.lock().unwrap().drain() {
                let _ = tx.send(Err(link_lost()));
            }
        });
        Ok(Remote { tx, pending, next: AtomicU64::new(1), alive, leader_pid: info["pid"].as_u64().unwrap_or(0) })
    }

    pub fn alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub async fn call(&self, tool: &str, args: Value, cancelled: impl std::future::Future<Output = ()>) -> Result<Value, Value> {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let (otx, orx) = oneshot::channel();
        self.pending.lock().unwrap().insert(id, otx);
        if !self.alive() || self.tx.send(json!({"id": id, "tool": tool, "args": args}).to_string() + "\n").is_err() {
            self.pending.lock().unwrap().remove(&id);
            // nothing was sent; the lease died with the leader (SPEC 7.3)
            let Fail(v) = fail("control_lost", "the leader process is gone; the next call elects a new one", true);
            return Err(v);
        }
        let mut orx = orx;
        tokio::select! {
            r = &mut orx => return r.unwrap_or_else(|_| Err(link_lost())),
            _ = cancelled => {
                let _ = self.tx.send(json!({"cancel": id}).to_string() + "\n");
            }
        }
        // the leader stops the call; its real result tells the caller what to undo, if anything
        orx.await.unwrap_or_else(|_| Err(link_lost()))
    }
}
