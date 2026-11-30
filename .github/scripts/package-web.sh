#!/usr/bin/env bash
# Run from the repository root after npm run build.
set -euo pipefail

out=$(realpath -m "${1:-generated/packages}")
version=$(node -p 'require("./package.json").version')
name="glyphpack-v$version"
report="benchmarks/results/v$version/README.md"
test -s "$report"
mkdir -p "$out"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
commit=$(git rev-parse HEAD)
stamp=$(git show -s --format=%ct HEAD)
web=$temp/web
enc=$temp/encoder
bench=$temp/benchmarks
for stage in "$web" "$enc" "$bench"; do
  mkdir -p "$stage"
  cp LICENSE "$stage/"
  echo "$commit" > "$stage/COMMIT"
done

mkdir -p "$web/dist" "$web/examples" "$enc/dist" "$enc/docs/licenses"
cp -R docs "$web/"
cp README.md CHANGELOG.md "$web/"
cp docs/downloads.md "$web/START-HERE.md"
cp examples/usage*.mjs "$web/examples/"
for file in dist/*; do
  case "$file" in dist/encoder.mjs|dist/encoder.d.mts) continue ;; esac
  cp "$file" "$web/dist/"
done
cp dist/encoder.mjs dist/encoder.d.mts "$enc/dist/"
cp docs/encoder.md "$enc/README.md"
cp docs/licenses/rust-library.html.gz "$enc/docs/licenses/"

# Retain the repository layout used by the report's relative links, historical
# datasets, and the measurement harnesses (including their third-party notices).
git ls-files --cached --others --exclude-standard -z -- benchmarks \
  | tar -cf - --null -T - | tar -xf - -C "$bench"
mkdir -p "$bench/docs/licenses"
cp docs/licenses/rust-library.html.gz "$bench/docs/licenses/"
cp docs/third-party.md "$bench/docs/"
printf '# GlyphPack %s benchmarks\n\n[Read the release comparison](%s).\n' "$version" "$report" > "$bench/README.md"

archive() {
  local stage=$1 output=$2
  (
    cd "$stage"
    # Normalizing member order and modification times makes repeated ZIPs
    # identical for this commit. Write fresh archives even if out already exists.
    export TZ=UTC LC_ALL=C
    find . -type f -exec touch -d "@$stamp" {} +
    find . -type f -printf '%P\n' | sort | zip -X -9 -q "$temp/$output" -@
  )
  unzip -tq "$temp/$output" > /dev/null
  mv "$temp/$output" "$out/$output"
}
archive "$web" "$name-web.zip"
archive "$enc" "$name-encoder.zip"
archive "$bench" "$name-benchmarks.zip"

# Import the public encoder and decoder from separate, unpacked release ZIPs.
mkdir -p "$temp/check/web" "$temp/check/encoder"
unzip -q "$out/$name-web.zip" -d "$temp/check/web"
unzip -q "$out/$name-encoder.zip" -d "$temp/check/encoder"
node --input-type=module - "$temp/check" <<'JS'
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { pathToFileURL } from 'node:url';
import { gunzipSync } from 'node:zlib';
const base = pathToFileURL(process.argv[2] + '/');
const { encode } = await import(new URL('encoder/dist/encoder.mjs', base));
const { binary } = await import(new URL('web/dist/full.min.mjs', base));
const bytes = Uint8Array.from({ length: 257 }, (_, i) => i);
for (const packing of ['pair', 'ans', 'windows', 'utf8', 'utf8-compact']) {
  for (const integrity of ['none', 'fast', 'secure']) {
    const packet = encode(bytes, { packing, integrity });
    assert.deepEqual(binary(packet, { verifyData: integrity }), bytes);
  }
}
const profiles = JSON.parse(await readFile(new URL('web/dist/profiles.json', base)));
for (const [file, profile] of Object.entries(profiles)) {
  assert.equal((await readFile(new URL('web/dist/' + file, base))).length, profile.bytes);
  await readFile(new URL('web/dist/' + file.replace(/\.mjs$/, '.d.mts'), base));
}
const full = await readFile(new URL('web/dist/full.min.mjs', base), 'utf8');
const [, payload] = full.match(/"(H4sI[A-Za-z0-9+/=]+)"/);
assert.deepEqual(gunzipSync(Buffer.from(payload, 'base64')), await readFile('generated/wasm/full.wasm'));
JS
# Follow the release report's relative links inside the ZIP. Keep the raw
# measurements, linked methods and harnesses usable after a standalone download.
python3 - "$out/$name-benchmarks.zip" "$report" <<'PY'
import posixpath
import re
import sys
from urllib.parse import unquote, urlsplit
from zipfile import ZipFile

with ZipFile(sys.argv[1]) as archive:
    files = set(archive.namelist())
    pending = [sys.argv[2], "benchmarks/results/emulated/README.md"]
    visited = set()
    while pending:
        page = pending.pop()
        if page in visited:
            continue
        visited.add(page)
        for link in re.findall(r'\]\(([^)\s]+)\)', archive.read(page).decode()):
            url = urlsplit(link)
            if url.scheme or url.netloc or not url.path:
                continue
            target = posixpath.normpath(posixpath.join(posixpath.dirname(page), unquote(url.path)))
            if target not in files:
                raise SystemExit(f"Missing benchmark archive link in {page}: {link}")
            if target.endswith(".md"):
                pending.append(target)
PY
for module in default.min full.min core.min recommended.min recommended-full.min encoder; do
  cp "dist/$module.mjs" "$out/"
done
cp dist/encoder.d.mts dist/standalone.html LICENSE "$out/"
cp generated/wasm/full.wasm "$out/glyphpack-full.wasm"
cp docs/downloads.md "$out/START-HERE.md"
npm pack --ignore-scripts --pack-destination "$out"
(
  cd "$out"
  sha256sum "$name-web.zip" "$name-encoder.zip" "$name-benchmarks.zip" \
    "glyphpack-$version.tgz" default.min.mjs full.min.mjs core.min.mjs \
    recommended.min.mjs recommended-full.min.mjs encoder.mjs encoder.d.mts \
    standalone.html glyphpack-full.wasm LICENSE START-HERE.md > web-sha256.txt
  sha256sum --check --strict web-sha256.txt
)
