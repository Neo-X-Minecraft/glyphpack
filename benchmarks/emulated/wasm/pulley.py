"""Count Wasmtime 38 fuel for the actual Pages Wasm exports under Pulley64.

Run with Python + wasmtime==38.0.0, Node 24+ on PATH, from the repository root.
python3 pulley.py RELEASE_SITE CANDIDATE_SITE OUTPUT [--matrix | --decoder-options]
Pass --candidate-hashes ENCODER_SHA256 DECODER_SHA256 to pin a new candidate.
"""
import argparse
import base64
import csv
import gzip
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import wasmtime as wasm
from wasmtime import _bindings as ffi

CODECS = ["pair", "ans", "windows", "utf8", "utf8-compact"]
INTEGRITY = ["none", "fast", "secure"]
SITES = ["v1.0.1", "candidate"]
MODULES = ["encoder.mjs", "lib/full.min.mjs"]
# These wrapper fingerprints also appear in the v1.0.1/candidate archive manifest.
WRAPPERS = [
    ["7fccf64fb535b75df5dc3675d1e6e1f453c44f42f1506b4a60e4fc2c74af609d",
     "56b803d9fba2424be5e3b363d80692184996eac9395ee02ffcedbf2fd2a2f194"],
    ["40ea5355aae2d0882aa86a11fd618ac2081f83ff58fd9052a99d9cbd87a505c0",
     "050872402c05aa731f7b27afca91c320b2fdd67791e1ee2133ee7d9cfe22552b"],
]
TARGET = b"pulley64-unknown-unknown-elf"
FUEL = 1 << 60


def digest(data):
    return hashlib.sha256(data).hexdigest()


def make_engine():
    if importlib.metadata.version("wasmtime") != "38.0.0":
        raise ValueError("Use wasmtime==38.0.0")
    cfg = wasm.Config()
    cfg.consume_fuel = True
    cfg.parallel_compilation = False
    cfg.cranelift_opt_level = "speed"
    error = ffi.wasmtime_config_target_set(cfg.ptr(), b"pulley64")
    if error:
        raise wasm.WasmtimeError._from_ptr(error)
    engine = wasm.Engine(cfg)
    controls = wasm.Module(engine, """(module
        (memory 2)
        (func (export "constant") (result i32) i32.const 7)
        (func (export "copy") (param i32)
            i32.const 0 i32.const 65536 local.get 0 memory.copy))""")
    store = wasm.Store(engine)
    api = wasm.Instance(store, controls, []).exports(store)
    store.set_fuel(100)
    assert api["constant"](store) == 7 and store.get_fuel() == 98
    for length in [0, 65536]:
        store.set_fuel(100)
        api["copy"](store, length)
        assert store.get_fuel() == 95
    return engine


def modules(engine, sites, fingerprints=WRAPPERS):
    artifacts = {}
    compiled = []
    for version, directory in enumerate(sites):
        pair = []
        for i, name in enumerate(MODULES):
            source = (directory / name).read_bytes()
            assert digest(source) == fingerprints[version][i], f"Unexpected artifact: {directory / name}"
            [embedded] = re.findall(rb'"(H4sI[A-Za-z0-9+/=]+)"', source)
            raw = gzip.decompress(base64.b64decode(embedded, validate=True))
            mod = wasm.Module(engine, raw)
            image = bytes(mod.serialize())
            assert TARGET in image
            assert not mod.imports
            artifacts[f"{SITES[version]}/{name}"] = {
                "wrapper_size": len(source), "wrapper_sha256": digest(source), "wasm_size": len(raw),
                "wasm_sha256": digest(raw), "pulley_image_size": len(image),
                "pulley_image_sha256": digest(image), "image_target": TARGET.decode(),
                "exports": [e.name for e in mod.exports],
            }
            pair.append(mod)
        compiled.append(pair)
    return compiled, artifacts


def fixtures():
    data = {
        ("workbench-source", 23852): Path("site/app.mjs").read_bytes(),
        ("compressed-license", 41888): Path("docs/licenses/rust-library.html.gz").read_bytes(),
    }
    for size in [64, 4096, 4097, 8192, 65536, 1048576]:
        gen = bytearray()
        seed = 42
        line = b'{"event":"sensor","ok":true,"id":127}\n'
        for _ in range(size):
            seed = (seed * 1664525 + 1013904223) & 0xffffffff
            gen.append(seed >> 24)
        data["random", size] = bytes(gen)
        data["text", size] = (line * (1 + size // len(line)))[:size]
        data["zero", size] = bytes(size)
        data["sequential", size] = (bytes(range(256)) * (1 + size // 256))[:size]
        data["ff", size] = bytes([255]) * size
    assert all(len(b) == size for (_, size), b in data.items())
    return data


def cases(matrix):
    # Start with the published near-tie, earlier pair regressions, and five packings.
    rows = [
        ("ans", "text", 65536, "full", "secure"),
        ("pair", "zero", 65536, "fast", "secure"),
        ("pair", "random", 1048576, "fast", "secure"),
        ("windows", "compressed-license", 41888, "full", "secure"),
        ("utf8", "compressed-license", 41888, "auto", "secure"),
        ("utf8-compact", "random", 1048576, "auto", "secure"),
        ("pair", "random", 64, "fast", "secure"),
        ("ans", "text", 4096, "fast", "secure"),
        ("pair", "sequential", 65536, "full", "secure"),
        ("pair", "ff", 65536, "fast", "secure"),
        ("pair", "random", 1048576, "full", "secure"),
        ("utf8", "text", 1048576, "auto", "secure"),
    ]
    for size in [4096, 4097, 8192, 1048576]:
        rows.append(("pair", "sequential", size, "fast", "secure"))
    for integrity in ["none", "fast"]:
        rows.append(("pair", "random", 1048576, "fast", integrity))
    if matrix:
        inputs = [(pat, s) for s in [64, 4096, 65536, 1048576] for pat in ["random", "zero", "text"]]
        for pattern, size in [("workbench-source", 23852), ("compressed-license", 41888)] + inputs:
            for codec in CODECS:
                efforts = ["auto"] if codec.startswith("utf8") else ["fast", "full"]
                for effort in efforts:
                    rows.append((codec, pattern, size, effort, "secure"))
    return list(dict.fromkeys(rows))


def prepared(engine, module, data, units):
    store = wasm.Store(engine)
    store.set_fuel(FUEL)
    api = wasm.Instance(store, module, []).exports(store)
    offset = api["input_ptr"](store, units)
    assert not data or offset != 0
    assert api["memory"].write(store, data, offset) == len(data)
    return store, api


def run_export(engine, module, data, units, name, args):
    store, api = prepared(engine, module, data, units)
    counts = []
    outputs = []
    for _ in range(3):
        store.set_fuel(FUEL)
        status = api[name](store, *args)
        counts.append(FUEL - store.get_fuel())
        assert status == 0, (name, args, status)
        if name == "verify_bytes":
            outputs.append(b"")
        else:
            offset = api["output_ptr"](store)
            length = (api["output_len"](store) * 2 if name == "encode" else api["payload_len"](store))
            outputs.append(bytes(api["memory"].read(store, offset, offset + length)))
    assert outputs[0] == outputs[1] == outputs[2]
    return counts, outputs[0]


def run_case(engine, builds, decoder, temp, case, data):
    codec, pattern, size, effort, integrity = case
    encode_args = [INTEGRITY.index(integrity), int(effort == "full"), CODECS.index(codec)]
    encodings = [run_export(engine, encoder, data, size, "encode", encode_args)
                 for encoder, _ in builds]
    packet = encodings[0][1]
    assert packet == encodings[1][1], case
    (temp / "packet").write_bytes(packet)
    (temp / "input").write_bytes(data)
    decoder.stdin.write(integrity + "\n")
    decoder.stdin.flush()
    call = json.loads(decoder.stdout.readline())
    row = {"codec": codec, "pattern": pattern, "bytes": size, "effort": effort,
           "integrity": integrity, "input_sha256": digest(data), "packet_bytes_utf16le": len(packet),
           "packet_sha256_utf16le": digest(packet), "encode": [counts for counts, _ in encodings]}
    if call:
        staged = (temp / "staged").read_bytes()
        assert len(staged) == call["units"] * 2
        decoded = [run_export(engine, module, staged, call["units"], call["name"], call["args"])
                   for _, module in builds]
        if call["name"] != "verify_bytes":
            assert decoded[0][1] == decoded[1][1] == data
        row.update({"decoder_export": call["name"], "decoder_args": call["args"],
                    "decoder_input_units": call["units"], "decoder_input_sha256": digest(staged),
                    "decode": [counts for counts, _ in decoded]})
    return row


CASE_FIELDS = ["codec", "pattern", "bytes", "effort", "integrity"]
CALL_FIELDS = ["release_first", "release_second", "release_third",
               "candidate_first", "candidate_second", "candidate_third"]


def write_tables(rows, controls, output):
    for op in ["encode", "decode"]:
        with (output / f"wasm-{op}.csv").open("w", newline="") as file:
            writer = csv.writer(file, lineterminator="\n")
            context = (["input_sha256", "packet_sha256_utf16le"] if op == "encode" else
                       ["decoder_export", "decoder_args", "decoder_input_sha256"])
            writer.writerow([*CASE_FIELDS, *CALL_FIELDS, "fuel_ratio_third", *context])
            for row in rows:
                if op not in row:
                    continue
                release, candidate = row[op]
                extra = [json.dumps(row[k], separators=(",", ":")) if isinstance(row[k], list)
                         else row[k] for k in context]
                writer.writerow([*[row[k] for k in CASE_FIELDS], *release, *candidate,
                                 f"{release[2] / candidate[2]:.8f}", *extra])
    with (output / "wasm-controls.csv").open("w", newline="") as file:
        writer = csv.writer(file, lineterminator="\n")
        writer.writerow([*CASE_FIELDS, "operation", "version", "normal_first", "normal_second",
                         "normal_third", "contended_first", "contended_second", "contended_third"])
        index = {tuple(row[k] for k in CASE_FIELDS): row for row in rows}
        for control in controls:
            case = control["case"]
            original = index[tuple(case)]
            repeat = control["repeat_with_busy_contender"]
            assert repeat == original
            for op in ["encode", "decode"]:
                if op not in original:
                    continue
                name = "encode" if op == "encode" else original["decoder_export"]
                for i, version in enumerate(SITES):
                    writer.writerow([*case, name, version, *original[op][i], *repeat[op][i]])


def run_decoder_options(engine, builds, args):
    script = Path(__file__).with_name("decoder-options.mjs")
    command = ["node", str(script), str(args.release), str(args.candidate), str(args.output)]
    with subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as adapter:
        try:
            for line in adapter.stdout:
                query = json.loads(line)
                data = base64.b64decode(query["bytes"], validate=True)
                module_index = 0 if query["name"] == "encode" else 1
                measured = [run_export(engine, pair[module_index], data, query["units"],
                                       query["name"], query["args"]) for pair in builds]
                assert measured[0][1] == measured[1][1]
                result = {"counts": [counts for counts, _ in measured],
                          "bytes": base64.b64encode(measured[0][1]).decode()}
                adapter.stdin.write(json.dumps(result) + "\n")
                adapter.stdin.flush()
        finally:
            adapter.stdin.close()
        assert adapter.wait() == 0, "Decoder option matrix failed"


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for arg in ["release", "candidate", "output"]:
        p.add_argument(arg, type=Path)
    suite = p.add_mutually_exclusive_group()
    suite.add_argument("--matrix", action="store_true")
    suite.add_argument("--decoder-options", action="store_true")
    p.add_argument("--candidate-hashes", nargs=2, metavar=("ENCODER_SHA256", "DECODER_SHA256"),
                   help="Pin a different candidate encoder and full decoder for comparison with v1.0.1")
    args = p.parse_args()
    if not __debug__:
        raise SystemExit("Run with Python assertions enabled for the validation checks")
    os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
    engine = make_engine()
    builds, artifacts = modules(engine, [args.release, args.candidate],
                               [WRAPPERS[0], args.candidate_hashes or WRAPPERS[1]])
    args.output.mkdir(parents=True, exist_ok=True)
    if args.decoder_options:
        run_decoder_options(engine, builds, args)
        return
    inputs = fixtures()
    rows = []
    metadata = {"wasmtime": "38.0.0", "target": TARGET.decode(),
                "affinity": sorted(os.sched_getaffinity(0)), "opt_level": "speed",
                "release_commit": "b4fc69486017ee92590f5461cf1f6fe9557da3e5",
                "order": SITES, "module_fingerprints": artifacts, "constant_control_fuel": 2,
                "memory_copy_control_fuel": {"0_bytes": 5, "65536_bytes": 5},
                "calls_per_fresh_instance": ["first", "warm-1", "warm-2"]}
    (args.output / "metadata.json").write_text(json.dumps(metadata, indent=2) + "\n")
    sequence = cases(args.matrix)
    with tempfile.TemporaryDirectory() as tmp:
        temp = Path(tmp)
        cmd = ["node", str(Path(__file__).with_name("capture-decoder.mjs")), str(args.release / MODULES[1]), tmp]
        with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as decoder:
            try:
                for i, case in enumerate(sequence):
                    row = run_case(engine, builds, decoder, temp, case, inputs[case[1:3]])
                    rows.append(row)
                    print(f"{i + 1}/{len(sequence)}", *case, row["encode"], flush=True)
                    (args.output / "rows.json").write_text(json.dumps(rows, indent=2) + "\n")
                controls = []
                stress = [sys.executable, "-u", "-c", "print('ready')\nwhile True: pass"]
                with subprocess.Popen(stress, stdout=subprocess.PIPE, text=True) as contender:
                    try:
                        assert contender.stdout.readline().strip() == "ready"
                        assert os.sched_getaffinity(contender.pid) == os.sched_getaffinity(0)
                        for i in [0, 1, 5, 6]:
                            case = sequence[i]
                            repeated = run_case(engine, builds, decoder, temp, case, inputs[case[1:3]])
                            assert repeated == rows[i], case
                            assert contender.poll() is None
                            controls.append({"case": list(case), "repeat_with_busy_contender": repeated})
                    finally:
                        contender.terminate()
                (args.output / "controls.json").write_text(json.dumps(controls, indent=2) + "\n")
                write_tables(rows, controls, args.output)
            finally:
                decoder.stdin.close()
            assert decoder.wait() == 0


if __name__ == "__main__":
    main()
