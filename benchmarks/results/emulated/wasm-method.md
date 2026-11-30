# Shipped encoder and decoder Wasm under Pulley64

The candidate used fewer fuel units in 119 of 120 third-call encoder comparisons against v1.0.1. The median release-to-candidate ratio across these cases was 2.138. The exception was exact ANS on 64 KiB of repeated JSON, which rose from 11,768,045 to 11,803,381 units (+0.30%). Sampled pair on 1 MiB of random input dropped from 257,666,212 to 199,802,235 (−22.46%). All measured packets matched byte for byte. [Encoder counts](wasm-encode.csv)

The release adapter submitted 74 distinct combinations of export, arguments and staged bytes to decoder Wasm. The candidate used fewer units on 62 of those, more on 10, and exactly the same number on two. The per-encoder-case CSV keeps repeated decoder inputs, so the 120 rows contain 101 reductions, 17 increases and two ties. On secure cycling pair input, 4,096 bytes dropped from 264,584 to 153,018 units, while 4,097 bytes rose from 157,633 to 157,650. [Decoder kernel counts](wasm-decode.csv)

Each row measures three calls to the same export in one fresh instance. The first call includes guest initialization on first use. The second and third retain allocator and table state. The ratio divides the release’s third-call fuel by the candidate’s. A value above one means the candidate used fewer fuel units. The CSVs preserve all three measurements. Four cases repeated with deliberate host contention reproduced all 48 first-, second- and third-call counts exactly. [Host contention controls](wasm-controls.csv)

## What one fuel unit means

Wasmtime 38.0.0 compiled both builds for its portable Pulley64 interpreter with Cranelift’s speed setting. The standalone Python driver uses the official Wasmtime binding and selects the target through the C API. The JavaScript helper runs the release decoder adapter. The harness checked the serialized image target for all four modules. Wasmtime charges one unit at Wasm function entry and one for most executed Wasm operators. Structural operators such as `block` and `end` are free. A constant-return function used two units. An entire call performing one `memory.copy` consumed five units with either zero or 65,536 bytes. The metric measures Wasm-level operation cost under these rules. Cache behavior, instruction latency, SIMD throughput and host scheduling would also affect elapsed time on a device. [Pulley execution](https://docs.wasmtime.dev/examples-pulley.html) · [Function entry charge](https://github.com/bytecodealliance/wasmtime/blob/399f857f28ee8845d0cfd4ec71680912b5375831/crates/cranelift/src/func_environ.rs#L231-L233) · [Operator charges](https://github.com/bytecodealliance/wasmtime/blob/399f857f28ee8845d0cfd4ec71680912b5375831/crates/cranelift/src/func_environ.rs#L382-L398)

## Measured calls and validation

- **Encoding.** The harness decompresses the unmodified embedded Wasm from each Pages `encoder.mjs`. It fills the guest input buffer once, then meters the entire `encode(integrity, exact, packing)` export. Encoding includes the requested hash, automatic mask selection, packet generation and the guest’s own memory management. Host input staging, packet copying and JS string construction occur outside the counter. Each case compares every output byte between all three calls and both versions, then passes the resulting UTF-16 packet through the full v1.0.1 decoder and compares the decoded bytes with the complete fixture.
- **Decoding.** The release’s production JS adapter runs once per case for validation. A wrapper records the bytes and arguments it submitted to Wasm. Both full decoder Wasm modules receive those same prepared bytes in fresh instances. For pair, ANS and Windows, `decode` handles packet decoding and selected integrity checks. For compact UTF-8’s dense representation, `decode_compact` receives the prepared body and parsed fields. For UTF-8 and compact’s fast representation, JS unpacks the packet and `verify_bytes` only checks the stored bytes and trailer. The harness requires a success status and checks the payload from both versions whenever the export returns decoded bytes. The table covers only the indicated export. JS parsing, staging, dispatch, and owned output copying sit outside these counts.
- **Controls.** Four cases run again in fresh instances while a busy process shares the benchmark’s one allowed CPU. The harness checks the companion’s affinity and compares all three per-version counts, arguments and hashes with the original run. Calls within an instance can follow different allocation paths. Compare corresponding call numbers across runs.

The release is tag `v1.0.1` at `b4fc69486017ee92590f5461cf1f6fe9557da3e5`. The script checks both site encoder and full decoder SHA-256 values against the earlier published comparison. Every compiled image contains the target triple `pulley64-unknown-unknown-elf`. [Artifact fingerprints](wasm-artifacts.json)

| Embedded Wasm module | v1.0.1 bytes | Candidate bytes | v1.0.1 SHA-256 | Candidate SHA-256 |
| --- | ---: | ---: | --- | --- |
| Encoder | 65,014 | 80,584 | `62e2114d635946dbf2ee99c81fccce23c99ef485d77a97c01a929c55c5e4f966` | `fb7617f37cfe4dce031a63c709d4d52c9b80f105ebe4160430227ff451101300` |
| Full decoder | 31,045 | 31,086 | `0486cad627a04570745d5c6699fddac76073714b00369bccd9922848b823989c` | `1234fbae745d72b031ee91e71e70ff5b7af501896d644c5c766013abf7629610` |

## Decoder option matrix

Both production full-decoder adapters decoded the same 4 KiB seeded random fixture in each packing with all 12 combinations of `verifyFormat`, `verifyData` and `memoryHeavy`. For each packing, the three packets carried the requested integrity mode (none, XXH32, or BLAKE3). Both encoders produced identical packets. Both adapters returned the original bytes and made the same ordered Wasm calls with the same arguments and staged bytes in all 60 cases. For the 56 paths that called a Wasm kernel, the candidate used fewer third-call fuel units in the 20 BLAKE3 cases and exactly the same fuel in the other 36. The four UTF-8 cases with data verification off ran entirely in JavaScript and have blank fuel columns. Compact UTF-8 chose its dense representation on this fixture. Six cases were replayed with same-core host contention, matching all 30 available counts and the JavaScript-only path. A second run in fresh Python and Node processes produced a byte-identical 60-row CSV. [Decoder option counts and ABI calls](wasm-decoder-options.csv)

## Reproduce

Build Pages artifacts in separate release and candidate checkouts with the same Rust compiler, Binaryen and esbuild. Use `npm ci`, `npm run build` and `npm run build:site` in each tree. Set `release_site` and `candidate_site` to their respective `generated/pages` directories. Run the following in the candidate repository root on 64-bit little-endian Linux with Node 24 available. The original run used Python 3.12, Node 24.21.0 and Linux CPU 6. The harness uses the first CPU in the caller’s allowed set. [Build instructions](../patch-encode/initial.md#reproduce) · [Harness](../../emulated/wasm/pulley.py)

```sh
python3 -m venv generated/pulley-venv
generated/pulley-venv/bin/pip install 'wasmtime==38.0.0'
generated/pulley-venv/bin/python benchmarks/emulated/wasm/pulley.py \
  "$release_site" "$candidate_site" generated/pulley-counts --matrix
```

Use `--decoder-options` in place of `--matrix` to reproduce the separate decoder option CSV. The default runs the 18 focus cases. `--matrix` adds the five-codec suite with random, zero and repeated JSON inputs at 64 B, 4 KiB, 64 KiB and 1 MiB, plus the checked-in workbench source and compressed Rust license. The two UTF-8 codecs use their codec-specific automatic mask search. For those codecs the suite records one result per input. The encoder ABI supplies automatic masks only.
