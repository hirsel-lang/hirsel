#!/usr/bin/env python3
"""Measure Runner Front's dynamic gzip: sizes, throughput, footprint and first output.

Builds one release LLVM executable from bench/runner/front-gzip.hirsel inside the runner
package. For each corpus it decodes one served response with Python gzip and checks it
equals the corpus, then times the span between READY and DONE of COUNT responses through
a new encoder per response (as served), one encoder reset between responses, and
std.flate.encode's whole-body encoder. First output is the time per response until the
first deflate bytes after the gzip header, with the upstream read in 1 KiB pieces, and the
input consumed by then. Footprint is what front_gzip() holds, encoder and output buffer.
Reports the median of --runs runs.

    python3 bench/runner/front_gzip.py /dev/shm/front-gzip [--compiler HIRSEL --runtime RT]
"""
import argparse
import gzip
import json
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "bench/runner"))
from mint_cost import toolchain  # noqa: E402
sys.path.insert(0, str(ROOT / "core/tools"))
from store_tests import inputs  # noqa: E402

CORPUS = ROOT / "core/std/tests/vectors/flate/corpus"


def periodic(period, n=65536):
    data = bytearray()
    x = 1
    for i in range(n):
        if i % period == 0:
            x = 1
        x = (x * 1664525 + 1013904223) % (1 << 32)
        data.append(x >> 24)
    return bytes(data)


CORPORA = (
    ("data.json", (CORPUS / "data.json").read_bytes()),
    ("english.txt", (CORPUS / "english.txt").read_bytes()),
    ("period-1024 64 KiB", periodic(1024)),
    ("noise 64 KiB", periodic(1 << 32)),
)


def build(out, compiler, runtime):
    identity = {"compiler": compiler, "runtime": runtime} if compiler else toolchain(out)
    document = inputs(ROOT, tests=False, package="runner")
    runner = next(p for p in document["packages"] if p["package"]["name"] == "runner")
    runner["sources"].append({
        "file": str(ROOT / "bench/runner/front-gzip.hirsel"),
        "modules": ["runner"],
        "signatures": False,
    })
    manifest = out / "inputs.json"
    manifest.write_text(json.dumps(document))
    subprocess.run([
        identity["compiler"], "build", "--release", "--backend", "llvm",
        "--source-core", "--source-std", "--inputs", manifest,
        "--entry", "runner@1/runner/front_gzip_bench_main", "--set", f"build.root_limit={512 << 20}",
        "--runtime", identity["runtime"], "--cc",
        ROOT / "tools/buck2/toolchains/llvm-files/bin/hirsel-clang",
        "--grant", "Stdout", "--grant", "Stdin", "-o", out / "front-gzip",
    ], cwd=ROOT, check=True, env=os.environ | {"HIRSEL_MEMORY_LIMIT": "2G"})


def run(binary, mode, data, count):
    with subprocess.Popen([binary, mode, str(len(data)), str(count)],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          env=os.environ | {"HIRSEL_MEMORY_LIMIT": "2G"}) as process:
        process.stdin.write(data)
        process.stdin.flush()
        if process.stdout.readline() != b"READY\n":
            raise RuntimeError(f"{mode}: no READY: {process.stderr.read()[-2000:]!r}")
        begin = time.perf_counter_ns()
        process.stdin.write(b"x")
        process.stdin.flush()
        done = process.stdout.readline()
        elapsed = time.perf_counter_ns() - begin
        process.stdin.close()
        fields = process.stdout.readline().split()
        tail = process.stdout.read()
        code = process.wait()
    if code or done != b"DONE\n" or len(fields) != 5 or fields[0] != b"RESULT":
        raise RuntimeError(f"{mode}: {code=} {done=} {fields=}")
    return elapsed, int(fields[2]), int(fields[4]), tail


def median(binary, mode, data, count, runs):
    spans = sorted(run(binary, mode, data, count)[0] for _ in range(runs))
    return spans[len(spans) // 2] / count


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("output", type=Path)
    parser.add_argument("--bytes", type=int, default=64 << 20, help="input bytes per timed run")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--skip-build", action="store_true")
    parser.add_argument("--compiler", type=Path, help="an existing compiler instead of the release build")
    parser.add_argument("--runtime", type=Path, help="the libhirsel_core_rt.a matching --compiler")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if not args.skip_build:
        if bool(args.compiler) != bool(args.runtime):
            parser.error("--compiler and --runtime go together")
        build(out, args.compiler, args.runtime)
    binary = out / "front-gzip"
    _, front, normal, _ = run(binary, "footprint", b"x", 1)
    print(f"front_gzip() holds {front} B (encoder and 1 KiB output); std.flate.encoder holds {normal} B")
    print()
    print("| corpus | input | served gzip | std.flate.encode | fresh MB/s | reused MB/s | encode MB/s "
          "| first output | read by then |")
    print("|---|---:|---:|---:|---:|---:|---:|---:|---:|")
    for name, data in CORPORA:
        _, size, _, served = run(binary, "bytes", data, 1)
        if len(served) != size or gzip.decompress(served) != data:
            raise RuntimeError(f"{name}: the served response does not decode to the corpus")
        _, whole, _, _ = run(binary, "normal", data, 1)
        count = max(1, args.bytes // len(data))
        rates = [len(data) / median(binary, mode, data, count, args.runs) * 1e3
                 for mode in ("fresh", "reused", "normal")]
        first_count = max(1, count // 4)
        first = median(binary, "first", data, first_count, args.runs)
        _, _, read, _ = run(binary, "first", data, 1)
        print(f"| {name} | {len(data)} B | {size} B | {whole} B | "
              + " | ".join(f"{rate:,.0f}" for rate in rates)
              + f" | {first / 1e3:,.1f} µs | {read} B |", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
