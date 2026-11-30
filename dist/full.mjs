// wasm-runtime.js
var littleEndian = new Uint8Array(new Uint16Array([1]).buffer)[0] === 1;
function failure(status) {
  return status === 8 ? RangeError("Wasm decoder memory allocation failed") : Error(
    status === 2 ? "Invalid payload length" : status === 9 ? "Unsupported payload codec" : status === 10 ? "Unsupported memory optimization option" : status === 1 ? "Invalid payload character" : status === 3 ? "Invalid payload header" : status === 4 ? "Invalid payload padding" : status === 5 ? "Required payload integrity mode missing" : status === 6 ? "Payload checksum mismatch" : status === 7 ? "Payload digest mismatch" : "Wasm decoder failure"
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
  if (!(first === 9 || first === 10 || first === 12)) throw failure(9);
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
  let check = verifyFormat, out = new Uint8Array(length), end = text.length, pos = start, at = 0, carry = 0, valid = 0, c = 0, entry = 0, data = 0;
  for (; pos + 8 <= end && at + 15 <= length; )
    c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, c >= 128 && (out[at++] = data >>> 7 ^ mask), carry = data & 127, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 1 | data >>> 14) ^ mask, c >= 128 && (out[at++] = data >>> 6 ^ mask), carry = data & 63, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 2 | data >>> 13) ^ mask, c >= 128 && (out[at++] = data >>> 5 ^ mask), carry = data & 31, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 3 | data >>> 12) ^ mask, c >= 128 && (out[at++] = data >>> 4 ^ mask), carry = data & 15, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 4 | data >>> 11) ^ mask, c >= 128 && (out[at++] = data >>> 3 ^ mask), carry = data & 7, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 5 | data >>> 10) ^ mask, c >= 128 && (out[at++] = data >>> 2 ^ mask), carry = data & 3, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 6 | data >>> 9) ^ mask, c >= 128 && (out[at++] = data >>> 1 ^ mask), carry = data & 1, c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, out[at++] = (carry << 7 | data >>> 8) ^ mask, c >= 128 && (out[at++] = data ^ mask);
  let step = 0;
  for (; pos < end; )
    c = text.charCodeAt(pos++), entry = table2[c] ?? -1, valid |= entry, data = entry, step && (at < length && (out[at] = (carry << step | data >>> 15 - step) ^ mask), at++), c >= 128 && (at < length && (out[at] = data >>> 7 - step ^ mask), at++), carry = data & (1 << 7 - step) - 1, step = step + 1 & 7;
  if (check)
    finish(
      valid,
      at,
      -(end - start) & 7,
      length,
      data,
      c < 128 ? 7 : 15,
      end > start
    );
  else if (at * 8 + (-(end - start) & 7) < length * 8)
    throw Error("Invalid payload length");
  return out;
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

// compact-guards.mjs
var special = /<(?:\/?script|!--|\x01\x01\x01)/i;
function unprotect(text, verifyFormat) {
  if (verifyFormat) {
    if (!special.test(text)) return text;
    if (/<(?!(?:\x01\x01\x01)(?:\/?script|!--|\x01\x01\x01))(?:\x01\x01\x01|\/?script|!--)/i.test(text))
      throw Error("Invalid payload padding");
  }
  return text.replace(/<\x01\x01\x01/g, "<");
}

// compact-ans.mjs
var digits2 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
function runAns(api2, text, verifyFormat, dataKind) {
  let raw = unprotect(text, verifyFormat);
  if (raw.length < 15 || raw.slice(2, 5) !== "~c2")
    throw Error("Invalid UTF-8 header");
  let a = digits2.indexOf(raw[5]), b = digits2.indexOf(raw[6]);
  if (a < 0 || b < 0 || b > 3) throw Error("Invalid UTF-8 header");
  let start = 7, length = 0, power = 1, d;
  do {
    if (start >= raw.length || power > 1073741824) throw failure(2);
    if (d = digits2.indexOf(raw[start++]), d < 0) throw Error("Invalid UTF-8 header");
    length += (d & 31) * power, power *= 32;
  } while (d & 32);
  if (!Number.isSafeInteger(length) || length > 1073741824) throw failure(2);
  if (power > 32 && !(d & 31)) throw Error("Invalid UTF-8 header");
  let state = 0, multiplier = 1;
  for (let i = 0; i < 7; i++) {
    if (start >= raw.length) throw failure(2);
    let value = digits2.indexOf(raw[start++]);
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

// memory-options.js
function selectMemory(value = !1) {
  if (value !== !0 && value !== !1) throw failure(10);
  return value;
}

// options.js
function selectFormat(value = !0) {
  if (value !== !0 && value !== !1) throw Error("Unsupported format verification option");
  return value;
}
function selectData(value = "secure") {
  if (value === "secure" || value === !0) return 2;
  if (value === "fast") return 1;
  if (value === "none" || value === !1) return 0;
  throw Error("Unsupported data verification mode");
}

// decoder.js
var api = await loadWasm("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");
function warmup2(codecs, memoryHeavy) {
  if (codecs === void 0 && (codecs = ["pair"]), !Array.isArray(codecs)) throw TypeError("Expected an array of payload codecs");
  if (memoryHeavy !== void 0) {
    if (!Array.isArray(memoryHeavy)) throw TypeError("Expected an array of memory flags");
    if (memoryHeavy.length !== codecs.length) throw Error("Warm-up lists must have the same length");
  }
  let mask = 0, heavy = 0;
  for (let i = 0; i < codecs.length; i++) {
    let codec = codecs[i], bit = codec === "pair" ? 1 : codec === "ans" ? 2 : codec === "windows" ? 4 : codec === "utf8" ? 8 : codec === "utf8-compact" ? 16 : 0;
    if (!bit) throw failure(9);
    let flag = memoryHeavy ? memoryHeavy[i] : !1;
    if (typeof flag != "boolean") throw TypeError("Expected boolean memory flags");
    mask |= bit, flag && bit === 1 && (heavy = 1);
  }
  warmWasm(api, mask & 7, heavy), mask & 8 && warmup(), mask & 16 && warmCompact();
}
function binary(text, options = {}) {
  let verifyFormat = selectFormat(options.verifyFormat), dataKind = selectData(options.verifyData), memoryHeavy = selectMemory(options.memoryHeavy);
  if (text.length < 2) throw failure(2);
  let tag = text.charCodeAt(0);
  return tag === 11 ? runUtf8(api, text, verifyFormat, dataKind) : tag === 14 ? runCompact(api, text, verifyFormat, dataKind) : runWasm(api, text, verifyFormat, dataKind, memoryHeavy);
}
export {
  binary,
  warmup2 as warmup
};
