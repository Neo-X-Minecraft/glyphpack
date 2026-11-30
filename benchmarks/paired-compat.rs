//! Compare native public outputs between two source revisions. Compile with the
//! same two crate aliases as paired-encode.rs. No stored release code is needed.
use std::collections::BTreeMap;

type Packet = (Vec<u8>, String, Vec<u16>, Vec<u8>);
macro_rules! revision {
    ($name:ident, $lib:ident) => {
        fn $name(data: &[u8], codec: &str, policy: &str, mask: Option<u8>, full: bool) -> Packet {
            use $lib::encoder::*;
            let options = EncodeOptions {
                packing: Packing::parse(codec).unwrap(),
                integrity: Integrity::parse(policy).unwrap(),
                mask,
                effort: if full { Effort::Full } else { Effort::Fast },
            };
            (
                encode_bytes(data, &options).unwrap(),
                encode_text(data, &options).unwrap(),
                encode_units(data, &options).unwrap(),
                dense16(data, &options).unwrap(),
            )
        }
    };
}
revision!(before, gp_previous);
revision!(after, gp_candidate);

fn main() {
    let mut seed = 37u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed
    };
    let mut packets = 0;
    let sizes = [
        0, 1, 2, 3, 4, 6, 7, 8, 14, 15, 16, 31, 32, 63, 64, 65, 120, 127, 128, 255, 256, 1023,
        1024, 1025, 2048, 4095, 4096, 4097, 8192, 32768, 32769, 65537,
    ];
    for size in sizes {
        for pattern in 0..4 {
            let data: Vec<u8> = (0..size)
                .map(|i| match pattern {
                    0 => (next() >> 24) as u8,
                    1 => 0,
                    2 => i as u8,
                    _ if i < size / 2 => 209,
                    _ => (next() >> 24) as u8,
                })
                .collect();
            for codec in ["pair", "ans", "windows", "utf8", "utf8-compact"] {
                for policy in ["secure", "fast", "none"] {
                    for mask in [None, Some(0), Some(123), Some(255)] {
                        let full = size <= 4097 && (size + pattern) % 2 == 0;
                        let old = before(&data, codec, policy, mask, full);
                        let new = after(&data, codec, policy, mask, full);
                        assert!(
                            old == new,
                            "Packet differs at {size}, {pattern}, {codec}, {policy}, {mask:?}"
                        );
                        packets += 1;
                    }
                }
            }
        }
    }
    // The checksum counts toward the stored length. Exercise the short and
    // extended headers on both sides of the transition for each trailer size.
    let large: Vec<u8> = (0..10 * 1024 * 1024)
        .map(|i: usize| (i.wrapping_mul(73) ^ (i >> 8)) as u8)
        .collect();
    let boundary = 32 * gp_previous::encoder::RADIX as usize;
    for (policy, trailer) in [("none", 0), ("fast", 4), ("secure", 32)] {
        for stored in [boundary - 1, boundary, boundary + 1] {
            let data = &large[..stored - trailer];
            for codec in ["pair", "ans"] {
                assert!(
                    before(data, codec, policy, Some(255), false)
                        == after(data, codec, policy, Some(255), false),
                    "Extended header differs at {stored}, {codec}, {policy}"
                );
                packets += 1;
            }
        }
    }
    for codec in ["pair", "ans", "windows", "utf8", "utf8-compact"] {
        assert!(
            before(&large, codec, "secure", Some(0), false)
                == after(&large, codec, "secure", Some(0), false),
            "Large packet differs for {codec}"
        );
        packets += 1;
    }
    let atoms = [
        "α",
        "<",
        "&",
        "λ",
        "🔬",
        "<script",
        "</ScRiPt",
        "<!--",
        "<\u{1}\u{1}\u{1}",
        "</TEXTAREA",
        "x",
        "\r",
        "\n",
        "\"",
        "💧",
    ];
    let mut html_cases = 0;
    for _ in 0..1400 {
        let body: String = (0..next() % 44)
            .map(|_| atoms[next() as usize % atoms.len()])
            .collect();
        for tag in ["\u{b}", "\u{e}", "\t"] {
            let packet = format!("{tag}{body}");
            let attrs = BTreeMap::from([("data-x".into(), body.clone())]);
            assert_eq!(
                gp_previous::injector::payload_element(&body, &packet, &attrs),
                gp_candidate::injector::payload_element(&body, &packet, &attrs)
            );
            html_cases += 1;
        }
        assert_eq!(
            gp_previous::utf8_compact::protect(&body),
            gp_candidate::utf8_compact::protect(&body)
        );
        assert_eq!(
            gp_previous::utf8_raw::script_literal(&body),
            gp_candidate::utf8_raw::script_literal(&body)
        );
        for count in 0..4 {
            let markers = (0..count)
                .map(|i| (atoms[i + 1].into(), body.clone()))
                .collect();
            assert_eq!(
                gp_previous::injector::inject_html(&body, &markers),
                gp_candidate::injector::inject_html(&body, &markers)
            );
            html_cases += 1;
        }
    }
    println!(
        "Matched {} native outputs and {html_cases} HTML cases",
        packets * 4
    );
}
