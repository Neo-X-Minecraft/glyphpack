#!/usr/bin/env bash
# One virtual run per revision. Keep the whole measured packet for an exact byte comparison.
# VALGRIND can name a locally unpacked Valgrind. Set VALGRIND_LIB for that installation.
set -euo pipefail
if [[ $# != 11 ]]; then
    echo 'Usage: profile.sh BUILD_DIR LABEL CACHE packing pattern bytes effort integrity mask output warmups' >&2
    exit 2
fi
build=$1 label=$2 cache=$3
shift 3
case "$cache" in
    primary) cache_flags=(--I1=65536,4,64 --D1=65536,4,64 --LL=4194304,8,64) ;;
    smaller) cache_flags=(--I1=32768,4,64 --D1=32768,4,64 --LL=1048576,8,64) ;;
    *) echo "Unknown cache configuration" >&2; exit 2 ;;
esac
case_key=$(IFS=-; echo "$*")
out="$build/runs/$label/$cache/$case_key"
mkdir -p "$out"
for version in base head; do
    "${VALGRIND:-valgrind}" --tool=callgrind --collect-atstart=no --toggle-collect=glyph_measured \
        --cache-sim=yes --branch-sim=yes "${cache_flags[@]}" \
        --log-file="$out/$version.log" --callgrind-out-file="$out/$version.cg" \
        "$build/$version/guest" "$@" > "$out/$version.packet"
    awk '/^events:/ { events=NF-1 } /^totals:/ { if ($2 > 0 && events == 13) ok=1 } END { exit !ok }' "$out/$version.cg"
done
cmp "$out/base.packet" "$out/head.packet"
sha256sum "$out/base.packet" | cut -d' ' -f1 > "$out/packet.sha256"
