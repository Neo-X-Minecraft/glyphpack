//! Count and emit repeated pair-encoder input words in whole phase cycles.
use super::{count_pairs_in, score_four, Input};

// Identify a run of the same little-endian word at the start of a slice.
// Check two words before scanning; unrelated input pays a bounded cost.
pub(super) fn repeated_prefix(data: &[u8]) -> (usize, u32) {
    if data.len() < (32 + 31) * 4 || data[..4] != data[4..8] {
        return (0, 0);
    }
    let pair = u64::from_le_bytes(data[..8].try_into().unwrap());
    let mut end = 8;
    for next in data[8..].chunks_exact(8) {
        if u64::from_le_bytes(next.try_into().unwrap()) != pair {
            break;
        }
        end += 8;
    }
    if data[end..].starts_with(&data[..4]) {
        end += 4;
    }
    (end / 4, pair as u32)
}

// Each narrow pair advances the phase by one bit. When a rotated input word
// has a zero in bit 30 it is wide, and the phase then stays fixed. After one
// incoming word plus 31 rotations every word except all-ones has settled.
// All-ones consumes 31 bits per pair, and 31 input words repeat its phase.
// Keep at least 32 words to establish the same carry from any preceding slice.
pub(super) fn skipped_groups(words: usize) -> usize {
    words.saturating_sub(32) / 31
}

// Leave the scoring loops over ordinary words unchanged. Candidate masks
// share the same shortened slices. Only an all-ones translated run needs
// an extra pair per skipped group.
pub(super) struct ScoringInput<'a> {
    pub(super) body: Input<'a>,
    pub(super) words: usize,
    groups: [(u32, usize); 3],
}

impl<'a> ScoringInput<'a> {
    pub(super) fn new(input: &Input<'a>) -> Self {
        let mut parts = input.parts;
        let mut groups = [(0, 0); 3];
        let mut words = 0;
        for (part, group) in parts.iter_mut().zip(&mut groups) {
            let (run, word) = repeated_prefix(part);
            let count = skipped_groups(run);
            if count != 0 {
                let skipped = 31 * count;
                words += skipped;
                *part = &part[4 * skipped..];
                *group = (word, count);
            }
        }
        Self {
            body: Input {
                parts,
                len: input.len - words * 4,
            },
            groups,
            words,
        }
    }

    pub(super) fn skipped(&self, mask: u8) -> usize {
        if self.words == 0 {
            return 0;
        }
        let all_ones = !(u32::from(mask) * 0x01010101);
        self.words
            + self
                .groups
                .iter()
                .filter(|g| g.0 == all_ones)
                .map(|g| g.1)
                .sum::<usize>()
    }

    pub(super) fn count(&self, mask: u8) -> usize {
        count_pairs_in(&self.body, mask) + self.skipped(mask)
    }

    #[cfg(any(
        target_arch = "aarch64",
        all(target_arch = "wasm32", target_feature = "simd128"),
        test
    ))]
    pub(super) fn all(&self) -> [usize; 256] {
        let mut counts = super::mask_scores::scores(&self.body, self.words);
        for &(word, groups) in &self.groups {
            // One extra pair per group can occur only when this word becomes
            // all ones under a single repeating mask byte.
            let byte = word as u8;
            if groups != 0 && u32::from(byte) * 0x01010101 == word {
                counts[usize::from(!byte)] += groups;
            }
        }
        counts
    }

    pub(super) fn four(&self, masks: [u8; 4]) -> [usize; 4] {
        let mut counts = score_four(&self.body, masks);
        if self.words != 0 {
            for (count, mask) in counts.iter_mut().zip(masks) {
                *count += self.skipped(mask);
            }
        }
        counts
    }
}
