"""Install the pinned Linux x86-64 development producer from an explicit input directory.

Run python3 -B -m tools.compiler_cycle.development --inputs DIR. DIR contains
seed, shell, binding.json and the frozen compiler/ sources from 0a01fef6.
Use --shell PATH to select an independently built shell instead of DIR/shell.
Consumers open a private snapshot with open_development(work). Supply the
current checkout's sources separately to fresh_layout or ProducerSession.
"""

import argparse
import fcntl
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

from .cache import _native_tasks_shell, cache_root, find_hirsel_seed
from .declared import establish_declared, open_declared
from .errors import Refused
from .seed import ROOT, check_abi, read_sources, shell_abi
from tools.lib.hashutil import sha256_file

PIN = "8dd655d2730a1b31c1338a713b7e4bcf80d20d1e7fcbf55c7f258c6585471689"
SEED = "517d51bee3a648c07134052334186adcac92f8a39f6cd564e031f938e0bd159e"
SHELL = "b9e4534834af7fd119f5dfe4dedee29393b5673d36acbbef1dc286bb44184c23"
DESCRIPTOR = "8ba553ac3b409c6187f1b4411098a9ae86dbb9042cc56e3973498d5a6f5a163b"
BASELINE = "13f453cb5251b6f418b8c527fb41f27bdc2ddcaf5bf0048c342749a20f2c860b"


def check_image(kit: tuple[bytes, str], path: Path, role: str) -> None:
    try:
        profile = shell_abi(*kit)
        if profile != "empty":
            raise Refused("development producer requires the empty shell")
        check_abi(path.read_bytes(), profile, role)
    except ValueError as error:
        raise Refused(str(error)) from error


def tasks_kit(compiler: Path) -> tuple[bytes, str]:
    """The staged Tasks shell, pinned by `compiler`'s own reading of it."""
    shell = _native_tasks_shell(ROOT, find_hirsel_seed(ROOT).parent)
    if shell is None:
        raise Refused("package requires Tasks but no staged Tasks shell was found")
    proc = subprocess.run([str(compiler), "shell-descriptor"], input=shell, capture_output=True)
    if proc.returncode != 0 or len(proc.stdout) != 32:
        raise Refused(f"compiler refused the staged Tasks shell (rc {proc.returncode}); restage it with `tools/compiler-cycle native`")
    return shell, proc.stdout.hex()


def state_path() -> Path:
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise Refused("development producer requires Linux x86-64")
    return cache_root() / "development" / PIN


def _directory(path: Path) -> None:
    if path.is_symlink() or not path.is_dir():
        raise Refused(f"missing or symlinked development directory: {path}")


def _immutable(path: Path) -> None:
    if path.is_symlink() or not path.is_file() or path.stat().st_mode & 0o222:
        raise Refused(f"expected a read-only regular development input: {path}")


def _check_tree(root: Path) -> None:
    _directory(root)
    for path in root.rglob("*"):
        if path.is_symlink() or not path.is_dir():
            _immutable(path)


def _inputs(root: Path, shell: Path) -> dict:
    _directory(root)
    for name, path, digest in (("binding.json", root / "binding.json", PIN),
                               ("seed", root / "seed", SEED), ("shell", shell, SHELL)):
        _immutable(path)
        if sha256_file(path) != digest:
            raise Refused(f"development {name} differs from its independent pin")
    if not os.access(root / "seed", os.X_OK):
        raise Refused("development seed is not executable")
    _check_tree(root / "compiler")
    manifest, _ = read_sources(root / "compiler")
    if manifest["manifest_sha256"] != BASELINE:
        raise Refused("development baseline source manifest has changed")
    return manifest


def open_development(work: Path) -> dict:
    """Recheck the frozen producer on each use, independent of any edited source."""
    state = state_path()
    _directory(state.parent)
    _directory(state)
    for name in ("compiler", "shell", "record.json"):
        _immutable(state / "producer" / name)
    _check_tree(state / "compiler")
    loaded = open_declared(state, PIN, state / "compiler", work)
    check_image(loaded["kit"], loaded["path"], "development producer")
    return loaded


def install(inputs: Path, *, shell: Path | None = None) -> Path:
    if shell is None:
        shell = inputs / "shell"
    state = state_path()
    state.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    _directory(state.parent)
    guard = os.open(state.parent, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        manifest = _inputs(inputs, shell)
        with tempfile.TemporaryDirectory(dir=state.parent) as tmp:
            work = Path(tmp)
            if state.exists() or state.is_symlink():
                open_development(work)
                return state
            check_image((shell.read_bytes(), DESCRIPTOR), inputs / "seed", "development seed")
            # Freeze only the ordered baseline's source and manifest inputs.
            root = inputs / "compiler"
            frozen = work / "compiler"
            for row in manifest["entries"]:
                source = root / row["logical_path"]
                dest = frozen / row["logical_path"]
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(source.read_bytes())
                dest.chmod(0o400)
            stage = work / "stage"
            establish_declared(stage, frozen, inputs / "seed", shell, inputs / "binding.json", PIN)
            frozen.rename(stage / "compiler")
            (stage / "producer/record.json").chmod(0o400)
            loaded = open_declared(stage, PIN, stage / "compiler", work)
            if loaded["kit"][1] != DESCRIPTOR or loaded["record"]["producer_sha256"] != SEED:
                raise Refused("unexpected development fixed point")
            _inputs(inputs, shell)
            stage.rename(state)
    finally:
        os.close(guard)
    return state


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--inputs", type=Path, required=True)
    parser.add_argument("--shell", type=Path, help="read-only native empty shell (default: INPUTS/shell)")
    args = parser.parse_args()
    try:
        print(install(args.inputs, shell=args.shell))
    except (OSError, Refused) as exc:
        sys.exit(f"development producer: {exc}")
