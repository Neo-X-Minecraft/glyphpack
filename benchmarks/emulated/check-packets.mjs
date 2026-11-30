// Check that independent profilers measured the same packet for matching cases.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const [stream, results = fileURLToPath(new URL('../results/emulated', import.meta.url))] = process.argv.slice(2);
if (!stream) throw Error('Pass the QEMU packets.bin from a completed boot');
const packets = readFileSync(stream);
const cases = new Map();
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const patterns = { json: 'text', cycling: 'sequential', source: 'workbench-source', gzip: 'compressed-license' };
const efforts = { fast: 'sampled', full: 'exact', auto: 'sampled' };
const key = (codec, pattern, bytes, mask, effort) =>
  [codec, patterns[pattern] ?? pattern, bytes, mask, efforts[effort] ?? effort].join(',');

function table(name) {
  // These profiler CSVs have scalar, comma-free fields.
  const [header, ...lines] = readFileSync(resolve(results, name), 'utf8').trim().split(/\r?\n/);
  const fields = header.split(',');
  return lines.map(line => {
    const values = line.split(',');
    assert.equal(values.length, fields.length, name);
    return Object.fromEntries(fields.map((field, i) => [field, values[i]]));
  });
}

let offset = 0;
for (const row of table('qemu.csv')) {
  const bytes = Number(row.encoded_bytes);
  assert(Number.isSafeInteger(bytes) && bytes > 0 && offset + bytes <= packets.length);
  const packet = packets.subarray(offset, offset + bytes);
  offset += bytes;
  const id = key(row.codec, row.pattern, row.bytes, row.mask, row.effort);
  assert(!cases.has(id), id);
  let units = packet;
  if (row.codec === 'windows') {
    // Match the HTML parser's NUL replacement before comparing browser strings.
    const text = new TextDecoder('windows-1252').decode(packet).replaceAll('\0', '\uFFFD');
    units = Buffer.from(text, 'utf16le');
  } else if (row.codec.startsWith('utf8')) {
    const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(packet);
    units = Buffer.from(text, 'utf16le');
  }
  cases.set(id, { native: digest(packet), utf16: digest(units) });
}
assert.equal(offset, packets.length, 'Unused bytes in guest packet stream');

// Coverage differs between simulators. Check every common input, including each
// warm-up policy or layout that was measured more than once.
for (const [file, representation] of [
  ['cache-events.csv', 'native'], ['ooo.csv', 'native'], ['gem5.csv', 'native'],
  ['wasm-encode.csv', 'utf16'],
]) {
  let matched = 0;
  for (const row of table(file)) {
    if (row.integrity && row.integrity !== 'secure') continue;
    const id = key(row.codec ?? row.packing, row.pattern, row.bytes ?? row.input_bytes,
      row.mask ?? 'auto', row.effort);
    const reference = cases.get(id);
    if (!reference) continue;
    assert.equal(row.packet_sha256 ?? row.output_sha256 ?? row.packet_sha256_utf16le,
      reference[representation], `${file} / ${id}`);
    matched++;
  }
  assert(matched > 0, `No common cases in ${file}`);
  console.log(`${file}: ${matched} matching packet records`);
}
