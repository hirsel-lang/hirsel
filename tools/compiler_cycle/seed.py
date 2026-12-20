"""Capture the compiler package in canonical standalone input order, check ELF ABI profiles and stage the pinned seed CLI."""

from __future__ import annotations

from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import sys
import tarfile
import tempfile

from tools.lib.hashutil import fetch_verified, sha256_file

from .errors import Refused

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "compiler/hirsel-compiler"


def hcfg_list(text: str, key: str) -> str | None:
    """Return the body of the top-level `key: [...]` field of an hcfg text, or None."""
    m = re.search(rf"^    {key}:\s*\[", text, re.M)
    if not m:
        return None
    depth, quoted = 1, False
    for at in range(m.end(), len(text)):
        c = text[at]
        if quoted:
            quoted = c != '"' or text[at - 1] == "\\"
        elif c == '"':
            quoted = True
        elif c == "[":
            depth += 1
        elif c == "]":
            depth -= 1
            if depth == 0:
                return text[m.end():at]
    raise Refused(f"unterminated `{key}` list")


def _package_inventory(package: Path, *, select=None) -> tuple[str, list[tuple[Path, str]]]:
    config = package / "hirsel.hcfg"
    if not config.is_file():
        raise Refused(f"missing input: {config}")
    text = config.read_text().split("\n    tests:", 1)[0]
    units: list[tuple[Path, str]] = []
    deps = hcfg_list(text, "dependencies") or ""
    for alias, kind, body in re.findall(r'\(\s*"([^"]+)",\s*(\w+)\((.*?)\)\s*,?\s*\)', deps, re.S):
        path = re.search(r'path:\s*"([^"]+)"', body)
        if kind != "Path" or not path:
            raise Refused(f"{config}: dependency `{alias}` is not a path dependency")
        dep = (package / path.group(1)).resolve()
        dep_config = dep / "hirsel.hcfg"
        if not dep_config.is_file():
            raise Refused(f"missing input: {dep_config}")
        dep_text = dep_config.read_text().split("\n    tests:", 1)[0]
        if (hcfg_list(dep_text, "dependencies") or "").strip():
            raise Refused(f"{dep_config}: a path dependency with dependencies of its own")
        units += [
            (dep / f, f"{alias}.{u}")
            for f, u in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', hcfg_list(dep_text, "sources") or "")
        ]
    for file, unit in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', hcfg_list(text, "sources") or ""):
        if select is None or select(file, unit):
            units.append((package / file, unit))
    if not units:
        raise Refused(f"{config}: no sources")
    missing = [str(path) for path, _ in units if not path.is_file()]
    if missing:
        raise Refused("missing input: " + ", ".join(missing))
    return text, units


def package_units(package: Path | str) -> list[tuple[Path, str]]:
    """`(path, unit)` for every source of `package`, path dependencies first, as `hirsel.hcfg` orders them."""
    return _package_inventory(Path(package))[1]


@dataclass(frozen=True)
class GuestProducer:
    """One frozen input for the Direct worker and its private Path reference."""

    manifest: str
    sources: tuple[tuple[Path, str, bytes], ...]

    @property
    def units(self) -> tuple[tuple[str, bytes], ...]:
        return tuple((unit, data) for _, unit, data in self.sources)

    @property
    def identity(self) -> bytes:
        digest = hashlib.sha256(b"hirsel.guest-producer.v1\0")
        digest.update(hashlib.sha256(self.manifest.encode()).digest())
        for path, unit, data in self.sources:
            for field in (path.as_posix().encode(), unit.encode(), data):
                digest.update(len(field).to_bytes(8, "little"))
                digest.update(field)
        return digest.digest()

    def write_package(self, directory: Path | str) -> None:
        """Stage beside the reference worker's existing path dependencies."""
        directory = Path(directory).resolve()
        directory.mkdir()
        for path, unit, data in self.sources:
            if path.parts[0] == "hirsel-compiler":
                dest = directory / path.relative_to("hirsel-compiler")
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
        (directory / "hirsel.hcfg").write_text(self.manifest)
        staged = tuple(
            (path.relative_to(directory.parent), unit, path.read_bytes())
            for path, unit in package_units(directory)
        )
        if staged != self.sources:
            raise Refused("reference guest producer differs from Direct input")


def guest_producer(package: Path | str = PACKAGE) -> GuestProducer:
    """Select the closed checker from the compiler inventory, preserving source order."""
    package = Path(package).resolve()
    modules = {"ir", "types", "check", "patterns", "intrinsic", "pack_export", "driver", "diagnostic", "closed", "test_selection"}

    def selected(file: str, unit: str) -> bool:
        name = Path(file).name
        return (unit in modules or (unit == "release" and name == "release_address.hirsel")
                or (unit == "standalone" and name == "standalone_sha256.hirsel")
                or (unit == "native" and name == "native_par.hirsel"))

    text, inventory = _package_inventory(package, select=selected)
    sources = []
    for path, unit in inventory:
        if unit.startswith(("source.", "unicode_text.")):
            expected = "hirsel-source" if unit.startswith("source.") else "hirsel-unicode-text"
            if path.parent != package.parent / expected:
                raise Refused(f"unexpected guest source dependency: {path}")
        elif path.parent != package:
            raise Refused(f"unexpected guest producer path: {path}")
        sources.append((path.relative_to(package.parent), unit, path.read_bytes()))
    rows = "".join(
        f'        ("{path.relative_to(package.name)}", "{unit}"),\n'
        for path, unit, _ in sources
        if path.parts[0] == package.name
    )
    manifest = text.replace(hcfg_list(text, "sources") or "", "\n" + rows + "    ", 1) + "\n)\n"
    return GuestProducer(manifest, tuple(sources))


def elf_dependencies(data: bytes) -> tuple[list[bytes], list[str]]:
    """Read x86-64 ELF program headers for PT_INTERP and DT_NEEDED."""
    if data[:7] != b"\x7fELF\x02\x01\x01" or data[18:20] != b"\x3e\0":
        raise ValueError("expected an x86-64 ELF")
    (phoff,) = struct.unpack_from("<Q", data, 32)
    stride, count = struct.unpack_from("<HH", data, 54)
    if stride != 56 or not count or phoff + count * stride > len(data):
        raise ValueError("invalid program headers")
    loads, interpreters, needed = [], [], []
    strings = None
    for at in range(phoff, phoff + count * stride, stride):
        kind, _, offset, address, _, size = struct.unpack_from("<IIQQQQ", data, at)
        if offset + size > len(data):
            raise ValueError("truncated segment")
        if kind == 1:
            loads.append((address, offset, size))
        elif kind == 3:
            interpreters.append(data[offset : offset + size])
        elif kind == 2:
            for tag, value in struct.iter_unpack("<QQ", data[offset : offset + size]):
                if tag == 0:
                    break
                if tag == 1:
                    needed.append(value)
                if tag == 5:
                    strings = value
                if tag in (15, 29):
                    raise ValueError("unexpected runtime search path")
    names = []
    if needed:
        if strings is None:
            raise ValueError("missing dynamic string table")
        (base,) = [offset + strings - addr for addr, offset, size in loads if addr <= strings < addr + size]
        for index in needed:
            names.append(data[base + index : data.index(b"\0", base + index)].decode("ascii"))
    return interpreters, sorted(names)


def check_empty_image(path: Path) -> None:
    try:
        if elf_dependencies(path.read_bytes()) != ([b"/lib64/ld-linux-x86-64.so.2\0"], ["libc.so.6"]):
            raise Refused(f"{path.name} requires dependencies outside the empty shell")
    except (ValueError, struct.error) as error:
        raise Refused(f"invalid {path.name} ELF: {error}") from error


def read_sources(compiler_root: Path):
    """Snapshot the verification inputs in the driver's unit order."""
    compiler_root = compiler_root.resolve()
    units = []
    manifests = {compiler_root / "hirsel.hcfg", compiler_root / "hirsel.lock"}
    seen = set()
    for path, name in package_units(compiler_root / "hirsel-compiler"):
        resolved = path.resolve()
        if not resolved.is_relative_to(compiler_root) or resolved in seen:
            raise Refused(f"duplicate or out-of-tree source: {resolved}")
        seen.add(resolved)
        manifests.add(resolved.parent / "hirsel.hcfg")
        units.append((name, resolved.read_bytes()))
    if any(path.is_symlink() or not path.is_file() for path in manifests):
        raise Refused("missing or symlinked compiler manifest")
    return {path: path.read_bytes() for path in manifests}, units


NATIVE_HELPERS = ("pack_host", "hirsel-fault-laws")
NATIVE_SEEDS = {
    ("linux", "x86_64"): {
        "url": "https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-4fd323e2/hirsel-seed-x86_64-unknown-linux-gnu.tar.gz",
        "archive_sha256": "0a4a56b0701323c909bd79b647814c6e682bb560fac1025b2884afb1810c7705",
        "executable_sha256": "595fc3d07c6e275a44a54adeb3ddb1fa2583c67d5653a01652b18cdb400903c7",
    },
}


def native_seed_pin() -> tuple[str, dict]:
    """The host's seed pin: `HIRSEL_SEED_<OS>_<ARCH>` (JSON) or the checked-in NATIVE_SEEDS entry."""
    host = (sys.platform, os.uname().machine)
    variable = f"HIRSEL_SEED_{host[0]}_{host[1]}".upper()
    supplied = os.environ.get(variable)
    pin = json.loads(supplied) if supplied else NATIVE_SEEDS.get(host)
    if not isinstance(pin, dict) or not isinstance(pin.get("url"), str) or not pin["url"] or not all(
            isinstance(pin.get(key), str) and re.fullmatch("[a-f0-9]{64}", pin[key])
            for key in ("archive_sha256", "executable_sha256")):
        raise Refused(f"no pinned native Hirsel seed for {host}. Set {variable} to the host seed pin.")
    return variable, pin


def stage_seed_cli(archive: Path, pin: dict, variable: str, *, scratch: Path, root: Path = ROOT) -> Path:
    """Stage native_cli_dir from a verified seed archive and move the seed's host helpers beside it.

    `scratch` must share a filesystem with the checkout: the helpers are renamed into place."""
    def staged_mode(member, destination):
        # The launcher requires a private toolchain directory even under umask 0002.
        if not (member.isdir() or member.isfile()):
            raise Refused(f"unexpected native seed member: {member.name}")
        return tarfile.data_filter(member, destination).replace(mode=member.mode & 0o700)

    from . import cache

    if archive.is_symlink() or sha256_file(archive) != pin["archive_sha256"]:
        raise Refused("native Hirsel seed archive checksum mismatch")
    with tempfile.TemporaryDirectory(prefix="native-", dir=scratch) as work:
        with tarfile.open(archive) as source:
            source.extractall(work, filter=staged_mode)
        seed = Path(work) / "hirsel"
        if seed.is_symlink() or sha256_file(seed) != pin["executable_sha256"]:
            raise Refused("native Hirsel executable checksum mismatch")
        destination = cache.native_cli_dir(root)
        helpers = seed.parent / "toolchain/libexec/hirsel"
        for name in NATIVE_HELPERS:
            path = helpers / name
            if not path.is_file() or not os.access(path, os.X_OK):
                raise Refused(f"{variable} archive lacks executable toolchain/libexec/hirsel/{name}")
        tasks = launcher = None
        if (sys.platform, os.uname().machine) == ("linux", "x86_64"):
            tasks = (seed.parent / "toolchain/tasks-shell").read_bytes()
            launcher = (seed.parent / "toolchain/launcher-shell").read_bytes()
        try:
            cache.stage_shell_kit(destination, root=root, tasks_shell=tasks, launcher_shell=launcher, seed=seed)
        except Refused:
            shutil.rmtree(destination, ignore_errors=True)
            raise
        staged = destination / "hirsel"
        if not staged.is_file() or not os.access(staged, os.X_OK) or not (destination / "toolchain/launcher-shell").is_file():
            raise Refused(f"incomplete native CLI stage in {destination}")
        output = destination / "libexec/hirsel"
        output.mkdir(parents=True, exist_ok=True)
        for name in NATIVE_HELPERS:
            os.replace(helpers / name, output / name)
        return staged


def fetch_seed_cli(root: Path = ROOT) -> Path:
    """Download the pinned seed and stage this checkout's native CLI with it; no Buck2 or Cargo state."""
    variable, pin = native_seed_pin()
    scratch = root / "target"
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="seed-", dir=scratch) as work:
        archive = Path(work) / "seed.tar.gz"
        fetch_verified(pin["url"], archive, sha256=pin["archive_sha256"])
        return stage_seed_cli(archive, pin, variable, scratch=scratch, root=root)
