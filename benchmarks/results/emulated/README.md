# GlyphPack performance under host contention

These runs compare v1.0.1 with an unreleased candidate measured before the final v1.1.0 optimizations. The simulators take their measurements from guest execution. Running a busy process on the host core reproduced every checked guest result, including all 182 full-system timings. The physical browser measurements below come from the earlier Chromium 156 archive. They include the JavaScript and Wasm work an application actually pays for. Each simulated layer covers a different part of that path.

| Measurement | What runs | What the result tells you |
| --- | --- | --- |
| [Out-of-order cycles with caches and DRAM](gem5-method.md) | Compiled ARM64 encoder on gem5’s Neoverse V2 model | Cycles for three warm calls, including cache hits, misses, memory-controller timing and pipeline effects |
| [Out-of-order cycles](ooo-method.md) | Compiled ARM64 encoder and BLAKE3 on the SimEng ThunderX2 model | How instruction dependencies, issue ports, branch prediction and a chosen memory latency affect cycles |
| [ARM64 virtual time](qemu-method.md) | Public Rust encoder on a single-core bare-metal QEMU guest | How much the guest instruction count changes across 182 cases, from 64 B to 1 MiB |
| [Cache and branch events](cache-method.md) | Compiled ARM64 Linux encoder under Callgrind | Which changes alter cache misses, branch misses and memory references across two cache configurations |
| [Shipped Wasm fuel](wasm-method.md) | Actual browser encoder and decoder modules under Wasmtime’s Pulley interpreter | How the Wasm work changes, including the first call in a fresh instance and two subsequent calls |
| [Chromium process spread](browser-spread.csv) | Complete JS-to-packet encodes in archived Chromium 156.0.8078.79 runs | How the speedup varies across browser launches and when the order of the two builds is reversed |

A subsequent optimization pass repeated the native, Wasm and Chromium measurements. The release report identifies the public package and measured modules by SHA-256. [v1.1.0 results and CSVs](../v1.1.0/README.md)

## How the browser and models compare

All rows below use BLAKE3 and automatic mask selection on matching inputs. Each ratio is v1.0.1 divided by the candidate within that column. The Chromium range runs from the slowest to the fastest paired speedup observed across independent browser launches. The Wasm column uses the third invocation. The ARM64 column uses the QEMU clock of one virtual nanosecond per guest instruction. Those three ratios can legitimately differ.

| Encoding workload | Chromium median [observed range] | Processes | Wasm fuel ratio | ARM64 instruction ratio |
| --- | ---: | ---: | ---: | ---: |
| Pair, 4 KiB random, sampled | 2.07× [2.07–2.11] | 3 | 2.14× | 1.002× |
| Pair, 64 KiB zeros, sampled | 1.40× [1.29–1.58] | 5 | 1.88× | 1.88× |
| Pair, 1 MiB random, sampled | 1.10× [1.01–1.24] | 5 | 1.29× | 1.03× |
| Pair, 1 MiB random, exact | 1.99× [1.92–2.07] | 5 | 2.14× | 1.003× |
| UTF-8, 1 MiB repeated JSON | 2.29× [2.13–2.31] | 3 | 2.82× | 3.97× |
| Compact UTF-8, 1 MiB random | 1.86× [1.78–1.86] | 3 | 2.00× | 2.77× |

The exact random pair row illustrates why browser decisions need browser evidence. The Web build has a Wasm-specific search routine. Chromium’s end-to-end speedup ranged from 1.92× to 2.07× in five independent launches, while the native ARM guest’s instruction count changed by only 0.26%. A smaller effect is harder to resolve. For exact ANS on 64 KiB of text, the three browser-process ratios ranged from 0.980× to 1.020×. A longer five-process retest gave a median of 0.995×. The shipped encoder’s Wasm fuel rose 0.30% for that case. [Browser measurements and implementation details](../patch-encode/README.md) · [Wasm encoder counts](wasm-encode.csv)

The two out-of-order models expose costs an instruction count misses. For 4 KiB of random data, gem5’s native candidate retired 11,088 fewer instructions and took 10.98% more cycles. Instruction-fetch stall cycles rose from 425,093 to 556,534 even as L1 instruction demand misses fell from three to two. The shipped Wasm encoder used 53.33% less fuel, and the browser was faster in all three launches. Each measurement describes the implementation actually running in that environment. [Cache-coupled CPU results](gem5-method.md) · [Wasm results](wasm-encode.csv)

The ThunderX2 model’s 4 KiB random automatic pair encode retired 11,077 fewer instructions in every setting below. At eight-cycle data latency, moving the start of each binary’s code section by 64 bytes reversed a 27.98% slowdown. All four settings reproduced exactly. This makes the large slowdown a layout-sensitive result. Fixed-mask ANS on 4 KiB of JSON consistently took fewer cycles under the same latency and layout checks available for it. [Model settings and controls](ooo-method.md)

| 4 KiB automatic pair, random input | Original code placement | Code shifted 64 B |
| --- | ---: | ---: |
| Four-cycle data latency | +0.19% cycles | +0.75% cycles |
| Eight-cycle data latency | +27.98% cycles | −0.91% cycles |

Model time converts exactly from the configured 2.5 GHz clock. The phone exposes four Cortex-A720 cores, three Cortex-X4 cores and one Cortex-X925, with policy maxima of 2.40, 3.30 and 3.73 GHz respectively. Those maxima identify the host configuration. Its clock during any historical browser batch is unknown. Its cache hierarchy, predictors, browser tiering and scheduler also affect elapsed time. [SimEng processor configuration](https://uob-hpc.github.io/SimEng/user/configuring_simeng.html) · [Arm part ID mapping](https://github.com/util-linux/util-linux/blob/master/sys-utils/lscpu-arm.c)

## Repeatability and coverage

- QEMU reproduced every timestamp and all 48,543,950 output bytes on a fresh boot sharing a host core with a competitor. A third boot paused the guest inside the release encoder three times for a total of 601 ms. The pauses added zero measured guest nanoseconds. A separate 100-NOP guest calibration added exactly 100 virtual nanoseconds. [Full-system results](qemu.csv) · [Pause records](qemu-pauses.json)
- A clean rebuild of SimEng, the guest executables and both code layouts reproduced all 19 rows byte for byte. At the default settings, the candidate used fewer cycles in 12 of 13 workloads. [Out-of-order results](ooo.csv)
- gem5 reproduced all 14 counters for both revisions on three workloads in independent runs with host CPU contention. The guest packet hashes also match the corresponding QEMU cases. [Cache-coupled counters](gem5.csv)
- Callgrind’s 32-case reverse-order repeat reproduced all 13 counters for both revisions. Five additional same-core contention cases did too. Changing cache capacities preserved all instruction, reference and branch counts. The tables also record warm-up policy, input, mask, integrity and output allocation. [Cache summary](cache-summary.csv) · [Event records](cache-events.csv)
- Pulley compared every encoded packet byte and round-tripped each through the released decoder. Its four contention controls reproduced all 48 per-call counts. Of 74 distinct decoder ABI workloads, 62 used less fuel, 10 used more and two tied. The decoder reports identify when JavaScript had already unpacked the input before the measured Wasm call. [Decoder counts](wasm-decode.csv) · [Contention controls](wasm-controls.csv)
- A separate 4 KiB decoder matrix covered both format-check settings, three integrity modes and both memory settings for each of the five codecs. All 60 output and adapter comparisons matched. For these fixtures the candidate used less steady-state fuel on all 20 BLAKE3 cases. The other 36 Wasm cases tied, and four UTF-8 combinations ran entirely in JavaScript. Six selected configurations reproduced under contention. [All decoder options](wasm-decoder-options.csv)
- Chromium’s broad matrix favored the candidate in every browser launch for 136 of 140 comparisons. The four remaining comparisons spanned 1.00×. All ten focused pair comparisons favored the candidate in all five launches. The spread CSV retains the two suites separately, records how many launches agreed, and reports the median speedup for each batch order. The ranges are observations from three or five processes. They are too small a sample to estimate tail latency on arbitrary phones. [Browser spread](browser-spread.csv) · [Original batches](../patch-encode/samples.tar.gz)

To check agreement across profilers, pass a completed QEMU `first/packets.bin` to `node benchmarks/emulated/check-packets.mjs`. The script splits the complete guest output at the recorded packet lengths, converts native text encodings to browser UTF-16 code units where required, and checks the digest for every shared workload. It matched 170 Callgrind records, 16 SimEng records, six gem5 records and 74 shipped Wasm encoder records. [Cross-profiler packet check](../../emulated/check-packets.mjs)

The simulator method pages link to their runnable harnesses, artifact fingerprints, compiler or interpreter configuration and raw results. To reproduce the browser spread from the archived batches, run `node benchmarks/emulated/browser-spread.mjs` from the repository root. Each process contributes one ratio of median release time to median candidate time. For the order check, the script pairs the seven timing rounds, groups by which build ran first, and takes medians within and then across processes. [Browser analysis](../../emulated/browser-spread.mjs)
