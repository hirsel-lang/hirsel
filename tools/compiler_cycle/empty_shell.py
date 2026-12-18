"""Build the Linux x86-64 zero-runtime-import startup shell directly without Buck.

Produces `hirsel-target-shell` and `link.map` from the pinned native kit
(`llvm-23.lock`, `native.lock.json`, `linux/glibc.symbols`) and tracked shell
inputs (`tools/target-shell/empty.ld`, `tools/target-shell/x86_64-unknown-linux-gnu.s`,
`tools/toolchain-dist/link_exec_helper.py`), verifies the linked image and link map
with `tools/self-hosting/empty_shell_laws.py`, and caches the read-only artifacts
under `cache_root() / "empty-shell"`.
"""

from __future__ import annotations

import argparse
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile

from .cache import cache_root
from .errors import Refused
from tools.lib.atomic import atomic_write_bytes, canonical_json
from tools.lib.deb_unpack import unpack_deb
from tools.lib.hashutil import fetch_verified, sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
TRIPLE = "x86_64-unknown-linux-gnu"
MULTIARCH = "x86_64-linux-gnu"
INTERPRETER = "/lib64/ld-linux-x86-64.so.2"
FLOOR = (2, 28, 0)
SCHEMA = 1

LLVM_LOCK = ROOT / "tools/native-toolchain/llvm-23.lock"
LLVM_LOCK_PY = ROOT / "tools/native-toolchain/llvm_lock.py"
NATIVE_LOCK = ROOT / "tools/native-toolchain/native.lock.json"
GLIBC_SYMBOLS = ROOT / "tools/native-toolchain/linux/glibc.symbols"
STARTUP_SOURCE = ROOT / "tools/target-shell/x86_64-unknown-linux-gnu.s"
EMPTY_LD = ROOT / "tools/target-shell/empty.ld"
LINK_HELPER = ROOT / "tools/toolchain-dist/link_exec_helper.py"
EMPTY_LAWS = ROOT / "tools/self-hosting/empty_shell_laws.py"

TARGETS = {
    "x86_64-unknown-linux-gnu": {
        "multiarch": "x86_64-linux-gnu",
        "interpreter": "/lib64/ld-linux-x86-64.so.2",
        "deb_arch": "amd64",
        "startup": ROOT / "tools/target-shell/x86_64-unknown-linux-gnu.s",
        "options": [],
    },
    "aarch64-unknown-linux-gnu": {
        "multiarch": "aarch64-linux-gnu",
        "interpreter": "/lib/ld-linux-aarch64.so.1",
        "deb_arch": "arm64",
        "startup": ROOT / "tools/target-shell/aarch64-unknown-linux-gnu.s",
        "options": ["-z", "common-page-size=65536"],
    },
}

CRT_FLAGS = ("-std=c11", "-O2", "-fPIC", "-DCRT_HAS_INITFINI_ARRAY", "-Wno-pedantic")
ABILIST_LIBRARIES = ("m", "c", "ld", "resolv", "pthread", "dl", "rt", "util")
LIBC_INDEX = ABILIST_LIBRARIES.index("c")


def _load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise Refused(f"cannot load module {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _check_host() -> None:
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise Refused("native empty shell builder requires Linux x86-64")


def _immutable_file(path: Path) -> None:
    if path.is_symlink() or not path.is_file() or (stat.S_IMODE(path.stat().st_mode) & 0o222):
        raise Refused(f"expected read-only regular file: {path}")


def _target_spec(target: str) -> dict:
    spec = TARGETS.get(target)
    if spec is None:
        raise Refused(f"unsupported empty-shell target: {target}")
    return spec


def _tracked_inputs(target: str = TRIPLE) -> dict[str, str]:
    spec = _target_spec(target)
    tracked = {
        "empty_shell_py": Path(__file__).resolve(),
        "llvm_lock": LLVM_LOCK,
        "llvm_lock_py": LLVM_LOCK_PY,
        "native_lock": NATIVE_LOCK,
        "glibc_symbols": GLIBC_SYMBOLS,
        "startup_source": spec["startup"],
        "empty_ld": EMPTY_LD,
        "link_helper": LINK_HELPER,
        "empty_laws": EMPTY_LAWS,
    }
    digests = {}
    for key, path in tracked.items():
        if path.is_symlink() or not path.is_file():
            raise Refused(f"missing or symlinked tracked input: {path}")
        digests[key] = sha256_file(path)
    return digests


def build_identity(target: str = TRIPLE) -> tuple[str, dict]:
    inputs = _tracked_inputs(target)
    payload = {
        "schema": SCHEMA,
        "target": target,
        "crt_flags": list(CRT_FLAGS),
        "inputs": inputs,
    }
    return sha256_bytes(canonical_json(payload)), payload


def _pinned_assets(target: str = TRIPLE) -> dict[str, dict]:
    spec = _target_spec(target)
    deb_arch = spec["deb_arch"]
    llvm_lock = _load_module("_hirsel_llvm_lock", LLVM_LOCK_PY)
    records = llvm_lock.parse_lock(LLVM_LOCK.read_text(encoding="utf-8"))
    pool = records["asset_pool"][0]
    (source_sha,) = records["source_sha256"]

    def llvm_asset(key: str) -> dict:
        digest, size, name = records[key]
        return {"name": name, "url": f"{pool}/{name}", "sha256": digest, "size": int(size)}

    link_kit = json.loads(NATIVE_LOCK.read_text(encoding="utf-8"))["link_kit"]
    if link_kit["compiler-rt"]["sha256"] != source_sha:
        raise Refused("native.lock.json compiler-rt SHA-256 differs from llvm-23.lock source_sha256")

    def kit_asset(key: str) -> dict:
        row = link_kit[key]
        return {
            "name": row["url"].rsplit("/", 1)[-1],
            "url": row["url"],
            "sha256": row["sha256"],
            "size": int(row["size"]),
        }

    return {
        "bootstrap_llvm": llvm_asset("bootstrap_llvm"),
        "static_lld": llvm_asset("static_lld"),
        "glibc": kit_asset(f"glibc:{deb_arch}"),
        "glibc_dev": kit_asset(f"glibc-dev:{deb_arch}"),
        "linux_headers": kit_asset(f"linux-headers:{deb_arch}"),
        "abilists": kit_asset("abilists"),
        "compiler_rt": kit_asset("compiler-rt"),
    }


def _verified_match(path: Path, sha256: str, size: int) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    return path.stat().st_size == size and sha256_file(path) == sha256


def _ensure_asset(asset: dict, downloads_cache: Path, downloads_dir: Path | None) -> Path:
    sha256, size = asset["sha256"], asset["size"]
    target = downloads_cache / sha256
    if _verified_match(target, sha256, size):
        return target

    downloads_cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    guard = os.open(downloads_cache, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        if _verified_match(target, sha256, size):
            return target
        if downloads_dir is not None:
            for candidate in (downloads_dir / sha256, downloads_dir / asset["name"]):
                if _verified_match(candidate, sha256, size):
                    fd, tmp = tempfile.mkstemp(prefix=f".{sha256}.", dir=downloads_cache)
                    os.close(fd)
                    tmp_path = Path(tmp)
                    try:
                        shutil.copyfile(candidate, tmp_path)
                        if not _verified_match(tmp_path, sha256, size):
                            raise Refused(f"download mirror file changed during copy: {candidate}")
                        tmp_path.chmod(0o444)
                        os.replace(tmp_path, target)
                    finally:
                        tmp_path.unlink(missing_ok=True)
                    return target
        fd, tmp = tempfile.mkstemp(prefix=f".{sha256}.", dir=downloads_cache)
        os.close(fd)
        tmp_path = Path(tmp)
        try:
            fetch_verified(asset["url"], tmp_path, sha256=sha256, size=size, label=asset["name"])
            tmp_path.chmod(0o444)
            os.replace(tmp_path, target)
        finally:
            tmp_path.unlink(missing_ok=True)
        return target
    finally:
        os.close(guard)


def _tool_env(llvm_lib: Path, **extra: str) -> dict[str, str]:
    return {
        "LD_LIBRARY_PATH": str(llvm_lib),
        "LC_ALL": "C",
        "PATH": "/usr/bin:/bin",
        "SOURCE_DATE_EPOCH": "0",
        **extra,
    }


def _run(command: list[str | Path], llvm_lib: Path) -> None:
    subprocess.run([str(item) for item in command], check=True, env=_tool_env(llvm_lib))


def _symbol_version(spelling: str) -> tuple[str, str, str]:
    name, at, version = spelling.partition("@")
    if version.startswith("@"):
        return name, "@@", version[1:]
    return name, at, version


def _dynamic_symbols(readelf: Path, library: Path, llvm_lib: Path, *, glibc: bool = False) -> dict:
    printed = subprocess.check_output(
        [str(readelf), "--dyn-syms", "--wide", str(library)],
        text=True,
        env=_tool_env(llvm_lib),
    )
    found = {}
    for line in printed.splitlines():
        fields = line.split()
        if (len(fields) < 8 or not fields[0][:-1].isdigit()
                or fields[4] == "LOCAL" or fields[6] in ("UND", "ABS")):
            continue
        kind, size, binding, symbol = fields[3], int(fields[2], 0), fields[4], fields[7]
        name, at, version = _symbol_version(symbol)
        if glibc and not re.fullmatch(r"GLIBC_[0-9.]+", version):
            continue
        kind = {"FUNC": "function", "IFUNC": "function", "OBJECT": "object", "TLS": "tls"}[kind]
        found[(name, version)] = (kind, size if kind != "function" else 0, binding, at != "@")
    return found


def _abilist_libc_symbols(data: bytes, multiarch: str) -> tuple[set[tuple[str, str]], list[str]]:
    at = 0

    def take(n: int) -> bytes:
        nonlocal at
        out = data[at:at + n]
        at += n
        return out

    def byte() -> int:
        return take(1)[0]

    def string() -> str:
        nonlocal at
        end = data.index(0, at)
        value = data[at:end].decode()
        at = end + 1
        return value

    def leb128() -> int:
        value = shift = 0
        while True:
            b = byte()
            value |= (b & 0x7F) << shift
            shift += 7
            if not (b & 0x80):
                return value

    names = tuple(string() for _ in range(byte()))
    if names != ABILIST_LIBRARIES:
        raise Refused(f"unexpected abilists libraries: {names!r}")
    versions = [tuple(take(3)) for _ in range(byte())]
    targets = [string() for _ in range(byte())]
    bit = 1 << targets.index(multiarch)
    top = versions.index(FLOOR)

    def version_name(index: int) -> str:
        major, minor, patch = versions[index]
        return f"GLIBC_{major}.{minor}" + (f".{patch}" if patch else "")

    libc_symbols: set[tuple[str, str]] = set()
    for kind in ("function", "object"):
        count = int.from_bytes(take(2), "little")
        name, chosen = None, set()
        for _ in range(count):
            if name is None:
                name, chosen = string(), set()
            mask = leb128()
            if kind == "object":
                leb128()
            lib = byte()
            terminal = lib & 0x80
            lib &= 0x7F
            while True:
                b = byte()
                ver = b & 0x7F
                if (mask & bit) and ver <= top and lib == LIBC_INDEX:
                    chosen.add(ver)
                if b & 0x80:
                    break
            if terminal:
                for ver in chosen:
                    libc_symbols.add((name, version_name(ver)))
                name = None
    return libc_symbols, [version_name(i) for i in range(top + 1)]


def _build_libc_stub(clang: Path, lld: Path, readelf: Path, llvm_lib: Path,
                     real_libc: Path, abilists_path: Path, scratch: Path, stub: Path,
                     target: str, multiarch: str) -> None:
    symbols = _dynamic_symbols(readelf, real_libc, llvm_lib, glibc=True)
    abilist_set, versions = _abilist_libc_symbols(abilists_path.read_bytes(), multiarch)
    if set(symbols) != abilist_set:
        only_ab = sorted(abilist_set - set(symbols))[:8]
        only_gl = sorted(set(symbols) - abilist_set)[:8]
        raise Refused(f"libc.so.6 differs from abilists at GLIBC_2.28: only_abilists={only_ab} only_glibc={only_gl}")

    glibc_list = json.loads(GLIBC_SYMBOLS.read_text(encoding="utf-8"))
    if glibc_list["floor"] != "2.28":
        raise Refused("glibc.symbols floor is not 2.28")
    for spelling, row in glibc_list["targets"][target]["libc.so.6"].items():
        name, at, version = _symbol_version(spelling)
        key = (name, version)
        want = (row["kind"], row.get("size", 0), at != "@")
        if key not in symbols or (symbols[key][0], symbols[key][1], symbols[key][3]) != want:
            raise Refused(f"libc.so.6 reviewed symbol {spelling} differs from glibc 2.28")

    sections: dict[str, list[str]] = {
        "function": [".text"],
        "object": [".data"],
        "tls": ['.section .tbss,"awT",@nobits'],
    }
    for index, ((name, version), (kind, size, binding, default)) in enumerate(sorted(symbols.items())):
        label = f"__hirsel_stub_symbol_{index}" if version else name
        lines = sections[kind]
        lines += [".balign 8", (".weak " if binding == "WEAK" else ".globl ") + label]
        if kind == "function":
            lines += [f".type {label}, %function"]
        else:
            lines += [f".type {label}, %{'tls_object' if kind == 'tls' else 'object'}", f".size {label}, {size}"]
        if version:
            lines += [f".symver {label}, {name}{'@@' if default else '@'}{version}, remove"]
        lines += [f"{label}: .quad 0" if kind == "function" else f"{label}: .zero {max(size, 1)}"]
    sections["object"] += [".balign 8", ".globl _IO_stdin_used", ".quad _IO_stdin_used"]

    asm = scratch / "libc.so.6.s"
    asm.write_text("\n".join(sections["function"] + sections["object"] + sections["tls"]) + "\n", encoding="utf-8")
    obj = scratch / "libc.so.6.o"
    _run([clang, f"--target={target}", "-c", asm, "-o", obj], llvm_lib)
    vscript = scratch / "libc.so.6.map"
    vscript.write_text("".join(f"{ver} {{ }};\n" for ver in versions), encoding="utf-8")
    _run([lld, "-shared", "-soname=libc.so.6", f"--version-script={vscript}",
          "--build-id=none", "-z", "noexecstack", "--hash-style=gnu", obj, "-o", stub], llvm_lib)
    if _dynamic_symbols(readelf, stub, llvm_lib) != symbols:
        raise Refused("generated libc.so.6 stub exports differ from glibc 2.28")


def _extract_crt_sources(compiler_rt_archive: Path, dest: Path) -> None:
    wanted = {
        "/compiler-rt/lib/builtins/crtbegin.c": "crtbegin.c",
        "/compiler-rt/lib/builtins/crtend.c": "crtend.c",
    }
    found: dict[str, bytes] = {}
    with tarfile.open(compiler_rt_archive, mode="r|xz") as archive:
        for member in archive:
            for suffix, filename in wanted.items():
                if member.name.endswith(suffix) and filename not in found:
                    handle = archive.extractfile(member)
                    if handle is None:
                        raise Refused(f"unreadable member in compiler-rt archive: {member.name}")
                    found[filename] = handle.read()
                    break
            if len(found) == len(wanted):
                break
    if set(found) != set(wanted.values()):
        raise Refused(f"compiler-rt archive missing CRT sources: {sorted(set(wanted.values()) - set(found))}")
    dest.mkdir(parents=True, exist_ok=True)
    for filename, data in found.items():
        (dest / filename).write_bytes(data)


def _assemble_empty_startup(clang: Path, llvm_lib: Path, scratch: Path, target: str, startup_source: Path) -> Path:
    source = scratch / "empty.s"
    source.write_text(
        "\n".join([
            ".set HIRSEL_TASKS, 1",
            f'.include "{startup_source.name}"',
            '.section .data.rel.ro.hirsel_host_imports,"awR",%progbits',
            ".p2align 3",
            "__hirsel_atom_host_imports:",
            ".size __hirsel_atom_host_imports, 0",
            '.section .hirsel_host_names,"R",%progbits',
            '.section .hirsel_task_abi,"R",%progbits',
            '.ascii "hirsel-direct-empty-v1 linux-lp64 empty\\n"',
            "",
        ]),
        encoding="utf-8",
    )
    startup = scratch / "startup.o"
    _run([clang, f"--target={target}", "-I", startup_source.parent, "-c", source, "-o", startup], llvm_lib)
    return startup


def _build_fresh(downloads_cache: Path, downloads_dir: Path | None, laws, target: str = TRIPLE) -> tuple[bytes, str, dict]:
    spec = _target_spec(target)
    multiarch = spec["multiarch"]
    assets = _pinned_assets(target)
    fetched = {key: _ensure_asset(spec, downloads_cache, downloads_dir) for key, spec in assets.items()}
    link_helper = _load_module("_hirsel_link_exec_helper", LINK_HELPER)

    with tempfile.TemporaryDirectory(prefix="hirsel-empty-shell-") as raw_tmp:
        scratch = Path(raw_tmp)
        llvm_dir = scratch / "llvm"
        with tarfile.open(fetched["bootstrap_llvm"], mode="r:xz") as archive:
            archive.extractall(llvm_dir, filter="data")
        clang = llvm_dir / "bin/clang"
        readelf = llvm_dir / "bin/llvm-readelf"
        llvm_lib = llvm_dir / "lib"

        kit_dir = scratch / "kit"
        target_dir = kit_dir / target
        (target_dir / "lib").mkdir(parents=True)
        lld = kit_dir / "ld.lld"
        shutil.copyfile(fetched["static_lld"], lld)
        lld.chmod(0o755)

        sysroot = scratch / "sysroot"
        for key in ("glibc_dev", "glibc", "linux_headers"):
            unpack_deb(fetched[key], sysroot, rooted_links=True)

        dev_lib = sysroot / "usr/lib" / multiarch
        for name in ("Scrt1.o", "crti.o", "crtn.o", "libc_nonshared.a"):
            shutil.copyfile(dev_lib / name, target_dir / name)

        _build_libc_stub(
            clang, lld, readelf, llvm_lib,
            sysroot / "lib" / multiarch / "libc.so.6",
            fetched["abilists"], scratch, target_dir / "lib/libc.so.6",
            target, multiarch,
        )

        crt_src = scratch / "crt-src"
        _extract_crt_sources(fetched["compiler_rt"], crt_src)
        floor_headers = [
            "-nostdlibinc",
            "-isystem", sysroot / "usr/include" / multiarch,
            "-isystem", sysroot / "usr/include",
        ]
        for obj_name, src_name in (("crtbeginS.o", "crtbegin.c"), ("crtendS.o", "crtend.c")):
            _run([clang, f"--target={target}", *CRT_FLAGS, *floor_headers,
                  "-c", crt_src / src_name, "-o", target_dir / obj_name], llvm_lib)

        manifest = {
            "schema": 1,
            "targets": {
                target: {
                    "interpreter": spec["interpreter"],
                    "options": list(spec["options"]),
                    "start": ["Scrt1.o", "crti.o", "crtbeginS.o"],
                    "libraries": ["lib/libc.so.6"],
                    "nonshared": "libc_nonshared.a",
                    "end": ["crtendS.o", "crtn.o"],
                },
            },
        }
        (kit_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")

        startup = _assemble_empty_startup(clang, llvm_lib, scratch, target, spec["startup"])
        shell_path = scratch / "hirsel-target-shell"
        map_path = scratch / "link.map"
        link_helper.main(kit_dir, target, None, shell_path, [str(startup), str(EMPTY_LD), f"-Map={map_path}"])

        shell_bytes = shell_path.read_bytes()
        map_text = map_path.read_text(encoding="utf-8")
        link_info = laws.verify_link_map(map_text)
        info = laws.read_empty_shell(target, shell_bytes)
        laws.check_unfilled_execution(target, shell_path)
        laws.check_negative_oracles(target, shell_bytes, map_text, info, None)
        return shell_bytes, map_text, {
            "image_sha256": info["image_sha256"],
            "image_bytes": info["size"],
            "abi_digest": info["abi_digest"],
            "descriptor_digest": info["descriptor_digest"],
            "inventory_sha256": info["inventory_sha256"],
            "needed": info["needed"],
            "symtab_count": info["symtab_count"],
            "link_map_inputs": link_info["inputs"],
            "link_map_sha256": sha256_bytes(map_text.encode("utf-8")),
        }


def _verify_cached_entry(entry: Path, build_key: str, laws, target: str = TRIPLE) -> dict | None:
    if entry.is_symlink() or not entry.is_dir():
        return None
    shell_path = entry / "hirsel-target-shell"
    map_path = entry / "link.map"
    receipt_path = entry / "receipt.json"
    for path in (shell_path, map_path, receipt_path):
        try:
            _immutable_file(path)
        except Refused:
            return None
    try:
        receipt = json.loads(receipt_path.read_text(encoding="utf-8"))
        if receipt.get("build_key") != build_key or receipt.get("target") != target:
            return None
        shell_bytes = shell_path.read_bytes()
        map_text = map_path.read_text(encoding="utf-8")
        if sha256_bytes(shell_bytes) != receipt.get("image_sha256"):
            return None
        if sha256_bytes(map_text.encode("utf-8")) != receipt.get("link_map_sha256"):
            return None
        laws.verify_link_map(map_text)
        info = laws.read_empty_shell(target, shell_bytes)
        if (info["descriptor_digest"] != receipt.get("descriptor_digest")
                or info["abi_digest"] != receipt.get("abi_digest")
                or info["inventory_sha256"] != receipt.get("inventory_sha256")):
            return None
    except (OSError, ValueError, KeyError, TypeError, laws.ShellRefusal):
        return None
    return receipt


def ensure_empty_shell(
    *,
    target: str = TRIPLE,
    downloads_dir: Path | None = None,
    output: Path | None = None,
    force: bool = False,
) -> dict:
    """Build (or verify cached) Linux zero-import startup shell without Buck."""
    _check_host()
    _target_spec(target)
    laws = _load_module("_hirsel_empty_shell_laws", EMPTY_LAWS)
    build_key, identity = build_identity(target)

    root = cache_root()
    shells_root = root / "empty-shell"
    downloads_cache = root / "native-kit" / "downloads"
    shells_root.mkdir(mode=0o700, parents=True, exist_ok=True)
    entry = shells_root / build_key

    guard = os.open(shells_root, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        cached_receipt = None if force else _verify_cached_entry(entry, build_key, laws, target)
        if cached_receipt is not None:
            receipt = cached_receipt
            cached = True
        else:
            shell_bytes, map_text, verified = _build_fresh(downloads_cache, downloads_dir, laws, target)
            if build_identity(target)[0] != build_key:
                raise Refused("tracked empty-shell inputs changed during build")
            receipt = {"build_key": build_key, **identity, **verified}
            with tempfile.TemporaryDirectory(prefix=".stage-", dir=shells_root) as stage_tmp:
                stage = Path(stage_tmp) / "entry"
                stage.mkdir(mode=0o700)
                atomic_write_bytes(stage / "hirsel-target-shell", shell_bytes, mode=0o444)
                atomic_write_bytes(stage / "link.map", map_text.encode("utf-8"), mode=0o444)
                receipt_bytes = (json.dumps(receipt, indent=2, sort_keys=True) + "\n").encode("utf-8")
                atomic_write_bytes(stage / "receipt.json", receipt_bytes, mode=0o444)
                if entry.exists() or entry.is_symlink():
                    old = Path(stage_tmp) / "old"
                    entry.rename(old)
                    shutil.rmtree(old, ignore_errors=True)
                stage.rename(entry)
            if _verify_cached_entry(entry, build_key, laws, target) is None:
                raise Refused("published empty-shell entry failed post-write verification")
            cached = False
    finally:
        os.close(guard)

    shell_path = entry / "hirsel-target-shell"
    map_path = entry / "link.map"
    if output is not None:
        output.mkdir(parents=True, exist_ok=True)
        atomic_write_bytes(output / "hirsel-target-shell", shell_path.read_bytes(), mode=0o444)
        atomic_write_bytes(output / "link.map", map_path.read_bytes(), mode=0o444)
        atomic_write_bytes(output / "receipt.json", (entry / "receipt.json").read_bytes(), mode=0o444)
        shell_path = output / "hirsel-target-shell"
        map_path = output / "link.map"

    return {
        "shell": shell_path,
        "map": map_path,
        "receipt": receipt,
        "cached": cached,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", default=TRIPLE, choices=sorted(TARGETS),
                        help="target triple to build the empty shell for")
    parser.add_argument("--downloads-dir", type=Path, help="optional directory of pre-fetched verified archives")
    parser.add_argument("--output", type=Path, help="optional directory to copy verified shell, link.map and receipt")
    parser.add_argument("--force", action="store_true", help="rebuild from pinned native kit even on cache hit")
    parser.add_argument("--json", action="store_true", help="emit JSON summary instead of the shell path")
    parser.add_argument("--install-development", type=Path, metavar="INPUTS_DIR",
                        help="install the development producer with the built verified shell")
    args = parser.parse_args()

    if args.install_development is not None and args.target != TRIPLE:
        raise Refused("--install-development requires the host x86_64-unknown-linux-gnu empty shell")

    result = ensure_empty_shell(target=args.target, downloads_dir=args.downloads_dir,
                                output=args.output, force=args.force)
    if args.install_development is not None:
        from . import development

        state = development.install(args.install_development, shell=result["shell"])
        if args.json:
            print(json.dumps({**result["receipt"], "shell": str(result["shell"]), "map": str(result["map"]),
                              "cached": result["cached"], "development_state": str(state)}, indent=2, sort_keys=True))
        else:
            print(state)
        return

    if args.json:
        print(json.dumps({**result["receipt"], "shell": str(result["shell"]), "map": str(result["map"]),
                          "cached": result["cached"]}, indent=2, sort_keys=True))
    else:
        print(result["shell"])


if __name__ == "__main__":
    try:
        main()
    except (OSError, Refused, subprocess.CalledProcessError, SystemExit) as exc:
        if isinstance(exc, SystemExit) and exc.code == 0:
            raise
        sys.exit(f"empty shell: {exc}")
