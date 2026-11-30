//! Exact mask ranking on the encoder's bounded (at most 4 KiB) sample.
//! Every mask begins at bit zero. A narrow symbol schedules its mask seven
//! bits ahead, a wide one fifteen. Masks visiting the same bit position can
//! take those two transitions together using four 64-bit sets.
use super::ILLEGAL;

const IS_WIDE: [u8; 128] = {
    let mut table = [0; 128];
    let mut i = 0;
    while i < ILLEGAL.len() {
        table[ILLEGAL[i] as usize] = 1;
        i += 1;
    }
    table
};

// Construct the 32 KiB of derived masks once. Serializing the sparse table
// into the workbench Wasm would add about 16 KiB to its compressed JS module.
fn wide_masks() -> &'static [[[u64; 4]; 128]] {
    static TABLE: std::sync::OnceLock<Vec<[[u64; 4]; 128]>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let mut sets = vec![[[0; 4]; 128]; 8];
        for (phase, row) in sets.iter_mut().enumerate() {
            for mask in 0..256 {
                // XORing each source byte rotates the seven observed mask bits
                // according to the starting bit within the first byte.
                let prefix_mask = (mask as u8).rotate_left(phase as u32) >> 1;
                for prefix in ILLEGAL {
                    row[(prefix_mask ^ prefix) as usize][mask / 64] |= 1 << (mask % 64);
                }
            }
        }
        sets
    })
}

// Finish up to six real prefix bits. Missing input bits are zero after
// masking, as in the symbol writer. A path may already be past the last bit.
fn tail(data: &[u8], mask: u8, mut pos: usize) -> usize {
    let mut length = 0;
    while pos < data.len() * 8 {
        let at = pos / 8;
        let word = u16::from_be_bytes([data[at] ^ mask, data.get(at + 1).map_or(0, |b| b ^ mask)]);
        let prefix = ((word >> (9 - pos % 8)) & 127) as u8;
        let wide = usize::from(ILLEGAL.contains(&prefix));
        pos += 7 + 8 * wide;
        length += 1 + wide;
    }
    length
}

pub(super) fn scores(data: &[u8]) -> [u16; 256] {
    debug_assert!(data.len() <= 4096);
    let wide_masks = wide_masks();
    let mut pending = [[0u64; 4]; 16];
    pending[0] = [u64::MAX; 4];
    let mut widths = [0u16; 256];
    let end = (data.len() * 8).saturating_sub(6);
    for pos in 0..end {
        let at = pos / 8;
        let phase = pos % 8;
        let word = u16::from_be_bytes([data[at], data.get(at + 1).copied().unwrap_or(0)]);
        let prefix = usize::from((word >> (9 - phase)) & 127);
        let active = std::mem::take(&mut pending[pos % 16]);
        for (group, masks) in active.into_iter().enumerate() {
            let mut wide = masks & wide_masks[phase][prefix][group];
            pending[(pos + 7) % 16][group] |= masks ^ wide;
            pending[(pos + 15) % 16][group] |= wide;
            while wide != 0 {
                widths[group * 64 + wide.trailing_zeros() as usize] += 1;
                wide &= wide - 1;
            }
        }
    }
    // If N emitted bytes included W wide symbols, their consumed bits are
    // exactly 7*N + W. Every mask is pending exactly once. Recover N from
    // its position and finish any partial prefix independently.
    for pos in end..end + 16 {
        for (group, &active) in pending[pos % 16].iter().enumerate() {
            let mut masks = active;
            while masks != 0 {
                let mask = group * 64 + masks.trailing_zeros() as usize;
                let bytes = (pos - usize::from(widths[mask])) / 7;
                widths[mask] = (bytes + tail(data, mask as u8, pos)) as u16;
                masks &= masks - 1;
            }
        }
    }
    widths
}

// Score the five full-input candidates together. Their byte offsets diverge,
// but each eight symbols return every lane to a byte boundary. Four symbols
// fit in one u64 at either starting phase, even if all four are wide.
#[inline(always)]
fn four<const PHASE: u32>(bytes: &[u8], xor: u64) -> usize {
    let mut word = (u64::from_be_bytes(bytes[..8].try_into().unwrap()) ^ xor) << PHASE;
    let mut wide = 0;
    for _ in 0..4 {
        let extra = usize::from(IS_WIDE[(word >> 57) as usize]);
        word <<= 7 + 8 * extra;
        wide += extra;
    }
    wide
}

pub(super) fn finalists(data: &[u8], masks: [u8; 5]) -> (usize, u8) {
    let xor = masks.map(|m| u64::from(m) * 0x0101010101010101);
    let mut at = [0; 5];
    let mut skipped = [0; 5];
    // A repeated byte gives exactly the same eight symbols each time a lane
    // returns to phase zero. Skip whole groups in a leading fill (including
    // fills followed by a nonconstant digest), then score the remaining bytes.
    let run = data
        .iter()
        .position(|&b| b != data[0])
        .unwrap_or(data.len());
    if run >= 15 {
        for i in 0..5 {
            let width = group_width(&data[..15], xor[i]);
            skipped[i] = run / width;
            at[i] = skipped[i] * width;
        }
    } else if let Some((period, length)) = periodic_prefix(data) {
        for i in 0..5 {
            let cycle = find_cycle(data, period, xor[i]);
            let repeats = (length - cycle.start) / cycle.width;
            at[i] = cycle.start + repeats * cycle.width;
            skipped[i] = cycle.prefix_groups + repeats * cycle.groups;
        }
    }
    let mut groups = 0;
    // One group consumes at most 15 input bytes. Use the scalar writer to
    // score each remaining suffix, including zero padding at its actual end.
    while at.iter().all(|&p| data.len() - p >= 15) {
        for i in 0..5 {
            let block = &data[at[i]..at[i] + 15];
            at[i] += group_width(block, xor[i]);
        }
        groups += 1;
    }
    masks
        .into_iter()
        .zip(at)
        .zip(skipped)
        .map(|((m, p), skip)| (p + groups + skip + score(&data[p..], m), m))
        .min()
        .unwrap()
}

#[inline(always)]
fn group_width(block: &[u8], xor: u64) -> usize {
    let half = 3 + four::<0>(block, xor);
    half + 4 + four::<4>(&block[half..], xor)
}

const MAX_PERIOD: usize = 64;

fn periodic_prefix(data: &[u8]) -> Option<(usize, usize)> {
    // A short matching prefix bounds the work on ordinary data. Extend only
    // confirmed repetitions. Any partial final block stays in the usual scorer.
    if data.len() < 1024 {
        return None;
    }
    let period = (1..=MAX_PERIOD).find(|&n| data[n..].starts_with(&data[..MAX_PERIOD]))?;
    let mut at = period + MAX_PERIOD;
    for (a, b) in data[at..]
        .chunks_exact(16)
        .zip(data[at - period..].chunks_exact(16))
    {
        if a != b {
            break;
        }
        at += 16;
    }
    if at < 1024 {
        return None;
    }
    Some((period, at))
}

// Each group ends on a byte boundary. In a repeated prefix, the starting
// byte modulo the period determines both its symbols and the next phase.
struct Cycle {
    start: usize,
    prefix_groups: usize,
    width: usize,
    groups: usize,
}

fn find_cycle(data: &[u8], period: usize, xor: u64) -> Cycle {
    // periodic_prefix guarantees at least 1,024 bytes. At most 64 phases
    // can be visited once, and a group reads at most 15 bytes.
    let mut seen = [(0usize, 0usize); MAX_PERIOD];
    let (mut at, mut count) = (0, 0);
    loop {
        let (start, entry) = &mut seen[at % period];
        if *entry != 0 {
            let prefix_groups = *entry - 1;
            return Cycle {
                start: *start,
                prefix_groups,
                width: at - *start,
                groups: count - prefix_groups,
            };
        }
        *start = at;
        *entry = count + 1;
        at += group_width(&data[at..at + 15], xor);
        count += 1;
    }
}

pub(super) fn repeated_cycle(data: &[u8], mask: u8) -> Option<(usize, usize, usize)> {
    let (period, length) = periodic_prefix(data)?;
    let cycle = find_cycle(data, period, u64::from_ne_bytes([mask; 8]));
    Some((
        cycle.start,
        cycle.width,
        (length - cycle.start) / cycle.width,
    ))
}

pub(super) fn score(data: &[u8], mask: u8) -> usize {
    let xor = u64::from_ne_bytes([mask; 8]);
    let mut bytes = data;
    let mut groups = 0;
    while bytes.len() >= 15 {
        let width = group_width(&bytes[..15], xor);
        groups += 1;
        bytes = &bytes[width..];
    }
    // Eight symbols consume seven input bytes plus one for each wide symbol.
    // They occupy eight output bytes plus that same number of extra bytes.
    data.len() - bytes.len() + groups + tail(bytes, mask, 0)
}
