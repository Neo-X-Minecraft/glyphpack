#!/usr/bin/env bash
# Build first with build.sh. Use one allowed CPU for the explicit contention control.
set -euo pipefail
build=${1:-generated/emulated}
core=${2:?Provide the host CPU number for the contention test}
workers=${JOBS:-2}
cases=benchmarks/emulated/cases.txt
profile=benchmarks/emulated/profile.sh
rg -v '^#' "$cases" | xargs -P "$workers" -n8 "$profile" "$build" first primary
rg -v '^#' "$cases" | tac | xargs -P "$workers" -n8 "$profile" "$build" repeat primary
rg -v '^#' "$cases" | xargs -P "$workers" -n8 "$profile" "$build" capacity smaller
rg '^(pair random 64 |pair random 4096 sampled secure auto|ans json 4096 |utf8 gzip |windows zero 65536 )' "$cases" > "$build/controls.txt"
taskset -c "$core" xargs -n8 "$profile" "$build" control primary < "$build/controls.txt"
taskset -c "$core" sh -c 'while :; do :; done' &
competitor=$!
trap 'kill "$competitor" 2>/dev/null || true; wait "$competitor" 2>/dev/null || true' EXIT
cat "/proc/$competitor/stat" > "$build/stressor-start.txt"
taskset -c "$core" xargs -n8 "$profile" "$build" contended primary < "$build/controls.txt"
cat "/proc/$competitor/stat" > "$build/stressor-finish.txt"
# An exited or unscheduled competitor would make this a false contention control.
awk -v core="$core" 'NR==1 { ticks=$14+$15 } NR==2 { exit !($14+$15 > ticks && $39==core) }' \
    "$build/stressor-start.txt" "$build/stressor-finish.txt"
