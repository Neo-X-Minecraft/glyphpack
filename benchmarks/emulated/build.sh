#!/usr/bin/env bash
# Run from the root of the candidate repository with rustc on PATH.
set -euo pipefail
out=${1:-generated/emulated}
mkdir -p "$out"/{base,head,tag}
git archive v1.0.1 src | tar -x -C "$out/tag"
git rev-parse 'v1.0.1^{commit}' > "$out/tag-commit"
rustc -vV > "$out/compiler.txt"
find src -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > "$out/candidate-sources.sha256"
sha256sum "$out/candidate-sources.sha256" benchmarks/emulated/encode.rs site/app.mjs docs/licenses/rust-library.html.gz > "$out/inputs.sha256"
flags=(--edition=2021 --target aarch64-unknown-linux-gnu -Copt-level=3 -Ccodegen-units=1 -Ctarget-cpu=cortex-a76 -Ctarget-feature=+crt-static,-rcpc -Crelocation-model=static -Cpanic=abort)
for version in base head; do
    source_root=.
    if [[ $version == base ]]; then source_root="$out/tag"; fi
    rustc "${flags[@]}" -Cembed-bitcode=yes --crate-name gp --crate-type rlib --remap-path-prefix="$(realpath "$source_root")=/glyph" \
        "$source_root/src/lib.rs" -o "$out/$version/libgp.rlib"
    rustc "${flags[@]}" -Clto=thin --crate-name guest \
        benchmarks/emulated/encode.rs --extern gp="$out/$version/libgp.rlib" -o "$out/$version/guest"
    readelf -h "$out/$version/guest" | rg 'Type:|Machine:' > "$out/$version/elf.txt"
    nm "$out/$version/guest" | rg ' T glyph_measured$' >> "$out/$version/elf.txt"
done
sha256sum "$out"/{base,head}/guest > "$out/binaries.sha256"
