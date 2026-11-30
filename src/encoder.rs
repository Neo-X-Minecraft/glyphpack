//! Tagged pair/ANS/Windows encoding and adaptive XOR selection. No HTML or compression.
use crate::hash::{blake3_for_encoding, xxhash32};
pub use crate::packing::Packing;
use std::sync::OnceLock;
#[path = "encoder/ans.rs"]
mod ans;
#[path = "encoder/repeated.rs"]
mod repeated;
use repeated::{repeated_prefix, skipped_groups, ScoringInput};

#[cfg(any(
    target_arch = "aarch64",
    all(target_arch = "wasm32", target_feature = "simd128"),
    test
))]
#[path = "encoder/mask_scores.rs"]
mod mask_scores;

#[cfg(not(target_family = "wasm"))]
#[path = "encoder/parallel.rs"]
mod parallel;

pub const FORMAT_VERSION: u8 = 1;
pub const RADIX: u64 = 63385;
pub const THRESHOLD: u64 = RADIX * RADIX - 2147483649;
static ALPHABET: OnceLock<Vec<u16>> = OnceLock::new();

/// Ordered BMP alphabet shared with the JS table; excludes HTML '<', controls,
/// surrogates, noncharacters, BOM, and JS line/paragraph separators.
pub fn alphabet() -> &'static [u16] {
    ALPHABET.get_or_init(|| {
        let mut alphabet = Vec::with_capacity(RADIX as usize);
        for (start, end) in crate::packing::UNICODE_RANGES {
            alphabet.extend((start..end).map(|c| c as u16));
        }
        alphabet
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Integrity {
    None,
    Fast,
    Secure,
}
impl Integrity {
    pub fn kind(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Fast => 1,
            Self::Secure => 2,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Fast => "fast",
            Self::Secure => "secure",
        }
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "none" => Ok(Self::None),
            "fast" => Ok(Self::Fast),
            "secure" => Ok(Self::Secure),
            _ => Err("checksum must be none, fast or secure".into()),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effort {
    Full,
    Fast,
}
#[derive(Clone, Debug)]
pub struct EncodeOptions {
    pub packing: Packing,
    pub integrity: Integrity,
    pub mask: Option<u8>,
    pub effort: Effort,
}
impl Default for EncodeOptions {
    fn default() -> Self {
        Self {
            packing: Packing::Pair,
            integrity: Integrity::Secure,
            mask: None,
            effort: Effort::Full,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct MaskSelection {
    pub mask: u8,
    pub pairs: usize,
    pub baseline_pairs: usize,
    pub candidates: usize,
}

// Treat the message and its small digest as one bitstream without copying the
// message. The third slice is used by sampled ranking (prefix, suffix, digest).
// Queue state spans slice boundaries, including boundaries inside a word.
struct Input<'a> {
    parts: [&'a [u8]; 3],
    len: usize,
}
impl<'a> Input<'a> {
    fn new(data: &'a [u8], trailer: &'a [u8]) -> Self {
        Self {
            parts: [data, trailer, &[]],
            len: data.len() + trailer.len(),
        }
    }
    fn sample(&self) -> Self {
        debug_assert!(self.len > 32768 && self.parts[2].is_empty());
        // All callers have at most a 32-byte trailer, so both sample windows
        // start in the original message. Their concatenation exactly matches
        // copying the first/last 16 KiB of the complete stored input.
        Self {
            parts: [
                &self.parts[0][..16384],
                &self.parts[0][self.len - 16384..],
                self.parts[1],
            ],
            len: 32768,
        }
    }
}

/// Count body pairs without allocating translated copies. Appending an input
/// word needs at most 63 bits; draining leaves at most 31 pending bits.
pub fn count_pairs(data: &[u8], mask: u8) -> usize {
    ScoringInput::new(&Input::new(data, &[])).count(mask)
}

fn count_pairs_in(input: &Input<'_>, mask: u8) -> usize {
    let (mut queue, mut bits, mut count) = (0u64, 0u32, 0usize);
    let xor_word = u32::from(mask) * 0x01010101;
    for data in input.parts {
        for part in data.chunks(4) {
            // Four input bytes become one LE load and one word-wide XOR. Only the
            // final short part needs byte assembly; no unaligned/unsafe loads.
            let word = if let Ok(bytes) = <[u8; 4]>::try_from(part) {
                u64::from(u32::from_le_bytes(bytes) ^ xor_word)
            } else {
                part.iter()
                    .enumerate()
                    .fold(0u64, |v, (i, &b)| v | (u64::from(b ^ mask) << (8 * i)))
            };
            queue |= word << bits;
            bits += (part.len() * 8) as u32;
            while bits >= 32 {
                let width = if queue & 0x7fffffff > THRESHOLD {
                    31
                } else {
                    32
                };
                queue >>= width;
                bits -= width;
                count += 1;
            }
        }
    }
    count + usize::from(bits != 0)
}

// Count one complete input word with a 32-bit carry. Normally this emits one
// pair and retains 0..31 bits. At the rare 31->32-bit transition, the previous
// carry forms one narrow pair and the new word forms a second pair.
#[inline(always)]
fn score_word(carry: &mut u32, bits: &mut u32, count: &mut usize, word: u32) {
    let value = *carry | (word << *bits);
    let next = *bits + u32::from(u64::from(value & 0x7fffffff) > THRESHOLD);
    if next < 32 {
        *carry = if next == 0 { 0 } else { word >> (32 - next) };
        *bits = next;
        *count += 1;
    } else {
        debug_assert_eq!(next, 32);
        let reduced = u64::from(word & 0x7fffffff) > THRESHOLD;
        *carry = if reduced { word >> 31 } else { 0 };
        *bits = u32::from(reduced);
        *count += 2;
    }
}

// Four independent carry chains share each load. Mask order, exact scores and
// deterministic ties are unchanged. Short slice tails use the general queue;
// subsequent slices continue from exactly that carry state.
fn score_four(input: &Input<'_>, masks: [u8; 4]) -> [usize; 4] {
    let mut queues = [0u32; 4];
    let mut bits = [0u32; 4];
    let mut counts = [0usize; 4];
    let masks = masks.map(|m| u32::from(m) * 0x01010101);
    for data in input.parts {
        for part in data.chunks(4) {
            if let Ok(bytes) = <[u8; 4]>::try_from(part) {
                let word = u32::from_le_bytes(bytes);
                for lane in 0..4 {
                    score_word(
                        &mut queues[lane],
                        &mut bits[lane],
                        &mut counts[lane],
                        word ^ masks[lane],
                    );
                }
            } else {
                for lane in 0..4 {
                    let word = part.iter().enumerate().fold(0u64, |v, (i, &b)| {
                        v | (u64::from(b ^ masks[lane] as u8) << (8 * i))
                    });
                    let mut queue = u64::from(queues[lane]) | word << bits[lane];
                    bits[lane] += (part.len() * 8) as u32;
                    while bits[lane] >= 32 {
                        let width = if queue & 0x7fffffff > THRESHOLD {
                            31
                        } else {
                            32
                        };
                        queue >>= width;
                        bits[lane] -= width;
                        counts[lane] += 1;
                    }
                    queues[lane] = queue as u32;
                }
            }
        }
    }
    for i in 0..4 {
        counts[i] += usize::from(bits[i] != 0);
    }
    counts
}

const PRIORITY: [u8; 7] = [255, 85, 170, 51, 204, 15, 240];
// Stable priority is part of deterministic encoder output. Construct it once at
// compile time rather than allocating and filtering 255 masks on every call.
const MASKS: [u8; 255] = {
    let mut out = [0; 255];
    let mut i = 0;
    while i < PRIORITY.len() {
        out[i] = PRIORITY[i];
        i += 1;
    }
    let mut mask = 1;
    while mask < 256 {
        let mut k = 0;
        let mut priority = false;
        while k < PRIORITY.len() {
            priority |= mask as u8 == PRIORITY[k];
            k += 1;
        }
        if !priority {
            out[i] = mask as u8;
            i += 1;
        }
        mask += 1;
    }
    out
};

// Keep the ranking scratch off the exact/small-input call stack. The original
// priority index makes every key unique: unstable selection + sorting eight
// keys is equivalent to the former stable sort of all 255 scores, without heap
// allocation or a full O(n log n) sort.
#[inline(never)]
fn shortlist(input: &ScoringInput<'_>) -> [u8; 8] {
    let mut ranked = [(0usize, 0u8); 255];
    #[cfg(any(
        target_arch = "aarch64",
        all(target_arch = "wasm32", target_feature = "simd128")
    ))]
    if input.body.len >= 2048 {
        let counts = input.all();
        for (index, &mask) in MASKS.iter().enumerate() {
            ranked[index] = (counts[usize::from(mask)], index as u8);
        }
        return finish_shortlist(&mut ranked);
    }
    rank_individually(input, &mut ranked);
    finish_shortlist(&mut ranked)
}

fn rank_individually(input: &ScoringInput<'_>, ranked: &mut [(usize, u8); 255]) {
    for (batch, masks) in MASKS.chunks(4).enumerate() {
        let counts = if let Ok(group) = <[u8; 4]>::try_from(masks) {
            input.four(group)
        } else {
            let mut counts = [0; 4];
            for (i, &mask) in masks.iter().enumerate() {
                counts[i] = input.count(mask);
            }
            counts
        };
        for (lane, &count) in counts.iter().take(masks.len()).enumerate() {
            let index = batch * 4 + lane;
            ranked[index] = (count, index as u8);
        }
    }
}

fn finish_shortlist(ranked: &mut [(usize, u8); 255]) -> [u8; 8] {
    ranked.select_nth_unstable(8);
    ranked[..8].sort_unstable();
    std::array::from_fn(|i| MASKS[ranked[i].1 as usize])
}

/// Full search is exact; sampled fast search retains identity on ties and never
/// enlarges its body. Header width is independent of the selected byte mask.
pub fn choose_mask(data: &[u8], effort: Effort) -> MaskSelection {
    choose_mask_in(&Input::new(data, &[]), effort)
}

fn consider(best: &mut MaskSelection, mask: u8, count: usize, minimum: usize) -> bool {
    best.candidates += 1;
    if count < best.pairs {
        best.mask = mask;
        best.pairs = count;
    }
    best.pairs == minimum
}

fn choose_mask_in(input: &Input<'_>, effort: Effort) -> MaskSelection {
    let scores = ScoringInput::new(input);
    let baseline = scores.count(0);
    let mut best = MaskSelection {
        mask: 0,
        pairs: baseline,
        baseline_pairs: baseline,
        candidates: 1,
    };
    let minimum = input.len.div_ceil(4);
    if best.pairs == minimum {
        return best;
    }
    let sampled = effort == Effort::Fast && input.len > 32768;
    let selected;
    let masks: &[u8] = if sampled {
        selected = shortlist(&ScoringInput::new(&input.sample()));
        &selected
    } else {
        &MASKS
    };
    // Preserve cheap early exits for common low-entropy inputs. The sampled
    // shortlist already ranks the strongest candidate first.
    let early = if sampled { 1 } else { PRIORITY.len() }.min(masks.len());
    for &mask in &masks[..early] {
        if consider(&mut best, mask, scores.count(mask), minimum) {
            return best;
        }
    }
    #[cfg(any(
        target_arch = "aarch64",
        all(target_arch = "wasm32", target_feature = "simd128")
    ))]
    // The direct AArch64 minimum test also pays off on short inputs.
    // Keep cheap scalar checks when repeated-word skipping shrank a large input.
    if !sampled
        && ((cfg!(target_arch = "aarch64") && scores.words == 0) || scores.body.len >= 2048)
        && input.len % 4 == 0
        && best.pairs == minimum + 1
    {
        // With only one pair to gain, test every mask for the exact minimum.
        // Walk the original candidate order to preserve ties and public counts.
        let eligible = mask_scores::all_wide(input);
        for &mask in &masks[early..] {
            let wide = eligible[usize::from(mask / 64)] & (1 << (mask % 64)) != 0;
            if consider(&mut best, mask, minimum + usize::from(!wide), minimum) {
                break;
            }
        }
        return best;
    }
    #[cfg(not(target_family = "wasm"))]
    if !sampled {
        if let Some(counts) =
            parallel::scores(&scores.body, &masks[early..], best.pairs - scores.words)
        {
            for (&mask, count) in masks[early..].iter().zip(counts) {
                if consider(&mut best, mask, count + scores.skipped(mask), minimum) {
                    return best;
                }
            }
            return best;
        }
    }
    #[cfg(any(
        target_arch = "aarch64",
        all(target_arch = "wasm32", target_feature = "simd128")
    ))]
    // Near the minimum, a later mask can finish the search early. Score all
    // masks together only when the remaining full search is likely to pay off.
    if !sampled && scores.body.len >= 2048 && best.pairs - minimum >= scores.body.len / 2048 {
        let counts = scores.all();
        for &mask in &masks[early..] {
            if consider(&mut best, mask, counts[usize::from(mask)], minimum) {
                break;
            }
        }
        return best;
    }
    for chunk in masks[early..].chunks(4) {
        let counts = if let Ok(group) = <[u8; 4]>::try_from(chunk) {
            scores.four(group)
        } else {
            let mut counts = [0; 4];
            for (i, &mask) in chunk.iter().enumerate() {
                counts[i] = scores.count(mask);
            }
            counts
        };
        for (&mask, count) in chunk.iter().zip(counts) {
            // candidates counts results considered in order; later parallel
            // results can be discarded after the exact minimum is reached.
            if consider(&mut best, mask, count, minimum) {
                return best;
            }
        }
    }
    best
}

// The caller reserves enough capacity for the packet. Copy the already
// written pairs in doubling blocks, including a final partial block.
fn extend_repeated<T: Copy>(out: &mut Vec<T>, pair: &[T], count: usize) {
    if count == 0 {
        return;
    }
    let start = out.len();
    out.extend_from_slice(pair);
    let mut copies = 1;
    while copies < count {
        let block = copies.min(count - copies);
        out.extend_from_within(start..start + block * pair.len());
        copies += block;
    }
}

// Output backends are monomorphized, so the packing loop contains no runtime
// format dispatcher. Byte output writes a whole symbol pair with one LE store;
// UTF-8 text and u16 callers never build an intermediate representation.
trait Output {
    fn reset(&mut self, units: usize);
    fn unit(&mut self, unit: u16);
    fn two_pairs(&mut self, values: [u16; 4]) {
        self.pair(values[0], values[1]);
        self.pair(values[2], values[3]);
    }
    fn repeat_pair(&mut self, low: u16, high: u16, count: usize) {
        for _ in 0..count {
            self.pair(low, high);
        }
    }
    fn pair(&mut self, low: u16, high: u16) {
        self.unit(low);
        self.unit(high);
    }
}
struct Units<'a>(&'a mut Vec<u16>);
impl Output for Units<'_> {
    fn two_pairs(&mut self, values: [u16; 4]) {
        self.0.extend_from_slice(&values);
    }
    fn reset(&mut self, n: usize) {
        self.0.clear();
        self.0.reserve(n);
    }
    fn repeat_pair(&mut self, low: u16, high: u16, count: usize) {
        extend_repeated(self.0, &[low, high], count);
    }
    fn unit(&mut self, c: u16) {
        self.0.push(c);
    }
    fn pair(&mut self, low: u16, high: u16) {
        self.0.extend_from_slice(&[low, high]);
    }
}
struct LittleEndian<'a>(&'a mut Vec<u8>);
impl Output for LittleEndian<'_> {
    fn reset(&mut self, n: usize) {
        self.0.clear();
        self.0.reserve(n * 2);
    }
    fn repeat_pair(&mut self, low: u16, high: u16, count: usize) {
        let pair = u32::from(low) | (u32::from(high) << 16);
        extend_repeated(self.0, &pair.to_le_bytes(), count);
    }
    fn unit(&mut self, c: u16) {
        self.0.extend_from_slice(&c.to_le_bytes());
    }
    fn pair(&mut self, low: u16, high: u16) {
        self.0
            .extend_from_slice(&(u32::from(low) | (u32::from(high) << 16)).to_le_bytes());
    }
}
struct Text<'a>(&'a mut String);
impl Output for Text<'_> {
    fn reset(&mut self, n: usize) {
        self.0.clear();
        self.0.reserve(n * 3);
    }
    fn unit(&mut self, c: u16) {
        self.0.push(char::from_u32(u32::from(c)).unwrap());
    }
}

fn utf8_stored_len(len: usize, integrity: Integrity) -> Result<usize, String> {
    len.checked_add([0, 4, 32][integrity.kind() as usize])
        .filter(|&size| size <= 0x40000000)
        .ok_or_else(|| "Payload too large".into())
}

fn write_utf8_text(data: &[u8], options: &EncodeOptions, size: usize, out: &mut String) {
    use crate::utf8_raw;
    let mut joined;
    let stored = if size == data.len() {
        data
    } else {
        joined = Vec::with_capacity(size);
        joined.extend_from_slice(data);
        match options.integrity {
            Integrity::Fast => joined.extend_from_slice(&xxhash32(data).to_le_bytes()),
            Integrity::Secure => joined.extend_from_slice(&blake3_for_encoding(data)),
            Integrity::None => unreachable!(),
        }
        &joined
    };
    let (mask, raw_len) = match options.mask {
        Some(mask) => (mask, None),
        None => {
            let (body, mask) = utf8_raw::best_mask(stored);
            (mask, Some(body + utf8_raw::header_len(size)))
        }
    };
    let envelope = [
        options.packing.tag() as u8,
        b'0' + options.integrity.kind() as u8,
    ];
    let prefix = std::str::from_utf8(&envelope).unwrap();
    out.clear();
    if options.packing == Packing::Utf8Compact {
        // Either candidate can grow beyond the final packet, even if that packet
        // fits the caller's buffer. Preserve its allocation until the winner is known.
        let text = compact_packet(stored, options.mask.unwrap_or(0), mask, raw_len, prefix);
        if out.capacity() < text.len() {
            *out = text;
        } else {
            out.push_str(&text);
        }
    } else {
        utf8_raw::append(stored, mask, prefix, out);
    }
}

fn compact_packet(
    stored: &[u8],
    dense_mask: u8,
    raw_mask: u8,
    raw_len: Option<usize>,
    prefix: &str,
) -> String {
    use crate::{utf8_compact, utf8_raw};
    let mut dense = String::new();
    utf8_compact::append(stored, dense_mask, prefix, &mut dense);
    // Mask ranking already counted the exact raw packet. Guards can only
    // grow it, and the dense representation has always won equal lengths.
    if raw_len.is_some_and(|n| n >= dense.len() - prefix.len()) {
        return dense;
    }
    let mut fast = String::new();
    utf8_raw::append(stored, raw_mask, "", &mut fast);
    if fast.len() < dense.len() - prefix.len() {
        utf8_compact::protect_in_place(&mut fast);
        if fast.len() < dense.len() - prefix.len() {
            dense.truncate(prefix.len());
            dense.push_str(&fast);
        }
    }
    dense
}

fn encode<O: Output>(data: &[u8], options: &EncodeOptions, out: &mut O) -> Result<(), String> {
    if options.packing.is_utf8() {
        // The codec is already known here. Re-entering through the public text
        // API also links a second copy of the non-UTF-8 writers into the workbench.
        let size = utf8_stored_len(data.len(), options.integrity)?;
        let mut text = String::new();
        write_utf8_text(data, options, size, &mut text);
        out.reset(text.len());
        for c in text.encode_utf16() {
            out.unit(c);
        }
        return Ok(());
    }
    if options.packing != Packing::Pair {
        return ans::encode(data, options, out);
    }
    let trailer = match options.integrity {
        Integrity::None => 0,
        Integrity::Fast => 4,
        Integrity::Secure => 32,
    };
    let length = data.len().checked_add(trailer).ok_or("Payload too large")?;
    if length as u64 >= RADIX * RADIX {
        return Err("Payload too large".into());
    }
    // Hash original bytes and append the trailer virtually. Both mask search
    // and packing carry queue state across slices; no message-sized temporary
    // or copied 32 KiB sample is required in any verification mode.
    let mut digest = [0; 32];
    match options.integrity {
        Integrity::Fast => digest[..4].copy_from_slice(&xxhash32(data).to_le_bytes()),
        Integrity::Secure => digest = blake3_for_encoding(data),
        Integrity::None => {}
    }
    let stored = Input::new(data, &digest[..trailer]);
    // Reuse the exact pair count already obtained by automatic mask search.
    // Explicit masks reserve a conservative 31-bit bound instead of adding an
    // entire counting pass. Both strategies avoid output-buffer growth/copies.
    let (mask, pairs) = if let Some(mask) = options.mask {
        (mask, (length as u64 * 8).div_ceil(31) as usize)
    } else {
        let choice = choose_mask_in(&stored, options.effort);
        (choice.mask, choice.pairs)
    };
    let mode = u16::from(mask) | (options.integrity.kind() << 8);
    let n = length as u64;
    let a = alphabet();
    debug_assert_eq!(a.len() as u64, RADIX);
    out.reset(pairs * 2 + 4);
    out.unit(options.packing.tag());
    if n < 32 * RADIX {
        out.pair(
            a[mode as usize + 1024 * (n / RADIX) as usize],
            a[(n % RADIX) as usize],
        );
    } else {
        out.unit(a[32768 + mode as usize]);
        out.pair(a[(n % RADIX) as usize], a[(n / RADIX) as usize]);
    }
    let digits = |raw: u32| {
        let narrow = (raw & 0x7fffffff) > THRESHOLD as u32;
        let value = if narrow { raw & 0x7fffffff } else { raw };
        (
            a[(value % RADIX as u32) as usize],
            a[(value / RADIX as u32) as usize],
            32 - u32::from(narrow),
        )
    };
    let xor_word = u32::from(mask) * 0x01010101;
    let xor_block = u64::from(xor_word) * 0x100000001;
    let (mut queue, mut bits) = (0u64, 0u32);
    for data in stored.parts {
        let (run, word) = repeated_prefix(data);
        let groups = skipped_groups(run);
        let (prefix, suffix) = if groups == 0 {
            (data, &[][..])
        } else {
            (&data[..128], &data[128 + groups * 124..])
        };
        for (bytes, repeats) in [(prefix, groups), (suffix, 0)] {
            let mut blocks = bytes.chunks_exact(8);
            for block in &mut blocks {
                // Each eight-byte block supplies two complete pairs. Pending
                // bits can supply a third pair after two narrow transitions.
                let block = u64::from_le_bytes(block.try_into().unwrap()) ^ xor_block;
                let first = queue as u32 | ((block as u32) << bits);
                let (low, high, width) = digits(first);
                // The first pair consumed the pending bits and then this many
                // bits of the new block. The second pair starts entirely in it.
                let consumed = width - bits;
                let second = block >> consumed;
                let (next_low, next_high, next_width) = digits(second as u32);
                out.two_pairs([low, high, next_low, next_high]);
                bits = 64 - consumed - next_width;
                queue = second >> next_width;
                if bits >= 32 {
                    let (a, b, width) = digits(queue as u32);
                    out.pair(a, b);
                    queue >>= width;
                    bits -= width;
                }
            }
            for &byte in blocks.remainder() {
                queue |= u64::from(byte ^ mask) << bits;
                bits += 8;
                if bits >= 32 {
                    let (a, b, width) = digits(queue as u32);
                    out.pair(a, b);
                    queue >>= width;
                    bits -= width;
                }
            }
            if repeats != 0 {
                // The retained prefix establishes the final phase. Every
                // skipped word now yields the same wide pair, except for
                // all-ones, which yields 32 equal narrow pairs per group.
                let masked = word ^ xor_word;
                let (value, pairs) = if masked == u32::MAX {
                    (0x7fff_ffff, 32)
                } else {
                    (masked.rotate_left(bits), 31)
                };
                out.repeat_pair(
                    a[(value % RADIX as u32) as usize],
                    a[(value / RADIX as u32) as usize],
                    repeats * pairs,
                );
            }
        }
    }
    if bits != 0 {
        let value = queue as u32;
        out.pair(
            a[(value % RADIX as u32) as usize],
            a[(value / RADIX as u32) as usize],
        );
    }
    Ok(())
}

/// Logical UTF-16 code units, including the current codec indicator, without
/// a document BOM. The stored length always includes the optional digest.
pub fn encode_units(data: &[u8], options: &EncodeOptions) -> Result<Vec<u16>, String> {
    let mut out = Vec::new();
    encode_units_into(data, options, &mut out)?;
    Ok(out)
}
/// UTF-8 Rust string for callers doing their own document/text serialization.
pub fn encode_text(data: &[u8], options: &EncodeOptions) -> Result<String, String> {
    let mut out = String::new();
    encode_text_into(data, options, &mut out)?;
    Ok(out)
}
/// Direct UTF-16LE bytes, without an intermediate u16 buffer or document BOM.
pub fn dense16(data: &[u8], options: &EncodeOptions) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    dense16_into(data, options, &mut out)?;
    Ok(out)
}
/// Payload source bytes in the codec's native storage: UTF-16LE for pair/ANS,
/// Windows-1252 for Windows and UTF-8 for the UTF-8 codecs. No document BOM is added.
pub fn encode_bytes(data: &[u8], options: &EncodeOptions) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    encode_bytes_into(data, options, &mut out)?;
    Ok(out)
}
pub fn encode_bytes_into(
    data: &[u8],
    options: &EncodeOptions,
    out: &mut Vec<u8>,
) -> Result<(), String> {
    if options.packing.is_utf8() {
        let size = utf8_stored_len(data.len(), options.integrity)?;
        // The empty vector is valid UTF-8 even when the previous packet was binary.
        out.clear();
        let mut text = String::from_utf8(std::mem::take(out)).unwrap();
        write_utf8_text(data, options, size, &mut text);
        *out = text.into_bytes();
        Ok(())
    } else if options.packing == Packing::Windows {
        encode(data, options, &mut Windows(out))
    } else {
        dense16_into(data, options, out)
    }
}
struct Windows<'a>(&'a mut Vec<u8>);
impl Output for Windows<'_> {
    fn reset(&mut self, n: usize) {
        self.0.clear();
        self.0.reserve(n)
    }
    fn unit(&mut self, c: u16) {
        self.0
            .push(crate::packing::windows_source_byte(c).expect("Windows alphabet unit"))
    }
}

/// Replace UTF-16 output while retaining its allocation. Validation errors
/// leave the previous contents intact. The pair backend needs no further heap
/// allocation after warming the alphabet when output capacity is sufficient;
/// ANS backends also allocate their reverse-order digit stack.
pub fn encode_units_into(
    data: &[u8],
    options: &EncodeOptions,
    out: &mut Vec<u16>,
) -> Result<(), String> {
    encode(data, options, &mut Units(out))
}
/// Replace UTF-16LE output, reusing capacity and preserving it on validation errors.
pub fn dense16_into(data: &[u8], options: &EncodeOptions, out: &mut Vec<u8>) -> Result<(), String> {
    encode(data, options, &mut LittleEndian(out))
}
/// Replace UTF-8 output, reusing capacity and preserving it on validation errors.
pub fn encode_text_into(
    data: &[u8],
    options: &EncodeOptions,
    out: &mut String,
) -> Result<(), String> {
    if options.packing.is_utf8() {
        let size = utf8_stored_len(data.len(), options.integrity)?;
        write_utf8_text(data, options, size, out);
        Ok(())
    } else {
        encode(data, options, &mut Text(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn segmented_queues_match_concatenated_bytes() {
        let mut seed = 917u32;
        for len in (0usize..40).chain([63, 65, 127, 4095, 32769]) {
            let data: Vec<_> = (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                })
                .collect();
            for a in [0, 1.min(len), len / 3, len / 2, len] {
                for b in [a, (a + 3).min(len), len.saturating_sub(1).max(a), len] {
                    let input = Input {
                        parts: [&data[..a], &data[a..b], &data[b..]],
                        len,
                    };
                    for masks in [[0, 1, 2, 3], [85, 170, 15, 240], [252, 253, 254, 255]] {
                        assert_eq!(
                            score_four(&input, masks),
                            masks.map(|m| count_pairs(&data, m)),
                            "{len}, {a}, {b}"
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn repeated_scores_preserve_carry_across_slice_boundaries() {
        let prefix: Vec<_> = (0u8..91).map(|i| i.wrapping_mul(73)).collect();
        for word in [0xffff_ffffu32, 0xfefe_fefe, 0x7fff_ffff, 0xabcdef12] {
            let repeated = word.to_le_bytes().repeat(160);
            for begin in [0, 1, 2, 3, 6, 15, 31, 64, 91] {
                for end in [251, 252, 253, 375, 376, 377, 635, 636, 637] {
                    let parts = [&prefix[..begin], &repeated[..end], &prefix[4..19]];
                    let joined = parts.concat();
                    let input = Input {
                        parts,
                        len: joined.len(),
                    };
                    let scores = ScoringInput::new(&input);
                    assert_eq!(
                        scores.body.parts.iter().map(|p| p.len()).sum::<usize>(),
                        scores.body.len
                    );
                    let reference = Input::new(&joined, &[]);
                    for masks in [[0, 1, 128, 255], [2, 17, 85, 170]] {
                        let expected = masks.map(|m| count_pairs_in(&reference, m));
                        assert_eq!(scores.four(masks), expected);
                        assert_eq!(masks.map(|m| scores.count(m)), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn bulk_scores_restore_repeated_groups_for_every_mask() {
        let run_a = [0x53u8; 4 * (32 + 31 * 3)];
        let run_b = [0xabu8; 4 * (32 + 31 * 5)];
        let mixed = 0xafff0012u32.to_le_bytes().repeat(128);
        // Offset the second and third slice from a word boundary. Two fills
        // each have a different mask that maps them to an all-ones word.
        for tail in 0..4 {
            let a = [&run_a[..], &mixed[..tail]].concat();
            let b = [&run_b[..], &mixed[..3]].concat();
            let input = Input {
                parts: [&a, &b, &mixed],
                len: a.len() + b.len() + mixed.len(),
            };
            let scores = ScoringInput::new(&input);
            assert!(scores.words > 0);
            assert_eq!(
                scores.all(),
                std::array::from_fn(|mask| count_pairs_in(&input, mask as u8)),
            );
        }
    }

    #[test]
    fn virtual_digest_samples_match_copied_windows() {
        for len in [32737, 32765, 32768, 32769, 65537] {
            let data: Vec<_> = (0..len).map(|i| i as u8).collect();
            for trailer in [&[0u8; 32][..0], &[0u8; 32][..4], &[0u8; 32][..32]] {
                let input = Input::new(&data, trailer);
                if input.len <= 32768 {
                    continue;
                }
                let joined = input.parts.concat();
                let expected = [&joined[..16384], &joined[joined.len() - 16384..]].concat();
                assert_eq!(input.sample().parts.concat(), expected);
            }
        }
    }
    #[test]
    fn reusable_outputs_keep_capacity() {
        let options = EncodeOptions::default();
        let large: Vec<_> = (0..4097).map(|i| i as u8).collect();
        let mut units = encode_units(&large, &options).unwrap();
        let mut bytes = dense16(&large, &options).unwrap();
        let mut text = encode_text(&large, &options).unwrap();
        let pointers = (units.as_ptr(), bytes.as_ptr(), text.as_ptr());
        for data in [b"short".as_slice(), &[], &large[..63]] {
            encode_units_into(data, &options, &mut units).unwrap();
            dense16_into(data, &options, &mut bytes).unwrap();
            encode_text_into(data, &options, &mut text).unwrap();
            assert_eq!(units, encode_units(data, &options).unwrap());
            assert_eq!(bytes, dense16(data, &options).unwrap());
            assert_eq!(text, encode_text(data, &options).unwrap());
            assert_eq!(pointers, (units.as_ptr(), bytes.as_ptr(), text.as_ptr()));
        }
    }
    #[test]
    fn utf8_outputs_reuse_binary_buffers_and_keep_exact_fits() {
        let varied: Vec<_> = (0..4097).map(|i| (i * 73 + 19) as u8).collect();
        let zeros = vec![0; 65536];
        for packing in [Packing::Utf8, Packing::Utf8Compact] {
            for integrity in [Integrity::None, Integrity::Fast, Integrity::Secure] {
                for (data, mask) in [(&varied, Some(85)), (&varied, None), (&zeros, Some(0))] {
                    let options = EncodeOptions {
                        packing,
                        integrity,
                        mask,
                        ..Default::default()
                    };
                    let expected = encode_text(data, &options).unwrap();
                    for capacity in [expected.len(), data.len() * 2] {
                        let mut bytes = vec![0xff; capacity];
                        let mut text = String::with_capacity(capacity);
                        text.push_str("old");
                        let pointers = (bytes.as_ptr(), text.as_ptr());
                        encode_bytes_into(data, &options, &mut bytes).unwrap();
                        encode_text_into(data, &options, &mut text).unwrap();
                        assert_eq!(bytes, expected.as_bytes());
                        assert_eq!(text, expected);
                        assert_eq!((bytes.capacity(), text.capacity()), (capacity, capacity));
                        assert_eq!((bytes.as_ptr(), text.as_ptr()), pointers);
                    }
                }
            }
        }
    }
    #[test]
    fn parallel_scores_match_scalar_for_every_mask_and_short_tail() {
        let mut seed = 833u32;
        for n in (0..40).chain([63, 64, 65, 257, 4097]) {
            let random: Vec<u8> = (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                })
                .collect();
            for data in [random, vec![255; n]] {
                for first in (0u8..=252).step_by(4) {
                    let masks = [first, first + 1, first + 2, first + 3];
                    assert_eq!(
                        score_four(&Input::new(&data, &[]), masks),
                        masks.map(|m| count_pairs(&data, m)),
                        "length {n}, masks {masks:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn sampled_selection_preserves_scalar_ties_and_candidate_order() {
        let mut seed = 91u32;
        for n in [32768, 32769, 65537] {
            let data: Vec<u8> = (0..n)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                })
                .collect();
            // Scalar reference from before batched scoring. Stable priority is
            // part of deterministic encoder output, including equal scores.
            let priority = [255, 85, 170, 51, 204, 15, 240];
            let mut masks: Vec<u8> = priority
                .into_iter()
                .chain((1..=255).filter(|m| !priority.contains(m)))
                .collect();
            if n > 32768 {
                let mut sample = data[..16384].to_vec();
                sample.extend_from_slice(&data[n - 16384..]);
                masks.sort_by_cached_key(|&m| count_pairs(&sample, m));
                masks.truncate(8);
            }
            let baseline = count_pairs(&data, 0);
            let mut expected = (0, baseline, 1);
            if baseline != n.div_ceil(4) {
                for mask in masks {
                    let pairs = count_pairs(&data, mask);
                    expected.2 += 1;
                    if pairs < expected.1 {
                        expected.0 = mask;
                        expected.1 = pairs;
                    }
                    if pairs == n.div_ceil(4) {
                        break;
                    }
                }
            }
            let actual = choose_mask(&data, Effort::Fast);
            assert_eq!(
                (actual.mask, actual.pairs, actual.candidates),
                expected,
                "length {n}"
            );
            assert_eq!(actual.baseline_pairs, baseline);
        }
    }
}
