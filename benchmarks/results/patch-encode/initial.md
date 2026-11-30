# Initial encoder and decoder audit against v1.0.1

The initial encoding medians for all five codecs are in `initial/encode-summary.csv` inside the [measurement archive](samples.tar.gz). The [current comparison](README.md) covers the subsequent encoder changes. [Decoding medians](decode.csv) cover all 60 full-build runtime combinations at 1 MiB, plus secure decoding around BLAKE3 chunk boundaries. Times are milliseconds per complete operation. Speedup is the released median divided by the candidate median. The [measurement archive](samples.tar.gz) contains batch timings, exact browser module hashes, allocation counts, module sizes and experimental comparisons.

## Measured results

| Operation | Input | 1.0.1 | Candidate | Speedup |
| --- | --- | ---: | ---: | ---: |
| Native UTF-8 encode, automatic mask | 4 KiB random | 6.123 ms | 0.790 ms | 7.76× |
| Native UTF-8 encode, automatic mask | 41,888-byte gzip | 7.379 ms | 1.421 ms | 5.19× |
| Native compact UTF-8 encode, automatic mask | 1 MiB random | 76.821 ms | 22.477 ms | 3.42× |
| Native ANS encode, fixed mask | 1 MiB random | 5.906 ms | 5.159 ms | 1.14× |
| Native Windows encode, fixed mask | 1 MiB random | 14.073 ms | 11.177 ms | 1.26× |
| Chromium UTF-8 encode, automatic mask | 4 KiB random | 6.900 ms | 1.300 ms | 5.31× |
| Chromium UTF-8 encode, automatic mask | 41,888-byte gzip | 8.800 ms | 2.700 ms | 3.26× |
| Chromium compact UTF-8 encode, automatic mask | 1 MiB random | 124.100 ms | 58.300 ms | 2.13× |
| Chromium secure pair decode | 4,096 cycling bytes | 18.16 µs | 14.45 µs | 1.26× |
| Chromium secure pair decode | 4,097 cycling bytes | 15.04 µs | 14.90 µs | 1.01× |
| Chromium secure pair decode | 8,192 cycling bytes | 31.62 µs | 27.65 µs | 1.14× |
| Chromium secure pair decode | 1 MiB cycling bytes | 3.113 ms | 3.120 ms | 1.00× |

At 1 MiB of random input, secure compact encoding with an automatic mask went from 13 allocations and 4,610,340 extra peak bytes to 2 allocations and 2,228,318 bytes. The returned packet was 1,172,503 bytes in both revisions. With a reusable raw UTF-8 output buffer and a fixed mask, encoding with integrity off required zero allocations. Secure mode retained one allocation for the combined input and digest. The exact-fit regression test exercises both byte and string buffers.

The native HTML fixture with ordinary ASCII improved from 2.049 to 0.669 ms. A fixture containing Unicode, ampersands and ordinary angle brackets improved from 2.634 to 1.251 ms. A compact packet-shaped stress fixture with 65,000 ordinary angle brackets measured 0.327 and 0.322 ms. Each case builds and returns the complete HTML element.

Multi-marker replacement now scans for bytes that can start one of the requested markers and copies intervening text in spans. For a 1,049,511-byte template containing the CLI's two markers, elapsed time dropped from 8.096 to 0.623 ms (13.0×). A template with 20,000 replacements took 0.230 ms, down from 0.339 ms. A separate substring-search implementation was faster on sparse templates but slowed frequent replacements roughly fourfold.

| Self-contained ES module | 1.0.1 bytes | Candidate bytes | Difference |
| --- | ---: | ---: | ---: |
| Full decoder | 21,390 | 21,358 | −32 |
| Default secure pair decoder | 9,203 | 9,211 | +8 |
| Hashless pair decoder | 3,858 | 3,858 | 0 |
| Compact UTF-8 decoder | 12,448 | 12,512 | +64 |
| Workbench encoder, loaded on demand | 37,132 | 41,144 | +4,012 |

The larger workbench module pays for the new encoding algorithms. Calling the known UTF-8 writer directly avoided instantiating other output writers a second time. This saved 2,804 bytes in an isolated build of the earlier candidate. Optimizing LLVM for size made a 36,808-byte experimental workbench, but pair, ANS and Windows took roughly 1.5 times as long on the median workload. The locally packed npm tarball is 143,676 bytes, up from 143,128 with the same 79 entries. It includes the decoder profiles and updated documentation. The browser workbench ships separately.

**Initial pair regression.** A five-process comparison of browser pair encoding at sampled effort measured 0.475 to 0.513 ms for 64 KiB of zeros and 22.8 to 24.7 ms for 1 MiB of random data. All five processes favored the release on each workload. Reintroducing the second codec dispatch grew the encoder by 2,872 bytes and partly recovered the random-input throughput. Outlining the pair writer helped the zero input but left the random-input regression. The broader exact-effort run measured 141.2 and 136.6 ms for the 1 MiB random pair case.

## Other experiments

- Returning UTF-8 bytes directly through the workbench Wasm interface saved 2,186 bytes across the experimental encoder and host. On 1 MiB of zero bytes, five fresh Chromium processes all measured slower encoding. UTF-8 rose from 17.2 to 21.6 ms and compact rose from 26.8 to 29.4 ms.
- A smaller 8 KiB mask table computes the other mask groups by remapping its prefix index. It cut first-use scoring on an eight-byte input from 56.6 to 26.1 µs. Warm native encoding took 6.9% longer at 512 bytes and 6.3% longer at 4 KiB. A 16 KiB compromise cost 3.7% and 2.1% at those sizes. These were native ARM measurements.
- Expanding the seven SIMD BLAKE3 rounds grew the full decoder by 1,232 bytes without a reproducible bulk speed gain. A smaller compact ANS inverse loop saved 48 module bytes and gave mixed decoding results. Both experiments stayed out of the candidate.
- Forcing the UTF-8 group or half-group scorers out of line grew the site encoder by 72–332 bytes in three builds. An extra Binaryen size pass after the production optimizer saved at most 180 bytes on the earlier 43,756-byte module.
- Raising Zopfli from 100 to 400 iterations saved 2 gzip bytes on the full decoder and 11 on the workbench. The default pair decoder grew by 3 gzip bytes. The production build retains 100 iterations.

## What changed

The UTF-8 mask search explores the same 256 masks on the same bounded sample. A 16-position ring tracks which masks next need seven or fifteen bits. Masks visiting a position together advance as bitsets. The final pass counts groups of eight symbols and skips complete identical groups in leading runs of a single byte. Empty and minimum-length unmasked samples can finish before the first table initialization. The encoder builds a 32 KiB table once on demand.

Compact UTF-8 represents a packet using the smaller of two guarded encodings. The encoder already knows the exact unguarded length of the fast encoding after automatic mask selection. When that cannot win, it can return the dense packet immediately. Reserving seven header characters for the terminal state also lets the dense writer emit the body at its final offset. A regression fixture covers three outcomes where guarding the shorter raw encoding makes it win, tie, or lose.

The uniform ANS encoder knows the radix for each codec. Its state invariant guarantees one or two radix digits per input symbol. Specializing that loop also permits a bulk two-byte read for the UTF-16 codec. The generic header, mask selection and hash remain shared.

The BLAKE3 SIMD kernel already handled four complete 1 KiB chunks at a time. Retaining the final chaining value until the root fold also permits the last four complete chunks to use that kernel. A 4,096-byte message benefits. At 4,097 bytes the released code could already process its first four chunks together. The effect on a 1 MiB decode is small.

## How to read the results

These are warm, local ARM64 measurements. Native benchmarks use optimized Rust 1.99.1. Browser timings use Chromium 156.0.8078.79. Chromium 109.0.5414.119 was tested for correctness and offline use. CPU frequency, engine tiering, allocation and input distribution affect the absolute times.

- Native encoding compares both revisions in one process. Each combination has seven alternating batches. The median includes mask selection, BLAKE3, writing the packet and dropping the owned result. Fixtures include 64 B, 4 KiB, 64 KiB and 1 MiB of random, sequential, zero and repeated text data. The two project files are the 23,852-byte workbench source and the 41,888-byte compressed Rust license. Mask `0` fixes a mask and `auto` uses sampled selection.
- Workbench encoding uses three new Chromium processes per effort setting with seven paired batches per case. Both sampled (`fast`) and exact (`full`) mask selection are in the CSV. The encode table above uses sampled effort. The timed call includes copying JS input to Wasm, native encoding and returning an owned JS string. Imports, warm-up and round-trip checks are outside the timer. The reported median is the median of the three process medians. The browser fixtures omit the sequential synthetic input.
- Full-build decoding measures a resident string through to owned bytes. SHA-256 confirms the outputs before timing. The random cases use three processes, seven paired rounds, one fresh context per size and repeated calls per batch. The separate cycling-input series uses byte `i % 251`, nine paired rounds and larger warm-up batches. Its purpose is to distinguish exact chunk boundaries from neighboring lengths.
- Native heap numbers measure additional requested live bytes during one warmed encode. They include the returned packet, exclude input and previously initialized tables, and exclude allocator metadata. A first automatic UTF-8 encode can initialize the 32 KiB table.
- Decoder and workbench file sizes are bytes on disk in the self-contained ES modules, including their loader and embedded compressed Wasm. The workbench encoder is a separate lazy-loaded artifact used by the demo.

## Reproduce

The release comparison exercised 7,703 packets through four native output APIs
and 9,800 HTML cases. It covers both sides of the extended-header threshold for
pair and ANS in all integrity modes, plus 10 MiB inputs for all five codecs.
Both Chromium versions also decoded these 23 larger packets with the released
and candidate decoders and matched independent SHA-256 digests. Node integration covered 53,613 successful comparisons in
39 decoder builds. On each of Chromium 109 and 156 the browser suite exercised
14,467 comparisons, 4,989 expected rejections and six offline pages. The Wasm
kernel was checked against all 35 official BLAKE3 known answers, with the digest
placed into the packet independently of the candidate hash. Native checks also
ran under the declared Rust 1.85 minimum.

Run from the repository root with Rust, the Wasm build dependencies, and the project browser binaries installed. The paired native tools build the two revisions with distinct Rust crate names.

```sh
audit=generated/patch-audit
mkdir -p "$audit/baseline"
git archive v1.0.1 src | tar -x -C "$audit/baseline"
rustc --edition=2021 -O -C codegen-units=1 --crate-type rlib --crate-name gp_previous \
  "$audit/baseline/src/lib.rs" -o "$audit/libgp_previous.rlib"
rustc --edition=2021 -O -C codegen-units=1 --crate-type rlib --crate-name gp_candidate \
  src/lib.rs -o "$audit/libgp_candidate.rlib"
for tool in paired-encode paired-compat; do
  rustc --edition=2021 -O -C codegen-units=1 "benchmarks/$tool.rs" \
    --extern gp_previous="$audit/libgp_previous.rlib" \
    --extern gp_candidate="$audit/libgp_candidate.rlib" -o "$audit/$tool"
done
"$audit/paired-compat"
"$audit/paired-encode" > "$audit/encode.csv"
```

Generate the site for each checkout with `npm ci`, `npm run build` and `npm run build:site`. Save its `generated/pages/encoder.mjs` as `before-encoder.mjs` or `after-encoder.mjs` in the audit directory. Set `CHROMIUM_BIN` to the benchmark browser executable. The workbench harness accepts `ENCODE_EFFORT=full` to exercise exact mask selection. Run these commands in the candidate checkout.

```sh
node benchmarks/workbench-encode.cjs "$audit/before-encoder.mjs" \
  "$audit/after-encoder.mjs" "$audit/workbench.json"
git show v1.0.1:dist/full.min.mjs > "$audit/before-decoder.mjs"
cargo run --release --locked --example integration
REFINE_SMALL_SIZES=4095,4096,4097,8192,16384 REFINE_OUTPUT="$audit/decode" \
  node benchmarks/refinement.cjs "$audit/before-decoder.mjs" dist/full.min.mjs
```
