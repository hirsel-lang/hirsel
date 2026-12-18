#!/usr/bin/env python3
"""Build a Units program or the shared tool server."""
import hashlib, json, os, subprocess, sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


def tool_inputs():
    if not os.environ.get("UNITS_HIRSEL") or not os.environ.get("UNITS_HIRSEL_SHA256"):
        raise ValueError("A1 requires UNITS_HIRSEL and UNITS_HIRSEL_SHA256")
    compiler = Path(os.environ["UNITS_HIRSEL"]).resolve(strict=True)
    with compiler.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if digest != os.environ["UNITS_HIRSEL_SHA256"]:
        raise ValueError("tool server producer SHA-256 mismatch")
    files = [HERE / "toolsrv" / name for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel")]
    files.append(compiler.parent / "hirsel-core-toolchain.json")
    return compiler, {"compiler": digest, **{p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in files}}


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
