//! 0BSD, NeoX. Current compact UTF-8 ANS transport and reversible HTML guards.
#[path = "utf8-compact/ans.rs"]
mod ans;
pub(super) use ans::append;
pub use ans::encode;
fn point(d: u32, w: usize) -> char {
    let cp = match w {
        1 => d + 1 + u32::from(d >= 12),
        2 => d + 128,
        3 => {
            let mut cp = d + 2048;
            if cp >= 0xd800 {
                cp += 2048;
            }
            if cp >= 0xfdd0 {
                cp += 32;
            }
            cp
        }
        _ => unreachable!(),
    };
    char::from_u32(cp).unwrap()
}
/// Guard HTML script transitions and escape the naturally occurring guard
/// prefix too, making removal of one guard level bijective.
pub fn protect(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    append_guarded(text, guard_positions(text), &mut out);
    out
}

// Input starts immediately after '<'. Both encoders and the HTML injector
// use the same ASCII case-insensitive tokenizer prefixes.
pub(crate) fn script_transition(rest: &[u8]) -> bool {
    match rest.first() {
        Some(b'!') => rest.starts_with(b"!--"),
        Some(b's' | b'S') => rest
            .get(..6)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"script")),
        Some(b'/') => rest
            .get(1..7)
            .is_some_and(|s| s.eq_ignore_ascii_case(b"script")),
        _ => false,
    }
}

fn guard_positions(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.match_indices('<').filter_map(|(i, _)| {
        let rest = &text.as_bytes()[i + 1..];
        (script_transition(rest) || rest.starts_with(&[1, 1, 1])).then_some(i + 1)
    })
}

fn append_guarded(text: &str, positions: impl Iterator<Item = usize>, out: &mut String) {
    let mut start = 0;
    for pos in positions {
        out.push_str(&text[start..pos]);
        out.push_str("\x01\x01\x01");
        start = pos;
    }
    out.push_str(&text[start..]);
}

pub(super) fn protect_in_place(text: &mut String) {
    let mut positions = guard_positions(text);
    let Some(first) = positions.next() else {
        return;
    };
    let mut out = String::with_capacity(text.len() + 3);
    append_guarded(text, std::iter::once(first).chain(positions), &mut out);
    if text.capacity() >= out.len() {
        text.clear();
        text.push_str(&out);
    } else {
        *text = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alphabet_and_guards() {
        for (w, count) in [(1, 126), (2, 1920), (3, 61406)] {
            for d in 0..count {
                let c = point(d, w);
                assert_eq!(c.len_utf8(), w);
                let n = c as u32;
                assert_ne!(n, 0);
                assert_ne!(n, 13);
                assert!(!(0xfdd0..=0xfdef).contains(&n));
                assert!(n & 65535 < 65534);
            }
        }
        for text in ["</ScRiPt>", "<script", "<!--", "<\x01\x01\x01"] {
            let guarded = protect(text);
            assert_ne!(guarded, text);
            assert_eq!(guarded.replace("<\x01\x01\x01", "<"), text);
        }
        let text = "λ<<ScRiPt<\x01\x01\x01\x01</sCrIpT<!--<<";
        let expected = "λ<<\x01\x01\x01ScRiPt<\x01\x01\x01\x01\x01\x01\x01<\x01\x01\x01/sCrIpT<\x01\x01\x01!--<<";
        let mut owned = text.to_owned();
        protect_in_place(&mut owned);
        assert_eq!(owned, expected);
        assert_eq!(protect(text), expected);
    }
}
