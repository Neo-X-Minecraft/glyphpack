# GlyphPack 1.1.0 encoder

`encode(bytes, options?)` returns a packet string. Import the encoder once in a
browser module or Node.js 20+. The ES module contains its Wasm implementation,
initializes it during import and encodes synchronously afterward.

```js
import { encode } from "glyphpack/encoder";
import { binary } from "glyphpack/full";

const bytes = Uint8Array.of(0, 128, 255);
const packet = encode(bytes, { packing: "utf8", integrity: "secure" });
const decoded = binary(packet);
```

For the encoder ZIP, import `{ encode }` from `"./dist/encoder.mjs"`. The direct
release download uses the same module. Keep the adjacent `encoder.d.mts` for
TypeScript. A browser can import the module over HTTP or HTTPS. The workbench
can export self-contained pages that open directly from disk.

| Option | Accepted values | Default |
| --- | --- | --- |
| `packing` | `pair`, `ans`, `windows`, `utf8`, `utf8-compact` | `pair` |
| `integrity` | `secure` (BLAKE3), `fast` (XXH32), `none` | `secure` |
| `effort` | `full` or `fast` automatic mask search for Pair, ANS and Windows | `full` |

The encoder reads the supplied `Uint8Array` view, including its byte offset and
length. Use `{ verifyData: "fast" }` or `{ verifyData: "none" }` with the full
decoder to read packets written with the corresponding integrity setting.
Keep the resulting string intact, including its first character. The native CLI
can write packets in their intended document encoding and inject them into HTML.
[CLI guide](https://github.com/Neo-X-Minecraft/glyphpack/blob/v1.1.0/docs/cli.md) · [Workbench](https://neo-x-minecraft.github.io/glyphpack/)
