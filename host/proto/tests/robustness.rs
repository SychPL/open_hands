//! Robustness of the decoder, command parser and device simulator against arbitrary
//! input (stand-in for cargo-fuzz, which needs nightly; SPEC 11.1). A short run is part
//! of `cargo test`; a long one:
//!     OPEN_HANDS_FUZZ_SECS=600 cargo test -p open-hands-proto --release --test robustness -- --ignored

use open_hands_proto::cmd::{Command, Reply};
use open_hands_proto::device::Device;
use open_hands_proto::frame::{Decoder, Frame};
use std::time::{Duration, Instant};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        // xorshift64*
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn byte(&mut self) -> u8 {
        self.next() as u8
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn valid_frames() -> Vec<Frame> {
    [
        Command::Hello { proto_min: 2, proto_max: 2, wd_ms: 1500, flags: 0 },
        Command::Ping,
        Command::MoveAbs { x: 100, y: 200 },
        Command::Click { button: 1, count: 1, hold_ms: 40, gap_ms: 80 },
        Command::Type { per_key_ms: 12, pairs: vec![(0, 4); 10] },
        Command::Drag { button: 1, x0: 0, y0: 0, x1: 9, y1: 9, steps: 3, duration_ms: 30, pre_ms: 0, post_ms: 0 },
    ]
    .iter()
    .enumerate()
    .map(|(i, c)| c.to_frame(0, i as u16 + 1))
    .collect()
}

/// One round: random bytes, mutated valid frames and their mix go through the decoder,
/// every decoded frame through the parser and a device simulator. Nothing may panic, and
/// the device must answer every frame that is not dropped with at most a few frames.
fn round(rng: &mut Rng, dev: &mut Device, now: &mut u32) {
    let mut dec = Decoder::new();
    let mut stream = Vec::new();
    match rng.below(3) {
        0 => (0..rng.below(600)).for_each(|_| stream.push(if rng.below(40) == 0 { 0 } else { rng.byte() })),
        1 => {
            let frames = valid_frames();
            let mut w = frames[rng.below(frames.len() as u64) as usize].to_wire().unwrap();
            for _ in 0..=rng.below(3) {
                let i = rng.below(w.len() as u64) as usize;
                w[i] ^= 1 << rng.below(8);
            }
            stream.extend(w);
        }
        _ => {
            for f in valid_frames() {
                let mut f = f;
                f.session = dev.session; // mostly current session, sometimes stale
                if rng.below(4) == 0 {
                    f.session ^= 1;
                }
                stream.extend(f.to_wire().unwrap());
            }
        }
    }
    for b in stream {
        if let Some(res) = dec.push(b) {
            *now += rng.below(50) as u32;
            if let Ok(f) = res {
                let _ = Command::parse(f.kind, &f.payload);
                let out = dev.receive(*now, &f);
                assert!(out.len() <= 3, "{out:?}");
                for o in &out {
                    assert!(o.to_wire().is_ok());
                    if o.kind < 0xE0 {
                        assert!(Reply::from_frame(o).is_some(), "{o:?}");
                    }
                }
            }
            let _ = dev.tick(*now);
        }
    }
    match rng.below(50) {
        0 => drop(dev.boot_press(*now)),
        1 => drop(dev.boot_hold()),
        2 => drop(dev.dtr_drop(*now)),
        3 => {
            dev.usb_suspend(*now);
            dev.usb_resume();
        }
        _ => {}
    }
}

#[test]
fn short_random_run() {
    let (mut rng, mut dev, mut now) = (Rng(0x9E37_79B9_7F4A_7C15), Device::new(1, 100), 0u32);
    for _ in 0..20_000 {
        round(&mut rng, &mut dev, &mut now);
    }
}

#[test]
#[ignore]
fn long_random_run() {
    let secs: u64 = std::env::var("OPEN_HANDS_FUZZ_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(600);
    let seed = std::env::var("OPEN_HANDS_FUZZ_SEED").ok().and_then(|s| u64::from_str_radix(s.trim_start_matches("0x"), 16).ok())
        .unwrap_or_else(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64)
        | 1;
    let (mut rng, mut dev, mut now) = (Rng(seed ^ 0xD1B5_4A32_D192_ED03), Device::new(1, 100), 0u32);
    let end = Instant::now() + Duration::from_secs(secs);
    let mut rounds = 0u64;
    while Instant::now() < end {
        round(&mut rng, &mut dev, &mut now);
        rounds += 1;
        if now > u32::MAX / 2 {
            now = 0;
            dev = Device::new(rounds as u32, 100);
        }
    }
    eprintln!("{rounds} rounds, seed {seed:#x}");
}
