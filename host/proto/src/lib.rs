//! open_hands frame protocol (SPEC.md section 6).
//!
//! * [`crc`] and [`cobs`]: byte-level helpers, no allocation.
//! * [`frame`]: frame layout, wire encoding and a streaming decoder.
//! * [`cmd`]: commands with exact payload lengths and range checks, replies, events.
//! * [`device`]: a simulator of the firmware state machine (sessions, action slot,
//!   watchdog, safety) used by host tests. The C++ firmware ports the same rules.
//!
//! The same rules are implemented in C++ in `firmware/components/protocol`; both sides
//! are checked against `testvectors/` (see `tests/vectors.rs`).

pub mod cmd;
pub mod cobs;
pub mod crc;
pub mod device;
pub mod frame;

pub use cmd::{AbortReason, Command, Event, Status};
pub use frame::{Decoder, Frame, FrameError};
