#!/usr/bin/env python3
"""Build a Units program, tool server, or load generator."""
import hashlib, json, os, shutil, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
SAMPLING = ROOT / "bench/sampling"
SAMPLING_FILES = ("build.py", "dispatch.c", "sample.c", "rate.c", "native.hirsel", "samples.hirsel", "package.in")


def _sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _pinned_compiler():
    if not os.environ.get("UNITS_HIRSEL") or not os.environ.get("UNITS_HIRSEL_SHA256"):
        raise ValueError("A1 requires UNITS_HIRSEL and UNITS_HIRSEL_SHA256")
    compiler = Path(os.environ["UNITS_HIRSEL"]).resolve(strict=True)
    digest = _sha256(compiler)
    if digest != os.environ["UNITS_HIRSEL_SHA256"]:
        raise ValueError("A1 producer SHA-256 mismatch")
    return compiler, digest


def _kit_runtime(compiler):
    meta = json.loads((compiler.parent / "hirsel-core-toolchain.json").read_text())
    matches = [
        r["path"] for r in meta.get("runtimes", [])
        if r.get("target") == "x86_64-unknown-linux-gnu"
        and r.get("observation") == "none"
        and not r.get("record")
        and not r.get("embedded")
    ]
    if len(matches) != 1:
        raise ValueError(f"expected one standard x86-64 runtime in kit, found {len(matches)}")
    return (compiler.parent / matches[0]).resolve(strict=True)


def _find_cc():
    if os.environ.get("UNITS_CC"):
        return Path(os.environ["UNITS_CC"]).resolve(strict=True)
    bundled = ROOT / "tools/buck2/toolchains/llvm-files/bin/clang"
    if bundled.is_file():
        return bundled.resolve(strict=True)
    found = shutil.which("clang")
    if found:
        return Path(found).resolve(strict=True)
    raise ValueError("load generator requires clang (set UNITS_CC or install clang)")


def tool_inputs():
    compiler, digest = _pinned_compiler()
    files = [HERE / "toolsrv" / name for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel")]
    files.append(compiler.parent / "hirsel-core-toolchain.json")
    return compiler, {"compiler": digest, **{p.name: _sha256(p) for p in files}}


def loadgen_inputs():
    compiler, digest = _pinned_compiler()
    runtime = _kit_runtime(compiler)
    cc = _find_cc()
    ar = (compiler.parent / "bin/llvm-ar").resolve(strict=True)
    files = [
        HERE / "loadgen/main.hirsel",
        HERE / "loadgen/hirsel.lock",
        compiler.parent / "hirsel-core-toolchain.json",
        *(SAMPLING / name for name in SAMPLING_FILES),
    ]
    manifest = {
        "compiler": digest,
        "runtime": _sha256(runtime),
        "cc": _sha256(cc),
        "ar": _sha256(ar),
    }
    for path in files:
        key = str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else path.name
        manifest[key] = _sha256(path)
    return (compiler, runtime, cc, ar), manifest


def main():
    if sys.argv[1] == "--toolsrv":
        from rust.control import verified
        verified(Path(sys.argv[3]))
        compiler, _ = tool_inputs()
        subprocess.run([compiler, "build", HERE / "toolsrv", "--release", "--frozen", "--grant", "Tasks",
                        "--grant", "Clock", "--grant", "Net=Listen 127.0.0.1/32 0-65535", "--grant", "Stderr",
                        "--set", "build.root_limit=1073741824", "--json", "--no-debug-bundle", "-o", sys.argv[2]],
                       check=True)
        return
    if sys.argv[1] == "--loadgen":
        from rust.control import verified
        verified(Path(sys.argv[3]))
        out = Path(sys.argv[2]).resolve()
        stage = Path(sys.argv[4]).resolve() if len(sys.argv) > 4 else out.parent / ".loadgen-stage"
        (compiler, runtime, cc, ar), manifest = loadgen_inputs()
        stamp = hashlib.sha256(json.dumps(manifest, sort_keys=True).encode()).hexdigest()
        stamp_file = stage / "stamp"
        if not (stamp_file.is_file() and stamp_file.read_text().strip() == stamp
                and (stage / "generator/hirsel.hcfg").is_file() and (stage / "runtime.a").is_file()):
            shutil.rmtree(stage, ignore_errors=True)
            subprocess.run([sys.executable, "-B", SAMPLING / "build.py", "--private-samples",
                            "--out", stage, "--main", HERE / "loadgen/main.hirsel",
                            "--compiler", compiler, "--runtime", runtime, "--installed", "--with-std",
                            "--cc", cc, "--ar", ar, "--lock", HERE / "loadgen/hirsel.lock"], check=True)
            stamp_file.write_text(stamp + "\n")
        cmd = [compiler, "build", stage / "generator", "--release", "--frozen", "--offline",
               "--backend", "llvm", "--runtime", stage / "runtime.a",
               "--grant", "Foreign=hirsel.ai/sampling@1/samples/Session",
               "--grant", "Tasks", "--grant", "Clock",
               "--grant", "Net=Connect 127.0.0.1/32 0-65535",
               "--grant", "Stdin", "--grant", "Stdout", "--grant", "Stderr",
               "--set", "build.root_limit=2147483648", "--json", "--no-debug-bundle", "-o", out]
        if os.environ.get("UNITS_HIRSEL_STORE"):
            cmd += ["--store", os.environ["UNITS_HIRSEL_STORE"]]
        subprocess.run(cmd, check=True)
        return
    sys.path.insert(0, str(ROOT / "bench/multicore"))
    import build as mc
    src, out, compiler, runtime = map(Path, sys.argv[1:5])
    grants = sys.argv[5:]
    out.mkdir(parents=True, exist_ok=True)
    case = src.stem
    inputs = out / f"{case}.json"
    data = mc.hirsel_inputs(src)
    inputs.write_text(json.dumps(data))
    llvm = ROOT / "tools/buck2/toolchains/llvm-files"
    env = os.environ | {"HIRSEL_MEMORY_LIMIT": "2G", "HIRSEL_JOBS": os.environ.get("HIRSEL_JOBS", "1"),
                        "LD_LIBRARY_PATH": str(llvm / "lib")}
    net = ("Net=Listen 127.77.0.0/16 0-65535;Connect 127.77.0.0/16 0-65535;"
           "Listen 127.0.0.1/32 0-65535;Connect 127.0.0.1/32 0-65535")
    record = os.environ.get("UNITS_RECORD")
    capped = [] if os.environ.get("UNITS_BUILD_UNDER_CAP") == "1" else [ROOT / "tools/capped"]
    cmd = [*capped, compiler, "run" if record else "build", "--inputs", inputs,
           "--entry", f"multicore@1/{case}/main", "--backend", "llvm", "--release",
           "--runtime", runtime, "--cc", llvm / "bin/clang", "--store", out / "store",
           "--grant", "Tasks", "--grant", "Clock",
           "--grant", "Stderr", '--set', f"build.root_limit={os.environ.get('UNITS_LIMIT', '1073741824')}",
           "--debug-lines", "on", "--json", "-o", out / case]
    if os.environ.get("UNITS_WORKERS"):
        cmd += ["--set", f"build.workers={os.environ['UNITS_WORKERS']}"]
    # Grant Net and a directory only to a program whose entry takes them.
    text = src.read_text()
    if "Net" in text:
        cmd += ["--grant", net]
    if "Dir" in text:
        cmd += ["--dir", os.environ.get("UNITS_DIR", str(out))]
    for g in grants:
        cmd += ["--grant", g]
    if record:
        # Build a recording executable (run --record), then let it run once
        # with the given arguments; later runs reuse the executable from a
        # fresh working directory with the relative tape path.
        cmd += ["--record", record, "--"] + os.environ.get("UNITS_RECORD_ARGS", "").split()
    r = subprocess.run(list(map(str, cmd)), env=env, capture_output=True, text=True)
    print(r.stdout[-6000:]); print(r.stderr[-6000:])
    sys.exit(r.returncode)

if __name__ == "__main__":
    main()
