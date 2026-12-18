"""Buck-free macOS 26 arm64 libSystem.tbd stub builder, Mach-O linker and verifier.

Uses only the pinned `static_lld` from `tools/native-toolchain/llvm-23.lock`,
the pinned Zig `libSystem.tbd` from `tools/native-toolchain/native.lock.json`,
and the curated `tools/native-toolchain/darwin/libSystem.symbols` allowlist.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

from . import empty_shell
from .cache import cache_root
from .errors import Refused
from tools.lib.hashutil import sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
TRIPLE = "aarch64-apple-darwin"
LIBSYSTEM_SYMBOLS = ROOT / "tools/native-toolchain/darwin/libSystem.symbols"
LINK_KIT_PY = ROOT / "tools/buck2/native-toolchain/link_kit.py"

MH_MAGIC_64 = 0xFEEDFACF
CPU_TYPE_ARM64 = 0x0100000C
MH_EXECUTE = 2
LC_SYMTAB = 0x02
LC_LOAD_DYLIB = 0x0C
LC_SEGMENT_64 = 0x19
LC_CODE_SIGNATURE = 0x1D
LC_BUILD_VERSION = 0x32
LC_MAIN = 0x80000028
MACOS_26_0 = 0x1A0000
CSMAGIC_EMBEDDED_SIGNATURE = 0xFADE0CC0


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


def _read_verified_lld(path: Path, expected_sha256: str, expected_size: int | None = None) -> bytes:
    """Open `path` without following symlinks and verify its exact size and SHA-256."""
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW)
    except OSError as exc:
        raise Refused(f"pinned static_lld unavailable at {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if not os.path.isfile(path) or path.is_symlink() or (st.st_mode & 0o170000) != 0o100000:
            raise Refused(f"pinned static_lld at {path} is not a regular file")
        if expected_size is not None and st.st_size != expected_size:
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


def ensure_darwin_kit(downloads_dir: Path | None = None) -> dict:
    """Return pinned `ld.lld` path and verified curated macOS 26 `libSystem.tbd` bytes."""
    empty_shell._check_host()
    assets = _darwin_assets()
    downloads_cache = cache_root() / "native-kit" / "downloads"
    lld_raw = empty_shell._ensure_asset(assets["static_lld"], downloads_cache, downloads_dir)
    zig_tbd = empty_shell._ensure_asset(assets["libSystem_tbd"], downloads_cache, downloads_dir)

    row = json.loads(LIBSYSTEM_SYMBOLS.read_text(encoding="utf-8"))
    if row["install_name"] != "/usr/lib/libSystem.B.dylib" or row["floor"] != "26.0":
        raise Refused("libSystem.symbols install_name or floor differs from macOS 26.0")
    names = sorted(row["symbols"].keys())
    link_kit = empty_shell._load_module("_hirsel_link_kit", LINK_KIT_PY)
    tbd_text = link_kit.darwin_library(
        "libSystem",
        names,
        zig_tbd.read_text(encoding="utf-8"),
        "macos",
        row["install_name"],
    )
    tbd_bytes = tbd_text.encode("utf-8")

    # Materialize or verify the cached executable copy of static_lld under the cache root.
    lld_sha = assets["static_lld"]["sha256"]
    lld_size = assets["static_lld"]["size"]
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
        "tbd_sha256": sha256_bytes(tbd_bytes),
        "symbols_sha256": sha256_bytes(LIBSYSTEM_SYMBOLS.read_bytes()),
    }


def link_macho(
    obj_bytes: bytes,
    tbd_bytes: bytes,
    lld: Path,
    *,
    lld_sha256: str | None = None,
) -> bytes:
    """Link one checked arm64 MH_OBJECT against curated `libSystem.tbd` via verified `ld.lld`."""
    if len(obj_bytes) < 32 or struct.unpack_from("<II", obj_bytes, 0) != (MH_MAGIC_64, CPU_TYPE_ARM64):
        raise Refused("Darwin compiler output is not an arm64 Mach-O object")
    asset = _darwin_assets()["static_lld"]
    expected_sha = asset["sha256"] if lld_sha256 is None else lld_sha256
    if expected_sha != asset["sha256"]:
        raise Refused("requested static_lld digest does not match tools/native-toolchain/llvm-23.lock")
    lld_bytes = _read_verified_lld(lld, expected_sha, asset["size"])
    with tempfile.TemporaryDirectory(prefix="hirsel-darwin-link-") as tmp:
        work = Path(tmp)
        os.chmod(work, 0o700)
        lld_copy = work / "ld.lld"
        lld_copy.write_bytes(lld_bytes)
        lld_copy.chmod(0o500)
        obj_path = work / "direct.o"
        tbd_path = work / "libSystem.tbd"
        out_path = work / "dev-control"
        obj_path.write_bytes(obj_bytes)
        tbd_path.write_bytes(tbd_bytes)
        proc = subprocess.run(
            [
                str(lld_copy),
                "-flavor",
                "darwin",
                "-arch",
                "arm64",
                "-platform_version",
                "macos",
                "26.0",
                "26.0",
                "-adhoc_codesign",
                "-dead_strip",
                "-dead_strip_dylibs",
                "-S",
                str(obj_path),
                str(tbd_path),
                "-o",
                str(out_path),
            ],
            capture_output=True,
            env={"LC_ALL": "C", "PATH": "/usr/bin:/bin", "SOURCE_DATE_EPOCH": "0"},
        )
        if proc.returncode != 0:
            err = proc.stderr.decode("utf-8", errors="replace").strip()
            raise Refused(f"Darwin Mach-O link failed ({proc.returncode}): {err}")
        return out_path.read_bytes()


def verify_macho(image: bytes, *, image_limit: int) -> dict:
    """Verify a linked macOS 26 arm64 Mach-O executable and return summary facts."""
    if len(image) < 32:
        raise Refused("Mach-O image truncated")
    magic, cputype, _cpusubtype, filetype, ncmds, sizeofcmds, _flags, _res = struct.unpack_from("<8I", image, 0)
    if magic != MH_MAGIC_64 or cputype != CPU_TYPE_ARM64 or filetype != MH_EXECUTE:
        raise Refused("dev-control output is not a valid arm64 Mach-O executable")
    if len(image) > image_limit:
        raise Refused(f"dev-control output of {len(image)} bytes exceeds its {image_limit}-byte budget")
    home = os.environ.get("HOME", "")
    if home and home != "/" and home.encode("utf-8") in image:
        raise Refused("dev-control image leaks user HOME path")

    allowed = json.loads(LIBSYSTEM_SYMBOLS.read_text(encoding="utf-8"))
    allowed_syms = allowed["symbols"]
    dylibs: list[str] = []
    imports: list[str] = []
    build_version: tuple[int, int, int] | None = None
    has_main = False
    has_sig = False
    text_addr: int | None = None
    text_initprot: int | None = None
    bss_info: tuple[int, int, int, int] | None = None

    pos = 32
    end = 32 + sizeofcmds
    if end > len(image):
        raise Refused("Mach-O load commands exceed file size")
    for _ in range(ncmds):
        if pos + 8 > end:
            raise Refused("truncated Mach-O load command")
        cmd, cmdsize = struct.unpack_from("<II", image, pos)
        if cmdsize < 8 or pos + cmdsize > end:
            raise Refused("invalid Mach-O load command size")
        if cmd == LC_BUILD_VERSION:
            platform_id, minos, sdk, _ntools = struct.unpack_from("<4I", image, pos + 8)
            build_version = (platform_id, minos, sdk)
        elif cmd == LC_LOAD_DYLIB:
            name_off = struct.unpack_from("<I", image, pos + 8)[0]
            raw_name = image[pos + name_off : pos + cmdsize].split(b"\x00", 1)[0]
            dylibs.append(raw_name.decode("utf-8"))
        elif cmd == LC_MAIN:
            has_main = True
        elif cmd == LC_CODE_SIGNATURE:
            dataoff, datasize = struct.unpack_from("<II", image, pos + 8)
            if datasize < 12 or dataoff + datasize > len(image):
                raise Refused("invalid LC_CODE_SIGNATURE range")
            sig_magic = struct.unpack_from(">I", image, dataoff)[0]
            if sig_magic != CSMAGIC_EMBEDDED_SIGNATURE:
                raise Refused(f"unexpected code signature magic 0x{sig_magic:08x}")
            has_sig = True
        elif cmd == LC_SEGMENT_64:
            segname = image[pos + 8 : pos + 24].split(b"\x00", 1)[0].decode("ascii", errors="replace")
            _vmaddr, _vmsize, _fileoff, _filesize, _maxprot, initprot, nsects, _sflags = struct.unpack_from(
                "<4Q4I", image, pos + 24
            )
            if segname == "__TEXT":
                text_initprot = initprot
                sec_pos = pos + 72
                for _s in range(nsects):
                    sectname = image[sec_pos : sec_pos + 16].split(b"\x00", 1)[0].decode("ascii", errors="replace")
                    s_addr, _s_size = struct.unpack_from("<QQ", image, sec_pos + 32)
                    if sectname == "__text":
                        text_addr = s_addr
                    sec_pos += 80
            elif segname == "__DATA":
                sec_pos = pos + 72
                for _s in range(nsects):
                    sectname = image[sec_pos : sec_pos + 16].split(b"\x00", 1)[0].decode("ascii", errors="replace")
                    s_addr, s_size = struct.unpack_from("<QQ", image, sec_pos + 32)
                    s_flags = struct.unpack_from("<I", image, sec_pos + 64)[0]
                    if sectname == "__bss":
                        bss_info = (s_addr, s_size, initprot, s_flags & 0xFF)
                    sec_pos += 80
        elif cmd == LC_SYMTAB:
            symoff, nsyms, stroff, strsize = struct.unpack_from("<4I", image, pos + 8)
            if symoff + 16 * nsyms > len(image) or stroff + strsize > len(image):
                raise Refused("invalid LC_SYMTAB range")
            strtab = image[stroff : stroff + strsize]
            for i in range(nsyms):
                n_strx, n_type, _n_sect, _n_desc, _n_value = struct.unpack_from("<IBBHQ", image, symoff + 16 * i)
                if n_strx >= strsize:
                    raise Refused("Mach-O symbol string index out of bounds")
                sym_name = strtab[n_strx:].split(b"\x00", 1)[0].decode("utf-8", errors="replace")
                if "hirsel_core_" in sym_name:
                    raise Refused(f"dev-control contains unexpected hirsel_core_* symbol: {sym_name}")
                # N_TYPE == N_UNDF (0) and N_EXT (1)
                if (n_type & 0x0E) == 0 and (n_type & 0x01) == 1 and not (n_type & 0xE0):
                    entry = allowed_syms.get(sym_name)
                    if entry is None or entry.get("kind") != "function":
                        raise Refused(f"disallowed Darwin import {sym_name!r}")
                    imports.append(sym_name)
        pos += cmdsize

    if build_version != (1, MACOS_26_0, MACOS_26_0):
        raise Refused(f"expected LC_BUILD_VERSION (1, 0x1a0000, 0x1a0000), found {build_version}")
    if dylibs != ["/usr/lib/libSystem.B.dylib"]:
        raise Refused(f"dev-control LC_LOAD_DYLIB must be ['/usr/lib/libSystem.B.dylib'], found {dylibs}")
    if not has_main:
        raise Refused("dev-control Mach-O missing LC_MAIN")
    if not has_sig:
        raise Refused("dev-control Mach-O missing ad-hoc LC_CODE_SIGNATURE")
    if text_addr is None or text_addr % 16384 != 0:
        raise Refused(f"dev-control __TEXT,__text is not 16 KiB aligned: {text_addr}")
    if text_initprot != 5:
        raise Refused(f"dev-control __TEXT initprot must be 5 (r-x), found {text_initprot}")
    if bss_info is None:
        raise Refused("dev-control Mach-O missing image-relative __DATA,__bss region")
    bss_addr, bss_size, data_initprot, bss_type = bss_info
    if bss_addr % 16384 != 0 or bss_size != 0x310000 or data_initprot != 3 or bss_type != 1:
        raise Refused(f"unexpected dev-control __DATA,__bss layout: {bss_info}")
    return {
        "dylibs": dylibs,
        "imports": sorted(set(imports)),
        "text_addr": text_addr,
        "bss_addr": bss_addr,
        "minos": "26.0",
    }
