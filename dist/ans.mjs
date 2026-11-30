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
  if (text.charCodeAt(0) !== 10) throw failure(9);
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
  if (codecs === void 0 && (codecs = ["ans"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "ans") throw failure(9);
    let bit = 2;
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
