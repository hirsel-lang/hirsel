#!/usr/bin/env python3
"""Build the Hirsel wire-load executable from the pinned producer and native cache."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from bench.units import build as ub
from bench.wire.control import verified


def wire_load_inputs(*, compiler=None, runtime=None, cc=None, libraries=None):
    if compiler is None:
        compiler, c_digest = ub._pinned_compiler()
    else:
        compiler = Path(compiler).resolve(strict=True)
        c_digest = ub._sha256(compiler)
    runtime = ub._kit_runtime(compiler) if runtime is None else Path(runtime).resolve(strict=True)
    cc = ub._find_cc() if cc is None else Path(cc).resolve(strict=True)
    ar = (compiler.parent / "bin/llvm-ar").resolve(strict=True)
    files = [
        HERE / "load/main.hirsel",
        HERE / "load/hirsel.lock",
        *(ub.SAMPLING / name for name in ub.SAMPLING_FILES),
    ]
    meta = compiler.parent / "hirsel-core-toolchain.json"
    if meta.is_file():
        files.append(meta)
    use_toolchain = (compiler.parent / "core-packages/runner-1.hpkg").is_file()
    if use_toolchain:
        files.extend([
            compiler.parent / "core-packages/runner-1.hpkg",
            compiler.parent / "core-packages/store-1.hpkg",
        ])
    elif libraries is not None:
        lib = Path(libraries).resolve(strict=True)
        files.extend([lib / "programs/runner/hirsel.hcfg", lib / "programs/store/hirsel.hcfg"])
    manifest = {
        "compiler": c_digest,
        "runtime": ub._sha256(runtime),
        "cc": ub._sha256(cc),
        "ar": ub._sha256(ar),
        "mode": "toolchain" if use_toolchain else "libraries",
    }
    for path in files:
        key = str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else path.name
        manifest[key] = ub._sha256(path)
    return (compiler, runtime, cc, ar, use_toolchain), manifest


def build_wire_load(out, control_root, stage=None, *, compiler=None, runtime=None, cc=None, libraries=None, store=None):
    verified(Path(control_root))
    out = Path(out).resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    stage = Path(stage).resolve() if stage is not None else out.parent / ".wire-load-stage"
    (compiler, runtime, cc, ar, use_toolchain), manifest = wire_load_inputs(
        compiler=compiler, runtime=runtime, cc=cc, libraries=libraries,
    )
    stamp = hashlib.sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest()
    stamp_file = stage / "stamp"
    if use_toolchain:
        deps = [
            '("store", Toolchain(package: "store", major: 1, authority: []))',
            '("runner", Toolchain(package: "runner", major: 1, authority: []))',
        ]
    else:
        lib = Path(libraries if libraries is not None else ROOT / "core").resolve(strict=True)
        deps = [
            f'("store", Path(package: "store", major: 1, path: "{lib / "programs/store"}", authority: []))',
            f'("runner", Path(package: "runner", major: 1, path: "{lib / "programs/runner"}", authority: []))',
        ]
    if not (stamp_file.is_file() and stamp_file.read_text().strip() == stamp
            and (stage / "generator/hirsel.hcfg").is_file() and (stage / "runtime.a").is_file()):
        shutil.rmtree(stage, ignore_errors=True)
        scmd = [
            sys.executable, "-B", ROOT / "bench/sampling/build.py", "--private-samples",
            "--with-std", "--min-hirsel", "0.6.0",
            "--out", stage, "--main", HERE / "load/main.hirsel",
            "--compiler", compiler, "--runtime", runtime,
            "--cc", cc, "--ar", ar,
        ]
        if use_toolchain:
            scmd += ["--installed", "--lock", HERE / "load/hirsel.lock"]
        for dep in deps:
            scmd += ["--dep", dep]
        subprocess.run(scmd, check=True)
        stamp_file.write_text(stamp + "\n")
    cmd = [
        compiler, "build", stage / "generator", "--release", "--offline",
        "--backend", "llvm", "--runtime", stage / "runtime.a",
        "--grant", "Foreign=hirsel.ai/sampling@1/samples/Session",
        "--grant", "Tasks", "--grant", "Clock", "--grant", "Random",
        "--grant", "Net=Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 0-65535",
        "--grant", "Stdin", "--grant", "Stdout", "--grant", "Stderr",
        "--set", "build.root_limit=2147483648", "--json", "--no-debug-bundle", "-o", out,
    ]
    if use_toolchain:
        cmd.append("--frozen")
    else:
        lib = Path(libraries if libraries is not None else ROOT / "core").resolve(strict=True)
        cmd += ["--libraries", lib, "--source-core"]
    store_dir = store if store is not None else os.environ.get("UNITS_HIRSEL_STORE")
    if store_dir:
        cmd += ["--store", store_dir]
    subprocess.run(cmd, check=True)
    return manifest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--wire-load", action="store_true", required=True)
    parser.add_argument("out", type=Path)
    parser.add_argument("control", type=Path)
    parser.add_argument("stage", type=Path, nargs="?", default=None)
    parser.add_argument("--compiler", type=Path, default=None)
    parser.add_argument("--runtime", type=Path, default=None)
    parser.add_argument("--cc", type=Path, default=None)
    parser.add_argument("--libraries", type=Path, default=None)
    parser.add_argument("--store", type=Path, default=None)
    args = parser.parse_args()
    try:
        build_wire_load(args.out, args.control, args.stage, compiler=args.compiler,
                        runtime=args.runtime, cc=args.cc, libraries=args.libraries, store=args.store)
    except (OSError, ValueError) as error:
        parser.error(str(error))


if __name__ == "__main__":
    main()
