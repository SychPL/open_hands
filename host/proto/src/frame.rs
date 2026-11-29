//! Frame layout (SPEC.md 6.1), little-endian, then COBS + 0x00 delimiter on the wire:
//!
//! ```text
//! off  size  field
//! 0    1     ver      = 0x02
//! 1    1     type     cmd | 0x80|cmd (reply) | 0xE0.. (event)
//! 2    2     session  u16
//! 4    2     seq      u16
//! 6    n     payload
//! 6+n  2     crc16    CRC-16/CCITT-FALSE over bytes 0..6+n
//! ```

use crate::{cobs, crc::crc16};

pub const VERSION: u8 = 0x02;
pub const HEADER_LEN: usize = 6;
pub const CRC_LEN: usize = 2;
pub const MAX_FRAME: usize = 256;
pub const MAX_PAYLOAD: usize = MAX_FRAME - HEADER_LEN - CRC_LEN;
/// Encoded frame plus the 0x00 delimiter, with margin (SPEC 6.1: 260 B buffer).
pub const MAX_WIRE: usize = 260;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub kind: u8,
    pub session: u16,
    pub seq: u16,
    pub payload: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    /// Fewer than header + CRC bytes after COBS decoding.
    TooShort,
    BadVersion,
    BadCrc,
    /// Payload longer than [`MAX_PAYLOAD`] (encoding) or wire frame over [`MAX_WIRE`].
    TooLong,
    /// COBS decoding failed.
    BadCobs,
}

impl Frame {
    pub fn new(kind: u8, session: u16, seq: u16, payload: Vec<u8>) -> Self {
        Frame { kind, session, seq, payload }
    }

    /// Header + payload + CRC, before COBS.
    pub fn to_bytes(&self) -> Result<Vec<u8>, FrameError> {
        if self.payload.len() > MAX_PAYLOAD {
            return Err(FrameError::TooLong);
        }
        let mut b = Vec::with_capacity(HEADER_LEN + self.payload.len() + CRC_LEN);
        b.push(VERSION);
        b.push(self.kind);
        b.extend_from_slice(&self.session.to_le_bytes());
        b.extend_from_slice(&self.seq.to_le_bytes());
        b.extend_from_slice(&self.payload);
        let crc = crc16(&b);
        b.extend_from_slice(&crc.to_le_bytes());
        Ok(b)
    }

    /// COBS-encoded bytes followed by the 0x00 delimiter.
    pub fn to_wire(&self) -> Result<Vec<u8>, FrameError> {
        let raw = self.to_bytes()?;
        let mut out = vec![0u8; cobs::max_encoded_len(raw.len()) + 1];
        let n = cobs::encode(&raw, &mut out).ok_or(FrameError::TooLong)?;
        out.truncate(n);
        out.push(0x00);
        Ok(out)
    }

    /// Parse a COBS-decoded frame (header + payload + CRC).
    pub fn parse(raw: &[u8]) -> Result<Frame, FrameError> {
        if raw.len() < HEADER_LEN + CRC_LEN {
            return Err(FrameError::TooShort);
        }
        if raw.len() > MAX_FRAME {
            return Err(FrameError::TooLong);
        }
        let (body, crc) = raw.split_at(raw.len() - CRC_LEN);
        if crc16(body) != u16::from_le_bytes([crc[0], crc[1]]) {
            return Err(FrameError::BadCrc);
        }
        if body[0] != VERSION {
            return Err(FrameError::BadVersion);
        }
        Ok(Frame {
            kind: body[1],
            session: u16::from_le_bytes([body[2], body[3]]),
            seq: u16::from_le_bytes([body[4], body[5]]),
            payload: body[HEADER_LEN..].to_vec(),
        })
    }
}

/// Streaming decoder: feed bytes, get a frame (or an error) at every 0x00.
/// An overlong frame is discarded up to the next delimiter (SPEC 6.1 resync rule).
pub struct Decoder {
    buf: [u8; MAX_WIRE],
    len: usize,
    overflow: bool,
}

impl Default for Decoder {
    fn default() -> Self {
        Decoder { buf: [0; MAX_WIRE], len: 0, overflow: false }
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, byte: u8) -> Option<Result<Frame, FrameError>> {
        if byte != 0x00 {
            if self.len < MAX_WIRE {
                self.buf[self.len] = byte;
                self.len += 1;
            } else {
                self.overflow = true;
            }
            return None;
        }
        let (len, overflow) = (self.len, self.overflow);
        self.len = 0;
        self.overflow = false;
        if overflow {
            return Some(Err(FrameError::TooLong));
        }
        if len == 0 {
            return None; // empty frame: stray delimiter, ignored
        }
        let mut raw = [0u8; MAX_WIRE];
        Some(match cobs::decode(&self.buf[..len], &mut raw) {
            Some(n) => Frame::parse(&raw[..n]),
            None => Err(FrameError::BadCobs),
        })
    }

    /// Convenience for tests: feed a whole buffer, collect results.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Result<Frame, FrameError>> {
        bytes.iter().filter_map(|&b| self.push(b)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_wire() {
        let f = Frame::new(0x13, 0x1234, 0xABCD, vec![1, 0, 2, 0, 0, 0]);
        let wire = f.to_wire().unwrap();
        assert_eq!(*wire.last().unwrap(), 0);
        assert!(!wire[..wire.len() - 1].contains(&0));
        let got = Decoder::new().feed(&wire);
        assert_eq!(got, vec![Ok(f)]);
    }

    #[test]
    fn max_payload_fits_wire_buffer() {
        let f = Frame::new(0x22, 1, 1, vec![0x41; MAX_PAYLOAD]);
        let wire = f.to_wire().unwrap();
        assert!(wire.len() <= MAX_WIRE, "{}", wire.len());
        assert_eq!(Decoder::new().feed(&wire), vec![Ok(f)]);
        let too_long = Frame::new(0x22, 1, 1, vec![0x41; MAX_PAYLOAD + 1]);
        assert_eq!(too_long.to_wire(), Err(FrameError::TooLong));
    }

    #[test]
    fn errors() {
        let f = Frame::new(0x02, 7, 9, vec![]);
        let mut raw = f.to_bytes().unwrap();
        assert_eq!(Frame::parse(&raw[..7]), Err(FrameError::TooShort));
        raw[6] ^= 0xFF; // corrupt CRC
        assert_eq!(Frame::parse(&raw), Err(FrameError::BadCrc));
        let mut v1 = f.to_bytes().unwrap();
        v1[0] = 0x01;
        let crc = crc16(&v1[..6]).to_le_bytes();
        v1[6..8].copy_from_slice(&crc);
        assert_eq!(Frame::parse(&v1), Err(FrameError::BadVersion));
    }

    #[test]
    fn decoder_resyncs_after_overflow_and_garbage() {
        let good = Frame::new(0x02, 1, 2, vec![]).to_wire().unwrap();
        let mut stream = vec![0x55u8; MAX_WIRE + 10];
        stream.push(0);
        stream.extend_from_slice(&[0, 0]); // empty frames ignored
        stream.extend_from_slice(&[0x03, 0x11, 0x22, 0x00]); // decodes, but too short
        stream.extend_from_slice(&good);
        let got = Decoder::new().feed(&stream);
        assert_eq!(got.len(), 3);
        assert_eq!(got[0], Err(FrameError::TooLong));
        assert_eq!(got[1], Err(FrameError::TooShort));
        assert_eq!(got[2], Ok(Frame::new(0x02, 1, 2, vec![])));
    }
}
