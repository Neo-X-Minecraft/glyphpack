#!/usr/bin/env bash
# Build both versions, run two fresh virtual machines, and compare every byte.
set -euo pipefail
driver=$(cd "$(dirname "$0")" && pwd)
repo=$(cd "$driver/../../.." && pwd)
build=$(realpath -m "${1:-$repo/generated/emulated/qemu}")
target=aarch64-unknown-linux-gnu
cc=${AARCH64_CC:-aarch64-linux-gnu-gcc}
ar=$("$cc" -print-prog-name=ar)
ld=$("$cc" -print-prog-name=ld)
nm=$("$cc" -print-prog-name=nm)
objdump=$("$cc" -print-prog-name=objdump)
qemu=${QEMU:-qemu-system-aarch64}
mkdir -p "$build"/{release,first,repeat}
cd "$build"
git -C "$repo" archive v1.0.1 src | tar -xf - -C release
flags=(--edition=2021 --target "$target" -C opt-level=3 -C panic=abort -C codegen-units=1 -C relocation-model=static)
rustc "${flags[@]}" --crate-type=rlib --crate-name gp_previous release/src/lib.rs -o libgp_previous.rlib
rustc "${flags[@]}" --crate-type=rlib --crate-name gp_candidate "$repo/src/lib.rs" -o libgp_candidate.rlib
rustc "${flags[@]}" --crate-type=staticlib --crate-name guest "$driver/guest.rs" \
    --extern gp_previous=libgp_previous.rlib --extern gp_candidate=libgp_candidate.rlib -o libguest.a
"$cc" -c "$driver/start.S" -o start.o
"$ar" x "$("$cc" -print-file-name=libc.a)" memcpy_generic.o memset_generic.o memcmp.o
bindings=(--defsym=memcpy=__memcpy_generic --defsym=memmove=__memmove_generic --defsym=memset=__memset_generic)
# Panic, unwinding and Linux futex fallback stop the guest if called. The single
# core warms Rust's OnceLocks before measurement and requires no Linux services.
"$nm" libguest.a > guest-symbols.txt 2>/dev/null
mapfile -t panic_syms < <(awk '$2 == "T" && $3 ~ /rust_begin_unwind$|__rust_alloc_error_handler$/ {print $3}' guest-symbols.txt)
for symbol in "${panic_syms[@]}" rust_eh_personality _Unwind_Resume syscall __errno_location; do
    bindings+=("--defsym=$symbol=unsupported")
done
"$ld" --gc-sections --no-warn-rwx-segments -T "$driver/layout.ld" -o guest.elf start.o libguest.a \
    memcpy_generic.o memset_generic.o memcmp.o "${bindings[@]}" "$("$cc" -print-libgcc-file-name)"
"$objdump" -dC guest.elf > guest.dis
{
    (cd "$repo" && find src -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum) > candidate-sources.sha256
    sha256sum candidate-sources.sha256
    (cd "$repo" && sha256sum site/app.mjs docs/licenses/rust-library.html.gz)
    git -C "$repo" rev-parse 'v1.0.1^{commit}'
    rustc -vV
    "$ld" --version | head -1
    "$qemu" --version | head -1
    sha256sum guest.elf
} > versions.txt
machine=("$qemu" -machine virt,virtualization=off,secure=off -cpu cortex-a57,cntfrq=1000000000
    -accel tcg,thread=single -icount shift=0,align=off,sleep=off -m 128M -smp 1
    -nodefaults -nographic -monitor none -serial stdio -semihosting-config enable=on,target=native -kernel "$build/guest.elf")
(cd first && "${machine[@]}" > guest.log)
prefix=()
if [[ -n ${CONTENDED_CPU:-} ]]; then
    prefix=(taskset -c "$CONTENDED_CPU")
    "${prefix[@]}" yes >/dev/null &
    competitor=$!
    trap 'kill "$competitor" 2>/dev/null || true; wait "$competitor" 2>/dev/null || true' EXIT
fi
(cd repeat && "${prefix[@]}" "${machine[@]}" > guest.log)
if [[ -n ${CONTENDED_CPU:-} ]]; then
    kill -0 "$competitor"
    kill "$competitor"
    wait "$competitor" || true
    trap - EXIT
fi
cmp first/guest.log repeat/guest.log
cmp first/packets.bin repeat/packets.bin
if [[ ${INJECT_STALLS:-0} == 1 ]]; then
    mkdir -p stalled
    (cd stalled && node "$driver/stall.mjs" "${machine[@]}" > guest.log)
    cmp first/guest.log stalled/guest.log
    cmp first/packets.bin stalled/packets.bin
fi
test "$(tail -1 first/guest.log)" = PASS
test "$(wc -l < first/guest.log)" -eq 185
sed '1d;$d' first/guest.log > qemu.csv
sha256sum first/packets.bin qemu.csv >> versions.txt
echo "$build/qemu.csv"
