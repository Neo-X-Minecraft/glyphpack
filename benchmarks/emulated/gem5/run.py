"""Run and compare two fresh gem5 processes per workload and revision."""
import argparse
import csv
import hashlib
import os
from pathlib import Path
import re
import subprocess

CASES = [("pair", "random", "auto"), ("pair", "zero", "auto"), ("ans", "json", "0")]
FIELDS = {
    "model_ticks_ps": "simTicks",
    "cycles": "system.cpu.numCycles",
    "instructions": "simInsts",
    "micro_ops": "simOps",
    "branch_mispredictions": "system.cpu.commit.branchMispredicts",
    "l1i_demand_accesses": "system.cpu.icache.demandAccesses::total",
    "l1i_demand_misses": "system.cpu.icache.demandMisses::total",
    "icache_stall_cycles": "system.cpu.fetchStats0.icacheStallCycles",
    "l1d_demand_accesses": "system.cpu.dcache.demandAccesses::total",
    "l1d_demand_misses": "system.cpu.dcache.demandMisses::total",
    "l2_demand_accesses": "system.l2.demandAccesses::total",
    "l2_demand_misses": "system.l2.demandMisses::total",
    "dram_read_bursts": "system.mem.dram.readBursts",
    "dram_write_bursts": "system.mem.dram.writeBursts",
}
DRIVER = Path(__file__).resolve().with_name("system.py")

def simulate(build, phase, revision, prefix):
    for codec, pattern, mask in CASES:
        run = build / phase / f"{codec}-{pattern}" / revision
        run.mkdir(parents=True, exist_ok=True)
        command = [*prefix, os.environ.get("GEM5", "gem5.opt"), "-d", str(run),
                   str(DRIVER), str(build / revision / "guest"), str(run / "packet"),
                   codec, pattern, "4096", "sampled", "secure", mask, "owned", "2"]
        with (run / "stdout").open("w") as output, (run / "stderr").open("w") as errors:
            subprocess.run(command, stdout=output, stderr=errors, check=True)

def read_result(run):
    # gem5 also emits statistics on process exit. Only the explicit first dump
    # follows workend before the guest writes its packet and exits.
    stats, end, _ = (run / "stats.txt").read_text().partition("---------- End Simulation Statistics")
    if not end:
        raise ValueError(f"Incomplete statistics in {run}")
    counters = {parts[0]: parts[1] for line in stats.splitlines()
                if len(parts := line.partition("#")[0].split()) == 2}
    guest_stats = {key: value for key, value in counters.items() if not key.startswith("host")}
    values = {name: int(counters[key]) for name, key in FIELDS.items()}
    (elapsed,) = re.findall(r"^ROI ticks (\d+)$", (run / "stdout").read_text(), re.M)
    assert int(counters["simFreq"]) == 10**12
    assert int(elapsed) == values["model_ticks_ps"] == 500 * values["cycles"]
    return values, (run / "packet").read_bytes(), guest_stats

def verify(build):
    rows = []
    for codec, pattern, mask in CASES:
        expected = None
        for revision in ["base", "head"]:
            path = Path(f"{codec}-{pattern}", revision)
            first = read_result(build / "first" / path)
            assert first == read_result(build / "repeat" / path), path
            values, packet, _ = first
            assert packet and (expected is None or packet == expected), path
            expected = packet
            rows.append(dict(packing=codec, pattern=pattern, bytes=4096, mask=mask, effort="sampled",
                             integrity="secure", revision={"base":"v1.0.1", "head":"candidate"}[revision],
                             output_bytes=len(packet), output_sha256=hashlib.sha256(packet).hexdigest(),
                             **values))
    with (build / "gem5.csv").open("w", newline="") as output:
        writer = csv.DictWriter(output, rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("--verify-only", action="store_true")
    parser.add_argument("--repeat-cpus", nargs=2, metavar=("RELEASE_CPU", "CANDIDATE_CPU"),
                        help="Pin each repeat and a competing process to the named host CPU")
    args = parser.parse_args()
    build = args.build.resolve()
    if not args.verify_only:
        for i, revision in enumerate(["base", "head"]):
            simulate(build, "first", revision, [])
            if args.repeat_cpus:
                prefix = ["taskset", "-c", args.repeat_cpus[i]]
                load = subprocess.Popen([*prefix, "yes"], stdout=subprocess.DEVNULL)
                try:
                    simulate(build, "repeat", revision, prefix)
                    assert load.poll() is None
                finally:
                    load.terminate()
                    load.wait()
            else:
                simulate(build, "repeat", revision, [])
    verify(build)
