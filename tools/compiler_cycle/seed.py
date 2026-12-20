"""Capture the compiler package in canonical standalone input order, check ELF ABI profiles and stage the pinned seed CLI."""

from __future__ import annotations

from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import struct
import sys
import tarfile
import tempfile

from tools.lib.hashutil import fetch_verified, sha256_bytes, sha256_file, sha256_json

from .errors import Refused

ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / "compiler/hirsel-compiler"
BWRAP = "/usr/bin/bwrap"
TRIPLE = "x86_64-unknown-linux-gnu"
LOADER = "/lib64/ld-linux-x86-64.so.2"
EMPTY_LIBRARIES = ("libc.so.6",)
LIBRARIES = ("libc.so.6", "libpthread.so.0", "libdl.so.2")
PROFILES = {
    "static": ([], []),
    "empty": ([LOADER.encode() + b"\0"], list(EMPTY_LIBRARIES)),
    "full": ([LOADER.encode() + b"\0"], sorted((*LIBRARIES, Path(LOADER).name))),
}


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
        return (unit in modules or (unit == "standalone" and name == "standalone_sha256.hirsel")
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


def check_abi(data: bytes, profile: str, role: str) -> None:
    expected = PROFILES.get(profile)
    if expected is None:
        raise ValueError(f"{role} ABI: unknown ABI profile {profile!r}")
    try:
        if elf_dependencies(data) != expected:
            raise ValueError(f"runtime dependencies differ from kit (expected {profile} profile)")
    except (ValueError, struct.error) as error:
        raise ValueError(f"{role} ABI: {error}") from error


def _elf_section(data: bytes, target_name: bytes) -> bytes | None:
    if len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01" or data[18:20] != b"\x3e\0":
        raise ValueError("expected an x86-64 ELF")
    (shoff,) = struct.unpack_from("<Q", data, 40)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", data, 58)
    if shentsize < 64 or not shnum or shstrndx >= shnum or shoff + shnum * shentsize > len(data):
        raise ValueError("invalid section headers")
    _, _, _, _, str_off, str_sz, *_ = struct.unpack_from("<IIQQQQIIQQ", data, shoff + shstrndx * shentsize)
    if str_off + str_sz > len(data):
        raise ValueError("truncated section string table")
    shstr = data[str_off : str_off + str_sz]
    found = None
    for i in range(shnum):
        name_off, kind, _, _, off, sz, *_ = struct.unpack_from("<IIQQQQIIQQ", data, shoff + i * shentsize)
        end = shstr.find(b"\0", name_off)
        if end < 0:
            raise ValueError("unterminated section name")
        if shstr[name_off:end] == target_name:
            if found is not None:
                raise ValueError(f"duplicate section {target_name.decode()}")
            if kind != 8 and off + sz > len(data):
                raise ValueError(f"truncated section {target_name.decode()}")
            found = b"" if kind == 8 else data[off : off + sz]
    return found


def shell_abi(shell: bytes, descriptor: str) -> str:
    """Derive the exact ABI profile ('empty' or 'full') from an approved shell and descriptor."""
    if not isinstance(descriptor, str) or not re.fullmatch("[0-9a-f]{64}", descriptor):
        raise ValueError("invalid shell descriptor")
    self_hosting = str(ROOT / "tools/self-hosting")
    if self_hosting not in sys.path:
        sys.path.insert(0, self_hosting)
    import empty_shell_laws

    names = _elf_section(shell, b".hirsel_host_names")
    task_abi = _elf_section(shell, b".hirsel_task_abi")
    if names is None:
        raise ValueError("target shell ABI: missing .hirsel_host_names section")
    if len(names) == 0 or task_abi == empty_shell_laws.EMPTY_ABI_TEXT:
        try:
            info = empty_shell_laws.read_empty_shell(TRIPLE, shell)
        except empty_shell_laws.ShellRefusal as error:
            raise ValueError(f"target shell ABI: {error}") from error
        if info["descriptor_digest"] != descriptor:
            raise ValueError("registered shell descriptor differs from pin")
        check_abi(shell, "empty", "target shell")
        return "empty"
    check_abi(shell, "full", "target shell")
    return "full"


def read_sources(compiler_root: Path) -> tuple[dict, list[tuple[str, bytes]]]:
    """Hash the same bytes we pass to the compiler."""
    compiler_root = Path(compiler_root).resolve()
    package_dir = compiler_root / "hirsel-compiler"
    if not package_dir.is_dir():
        raise Refused(f"missing compiler package directory: {package_dir}")

    try:
        units = package_units(package_dir)
    except Exception as exc:
        raise Refused(f"source closure failed: {exc}") from None

    sources = []
    seen_logical: set[str] = set()
    entries: list[dict] = []
    manifest_files: set[Path] = set()

    for extra in (compiler_root / "hirsel.hcfg", compiler_root / "hirsel.lock"):
        if extra.is_file():
            manifest_files.add(extra.resolve())

    for src_path, unit_name in units:
        resolved = src_path.resolve()
        try:
            logical = resolved.relative_to(compiler_root).as_posix()
        except ValueError:
            raise Refused(f"source escapes compiler root: {resolved}") from None
        if logical in seen_logical:
            raise Refused(f"duplicate logical source input: {logical}")
        seen_logical.add(logical)
        data = resolved.read_bytes()
        sources.append((unit_name, data))
        manifest_files.add((resolved.parent / "hirsel.hcfg").resolve())
        entries.append(
            {
                "role": "source",
                "unit": unit_name,
                "logical_path": logical,
                "bytes": len(data),
                "sha256": sha256_bytes(data),
            }
        )

    for cfg in sorted(manifest_files):
        if not cfg.is_file():
            raise Refused(f"missing manifest input: {cfg}")
        try:
            logical = cfg.relative_to(compiler_root).as_posix()
        except ValueError:
            raise Refused(f"manifest escapes compiler root: {cfg}") from None
        entries.append(
            {
                "role": "manifest",
                "unit": "",
                "logical_path": logical,
                "bytes": cfg.stat().st_size,
                "sha256": sha256_file(cfg),
            }
        )

    entries.sort(key=lambda item: (item["role"], item["logical_path"], item["unit"]))
    return {
        "package": "hirsel-compiler",
        "unit_count": len(units),
        "entry_count": len(entries),
        "manifest_sha256": sha256_json(entries, compact=True),
        "entries": entries,
    }, sources


NATIVE_HELPERS = ("pack_host", "hirsel-fault-laws")
NATIVE_SEEDS = {
    ("linux", "x86_64"): {
        "url": "https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-6cf9eba5/hirsel-seed-x86_64-unknown-linux-gnu.tar.gz",
        "archive_sha256": "0167d9a46d72696096819ae6ab96e6e68882646d94abd1a70c0dc9e4ba65cac6",
        "executable_sha256": "de1757f12bca69cfdaa496fbccd5cb1f5f3ed0888beaf28ba940f2bf8a62baa4",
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
        tasks = None
        if (sys.platform, os.uname().machine) == ("linux", "x86_64"):
            tasks = (seed.parent / "toolchain/tasks-shell").read_bytes()
        try:
            cache.stage_hirsel(destination, root=root, refresh_units=False, tasks_shell=tasks, seed=seed)
        except Refused as exc:
            # The seed's Tasks shell lags once HEAD bumps a shell export; stage without it, as stage_native_cli does.
            if tasks is None or "invalid --tasks-shell: standalone.read_shell refused" not in str(exc):
                raise
            cache.stage_hirsel(destination, root=root, refresh_units=False, tasks_shell=None, seed=seed)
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
