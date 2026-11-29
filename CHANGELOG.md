# Release notes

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
