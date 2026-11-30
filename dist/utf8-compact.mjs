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

// compact-guards.mjs
var special = /<(?:\/?script|!--|\x01\x01\x01)/i;
function unprotect(text, verifyFormat) {
  if (!special.test(text)) return text;
  if (/<(?!(?:\x01\x01\x01)(?:\/?script|!--|\x01\x01\x01))(?:\x01\x01\x01|\/?script|!--)/i.test(text))
    throw Error("Invalid payload padding");
  return text.replace(/<\x01\x01\x01/g, "<");
}

// compact-ans.mjs
var digits = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
function runAns(api2, text, verifyFormat, dataKind) {
  let raw = unprotect(text, verifyFormat);
  if (raw.length < 15 || raw.slice(2, 5) !== "~c2")
    throw Error("Invalid UTF-8 header");
  let a = digits.indexOf(raw[5]), b = digits.indexOf(raw[6]);
  if (a < 0 || b < 0 || b > 3) throw Error("Invalid UTF-8 header");
  let start = 7, length = 0, power = 1, d;
  do {
    if (start >= raw.length || power > 1073741824) throw failure(2);
    if (d = digits.indexOf(raw[start++]), d < 0) throw Error("Invalid UTF-8 header");
    length += (d & 31) * power, power *= 32;
  } while (d & 32);
  if (!Number.isSafeInteger(length) || length > 1073741824) throw failure(2);
  if (power > 32 && !(d & 31)) throw Error("Invalid UTF-8 header");
  let state = 0, multiplier = 1;
  for (let i = 0; i < 7; i++) {
    if (start >= raw.length) throw failure(2);
    let value = digits.indexOf(raw[start++]);
    if (value < 0) throw Error("Invalid UTF-8 header");
    state += value * multiplier, multiplier *= 64;
  }
  let count = raw.length - start;
  if (state >= 2 ** 38 || length > count * 3) throw failure(2);
  trailerLength(raw.charCodeAt(1) - 48, length, dataKind);
  let pointer = api2.input_ptr(count);
  if (!pointer && count) throw failure(8);
  let view = new DataView(api2.memory.buffer, pointer, count * 2);
  for (let i = 0; i < count; i++)
    view.setUint16(i * 2, raw.charCodeAt(start + i), !0);
  let status = api2.decode_compact(
    length,
    state >>> 0,
    Math.floor(state / 4294967296),
    a | b << 6,
    raw.charCodeAt(1) - 48,
    dataKind,
    +verifyFormat
  );
  if (status) throw failure(status);
  return copyOutput(api2);
}

// utf8-model.mjs
var digits2 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_", forbidden = [0, 10, 13, 34, 38, 92], ranges = `\xC0-!\u0272\x90$!#"$!!$#!#!!!4!\u0100'\xC6!F"R"#N!!!"!"!);$&1*+!!N50!\x85(!&""!$@"!!>=y+!.K)'#"`, table;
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
  let a = digits2.indexOf(text[offset + 3]), b = digits2.indexOf(text[offset + 4]);
  if (a < 0 || b < 0 || b > 3) throw Error("Invalid UTF-8 header");
  let start = offset + 5, length = 0, power = 1, digit;
  do {
    if (start >= text.length || power > 1073741824)
      throw Error("Invalid payload length");
    if (digit = digits2.indexOf(text[start++]), digit < 0) throw Error("Invalid UTF-8 header");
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

// utf8-compact.js
function warmCompact() {
  warmup();
}
function runCompact(api2, text, verifyFormat, dataKind) {
  if (text.length < 8) throw failure(2);
  if (text.slice(2, 5) === "~c2")
    return runAns(api2, text, verifyFormat, dataKind);
  let kind = text.charCodeAt(1) - 48, payload = text.slice(2);
  if (!payload.startsWith("~u2")) throw Error("Unsupported payload format");
  let raw = unprotect(payload, verifyFormat), header = prepare(raw), trailer = trailerLength(kind, header.length, dataKind);
  return verifyStored(
    api2,
    unpack(raw, header, verifyFormat),
    trailer,
    dataKind
  );
}

// decoder.js
var api = await loadWasm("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");
function warmup2(codecs, memoryHeavy) {
  if (codecs === void 0 && (codecs = ["utf8-compact"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0;
  for (let i = 0; i < codecs.length; i++) {
    if (codecs[i] !== "utf8-compact") throw failure(9);
    let bit = 16;
    if (typeof (memoryHeavy ? memoryHeavy[i] : !1) != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit;
  }
  warmWasm(api, 0, 0), mask & 16 && warmCompact();
}
function binary(text) {
  if (text.length < 2) throw failure(2);
  if (text.charCodeAt(0) === 14) return runCompact(api, text, !0, 2);
  throw failure(9);
}
export {
  binary,
  warmup2 as warmup
};
