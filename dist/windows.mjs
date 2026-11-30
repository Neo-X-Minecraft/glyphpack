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
  if (text.charCodeAt(0) !== 12) throw failure(9);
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
  if (codecs === void 0 && (codecs = ["windows"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "windows") throw failure(9);
    let bit = 4;
    if (typeof (memoryHeavy ? memoryHeavy[i] : !1) != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit;
  }
  warmWasm(api, mask, 0);
}
function binary(text) {
  return runWasm(api, text, !0, 2, !1);
}
export {
  binary,
  warmup
};
