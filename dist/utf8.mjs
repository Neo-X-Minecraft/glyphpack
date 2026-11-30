// wasm-runtime.js
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : status === 1 ? "Invalid payload character" : status === 3 ? "Invalid payload header" : status === 4 ? "Invalid payload padding" : status === 5 ? "Required payload integrity mode missing" : status === 7 ? "Payload digest mismatch" : "Wasm decoder failure"
  );
}
function warmWasm(api2, codecs, heavy) {
  let status = api2.warmup(codecs, heavy);
  if (status) throw failure(status);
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

// utf8-model.mjs
var digits = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", forbidden = [0, 10, 13, 34, 38, 92], ranges = `\xC0-!\u0272\x90$!#"$!!$#!#!!!4!\u0100'\xC6!F"R"#N!!!"!"!);$&1*+!!N50!\x85(!&""!$@"!!>=y+!.K)'#"`, table;
function warmup() {
  if (table) return;
  table = new Int16Array(2048).fill(-1);
  for (let c = 1; c < 128; c++)
    forbidden.includes(c) || (table[c] = c << 8 | c);
  let ordinal = 0, end = 0;
  for (let i = 0; i < ranges.length; i += 2) {
    let begin = end + ranges.charCodeAt(i) - 32;
    end = begin + ranges.charCodeAt(i + 1) - 32;
    for (let c = begin; c < end && ordinal < 1536; c++, ordinal++)
      table[c] = forbidden[ordinal >>> 8] << 8 | ordinal & 255;
  }
}
function prepare(text, offset = 0) {
  if (text.length - offset < 6 || text.slice(offset, offset + 3) !== "~u2")
    throw Error("Invalid UTF-8 header");
  let a = digits.indexOf(text[offset + 3]), b = digits.indexOf(text[offset + 4]);
  if (a < 0 || b < 0 || b > 3) throw Error("Invalid UTF-8 header");
  let start = offset + 5, length = 0, power = 1, digit;
  do {
    if (start >= text.length || power > 1073741824)
      throw Error("Invalid payload length");
    if (digit = digits.indexOf(text[start++]), digit < 0) throw Error("Invalid UTF-8 header");
    length += (digit & 31) * power, power *= 32;
  } while (digit & 32);
  if (!Number.isSafeInteger(length) || length > 1073741824 || length > Math.floor((text.length - start) * 15 / 8))
    throw Error("Invalid payload length");
  if (power > 32 && !(digit & 31)) throw Error("Invalid UTF-8 header");
  return warmup(), { table, mask: a | b << 6, length, start };
}
function finish(valid, at, bits, length, last, width, body) {
  if (valid < 0) throw Error("Invalid payload character");
  let padding = at * 8 + bits - length * 8;
  if (padding < 0) throw Error("Invalid payload length");
  if (body && padding >= width || last & (1 << padding) - 1)
    throw Error("Invalid payload padding");
}

// utf8-unpack.mjs
function unpack(text, { table: table2, mask, length, start }, verifyFormat) {
  let out = new Uint8Array(length), end = text.length, pos = start, at = 0, carry = 0, valid = 0, c = 0, entry = 0, data = 0;
  for (; pos + 8 <= end && at + 15 <= length; )
    c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, c >= 128 && (out[at++] = data >>> 7 ^ mask), carry = data & 127, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 1 | data >>> 14) ^ mask, c >= 128 && (out[at++] = data >>> 6 ^ mask), carry = data & 63, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 2 | data >>> 13) ^ mask, c >= 128 && (out[at++] = data >>> 5 ^ mask), carry = data & 31, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 3 | data >>> 12) ^ mask, c >= 128 && (out[at++] = data >>> 4 ^ mask), carry = data & 15, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 4 | data >>> 11) ^ mask, c >= 128 && (out[at++] = data >>> 3 ^ mask), carry = data & 7, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 5 | data >>> 10) ^ mask, c >= 128 && (out[at++] = data >>> 2 ^ mask), carry = data & 3, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 6 | data >>> 9) ^ mask, c >= 128 && (out[at++] = data >>> 1 ^ mask), carry = data & 1, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 7 | data >>> 8) ^ mask, c >= 128 && (out[at++] = data ^ mask);
  let step = 0;
  for (; pos < end; )
    c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, step && (at < length && (out[at] = (carry << step | data >>> 15 - step) ^ mask), at++), c >= 128 && (at < length && (out[at] = data >>> 7 - step ^ mask), at++), carry = data & (1 << 7 - step) - 1, step = step + 1 & 7;
  return finish(
    valid,
    at,
    -(end - start) & 7,
    length,
    data,
    c < 128 ? 7 : 15,
    end > start
  ), out;
}

// stored.js
function trailerLength(kind, length, dataKind) {
  if (kind < 0 || kind > 2) throw Error("Invalid payload header");
  let trailer = kind === 1 ? 4 : kind === 2 ? 32 : 0;
  if (length < trailer) throw failure(2);
  if (dataKind !== 0 && kind !== dataKind)
    throw failure(5);
  return trailer;
}
function verifyStored(api2, bytes, trailer, dataKind) {
  if (dataKind !== 0) {
    let pointer = api2.input_ptr(Math.ceil(bytes.length / 2));
    if (!pointer && bytes.length) throw failure(8);
    new Uint8Array(api2.memory.buffer, pointer, bytes.length).set(bytes);
    let status = api2.verify_bytes(bytes.length, dataKind);
    if (status) throw failure(status);
  }
  return trailer ? bytes.subarray(0, bytes.length - trailer) : bytes;
}

// utf8.js
function runUtf8(api2, text, verifyFormat, dataKind) {
  if (text.length < 8) throw failure(2);
  let kind = text.charCodeAt(1) - 48, header = prepare(text, 2), trailer = trailerLength(kind, header.length, dataKind), bytes = unpack(text, header, verifyFormat);
  return verifyStored(api2, bytes, trailer, dataKind);
}

// decoder.js
var api = await loadWasm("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");
function warmup2(codecs, memoryHeavy) {
  if (codecs === void 0 && (codecs = ["utf8"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "utf8") throw failure(9);
    let bit = 8;
    if (typeof (memoryHeavy ? memoryHeavy[i] : !1) != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit;
  }
  warmWasm(api, 0, 0), mask & 8 && warmup();
}
function binary(text) {
  if (text.length < 2) throw failure(2);
  if (text.charCodeAt(0) === 11) return runUtf8(api, text, !0, 2);
  throw failure(9);
}
export {
  binary,
  warmup2 as warmup
};
