// wasm-runtime.js
var littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : "Wasm decoder failure"
  );
}
function warmWasm(api2, codecs, heavy) {
  let status = api2.warmup(codecs, heavy);
  if (status) throw failure(status);
}
function runWasm(api2, text, verifyFormat, dataKind, memoryHeavy) {
  let length = text.length;
  if (length < 2) throw failure(2);
  if (text.charCodeAt(0) !== 9) throw failure(9);
  let pointer = api2.input_ptr(length);
  if (pointer === 0 && length) throw failure(8);
  if (littleEndian) {
    let input = new Uint16Array(api2.memory.buffer, pointer, length);
    for (let i = 0; i < length; i++) input[i] = text.charCodeAt(i);
  } else {
    let input = new DataView(api2.memory.buffer, pointer, length * 2);
    for (let i = 0; i < length; i++)
      input.setUint16(i * 2, text.charCodeAt(i), !0);
  }
  let status = api2.decode(+verifyFormat, dataKind, +memoryHeavy);
  if (status) throw failure(status);
  return copyOutput(api2);
}
function copyOutput(api2) {
  let stored = api2.stored_len(), end = api2.payload_len(), bytes = new Uint8Array(stored);
  return bytes.set(new Uint8Array(api2.memory.buffer, api2.output_ptr(), stored)), end === stored ? bytes : bytes.subarray(0, end);
}

// loader.js
async function loadWasm(payload) {
  if (typeof WebAssembly > "u") throw Error("WebAssembly is required");
  if (typeof DecompressionStream > "u") throw Error("DecompressionStream is required");
  let compressed;
  if (Uint8Array.fromBase64) compressed = Uint8Array.fromBase64(payload);
  else {
    let text = atob(payload);
    compressed = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) compressed[i] = text.charCodeAt(i);
  }
  let bytes = await new Response(new Blob([compressed]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer();
  return (await WebAssembly.instantiate(bytes)).instance.exports;
}

// decoder.js
var api = await loadWasm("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");
function warmup(codecs, memoryHeavy) {
  if (codecs === void 0 && (codecs = ["pair"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0, heavy = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "pair") throw failure(9);
    let bit = 1, flag = memoryHeavy ? memoryHeavy[i] : !1;
    if (typeof flag != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit, flag && bit === 1 && (heavy = 1);
  }
  warmWasm(api, mask, heavy);
}
function binary(text) {
  return runWasm(api, text, !1, 0, !1);
}
export {
  binary,
  warmup
};
