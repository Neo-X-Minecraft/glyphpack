#!/usr/bin/env bash
# Link the already-built release and candidate libraries into ROI-marked guests.
set -euo pipefail
repo=$(cd "$(dirname "$0")/../../.." && pwd)
build=$(realpath -m "${1:-$repo/generated/emulated/gem5}")
libs=$(realpath "${2:-$repo/generated/emulated}")
mkdir -p "$build"/{base,head}
python3 - "$repo/benchmarks/emulated/encode.rs" "$build/guest.rs" <<'PY'
import sys
from pathlib import Path
source = Path(sys.argv[1]).read_text()
call = "    glyph_measured(&data, &opts, reuse, &mut out);"
if source.count(call) != 1:
    raise SystemExit("Expected exactly one measured call in the benchmark harness")
def marker(op):
    return '    unsafe { core::arch::asm!(".inst 0xff' + op + '0110", in("x0") 0u64, in("x1") 0u64); }'
Path(sys.argv[2]).write_text(source.replace(call, "\n".join((marker("5a"), call, marker("5b")))))
PY
# Rust embeds source locations in the ELF. Retain the recorded virtual filename
# across checkouts so that a longer build path cannot move code or data.
recorded=/root/workspace/glyphpack/generated/direct-machine/gem5/guest.rs
for revision in base head; do
    rustc --edition=2021 --target aarch64-unknown-linux-gnu -Copt-level=3 -Ccodegen-units=1 \
        -Ctarget-cpu=cortex-a76 -Ctarget-feature=+crt-static,-rcpc -Crelocation-model=static -Cpanic=abort -Clto=thin \
        --remap-path-prefix="$build/guest.rs=$recorded" --crate-name guest "$build/guest.rs" --extern gp="$libs/$revision/libgp.rlib" -o "$build/$revision/guest"
done
