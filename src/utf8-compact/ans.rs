//! 0BSD, NeoX. UTF-8 by a finite-state rANS channel, without large integers.
//! Q=2^23 probabilities approximate the capacity-achieving 1/2/3-byte alphabet.
//! L=2^30 keeps normalization loss below the measured source-size difference.
const DIGITS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const Q: u64 = 1 << 23;
const L: u64 = 1 << 30;
/// Write a packet using HTML-preserved Unicode scalars. The scalar gaps and
/// reversible script guards preserve exact text in an inert HTML data block.
pub fn encode(data: &[u8], mask: Option<u8>) -> Result<String, String> {
    if data.len() > 0x40000000 {
        return Err("Payload too large".into());
    }
    let mut out = String::new();
    append(data, mask.unwrap_or(0), "", &mut out);
    Ok(out)
}

pub(crate) fn append(data: &[u8], mask: u8, prefix: &str, out: &mut String) {
    out.reserve(prefix.len() + data.len() + data.len() / 8 + 24);
    out.push_str(prefix);
    out.push_str("~c2");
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
    // Seven fixed-width ASCII digits precede the body. Reserve their slots
    // now so we can emit the body directly into the final packet.
    let state_pos = out.len();
    out.push_str("AAAAAAA");
    let mut x = L;
    let mut at = 0;
    while at < data.len() {
        let slot = x & (Q - 1);
        let (d, f, c, w) = if slot < 6470310 {
            (slot / 58821, 58821, 0, 1)
        } else if slot < 7411430 {
            ((slot - 6470310) / 58820, 58820, 6470310, 1)
        } else if slot < 8204390 {
            ((slot - 7411430) / 413, 413, 7411430, 2)
        } else {
            ((slot - 8204390) / 3, 3, 8204390, 3)
        };
        let digit = d as u32 + if c == 6470310 { 110 } else { 0 };
        out.push(super::point(digit, w));
        x = f * (x >> 23) + slot - c - d * f;
        while x < L && at < data.len() {
            x = (x << 8) | u64::from(data[at] ^ mask);
            at += 1;
        }
    }
    let mut state = [0; 7];
    for digit in &mut state {
        *digit = DIGITS[(x & 63) as usize];
        x >>= 6;
    }
    out.replace_range(
        state_pos..state_pos + 7,
        std::str::from_utf8(&state).unwrap(),
    );
    super::protect_in_place(out);
}
