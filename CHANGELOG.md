# Release notes

## 1.1.0 — 2026-11-30

- The new `glyphpack/encoder` npm export and standalone `encoder.mjs` expose
  the Rust/Wasm encoder for all five packings. The default import remains a
  decoder. All 1.x packet formats are compatible.
- The release includes separate encoder, decoder and benchmark downloads,
  plus static Linux CLIs for x86_64 and AArch64. The comparison report includes
  Chromium timings, raw samples, deterministic counters and size tradeoffs.
  [Benchmark report](https://github.com/Neo-X-Minecraft/glyphpack/blob/v1.1.0/benchmarks/results/v1.1.0/README.md)

- Pair encoding writes two symbol pairs per eight input bytes and skips
  complete phase cycles in repeated-word prefixes. The browser encoder can
  score all 256 masks together during large searches and identify exact
  minima on aligned inputs. Mask choices and packet bytes match 1.0.1.

- The AArch64 encoder shares a 128 KiB mask lookup across calls that need to
  score all masks. Short aligned inputs can settle the winning mask directly.
- Pair decoding writes groups of four pairs and expands repeated wide words in
  bulk. Format checks, integrity trailers and partial final words retain their
  original behavior. Compiled decoder profiles omit redundant dispatch checks.
- The UTF-8 writer emits eight symbols at a time and stores the frozen wide
  alphabet as offsets, reducing the size of the embedded browser encoder. Long
  periodic prefixes copy whole encoded cycles before writing the remaining suffix.
- UTF-8 encoding scores all 256 masks together on the bounded sample and
  scores the finalists in groups of eight symbols. Both UTF-8 packings retain
  the released packet bytes and tie order. Repeated byte patterns can skip
  whole scoring cycles, including when a different suffix follows.
- Compact encoding writes its terminal state into the output header and skips
  the alternate packet when its exact length already exceeds or ties the
  guarded dense packet. ANS and Windows use their fixed radix during encoding.
- Native UTF-8 byte output can write directly into a reusable buffer, including
  a buffer that previously held arbitrary binary data.
- Native and workbench encoders hash messages of up to 64 bytes with one
  BLAKE3 root compression.
- SIMD BLAKE3 processes a final group of four complete chunks in parallel.
  Secure decoding benefits most at exact multiples of 4 KiB.
- The HTML injector copies ordinary text in spans and checks compact script
  prefixes without allocating a lowercase copy of the packet. Multi-marker
  templates check for matches only at bytes that can start a marker.

## 1.0.1 — 2026-11-29

- The CLI reports a second encode input, ignored options alongside `build --all`,
  and inject templates missing `__PAYLOAD__` before writing output.
- The injector accepts UTF-8 and UTF-16LE payload files with a byte order mark
  and preserves the document charset when a UTF-8 template starts with one.
- The workbench file picker includes all native payload extensions. Unchecked
  UTF-8 files keep their exact text through import and standalone export.
  A text preview ending inside a multibyte character now shows the complete
  characters that fit. The browser encoder rejects unknown codec names.
- The npm package includes the three runnable examples. Benchmark links in
  packaged documentation point to the archived measurements.

## 1.0.0 — 2026-11-18

A clean format/API baseline and overhaul. All earlier payload compatibility is
dropped: no predecessor readers/emitters, legacy flags, implicit dispatch or
frozen executable copies. Historical measurements remain as data only.

- Five current packings: pair, ANS, Windows-1252, fast and compact UTF-8.
- Compact uses finite-state Wasm ANS, approximately 11.81% random-data overhead
  and millisecond-per-MiB decode; fast representation is chosen when smaller.
- Strict format and BLAKE3 defaults; optional XXH32 or no integrity verification.
- Selectable build subsets, lazy warm-up and optional pair lookup optimization.
- Owned output, unconditional allocation/state bounds, Chrome 109+ and file:// HTML.
- Compact guard checks avoid string rewrites for ordinary packets. Native Zopfli
  shrinks embedded Wasm without adding browser code; repeated build probes and
  small-asset compression are cached.
- Rust native tools, JS/Wasm browser paths, TypeScript declarations, 0BSD licensing.
- npm decoder exports, tested installed-package declarations, runnable examples
  for all 60 full-build combinations, and a build/runtime configuration guide.

Future compatibility considers released formats only. Unreleased experiments
never create reader obligations.
