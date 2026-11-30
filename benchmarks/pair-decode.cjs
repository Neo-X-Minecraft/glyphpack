// 0BSD, NeoX. Compare complete pair binary() calls using shipping Pages modules.
// node benchmarks/pair-decode.cjs <encoder-site> <output.json> <before.mjs> <after.mjs> [...]
const fs = require("node:fs");
const path = require("node:path");
const { createHash } = require("node:crypto");
const { pathToFileURL } = require("node:url");
const { chromium } = require("playwright");

const [site, output, ...files] = process.argv.slice(2);
if (files.length < 2) throw Error("Expected encoder site, output file, and at least two decoder modules");
const small = process.env.PAIR_DECODE_SMALL === "1";
const runs = small ? 7 : 5;
const rounds = small ? 7 : 4;
const source = file => fs.readFileSync(file);
const sha = bytes => createHash("sha256").update(bytes).digest("hex");
const browserPath = process.env.CHROMIUM_BIN || "/usr/bin/chromium";

function input(size, pattern) {
  const bytes = Buffer.alloc(size);
  const line = Buffer.from('{"event":"sensor","ok":true,"id":127}\n');
  let seed = 42;
  for (let i = 0; i < size; i++) {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    if (pattern === "random") bytes[i] = seed >>> 24;
    else if (pattern === "text") bytes[i] = line[i % line.length];
  }
  return bytes;
}

async function benchmark() {
  const encoder = path.resolve(site, "encoder.mjs");
  const host = path.resolve(site, "encoder-host.mjs");
  const { api } = await import(pathToFileURL(encoder));
  const { encode } = await import(pathToFileURL(host));
  const payloads = [], cases = [];
  for (const size of small ? [64] : [64, 4096, 65536, 1048576]) {
    for (const pattern of size === 64 ? ["random"] : ["random", "zero", "text"]) {
      const raw = input(size, pattern);
      for (const integrity of ["none", "secure"]) {
        const text = encode(api, raw, integrity === "secure" ? 2 : 0, false, "pair");
        const packet = payloads.length;
        payloads.push({ raw: raw.toString("base64"), text: Buffer.from(text, "utf16le").toString("base64") });
        for (const heavy of [false, true]) cases.push({ pattern, size, integrity, heavy, packet });
      }
    }
  }
  const modules = files.map((file, index) => "data:text/javascript;base64," + source(file).toString("base64") + "#build-" + index);
  const result = { browser: require("./chromium.json").version, runs, rounds,
    encoder: sha(source(encoder)), host: sha(source(host)),
    modules: files.map(file => ({ file, sha256: sha(source(file)) })), records: [] };
  for (let run = 0; run < runs; run++) {
    const browser = await chromium.launch({ executablePath: browserPath,
      args: ["--no-sandbox", "--js-flags=--no-liftoff --no-wasm-lazy-compilation"] });
    try {
      if (browser.version() !== result.browser) throw Error("Unexpected Chromium version");
      const page = await browser.newPage();
      const rows = await page.evaluate(async ({ modules, cases, payloads, run, rounds, small }) => {
        const count = modules.length, decoders = [];
        for (let k = 0; k < count; k++) {
          const i = (run + (run % 2 ? -k : k) + count) % count;
          decoders[i] = (await import(modules[i])).binary;
        }
        const utf16 = new TextDecoder("utf-16le", { ignoreBOM: true });
        const prepared = payloads.map(p => ({ raw: Uint8Array.fromBase64(p.raw),
          text: utf16.decode(Uint8Array.fromBase64(p.text)) }));
        const rows = [];
        for (let index = 0; index < cases.length; index++) {
          const c = cases[(index + run * 11) % cases.length];
          const { raw, text } = prepared[c.packet];
          const options = { verifyFormat: true, verifyData: c.integrity, memoryHeavy: c.heavy };
          function verify(i) {
            const out = decoders[i](text, options);
            if (out.length !== raw.length || out.some((b, k) => b !== raw[k])) throw Error("Round trip failed");
          }
          for (let i = 0; i < count; i++) {
            verify(i);
            decoders[i](text, options);
            decoders[i](text, options);
          }
          let reps = Math.max(1, Math.ceil(262144 / c.size));
          for (;;) {
            const start = performance.now();
            for (let k = 0; k < reps; k++) decoders[run % count](text, options);
            if (performance.now() - start >= (small ? 16 : 5) || reps >= 65536) break;
            reps *= 2;
          }
          const samples = decoders.map(() => []);
          let consumed = 0;
          for (let round = 0; round < rounds; round++) {
            const order = decoders.map((_, i) => (run + round + i) % count);
            for (const id of [...order, ...order.toReversed()]) {
              const start = performance.now();
              for (let k = 0; k < reps; k++) consumed += decoders[id](text, options).byteLength;
              samples[id].push((performance.now() - start) / reps);
            }
          }
          if (consumed !== c.size * reps * count * rounds * 2) throw Error("Decoded size changed");
          for (let i = 0; i < count; i++) verify(i);
          rows.push({ ...c, run, reps, samples });
        }
        return rows;
      }, { modules, cases, payloads, run, rounds, small });
      result.records.push(...rows);
    } finally {
      await browser.close();
    }
  }
  fs.writeFileSync(output, JSON.stringify(result) + "\n");
}
benchmark().catch(error => { console.error(error); process.exitCode = 1; });
