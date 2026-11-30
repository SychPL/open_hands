//! Test-only serial port backed by the firmware simulator (SPEC 11.2): the host's `Device`
//! and the dispatcher run against `open_hands_proto::device::Device` in real time, so lease,
//! request_id, aborts and esp_keys/esp_type framing are tested without the board.
//! Positional tools are not: the simulator does not move the real cursor.

use open_hands_proto::cmd::Command;
use open_hands_proto::device::Device as Firmware;
use open_hands_proto::frame::{Decoder, Frame};
use serialport::{ClearBuffer, DataBits, FlowControl, Parity, SerialPort, StopBits};
use std::collections::VecDeque;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Shared {
    pub fw: Firmware,
    t0: Instant,
    dec: Decoder,
    out: VecDeque<u8>,
    /// Every command the host sent, pings excluded.
    pub log: Vec<Command>,
    /// OTA_ABORT frames get lost on the way to the board.
    pub lose_ota_abort: bool,
}

#[derive(Clone)]
pub struct SimPort(pub Arc<Mutex<Shared>>);

impl SimPort {
    pub fn new() -> SimPort {
        SimPort(Arc::new(Mutex::new(Shared {
            fw: Firmware::new(0x5EED_0001, 100),
            t0: Instant::now(),
            dec: Decoder::new(),
            out: VecDeque::new(),
            log: Vec::new(),
            lose_ota_abort: false,
        })))
    }

    /// Commands sent so far, without PING and GET_STATUS.
    pub fn sent(&self) -> Vec<Command> {
        let s = self.0.lock().unwrap();
        s.log.iter().filter(|c| !matches!(c, Command::Ping | Command::GetStatus)).cloned().collect()
    }

    pub fn clear(&self) {
        self.0.lock().unwrap().log.clear();
    }

    /// Runs a firmware test hook (e.g. a BOOT gesture) and sends the frames it produces.
    pub fn firmware(&self, f: impl FnOnce(&mut Firmware) -> Vec<Frame>) {
        let mut s = self.0.lock().unwrap();
        let out = f(&mut s.fw);
        s.emit(out);
    }
}

impl Shared {
    fn now(&self) -> u32 {
        self.t0.elapsed().as_millis() as u32
    }
    fn emit(&mut self, frames: Vec<Frame>) {
        for f in frames {
            self.out.extend(f.to_wire().expect("simulator frame"));
        }
    }
}

impl io::Read for SimPort {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut s = self.0.lock().unwrap();
        let now = s.now();
        let f = s.fw.tick(now);
        s.emit(f);
        if s.out.is_empty() {
            drop(s);
            std::thread::sleep(Duration::from_millis(1));
            return Err(io::ErrorKind::TimedOut.into());
        }
        let n = buf.len().min(s.out.len());
        for (b, x) in buf.iter_mut().zip(s.out.drain(..n)) {
            *b = x;
        }
        Ok(n)
    }
}

impl io::Write for SimPort {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let mut s = self.0.lock().unwrap();
        for f in s.dec.feed(bytes).into_iter().flatten() {
            if let Ok(c) = Command::parse(f.kind, &f.payload) {
                if c == Command::OtaAbort && s.lose_ota_abort {
                    continue;
                }
                s.log.push(c);
            }
            let now = s.now();
            let out = s.fw.receive(now, &f);
            s.emit(out);
        }
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

type R<T> = serialport::Result<T>;

impl SerialPort for SimPort {
    fn name(&self) -> Option<String> {
        Some("SIM".into())
    }
    fn baud_rate(&self) -> R<u32> {
        Ok(115_200)
    }
    fn data_bits(&self) -> R<DataBits> {
        Ok(DataBits::Eight)
    }
    fn flow_control(&self) -> R<FlowControl> {
        Ok(FlowControl::None)
    }
    fn parity(&self) -> R<Parity> {
        Ok(Parity::None)
    }
    fn stop_bits(&self) -> R<StopBits> {
        Ok(StopBits::One)
    }
    fn timeout(&self) -> Duration {
        Duration::from_millis(1)
    }
    fn set_baud_rate(&mut self, _: u32) -> R<()> {
        Ok(())
    }
    fn set_data_bits(&mut self, _: DataBits) -> R<()> {
        Ok(())
    }
    fn set_flow_control(&mut self, _: FlowControl) -> R<()> {
        Ok(())
    }
    fn set_parity(&mut self, _: Parity) -> R<()> {
        Ok(())
    }
    fn set_stop_bits(&mut self, _: StopBits) -> R<()> {
        Ok(())
    }
    fn set_timeout(&mut self, _: Duration) -> R<()> {
        Ok(())
    }
    fn write_request_to_send(&mut self, _: bool) -> R<()> {
        Ok(())
    }
    fn write_data_terminal_ready(&mut self, on: bool) -> R<()> {
        if !on {
            let mut s = self.0.lock().unwrap();
            let now = s.now();
            let out = s.fw.dtr_drop(now);
            s.emit(out);
        }
        Ok(())
    }
    fn read_clear_to_send(&mut self) -> R<bool> {
        Ok(true)
    }
    fn read_data_set_ready(&mut self) -> R<bool> {
        Ok(true)
    }
    fn read_ring_indicator(&mut self) -> R<bool> {
        Ok(false)
    }
    fn read_carrier_detect(&mut self) -> R<bool> {
        Ok(true)
    }
    fn bytes_to_read(&self) -> R<u32> {
        // the host's reader polls this: the simulated firmware's clock runs here
        let mut s = self.0.lock().unwrap();
        let now = s.now();
        let f = s.fw.tick(now);
        s.emit(f);
        Ok(s.out.len() as u32)
    }
    fn bytes_to_write(&self) -> R<u32> {
        Ok(0)
    }
    fn clear(&self, _: ClearBuffer) -> R<()> {
        Ok(())
    }
    fn try_clone(&self) -> R<Box<dyn SerialPort>> {
        Ok(Box::new(self.clone()))
    }
    fn set_break(&self) -> R<()> {
        Ok(())
    }
    fn clear_break(&self) -> R<()> {
        Ok(())
    }
}
