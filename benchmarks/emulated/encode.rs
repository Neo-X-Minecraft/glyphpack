//! Single-threaded ARM64 guest for Callgrind. The profiler collects exactly
//! the dynamic extent of glyph_measured. All inputs and options exist at entry.
use gp::encoder::{encode_bytes, encode_bytes_into, Effort, EncodeOptions, Integrity, Packing};
use std::{
    env,
    hint::black_box,
    io::{self, Write},
};

fn fixture(pattern: &str, size: usize) -> Vec<u8> {
    let line = b"{\"event\":\"sensor\",\"ok\":true,\"id\":127}\n";
    let mut seed = 42u32;
    match pattern {
        "source" => std::fs::read("site/app.mjs").unwrap(),
        "gzip" => std::fs::read("docs/licenses/rust-library.html.gz").unwrap(),
        _ => (0..size)
            .map(|i| match pattern {
                "random" => {
                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                    (seed >> 24) as u8
                }
                "zero" => 0,
                "ff" => 255,
                "cycling" => i as u8,
                "json" => line[i % line.len()],
                _ => panic!("unknown fixture"),
            })
            .collect(),
    }
}

#[inline(never)]
fn encode_once(data: &[u8], options: &EncodeOptions, reuse: bool, out: &mut Vec<u8>) {
    if reuse {
        encode_bytes_into(data, options, out).unwrap();
    } else {
        *out = encode_bytes(data, options).unwrap();
    }
}

// One non-inlined entry point gives both revisions the same boundaries. The
// caller writes the complete measured output after collection has stopped.
#[no_mangle]
#[inline(never)]
fn glyph_measured(data: &[u8], options: &EncodeOptions, reuse: bool, out: &mut Vec<u8>) {
    encode_once(data, options, reuse, out);
    black_box(out);
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    assert_eq!(
        args.len(),
        8,
        "packing pattern bytes effort integrity mask output warmups"
    );
    let size = args[2].parse().unwrap();
    let data = fixture(&args[1], size);
    assert_eq!(data.len(), size);
    let opts = EncodeOptions {
        packing: Packing::parse(&args[0]).unwrap(),
        effort: match args[3].as_str() {
            "sampled" => Effort::Fast,
            "exact" => Effort::Full,
            _ => panic!("unknown effort"),
        },
        integrity: Integrity::parse(&args[4]).unwrap(),
        mask: if args[5] == "auto" {
            None
        } else {
            Some(args[5].parse().unwrap())
        },
    };
    let reuse = match args[6].as_str() {
        "reuse" => true,
        "owned" => false,
        _ => panic!("unknown output policy"),
    };
    let mut out = Vec::new();
    for _ in 0..args[7].parse::<usize>().unwrap() {
        encode_once(&data, &opts, reuse, &mut out);
        black_box(&out);
        if !reuse {
            drop(std::mem::take(&mut out));
        }
    }
    glyph_measured(&data, &opts, reuse, &mut out);
    io::stdout().lock().write_all(&out).unwrap();
}
