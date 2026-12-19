"""Build and cache the Direct zero-import `dev-control` helper via NativeBuildCache (no Buck).

Produces the untaped empty-shell executable for `cli_dev_control_main.hirsel`
with exact grants `--grant ReadOnlyDir=. --grant UnixClient=/proc/self/fd/8 --grant Clock`
using the Buck-free verified empty shell (`tools.compiler_cycle.empty_shell`)
and the current Direct compiler driver (`tools.compiler_cycle.producer.cached_driver`).
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from . import empty_shell, producer
from .build_cache import BuildResult, ComponentSpec, NativeBuildCache
from .cache import cache_root, ensure_staged_hirsel
from .errors import Refused
from .session import isolated_command
from tools.lib.hashutil import sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
DARWIN_TRIPLE = "aarch64-apple-darwin"
TARGETS = ("x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", DARWIN_TRIPLE)
IMAGE_LIMIT = 4 << 20

DEV_CONTROL_UNITS = (
    ("std.sha256", "core/std/sha256.hirsel"),
    ("std.hex", "core/std/hex.hirsel"),
    ("cli_dev_control", "tools/self-hosting/cli_dev_control.hirsel"),
    ("main", "tools/self-hosting/cli_dev_control_main.hirsel"),
)


def grant_flags(target: str) -> tuple[str, ...]:
    if target not in TARGETS:
        raise Refused(f"unsupported dev-control target: {target}")
    return (
        "--grant",
        "ReadOnlyDir=.",
        "--grant",
        "UnixClient=/proc/self/fd/8",
        "--grant",
        "Clock",
    )


def verify_elf(image: bytes, target: str, *, label: str = "dev-control", limit: int = IMAGE_LIMIT) -> None:
    expected_machine = {
        "x86_64-unknown-linux-gnu": b"\x3e\x00",
        "aarch64-unknown-linux-gnu": b"\xb7\x00",
    }[target]
    if len(image) < 64 or image[:6] != b"\x7fELF\x02\x01" or image[18:20] != expected_machine:
        raise Refused(f"{label} output is not a valid {target} ELF64 image")
    if len(image) > limit:
        raise Refused(f"{label} output of {len(image)} bytes exceeds its {limit}-byte budget")
    home = os.environ.get("HOME", "")
    if home and home != "/" and home.encode("utf-8") in image:
        raise Refused(f"{label} image leaks user HOME path")
    with tempfile.TemporaryDirectory(prefix="hirsel-direct-elf-") as tmp:
        path = Path(tmp) / label
        path.write_bytes(image)
        dyn = subprocess.check_output(["readelf", "-dW", str(path)], text=True)
        needed = []
        for line in dyn.splitlines():
            if "(NEEDED)" in line:
                start = line.find("[")
                end = line.find("]", start + 1)
                if start >= 0 and end > start:
                    needed.append(line[start + 1 : end])
        if needed != ["libc.so.6"]:
            raise Refused(f"{label} DT_NEEDED must be ['libc.so.6'], found {needed}")
        syms = subprocess.check_output(["readelf", "-sW", str(path)], text=True)
        for line in syms.splitlines():
            if "hirsel_core_" in line:
                raise Refused(f"{label} contains unexpected hirsel_core_* symbol: {line.strip()}")


def _staged_hirsel(hirsel: Path | None = None, *, root: Path = ROOT) -> Path:
    if hirsel is not None:
        return Path(hirsel)
    override = os.environ.get("HIRSEL_STAGED_BIN")
    if override:
        return Path(override)
    return ensure_staged_hirsel(root=root)


def _darwin_assets() -> dict[str, dict]:
    llvm_lock = empty_shell._load_module("_hirsel_llvm_lock", empty_shell.LLVM_LOCK_PY)
    records = llvm_lock.parse_lock(empty_shell.LLVM_LOCK.read_text(encoding="utf-8"))
    pool = records["asset_pool"][0]
    digest, size, name = records["static_lld"]
    lld_asset = {"name": name, "url": f"{pool}/{name}", "sha256": digest, "size": int(size)}
    tbd_row = json.loads(empty_shell.NATIVE_LOCK.read_text(encoding="utf-8"))["link_kit"]["libSystem-tbd"]
    tbd_asset = {
        "name": tbd_row["url"].rsplit("/", 1)[-1],
        "url": tbd_row["url"],
        "sha256": tbd_row["sha256"],
        "size": int(tbd_row["size"]),
    }
    return {"static_lld": lld_asset, "libSystem_tbd": tbd_asset}


def _read_verified_lld(path: Path, expected_sha256: str, expected_size: int) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as exc:
        raise Refused(f"pinned static_lld unavailable at {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if path.is_symlink() or (st.st_mode & 0o170000) != 0o100000:
            raise Refused(f"pinned static_lld at {path} is not a regular file")
        if st.st_size != expected_size:
            raise Refused(
                f"pinned static_lld size mismatch at {path}: expected {expected_size}, found {st.st_size}"
            )
        with os.fdopen(fd, "rb") as stream:
            fd = -1
            data = stream.read()
    finally:
        if fd >= 0:
            os.close(fd)
    actual = sha256_bytes(data)
    if actual != expected_sha256:
        raise Refused(
            f"pinned static_lld digest mismatch at {path}: expected {expected_sha256}, found {actual}"
        )
    return data


def ensure_darwin_kit(
    downloads_dir: Path | None = None,
    *,
    root: Path = ROOT,
    hirsel: Path | None = None,
) -> dict:
    """Return pinned `ld.lld` path and verified curated macOS 26 `libSystem.tbd` via native `hirsel`."""
    empty_shell._check_host()
    assets = _darwin_assets()
    downloads_cache = cache_root() / "native-kit" / "downloads"
    lld_raw = empty_shell._ensure_asset(assets["static_lld"], downloads_cache, downloads_dir)
    zig_tbd = empty_shell._ensure_asset(assets["libSystem_tbd"], downloads_cache, downloads_dir)

    cli = _staged_hirsel(hirsel, root=root)
    proc = subprocess.run(
        [
            str(cli),
            "self-host",
            "darwin-tbd",
            "--zig-tbd",
            str(zig_tbd),
            "--repo",
            str(root),
            "--json",
        ],
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        raise Refused(proc.stderr.strip() or f"hirsel self-host darwin-tbd failed ({proc.returncode})")
    info = json.loads(proc.stdout)
    tbd_bytes = info["tbd"].encode("utf-8")
    lld_sha = info["lld_sha256"]
    lld_size = int(info["lld_size"])

    lld_exec = cache_root() / "native-kit" / "lld" / lld_sha / "ld.lld"
    if lld_exec.exists() or lld_exec.is_symlink():
        _read_verified_lld(lld_exec, lld_sha, lld_size)
    else:
        lld_bytes = _read_verified_lld(lld_raw, lld_sha, lld_size)
        lld_exec.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        fd, tmp = tempfile.mkstemp(prefix=".ld.lld.", dir=lld_exec.parent)
        os.close(fd)
        tmp_path = Path(tmp)
        try:
            tmp_path.write_bytes(lld_bytes)
            if sha256_file(tmp_path) != lld_sha:
                raise Refused("static_lld changed during materialization")
            tmp_path.chmod(0o555)
            os.replace(tmp_path, lld_exec)
        finally:
            tmp_path.unlink(missing_ok=True)

    return {
        "lld": lld_exec,
        "lld_sha256": lld_sha,
        "tbd_bytes": tbd_bytes,
        "tbd_sha256": info["tbd_sha256"],
        "symbols_sha256": info["symbols_sha256"],
    }


def darwin_link_macho(
    obj_bytes: bytes,
    tbd_bytes: bytes,
    lld: Path,
    *,
    lld_sha256: str | None = None,
    root: Path = ROOT,
    hirsel: Path | None = None,
) -> bytes:
    """Link one checked arm64 MH_OBJECT against curated `libSystem.tbd` via native `hirsel`."""
    cli = _staged_hirsel(hirsel, root=root)
    with tempfile.TemporaryDirectory(prefix="hirsel-darwin-link-") as tmp:
        work = Path(tmp)
        os.chmod(work, 0o700)
        obj_path = work / "direct.o"
        tbd_path = work / "libSystem.tbd"
        out_path = work / "dev-control"
        obj_path.write_bytes(obj_bytes)
        tbd_path.write_bytes(tbd_bytes)
        cmd = [
            str(cli),
            "self-host",
            "darwin-link",
            "--obj",
            str(obj_path),
            "--tbd",
            str(tbd_path),
            "--lld",
            str(lld),
            "--out",
            str(out_path),
            "--repo",
            str(root),
        ]
        if lld_sha256 is not None:
            cmd.extend(["--lld-sha256", lld_sha256])
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise Refused(proc.stderr.strip() or f"hirsel self-host darwin-link failed ({proc.returncode})")
        return out_path.read_bytes()


def darwin_verify_macho(
    image: bytes,
    *,
    image_limit: int = IMAGE_LIMIT,
    root: Path = ROOT,
    hirsel: Path | None = None,
) -> dict:
    """Verify a linked macOS 26 arm64 Mach-O executable via native `hirsel`."""
    cli = _staged_hirsel(hirsel, root=root)
    with tempfile.TemporaryDirectory(prefix="hirsel-darwin-verify-") as tmp:
        img_path = Path(tmp) / "dev-control"
        img_path.write_bytes(image)
        cmd = [
            str(cli),
            "self-host",
            "darwin-verify",
            "--image",
            str(img_path),
            "--image-limit",
            str(image_limit),
            "--repo",
            str(root),
            "--json",
        ]
        home = os.environ.get("HOME", "")
        if home:
            cmd.extend(["--home", home])
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise Refused(proc.stderr.strip() or f"hirsel self-host darwin-verify failed ({proc.returncode})")
        return json.loads(proc.stdout)


def _build_darwin(
    root: Path,
    flags: tuple[str, ...],
    materialize: Path | None,
    cache: NativeBuildCache | None,
) -> BuildResult:
    kit = ensure_darwin_kit(root=root)
    tbd_bytes: bytes = kit["tbd_bytes"]
    tbd_sha256: str = kit["tbd_sha256"]
    lld_path: Path = kit["lld"]
    lld_sha256: str = kit["lld_sha256"]

    def run_with_cache(active_cache: NativeBuildCache) -> BuildResult:
        with tempfile.TemporaryDirectory(prefix="hirsel-dev-control-driver-") as tmp:
            driver_path = Path(tmp) / "driver"
            built_driver = producer.cached_driver(active_cache, root / "compiler", driver_path)
            driver_sha256 = built_driver.digest
            spec = ComponentSpec(
                name="dev-control",
                units=tuple((module, root / rel) for module, rel in DEV_CONTROL_UNITS),
                flags=flags,
                deps=(
                    ("driver", driver_sha256),
                    ("darwin-libsystem-tbd", tbd_sha256),
                    ("darwin-lld", lld_sha256),
                ),
                target=DARWIN_TRIPLE,
            )

            def layout(_seed: dict, resolved: list[tuple[str, bytes]], _work: Path) -> bytes:
                if sha256_file(driver_path) != driver_sha256:
                    raise Refused("compiler driver changed during Darwin dev-control layout")
                args = [
                    "standalone",
                    "--shell",
                    str(len(tbd_bytes)),
                    "--descriptor",
                    tbd_sha256,
                    *flags,
                    *(f"{name}:{len(text)}" for name, text in resolved),
                ]
                proc = subprocess.run(
                    [*isolated_command(driver_path), *args],
                    input=tbd_bytes + b"".join(text for _, text in resolved),
                    capture_output=True,
                )
                if sha256_file(driver_path) != driver_sha256:
                    raise Refused("compiler driver changed after Darwin dev-control layout")
                if proc.returncode != 0 or proc.stderr or not proc.stdout:
                    err = proc.stderr.decode("utf-8", errors="replace").strip()
                    raise Refused(f"Darwin dev-control object layout failed ({proc.returncode}): {err}")
                linked = darwin_link_macho(proc.stdout, tbd_bytes, lld_path, lld_sha256=lld_sha256, root=root)
                darwin_verify_macho(linked, image_limit=IMAGE_LIMIT, root=root)
                return linked

            result = active_cache.build_component(spec, materialize=materialize, mode=0o555, builder=layout)
            darwin_verify_macho(result.data, image_limit=IMAGE_LIMIT, root=root)
            return result

    if cache is not None:
        return run_with_cache(cache)
    with NativeBuildCache.open() as opened:
        return run_with_cache(opened)


def build(
    root: Path = ROOT,
    *,
    target: str = empty_shell.TRIPLE,
    materialize: Path | None = None,
    cache: NativeBuildCache | None = None,
    driver: Path | None = None,
    driver_digest: str | None = None,
) -> BuildResult:
    """Build and cache the Direct `dev-control` executable for `target`."""
    flags = grant_flags(target)
    if target == DARWIN_TRIPLE:
        return _build_darwin(root, flags, materialize, cache)
    shell_info = empty_shell.ensure_empty_shell(target=target)
    shell_path: Path = shell_info["shell"]
    receipt = shell_info["receipt"]
    shell_bytes = shell_path.read_bytes()
    descriptor = receipt["descriptor_digest"]
    shell_sha256 = receipt["image_sha256"]
    if sha256_bytes(shell_bytes) != shell_sha256:
        raise Refused(f"empty shell at {shell_path} changed after verification")

    def run_with_cache(active_cache: NativeBuildCache) -> BuildResult:
        with tempfile.TemporaryDirectory(prefix="hirsel-dev-control-driver-") as tmp:
            if driver is not None and driver_digest is not None:
                driver_path = driver
                driver_sha256 = driver_digest
            else:
                driver_path = Path(tmp) / "driver"
                built_driver = producer.cached_driver(active_cache, root / "compiler", driver_path)
                driver_sha256 = built_driver.digest
            spec = ComponentSpec(
                name="dev-control",
                units=tuple((module, root / rel) for module, rel in DEV_CONTROL_UNITS),
                flags=flags,
                deps=(
                    ("driver", driver_sha256),
                    ("empty-shell", shell_sha256),
                    ("empty-shell-descriptor", descriptor),
                ),
                target=target,
            )

            def layout(_seed: dict, resolved: list[tuple[str, bytes]], _work: Path) -> bytes:
                if sha256_file(driver_path) != driver_sha256:
                    raise Refused("compiler driver changed during dev-control layout")
                args = [
                    "standalone",
                    "--shell",
                    str(len(shell_bytes)),
                    "--descriptor",
                    descriptor,
                    *flags,
                    *(f"{name}:{len(text)}" for name, text in resolved),
                ]
                proc = subprocess.run(
                    [*isolated_command(driver_path), *args],
                    input=shell_bytes + b"".join(text for _, text in resolved),
                    capture_output=True,
                )
                if sha256_file(driver_path) != driver_sha256:
                    raise Refused("compiler driver changed after dev-control layout")
                if proc.returncode != 0 or proc.stderr or not proc.stdout:
                    err = proc.stderr.decode("utf-8", errors="replace").strip()
                    raise Refused(f"dev-control standalone layout failed ({proc.returncode}): {err}")
                verify_elf(proc.stdout, target)
                return proc.stdout

            result = active_cache.build_component(spec, materialize=materialize, mode=0o555, builder=layout)
            verify_elf(result.data, target)
            return result

    if cache is not None:
        return run_with_cache(cache)
    with NativeBuildCache.open() as opened:
        return run_with_cache(opened)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", default=empty_shell.TRIPLE, choices=TARGETS,
                        help="target triple to build dev-control for")
    parser.add_argument("--output", type=Path, help="materialize the verified executable at this path")
    parser.add_argument("--check", action="store_true",
                        help="verify built image via tools/tests/dev_control_fd.py on x86_64")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="hirsel-dev-control-") as tmp:
        dest = args.output if args.output is not None else (Path(tmp) / "dev-control" if args.check else None)
        result = build(ROOT, target=args.target, materialize=dest)
        print(f"{args.target} {result.digest} {len(result.data)} hit={int(result.hit)} key={result.key}")
        if args.check:
            assert dest is not None
            if args.target == DARWIN_TRIPLE:
                raise Refused(
                    "--check executes natively on x86_64-unknown-linux-gnu; "
                    "run tools/tests/dev_control_fd.py on an Apple Silicon macOS 26 host"
                )
            if args.target != empty_shell.TRIPLE:
                raise Refused("--check executes natively on x86_64-unknown-linux-gnu; use tools/tests/arm_metadata.py for aarch64")
            proc = subprocess.run(
                [sys.executable, "-B", str(ROOT / "tools/tests/dev_control_fd.py"), str(dest), result.digest],
                cwd=ROOT,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                raise Refused(proc.stderr.strip() or proc.stdout.strip() or f"dev_control_fd exited {proc.returncode}")
            print(proc.stdout, end="")


if __name__ == "__main__":
    try:
        main()
    except (OSError, Refused, subprocess.CalledProcessError) as exc:
        sys.exit(f"dev-control: {exc}")
