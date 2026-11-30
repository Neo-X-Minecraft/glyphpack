//! HTML insertion and document encodings. Ordinary codecs use raw script text;
//! fast UTF-8 uses reversible RCDATA escaping, compact UTF-8 carries its guards.
use std::collections::BTreeMap;

fn escape_attribute(value: &str, out: &mut String) {
    for c in value.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(c),
        }
    }
}
fn valid_attribute(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_' || c == ':')
        && chars.all(|c| c.is_ascii_alphanumeric() || "_:.-".contains(c))
}

// A compact packet may contain many ordinary '<' bytes. Check eight bytes
// per load and inspect only matching positions, without allocating a lowercase
// copy of the packet. Prefixes can cross the end of a word.
fn contains_script_transition(text: &str) -> bool {
    const ONES: u64 = 0x0101010101010101;
    let bytes = text.as_bytes();
    let mut blocks = bytes.chunks_exact(8);
    let mut at = 0;
    for block in &mut blocks {
        let word = u64::from_le_bytes(block.try_into().unwrap()) ^ (u64::from(b'<') * ONES);
        let mut hits = word.wrapping_sub(ONES) & !word & (ONES << 7);
        while hits != 0 {
            let i = at + hits.trailing_zeros() as usize / 8;
            // Borrow propagation may mark the byte following a real match.
            if bytes[i] == b'<' && crate::utf8_compact::script_transition(&bytes[i + 1..]) {
                return true;
            }
            hits &= hits - 1;
        }
        at += 8;
    }
    blocks
        .remainder()
        .iter()
        .enumerate()
        .any(|(i, &c)| c == b'<' && crate::utf8_compact::script_transition(&bytes[at + i + 1..]))
}

/// Create an inert script data block. Extra attributes may override id/type;
/// names are validated and values escaped, while payload characters stay exact.
pub fn payload_element(
    id: &str,
    text: &str,
    attributes: &BTreeMap<String, String>,
) -> Result<String, String> {
    let utf8 = text.starts_with(char::from_u32(u32::from(crate::packing::UTF8_TAG)).unwrap());
    let compact =
        text.starts_with(char::from_u32(u32::from(crate::packing::UTF8_COMPACT_TAG)).unwrap());
    if compact && contains_script_transition(text) {
        return Err("Compact payload has an unprotected HTML transition".into());
    }
    if !utf8 && !compact && text.contains('<') {
        return Err("Encoded script payload must exclude '<'".into());
    }
    let mut attrs = BTreeMap::from([
        ("id".into(), id.into()),
        ("type".into(), "application/octet-stream".into()),
    ]);
    attrs.extend(attributes.clone());
    // UTF-8 permits '<'. RCDATA decodes entities back into exact textContent;
    // only '&' and a possible closing textarea prefix need escaping. Escaping
    // every '<' would unnecessarily increase encoded file size by about 2%.
    let mut html = String::with_capacity(text.len() + 64);
    if utf8 {
        attrs.insert("hidden".into(), "".into());
        html.push_str("<textarea");
    } else {
        html.push_str("<script");
    }
    for (name, value) in attrs {
        if !valid_attribute(&name) {
            return Err("Invalid HTML attribute name".into());
        }
        html.push(' ');
        html.push_str(&name);
        html.push_str("=\"");
        escape_attribute(&value, &mut html);
        html.push('"');
    }
    html.push('>');
    if utf8 {
        let mut from = 0;
        for (i, &b) in text.as_bytes().iter().enumerate() {
            let replacement = match b {
                b'&' => "&amp;",
                b'<' if text.as_bytes()[i..]
                    .get(..10)
                    .is_some_and(|s| s.eq_ignore_ascii_case(b"</textarea")) =>
                {
                    "&lt;"
                }
                _ => continue,
            };
            html.push_str(&text[from..i]);
            html.push_str(replacement);
            from = i + 1;
        }
        html.push_str(&text[from..]);
        html.push_str("</textarea>");
    } else {
        html.push_str(text);
        html.push_str("</script>");
    }
    Ok(html)
}

/// Replace literal markers in a single pass over the original template.
/// Insertions cannot recursively trigger replacements; longest marker wins when
/// markers share a prefix. Marker names and replacement contents are arbitrary.
pub fn inject_html(
    template: &str,
    replacements: &BTreeMap<String, String>,
) -> Result<String, String> {
    if replacements.keys().any(|key| key.is_empty()) {
        return Err("Replacement markers must be nonempty".into());
    }
    if replacements.len() <= 1 {
        return Ok(match replacements.first_key_value() {
            Some((marker, value)) => template.replace(marker, value),
            None => template.to_owned(),
        });
    }
    let mut markers: Vec<_> = replacements.iter().collect();
    markers.sort_by_key(|(key, _)| std::cmp::Reverse(key.len()));
    // UTF-8 continuation bytes can never begin a marker. Scan byte offsets and
    // slice only at a known leading byte or the end of a complete match.
    let mut starts = [false; 256];
    for (key, _) in &markers {
        starts[key.as_bytes()[0] as usize] = true;
    }
    let bytes = template.as_bytes();
    let mut out = String::with_capacity(template.len());
    let mut from = 0;
    let mut at = 0;
    while at < bytes.len() {
        if starts[bytes[at] as usize] {
            if let Some((key, value)) = markers
                .iter()
                .find(|(key, _)| template[at..].starts_with(key.as_str()))
            {
                out.push_str(&template[from..at]);
                out.push_str(value);
                at += key.len();
                from = at;
                continue;
            }
        }
        at += 1;
    }
    out.push_str(&template[from..]);
    Ok(out)
}

/// Serialize a whole HTML document as UTF-16LE with its browser-recognized BOM.
/// Encoding payloads alone deliberately does not insert this document-level BOM.
pub fn utf16_document(html: &str) -> Vec<u8> {
    [0xfeff]
        .into_iter()
        .chain(html.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect()
}
/// UTF-8 BOM takes precedence over incorrectly declared HTTP charsets.
pub fn utf8_document(html: &str) -> Vec<u8> {
    [b"\xef\xbb\xbf".as_slice(), html.as_bytes()].concat()
}
/// Single-byte HTML source for Windows packing. Characters outside the charset
/// must be written as HTML entities or JS/CSS escapes by the template author.
/// NUL represents the logical U+FFFD digit after HTML script tokenization.
pub fn windows1252_document(html: &str) -> Result<Vec<u8>, String> {
    html.encode_utf16().map(|c|crate::packing::windows_source_byte(c).ok_or_else(||format!("Document character U+{c:04X} is not representable in Windows-1252; use entities or Unicode escapes"))).collect()
}
/// Decode a Windows payload source into the logical string consumed by binary.
pub fn windows1252_payload_text(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&b| char::from_u32(u32::from(crate::packing::windows_code_point(b))).unwrap())
        .collect()
}
