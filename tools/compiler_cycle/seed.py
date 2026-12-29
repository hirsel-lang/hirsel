"""Capture the compiler package in canonical standalone input order, check ELF and Mach-O image profiles and stage the pinned seed CLI."""

from __future__ import annotations

from contextlib import contextmanager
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


def hdata_list(text: str, key: str) -> str | None:
    """Return the body of the top-level `key: [...]` field of an hdata text, or None."""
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


def _path_dependencies(config: Path, text: str) -> list[tuple[str, str]]:
    """`(alias, path)` for each path dependency in manifest order. Toolchain dependencies add no units."""
    found = []
    for alias, kind, body in re.findall(r'\(\s*"([^"]+)",\s*(\w+)\((.*?)\)\s*,?\s*\)',
                                        hdata_list(text, "dependencies") or "", re.S):
        path = re.search(r'path:\s*"([^"]+)"', body)
        if kind == "Path" and path:
            found.append((alias, path.group(1)))
        elif kind != "Toolchain":
            raise Refused(f"{config}: dependency `{alias}` is neither a path nor a toolchain dependency")
    return found


def _package_inventory(package: Path, *, select=None) -> tuple[str, list[tuple[Path, str]]]:
    config = package / "hirsel.hdata"
    if not config.is_file():
        raise Refused(f"missing input: {config}")
    text = config.read_text().split("\n    tests:", 1)[0]
    units: list[tuple[Path, str]] = []
    for alias, relative in _path_dependencies(config, text):
        dep = (package / relative).resolve()
        dep_config = dep / "hirsel.hdata"
        if not dep_config.is_file():
            raise Refused(f"missing input: {dep_config}")
        dep_text = dep_config.read_text().split("\n    tests:", 1)[0]
        if _path_dependencies(dep_config, dep_text):
            raise Refused(f"{dep_config}: a path dependency with path dependencies of its own")
        units += [
            (dep / f, f"{alias}.{u}")
            for f, u in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', hdata_list(dep_text, "sources") or "")
        ]
    for file, unit in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', hdata_list(text, "sources") or ""):
        if select is None or select(file, unit):
            units.append((package / file, unit))
    if not units:
        raise Refused(f"{config}: no sources")
    missing = [str(path) for path, _ in units if not path.is_file()]
    if missing:
        raise Refused("missing input: " + ", ".join(missing))
    return text, units


def package_units(package: Path | str) -> list[tuple[Path, str]]:
    """`(path, unit)` for every source of `package`, path dependencies first, as `hirsel.hdata` orders them."""
    return _package_inventory(Path(package))[1]


@dataclass(frozen=True)
class GuestProducer:
    """One frozen input for the native worker and its private Path reference."""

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
        (directory / "hirsel.hdata").write_text(self.manifest)
        staged = tuple(
            (path.relative_to(directory.parent), unit, path.read_bytes())
            for path, unit in package_units(directory)
        )
        if staged != self.sources:
            raise Refused("reference guest producer differs from native input")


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
    manifest = text.replace(hdata_list(text, "sources") or "", "\n" + rows + "    ", 1) + "\n)\n"
    return GuestProducer(manifest, tuple(sources))


def elf_dependencies(data: bytes, machine: str) -> tuple[list[bytes], list[str]]:
    """Read `machine`'s ELF program headers for PT_INTERP and DT_NEEDED."""
    if data[:7] != b"\x7fELF\x02\x01\x01" or data[18:20] != {"x86_64": b"\x3e\0", "aarch64": b"\xb7\0"}[machine]:
        raise ValueError(f"expected an {machine} ELF")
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


def macho_dependencies(data: bytes) -> list[str]:
    """Read a signed arm64 Mach-O executable's load commands for its linked dylibs."""
    magic, cpu, _, filetype, count, size = struct.unpack_from("<IiiIII", data, 0)
    if magic != 0xFEEDFACF or cpu != 0x0100000C or filetype != 2:
        raise ValueError("expected an arm64 Mach-O executable")
    at, end = 32, 32 + size
    if end > len(data):
        raise ValueError("truncated load commands")
    names, signed = [], False
    for _ in range(count):
        kind, length = struct.unpack_from("<II", data, at)
        if length < 8 or at + length > end:
            raise ValueError("invalid load command")
        if kind == 0x1D:  # LC_CODE_SIGNATURE: arm64 macOS runs only signed code, ad hoc included.
            signed = True
        elif kind in (0xC, 0x80000018, 0x8000001F):  # LC_LOAD_DYLIB, LC_LOAD_WEAK_DYLIB, LC_REEXPORT_DYLIB
            (offset,) = struct.unpack_from("<I", data, at + 8)
            names.append(data[at + offset : at + length].split(b"\0", 1)[0].decode("ascii"))
        elif kind == 0x8000001C:  # LC_RPATH
            raise ValueError("unexpected runtime search path")
        at += length
    if not signed:
        raise ValueError("missing code signature")
    return sorted(names)


LINUX_LOADERS = {"x86_64": b"/lib64/ld-linux-x86-64.so.2\0", "aarch64": b"/lib/ld-linux-aarch64.so.1\0"}


def check_seed_image(path: Path, host: tuple[str, str]) -> None:
    """Refuse a seed executable that cannot run standalone on `host`.

    Linux takes an ELF for its machine that is static or links only glibc.
    macOS arm64 takes a signed arm64 Mach-O that links only libSystem."""
    try:
        data = path.read_bytes()
        if host in (("linux", "x86_64"), ("linux", "aarch64")):
            links = elf_dependencies(data, host[1])
            ok = links in (([], []), ([LINUX_LOADERS[host[1]]], ["libc.so.6", "libpthread.so.0"]))
        elif host == ("darwin", "arm64"):
            links = macho_dependencies(data)
            ok = links in (
                ["/usr/lib/libSystem.B.dylib"],
                [
                    "/System/Library/Frameworks/CoreFoundation.framework/Versions/A/CoreFoundation",
                    "/System/Library/Frameworks/Security.framework/Versions/A/Security",
                    "/usr/lib/libSystem.B.dylib",
                ],
            )
        else:
            raise Refused(f"no native seed image profile for {host}")
    except (ValueError, struct.error) as error:
        raise Refused(f"invalid native Hirsel seed executable for {host}: {error}") from error
    if not ok:
        raise Refused(f"native Hirsel seed executable for {host} links outside its image profile: {links}")


def _reached_modules(own: list[bytes], modules: dict[str, dict[str, list[bytes]]]) -> set[tuple[str, str]]:
    """The `(alias, module)` pairs of the dependencies `modules` that `own` reaches, directly or through one another.

    Follows `split_reached` in tools/self-hosting/prepared_self_host_sources.hirsel: `alias.module` in the
    package's files and `module.` in a dependency's. A name in a string or a trailing comment counts too."""
    def names(data: bytes, pattern: str) -> set[tuple[str, ...]]:
        code = re.sub(r"(?m)^\s*//.*$", "", data.decode("utf-8"))
        return {match.groups() for match in re.finditer(pattern, code)}

    aliases = "|".join(map(re.escape, modules))
    pending = {pair for data in own for pair in names(data, rf"(?<![\w.])({aliases})\s*\.\s*(\w+)")}
    reached = set()
    while pending:
        alias, module = pair = pending.pop()
        if pair in reached or module not in modules[alias]:
            continue
        reached.add(pair)
        pending |= {(alias, name) for data in modules[alias][module]
                    for name, in names(data, r"(?<![\w.])(\w+)\s*\.")}
    return reached


def read_sources(compiler_root: Path):
    """Snapshot every compiler input, and the units among them that the native bootstrap compiles.

    The bootstrap passes no standard library: the compiler carries the parts of `std` it uses. A dependency
    module that the compiler never reaches may use more of `std`, so it is in the snapshot but is no unit."""
    compiler_root = compiler_root.resolve()
    inputs = {path: b"" for path in (compiler_root / "hirsel.hdata", compiler_root / "hirsel.lock")}
    sources, own, modules = [], [], {}
    for path, name in package_units(compiler_root / "hirsel-compiler"):
        resolved = path.resolve()
        if not resolved.is_relative_to(compiler_root) or resolved in inputs:
            raise Refused(f"duplicate or out-of-tree source: {resolved}")
        package, file = resolved.relative_to(compiler_root).as_posix().split("/", 1)
        inputs[compiler_root / package / "hirsel.hdata"] = b""
        inputs[resolved] = data = resolved.read_bytes()
        if package == "hirsel-compiler":
            pair = None
            own.append(data)
        else:
            pair = alias, module = tuple(name.split(".", 1))
            modules.setdefault(alias, {}).setdefault(module, []).append(data)
            file = f"{alias}/{file}"
        sources.append((pair, f"{name}={file}", data))
    for path in inputs:
        if path.name in ("hirsel.hdata", "hirsel.lock"):
            if path.is_symlink() or not path.is_file():
                raise Refused("missing or symlinked compiler manifest")
            inputs[path] = path.read_bytes()
    reached = _reached_modules(own, modules)
    return inputs, [(name, data) for pair, name, data in sources if pair is None or pair in reached]


# Host helpers each seed carries for the CI jobs on that host.
NATIVE_HELPERS = {
    ("linux", "x86_64"): (),
    ("linux", "aarch64"): (),
    ("darwin", "arm64"): (),
}
NATIVE_SEEDS = {
    ("linux", "x86_64"): {
        "url": "https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-3da3a31e/hirsel-seed-x86_64-unknown-linux-gnu.tar.gz",
        "archive_sha256": "38ce7ee2a841f5fd6c06a56ecbab89a44ad86c6f8722be8b5c1e13662b367252",
        "executable_sha256": "56ae4673b593ea91e6debfa46ced4cc18fb1c5cc14020d935a0e3c1245420555",
    },
    ("linux", "aarch64"): {
        "url": "https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-3da3a31e/hirsel-seed-aarch64-unknown-linux-gnu.tar.gz",
        "archive_sha256": "f17b8a7b5642cd2adcfe8911c922c81023ee4eefd497a245d43bd0a99cdfbe2f",
        "executable_sha256": "00f6aa11f1d5aeef2dd87839102fe43f16dc32ec4b54c822cbc6dc920de12f6c",
    },
    ("darwin", "arm64"): {
        "url": "https://github.com/hirsel-lang/hirsel/releases/download/bootstrap-3da3a31e/hirsel-seed-aarch64-apple-darwin.tar.gz",
        "archive_sha256": "1743c2989ddb2b383bf70d79d6f17dccc65b1fb7aef7f6ea4e8ca0a2ad828de0",
        "executable_sha256": "0ea9048c158a2faf6a2fd36fae360c04ebc2b171289ab951de55b30af6a7a0ba",
    },
}


def native_host() -> tuple[str, str]:
    return sys.platform, os.uname().machine


def native_seed_pin() -> tuple[str, dict]:
    """The host's seed pin: `HIRSEL_SEED_<OS>_<ARCH>` (JSON) or the checked-in NATIVE_SEEDS entry."""
    host = native_host()
    variable = f"HIRSEL_SEED_{host[0]}_{host[1]}".upper()
    supplied = os.environ.get(variable)
    pin = json.loads(supplied) if supplied else NATIVE_SEEDS.get(host)
    if not isinstance(pin, dict) or not isinstance(pin.get("url"), str) or not pin["url"] or not all(
            isinstance(pin.get(key), str) and re.fullmatch("[a-f0-9]{64}", pin[key])
            for key in ("archive_sha256", "executable_sha256")):
        raise Refused(f"no pinned native Hirsel seed for {host}. Set {variable} to the host seed pin.")
    return variable, pin


@contextmanager
def unpacked_seed(archive: Path, pin: dict, *, scratch: Path):
    """The verified seed executable, unpacked with its toolchain below `scratch` until the block ends."""
    def staged_mode(member, destination):
        # The launcher requires a private toolchain directory even under umask 0002.
        if not (member.isdir() or member.isfile()):
            raise Refused(f"unexpected native seed member: {member.name}")
        return tarfile.data_filter(member, destination).replace(mode=member.mode & 0o700)

    if archive.is_symlink() or sha256_file(archive) != pin["archive_sha256"]:
        raise Refused("native Hirsel seed archive checksum mismatch")
    with tempfile.TemporaryDirectory(prefix="native-", dir=scratch) as work:
        with tarfile.open(archive) as source:
            source.extractall(work, filter=staged_mode)
        seed = Path(work) / "hirsel"
        if seed.is_symlink() or sha256_file(seed) != pin["executable_sha256"]:
            raise Refused("native Hirsel executable checksum mismatch")
        check_seed_image(seed, native_host())
        yield seed


def stage_seed_cli(archive: Path, pin: dict, variable: str, *, scratch: Path, root: Path = ROOT) -> Path:
    """Stage native_cli_dir from a verified seed archive and move the seed's host helpers beside it.

    `scratch` must share a filesystem with the checkout: the helpers are renamed into place."""
    from . import cache

    with unpacked_seed(archive, pin, scratch=scratch) as seed:
        host = native_host()
        host_helpers = NATIVE_HELPERS.get(host, ())
        destination = cache.native_cli_dir(root)
        helpers = seed.parent / "toolchain/libexec/hirsel"
        for name in host_helpers:
            path = helpers / name
            if not path.is_file() or not os.access(path, os.X_OK):
                raise Refused(f"{variable} archive lacks executable toolchain/libexec/hirsel/{name}")
        try:
            cache.stage_shell_kit(destination, root=root, seed=seed)
        except Refused:
            shutil.rmtree(destination, ignore_errors=True)
            raise
        staged = destination / "hirsel"
        if not staged.is_file() or not os.access(staged, os.X_OK) or not (destination / "toolchain/launcher-shell").is_file():
            raise Refused(f"incomplete native CLI stage in {destination}")
        output = destination / "libexec/hirsel"
        output.mkdir(parents=True, exist_ok=True)
        for name in host_helpers:
            os.replace(helpers / name, output / name)
        return staged


def fetch_seed_cli(root: Path = ROOT) -> Path:
    """Download the pinned seed and stage this checkout's native CLI with it."""
    variable, pin = native_seed_pin()
    scratch = root / "target"
    scratch.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="seed-", dir=scratch) as work:
        archive = Path(work) / "seed.tar.gz"
        fetch_verified(pin["url"], archive, sha256=pin["archive_sha256"])
        return stage_seed_cli(archive, pin, variable, scratch=scratch, root=root)
