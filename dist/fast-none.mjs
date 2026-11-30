// wasm-runtime.js
var littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : status === 1 ? "Invalid payload character" : status === 3 ? "Invalid payload header" : status === 4 ? "Invalid payload padding" : status === 5 ? "Required payload integrity mode missing" : status === 6 ? "Payload checksum mismatch" : "Wasm decoder failure"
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

// options.js
function selectFormat(value = !0) {
  if (value !== !0 && value !== !1) throw Error("Unsupported format verification option");
  return value;
}
function selectData(value = "fast") {
  if (value === "fast") return 1;
  if (value === "none" || value === !1) return 0;
  throw Error("Unsupported data verification mode");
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
function binary(text, options = {}) {
  let verifyFormat = selectFormat(options.verifyFormat), dataKind = selectData(options.verifyData);
  return runWasm(api, text, verifyFormat, dataKind, !1);
}
export {
  binary,
  warmup
};
