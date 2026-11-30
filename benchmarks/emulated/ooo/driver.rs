use glyphpack::encoder::{encode_bytes, Effort, EncodeOptions, Integrity, Packing};
use std::hint::black_box;

extern "C" {
    fn gp_begin();
    fn gp_end();
    fn emit_packet(ptr: *const u8, len: usize);
}

#[inline(never)]
fn packet(codec: u8, mask: u8, effort: u8, data: &[u8]) -> Vec<u8> {
    if codec == 5 {
        return glyphpack::hash::blake3(data).to_vec();
    }
    let packing = match codec {
        0 => Packing::Pair,
        1 => Packing::Ans,
        2 => Packing::Windows,
        3 => Packing::Utf8,
        4 => Packing::Utf8Compact,
        _ => unreachable!(),
    };
    let mask = if mask == 0 { None } else { Some(0) };
    let effort = if effort == 0 { Effort::Fast } else { Effort::Full };
    let options = EncodeOptions{ packing, integrity: Integrity::Secure, mask, effort };
    encode_bytes(data, &options).unwrap()
}

#[no_mangle]
pub extern "C" fn run_packet(codec: u8, mask: u8, effort: u8, pattern: u8, size: usize) {
    let mut seed = 42_u32;
    let line = b"{\"event\":\"sensor\",\"ok\":true,\"id\":127}\n";
    let data = (0..size).map(|i| match pattern {
        0 => {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as u8
        },
        1 => line[i % line.len()],
        2 => 0,
        _ => i as u8,
    }).collect::<Vec<u8>>();
    drop(black_box(packet(codec, mask, effort, black_box(&data))));
    unsafe { gp_begin(); }
    let result = black_box(packet(codec, mask, effort, black_box(&data)));
    unsafe { gp_end(); emit_packet(result.as_ptr(), result.len()); }
}
