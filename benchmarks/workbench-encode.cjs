// 0BSD, NeoX. Compare complete workbench encodes in paired browser processes.
// Usage: node benchmarks/workbench-encode.cjs before.mjs after.mjs results.json [before-host.mjs [after-host.mjs]]
const fs = require("node:fs");
const path = require("node:path");
const { createHash } = require("node:crypto");
const { chromium } = require("playwright");

const defaultHost = path.join(__dirname, "../site/encoder-host.mjs");
const [before, after, output, beforeHost = defaultHost, afterHost = defaultHost] = process.argv.slice(2);
if (!output) throw Error("Expected two workbench encoder modules and an output JSON path");
const effort = process.env.ENCODE_EFFORT || "fast";
if (effort !== "fast" && effort !== "full") throw Error("Expected fast or full encoding effort");
const moduleURL = file => "data:text/javascript;base64," + fs.readFileSync(file).toString("base64");
// Distinct module identities give same-build A/A controls independent Wasm arenas.
const sources = [before, after].map((file, i) => moduleURL(file) + "#build-" + i);
const hosts = [beforeHost, afterHost].map(moduleURL);
const decoder = moduleURL(path.join(__dirname, "../dist/full.min.mjs"));
const fixtures = ["site/app.mjs", "docs/licenses/rust-library.html.gz"].map((file, i) => ({
  pattern: ["workbench-source", "compressed-license"][i],
  bytes: fs.readFileSync(path.join(__dirname, "..", file)).toString("base64"),
}));
// The short suite independently repeats the two previously observed pair
// regressions and covers late-winning, random, and constant inputs.
const suite = process.env.ENCODE_SUITE || "all";
if (!["all", "pair", "utf8", "release"].includes(suite)) throw Error("Expected all, pair, utf8 or release benchmark suite");
const runs = 5;

(async () => {
  let version;
  const records = [];
  for (let run = 0; run < runs; run++) {
    const browser = await chromium.launch({
      executablePath: process.env.CHROMIUM_BIN || "/usr/bin/chromium",
      args: ["--no-sandbox"],
    });
    try {
      version = browser.version();
      const page = await browser.newPage();
      records.push(...await page.evaluate(async ({ sources, hosts, decoder, fixtures, run, exact, suite }) => {
        const encoders = await Promise.all(hosts.slice(0, suite === "release" ? 1 : 2).map(async url => (await import(url)).encode));
        const { binary } = await import(decoder);
        const modules = [];
        for (const i of (run % 2 ? [1, 0] : [0, 1])) {
          const exports = await import(sources[i]);
          modules[i] = suite === "release" && i === 1 ? exports.encode : exports.api;
        }
        const rows = [];
        const inputs = fixtures.map(({ pattern, bytes }) => [
          pattern, Uint8Array.from(atob(bytes), c => c.charCodeAt(0)),
        ]);
        const sizes = suite === "all" ? [64, 4096, 65536, 1048576] : suite === "release" ? [4096, 65536] : [65536, 1048576];
        if (suite === "pair" || suite === "release") inputs.length = 0;
        for (const size of sizes) {
          const patterns = suite === "release" ? (size === 4096 ? ["random"] : ["text"]) : suite !== "pair" ? ["random", "zero", "text"]
            : size === 65536 ? ["random", "zero", "sequential", "ff"] : ["random"];
          for (const pattern of patterns) {
            const data = new Uint8Array(size);
            const line = new TextEncoder().encode('{"event":"sensor","ok":true,"id":127}\n');
            let seed = 42;
            for (let i = 0; i < size; i++) {
              seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
              switch (pattern) {
                case "random": data[i] = seed >>> 24; break;
                case "sequential": data[i] = i; break;
                case "ff": data[i] = 255; break;
                case "text": data[i] = line[i % line.length]; break;
              }
            }
            inputs.push([pattern, data]);
          }
        }
        for (const [pattern, data] of inputs) {
          const size = data.length;
          for (const codec of suite === "all" || suite === "release" ? ["pair", "ans", "windows", "utf8", "utf8-compact"] : [suite]) {
            const options = { packing: codec, effort: exact ? "full" : "fast", integrity: "secure" };
            const call = suite === "release"
              ? i => i === 1 ? modules[1](data, options) : encoders[0](modules[0], data, 2, exact, codec)
              : i => encoders[i](modules[i], data, 2, exact, codec);
            const packet = call(0);
            if (packet !== call(1)) throw Error("Encoder output differs for " + [size, pattern, codec]);
            const bytes = binary(packet);
            if (bytes.length !== size || bytes.some((b, i) => b !== data[i])) throw Error("Round trip failed");
            // Calibrate with real work even when a single call is shorter
            // than the browser's clock resolution. Warm both implementations.
            for (let k = 0; k < 3; k++) { call(run % 2); call(1 - run % 2); }
            let reps = 1;
            for (;;) {
              // A scheduling pause during calibration can make a tiny batch appear
              // long enough. Require three trials to cross the elapsed-time target.
              let shortest = Infinity;
              for (let trial = 0; trial < 3; trial++) {
                const start = performance.now();
                for (let k = 0; k < reps; k++) { call(0); call(1); }
                shortest = Math.min(shortest, performance.now() - start);
              }
              if (shortest >= (suite === "utf8" ? 32 : 16) || reps >= 16384) break;
              reps *= 2;
            }
            const batches = [[], []];
            let consumed = 0;
            for (let round = 0; round < 7; round++) {
              // Reverse the order within each round, and swap the leading build next round.
              for (const index of [0, 1, 1, 0]) {
                const version = (round + index + run) % 2;
                const start = performance.now();
                for (let i = 0; i < reps; i++) consumed += call(version).length;
                batches[version].push((performance.now() - start) / reps);
              }
            }
            if (consumed !== (batches[0].length + batches[1].length) * reps * packet.length) throw Error("Unstable packet length");
            rows.push({ run, size, pattern, codec, reps, batches });
          }
        }
        return rows;
      }, { sources, hosts, decoder, fixtures, run, suite, exact: effort === "full" }));
    } finally {
      await browser.close();
    }
  }
  function fingerprint(file) {
    const bytes = fs.readFileSync(file);
    return { bytes: bytes.length, sha256: createHash("sha256").update(bytes).digest("hex") };
  }
  fs.writeFileSync(output, JSON.stringify({
    version, modules: [before, after].map(fingerprint), hosts: (suite === "release" ? [beforeHost] : [beforeHost, afterHost]).map(fingerprint),
    verification: "secure", suite, effort, records,
  }) + "\n");
})().catch(err => { console.error(err); process.exitCode = 1; });
