"""Build the A1 peer from a checked offline crate and the local load generator."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
REVISION = "1163d25ed7fd1151459fc48aa21dac0392a6eb7f"
PINS = {
    "bench/units/rust/src/bin/toolsrv.rs": "73ba2993e3ff143401a6d52ca8bf5eb330404de126baae2605a15385ae8d4cd2",
    "bench/units/rust/src/bin/twin.rs": "c39f9913bd7d89a04bde2d73f25320349e49cf892df55d765f0fcb0113ddef35",
    "bench/units/rust/src/lib.rs": "8632eebc72a7dffdb5354a3836f4c6fb8c5d7364c471054b8531b4f1ef5acfa3",
    "bench/units/rust/Cargo.toml": "faf31e580c879f6c5491e033d59c54951d1938038d78950b080a597eed000d8b",
    "bench/units/rust/Cargo.lock": "1c9e003b82fdb03a7748fda4130408910b032971f613f431496b7daedd5259ee",
    "bench/units/rust/rust-toolchain.toml": "da74f15d4ea22066934e0bfe22c80c56f370325f9cbec579de66f080046cca1c",
}


def verified(root):
    if root is None:
        raise ValueError("--rust-control is required for A1")
    files = {}
    for name, digest in PINS.items():
        data = (root / name).read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f"{name}: expected SHA-256 {digest} at {REVISION}")
        files[Path(name).relative_to("bench/units/rust")] = data
    return files


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-control", required=True, type=Path)
    parser.add_argument("target", type=Path)
    parser.add_argument("stage", choices=("hardware", "software"))
    args = parser.parse_args()
    try:
        sources = verified(args.rust_control)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    with tempfile.TemporaryDirectory() as work:
        crate = Path(work)
        for name, data in sources.items():
            if name == Path("src/bin/toolsrv.rs"):
                continue
            (crate / name).parent.mkdir(parents=True, exist_ok=True)
            (crate / name).write_bytes(data)
        shutil.copyfile(HERE / "src/bin/loadgen.rs", crate / "src/bin/loadgen.rs")
        options = (["--bin", "loadgen"] if args.stage == "hardware"
                   else ["--features", "software-sha"])
        subprocess.run(["rustup", "run", "1.99.0", "cargo", "build", "-j4", "--manifest-path",
                        crate / "Cargo.toml", "--target-dir", args.target, "--offline", "--locked",
                        "--release", *options, "--bin", "twin"], check=True)


if __name__ == "__main__":
    main()
