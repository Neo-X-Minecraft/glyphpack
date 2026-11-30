// wasm-runtime.js
var littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : status === 1 ? "Invalid payload character" : status === 3 ? "Invalid payload header" : status === 4 ? "Invalid payload padding" : status === 5 ? "Required payload integrity mode missing" : status === 7 ? "Payload digest mismatch" : "Wasm decoder failure"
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
  return runWasm(api, text, !0, 2, !0);
}
export {
  binary,
  warmup
};
