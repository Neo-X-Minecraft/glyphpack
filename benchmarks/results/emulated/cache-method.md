# ARM64 instruction, cache and branch counts

Callgrind 3.22.0 reproduced all 13 counters exactly for both revisions on all 32 workloads when the suite ran again in reverse order. Five workloads also ran twice on a single host core, with a CPU-bound competitor added on the second pass. Every counter matched for both revisions there too. The competitor accumulated 683 scheduler ticks on core 5 during that pass. [Per-workload summary](cache-summary.csv) · [All 212 event records](cache-events.csv)

| Secure encode | v1.0.1 instructions | Candidate instructions | Change |
| --- | ---: | ---: | ---: |
| Pair, 64 B random, sampled auto | 117,870 | 118,264 | +0.33% |
| Pair, 64 KiB zeros, sampled auto | 2,224,426 | 1,201,624 | −45.98% |
| Pair, 1 MiB random, exact auto | 1,171,501,651 | 1,168,451,477 | −0.26% |
| Windows, 4 KiB random, mask zero | 313,193 | 325,678 | +3.99% |
| UTF-8, 1 MiB JSON, auto | 229,629,202 | 59,810,451 | −73.95% |

Cache capacity matters. For the exact 1 MiB random pair encode, the primary cache model estimated 42 last-level misses for the release and 35 for the candidate after warm-up. With smaller caches it estimated 57,878 and 58,480, respectively. Both models executed identical instruction streams for each revision. The CSV uses L1 data read plus write misses, last-level instruction plus data misses, and conditional plus indirect branch mispredictions. Last-level counts cover only the measured call. [Callgrind events and model](https://valgrind.org/docs/manual/cl-manual.html)

## Scope

The static ARM64 Linux executables call the public Rust encoder. Fixtures and options exist before collection starts. The call includes hashing, scoring, packet construction, and the memory management performed before returning. After collection, the harness writes each complete result and compares it byte for byte across revisions. Owned-output cases allocate each result. Reuse cases retain the output vector across calls. The warm-up count is recorded on every row. Zero warm-ups measures first encoder use in an initialized Linux process. [Guest program](../../emulated/encode.rs) · [Workload list](../../emulated/cases.txt)

Both executables use rustc 1.99.1 and LLVM 23.1.1 with the Cortex-A76 compilation target, a single codegen unit and thin LTO. RCpc instructions were disabled because this Valgrind version cannot translate LDAPR. Valgrind models memory references with 64-byte cache lines. The primary setup uses separate 64 KiB four-way L1 caches and a 4 MiB eight-way last-level cache. The smaller setup uses 32 KiB and 1 MiB respectively, keeping associativity fixed. These counters describe this executable and these cache and branch models. Assigning a fixed nanosecond cost to each event would miss overlapping work on an out-of-order core.

| Build input | SHA-256 or Git revision |
| --- | --- |
| v1.0.1 tag commit | `b4fc69486017ee92590f5461cf1f6fe9557da3e5` |
| Candidate source manifest | `8b113c1cc3f17bf1c2b2a5e1749f95c34ef590edc86a2a7d51c8f33e68ff9174` |
| Release guest executable | `6b764bb676947f0163d51874f037248569213e45234994e5e653efb087f43701` |
| Candidate guest executable | `51890d2dd929f8d45f2d37c0db8f2d7370714a946b401de00a9d66bd260b6ae9` |
| Workbench source fixture | `64fccdfe9f9a7858650f6db55bab786533c5db61d41eaf63cb3b9bccd1abf233` |
| Gzipped license fixture | `4870e512c658f1496109083ee381b235111d9b79b693da9379c4209857f4eb1b` |

## Reproduce

From the candidate repository root on AArch64 Linux, use a Rust compiler with the GNU AArch64 target, static glibc, GNU binutils, Valgrind, ripgrep, util-linux and GNU coreutils. Choose a CPU in the benchmark process’s allowed affinity mask for the contention run. The build writes tool, input and binary fingerprints. Raw profiles and packets stay in the build directory.

```sh
build=generated/direct-machine/cache
benchmarks/emulated/build.sh "$build"
JOBS=2 benchmarks/emulated/cache-suite.sh "$build" 5
benchmarks/emulated/summarize.sh "$build" "$build/results"
cmp "$build/results/cache-events.csv" benchmarks/results/emulated/cache-events.csv
```

For a local unpacked Valgrind installation, set `VALGRIND` to the executable and `VALGRIND_LIB` to its tool directory. Full CSV reproduction requires matching binaries and guest memory layout, including argument lengths for these static Linux processes. The summarizer validates reverse-order repeats, shared-core controls, packet hashes and the cache-independent counts across cache geometries before exporting results. [Build](../../emulated/build.sh) · [Profiling flags](../../emulated/profile.sh) · [Run matrix](../../emulated/cache-suite.sh) · [Summarizer](../../emulated/summarize.sh)
