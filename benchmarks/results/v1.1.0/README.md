# GlyphPack v1.1.0 performance

## Changes from v1.0.1

Five independent Chromium 156 processes compared a complete v1.0.1 workbench encode with the public v1.1.0 `encode()` export on one ARM64 core. Each call used the default full search and BLAKE3, starting with a `Uint8Array` and ending with a packet string. The harness compared every packet and decoded it back to the original bytes. The paired speedups are medians across the five processes, with the observed range in parentheses.

| Encoder | 4 KiB random | 64 KiB repeated JSON |
| --- | ---: | ---: |
| Pair | 1.84× (1.55–2.24) | 1.03× (0.92–1.18) |
| ANS | 2.16× (2.05–2.66) | 0.99× (0.91–1.00) |
| Windows | 2.11× (1.98–2.17) | 1.09× (1.07–1.17) |
| UTF-8 | 6.39× (5.69–8.44) | 4.41× (4.21–4.71) |
| UTF-8 Compact | 6.42× (5.69–7.93) | 3.29× (3.25–3.33) |

All five encoders were faster on random data in every launch. On repeated JSON, ANS took slightly longer in every launch and Pair favored v1.1.0 in three of five. Imports and warm-up finished before timing. [Times in milliseconds, ratios and process counts](browser-release.csv) · [All 1,400 timed batches and module fingerprints](browser-release.json)

The full decoder went from 21,390 to 21,058 bytes. The v1.1.0 npm package adds a separately importable 44,918-byte encoder. Its JavaScript wrapper contains exactly the Wasm used in the measured 43,976-byte Pages encoder. The full decoder in the npm package matches the measured module byte for byte. The local release tarball is 180,503 bytes across 82 entries, up from 143,128 bytes across 79 entries in v1.0.1. [Release artifact sizes and SHA-256 fingerprints](release-artifacts.csv)

For the same v1.0.1-compatible packets, the v1.1.0 encoder consumed less warmed Wasmtime fuel in **119 of 120** comparisons and the full decoder in **112 of 120**. The table shows the third call on BLAKE3-protected 1 MiB inputs. Fuel counts cover the Wasm export. JavaScript validation, input staging and string conversion run outside that counter. [All fuel counts, settings and outputs](wasm-fuel.csv) · [Fuel calibration and workload definitions](../emulated/wasm-method.md)

| Operation | Input | v1.0.1 fuel | v1.1.0 fuel | Reduction |
| --- | --- | ---: | ---: | ---: |
| Pair encode, sampled | Random | 257,666,212 | 198,686,053 | 22.9% |
| UTF-8 encode | Repeated JSON | 537,295,111 | 154,067,959 | 71.3% |
| UTF-8 Compact encode | Random | 830,506,788 | 415,889,563 | 49.9% |
| Pair decode | Zeros | 37,197,899 | 17,236,196 | 53.7% |

On native AArch64, all 182 QEMU cases retired fewer instructions than v1.0.1. In the Neoverse V2 simulation, the optimized Pair encoder took **654,857 cycles** for 4 KiB of warm random input, down from **1,446,272**. A same-size repeated JSON input took 86,204 cycles, up from 82,548. Both used sampled masks and BLAKE3. [Native instruction counts](native-encode.csv) · [Modeled cycles](pair-cycles.csv)

## Measurements during development

“Starting” identifies the unreleased candidate that followed the first optimization pass. “Final” in the development CSVs identifies the rebuilt workbench or decoder used in that experiment. The JavaScript workbench timings below compare those two builds. A ratio above 1 means the final build took less time or did less measured work. [Earlier candidate versus v1.0.1](../patch-encode/README.md)

## Physical Chromium

Chromium 156.0.8078.79 ran on ARM64. Five fresh browser processes compared the starting and final UTF-8 workbench encoders. Each process warmed both Wasm instances, calibrated the batch length, checked the complete packet and alternated ABBA and BAAB order over seven rounds. The ratios below are medians of five within-process ratios. The range shows the slowest and fastest paired ratios across those processes. The encoder uses automatic masks and BLAKE3, including the conversion to the returned JavaScript string.

| UTF-8 encoding workload | Median speedup | Process range |
| --- | ---: | ---: |
| 64 KiB random | 1.10× | 1.03–1.19× |
| 64 KiB repeated JSON | 1.13× | 1.04–1.19× |
| 64 KiB zeros | 1.15× | 1.00–1.17× |
| 1 MiB random | 1.09× | 1.06–1.12× |
| 1 MiB repeated JSON | 1.18× | 1.09–1.26× |
| 1 MiB zeros | 1.24× | 1.06–1.33× |

The 1 MiB inputs favored the final encoder in every launch. The real JavaScript source and compressed-license inputs had smaller median gains, with at least one launch favoring the starting build. The focused CSV includes the identical-build control, with independent Wasm instances, to show what timing differences this machine can produce on its own. [Focused UTF-8 measurements and controls](browser-utf8.csv) · [All five encoders in normal Chromium](browser-encode.csv)

The five-process Pair decode run found a median **1.026×** across 40 workloads. Of these, 34 favored the final build. The 12 zero-filled workloads had a median of **1.204×**. With format verification enabled, no hash verification and ordinary memory settings, the gain on zeros was **1.24×** at 4 KiB and **1.33×** at 1 MiB. Each call includes string staging, validation and copying into an owned JS buffer. The focused Pair test explicitly selects optimized Wasm machine code. The separate three-process, five-codec test uses normal Chromium tiering and covers all 60 codec and verification combinations at 1 MiB. [Focused Pair results](browser-pair.csv) · [All-codec decode results](browser-decode.csv)

Small inputs remain a tradeoff. The focused 64-byte random, unverified, high-memory decode produced a median **0.67×** in this run. At this size individual calls typically took about a microsecond and process spread was substantial. In a separate seven-process repeat the same high-memory case measured 0.99×, while the ordinary-memory unverified case measured 0.88×. An identical-build control produced process medians between 0.93× and 1.07× across the four modes. [Small-input retest and control](browser-small-pair.csv)

A branchless alternative reduced deterministic Wasm fuel but lost roughly 11% on the physical browser during screening.

The all-codec encoder sweep used five fresh Chromium processes and a three-trial batch calibration to reduce the effect of a single preemption. Across 70 cases its median ratio was 0.998×. Per-codec medians were 1.052× for UTF-8, 1.015× for UTF-8 Compact, 1.000× for Pair, 0.983× for ANS and 0.986× for Windows. The broad result limits the performance claim to the workloads that improved. [Per-process timing samples and control records](samples.tar.gz)

## Native AArch64

The gem5 Neoverse V2 model ran the compiled Pair encoder with caches, branch prediction and DRAM. These are elapsed cycles within the specified model, with two warm-up calls unless marked cold. The cycle runs isolate the native Pair changes. [Full cycle counters and packet hashes](pair-cycles.csv) · [Model configuration](../emulated/gem5-method.md)

| Pair input, automatic mask and BLAKE3 | v1.0.1 cycles | Starting cycles | Optimized cycles |
| --- | ---: | ---: | ---: |
| 64 B random | 37,135 | 40,936 | 5,483 |
| 4 KiB random, cold | 1,519,363 | 1,673,769 | 819,297 |
| 4 KiB random, warm | 1,446,272 | 1,605,676 | 654,857 |
| 4 KiB cycling | 1,438,883 | 1,596,450 | 122,870 |
| 4 KiB zeros | 196,165 | 31,102 | 31,102 |
| 4 KiB repeated JSON | 82,548 | 86,182 | 86,204 |
| 64 KiB random | 12,766,811 | 14,064,472 | 6,078,538 |

The native AArch64 scorer reserves 128 KiB of zero-initialized static storage. Small aligned inputs can resolve the mask before initializing the table. On 4 KiB warm random input the table increased modeled L1 data-cache misses from 1,323 to 53,961, while cutting retired instructions from 4,592,261 to 1,885,089. The net cycle reduction survived a same-core host contention repeat.

The integrated QEMU run compares all five native encoders in 182 cases. The final build retired fewer guest instructions than v1.0.1 in all 182. Against the starting candidate, 142 improved, 26 tied and 14 increased. The largest instruction-count increase was 0.064%. Across the 36 UTF-8 cases, the median starting/final instruction ratio was 1.43×. Its virtual clock advances one tick per guest instruction. We compared the complete packet stream and every count across separate boots, including a busy competitor on the host core and a run with forced host pauses. [Per-case guest instruction counts](native-encode.csv) · [QEMU setup and units](../emulated/qemu-method.md)

## What changed

- The UTF-8 writer emits eight symbols from word-sized reads. Eight symbols always end on a byte boundary. For long periodic prefixes, the scorer and writer identify the cycle of byte offsets within the motif. The writer emits the first complete cycle, copies existing UTF-8 bytes for subsequent cycles and encodes the remaining bytes normally. An integrity trailer or arbitrary suffix can end the repetition.
- The wide-symbol table stores the difference between each code point and its ordinal. That difference is constant across contiguous Unicode ranges, so gzip compresses it well. Lookup reconstructs the original code point with a single indexed load and an addition.
- The native Pair scorer evaluates masks in batches and recognizes exact minima on short aligned input. The Wasm Pair decoder validates and writes four pairs per block and reuses decoded groups in repeated wide-word prefixes. The final pair still goes through the normal length and padding checks.
- The module builder specializes dispatch for the selected capabilities. Compact and native Wasm decode paths share the owned-output copy helper. The Pages build validates the optimized encoder Wasm and embeds the bytes it validated.

## Compatibility

The native public APIs matched v1.0.1 in 30,812 outputs and 9,800 HTML cases. The final Pages encoder reproduced complete release packets in a further 9,216 repeated-byte cases and 24,840 motif/suffix cases, including periods 1–66 and both sides of the 1,024-byte threshold. Each packet decoded back to its source. The independent bit-by-bit writer test also covers the 7/15-bit transition, every frozen alphabet entry, partial final symbols and masking of padding.

The 39-build integration suite passed 53,613 Node comparisons. Chromium 109.0.5414.119 and 156.0.8078.79 each passed 14,467 browser comparisons, 4,989 expected rejections and six offline pages. The Pages suite passed 60 combinations in each browser. The optional scalar workbench encoder also matched all 24,840 motif/suffix cases. A separate 51-profile differential compared complete output or exact exception type and message across 398,412 calls plus 35,700 warmups. Formatting, Clippy for the native and Wasm targets, and the Rust 1.85 minimum-toolchain check passed.

## Size, fuel and reproduction

During this pass, the full decoder shrank from **21,358 to 21,058 bytes** and the workbench encoder from **45,124 to 43,976 bytes**. The default decoder grew from **9,211 to 9,237 bytes**, and core from **3,858 to 4,028 bytes**. The development npm archives measured 143,901 and 144,264 bytes before the public encoder, declarations and guide were packaged in v1.1.0. The size CSV includes v1.0.1, both candidate builds, every decoder profile, two compression measurements and SHA-256 fingerprints. [Development artifact sizes](module-sizes.csv) · [Release package](release-artifacts.csv)

Compared with the starting candidate, all 120 encoding workloads used less warmed Wasm fuel. Of the 120 decode workloads, 64 used less and 56 tied. Compared with v1.0.1 the final encoder used less in 119 cases. The one increase was 0.30% for a 64 KiB repeated-JSON input with full ANS search. The final decoder used less than v1.0.1 in 112 cases, with a worst increase of 0.042%. All 16 same-core contention checks reproduced each of the three counts exactly.

Pulley64 ran the actual embedded Wasm with Wasmtime 38. Its fuel counter measures Wasm operations, and a bulk memory copy incurs the same fuel for different byte lengths. The native instruction counts and physical browser tests cover costs this meter cannot capture. [Three-way Wasm measurements](wasm-fuel.csv) · [Method and prerequisites](../emulated/wasm-method.md)

These commands use the installed project browser and saved starting modules. Set the artifact paths to the corresponding checkouts. For the physical measurements pin the browser to one available core, use the same core for both builds, and keep the other physical benchmark processes off that core. For the A/A control, pass the same final encoder as both arguments.

```sh
source .tools/env.sh
export CHROMIUM_BIN="$PWD/.tools/chromium156/chromium"
ENCODE_SUITE=release ENCODE_EFFORT=full taskset -c 6 node benchmarks/workbench-encode.cjs \
  "$release/encoder.mjs" dist/encoder.mjs browser-release.json "$release/encoder-host.mjs"
ENCODE_SUITE=utf8 taskset -c 7 node benchmarks/workbench-encode.cjs \
  "$starting/encoder.mjs" generated/pages/encoder.mjs utf8.json
taskset -c 6 node benchmarks/pair-decode.cjs generated/pages pair.json \
  "$starting/lib/full.min.mjs" dist/full.min.mjs
REFINE_OUTPUT=generated/refine-local taskset -c 7 node benchmarks/refinement.cjs \
  "$starting/lib/full.min.mjs" dist/full.min.mjs
CONTENDED_CPU=4 INJECT_STALLS=1 benchmarks/emulated/qemu/run.sh generated/qemu-local
python3 benchmarks/emulated/wasm/pulley.py "$release" generated/pages generated/fuel-local \
  --matrix --candidate-hashes "$encoder_sha256" "$decoder_sha256"
```

The decoder-options sweep uses the same command with `--decoder-options` in place of `--matrix`. Fingerprints for both wrappers are in the size table. The focused browser ratios are medians of within-process ratios. The starting and final millisecond columns are separate medians, so dividing them need not reproduce the paired ratio.
