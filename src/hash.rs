//! Dependency-free, one-shot XXH32 and unkeyed BLAKE3-256 for native encoding.
//! Browser verification reuses this source, with four-chunk portable SIMD.
//! Digests detect changed bytes; an unkeyed digest does not establish authorship.

/// XXH32 with seed zero, using explicit wrapping arithmetic on every lane.
pub fn xxhash32(data: &[u8]) -> u32 {
    const P1: u32 = 0x9e3779b1;
    const P2: u32 = 0x85ebca77;
    const P3: u32 = 0xc2b2ae3d;
    const P4: u32 = 0x27d4eb2f;
    const P5: u32 = 0x165667b1;
    fn word(b: &[u8]) -> u32 {
        u32::from_le_bytes(b[..4].try_into().unwrap())
    }
    fn lane(a: u32, b: u32) -> u32 {
        a.wrapping_add(b.wrapping_mul(P2))
            .rotate_left(13)
            .wrapping_mul(P1)
    }
    let mut at = 0;
    let mut h = if data.len() >= 16 {
        let (mut a, mut b, mut c, mut d) = (P1.wrapping_add(P2), P2, 0, 0u32.wrapping_sub(P1));
        while at + 16 <= data.len() {
            a = lane(a, word(&data[at..]));
            b = lane(b, word(&data[at + 4..]));
            c = lane(c, word(&data[at + 8..]));
            d = lane(d, word(&data[at + 12..]));
            at += 16;
        }
        a.rotate_left(1)
            .wrapping_add(b.rotate_left(7))
            .wrapping_add(c.rotate_left(12))
            .wrapping_add(d.rotate_left(18))
    } else {
        P5
    };
    h = h.wrapping_add(data.len() as u32);
    while at + 4 <= data.len() {
        h = h
            .wrapping_add(word(&data[at..]).wrapping_mul(P3))
            .rotate_left(17)
            .wrapping_mul(P4);
        at += 4;
    }
    for &byte in &data[at..] {
        h = h
            .wrapping_add((byte as u32).wrapping_mul(P5))
            .rotate_left(11)
            .wrapping_mul(P1);
    }
    h ^= h >> 15;
    h = h.wrapping_mul(P2);
    h ^= h >> 13;
    h = h.wrapping_mul(P3);
    h ^ (h >> 16)
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
#[path = "hash/simd.rs"]
mod simd;

const IV: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

#[inline(always)]
fn mix(s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, x: u32, y: u32) {
    s[a] = s[a].wrapping_add(s[b]).wrapping_add(x);
    s[d] = (s[d] ^ s[a]).rotate_right(16);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_right(12);
    s[a] = s[a].wrapping_add(s[b]).wrapping_add(y);
    s[d] = (s[d] ^ s[a]).rotate_right(8);
    s[c] = s[c].wrapping_add(s[d]);
    s[b] = (s[b] ^ s[c]).rotate_right(7);
}

// CHUNK_START=1, CHUNK_END=2, PARENT=4, ROOT=8. Only eight output words
// are needed for chaining values and the fixed 32-byte root digest.
#[cfg(target_arch = "wasm32")]
fn compress_compact(
    cv: [u32; 8],
    m: [u32; 16],
    counter: u64,
    length: usize,
    flags: u32,
) -> [u32; 8] {
    // Wasm keeps one scalar round body for tails/tree nodes, rather than seven
    // expanded copies. Fixed message positions let LLVM keep words in locals;
    // the four-chunk SIMD hot path is unchanged when enabled. Native and
    // default builds retain expanded rounds. Both produce the same digest.
    let mut m = m;
    let mut s = [0; 16];
    s[..8].copy_from_slice(&cv);
    s[8..12].copy_from_slice(&IV[..4]);
    s[12] = counter as u32;
    s[13] = (counter >> 32) as u32;
    s[14] = length as u32;
    s[15] = flags;
    for round in 0..7 {
        mix(&mut s, 0, 4, 8, 12, m[0], m[1]);
        mix(&mut s, 1, 5, 9, 13, m[2], m[3]);
        mix(&mut s, 2, 6, 10, 14, m[4], m[5]);
        mix(&mut s, 3, 7, 11, 15, m[6], m[7]);
        mix(&mut s, 0, 5, 10, 15, m[8], m[9]);
        mix(&mut s, 1, 6, 11, 12, m[10], m[11]);
        mix(&mut s, 2, 7, 8, 13, m[12], m[13]);
        mix(&mut s, 3, 4, 9, 14, m[14], m[15]);
        if round != 6 {
            // The last permutation is intentionally omitted: no later round
            // observes the message. This is the standard BLAKE3 permutation.
            m = [
                m[2], m[6], m[3], m[10], m[7], m[0], m[4], m[13], m[1], m[11], m[12], m[5], m[9],
                m[14], m[15], m[8],
            ];
        }
    }
    core::array::from_fn(|i| s[i] ^ s[i + 8])
}
fn compress_fast(cv: [u32; 8], m: [u32; 16], counter: u64, length: usize, flags: u32) -> [u32; 8] {
    let mut s = [0; 16];
    s[..8].copy_from_slice(&cv);
    s[8..12].copy_from_slice(&IV[..4]);
    s[12] = counter as u32;
    s[13] = (counter >> 32) as u32;
    s[14] = length as u32;
    s[15] = flags;
    // Static schedules expose every message index to LLVM, with no runtime
    // message permutation or seven-round loop. SIMD builds also use this for tails.
    macro_rules! round {
        ($a:expr,$b:expr,$c:expr,$d:expr,$e:expr,$f:expr,$g:expr,$h:expr,$i:expr,$j:expr,$k:expr,$l:expr,$n:expr,$o:expr,$p:expr,$q:expr) => {
            mix(&mut s, 0, 4, 8, 12, m[$a], m[$b]);
            mix(&mut s, 1, 5, 9, 13, m[$c], m[$d]);
            mix(&mut s, 2, 6, 10, 14, m[$e], m[$f]);
            mix(&mut s, 3, 7, 11, 15, m[$g], m[$h]);
            mix(&mut s, 0, 5, 10, 15, m[$i], m[$j]);
            mix(&mut s, 1, 6, 11, 12, m[$k], m[$l]);
            mix(&mut s, 2, 7, 8, 13, m[$n], m[$o]);
            mix(&mut s, 3, 4, 9, 14, m[$p], m[$q]);
        };
    }
    round!(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15);
    round!(2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8);
    round!(3, 4, 10, 12, 13, 2, 7, 14, 6, 5, 9, 0, 11, 15, 8, 1);
    round!(10, 7, 12, 9, 14, 3, 13, 15, 4, 0, 11, 2, 5, 8, 1, 6);
    round!(12, 13, 9, 11, 15, 10, 14, 8, 7, 2, 5, 3, 0, 1, 6, 4);
    round!(9, 14, 11, 5, 8, 12, 15, 1, 13, 3, 0, 10, 2, 6, 4, 7);
    round!(11, 15, 5, 0, 1, 9, 8, 6, 14, 10, 2, 12, 3, 4, 7, 13);
    core::array::from_fn(|i| s[i] ^ s[i + 8])
}

// The const parameter is resolved at build time; only one scalar compressor is
// retained in each decoder. Native encoding and default decoders keep expanded
// rounds; the optional compact-hash build selects the smaller tree/tail path.
fn compress<const COMPACT: bool>(
    cv: [u32; 8],
    m: [u32; 16],
    counter: u64,
    length: usize,
    flags: u32,
) -> [u32; 8] {
    #[cfg(target_arch = "wasm32")]
    if COMPACT {
        return compress_compact(cv, m, counter, length, flags);
    }
    compress_fast(cv, m, counter, length, flags)
}

/// One-shot BLAKE3-256, covering empty input, exact block ends and full trees.
/// This deliberately exposes neither keyed hashing, KDF nor variable output.
pub fn blake3(data: &[u8]) -> [u8; 32] {
    blake3_message::<{ !cfg!(target_arch = "wasm32") }>(data)
}
#[cfg(target_arch = "wasm32")]
pub(super) fn blake3_compact(data: &[u8]) -> [u8; 32] {
    blake3_impl::<true>(data)
}
fn blake3_impl<const COMPACT: bool>(data: &[u8]) -> [u8; 32] {
    let chunks = data.len().div_ceil(1024).max(1);
    // At most 64 tree levels cover every addressable input length. Keeping
    // this fixed stack local removes the per-hash allocation and also lets the
    // Wasm backend use the same code without a general-purpose allocator.
    let mut stack = [[0u32; 8]; 64];
    let mut depth = 0usize;
    let mut cv = IV;
    let mut chunk = 0;
    'leaves: while chunk < chunks {
        #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
        if data.len() / 1024 - chunk >= 4 {
            // Multi-chunk roots are parents. Even the last four full leaves
            // can use SIMD; retain the final CV for the ROOT fold below.
            let values = simd::hash_four(&data[chunk * 1024..(chunk + 4) * 1024], chunk);
            for value in values {
                cv = value;
                if chunk == chunks - 1 {
                    break 'leaves;
                }
                let mut completed = chunk + 1;
                while completed & 1 == 0 {
                    let mut words = [0; 16];
                    depth -= 1;
                    words[..8].copy_from_slice(&stack[depth]);
                    words[8..].copy_from_slice(&cv);
                    cv = compress::<COMPACT>(IV, words, 0, 64, 4);
                    completed >>= 1;
                }
                stack[depth] = cv;
                depth += 1;
                chunk += 1;
            }
            continue;
        }
        cv = IV;
        let part = &data[(chunk * 1024).min(data.len())..((chunk + 1) * 1024).min(data.len())];
        let blocks = part.len().div_ceil(64).max(1);
        for b in 0..blocks {
            let block = &part[(b * 64).min(part.len())..((b + 1) * 64).min(part.len())];
            let mut padded = [0; 64];
            padded[..block.len()].copy_from_slice(block);
            let words = core::array::from_fn(|i| {
                u32::from_le_bytes(padded[4 * i..4 * i + 4].try_into().unwrap())
            });
            let flags = u32::from(b == 0)
                | (u32::from(b == blocks - 1) << 1)
                | if chunk == chunks - 1 && depth == 0 && b == blocks - 1 {
                    8
                } else {
                    0
                };
            cv = compress::<COMPACT>(cv, words, chunk as u64, block.len(), flags);
        }
        if chunk == chunks - 1 {
            break 'leaves;
        }
        let mut completed = chunk + 1;
        while completed & 1 == 0 {
            let mut words = [0; 16];
            depth -= 1;
            words[..8].copy_from_slice(&stack[depth]);
            words[8..].copy_from_slice(&cv);
            cv = compress::<COMPACT>(IV, words, 0, 64, 4);
            completed >>= 1;
        }
        stack[depth] = cv;
        depth += 1;
        chunk += 1;
    }
    while depth != 0 {
        depth -= 1;
        let mut words = [0; 16];
        words[..8].copy_from_slice(&stack[depth]);
        words[8..].copy_from_slice(&cv);
        cv = compress::<COMPACT>(IV, words, 0, 64, 4 | if depth == 0 { 8 } else { 0 });
    }
    let mut digest = [0; 32];
    for (word, bytes) in cv.iter().zip(digest.chunks_exact_mut(4)) {
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    digest
}

// Native callers and the Web encoder benefit from the single-block path.
// The distributed Wasm decoders use the smaller tree implementation.
pub(crate) fn blake3_for_encoding(data: &[u8]) -> [u8; 32] {
    blake3_message::<true>(data)
}

fn blake3_message<const SHORT: bool>(data: &[u8]) -> [u8; 32] {
    if SHORT && data.len() <= 64 {
        // Here the only block is also the only chunk and the root. Bypass
        // the tree stack. Exactly 64 bytes can be borrowed without padding.
        let mut padded = [0; 64];
        let block: &[u8; 64] = data.try_into().unwrap_or_else(|_| {
            padded[..data.len()].copy_from_slice(data);
            &padded
        });
        let words = core::array::from_fn(|i| {
            u32::from_le_bytes(block[4 * i..4 * i + 4].try_into().unwrap())
        });
        let root = compress_fast(IV, words, 0, data.len(), 1 | 2 | 8);
        return core::array::from_fn(|i| root[i / 4].to_le_bytes()[i % 4]);
    }
    blake3_impl::<false>(data)
}
