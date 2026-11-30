# AArch64 virtual clock per encode

The candidate took fewer virtual nanoseconds in 176 of 182 comparisons with v1.0.1. Six 64-byte cases took more. Every time and every encoded packet matched across two independent boots, including a boot with a competing host process. The unit here is exactly one nanosecond of QEMU virtual time per executed guest instruction. Physical ARM cores have instruction-dependent latencies, caches and out-of-order execution, so their elapsed times can differ. [Full CSV](qemu.csv) · [QEMU instruction-counting model](https://www.qemu.org/docs/master/devel/tcg-icount.html)

| Packing and input | Mask search | v1.0.1 model ns | Candidate model ns | Release ÷ candidate |
| --- | --- | ---: | ---: | ---: |
| Pair, 64 B random | Sampled | 115,797 | 116,209 | 0.996× |
| Pair, 64 KiB zeros | Sampled | 2,116,541 | 1,126,400 | 1.879× |
| Pair, 1 MiB random | Sampled | 111,857,843 | 108,807,127 | 1.028× |
| Pair, 1 MiB random | Exact | 1,167,119,114 | 1,164,069,463 | 1.003× |
| UTF-8, 1 MiB repeated JSON | Automatic | 227,192,335 | 57,239,449 | 3.969× |
| Compact UTF-8, 1 MiB random | Automatic | 346,831,023 | 125,164,872 | 2.771× |
| UTF-8, 41,888-byte gzip | Automatic | 38,409,268 | 7,104,376 | 5.406× |

## Measurement

QEMU 8.2.2 booted one bare-metal ELF on its ARM `virt` board with a Cortex-A57 CPU, a 1 GHz generic timer and one TCG thread. Fixed `-icount shift=0,align=off,sleep=off` advanced simulated time from the guest instruction stream. The guest set all four DAIF masks and read back `0x3c0`. It ran at EL1 with no kernel, scheduler, other guest threads or timer interrupts. [Guest entry and timer assembly](../../emulated/qemu/start.S)

Two `mrs CNTVCT_EL0` instructions bracketed one indirect call. Its Rust wrapper called the revision's public `encode_bytes` with prebuilt options and retained the owned packet. The guest subtracted the 3-tick cost of the identical call to an empty assembly function. Inserting 100 NOPs in that function produced exactly 103 ticks. The reported interval includes the wrapper, hashing, mask selection, packet construction, internal allocations and the store of the result. Packet comparison, output, packet destruction and input generation occurred outside the interval. Both revisions used the same 32 MiB bump allocator with a no-op deallocation and started each measured call at the same page-aligned address. Short unmeasured encodes initialized their alphabet tables first. [Measurement and allocation code](../../emulated/qemu/guest.rs)

Both libraries were compiled directly from their Rust sources for `aarch64-unknown-linux-gnu` with optimization level 3, one codegen unit, static relocation and panic abort, with parallel encoding disabled. The native encoder used the target's default CPU features. The guest linked generic AArch64 memcpy, memmove, memset and memcmp from glibc 2.39. It used rustc 1.99.1, LLVM 23.1.1 and GNU binutils 2.42. The release tag resolves to `b4fc69486017ee92590f5461cf1f6fe9557da3e5`. The candidate source manifest SHA-256 was `8b113c1cc3f17bf1c2b2a5e1749f95c34ef590edc86a2a7d51c8f33e68ff9174`. [Build and run script](../../emulated/qemu/run.sh)

## Workloads and repeatability

The 180 standard workloads cover all five packings with fixed mask zero and automatic selection. The synthetic inputs use 64 B, 4 KiB, 64 KiB and 1 MiB of random, repeated JSON, zero and cycling bytes. The two file inputs are the workbench source and the compressed license. All use secure integrity and `Effort::Fast`. UTF-8 and compact UTF-8 use their own automatic selection algorithm. Two additional auto-mask pair cases select `Effort::Full` on 64 KiB cycling bytes and 1 MiB random bytes. Among the 180 standard cases, 174 took fewer model ticks. The six increases were pair, ANS and Windows automatic selection on 64-byte random and cycling inputs. Both exact pair searches also took fewer ticks.

The guest compared the complete release and candidate packets for each case before writing one copy to the host. The first boot ran with normal host scheduling. The second boot and a competing `yes` process shared host CPU 4. The CSV matched byte for byte, as did the two 48,543,950-byte packet streams. The packet stream SHA-256 was `6f344c57677cc33dd240f85d157e8c925ca3c1db5064f8ade9583919e806d16f`. The CSV SHA-256 was `af0a2fd7501b7db309d752fb135aeac21c89b3ee164f38216ed4c4fbf6c7a38b`.

A third boot deliberately paused the virtual CPU three times during the 1 MiB exact random pair encode. The independent replay recorded holds of 200, 200 and 201 ms of host time. QEMU's monitor confirmed that the guest remained paused and its program counter stayed fixed across each hold. All three addresses resolved inside the release encoder's `count_pairs_in` function. After resuming, the entire guest log and packet stream matched the normal run byte for byte. The total 601 ms interruption added zero reported guest nanoseconds. [Pause records](qemu-pauses.json) · [Monitor driver](../../emulated/qemu/stall.mjs)

## Reproduce

From the candidate checkout, use Bash, QEMU system AArch64, rustc with the AArch64 GNU target, GNU binutils and an AArch64 GNU toolchain with the static glibc archive. The script builds the guest, records the linked disassembly, runs it twice and uses `cmp` on both the timing logs and packet files. Select an allowed Linux CPU ID for the contention test. Omitting `CONTENDED_CPU` runs both boots under normal scheduling. A build directory can be passed as the first argument.

```sh
CONTENDED_CPU=4 INJECT_STALLS=1 benchmarks/emulated/qemu/run.sh
cmp generated/emulated/qemu/qemu.csv benchmarks/results/emulated/qemu.csv
```

The optional pause pass uses Node.js and QEMU's local QMP socket. Exact guest addresses and host hold durations are observations, and can differ across replays. The measured ELF SHA-256 was `f66fbae9709e8a49101ad8207d25cbe315fdb2204a7be1e9a9e818f833548958`. Reproducing the integer times requires matching generated instructions, memory layout and virtual-clock configuration. The build records tool versions, source and fixture fingerprints, and the ELF hash in its output directory.
