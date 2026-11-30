# Out-of-order AArch64 encoding time

One simulated ThunderX2 core ran each revision’s optimized AArch64 ELF at a fixed 2.5 GHz. Each simulated cycle is exactly 0.4 ns. The CSV records retired AArch64 instructions, integer cycles, exact modeled nanoseconds and a SHA-256 digest of the complete output. The candidate used fewer cycles in twelve of the thirteen default-model workloads. Each measurement was repeated in two fresh simulator processes. [Results](ooo.csv) · [ThunderX2 configuration](https://github.com/UoB-HPC/SimEng/blob/f2c1feccf4012b79e7ec9d32b3bb42034947f053/configs/tx2.yaml)

| Secure encoder workload | v1.0.1 cycles | Candidate cycles | v1.0.1 model µs | Candidate model µs |
| --- | ---: | ---: | ---: | ---: |
| Pair, 4 KiB zero, auto | 372,105 | 47,020 | 148.8420 | 18.8080 |
| Pair, 64 KiB zero, auto | 1,312,357 | 481,594 | 524.9428 | 192.6376 |
| Pair, 4 KiB random, auto | 1,889,636 | 1,893,146 | 755.8544 | 757.2584 |
| Pair, 4 KiB random, fixed zero | 56,699 | 48,699 | 22.6796 | 19.4796 |
| ANS, 64 KiB repeated JSON, fixed zero | 2,577,240 | 1,057,755 | 1,030.8960 | 423.1020 |
| Windows, 4 KiB repeated JSON, fixed zero | 293,159 | 144,540 | 117.2636 | 57.8160 |
| UTF-8, 4 KiB repeated JSON, fixed zero | 116,336 | 113,236 | 46.5344 | 45.2944 |
| UTF-8, 16 KiB repeated JSON, auto | 22,198,251 | 2,560,874 | 8,879.3004 | 1,024.3496 |
| Compact UTF-8, 4 KiB zero, auto | 21,193,563 | 1,751,957 | 8,477.4252 | 700.7828 |
| Compact UTF-8, 4 KiB repeated JSON, fixed zero | 395,823 | 299,849 | 158.3292 | 119.9396 |

## What was timed

Each guest creates its fixture and runs one complete unmeasured call with the same data, options and fresh owned output. It drops that packet, enters the measurement region and calls the public Rust `encode_bytes` API once. The region includes wrapper dispatch, option construction, BLAKE3 integrity, mask selection, packet packing and the real static glibc allocator. The separately labeled `blake3` rows call the public hash function and copy its 32-byte result to an owned vector. The guest writes the packet after the end marker. Alphabet initialization and the first call’s branch-predictor training have already occurred. The experimental fixtures use repeating JSON, zeros and a seed-42 linear congruential generator. At 4 KiB the pair codec's `Effort::Fast` still evaluates the small-input search path. [Guest source](../../emulated/ooo/driver.rs)

Two fixed-address NOPs bracket the region. A read-only observer at the core's reorder buffer records the simulated tick and retired macro-instruction counter when each NOP commits. Subtraction includes the first marker’s return, the end-marker call and the ending NOP. No overhead estimate is subtracted. Comparisons check complete output bytes between revisions and against ordinary native executions of the same Rust libraries. Native runs supply reference bytes only. Additional runs pinned the simulator and a competing busy process to the same host CPU for fixed-mask 4 KiB JSON ANS and UTF-8. All four release/candidate results matched the ordinary runs exactly. [Entry and markers](../../emulated/ooo/main.c) · [Collector](../../emulated/ooo/measure.py)

## The core and its limits

SimEng 0.9.6 executes the actual instruction stream with register renaming, a 180-entry reorder buffer, four-wide frontend and commit, a perceptron branch predictor, and out-of-order execution. The model has flat instruction memory and fixed-latency data memory. Its default data access latency is four cycles. Data load and store bandwidths are 32 and 16 bytes per cycle. Cache capacity, conflicts, TLB misses, lower-level memory, OS scheduling, multicore interference and thermal frequency changes fall outside this model. Absolute device latency also depends on those factors. [SimEng architecture](https://uob-hpc.github.io/SimEng/) · [Pinned core configuration](https://github.com/UoB-HPC/SimEng/blob/f2c1feccf4012b79e7ec9d32b3bb42034947f053/configs/tx2.yaml)

Two sensitivity checks show how the model assumptions affect the answer.

- **Memory latency.** Increasing only the data access latency from four to eight cycles changes the 4 KiB random automatic Pair result from 755.8544 → 757.2584 µs to 749.8076 → 959.5800 µs. The candidate retires 4,591,807 instructions versus the release’s 4,602,884 in both settings. For fixed-mask ANS on 4 KiB JSON, the four-cycle result is 55.2592 → 29.4720 µs and the eight-cycle result is 57.7592 → 30.3472 µs. Reordering, speculation and pipeline recovery can change the path through the timing model even when the retired instruction counts stay fixed.
- **Code layout.** Moving both ELFs’ text sections from `0x400300` to `0x400340` keeps the retired totals and packets identical in two rerun comparisons. For ANS, the 4 KiB JSON speed ratio changes from 1.875× to 2.104×. For UTF-8 it changes from 1.027× to 1.023×. The 8-cycle random automatic Pair comparison changes direction. At the shifted addresses the candidate takes 1,848,117 cycles versus 1,865,175 for the release, 0.91% fewer. At the default addresses it takes 27.98% more. At four cycles both layouts put the candidate within 0.75% of the release. The candidate’s eight-cycle runs recorded 124,821 branch mispredictions and 125,708 pipeline flushes at the default addresses, versus 83,831 and 84,705 at the shifted addresses. The release recorded 84,770 and 84,677 mispredictions at those two layouts. The counters show that the shift coincided with about 41,000 fewer candidate branch mispredictions in the eight-cycle model. Multiple stall sources can overlap.

## Reproduce

The run used AArch64 Linux, rustc 1.99.1 with LLVM 23.1.1, GCC 13.3.0, GNU binutils 2.42 and Ubuntu static glibc 2.39-0ubuntu8.12. Both revisions used `-Copt-level=3 -Ctarget-cpu=thunderx2t99 -Ccodegen-units=1 -Cpanic=abort -Crelocation-model=static` with thin LTO in the guest driver and parallel encoding disabled. The program uses the standard glibc startup, allocator and compiler-rt feature initialization. The measurement ELF omits GCC’s optional exception-frame registration objects and issues a direct exit-group syscall after writing its packet. These startup and exit differences occur outside the measured region. [Build script](../../emulated/ooo/run.sh)

The simulator patch adds the retirement observer, a C++ standard header and missing architectural forms for ROR-immediate, MOVI with eight 16-bit lanes, post-indexed signed-byte load to W, unsigned variable shifts on four 32-bit or two 64-bit lanes, four-lane integer multiplication, and W-register REV16. It reuses the model’s existing opcode scheduling, execution-port and memory configuration. Byte validation covers every retained row. The guest process heap is 32 MiB. [Simulator patch](../../emulated/ooo/simeng.patch)

For each printed `GP_EVENTS` line the fields are executed branch mispredictions, load-order violations and pipeline flushes. Subtract the first snapshot from the second. For example, from the generated directory run `sim-build/src/tools/simeng/simeng thunderx2-8.yaml ./shifted_current 0 0 0 0 4096 2> /dev/null` to inspect the shifted candidate.

The release tag resolves to `b4fc69486017ee92590f5461cf1f6fe9557da3e5`. The candidate source-manifest SHA-256 is `8b113c1cc3f17bf1c2b2a5e1749f95c34ef590edc86a2a7d51c8f33e68ff9174`. The default-layout ELF SHA-256 values are `6ca51dd463a943d452a987d8b253e2461009ce05367e86b2160383645aab6b20` and `035f7894f9605a5a7473c2eefd80b454caf2f086fd8d3390a41db320360409a1`, in release/candidate order. To repeat, run the script from the same candidate checkout on AArch64 Linux with the listed toolchain, CMake, curl, Python 3 and GNU patch. A different compiler, linker or libc can produce a different instruction stream and code layout.

```sh
benchmarks/emulated/ooo/run.sh
cmp generated/direct-machine/ooo-replay/ooo.csv benchmarks/results/emulated/ooo.csv
```
