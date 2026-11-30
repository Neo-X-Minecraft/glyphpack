# GlyphPack 1.1.0 downloads

Install `npm install glyphpack@1.1.0` for the browser encoder, independent
decoder profiles and TypeScript declarations. Import `glyphpack/encoder` to
encode and `glyphpack/full` to decode every packing. The default
`glyphpack` import decodes Pair with strict format and BLAKE3 verification.

| Download on the release page | Contents |
| --- | --- |
| `glyphpack-v1.1.0-encoder.zip` | Standalone browser encoder, declarations, example usage and licenses |
| `glyphpack-v1.1.0-web.zip` | Browser decoder profiles, declarations, examples, documentation and offline HTML |
| `glyphpack-v1.1.0-benchmarks.zip` | Comparison report, per-workload CSVs, raw timing samples and benchmark methods |
| `glyphpack-v1.1.0-x86_64-unknown-linux-musl.tar.gz` | Static Linux CLI for x86_64 |
| `glyphpack-v1.1.0-aarch64-unknown-linux-musl.tar.gz` | Static Linux CLI for AArch64 |
| `glyphpack-1.1.0.tgz` | Installable npm archive |
| `SHA256SUMS` | SHA-256 digest for each release asset |

The release also offers individual encoder and decoder modules, encoder declarations,
the full decoder's raw Wasm for direct ABI users, and `standalone.html` for a demo
that opens directly from disk. When importing a module, its loader handles the
embedded Wasm automatically. [All downloads](https://github.com/Neo-X-Minecraft/glyphpack/releases/tag/v1.1.0)

The `recommended-full` decoder handles Pair and ANS with strict checks. The
`full` decoder handles all five packings and runtime policies. Single-codec
profiles, a minimal Pair decoder and the raw UTF-8 transport are in the web ZIP.
[Configuration](https://github.com/Neo-X-Minecraft/glyphpack/blob/v1.1.0/docs/configuration.md) · [Encoder API](https://github.com/Neo-X-Minecraft/glyphpack/blob/v1.1.0/docs/encoder.md) · [Comparison report](https://github.com/Neo-X-Minecraft/glyphpack/blob/v1.1.0/benchmarks/results/v1.1.0/README.md)
