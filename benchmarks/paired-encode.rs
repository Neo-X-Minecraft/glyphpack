//! 0BSD, NeoX. Link two revisions into one process, compare packet bytes,
//! then alternate timed batches. See benchmarks/results/patch-encode/README.md.
use std::{hint::black_box, time::Instant};
type Encode = fn(&[u8], &str, Option<u8>) -> Vec<u8>;
macro_rules! encoder {
    ($name:ident,$lib:ident) => {
        fn $name(data: &[u8], codec: &str, mask: Option<u8>) -> Vec<u8> {
            use $lib::encoder::{encode_bytes, Effort, EncodeOptions, Integrity, Packing};
            encode_bytes(
                data,
                &EncodeOptions {
                    packing: Packing::parse(codec).unwrap(),
                    integrity: Integrity::Secure,
                    mask,
                    effort: Effort::Fast,
                },
            )
            .unwrap()
        }
    };
}
encoder!(before, gp_previous);
encoder!(after, gp_candidate);
fn input(n: usize, pattern: &str) -> Vec<u8> {
    let mut seed = 42u32;
    let line = b"{\"event\":\"sensor\",\"ok\":true,\"id\":127}\n";
    (0..n)
        .map(|i| match pattern {
            "random" => {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            }
            "text" => line[i % line.len()],
            "zero" => 0,
            "sequential" => i as u8,
            _ => unreachable!(),
        })
        .collect()
}
fn batch(f: Encode, data: &[u8], codec: &str, mask: Option<u8>, reps: u32) -> f64 {
    let t = Instant::now();
    for _ in 0..reps {
        black_box(f(black_box(data), codec, mask));
    }
    t.elapsed().as_secs_f64() * 1e6 / f64::from(reps)
}
fn main() {
    let codecs = ["pair", "ans", "windows", "utf8", "utf8-compact"];
    println!("codec,pattern,bytes,mask,encoded_bytes,repetitions,round,before_us,after_us");
    let mut inputs = Vec::new();
    for n in [64, 4096, 65536, 1048576] {
        for pattern in ["random", "text", "zero", "sequential"] {
            inputs.push((pattern, input(n, pattern)));
        }
    }
    for (name, path) in [
        ("workbench-source", "site/app.mjs"),
        ("compressed-license", "docs/licenses/rust-library.html.gz"),
    ] {
        inputs.push((
            name,
            std::fs::read(path).expect("Run from the project root"),
        ));
    }
    for (pattern, data) in inputs {
        let n = data.len();
        for codec in codecs {
            for mask in [Some(0), None] {
                let old = before(&data, codec, mask);
                assert!(
                    old == after(&data, codec, mask),
                    "packet differs: {codec}, {pattern}, {n}, {mask:?}"
                );
                let us =
                    batch(before, &data, codec, mask, 1).max(batch(after, &data, codec, mask, 1));
                let reps = (1800.0 / us).clamp(1.0, 2000.0) as u32;
                for round in 0..7 {
                    let (a, b) = if round % 2 == 0 {
                        (before as Encode, after as Encode)
                    } else {
                        (after as Encode, before as Encode)
                    };
                    let x = batch(a, &data, codec, mask, reps);
                    let y = batch(b, &data, codec, mask, reps);
                    let (old_us, new_us) = if round % 2 == 0 { (x, y) } else { (y, x) };
                    println!(
                        "{codec},{pattern},{n},{},{},{reps},{round},{old_us:.4},{new_us:.4}",
                        if mask.is_some() { "0" } else { "auto" },
                        old.len()
                    );
                }
            }
        }
    }
}
