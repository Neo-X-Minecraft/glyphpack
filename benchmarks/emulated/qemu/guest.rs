use core::alloc::{GlobalAlloc, Layout};
use core::fmt::{self, Write};

const ARENA_START: usize = 0x4500_0000;
const ARENA_END: usize = 0x4700_0000;
static mut NEXT: usize = ARENA_START;

struct Arena;
#[global_allocator]
static ALLOCATOR: Arena = Arena;
unsafe impl GlobalAlloc for Arena {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = (NEXT + layout.align() - 1) & !(layout.align() - 1);
        let end = ptr.checked_add(layout.size()).unwrap();
        if end > ARENA_END {
            guest_exit(2)
        }
        NEXT = end;
        ptr as *mut u8
    }

    unsafe fn dealloc(&self, _: *mut u8, _: Layout) {}
}

struct Serial;
impl Write for Serial {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            unsafe { core::ptr::write_volatile(0x0900_0000 as *mut u32, b as u32) };
        }
        Ok(())
    }
}
extern "C" {
    fn guest_exit(code: usize) -> !;
    fn measure_call(call: unsafe extern "C" fn(*mut ()), context: *mut ()) -> u64;
    fn empty(ctx: *mut ());
    fn nops(ctx: *mut ());
}
#[no_mangle]
pub extern "C" fn report_fault(esr: usize, pc: usize, far: usize) -> ! {
    let _ = writeln!(Serial, "FAULT ESR={esr:#x} PC={pc:#x} FAR={far:#x}");
    unsafe { guest_exit(3) }
}

struct Context<'a, O> {
    data: &'a [u8],
    options: O,
    packet: Option<Vec<u8>>,
}
macro_rules! revision {
    ($name:ident, $lib:ident) => {
        mod $name {
            use super::*;
            use $lib::encoder::{encode_bytes, Effort, EncodeOptions, Integrity, Packing};
            pub fn context<'a>(
                data: &'a [u8],
                codec: &str,
                mask: Option<u8>,
                exact: bool,
            ) -> Context<'a, EncodeOptions> {
                Context {
                    data,
                    options: EncodeOptions {
                        packing: Packing::parse(codec).unwrap(),
                        integrity: Integrity::Secure,
                        mask,
                        effort: if exact { Effort::Full } else { Effort::Fast },
                    },
                    packet: None,
                }
            }
            pub unsafe extern "C" fn run(ptr: *mut ()) {
                let ctx = &mut *ptr.cast::<Context<EncodeOptions>>();
                let Ok(packet) = encode_bytes(ctx.data, &ctx.options) else {
                    guest_exit(4)
                };
                ctx.packet = Some(packet);
            }
        }
    };
}
revision!(previous, gp_previous);
revision!(candidate, gp_candidate);

const CODECS: [&str; 5] = ["pair", "ans", "windows", "utf8", "utf8-compact"];
fn time<O>(call: unsafe extern "C" fn(*mut ()), context: &mut Context<O>) -> u64 {
    unsafe { measure_call(call, (context as *mut Context<O>).cast()) }
}

fn semihost(op: usize, args: &[usize]) -> isize {
    let value: isize;
    unsafe {
        core::arch::asm!("hlt #0xf000", inout("x0") op => value, in("x1") args.as_ptr(), options(nostack));
    }
    value
}

struct PacketFile(usize);
impl PacketFile {
    fn create() -> Self {
        let name = b"packets.bin\0";
        let handle = semihost(1, &[name.as_ptr() as usize, 5, name.len() - 1]);
        if handle < 0 {
            unsafe { guest_exit(6) }
        }
        Self(handle as usize)
    }
    fn write(&self, packet: &[u8]) {
        if semihost(5, &[self.0, packet.as_ptr() as usize, packet.len()]) != 0 {
            unsafe { guest_exit(7) }
        }
    }
    fn close(self) {
        if semihost(2, &[self.0]) != 0 {
            unsafe { guest_exit(8) }
        }
    }
}

fn dataset(name: &str, data: &[u8], mark: usize, overhead: u64, file: &PacketFile, exact: bool) {
    let mut expected = [0u8; 2 * 1024 * 1024];
    for codec in CODECS {
        for mask in [Some(0), None] {
            if exact && (codec != "pair" || mask.is_some()) {
                continue;
            }
            unsafe { NEXT = mark };
            let mut old = previous::context(data, codec, mask, exact);
            let old_ns = time(previous::run, &mut old) - overhead;
            let packet = old.packet.take().unwrap();
            let len = packet.len();
            expected[..len].copy_from_slice(&packet);
            drop(packet);
            unsafe { NEXT = mark };
            let mut new = candidate::context(data, codec, mask, exact);
            let new_ns = time(candidate::run, &mut new) - overhead;
            if new.packet.as_deref() != Some(&expected[..len]) {
                unsafe { guest_exit(5) }
            }
            file.write(&expected[..len]);
            let effort = if exact { "exact" } else { "sampled" };
            let mask_name = if mask.is_some() { "0" } else { "auto" };
            let _ = writeln!(
                Serial,
                "{codec},{name},{},{mask_name},{effort},{len},{old_ns},{new_ns}",
                data.len()
            );
            drop(new);
        }
    }
}
#[no_mangle]
pub extern "C" fn guest_main() {
    let hz: u64;
    let daif: u64;
    unsafe {
        core::arch::asm!("mrs {}, cntfrq_el0", out(reg) hz);
        core::arch::asm!("mrs {}, daif", out(reg) daif);
    }
    let empty_ns = unsafe { measure_call(empty, core::ptr::null_mut()) };
    let nops_ns = unsafe { measure_call(nops, core::ptr::null_mut()) };
    let _ = writeln!(
        Serial,
        "clock_hz={hz} daif={daif:#x} empty={empty_ns} empty_plus_100_nops={nops_ns}"
    );
    if hz != 1_000_000_000 || daif & 0x3c0 != 0x3c0 || nops_ns != empty_ns + 100 {
        unsafe { guest_exit(1) }
    }
    for codec in CODECS {
        let mut old = previous::context(b"warmup", codec, None, false);
        let mut new = candidate::context(b"warmup", codec, None, false);
        time(previous::run, &mut old);
        time(candidate::run, &mut new);
    }
    let file = PacketFile::create();
    let watermark = unsafe { NEXT.next_multiple_of(4096) };
    let _ = writeln!(
        Serial,
        "codec,pattern,bytes,mask,effort,encoded_bytes,release_model_ns,candidate_model_ns"
    );
    let line = b"{\"event\":\"sensor\",\"ok\":true,\"id\":127}\n";
    let mut data = [0u8; 1_048_576];
    for size in [64, 4096, 65_536, 1_048_576] {
        for pattern in ["random", "text", "zero", "sequential"] {
            let mut seed = 42u32;
            for (i, b) in data[..size].iter_mut().enumerate() {
                *b = match pattern {
                    "random" => {
                        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                        (seed >> 24) as u8
                    }
                    "text" => line[i % line.len()],
                    "zero" => 0,
                    _ => i as u8,
                };
            }
            dataset(pattern, &data[..size], watermark, empty_ns, &file, false);
            if (size == 65_536 && pattern == "sequential")
                || (size == 1_048_576 && pattern == "random")
            {
                dataset(pattern, &data[..size], watermark, empty_ns, &file, true);
            }
        }
    }
    dataset(
        "workbench-source",
        include_bytes!("../../../site/app.mjs"),
        watermark,
        empty_ns,
        &file,
        false,
    );
    dataset(
        "compressed-license",
        include_bytes!("../../../docs/licenses/rust-library.html.gz"),
        watermark,
        empty_ns,
        &file,
        false,
    );
    file.close();
    let _ = writeln!(Serial, "PASS");
}
