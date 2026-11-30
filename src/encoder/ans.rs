//! Four-state uniform ANS. The message/digest are borrowed as two slices; no
//! message-sized concatenation is made. Encoder output is reversed once because
//! ANS is a stack. Decoding remains forward, synchronous and allocation-bounded.
use super::{alphabet, EncodeOptions, Input, Output, Packing};
use crate::hash::{blake3_for_encoding, xxhash32};
use std::sync::OnceLock;
static WINDOWS: OnceLock<Vec<u16>> = OnceLock::new();
pub fn windows_alphabet() -> &'static [u16] {
    WINDOWS.get_or_init(|| {
        let a: Vec<u16> = (0..=255u8)
            .map(crate::packing::windows_code_point)
            .collect();
        a.into_iter()
            .enumerate()
            .filter(|(b, _)| *b != 13 && *b != 60)
            .map(|(_, c)| c)
            .collect()
    })
}
pub(super) fn encode<O: Output>(
    data: &[u8],
    options: &EncodeOptions,
    out: &mut O,
) -> Result<(), String> {
    let windows = options.packing == Packing::Windows;
    let kind = options.integrity.kind();
    let trailer = [0, 4, 32][kind as usize];
    let n = data.len().checked_add(trailer).ok_or("Payload too large")?;
    let a = if windows {
        windows_alphabet()
    } else {
        alphabet()
    };
    let r = if windows { 254 } else { super::RADIX };
    debug_assert_eq!(a.len() as u64, r);
    if n as u64 >= r.pow(if windows { 4 } else { 2 }) {
        return Err("Payload too large".into());
    }
    let mut digest = [0; 32];
    match options.integrity {
        super::Integrity::Fast => digest[..4].copy_from_slice(&xxhash32(data).to_le_bytes()),
        super::Integrity::Secure => digest = blake3_for_encoding(data),
        _ => (),
    }
    let mask = options.mask.unwrap_or_else(|| {
        // Mask choice has negligible effect on the precise uniform model.
        // Preserve automatic masking without scanning all 256 complete ANS
        // streams: choose using the existing sampled/exact pair scorer.
        super::choose_mask_in(&Input::new(data, &digest[..trailer]), options.effort).mask
    });
    let (states, body) = if windows {
        encode_body::<true>(data, &digest[..trailer], mask, a)
    } else {
        encode_body::<false>(data, &digest[..trailer], mask, a)
    };
    let settings = u64::from(mask) | (u64::from(kind) << 8);
    out.reset(body.len() + 24);
    out.unit(options.packing.tag());
    if windows {
        out.unit(a[(settings % r) as usize]);
        out.unit(a[(settings / r) as usize]);
        let mut len = n as u64;
        for _ in 0..4 {
            out.unit(a[(len % r) as usize]);
            len /= r;
        }
    } else if (n as u64) < 32 * r {
        out.unit(a[(settings + 1024 * (n as u64 / r)) as usize]);
        out.unit(a[(n as u64 % r) as usize]);
    } else {
        out.unit(a[(32768 + settings) as usize]);
        out.unit(a[(n as u64 % r) as usize]);
        out.unit(a[(n as u64 / r) as usize]);
    }
    if windows {
        write_states::<254, 4, O>(states, a, out);
    } else {
        write_states::<{ super::RADIX }, 3, O>(states, a, out);
    }
    for unit in body.into_iter().rev() {
        out.unit(unit)
    }
    Ok(())
}

fn write_states<const R: u64, const DIGITS: usize, O: Output>(
    states: [u64; 4],
    alphabet: &[u16],
    out: &mut O,
) {
    for mut state in states {
        for _ in 0..DIGITS {
            out.unit(alphabet[(state % R) as usize]);
            state /= R;
        }
    }
}

// Only the digit-producing loop is specialized. Header emission, mask choice
// and hashing remain shared. Constant divisors let LLVM use reciprocal
// multiplication in the loop regardless of the requested output type.
fn encode_body<const WINDOWS: bool>(
    data: &[u8],
    digest: &[u8],
    mask: u8,
    a: &[u16],
) -> ([u64; 4], Vec<u16>) {
    let n = data.len() + digest.len();
    let r = if WINDOWS { 254 } else { super::RADIX };
    debug_assert_eq!(a.len() as u64, r);
    let get = |i: usize| {
        if i < data.len() {
            data[i]
        } else {
            digest[i - data.len()]
        }
    };
    let bits = if WINDOWS { 8 } else { 16 };
    let lower = if WINDOWS { 1u64 << 23 } else { 1u64 << 31 };
    let limit = (lower >> bits) * r;
    let mut states = [lower; 4];
    let mut body = Vec::with_capacity(if WINDOWS {
        n + n / 100 + 16
    } else {
        n / 2 + n / 100 + 16
    });
    let count = if WINDOWS { n } else { n.div_ceil(2) };
    for i in (0..count).rev() {
        let symbol = if WINDOWS {
            u64::from(get(i) ^ mask)
        } else if i < data.len() / 2 {
            let at = i * 2;
            u64::from(u16::from_le_bytes([data[at], data[at + 1]]) ^ (u16::from(mask) * 257))
        } else {
            u64::from(get(i * 2) ^ mask)
                | (if i * 2 + 1 < n {
                    u64::from(get(i * 2 + 1) ^ mask) << 8
                } else {
                    0
                })
        };
        // Before each symbol lower <= x < lower*r. Since r < 2^bits,
        // one radix digit is mandatory. And r² > 2^bits, so two suffice.
        let mut x = states[i % 4];
        body.push(a[(x % r) as usize]);
        x /= r;
        if x >= limit {
            body.push(a[(x % r) as usize]);
            x /= r;
        }
        states[i % 4] = (x << bits) | symbol;
    }
    (states, body)
}
