"""Write the release version into the linked compiler's reserved byte slot."""
import mmap
import shutil
import struct
import subprocess
from pathlib import Path
from tempfile import TemporaryDirectory

from release_version import RELEASE_TAG

MAGIC = b"HIRSEL-REL-TAG\0\x01"
VERSION_BYTES = 128
EMPTY = MAGIC + bytes(VERSION_BYTES)

ELF_HOST = b".hirsel_host"
MACHO_HOST = (b"__TEXT", b"__hirsel_host")
SHF_ALLOC = 0x2
SHT_NOBITS = 8
LC_SEGMENT_64 = 0x19


def _name(raw):
    return raw.split(b"\0", 1)[0]


def _elf_ranges(binary):
    """The file ranges of loaded sections and of the embedded host section."""
    if binary[4:6] != b"\x02\x01":
        raise ValueError("compiler must be a little-endian ELF64 executable")
    shoff, = struct.unpack_from("<Q", binary, 0x28)
    shentsize, shnum, shstrndx = struct.unpack_from("<HHH", binary, 0x3A)
    headers = [struct.unpack_from("<IIQQQQ", binary, shoff + index * shentsize) for index in range(shnum)]
    strings = headers[shstrndx][4]
    loaded, hosts = [], []
    for name, kind, flags, _address, offset, size in headers:
        if kind == SHT_NOBITS:
            continue
        if _name(binary[strings + name:strings + name + 256]) == ELF_HOST:
            hosts.append((offset, offset + size))
        elif flags & SHF_ALLOC:
            loaded.append((offset, offset + size))
    return loaded, hosts


def _macho_ranges(binary):
    """The file ranges of mapped segments and of the embedded host section."""
    ncmds, = struct.unpack_from("<I", binary, 16)
    loaded, hosts = [], []
    cursor = 32
    for _ in range(ncmds):
        command, size = struct.unpack_from("<II", binary, cursor)
        if command == LC_SEGMENT_64:
            _vmaddr, _vmsize, fileoff, filesize = struct.unpack_from("<QQQQ", binary, cursor + 24)
            nsects, = struct.unpack_from("<I", binary, cursor + 64)
            if filesize:
                loaded.append((fileoff, fileoff + filesize))
            for index in range(nsects):
                section = cursor + 72 + index * 80
                sectname, segname = binary[section:section + 16], binary[section + 16:section + 32]
                _addr, sectsize, offset = struct.unpack_from("<QQI", binary, section + 32)
                if (_name(segname), _name(sectname)) == MACHO_HOST:
                    hosts.append((offset, offset + sectsize))
        cursor += size
    return loaded, hosts


def release_slot(binary):
    """The offset of the compiler's own empty release record.

    The embedded platform host (`.hirsel_host` / `__TEXT,__hirsel_host`) is a
    separate executable that carries release records of its own; its bytes are
    neither searched nor written. Outside it, exactly one record must exist,
    lie in loaded bytes and be unstamped."""
    if binary[:4] == b"\x7fELF":
        loaded, hosts = _elf_ranges(binary)
    elif binary[:4] == b"\xcf\xfa\xed\xfe":
        loaded, hosts = _macho_ranges(binary)
    else:
        raise ValueError("compiler must be an ELF64 or 64-bit Mach-O executable")
    if len(hosts) > 1:
        raise ValueError("compiler must embed at most one platform host section")
    found = []
    offset = binary.find(MAGIC)
    while offset >= 0:
        if not any(start <= offset < end for start, end in hosts):
            found.append(offset)
        offset = binary.find(MAGIC, offset + 1)
    if len(found) != 1:
        raise ValueError(f"compiler must contain exactly one release version slot, found {len(found)}")
    slot, = found
    if not any(start <= slot and slot + len(EMPTY) <= end for start, end in loaded):
        raise ValueError("compiler release version slot must lie in loaded bytes")
    if any(start < slot + len(EMPTY) and slot < end for start, end in hosts):
        raise ValueError("compiler release version slot overlaps the embedded host")
    if binary[slot:slot + len(EMPTY)] != EMPTY:
        raise ValueError("compiler release version slot is already stamped")
    return slot


def stamp(compiler, tag, *, darwin=False):
    match = RELEASE_TAG.fullmatch(tag)
    if not match or any(part.isdigit() and len(part) > 1 and part.startswith("0")
                        for part in (match[2] or "").split(".")):
        raise ValueError(f"invalid compiler release tag: {tag}")
    version = tag[1:].encode("ascii")
    if len(version) >= VERSION_BYTES:
        raise ValueError("compiler release version exceeds 127 bytes")
    if compiler.is_symlink() or not compiler.is_file():
        raise ValueError(f"expected a regular compiler at {compiler}")

    # Replacing a copy preserves raw materialized Buck products and any hard links.
    with TemporaryDirectory(prefix=".release-version-", dir=compiler.parent) as raw:
        copy = Path(raw) / compiler.name
        shutil.copy2(compiler, copy)
        with copy.open("r+b") as stream, mmap.mmap(stream.fileno(), 0) as binary:
            field = release_slot(binary) + len(MAGIC)
            binary[field:field + VERSION_BYTES] = version.ljust(VERSION_BYTES, b"\0")
        if darwin:
            subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
                            "--identifier", "hirsel", copy], check=True)
            subprocess.run(["/usr/bin/codesign", "--verify", "--strict", copy], check=True)
        copy.replace(compiler)
