// Observe the production adapter's Wasm calls while running its ordinary binary() API.
import fs from "node:fs";
import path from "node:path";
import readline from "node:readline";
import { pathToFileURL } from "node:url";

export async function loadDecoder(decoder) {
  const instantiate = WebAssembly.instantiate.bind(WebAssembly);
  let calls, prepared, kernel, staged, binary;
  WebAssembly.instantiate = async (...params) => {
    const result = await instantiate(...params);
    const original = result.instance.exports;
    const adapted = { ...original };
    for (const [name, fn] of Object.entries(original)) {
      if (typeof fn !== "function") continue;
      adapted[name] = (...args) => {
        if (calls) calls.push([name, ...args]);
        if (["decode", "decode_compact", "verify_bytes"].includes(name)) {
          if (kernel || !prepared) throw Error("Unexpected decoder call sequence");
          const { ptr, units } = prepared;
          staged = Buffer.from(new Uint8Array(original.memory.buffer, ptr, units * 2));
          kernel = { name, args, units };
        }
        const value = fn(...args);
        if (name === "input_ptr") prepared = { ptr: value, units: args[0] };
        return value;
      };
    }
    return { ...result, instance: { exports: adapted } };
  };
  try {
    ({ binary } = await import(pathToFileURL(path.resolve(decoder))));
  } finally {
    WebAssembly.instantiate = instantiate;
  }
  return (packet, expected, options) => {
    calls = [];
    prepared = undefined;
    kernel = null;
    staged = null;
    const decoded = Buffer.from(binary(packet, options));
    if (!decoded.equals(expected)) throw Error("Decoder round trip failed");
    return { calls, kernel, staged, decoded };
  };
}

if (import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  const [decoder, temporary] = process.argv.slice(2);
  const capture = await loadDecoder(decoder);
  for await (const mode of readline.createInterface({ input: process.stdin })) {
    const packet = fs.readFileSync(path.join(temporary, "packet")).toString("utf16le");
    const expected = fs.readFileSync(path.join(temporary, "input"));
    const { kernel, staged } = capture(packet, expected, { verifyData: mode, verifyFormat: true });
    if (staged) fs.writeFileSync(path.join(temporary, "staged"), staged);
    process.stdout.write(JSON.stringify(kernel) + "\n");
  }
}
