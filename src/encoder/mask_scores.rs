//! Score all XOR masks in one pass over the input's bit positions. Each set
//! in the ring holds the masks whose next pair starts at that position.
//! The outgoing subsets advance by exactly 31 or 32 bits.
use super::{Input, THRESHOLD};
#[cfg(not(target_arch = "aarch64"))]
use std::sync::OnceLock;

type MaskSet = [u64; 4];
const HEAD_SHIFT: u32 = 23;
const CUTOFF: u8 = (THRESHOLD >> HEAD_SHIFT) as u8;
const LOW_BITS: u32 = (1 << HEAD_SHIFT) - 1;

// For a bit offset and unmasked leading byte, each possible masked leading
// byte identifies one XOR mask. All bytes above CUTOFF yield narrow pairs.
// Store two outcomes so only the one mask tied on that byte needs a decision.
fn fill_mask_sets(table: &mut [MaskSet]) {
    // The fixed 0xde cutoff leaves one class of 32 leading bytes
    // (0xe0..=0xff) plus 0xdf. The inclusive outcome also admits 0xde.
    const {
        assert!(CUTOFF == 0xde);
    }
    for phase in 0..8 {
        let rotation = (phase as u32 + HEAD_SHIFT) & 7;
        let mut classes = [[0; 4]; 8];
        for mask in 0u8..=255 {
            // A masked byte has three leading ones when these three
            // unmasked bits are the complement of the rotated mask.
            let prefix = !mask.rotate_right(rotation) >> 5;
            insert_mask(&mut classes[usize::from(prefix)], mask);
        }
        for head in 0u8..=255 {
            let mut matching = classes[usize::from(head >> 5)];
            insert_mask(&mut matching, (head ^ (CUTOFF + 1)).rotate_left(rotation));
            let index = phase * 512 + usize::from(head) * 2;
            table[index] = matching;
            insert_mask(&mut matching, (head ^ CUTOFF).rotate_left(rotation));
            table[index + 1] = matching;
        }
    }
}

#[cfg(not(target_arch = "aarch64"))]
fn mask_sets() -> &'static [MaskSet] {
    static SETS: OnceLock<Vec<MaskSet>> = OnceLock::new();
    SETS.get_or_init(|| {
        let mut table = vec![[0; 4]; 8 * 512];
        fill_mask_sets(&mut table);
        table
    })
}

#[cfg(target_arch = "aarch64")]
// Initialize the native table in place. Reusable encoders require no
// additional heap allocation, and first use does not put 128 KiB on the stack.
// The read guard spans the complete scoring pass; readers can run concurrently.
fn mask_sets() -> std::sync::RwLockReadGuard<'static, [MaskSet; 4096]> {
    use std::sync::{Once, RwLock};

    static TABLE: RwLock<[MaskSet; 4096]> = RwLock::new([[0; 4]; 4096]);
    static READY: Once = Once::new();

    READY.call_once(|| fill_mask_sets(&mut TABLE.write().unwrap()[..]));
    TABLE.read().unwrap()
}

#[inline]
fn insert_mask(set: &mut MaskSet, mask: u8) {
    set[usize::from(mask / 64)] |= 1u64 << (mask % 64);
}

// At an aligned word, the leading XOR byte is mask.rotate_left(1).
// A masked head above 0xdf therefore rejects two runs of 16 original
// masks with identical bits 4..6, one in each half of the mask space.
#[cfg(any(target_arch = "aarch64", test))]
fn aligned_narrow(word: u32) -> MaskSet {
    const {
        assert!(HEAD_SHIFT == 23 && CUTOFF == 0xde);
    }
    let index = head_index(word);
    let head = (index / 2) as u8;
    let class = !head >> 5;
    let group = usize::from(class >> 2);
    let lanes = 0xffffu64 << (u32::from(class & 3) * 16);
    let mut result = [0; 4];
    result[group] = lanes;
    result[group + 2] = lanes;
    insert_mask(
        &mut result,
        (head ^ (CUTOFF + 1)).rotate_left(HEAD_SHIFT & 7),
    );
    if index & 1 != 0 {
        insert_mask(&mut result, (head ^ CUTOFF).rotate_left(HEAD_SHIFT & 7));
    }
    result
}

// For byte lengths divisible by four, a minimum-length body requires a
// wide pair at every aligned input word. One narrow pair leaves a bit
// that needs another symbol even if every other pair is wide.
pub(super) fn all_wide(input: &Input<'_>) -> MaskSet {
    debug_assert_eq!(input.len % 4, 0);
    #[cfg(not(target_arch = "aarch64"))]
    let sets = mask_sets();
    let mut eligible = [!0; 4];
    let mut word = 0u32;
    let mut shift = 0;
    for part in input.parts {
        for &byte in part {
            word |= u32::from(byte) << shift;
            shift += 8;
            if shift == 32 {
                #[cfg(target_arch = "aarch64")]
                let narrow = aligned_narrow(word);
                #[cfg(not(target_arch = "aarch64"))]
                let narrow = &sets[head_index(word)];
                for group in 0..4 {
                    eligible[group] &= !narrow[group];
                }
                if eligible == [0; 4] {
                    return eligible;
                }
                word = 0;
                shift = 0;
            }
        }
    }
    eligible
}

#[inline(always)]
fn head_index(unmasked: u32) -> usize {
    let head = (unmasked >> HEAD_SHIFT) as u8;
    // Rotate the tied mask from bits 23..30 into phase zero of the
    // current window before comparing its remaining 23 bits.
    let repeated = u32::from((head ^ CUTOFF).rotate_left(HEAD_SHIFT & 7)) * 0x01010101;
    let tie_narrows = ((unmasked ^ repeated) & LOW_BITS) > (THRESHOLD as u32 & LOW_BITS);
    usize::from(head) * 2 + usize::from(tie_narrows)
}

pub(super) fn scores(input: &Input<'_>, skipped_words: usize) -> [usize; 256] {
    let mut frontier = [[0u64; 4]; 32];
    frontier[0] = [!0; 4];
    let mut scores = [0; 256];
    let sets = mask_sets();
    let mut row = 0usize;
    for (part_index, data) in input.parts.iter().enumerate() {
        // Copy the last seven bytes and enough of the following slices to
        // inspect spanning symbols. After the final byte, padding can change
        // a last pair's width but it still contributes exactly one pair.
        let limit = data.len().saturating_sub(7);
        let mut edge = [0u8; 16];
        let tail = &data[limit..];
        edge[..tail.len()].copy_from_slice(tail);
        let mut filled = tail.len();
        for next in &input.parts[part_index + 1..] {
            let take = next.len().min(edge.len() - filled);
            edge[filled..filled + take].copy_from_slice(&next[..take]);
            filled += take;
        }
        for (source, bytes) in [(*data, limit), (&edge[..], tail.len())] {
            for bytes in source.windows(8).take(bytes) {
                let word = u64::from_le_bytes(bytes.try_into().unwrap());
                for phase in 0..8 {
                    let unmasked = (word >> phase) as u32;
                    let idx = phase * 512 + head_index(unmasked);
                    let condition = &sets[idx];
                    let current = row + phase;
                    // A wide pair returns to this ring slot after 32 bits.
                    // A narrow pair returns one slot earlier after 31 bits.
                    let earlier = current.wrapping_sub(1) & 31;
                    let mut narrow = [0; 4];
                    for group in 0..4 {
                        let active = frontier[current][group];
                        narrow[group] = active & condition[group];
                        frontier[current][group] = active ^ narrow[group];
                        frontier[earlier][group] |= narrow[group];
                    }
                    // A narrow symbol starting at an aligned boundary is the
                    // only symbol that does not cross the next boundary.
                    if current == 0 {
                        add_to_set(&mut scores, narrow, 1);
                    }
                }
                row = (row + 8) & 31;
            }
        }
    }
    // Every mask is in exactly one terminal slot. Restore the common
    // contribution of repeated input words once here; all-ones runs get
    // their extra narrow pairs in ScoringInput::all.
    for extra in 0..32 {
        let boundaries = skipped_words + input.len / 4 + (row + extra) / 32;
        add_to_set(&mut scores, frontier[(row + extra) & 31], boundaries);
    }
    scores
}

#[inline]
fn add_to_set(scores: &mut [usize; 256], masks: MaskSet, amount: usize) {
    for (group, mut active) in masks.into_iter().enumerate() {
        while active != 0 {
            scores[group * 64 + active.trailing_zeros() as usize] += amount;
            active &= active - 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::count_pairs_in;

    #[test]
    fn aligned_mask_sets_match_both_sides_of_every_threshold_tie() {
        let low = THRESHOLD as u32 & LOW_BITS;
        for head in 0u8..=255 {
            let tie = (head ^ CUTOFF).rotate_left(HEAD_SHIFT & 7);
            let repeated = u32::from(tie) * 0x01010101;
            for translated in [low, low + 1] {
                let word = u32::from(head) << HEAD_SHIFT | ((translated ^ repeated) & LOW_BITS);
                let narrow = aligned_narrow(word);
                for mask in 0u8..=255 {
                    let masked = word ^ (u32::from(mask) * 0x01010101);
                    assert_eq!(
                        narrow[usize::from(mask / 64)] & (1 << (mask % 64)) != 0,
                        u64::from(masked & 0x7fffffff) > THRESHOLD,
                    );
                }
            }
        }
    }

    #[test]
    fn minimum_rejects_a_narrow_final_word_across_slices() {
        let mask = 0x53usize;
        for delta in 0..=1 {
            let mut bytes = vec![0u8; 8];
            bytes.extend_from_slice(&(THRESHOLD as u32 + delta).to_le_bytes());
            for byte in &mut bytes {
                *byte ^= mask as u8;
            }
            for (a, b) in [(1, 7), (2, 10), (3, 9)] {
                let input = Input {
                    parts: [&bytes[..a], &bytes[a..b], &bytes[b..]],
                    len: bytes.len(),
                };
                let eligible = all_wide(&input);
                assert_eq!(eligible[mask / 64] & (1 << (mask % 64)) != 0, delta == 0);
                assert_eq!(
                    count_pairs_in(&Input::new(&bytes, &[]), mask as u8),
                    3 + delta as usize
                );
            }
        }
    }

    #[test]
    fn all_counts_match_scalar_across_slices_and_threshold_ties() {
        let mut state = 0xace77u32;
        for len in (0..40).chain([63, 128, 255, 1025, 2048, 4097, 32769]) {
            let data: Vec<u8> = (0..len)
                .map(|_| {
                    state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                    (state >> 24) as u8
                })
                .collect();
            let boundary: Vec<u8> = (0..len)
                .map(|i| {
                    // Repeated threshold words on both sides of strict comparison.
                    (THRESHOLD as u32 + (i / 4 % 3) as u32 - 1).to_le_bytes()[i & 3]
                })
                .collect();
            for data in [data, boundary] {
                let expected: [usize; 256] =
                    std::array::from_fn(|m| count_pairs_in(&Input::new(&data, &[]), m as u8));
                for split in [
                    (0, len),
                    (len / 2, len / 2),
                    (len / 3, (len / 3 + 2).min(len)),
                ] {
                    let (a, b) = split;
                    let input = Input {
                        parts: [&data[..a], &data[a..b], &data[b..]],
                        len,
                    };
                    if len % 4 == 0 {
                        let wide = all_wide(&input);
                        for mask in 0..256 {
                            assert_eq!(
                                wide[mask / 64] & (1 << (mask % 64)) != 0,
                                expected[mask] == len / 4
                            );
                        }
                    }
                    assert_eq!(scores(&input, 0), expected, "length {len}, splits {a}, {b}");
                }
            }
        }
    }
}
