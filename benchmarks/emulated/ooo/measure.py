"""Retired instruction/cycle boundaries. Native calls check bytes only."""
import argparse
import csv
import hashlib
import os
import re
import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

CODECS = ["pair", "ans", "windows", "utf8", "utf8-compact", "blake3"]
PATTERNS = ["random", "json", "zero", "cycling"]


def guest_command(row):
    return [
        str(CODECS.index(row["packing"])), str(int(row["mask"] == "0")),
        str(int(row["effort"] == "exact")), str(PATTERNS.index(row["pattern"])),
        str(row["bytes"]),
    ]


def run_sim(work, config, program, args, cpu=None):
    cmd = ["sim-build/src/tools/simeng/simeng", config, program, *args]
    if cpu is not None:
        cmd = ["taskset", "-c", str(cpu), *cmd]
    proc = subprocess.run(cmd, cwd=work, capture_output=True, check=True)
    log = proc.stdout.decode()
    marks = re.findall(r"^GP_MARK (\d+) (\d+) (\d+)$", log, re.MULTILINE)
    if [mark[0] for mark in marks] != ["98304", "98312"] or "terminating with exit code 0" not in log:
        raise ValueError(f"Guest did not complete {cmd}\n{log}")
    cycles = int(marks[1][1]) - int(marks[0][1])
    retired = int(marks[1][2]) - int(marks[0][2])
    return cycles, retired, proc.stderr


def exact_ns(cycles):
    whole, tenths = divmod(cycles * 4, 10)
    return f"{whole}.{tenths}"


def measure(work, row, contended_cpu):
    args = guest_command(row)
    latency = int(row["l1_cycles"])
    config = "thunderx2.yaml" if latency == 4 else f"thunderx2-{latency}.yaml"
    packets = []
    counts = {}
    for revision in ("release", "current"):
        program = f"./{row['layout']}_{revision}"
        normal = [f"./guest_{revision}", *args]
        reference = subprocess.run(normal, cwd=work, capture_output=True, check=True).stderr
        first = run_sim(work, config, program, args)
        second = run_sim(work, config, program, args, contended_cpu)
        if first != second:
            raise ValueError(f"Simulator runs disagree for {row} on {revision}")
        cycles, retired, packet = first
        if not packet or packet != reference:
            raise ValueError(f"Guest and native packets differ for {row} on {revision}")
        packets.append(packet)
        counts[f"{revision}_cycles"] = cycles
        counts[f"{revision}_retired"] = retired
        counts[f"{revision}_ns"] = exact_ns(cycles)
    if packets[0] != packets[1]:
        raise ValueError(f"Revisions produced different packets for {row}")
    return {**row, "tries": 2, **counts, "output_bytes": len(packets[0]),
            "output_sha256": hashlib.sha256(packets[0]).hexdigest()}


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("work", type=Path)
    parser.add_argument("cases", type=Path)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--contended-cpu", type=int)
    args = parser.parse_args()
    with args.cases.open() as src:
        cases = list(csv.DictReader(src))
    competitor = None
    try:
        if args.contended_cpu is not None:
            if args.contended_cpu not in os.sched_getaffinity(0):
                raise ValueError("Requested CPU is outside the process affinity mask")
            competitor = subprocess.Popen(["taskset", "-c", str(args.contended_cpu), "yes"],
                                          stdout=subprocess.DEVNULL)
        with ThreadPoolExecutor(args.jobs) as pool:
            samples = list(pool.map(lambda row: measure(args.work, row, args.contended_cpu), cases))
        if competitor is not None and competitor.poll() is not None:
            raise RuntimeError("Competing process exited during the controls")
    finally:
        if competitor is not None:
            competitor.terminate()
            competitor.wait()
    with args.output.open("w", newline="") as out:
        writer = csv.DictWriter(out, list(samples[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(samples)
