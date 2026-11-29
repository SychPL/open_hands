//! Consistent Overhead Byte Stuffing. The encoded output never contains 0x00, so 0x00
//! delimits frames on the wire. Both functions write into a caller buffer and return
//! `None` when it is too small or the input is malformed (decode).

/// Worst-case encoded length (without the 0x00 delimiter) of `n` input bytes.
pub const fn max_encoded_len(n: usize) -> usize {
    n + n / 254 + 1
}

pub fn encode(src: &[u8], dst: &mut [u8]) -> Option<usize> {
    let mut code_idx = 0;
    let mut out = 1;
    let mut code: u8 = 1;
    if dst.is_empty() {
        return None;
    }
    for &b in src {
        if b == 0 {
            dst[code_idx] = code;
            code_idx = out;
            *dst.get_mut(out)? = 0; // placeholder, overwritten with the next code
            out += 1;
            code = 1;
        } else {
            *dst.get_mut(out)? = b;
            out += 1;
            code += 1;
            if code == 0xFF {
                dst[code_idx] = code;
                code_idx = out;
                *dst.get_mut(out)? = 0;
                out += 1;
                code = 1;
            }
        }
    }
    dst[code_idx] = code;
    Some(out)
}

pub fn decode(src: &[u8], dst: &mut [u8]) -> Option<usize> {
    let mut i = 0;
    let mut out = 0;
    while i < src.len() {
        let code = src[i] as usize;
        if code == 0 {
            return None;
        }
        i += 1;
        let end = i + code - 1;
        if end > src.len() {
            return None;
        }
        for &b in &src[i..end] {
            if b == 0 {
                return None;
            }
            *dst.get_mut(out)? = b;
            out += 1;
        }
        i = end;
        if code != 0xFF && i < src.len() {
            *dst.get_mut(out)? = 0;
            out += 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(src: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; max_encoded_len(src.len())];
        let n = encode(src, &mut buf).unwrap();
        buf.truncate(n);
        buf
    }

    fn dec(src: &[u8]) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; 512];
        let n = decode(src, &mut buf)?;
        buf.truncate(n);
        Some(buf)
    }

    #[test]
    fn known_vectors() {
        assert_eq!(enc(&[]), [0x01]);
        assert_eq!(enc(&[0x00]), [0x01, 0x01]);
        assert_eq!(enc(&[0x00, 0x00]), [0x01, 0x01, 0x01]);
        assert_eq!(enc(&[0x11, 0x22, 0x00, 0x33]), [0x03, 0x11, 0x22, 0x02, 0x33]);
        assert_eq!(enc(&[0x11, 0x00, 0x00, 0x00]), [0x02, 0x11, 0x01, 0x01, 0x01]);
        let run254: Vec<u8> = (1..=254).collect();
        let mut expect = vec![0xFF];
        expect.extend(&run254);
        expect.push(0x01);
        assert_eq!(enc(&run254), expect);
    }

    #[test]
    fn roundtrip_lengths_and_patterns() {
        for len in [0usize, 1, 2, 253, 254, 255, 256, 508, 509] {
            for fill in [0u8, 1, 0xFF] {
                let src: Vec<u8> = (0..len).map(|i| if fill == 1 { (i % 7) as u8 } else { fill }).collect();
                let e = enc(&src);
                assert!(!e.contains(&0), "len {len} fill {fill}");
                assert!(e.len() <= max_encoded_len(len));
                assert_eq!(dec(&e).unwrap(), src, "len {len} fill {fill}");
            }
        }
    }

    #[test]
    fn malformed_and_small_buffers() {
        assert_eq!(dec(&[0x00]), None); // zero code
        assert_eq!(dec(&[0x05, 0x11]), None); // block longer than input
        assert_eq!(dec(&[0x03, 0x11, 0x00]), None); // zero inside a block
        let mut tiny = [0u8; 2];
        assert_eq!(encode(&[1, 2, 3], &mut tiny), None);
        assert_eq!(decode(&[0x04, 1, 2, 3], &mut tiny), None);
    }
}
