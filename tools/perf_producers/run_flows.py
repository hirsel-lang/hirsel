#!/usr/bin/env python3
"""Measure public Hirsel flows on a supplied installation. Never builds a kit."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import statistics
import subprocess
import sys
import tarfile
import tempfile

import producers as p

sys.path.insert(0, str(p.HERE.parent))
try:
    from lib.atomic import atomic_write_bytes
finally:
    sys.path.pop(0)

HERE = p.HERE
INSTALL = "cold_install_first_runnable"
LIVE = "edit_diagnostic_live_reply"
CACHE = "compile_test_cache_hits"
WASM = "wasm_fresh_vs_reused"
FLOWS = {
    INSTALL: (p.install, ("install_ms", "first_run_ms", "total_ms"),
              "tools/toolchain-dist/smoke: hirsel new demo; hirsel run --frozen"),
    LIVE: (p.live, ("edit_diag_ms", "live_reply_ms", "total_ms"),
           "tools/tests/deploy_e2e_golden_path.py:scaffold_dev + core/tools/edit_latency/dev.rs:serve_edits "
           "(hirsel dev wait --json, hirsel call -- main/write_note)"),
    CACHE: (p.cache, ("cold_ms", "warm_after_noop_ms", "warm_after_edit_ms"),
            "tools/toolchain-dist/verified_kit.py:kit_smoke starter; hirsel build --frozen --json -o ../program "
            "+ hirsel test --frozen -j1 --json"),
    WASM: (p.wasm, ("fresh_ms", "reused_ms"),
           "tools/toolchain-dist/compute_smoke.py:check_sizes scalar + "
           "crates/hirsel-core-driver/examples/wasm_compute/bench.mjs ABI via node tools/perf_producers/wasm.mjs"),
}


def harness_hash():
    sources = [HERE / name for name in ("run_flows.py", "producers.py", "wasm.mjs")]
    sources.extend((HERE / "scalar").glob("*"))
    sources.extend(p.GOLDEN / name for name in ("deploy_e2e_golden_path.py", "deploy_e2e_processes.py",
                                                "deploy_e2e_golden_manifest.py"))
    return p.digest({str(path.relative_to(HERE.parent)): p.file_hash(path) for path in sources})


def fingerprint():
    cpu = platform.processor()
    cpuinfo = Path("/proc/cpuinfo")
    if cpuinfo.exists():
        cpu = next((line.split(":", 1)[1].strip() for line in cpuinfo.read_text().splitlines()
                    if line.startswith("model name")), cpu)
    return dict(hostname=platform.node(), arch=platform.machine(), kernel=platform.release(),
                cpu_model=cpu, cpus=len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else os.cpu_count())


def fixture_hash(fixture):
    files = {}
    for path in sorted(fixture.rglob("*")):
        if path.is_file() and path.name not in (".dev-issuer.jwk", "AGENTS.md", ".gitignore"):
            data = path.read_bytes()
            if path.name == "auth.hirsel":
                # hirsel new --place generates a different local public key on every invocation.
                data = re.sub(rb'(?<=\\"x\\":\\")[\w-]{43}(?=\\")', b"<local-key>", data)
            files[str(path.relative_to(fixture))] = hashlib.sha256(data).hexdigest()
    return p.digest(files)


def summary(samples):
    if not samples:
        return dict(samples_ms=[], median_ms=None, p95_ms=None)
    p.require(all(type(t) in (float, int) and math.isfinite(t) and t > 0 for t in samples),
              "expected positive finite wall times")
    return dict(samples_ms=samples, median_ms=float(statistics.median(samples)),
                p95_ms=float(sorted(samples)[math.ceil(len(samples) * 0.95) - 1]))


def measure(name, options):
    run, keys, producer = FLOWS[name]
    inputs = dict(flow=name, command=producer, runs=options.runs)
    row = dict(status="blocked", unit="ms", runs=0, metrics={key: summary([]) for key in keys},
               reused_producer=producer, blocked_reason=None, upstream_hook_needed=None)
    try:
        with tempfile.TemporaryDirectory(prefix="hf-input-") as directory:
            root = Path(directory)
            if name == WASM:
                fixture = HERE / "scalar"
                node = p.node_executable()
                version = p.command(root, p.environment(root), node, "--version").strip()
                p.require(version, "node --version returned empty output")
                inputs["node"] = version
            else:
                fixture = root / "demo"
                args = ["new", "demo"] + (["--place"] if name == LIVE else [])
                p.command(root, p.environment(root), options.hirsel, *args)
            inputs["fixture"] = fixture_hash(fixture)
            if name == INSTALL:
                inputs["archive"] = p.file_hash(options.archive) if options.archive else None
            samples = list(run(options, fixture, node=node) if name == WASM else run(options, fixture))
            p.require(len(samples) == options.runs and all(set(sample) == set(keys) for sample in samples),
                      "incomplete set of measurements")
            metrics = {key: summary([sample[key] for sample in samples]) for key in keys}
        if name == CACHE:
            ratios = [sample["cold_ms"] / sample["warm_after_noop_ms"] for sample in samples]
            row["cache_speedup_ratio"] = dict(samples=ratios, median=statistics.median(ratios))
        row.update(status="measured", runs=options.runs, metrics=metrics)
    except p.MissingSupplier as error:
        row.update(blocked_reason=str(error), upstream_hook_needed=error.hook)
    except (AssertionError, KeyError, TypeError, ValueError, OSError, subprocess.SubprocessError,
            tarfile.TarError) as error:
        row["blocked_reason"] = f"{type(error).__name__}: {error}"[:800]
    row["input_digest"] = p.digest(inputs)
    return row


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kit", type=Path, help="directory containing hirsel")
    parser.add_argument("--hirsel", type=Path, help="installed compiler (defaults to KIT/hirsel)")
    parser.add_argument("--archive", type=Path, help="matching kit tar.gz with hirsel at its root")
    parser.add_argument("--flows", default="all", help="all or comma-separated: " + ", ".join(FLOWS))
    parser.add_argument("--runs", type=int, default=3)
    parser.add_argument("--check-wasm", action="store_true", help="verify the scalar ABI twice without timing")
    parser.add_argument("--out", type=Path, help="write JSON here instead of stdout")
    args = parser.parse_args(argv)
    names = list(FLOWS) if args.flows == "all" else args.flows.split(",")
    if len(set(names)) != len(names) or set(names) - FLOWS.keys():
        parser.error("select unique known flow names or all")
    if not 1 <= args.runs <= 100:
        parser.error("--runs must be between 1 and 100")
    if not args.kit and not args.hirsel:
        parser.error("provide --kit or --hirsel")
    args.hirsel = (args.hirsel or args.kit / "hirsel").resolve()
    if not args.hirsel.is_file():
        parser.error(f"no compiler at {args.hirsel}")
    args.kit = (args.kit or args.hirsel.parent).resolve()
    if args.check_wasm:
        if args.out or args.archive or args.flows != "all":
            parser.error("--check-wasm takes only a compiler or kit")
        node = p.node_executable()
        with tempfile.TemporaryDirectory(prefix="hf-check-") as directory:
            root = Path(directory)
            version = p.command(root, p.environment(root), node, "--version").strip()
            p.require(version, "node --version returned empty output")
            result = p.run_wasm(args.hirsel, HERE / "scalar", node, "--check")
            p.require(result == [42, 43], "missing scalar identity calls")
            print(f"Node {version} scalar identity verified on fresh and reused instance: {result}")
        return 0
    args.kit_sha256 = p.kit_hash(args.hirsel)
    report = dict(schema="hirsel-perf-flows/1", contract_version=1, harness_sha256=harness_hash(),
                  kit_sha256=args.kit_sha256, env_fingerprint=fingerprint(),
                  flows={name: measure(name, args) for name in names})
    output = json.dumps(report, indent=2, sort_keys=True, allow_nan=False) + "\n"
    if args.out:
        # A sibling temp file, fsynced and renamed: an interrupted run leaves the previous file or none.
        atomic_write_bytes(args.out, output.encode())
    else:
        sys.stdout.write(output)
    blocked = [f"{name}: {row['blocked_reason']}" for name, row in report["flows"].items()
               if row["status"] == "blocked"]
    for reason in blocked:
        print(reason, file=sys.stderr)
    return 3 if blocked else 0


if __name__ == "__main__":
    sys.exit(main())
