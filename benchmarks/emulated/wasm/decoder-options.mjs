// The Python parent meters the shipped WebAssembly modules under Pulley.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { loadDecoder } from "./capture-decoder.mjs";

const [release, candidate, output] = process.argv.slice(2);
const replies = readline.createInterface({ input: process.stdin })[Symbol.asyncIterator]();
async function measure(name, args, units, bytes) {
  process.stdout.write(JSON.stringify({ name, args, units, bytes: bytes.toString("base64") }) + "\n");
  const line = await replies.next();
  if (line.done) throw Error("Pulley measurement process stopped");
  const result = JSON.parse(line.value);
  return { counts: result.counts, bytes: Buffer.from(result.bytes, "base64") };
}

const sha256 = bytes => createHash("sha256").update(bytes).digest("hex");
const raw = Buffer.alloc(4096);
let seed = 42;
for (let i = 0; i < raw.length; i++) {
  seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
  raw[i] = seed >>> 24;
}
const adapters = [];
for (const site of [release, candidate]) {
  adapters.push(await loadDecoder(path.join(site, "lib/full.min.mjs")));
}
async function decode(packet, options) {
  const [a, b] = adapters.map(adapter => adapter(packet.toString("utf16le"), raw, options));
  assert.deepEqual(a, b); // Every ABI call and argument, staged bytes and decoded output.
  if (!a.kernel) {
    assert.deepEqual(a.calls, []);
    return { boundary: "JS-only", calls: [], staged: "", counts: [[], []] };
  }
  const { name, args, units } = a.kernel;
  const result = await measure(name, args, units, a.staged);
  if (name !== "verify_bytes") assert.deepEqual(result.bytes, raw);
  return { boundary: name, calls: a.calls, staged: sha256(a.staged), counts: result.counts };
}

const codecs = ["pair", "ans", "windows", "utf8", "utf8-compact"];
const modes = ["none", "fast", "secure"];
const rows = [];
for (const [packing, codec] of codecs.entries()) {
  for (const [integrity, verifyData] of modes.entries()) {
    const { bytes: packet } = await measure("encode", [integrity, 0, packing], raw.length, raw);
    for (const verifyFormat of [false, true]) {
      for (const memoryHeavy of [false, true]) {
        const options = { verifyFormat, verifyData, memoryHeavy };
        const observed = await decode(packet, options);
        rows.push({ codec, options, packet, observed, repeated: false });
      }
    }
  }
}

const busy = spawn(process.execPath, ["-e", 'require("node:fs").writeSync(1,"ready\\n"); while (true) {}'],
  { stdio: ["ignore", "pipe", "inherit"] });
const stopped = new Promise(resolve => busy.once("exit", resolve));
try {
  for await (const response of readline.createInterface({ input: busy.stdout })) {
    assert.equal(response, "ready");
    break;
  }
  const affinity = pid => fs.readFileSync(`/proc/${pid}/status`, "utf8").match(/^Cpus_allowed_list:\s*(\S+)/m)[1];
  assert.match(affinity(process.pid), /^\d+$/);
  assert.equal(affinity(busy.pid), affinity(process.pid));
  // One control for each codec plus UTF-8 without a Wasm call.
  for (const i of [11, 17, 26, 36, 46, 59]) {
    const row = rows[i];
    assert.deepEqual(await decode(row.packet, row.options), row.observed);
    assert.equal(busy.exitCode, null);
    row.repeated = true;
  }
} finally {
  busy.kill();
  await stopped;
}

const fields = ["codec", "input_bytes", "verify_format", "verify_data", "memory_heavy",
  "decoder_export", "abi_calls_and_args", "input_and_decoded_sha256", "packet_sha256_utf16le",
  "staged_sha256", "release_first", "release_second", "release_third",
  "candidate_first", "candidate_second", "candidate_third", "contention_repeat"];
const contents = [fields];
for (const { codec, options, packet, observed, repeated } of rows) {
  const [a, b] = observed.counts;
  contents.push([codec, raw.length, options.verifyFormat, options.verifyData, options.memoryHeavy,
    observed.boundary, JSON.stringify(observed.calls), sha256(raw), sha256(packet), observed.staged,
    a[0], a[1], a[2], b[0], b[1], b[2], repeated ? "matched" : ""]);
}
const escape = value => {
  const text = String(value ?? "");
  return /[,"\n]/.test(text) ? '"' + text.replaceAll('"', '""') + '"' : text;
};
fs.writeFileSync(path.join(output, "wasm-decoder-options.csv"),
  contents.map(row => row.map(escape).join(",") + "\n").join(""));
process.stdin.destroy();
