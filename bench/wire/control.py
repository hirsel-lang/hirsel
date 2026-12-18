"""Reconstruct the original wire workspace from an explicit offline peer."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PINS = json.loads((HERE / "control.json").read_text())


def verified(root):
    if root is None:
        raise ValueError("--rust-control is required to build the wire peer")
    files = {}
    for name, digest in PINS["sha256"].items():
        data = (root / name).read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"{name}: expected SHA-256 {digest} at {PINS['revision']}")
        files[name] = data
    return files


def stage_control(root, directory):
    sources = verified(root)
    directory.mkdir()
    for name, data in sources.items():
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    for name in ("bench/wire/load/main.rs", "bench/wire/load/mod.rs", "core/programs/runner/frame-vectors.json"):
        path = directory / name
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, path)
    return directory / "bench/wire"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-control", type=Path, required=True)
    parser.add_argument("--target-dir", type=Path, required=True)
    parser.add_argument("command", choices=("build", "test", "clippy", "fmt"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        try:
            crate = stage_control(args.rust_control, Path(tmp) / "source")
        except (OSError, ValueError) as error:
            parser.error(str(error))
        options = ["--manifest-path", crate / "Cargo.toml"]
        if args.command == "fmt":
            options += ["--check"]
        else:
            options += ["--workspace", "--all-targets", "--locked", "--offline", "--target-dir", args.target_dir, "-j2"]
            if args.command == "build":
                options.append("--release")
            if args.command == "clippy":
                options += ["--", "-D", "warnings"]
        return subprocess.run(["rustup", "run", "1.99.0", "cargo", args.command, *options]).returncode


if __name__ == "__main__":
    raise SystemExit(main())
