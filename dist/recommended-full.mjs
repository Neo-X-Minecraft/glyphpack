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
  let first = text.charCodeAt(0);
  if (!(first === 9 || first === 10)) throw failure(9);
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
    let codec = codecs[i], bit = codec === "pair" ? 1 : codec === "ans" ? 2 : 0;
    if (!bit) throw failure(9);
    let flag = memoryHeavy ? memoryHeavy[i] : !1;
    if (typeof flag != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit, flag && bit === 1 && (heavy = 1);
  }
  warmWasm(api, mask, heavy);
}
function binary(text) {
  return runWasm(api, text, !0, 2, !1);
}
export {
  binary,
  warmup
};
