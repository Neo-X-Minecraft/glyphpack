//! 0BSD, NeoX. Raw UTF-8 transport, separate from the integrity-checked codec API.
//! ASCII symbols carry 7 bits; the six Base122-forbidden prefixes select one
//! of 1,536 NFC-stable Unicode symbols carrying 15 bits in two UTF-8 bytes.
#[path = "utf8-raw/alphabet.rs"]
mod alphabet;
#[path = "utf8-raw/masks.rs"]
mod masks;
use alphabet::glyph;
use masks::score;
const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const ILLEGAL: [u8; 6] = [0, 10, 13, 34, 38, 92];

// Zero is narrow. Nonzero entries name a block of 256 wide alphabet symbols.
const WIDE_CLASS: [u8; 128] = {
    let mut out = [0; 128];
    let mut i = 0;
    while i < ILLEGAL.len() {
        out[ILLEGAL[i] as usize] = i as u8 + 1;
        i += 1;
    }
    out
};
#[inline(always)]
fn emit_symbol(window: u32, emit: &mut impl FnMut(u16)) -> u32 {
    let prefix = (window >> 8) & 127;
    let class = WIDE_CLASS[prefix as usize];
    if class == 0 {
        emit(prefix as u16);
        7
    } else {
        emit(glyph(
            ((usize::from(class) - 1) << 8) | (window as u8 as usize),
        ));
        15
    }
}

#[inline(always)]
fn emit_four<const PHASE: u32>(input: &[u8], xor: u64, emit: &mut impl FnMut(u16)) -> usize {
    // Four 7- or 15-bit symbols fit in this window even at bit offset four.
    let mut word = (u64::from_be_bytes(input[..8].try_into().unwrap()) ^ xor) << PHASE;
    let mut consumed = 0;
    for _ in 0..4 {
        let shift = emit_symbol((word >> 49) as u32, emit);
        word <<= shift;
        consumed += shift;
    }
    (consumed / 8) as usize
}
fn body(data: &[u8], mask: u8, mut emit: impl FnMut(u16)) {
    let xor = u64::from_ne_bytes([mask; 8]);
    let mut bytes = data;
    // Four symbols consume 28 + 8*k bits, leaving a half byte. The next four
    // finish on a byte boundary. Together they consume at most 15 input bytes.
    while bytes.len() >= 15 {
        let mid = emit_four::<0>(bytes, xor, &mut emit);
        let next = emit_four::<4>(&bytes[mid..], xor, &mut emit);
        bytes = &bytes[mid + next + 1..];
    }
    let mut pending = 0u32;
    let mut bits = 0u32;
    for &b in bytes {
        pending = pending << 8 | u32::from(b ^ mask);
        bits += 8;
        while bits >= 15 {
            bits -= emit_symbol(pending >> (bits - 15), &mut emit);
        }
    }
    // Pad the already-masked suffix with zero bits. Padding must never be XORed.
    pending <<= 14;
    while bits > 0 {
        bits = bits.saturating_sub(emit_symbol(pending >> (bits - 1), &mut emit));
    }
}
/// Bounded mask ranking, then complete scoring of four finalists and mask zero.
/// This cannot produce a larger body than the unmasked encoding.
pub fn select_mask(data: &[u8]) -> u8 {
    best_mask(data).1
}

pub(super) fn best_mask(data: &[u8]) -> (usize, u8) {
    if data.len() <= 4096 {
        // Even a two-byte wide symbol carries only 15 bits. If mask zero
        // reaches that byte bound it wins every tie, including empty input;
        // a one-off small encode then need not initialize the ranking table.
        let identity = score(data, 0);
        if identity == (16 * data.len()).div_ceil(15) {
            return (identity, 0);
        }
        let scores = masks::scores(data);
        let (mask, length) = scores
            .into_iter()
            .enumerate()
            .min_by_key(|&(_, n)| n)
            .unwrap();
        return (usize::from(length), mask as u8);
    }
    let mut sample = [0; 4096];
    sample[..2048].copy_from_slice(&data[..2048]);
    sample[2048..].copy_from_slice(&data[data.len() - 2048..]);
    // Only four finalists ever receive a complete score. Iterating masks in
    // ascending order and moving past equal scores preserves the original ties.
    let mut finalists = [(u16::MAX, 0u8); 4];
    for (mask, length) in masks::scores(&sample).into_iter().enumerate() {
        if length < finalists[3].0 {
            let at = finalists.partition_point(|&(n, _)| n <= length);
            finalists.copy_within(at..3, at + 1);
            finalists[at] = (length, mask as u8);
        }
    }
    masks::finalists(
        data,
        [
            0,
            finalists[0].1,
            finalists[1].1,
            finalists[2].1,
            finalists[3].1,
        ],
    )
}
/// Encode bytes with an explicit XOR mask. No integrity trailer is appended:
/// this is the raw counterpart of Base122, not the secure encoder's default.
pub fn encode(data: &[u8], mask: u8) -> Result<String, String> {
    if data.len() > 0x40000000 {
        return Err("Payload too large".into());
    }
    let mut out = String::new();
    append(data, mask, "", &mut out);
    Ok(out)
}

pub(super) fn header_len(n: usize) -> usize {
    5 + (usize::BITS - n.leading_zeros()).div_ceil(5).max(1) as usize
}

// The caller validates the stored length before changing the destination.
pub(super) fn append(data: &[u8], mask: u8, prefix: &str, out: &mut String) {
    // Every output byte carries at most eight input bits. Reserve the upper
    // bound only if even the lower bound exceeds the remaining capacity.
    if out.capacity() - out.len() < prefix.len() + header_len(data.len()) + data.len() {
        out.reserve(prefix.len() + data.len() + data.len().div_ceil(7) + 32);
    }
    out.push_str(prefix);
    out.push_str("~u2");
    out.push(DIGITS[(mask & 63) as usize] as char);
    out.push(DIGITS[(mask >> 6) as usize] as char);
    let mut n = data.len();
    loop {
        out.push(DIGITS[(n & 31) | if n >= 32 { 32 } else { 0 }] as char);
        n >>= 5;
        if n == 0 {
            break;
        }
    }
    let suffix = append_repeated_prefix(data, mask, out);
    write_body(suffix, mask, out);
}

fn write_body(data: &[u8], mask: u8, out: &mut String) {
    body(data, mask, |c| {
        out.push(char::from_u32(u32::from(c)).unwrap())
    });
}

fn append_repeated_prefix<'a>(data: &'a [u8], mask: u8, out: &mut String) -> &'a [u8] {
    let Some((prefix, width, groups)) = masks::repeated_cycle(data, mask) else {
        return data;
    };
    write_body(&data[..prefix], mask, out);
    let start = out.len();
    write_body(&data[prefix..prefix + width], mask, out);
    let encoded_width = out.len() - start;
    let mut copies = 1;
    while copies < groups {
        let count = copies.min(groups - copies);
        // SAFETY: the range contains complete copies of a valid UTF-8 group.
        unsafe {
            out.as_mut_vec()
                .extend_from_within(start..start + count * encoded_width)
        };
        copies += count;
    }
    &data[prefix + groups * width..]
}
/// Escape content for a double-quoted JavaScript literal in an HTML script.
/// Encoded packets already exclude quotes, backslashes, CR/LF and NUL; only
/// rare script-tokenizer transitions need escaping in their usual case.
/// The returned content has no surrounding quotes. Decoding JS escapes
/// recovers the original text, including for arbitrary non-packet strings.
pub fn script_literal(packet: &str) -> String {
    let bytes = packet.as_bytes();
    let mut out = String::with_capacity(packet.len());
    let mut from = 0;
    for (i, c) in packet.char_indices() {
        let escaped = match c {
            '"' => Some("\\\""),
            '\\' => Some("\\\\"),
            '\n' => Some("\\n"),
            '\r' => Some("\\r"),
            '\0' => Some("\\x00"),
            '\u{2028}' => Some("\\u2028"),
            '\u{2029}' => Some("\\u2029"),
            '<' if crate::utf8_compact::script_transition(&bytes[i + 1..]) => Some("\\x3c"),
            _ => None,
        };
        if let Some(escaped) = escaped {
            out.push_str(&packet[from..i]);
            out.push_str(escaped);
            from = i + c.len_utf8();
        }
    }
    out.push_str(&packet[from..]);
    out
}

/// Build the dependency-free browser decoder. Tools only; the encoder itself
/// does not need Node or esbuild. The classic form also works under file://.
#[cfg(feature = "tools")]
pub fn build_decoder(
    root: &std::path::Path,
    classic: bool,
    minify: bool,
) -> Result<String, String> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut command = Command::new(root.join("node_modules/.bin/esbuild"));
    command.current_dir(root).args([
        "--bundle",
        "--loader=js",
        "--target=chrome109",
        "--legal-comments=none",
        "--define:UTF8_FORMAT_RUNTIME=false",
        "--define:UTF8_VERIFY_FORMAT=true",
    ]);
    command.arg(if classic {
        "--format=iife"
    } else {
        "--format=esm"
    });
    if minify {
        command.arg("--minify");
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let source = if classic {
        "import{decode,warmup}from'./src/utf8-raw/decoder.mjs';globalThis.GlyphUTF8={decode,warmup};"
    } else {
        "export{decode,warmup}from'./src/utf8-raw/decoder.mjs';"
    };
    child
        .stdin
        .take()
        .unwrap()
        .write_all(source.as_bytes())
        .map_err(|e| e.to_string())?;
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grouped_writer_matches_bitwise_reference_across_byte_phases() {
        let alphabet: Vec<_> = alphabet::PORTABLE_RANGES
            .into_iter()
            .flat_map(|(first, end)| first..end)
            .collect();
        for (ordinal, &codepoint) in alphabet.iter().enumerate() {
            assert_eq!(glyph(ordinal), codepoint);
        }

        let mut seed = 13u32;
        for len in 0..=64 {
            let random: Vec<u8> = (0..len)
                .map(|_| {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                })
                .collect();
            for data in [&random, &vec![0; len], &vec![255; len]] {
                for mask in [0, 10, 38, 123, 255] {
                    let mut bit = 0;
                    let mut expected = Vec::new();
                    while bit < data.len() * 8 {
                        let mut read = |count| {
                            let mut value = 0usize;
                            for _ in 0..count {
                                let byte = data.get(bit / 8).map_or(0, |b| b ^ mask);
                                value = value * 2 + usize::from((byte >> (7 - bit % 8)) & 1);
                                bit += 1;
                            }
                            value
                        };
                        let prefix = read(7) as u8;
                        expected.push(match ILLEGAL.iter().position(|&byte| byte == prefix) {
                            Some(class) => alphabet[256 * class + read(8)],
                            None => u16::from(prefix),
                        });
                    }
                    let mut output = Vec::new();
                    body(data, mask, |code| output.push(code));
                    assert_eq!(output, expected, "length {len}, mask {mask}");
                }
            }
        }
    }

    #[test]
    fn repeated_prefix_writer_preserves_phase_and_suffix() {
        for period in [1, 2, 3, 7, 31, 37, 63, 64, 65] {
            for len in [1023, 1024, 1039, 4097, 10003] {
                let mut data: Vec<_> = (0..len).map(|i| ((i % period) * 73) as u8).collect();
                data.extend((0..47).map(|i| (i * 159) as u8));
                for mask in [0, 10, 85, 255] {
                    let encoded = encode(&data, mask).unwrap();
                    let mut expected = String::new();
                    body(&data, mask, |c| {
                        expected.push(char::from_u32(u32::from(c)).unwrap())
                    });
                    assert_eq!(
                        &encoded[header_len(data.len())..],
                        expected,
                        "period {period}, length {len}, mask {mask}"
                    );
                }
            }
        }
    }

    #[test]
    fn simultaneous_mask_scores_match_every_written_packet() {
        let mut rng = 42u32;
        for n in (0..=32).chain([63, 127, 255, 1023, 2048, 4095, 4096]) {
            let random = (0..n)
                .map(|_| {
                    rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                    (rng >> 24) as u8
                })
                .collect::<Vec<_>>();
            for bytes in [random, vec![0xff; n], (0..n).map(|i| i as u8).collect()] {
                let scores = masks::scores(&bytes);
                for (mask, n) in scores.into_iter().enumerate() {
                    assert_eq!(
                        header_len(bytes.len()) + usize::from(n),
                        encode(&bytes, mask as u8).unwrap().len(),
                        "size {}, mask {mask}",
                        bytes.len()
                    );
                }
            }
        }
    }

    #[test]
    fn sampled_finalists_follow_the_released_mask_and_tie_order() {
        for n in [4095, 4096, 4097, 65537] {
            let data: Vec<u8> = (0..n).map(|i| (i * 43 + i / 7) as u8).collect();
            let sample = if n > 4096 {
                [&data[..2048], &data[n - 2048..]].concat()
            } else {
                data.clone()
            };
            let mut ranked: Vec<_> = (0..=255).map(|mask| (score(&sample, mask), mask)).collect();
            ranked.sort_unstable();
            let expected = ranked[..4]
                .iter()
                .map(|&(_, m)| m)
                .chain([0])
                .map(|m| (score(&data, m), m))
                .min()
                .unwrap();
            assert_eq!(best_mask(&data), expected);
        }
    }
    #[test]
    fn finalist_groups_skip_whole_fills_and_preserve_the_suffix() {
        for n in [14, 15, 16, 31, 65, 511, 8191] {
            for fill in [0, 3, 13, 38, 127, 128, 255] {
                let mut data = vec![fill; n];
                data.extend((0..257).map(|i| (i * 73) as u8));
                let masks = [0, fill, 123, 192, 255];
                let expected = masks
                    .map(|m| (score(&data, m), m))
                    .into_iter()
                    .min()
                    .unwrap();
                assert_eq!(masks::finalists(&data, masks), expected);
            }
        }
    }
    #[test]
    fn repeated_motifs_match_scalar_finalists_with_uneven_suffixes() {
        let masks = [0, 85, 17, 255, 0];
        for period in [2, 3, 7, 31, 38, 63, 64, 65] {
            for prefix in [1023, 1024, 1039, 4095, 4799] {
                let mut data: Vec<_> = (0..prefix).map(|i| ((i % period) * 73) as u8).collect();
                data.extend((0..173).map(|i| (i * 29) as u8));
                let expected = masks
                    .map(|m| (score(&data, m), m))
                    .into_iter()
                    .min()
                    .unwrap();
                assert_eq!(masks::finalists(&data, masks), expected);
            }
        }
    }

    #[test]
    fn framing_and_masks() {
        assert_eq!(encode(&[], 0).unwrap(), "~u2AAA");
        assert_eq!(&encode(&[], 255).unwrap()[..6], "~u2_DA");
        for n in [0, 1, 7, 8, 31, 32, 1023, 4097] {
            let data: Vec<u8> = (0..n).map(|i| (i * 73) as u8).collect();
            let mask = select_mask(&data);
            assert!(encode(&data, mask).unwrap().len() <= encode(&data, 0).unwrap().len());
        }
    }
    #[test]
    fn script_tokenizer_and_javascript_escaping() {
        let escaped = script_literal("</ScRiPt><!--<script\"\\\n\r\0\u{2028}\u{2029}✓");
        assert_eq!(
            escaped,
            "\\x3c/ScRiPt>\\x3c!--\\x3cscript\\\"\\\\\\n\\r\\x00\\u2028\\u2029✓"
        );
        assert_eq!(script_literal("<svg>αβ"), "<svg>αβ");
    }
}
