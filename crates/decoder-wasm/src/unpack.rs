//! Decode the low-order byte stream of 31- and 32-bit pair words.
const THRESHOLD: u32 = 1870174576;

#[inline(always)]
fn value<const FORMAT: bool, const HEAVY: bool>(
    lo: u16,
    hi: u16,
    table: &[u16],
    high: &[u32],
) -> Result<u32, u32> {
    let a = u32::from(table[usize::from(lo)]);
    let b = if HEAVY {
        high[usize::from(hi)]
    } else {
        u32::from(table[usize::from(hi)])
    };
    if FORMAT && (a == 0 || b == 0) {
        return Err(super::CHARACTER);
    }
    // In unchecked mode a zero high digit still contributes -63385. The heavy
    // table stores 63385 * (digit - 1) + 1 only for valid entries.
    Ok(if HEAVY {
        a.wrapping_add(b)
            .wrapping_sub(2 + if b == 0 { 63384 } else { 0 })
    } else {
        a.wrapping_add(63385 * b).wrapping_sub(63386)
    })
}

#[derive(Default)]
struct Bits {
    carry: u32,
    shift: u32,
}

impl Bits {
    #[inline(always)]
    fn push(&mut self, value: u32) -> (u32, usize) {
        let word = self.carry | (value << self.shift);
        let narrow = (value & 0x7fff_ffff) > THRESHOLD;
        if self.shift == 0 {
            if narrow {
                self.shift = 7;
                self.carry = word >> 24;
                return (word, 3);
            }
            self.carry = 0;
        } else {
            self.carry = value >> (32 - self.shift);
            self.shift -= u32::from(narrow);
        }
        (word, 4)
    }
}

/// Expand a byte-aligned run of the same valid 32-bit word. Return the number
/// of four-word groups written. The normal loop handles all other pairs. A final pair always remains for the padding checks.
#[inline(never)]
fn repeated_prefix(input: &[u16], out: &mut [u8], table: &[u16], mask: u32) -> usize {
    if input.len() < 32 || input[..2] != input[2..4] {
        return 0;
    }
    let a = u32::from(table[usize::from(input[0])]);
    let b = u32::from(table[usize::from(input[1])]);
    if a == 0 || b == 0 {
        return 0;
    }
    let word = (a - 1) + (b - 1) * 63385;
    if word & 0x7fff_ffff > THRESHOLD {
        return 0;
    }
    let glyphs = [
        input[0], input[1], input[0], input[1], input[0], input[1], input[0], input[1],
    ];
    let words = [(word ^ mask).to_le(); 4];
    let mut groups = 0;
    for (src, dst) in input[..input.len() - 1]
        .chunks_exact(8)
        .zip(out.chunks_exact_mut(16))
    {
        if src != glyphs {
            break;
        }
        // SAFETY: the local four-word source and 16-byte output chunk are disjoint.
        unsafe {
            core::ptr::copy_nonoverlapping(words.as_ptr().cast::<u8>(), dst.as_mut_ptr(), 16);
        }
        groups += 1;
    }
    groups
}

pub fn unpack<const FORMAT: bool, const HEAVY: bool>(
    text: &[u16],
    start: usize,
    out: &mut [u8],
    mask_byte: u8,
    table: &[u16],
    high: &[u32],
    check_coverage: bool,
) -> u32 {
    let mask = u32::from(mask_byte) * 0x01010101;
    let mut state = Bits::default();
    let input = &text[start..];
    let groups = repeated_prefix(input, out, table, mask);
    let mut at = groups * 16;
    let mut rest = &input[groups * 8..];
    while rest.len() > 8 && out.len() - at >= 16 {
        let (chunk, tail) = rest.split_at(8);
        for digits in chunk.chunks_exact(2) {
            let v = match value::<FORMAT, HEAVY>(digits[0], digits[1], table, high) {
                Ok(v) => v,
                Err(e) => return e,
            };
            let (word, width) = state.push(v);
            // SAFETY: four stores fit in the reserved 16 bytes, each advancing by at most four.
            unsafe {
                out.as_mut_ptr()
                    .add(at)
                    .cast::<u32>()
                    .write_unaligned((word ^ mask).to_le())
            }
            at += width;
        }
        rest = tail;
    }
    let mut last_word = 0;
    let mut last_width = 0;
    for digits in rest.chunks(2) {
        let v = if let Some(&hi) = digits.get(1) {
            match value::<FORMAT, HEAVY>(digits[0], hi, table, high) {
                Ok(v) => v,
                Err(e) => return e,
            }
        } else if FORMAT {
            return super::CHARACTER;
        } else {
            // JavaScript converts the missing digit's NaN to zero.
            0
        };
        (last_word, last_width) = state.push(v);
        let word = last_word ^ mask;
        if at + 4 <= out.len() {
            // SAFETY: four bytes are available at this offset.
            unsafe {
                out.as_mut_ptr()
                    .add(at)
                    .cast::<u32>()
                    .write_unaligned(word.to_le())
            }
        } else {
            for (i, b) in word.to_le_bytes().into_iter().enumerate() {
                if let Some(byte) = out.get_mut(at + i) {
                    *byte = b;
                }
            }
        }
        at += last_width;
    }
    if (FORMAT || check_coverage) && at < out.len() {
        return super::LENGTH;
    }
    if FORMAT {
        let remaining = out.len() as i64 - at as i64 + last_width as i64;
        if text.len() > start && remaining <= 0 {
            return super::LENGTH;
        }
        if state.carry != 0
            || (remaining < 4 && (last_word.wrapping_shr((8 * remaining) as u32)) != 0)
        {
            return super::PADDING;
        }
    }
    // A 31-bit word at shift zero advances three bytes but writes four. The
    // final store therefore determines how much of a reused arena to clear.
    let covered = if last_width == 0 {
        0
    } else {
        at - last_width + 4
    };
    if covered < out.len() {
        out[covered..].fill(0);
    }
    0
}
