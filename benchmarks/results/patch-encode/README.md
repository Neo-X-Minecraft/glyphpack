# Encoder performance against v1.0.1

This archive compares v1.0.1 with an unreleased development build. The v1.1.0 release report covers the subsequent changes and gives fingerprints for the public encoder and decoder. [v1.0.1 to v1.1.0 results](../v1.1.0/README.md)

The [encoding CSV](encode.csv) contains 180 native and 140 Chromium comparisons. The [pair confirmation CSV](pair-confirmation.csv) gives the medians for each of five additional fresh browser processes. The [complete samples](samples.tar.gz) include the initial audit and final measurements. The final directory includes module fingerprints from a clean build of tag `v1.0.1` at `b4fc694`. The [initial audit](initial.md) also covers decoder throughput, allocation counts and HTML generation.

## Secure browser encoding

The [host-contention and simulation study](../emulated/README.md) compares these browser timings with out-of-order ARM cycles, cache events and shipped Wasm instruction costs. It also reports the observed spread across independent Chromium launches.

Chromium 156.0.8078.79 on local ARM64. Both sides use their production Pages modules and hosts, BLAKE3, and automatic mask selection. Each timed call starts with JS input bytes and ends with an owned packet string. Before timing, the harness compares the whole packet against 1.0.1 and decodes it back into the original bytes.

| Packing | Input | Mask search | 1.0.1 | Candidate | Paired speedup |
| --- | --- | --- | ---: | ---: | ---: |
| Pair | 64 KiB zeros | Sampled | 0.525 ms | 0.375 ms | 1.40× |
| Pair | 1 MiB random | Sampled | 29.3 ms | 27.6 ms | 1.10× |
| Pair | 1 MiB random | Exact | 192.0 ms | 95.7 ms | 1.99× |
| Pair | 64 KiB cycling bytes | Exact | 11.2 ms | 1.200 ms | 9.17× |
| Pair | 64 KiB of 0xff | Sampled | 6.000 ms | 0.400 ms | 14.75× |
| UTF-8 | 1 MiB repeated JSON | Automatic | 48.7 ms | 21.3 ms | 2.29× |
| UTF-8 | 41,888-byte gzip | Automatic | 13.3 ms | 4.000 ms | 3.40× |
| Compact UTF-8 | 1 MiB random | Automatic | 125.6 ms | 67.4 ms | 1.86× |

The pair rows use the five-process confirmation. Other rows use the three-process matrix. Each time column is the median of the process medians. Paired speedup is the median of the within-process ratios, so it can differ slightly from dividing the two time columns. The UTF-8 codecs always use their own automatic search. The broad matrix retains their repetitions under both effort labels. Native timings use seven alternating batches in one process and a separate three-process confirmation for selected cases. The archive also includes a timed worker round trip through encoding, verification and message delivery.

Across the broad Chromium matrix, 139 of 140 process-paired medians favored the candidate. The exception was exact ANS on 64 KiB of text at 0.981×. A five-process retest with extra warm-up and longer batches measured 0.995×. On 1 MiB random pair input, median full-worker speedup was 0.94× including verification and message delivery. A second five-process run after the broad benchmark, with 15 measured rounds on cores 6–7, measured 1.15× for the same workload and favored the candidate in all five processes. The initial run used seven measured rounds on cores 4–5. The difference illustrates how worker scheduling affects wall time.

The extra three-process browser checks on sampled pair encoding of 1 MiB random input measured 1.13× with integrity off and 1.25× with XXH32.

In Rust, 149 of 180 cases improved by the within-batch comparison and 147 improved by the ratio of medians. The median paired speedup across cases was 1.08×. An independent three-process check put 64-byte automatic random pair encoding at 0.976× release and 4 KiB fixed-mask ANS text at 0.948×. Those costs are included in the measurements.

## What accounted for the difference

- The pair writer writes two glyph pairs per eight-byte block, plus a third when enough bits carry over. After the first pair, the number of consumed bits directly locates the second pair. Repeated-word prefixes need at most 32 ordinary words before whole 31-word cycles can be counted and copied. Nonrepeating suffixes and digest bytes resume at the original bit position.
- Large Wasm searches track all 256 masks at their next symbol boundary in a 32-slot ring. Short inputs keep the existing scalar and four-mask scorers. A separate check recognizes when only one pair could improve the incumbent on a word-aligned exact search. Both routes retain the original candidate order and tie decisions.
- The encoder initializes a 128 KiB scoring table on the first search that needs it. On 1 MiB exact random input, a 64 KiB table took 15% longer and a 32 KiB table took 44% longer in five paired processes. A class-based initializer reduced the first 8 KiB encode by 5.2% in a compiled-code, fresh-instance comparison.
- The UTF-8 scorer checks a short witness before looking for a periodic prefix of at least 1 KiB. After every eight symbols it returns to a byte boundary. Matching the same position within the period then allows it to skip whole cycles exactly. An unmatched suffix, including a checksum, is scored normally.
- The native and Web encoders can hash a one-block message with one BLAKE3 root compression. For the distributed decoder, the extra fast path increased module size and gave inconsistent timings around the 64-byte boundary.

## Costs and limits

The lazy-loaded Web encoder is 45,124 bytes, up from 37,132 in 1.0.1. The full decoder is 21,358 bytes, 32 fewer than 1.0.1. All 55 distributed decoder files matched the preceding candidate’s SHA-256 manifest after a production rebuild. The packed npm distribution measured 143,901 bytes, up from 143,128, with the same 79 entries. Measurements apply to this ARM64 device. A single timing can differ substantially from its paired median.

The worker also tested copying its Wasm output and converting it in 256 or 512 KiB chunks. With 512 KiB chunks, 1 MiB and 2 MiB random round trips took 2.2% and 0.4% longer in Chromium 156. Returning the string from a single native UTF-16 decode remains the shipping path. A separate writer for initially wide pair words accelerated an engineered 1 MiB fixture, but cost about 7% on ordinary 64 KiB text and added 128 module bytes.

### Compatibility

The final comparison matched 30,812 native outputs and 9,800 HTML cases against 1.0.1. In each of Chromium 109 and 156, the production Web encoder and its scalar build independently matched and decoded 258 pair packets. Integration exercised 14,467 comparisons, 4,989 expected rejections and six offline pages per browser. The 23 large and boundary packets included 10 MiB inputs and matched independent SHA-256 digests. The Node integration suite checked 53,613 comparisons across 39 builds. Rust tests, official BLAKE3 vectors, the Rust 1.85 check, and installed-package checks passed.

## Reproduce

Build the released and candidate Pages sites in separate checkouts using the same compiler, Binaryen and esbuild. The [initial audit](initial.md#reproduce) includes the native comparison build commands. From the candidate tree, set `CHROMIUM_BIN` to the target executable and run the browser harness for both efforts and both suites. Each JSON includes SHA-256 fingerprints of both encoder and host modules.

```sh
for suite in all pair; do
  for effort in fast full; do
    ENCODE_SUITE="$suite" ENCODE_EFFORT="$effort" node benchmarks/workbench-encode.cjs \
      "$released_site/encoder.mjs" "$candidate_site/encoder.mjs" \
      "$output/$suite-$effort.json" \
      "$released_site/encoder-host.mjs" "$candidate_site/encoder-host.mjs"
  done
done
```
