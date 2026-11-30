//! Link to the open_hands firmware over its CDC port (SPEC 6.5, 7.3 "Urządzenie").
//!
//! A reader thread decodes frames and routes replies to the waiting call by seq; events are
//! queued. A ping thread keeps the firmware watchdog fed (every wd_ms/4) while `pinging`
//! is on. `call` implements the stop-and-wait rules: retransmit the same seq on timeout
//! (max 2), extend on IN_PROGRESS, report `Uncertain` instead of guessing.

use open_hands_proto::cmd::{code, Command, Event, HelloInfo, Reply, Status, PROTO};
use open_hands_proto::frame::{Decoder, Frame};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x303A;
pub const PID: u16 = 0x4E54;

#[derive(Debug)]
pub enum Error {
    NotFound,
    Io(String),
    /// No reply after retransmissions: the action may or may not have run (SPEC 6.5).
    Uncertain,
    Incompatible(u8),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::NotFound => write!(f, "device_not_found: no open_hands ({VID:04X}:{PID:04X}) port"),
            Error::Io(e) => write!(f, "io: {e}"),
            Error::Uncertain => write!(f, "device_timeout: outcome uncertain"),
            Error::Incompatible(p) => write!(f, "firmware_incompatible: proto {p}"),
        }
    }
}

impl std::error::Error for Error {}

pub fn find_port() -> Result<String, Error> {
    let ports = serialport::available_ports().map_err(|e| Error::Io(e.to_string()))?;
    ports
        .into_iter()
        .find(|p| matches!(&p.port_type, serialport::SerialPortType::UsbPort(u) if u.vid == VID && u.pid == PID))
        .map(|p| p.port_name)
        .ok_or(Error::NotFound)
}

struct Seq {
    next: u16,
    last_action: Option<u16>,
}

pub struct Device {
    port: Arc<Mutex<Box<dyn serialport::SerialPort>>>,
    pending: Arc<Mutex<HashMap<u16, Sender<Reply>>>>,
    events_rx: Mutex<Receiver<Event>>,
    seq: Mutex<Seq>,
    pub session: u16,
    pub hello: Option<HelloInfo>,
    pub pinging: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
    /// (wd_ms, session) for the ping thread.
    ping: Arc<Mutex<(u16, u16)>>,
}

impl Device {
    pub fn open(name: &str) -> Result<Device, Error> {
        let port = serialport::new(name, 115_200)
            .timeout(Duration::from_millis(20))
            .open()
            .map_err(|e| Error::Io(format!("{name}: {e}")))?;
        Device::with_port(port)
    }

    /// A device on any port: the CDC port, or the firmware simulator in tests.
    pub fn with_port(mut port: Box<dyn serialport::SerialPort>) -> Result<Device, Error> {
        port.write_data_terminal_ready(true).map_err(|e| Error::Io(e.to_string()))?;
        let reader = port.try_clone().map_err(|e| Error::Io(e.to_string()))?;
        let port = Arc::new(Mutex::new(port));
        let pending: Arc<Mutex<HashMap<u16, Sender<Reply>>>> = Arc::default();
        let alive = Arc::new(AtomicBool::new(true));
        let (ev_tx, events_rx) = mpsc::channel();
        spawn_reader(reader, pending.clone(), ev_tx, alive.clone());
        let dev = Device {
            port,
            pending,
            events_rx: Mutex::new(events_rx),
            seq: Mutex::new(Seq { next: 0, last_action: None }),
            session: 0,
            hello: None,
            pinging: Arc::new(AtomicBool::new(false)),
            alive,
            ping: Arc::new(Mutex::new((1500, 0))),
        };
        dev.spawn_pinger();
        Ok(dev)
    }

    fn spawn_pinger(&self) {
        let (port, pinging, alive, wd) = (self.port.clone(), self.pinging.clone(), self.alive.clone(), self.ping.clone());
        // the pinger has its own seq space at the top of the range; its replies are not awaited
        thread::spawn(move || {
            let mut seq: u16 = 0xF000;
            while alive.load(Ordering::Relaxed) {
                let period = (wd.lock().unwrap().0 / 4).max(50) as u64;
                thread::sleep(Duration::from_millis(period));
                if !pinging.load(Ordering::Relaxed) {
                    continue;
                }
                seq = if seq == 0xFFFF { 0xF000 } else { seq + 1 };
                let session = wd.lock().unwrap().1;
                if let Ok(w) = Command::Ping.to_frame(session, seq).to_wire() {
                    let _ = port.lock().unwrap().write_all(&w);
                }
            }
        });
    }

    fn alloc_seq(&self, cmd: &Command) -> u16 {
        let mut s = self.seq.lock().unwrap();
        loop {
            s.next = if s.next >= 0xEFFF { 1 } else { s.next + 1 }; // 0xF000.. belongs to the pinger
            if !cmd.is_action() || Some(s.next) != s.last_action {
                break;
            }
        }
        if cmd.is_action() {
            s.last_action = Some(s.next);
        }
        s.next
    }

    fn write(&self, f: &Frame) -> Result<(), Error> {
        let w = f.to_wire().map_err(|e| Error::Io(format!("{e:?}")))?;
        self.port.lock().unwrap().write_all(&w).map_err(|e| Error::Io(e.to_string()))
    }

    /// Send one command and wait for its final reply (stop-and-wait, SPEC 6.5).
    pub fn call(&self, cmd: &Command) -> Result<Reply, Error> {
        let seq = self.alloc_seq(cmd);
        let session = if matches!(cmd, Command::Hello { .. }) { 0 } else { self.session };
        self.call_raw(&cmd.to_frame(session, seq))
    }

    /// Send a prepared frame (tests use it for retransmissions and stale sessions).
    pub fn call_raw(&self, f: &Frame) -> Result<Reply, Error> {
        let (tx, rx) = mpsc::channel();
        self.pending.lock().unwrap().insert(f.seq, tx);
        let est = Command::parse(f.kind, &f.payload).map(|c| c.estimated_ms()).unwrap_or(0) as u64;
        let deadline = Instant::now() + Duration::from_millis(2 * est + 2000);
        let mut timeout = Duration::from_millis(est + 500);
        let mut retransmits = 0;
        self.write(f)?;
        let result = loop {
            match rx.recv_timeout(timeout) {
                Ok(r) if r.status == Status::InProgress => {
                    timeout = Duration::from_millis(500);
                    if Instant::now() > deadline {
                        break Err(Error::Uncertain);
                    }
                }
                Ok(r) => break Ok(r),
                Err(RecvTimeoutError::Timeout) if retransmits < 2 && Instant::now() < deadline => {
                    retransmits += 1;
                    timeout = Duration::from_millis(500);
                    self.write(f)?;
                }
                Err(_) => break Err(Error::Uncertain),
            }
        };
        self.pending.lock().unwrap().remove(&f.seq);
        result
    }

    /// HELLO: new session; starts pinging at wd_ms/4.
    pub fn hello(&mut self, wd_ms: u16) -> Result<HelloInfo, Error> {
        let r = self.call(&Command::Hello { proto_min: PROTO, proto_max: PROTO, wd_ms, flags: 0 })?;
        let info = HelloInfo::decode(&r.data).ok_or_else(|| Error::Io(format!("bad HELLO reply {r:?}")))?;
        if info.proto != PROTO {
            return Err(Error::Incompatible(info.proto));
        }
        self.session = info.session;
        *self.ping.lock().unwrap() = (wd_ms, info.session);
        self.seq.lock().unwrap().last_action = None;
        self.hello = Some(info.clone());
        self.pinging.store(true, Ordering::Relaxed);
        Ok(info)
    }

    /// Wait up to `timeout` for an event matching `pred`.
    pub fn wait_event(&self, timeout: Duration, pred: impl Fn(&Event) -> bool) -> Option<Event> {
        let end = Instant::now() + timeout;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.events_rx.lock().unwrap().recv_timeout(left) {
                Ok(e) if pred(&e) => return Some(e),
                Ok(_) => {}
                Err(_) => return None,
            }
        }
        None
    }

    /// False once the port is gone (unplugged, the board restarted) or the device dropped.
    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Events queued since the last call.
    pub fn events(&self) -> Vec<Event> {
        self.events_rx.lock().unwrap().try_iter().collect()
    }

    pub fn set_dtr(&self, on: bool) -> Result<(), Error> {
        self.port.lock().unwrap().write_data_terminal_ready(on).map_err(|e| Error::Io(e.to_string()))
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Relaxed);
        // best effort: release everything before the port closes (DTR drop does it too)
        let _ = self.write(&Command::ReleaseAll.to_frame(self.session, 0xEFFF));
    }
}

fn spawn_reader(
    mut port: Box<dyn serialport::SerialPort>,
    pending: Arc<Mutex<HashMap<u16, Sender<Reply>>>>,
    events: Sender<Event>,
    alive: Arc<AtomicBool>,
) {
    thread::spawn(move || {
        let mut dec = Decoder::new();
        let mut buf = [0u8; 256];
        let mut idle = 0u32;
        while alive.load(Ordering::Relaxed) {
            // ponytail: polling. The reader and the writers share one synchronous handle on Windows:
            // a blocking read holds every write until its timeout ends on the 15.6 ms system tick,
            // so each command paid 15-30 ms (an OTA image took 50 s). 1 ms while busy, 10 ms idle;
            // an overlapped handle would remove the polling.
            let k = match port.bytes_to_read() {
                Ok(k) => k as usize,
                Err(_) => break,
            };
            if k == 0 {
                idle = idle.saturating_add(1);
                thread::sleep(Duration::from_millis(if idle < 200 { 1 } else { 10 }));
                continue;
            }
            idle = 0;
            let n = match port.read(&mut buf[..k.min(256)]) {
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => continue,
                Err(_) => break,
            };
            for &b in &buf[..n] {
                let Some(Ok(f)) = dec.push(b) else { continue };
                if f.kind >= code::EVT_KILL {
                    if let Some(e) = Event::from_frame(&f) {
                        let _ = events.send(e);
                    }
                } else if let Some(r) = Reply::from_frame(&f) {
                    if let Some(tx) = pending.lock().unwrap().get(&f.seq) {
                        let _ = tx.send(r);
                    }
                }
            }
        }
        alive.store(false, Ordering::Relaxed); // the port is gone: callers stop waiting for it
    });
}
