"""Independent inventory and refusal laws for the zero-runtime-import target shell.

Verifies the linked ELF64 image and its LLD link map directly without sharing
any ELF writer or adding Rust, then checks refusal of regular/mutated shells
and (optionally) compiler refusal/admission laws.
"""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile


OPERATION_ABI_VERSION = 2
APPENDED_LOADS = 2
MAX_PHDR_BYTES = 65536
DIRECT_ENTRY = "hirsel_direct_entry"

EMPTY_ABI_TEXT = b"hirsel-direct-empty-v1 linux-lp64 empty\n"
EMPTY_IMPORTS_V1 = hashlib.sha256(b"\x00" + EMPTY_ABI_TEXT).hexdigest()

TARGETS = {
    "x86_64-unknown-linux-gnu": {
        "tag": 1,
        "machine": 62,
        "interpreter": b"/lib64/ld-linux-x86-64.so.2\0",
        "stub": bytes([0xB8, 0x67, 0, 0, 0, 0xC3] + [0xCC] * 10),
        "entry_align": 1,
        "reach": 5 + 0x7FFF_FFFF,
        "contract": "sysv-x86_64;elf64-pie;glibc-2.28;entry-jmp-rel32;not-started-103",
        "relative": 8,
        "page_exact": None,
        "libc_host": "/lib/x86_64-linux-gnu/libc.so.6",
    },
    "aarch64-unknown-linux-gnu": {
        "tag": 2,
        "machine": 183,
        "interpreter": b"/lib/ld-linux-aarch64.so.1\0",
        "stub": bytes([0xE0, 0x0C, 0x80, 0x52, 0xC0, 3, 0x5F, 0xD6, 0, 0, 0x20, 0xD4, 0, 0, 0x20, 0xD4]),
        "entry_align": 4,
        "reach": 1 << 27,
        "contract": "aapcs64;elf64-pie;glibc-2.28;entry-b-imm26;not-started-103",
        "relative": 1027,
        "page_exact": 65536,
        "libc_host": None,
    },
}

PT_LOAD = 1
PT_DYNAMIC = 2
PT_INTERP = 3
PT_PHDR = 6
PT_GNU_EH_FRAME = 0x6474_E550
PT_GNU_STACK = 0x6474_E551
PT_GNU_RELRO = 0x6474_E552
PF_X, PF_W, PF_R = 1, 2, 4

SHT_PROGBITS = 1
SHT_SYMTAB = 2
SHT_RELA = 4
SHT_DYNAMIC = 6
SHT_NOBITS = 8
SHT_DYNSYM = 11

SHF_WRITE = 1
SHF_ALLOC = 2
SHF_EXECINSTR = 4
SHF_GNU_RETAIN = 0x20_0000

DT_NULL = 0
DT_NEEDED = 1
DT_PLTRELSZ = 2
DT_STRTAB = 5
DT_RELA = 7
DT_RELASZ = 8
DT_RELAENT = 9
DT_REL = 17
DT_PLTREL = 20
DT_JMPREL = 23
DT_RELR = 36
DT_RELACOUNT = 0x6FFF_FFF9

ALLOWED_CRT_INPUTS = {
    "Scrt1.o",
    "crti.o",
    "crtbeginS.o",
    "startup.o",
    "crtendS.o",
    "crtn.o",
}

FORBIDDEN_MARKERS = (
    b"rustc version",
    b"hirsel_core_rt",
    b"__rust_alloc",
    b"libstd-",
    b"libgcc_s",
    b"_Unwind_Resume",
)


class ShellRefusal(Exception):
    def __init__(self, code: str, detail: str = ""):
        super().__init__(f"{code}: {detail}" if detail else code)
        self.code = code


def _slice(raw: bytes, start: int, length: int, what: str) -> bytes:
    if start < 0 or length < 0 or start + length > len(raw):
        raise ShellRefusal("truncated", what)
    return raw[start:start + length]


def _cstr(table: bytes, offset: int, what: str) -> bytes:
    if offset < 0 or offset >= len(table):
        raise ShellRefusal("truncated", what)
    end = table.find(b"\x00", offset)
    if end < 0:
        raise ShellRefusal("truncated", what)
    return table[offset:end]


def _put_u64(out: bytearray, value: int) -> None:
    out.extend(struct.pack("<Q", value))


def _put_str(out: bytearray, text: str) -> None:
    encoded = text.encode()
    _put_u64(out, len(encoded))
    out.extend(encoded)


def _put_ranges(out: bytearray, ranges: list[tuple[int, int]]) -> None:
    _put_u64(out, len(ranges))
    for start, length in ranges:
        _put_u64(out, start)
        _put_u64(out, length)


def _page_floor(value: int, page: int) -> int:
    return value - (value % page)


def _page_ceil(value: int, page: int) -> int:
    rem = value % page
    return value if rem == 0 else value + (page - rem)


_MAP_ROW = re.compile(r"^\s*[0-9a-fA-F]+\s+[0-9a-fA-F]+\s+[0-9a-fA-F]+\s+\d+( +)(.+)$")


def verify_link_map(text: str) -> dict[str, list[str]]:
    """Verify the LLD link map contains only pinned CRT objects and startup.o."""
    lines = text.splitlines()
    if not lines or "VMA" not in lines[0] or "Symbol" not in lines[0]:
        raise ShellRefusal("link_map_header", "missing LLD link map header")
    inputs: set[str] = set()
    symbols: list[str] = []
    for line in lines[1:]:
        match = _MAP_ROW.match(line)
        if not match:
            continue
        lead = len(match.group(1))
        item = match.group(2).strip()
        if lead >= 16:
            if item.startswith("hirsel_core_") or "rust" in item.lower() or "unwind" in item.lower():
                raise ShellRefusal("link_map_symbol", item)
            symbols.append(item)
        elif lead >= 8:
            if item.startswith("<internal>:"):
                continue
            source = item.split(":(", 1)[0]
            base = os.path.basename(source)
            member_base = base.split("(", 1)[0]
            if base not in ALLOWED_CRT_INPUTS and member_base != "libc_nonshared.a":
                raise ShellRefusal("link_map_input", source)
            inputs.add(base)
    if "Scrt1.o" not in inputs or "startup.o" not in inputs:
        raise ShellRefusal("link_map_missing", f"inputs={sorted(inputs)}")
    return {"inputs": sorted(inputs), "symbols": symbols}


def read_empty_shell(triple: str, raw: bytes) -> dict:
    """Independently verify a zero-runtime-import ELF64 PIE shell and derive its digests."""
    if triple not in TARGETS:
        raise ShellRefusal("unsupported_target", triple)
    spec = TARGETS[triple]
    _slice(raw, 0, 64, "elf header")
    if raw[:4] != b"\x7fELF" or raw[4] != 2 or raw[5] != 1 or raw[6] != 1:
        raise ShellRefusal("header", "identification")
    e_type, e_machine = struct.unpack_from("<HH", raw, 16)
    if e_type != 3:
        raise ShellRefusal("header", "not PIE")
    if e_machine != spec["machine"]:
        raise ShellRefusal("machine", f"{e_machine}")
    entry_point, phoff, shoff = struct.unpack_from("<QQQ", raw, 24)
    phent, phnum, shent, shnum, shstrndx = struct.unpack_from("<HHHHH", raw, 54)
    if phent != 56 or shent != 64:
        raise ShellRefusal("header", "entry sizes")
    table_size = phnum * 56
    grown_size = (phnum + APPENDED_LOADS) * 56
    if grown_size > MAX_PHDR_BYTES:
        raise ShellRefusal("header_reservation")

    programs = [
        struct.unpack_from("<IIQQQQQQ", _slice(raw, phoff + i * 56, 56, "phdr"), 0)
        for i in range(phnum)
    ]
    if shstrndx >= shnum:
        raise ShellRefusal("truncated", "shstrndx")
    sections = [
        struct.unpack_from("<IIQQQQIIQQ", _slice(raw, shoff + i * 64, 64, "shdr"), 0)
        for i in range(shnum)
    ]
    shstr_sec = sections[shstrndx]
    shstr = _slice(raw, shstr_sec[4], shstr_sec[5], "shstrtab")
    by_name: dict[str, tuple[int, tuple]] = {}
    for idx, sec in enumerate(sections):
        name = _cstr(shstr, sec[0], "section name").decode("utf-8", "strict")
        if sec[1] != SHT_NOBITS:
            _slice(raw, sec[4], sec[5], f"section {name}")
        if name == ".note.gnu.build-id":
            raise ShellRefusal("build_id")
        if name == ".hirsel_exec_binding":
            raise ShellRefusal("exec_binding")
        if name in by_name:
            raise ShellRefusal(f"duplicate_{name}")
        by_name[name] = (idx, sec)

    for marker in FORBIDDEN_MARKERS:
        if marker in raw:
            raise ShellRefusal("forbidden_marker", marker.decode("ascii", "replace"))

    def unique_prog(kind: int, label: str):
        found = [p for p in programs if p[0] == kind]
        if len(found) != 1:
            raise ShellRefusal(f"missing_{label}")
        return found[0]

    def named(name: str):
        if name not in by_name:
            raise ShellRefusal(f"missing_{name}")
        return by_name[name][1]

    phdr = unique_prog(PT_PHDR, "PT_PHDR")
    interp = unique_prog(PT_INTERP, "PT_INTERP")
    if _slice(raw, interp[2], interp[5], "interp") != spec["interpreter"]:
        raise ShellRefusal("header", "interpreter")
    stack = unique_prog(PT_GNU_STACK, "PT_GNU_STACK")
    if stack[1] & PF_X:
        raise ShellRefusal("executable_stack")
    relro = unique_prog(PT_GNU_RELRO, "PT_GNU_RELRO")
    eh_frame = unique_prog(PT_GNU_EH_FRAME, "PT_GNU_EH_FRAME")
    _slice(raw, eh_frame[2], eh_frame[5], "eh_frame")

    loads = [p for p in programs if p[0] == PT_LOAD]
    if not loads:
        raise ShellRefusal("missing_PT_LOAD")

    page = 4096
    for idx, load in enumerate(loads):
        _, flags, off, vaddr, _, filesz, memsz, align = load
        aligned = (align == spec["page_exact"]) if spec["page_exact"] else (align > 0 and (align & (align - 1)) == 0)
        if not aligned or (vaddr % align != off % align) or memsz < filesz:
            raise ShellRefusal("load", f"{idx}")
        if (flags & (PF_W | PF_X)) == (PF_W | PF_X):
            raise ShellRefusal("wx_load", f"{idx}")
        _slice(raw, off, filesz, f"load {idx}")
        page = max(page, align)

    def load_file_offset(load, addr: int, length: int) -> int | None:
        if addr < load[3]:
            return None
        skip = addr - load[3]
        if skip + length > load[5]:
            return None
        return load[2] + skip

    def any_load_maps(mask: int, addr: int, length: int, off: int) -> bool:
        return any((l[1] & mask) == mask and load_file_offset(l, addr, length) == off for l in loads)

    if phdr[2] != phoff or phdr[5] != table_size or phdr[6] != table_size or not any_load_maps(0, phdr[3], table_size, phoff):
        raise ShellRefusal("header", "PT_PHDR")
    if not any((l[1] & PF_X) and l[3] <= entry_point < l[3] + l[5] for l in loads):
        raise ShellRefusal("header", "entry_point")

    entry = named(".hirsel_host_entry")
    if (
        entry[1] != SHT_PROGBITS
        or (entry[2] & (SHF_ALLOC | SHF_EXECINSTR)) != (SHF_ALLOC | SHF_EXECINSTR)
        or entry[5] != 16
        or entry[3] % spec["entry_align"] != 0
        or not any_load_maps(PF_X, entry[3], entry[5], entry[4])
    ):
        raise ShellRefusal("section_.hirsel_host_entry")
    if _slice(raw, entry[4], entry[5], "entry stub") != spec["stub"]:
        raise ShellRefusal("entry_not_initial")

    data = named(".hirsel_atom_data")
    if (
        data[1] != SHT_PROGBITS
        or (data[2] & (SHF_ALLOC | SHF_WRITE | SHF_EXECINSTR)) != (SHF_ALLOC | SHF_WRITE)
        or data[5] == 0
        or not any_load_maps(PF_W, data[3], data[5], data[4])
    ):
        raise ShellRefusal("section_.hirsel_atom_data")
    if any(b != 0 for b in _slice(raw, data[4], data[5], "atom data")):
        raise ShellRefusal("data_not_zero")
    if relro[3] + relro[6] != data[3]:
        raise ShellRefusal("relro", f"{hex(relro[3] + relro[6])} != {hex(data[3])}")

    names_sec = named(".hirsel_host_names")
    if (names_sec[2] & SHF_ALLOC) != 0 or (names_sec[2] & SHF_GNU_RETAIN) == 0:
        raise ShellRefusal("section_.hirsel_host_names")
    if names_sec[5] != 0:
        raise ShellRefusal("names_not_empty", f"size={names_sec[5]}")

    abi_sec = named(".hirsel_task_abi")
    if abi_sec[1] != SHT_PROGBITS or (abi_sec[2] & SHF_ALLOC) != 0 or (abi_sec[2] & SHF_GNU_RETAIN) == 0:
        raise ShellRefusal("section_.hirsel_task_abi")
    abi_bytes = _slice(raw, abi_sec[4], abi_sec[5], "task abi")
    inv_hex = hashlib.sha256(b"\x00" + abi_bytes).hexdigest()
    if abi_bytes != EMPTY_ABI_TEXT or inv_hex != EMPTY_IMPORTS_V1:
        raise ShellRefusal("inventory_digest", inv_hex)

    # Symbol tables: zero-size __hirsel_atom_host_imports in RELRO, zero hirsel_core_* symbols.
    symtabs = [s for s in sections if s[1] == SHT_SYMTAB]
    if len(symtabs) != 1:
        raise ShellRefusal("missing_.symtab")
    symtab = symtabs[0]
    if symtab[9] != 24 or symtab[5] % 24 != 0 or symtab[6] >= shnum:
        raise ShellRefusal("section_.symtab")
    strtab_sec = sections[symtab[6]]
    strtab = _slice(raw, strtab_sec[4], strtab_sec[5], "strtab")
    table_syms = []
    sym_names = []
    for off in range(symtab[4], symtab[4] + symtab[5], 24):
        st_name, st_info, _, st_shndx, st_value, st_size = struct.unpack_from("<IBBHQQ", raw, off)
        sname = _cstr(strtab, st_name, "sym name").decode("utf-8", "strict")
        if sname:
            sym_names.append(sname)
        if sname == "__hirsel_atom_host_imports":
            table_syms.append((st_value, st_size))
        if sname in ("__hirsel_atom_exec_binding", "hirsel_core_os_exec_ops"):
            raise ShellRefusal("exec_binding", sname)
        if sname.startswith("hirsel_core_"):
            raise ShellRefusal("hirsel_core_symbol", sname)
    if len(table_syms) != 1:
        raise ShellRefusal("missing_export_table")
    table_addr, table_size = table_syms[0]
    if table_size != 0:
        raise ShellRefusal("import_table_size", f"{table_size}")
    if table_addr % 8 != 0 or not (relro[3] <= table_addr <= relro[3] + relro[6]):
        raise ShellRefusal("relro", "export table outside RELRO")

    # Dynamic table, DT_NEEDED, .dynsym, and .rela.dyn.
    dyn_sec = named(".dynamic")
    dyn_prog = unique_prog(PT_DYNAMIC, "PT_DYNAMIC")
    if (
        dyn_sec[1] != SHT_DYNAMIC
        or dyn_sec[9] != 16
        or dyn_sec[5] % 16 != 0
        or not any_load_maps(PF_R, dyn_sec[3], dyn_sec[5], dyn_sec[4])
        or dyn_prog[2] != dyn_sec[4]
        or dyn_prog[3] != dyn_sec[3]
        or dyn_prog[5] != dyn_sec[5]
        or dyn_prog[6] != dyn_sec[5]
    ):
        raise ShellRefusal("section_.dynamic")

    dynstr_sec = named(".dynstr")
    dynstr = _slice(raw, dynstr_sec[4], dynstr_sec[5], "dynstr")
    dynsym_sec = named(".dynsym")
    if dynsym_sec[1] != SHT_DYNSYM or dynsym_sec[9] != 24 or dynsym_sec[5] % 24 != 0:
        raise ShellRefusal("section_.dynsym")
    dynsym_names = []
    for off in range(dynsym_sec[4], dynsym_sec[4] + dynsym_sec[5], 24):
        st_name = struct.unpack_from("<I", raw, off)[0]
        sname = _cstr(dynstr, st_name, "dynsym name").decode("utf-8", "strict")
        if sname:
            dynsym_names.append(sname)
        if sname.startswith("hirsel_core_"):
            raise ShellRefusal("hirsel_core_symbol", sname)

    tags: dict[int, int] = {}
    needed: list[str] = []
    for at in range(dyn_sec[4], dyn_sec[4] + dyn_sec[5], 16):
        tag, val = struct.unpack_from("<QQ", raw, at)
        if tag in (DT_REL, DT_RELR):
            raise ShellRefusal("section_.dynamic", "unsupported rel")
        if tag == DT_NEEDED:
            needed.append(_cstr(dynstr, val, "DT_NEEDED").decode("utf-8", "strict"))
        elif tag in (DT_NULL, DT_RELA, DT_RELASZ, DT_RELAENT, DT_JMPREL, DT_PLTREL, DT_PLTRELSZ, DT_RELACOUNT):
            if tag in tags:
                raise ShellRefusal("section_.dynamic", "duplicate tag")
            tags[tag] = at + 8
            if tag == DT_NULL:
                break
    if needed != ["libc.so.6"]:
        raise ShellRefusal("needed", str(needed))
    if DT_NULL not in tags or DT_RELA not in tags or DT_RELASZ not in tags or DT_RELAENT not in tags:
        raise ShellRefusal("section_.dynamic", "missing rela tags")
    if struct.unpack_from("<Q", raw, tags[DT_RELAENT])[0] != 24:
        raise ShellRefusal("section_.dynamic", "relaent")
    rela_sec = named(".rela.dyn")
    rela_addr = struct.unpack_from("<Q", raw, tags[DT_RELA])[0]
    rela_size = struct.unpack_from("<Q", raw, tags[DT_RELASZ])[0]
    if (
        rela_sec[1] != SHT_RELA
        or rela_sec[9] != 24
        or rela_sec[5] % 24 != 0
        or not any_load_maps(PF_R, rela_sec[3], rela_sec[5], rela_sec[4])
        or rela_sec[3] != rela_addr
        or rela_sec[5] != rela_size
    ):
        raise ShellRefusal("section_.rela.dyn")
    relacount = struct.unpack_from("<Q", raw, tags[DT_RELACOUNT])[0] if DT_RELACOUNT in tags else 0
    if relacount > rela_size // 24:
        raise ShellRefusal("section_.dynamic", "relacount")
    plt_tags = (DT_JMPREL in tags, DT_PLTREL in tags, DT_PLTRELSZ in tags)
    plt_sec = None
    if any(plt_tags):
        if not all(plt_tags) or struct.unpack_from("<Q", raw, tags[DT_PLTREL])[0] != DT_RELA:
            raise ShellRefusal("section_.dynamic", "plt tags")
        plt_sec = named(".rela.plt")
        plt_addr = struct.unpack_from("<Q", raw, tags[DT_JMPREL])[0]
        plt_size = struct.unpack_from("<Q", raw, tags[DT_PLTRELSZ])[0]
        if (
            plt_sec[1] != SHT_RELA
            or plt_sec[9] != 24
            or plt_sec[5] % 24 != 0
            or not any_load_maps(PF_R, plt_sec[3], plt_sec[5], plt_sec[4])
            or plt_sec[3] != plt_addr
            or plt_sec[5] != plt_size
        ):
            raise ShellRefusal("section_.rela.plt")
    for is_plt, sec in ((False, rela_sec), (True, plt_sec)):
        if sec is None:
            continue
        for idx, at in enumerate(range(sec[4], sec[4] + sec[5], 24)):
            site, r_info, _ = struct.unpack_from("<QQQ", raw, at)
            if not is_plt and idx < relacount and r_info != spec["relative"]:
                raise ShellRefusal("section_.dynamic", "relacount kind")
            for forbidden_start, forbidden_len in ((entry[3], entry[5]), (data[3], data[5])):
                if site < forbidden_start + forbidden_len and forbidden_start < site + 8:
                    raise ShellRefusal("relocation_overlap", hex(site))

    # Geometry and canonical digests (identical to standalone.hirsel & image.rs).
    occupied: list[tuple[int, int]] = []
    max_end = len(raw)
    for l in loads:
        st = _page_floor(l[3], page)
        en = _page_ceil(l[3] + l[6], page)
        occupied.append((st, en - st))
        max_end = max(max_end, en)
    for prev, cur in zip(occupied, occupied[1:]):
        if prev[0] + prev[1] > cur[0]:
            raise ShellRefusal("relro", "overlapping loads")
    last = loads[-1]
    dedicated = (
        last[3] == data[3]
        and last[4] == data[3]
        and last[2] == data[4]
        and last[5] == data[5]
        and last[6] == data[5]
        and last[1] == (PF_R | PF_W)
        and last[7] == page
        and data[3] % page == 0
        and all(s + ln <= data[3] for s, ln in occupied[:-1])
    )
    if not dedicated:
        raise ShellRefusal("relro", "data load not dedicated")

    window_start = _page_ceil(max_end, page)
    reach = entry[3] + spec["reach"]
    if _page_ceil(window_start + grown_size, page) >= reach:
        raise ShellRefusal("window")
    code_and_headers = _page_ceil(grown_size, page) + page
    avail = reach - window_start - 1
    room = max(0, avail - code_and_headers)
    relro_growth = max(_page_floor(data[5], page), _page_floor(room, page))

    patchable = sorted([(entry[4], entry[5]), (data[4], data[5])])
    link_fields = sorted([(32, 8), (40, 8), (56, 2), (60, 2), (tags[DT_RELA], 8), (tags[DT_RELASZ], 8)])

    image_digest = hashlib.sha256(raw).digest()
    abi_buf = bytearray(b"hirsel-target-shell-abi\x00")
    abi_buf.append(spec["tag"])
    _put_str(abi_buf, spec["contract"])
    _put_u64(abi_buf, 0)
    _put_u64(abi_buf, 1)
    _put_str(abi_buf, DIRECT_ENTRY)
    abi_digest = hashlib.sha256(abi_buf).digest()

    desc_buf = bytearray(b"hirsel-target-shell\x00")
    desc_buf.extend(struct.pack("<H", OPERATION_ABI_VERSION))
    desc_buf.append(spec["tag"])
    desc_buf.extend(abi_digest)
    desc_buf.extend(image_digest)
    _put_u64(desc_buf, 0)
    _put_u64(desc_buf, 1)
    _put_str(desc_buf, DIRECT_ENTRY)
    desc_buf.extend(struct.pack("<HH", APPENDED_LOADS, APPENDED_LOADS))
    _put_u64(desc_buf, page)
    _put_ranges(desc_buf, [(window_start, reach - window_start)])
    _put_ranges(desc_buf, occupied)
    _put_u64(desc_buf, len(raw))
    _put_u64(desc_buf, relro_growth)
    _put_ranges(desc_buf, patchable)
    _put_ranges(desc_buf, link_fields)
    _put_u64(desc_buf, 1)
    _put_u64(desc_buf, eh_frame[2])
    descriptor_digest = hashlib.sha256(desc_buf).digest()

    return {
        "target": triple,
        "size": len(raw),
        "image_sha256": image_digest.hex(),
        "abi_digest": abi_digest.hex(),
        "descriptor_digest": descriptor_digest.hex(),
        "inventory_sha256": inv_hex,
        "needed": needed,
        "symtab_count": len(sym_names),
        "dynsym": dynsym_names,
        "entry_offset": entry[4],
        "data_offset": data[4],
        "names_sh_idx": by_name[".hirsel_host_names"][0],
        "abi_offset": abi_sec[4],
        "shoff": shoff,
        "phoff": phoff,
        "phnum": phnum,
        "symtab": symtab,
        "strtab_sec": strtab_sec,
        "dynstr_sec": dynstr_sec,
        "shstr_sec": shstr_sec,
    }


def _bwrap_cmd(triple: str, binary: Path) -> list[str]:
    spec = TARGETS[triple]
    loader = spec["interpreter"].rstrip(b"\x00").decode()
    libc = spec["libc_host"]
    if Path("/usr/bin/bwrap").exists() and libc and Path(libc).exists() and Path(loader).exists():
        return [
            "/usr/bin/bwrap", "--unshare-all", "--clearenv", "--new-session", "--die-with-parent",
            "--tmpfs", "/tmp", "--chdir", "/tmp",
            "--ro-bind", loader, loader,
            "--ro-bind", libc, libc,
            "--ro-bind", str(binary), "/candidate", "--", "/candidate",
        ]
    return [str(binary)]


def check_unfilled_execution(triple: str, shell_path: Path) -> None:
    if triple != "x86_64-unknown-linux-gnu":
        return
    if os.access(shell_path, os.X_OK):
        res = subprocess.run(_bwrap_cmd(triple, shell_path), capture_output=True, env={"LC_ALL": "C"})
    else:
        with tempfile.TemporaryDirectory(prefix="hirsel-empty-shell-run-") as tmp:
            exe = Path(tmp) / "shell"
            exe.write_bytes(shell_path.read_bytes())
            exe.chmod(0o500)
            res = subprocess.run(_bwrap_cmd(triple, exe), capture_output=True, env={"LC_ALL": "C"})
    if res.returncode != 103 or res.stdout or res.stderr:
        raise AssertionError(f"unfilled shell expected exit 103, got {res}")


def _expect_refusal(code: str, fn) -> None:
    try:
        fn()
    except ShellRefusal as err:
        if err.code != code:
            raise AssertionError(f"expected refusal {code!r}, got {err.code!r} ({err})") from err
        return
    raise AssertionError(f"expected refusal {code!r}, but shell was accepted")


def _find_unique(raw: bytes, needle: bytes) -> int:
    at = raw.find(needle)
    assert at >= 0 and raw.find(needle, at + 1) < 0, f"needle not unique: {needle!r}"
    return at


def check_negative_oracles(triple: str, raw: bytes, map_text: str, info: dict, regular_raw: bytes | None) -> None:
    other = "aarch64-unknown-linux-gnu" if triple == "x86_64-unknown-linux-gnu" else "x86_64-unknown-linux-gnu"

    if regular_raw is not None:
        try:
            read_empty_shell(triple, regular_raw)
        except ShellRefusal:
            pass
        else:
            raise AssertionError("regular shell was mistakenly accepted as empty shell")

    # Mutated link maps must fail inventory verification.
    _expect_refusal(
        "link_map_input",
        lambda: verify_link_map(map_text + "\n            1700             1700       10    16         /tmp/libhirsel_core_rt.a(core.o):(.text)\n"),
    )
    _expect_refusal(
        "link_map_symbol",
        lambda: verify_link_map(map_text + "\n            1700             1700       10     1                 hirsel_core_main_error\n"),
    )

    def mutated(edit):
        buf = bytearray(raw)
        edit(buf)
        return bytes(buf)

    _expect_refusal("truncated", lambda: read_empty_shell(triple, raw[:-1]))
    _expect_refusal("machine", lambda: read_empty_shell(other, raw))
    _expect_refusal(
        "entry_not_initial",
        lambda: read_empty_shell(triple, mutated(lambda b: b.__setitem__(slice(info["entry_offset"], info["entry_offset"] + 5), b"\xe9\x10\x00\x00\x00"))),
    )
    _expect_refusal(
        "data_not_zero",
        lambda: read_empty_shell(triple, mutated(lambda b: b.__setitem__(info["data_offset"] + 4095, 1))),
    )
    _expect_refusal(
        "inventory_digest",
        lambda: read_empty_shell(triple, mutated(lambda b: b.__setitem__(info["abi_offset"], b[info["abi_offset"]] ^ 1))),
    )

    def rename_shstr(old: bytes, new: bytes):
        assert len(old) == len(new)
        at = _find_unique(raw, old)
        return mutated(lambda b: b.__setitem__(slice(at, at + len(new)), new))

    _expect_refusal("missing_.hirsel_task_abi", lambda: read_empty_shell(triple, rename_shstr(b".hirsel_task_abi\x00", b".xirsel_task_abi\x00")))
    _expect_refusal("build_id", lambda: read_empty_shell(triple, rename_shstr(b".hirsel_host_names", b".note.gnu.build-id")))

    # Non-empty .hirsel_host_names (sh_size = 1).
    names_sh_size_at = info["shoff"] + info["names_sh_idx"] * 64 + 32
    _expect_refusal(
        "names_not_empty",
        lambda: read_empty_shell(triple, mutated(lambda b: struct.pack_into("<Q", b, names_sh_size_at, 1))),
    )

    # Non-zero __hirsel_atom_host_imports symbol size.
    symtab = info["symtab"]
    strtab = raw[info["strtab_sec"][4]:info["strtab_sec"][4] + info["strtab_sec"][5]]
    imp_off = None
    for off in range(symtab[4], symtab[4] + symtab[5], 24):
        st_name = struct.unpack_from("<I", raw, off)[0]
        if _cstr(strtab, st_name, "sym") == b"__hirsel_atom_host_imports":
            imp_off = off
            break
    assert imp_off is not None
    _expect_refusal(
        "import_table_size",
        lambda: read_empty_shell(triple, mutated(lambda b: struct.pack_into("<Q", b, imp_off + 16, 8))),
    )

    # W^X load, executable stack, and broken RELRO.
    def phdr_at(kind: int) -> int:
        for i in range(info["phnum"]):
            at = info["phoff"] + i * 56
            if struct.unpack_from("<I", raw, at)[0] == kind:
                return at
        raise AssertionError(f"missing phdr {kind}")

    load_at = phdr_at(PT_LOAD)
    _expect_refusal("wx_load", lambda: read_empty_shell(triple, mutated(lambda b: struct.pack_into("<I", b, load_at + 4, PF_R | PF_W | PF_X))))
    stack_at = phdr_at(PT_GNU_STACK)
    _expect_refusal("executable_stack", lambda: read_empty_shell(triple, mutated(lambda b: struct.pack_into("<I", b, stack_at + 4, PF_R | PF_W | PF_X))))
    relro_at = phdr_at(PT_GNU_RELRO)
    relro_memsz = struct.unpack_from("<Q", raw, relro_at + 40)[0]
    _expect_refusal("relro", lambda: read_empty_shell(triple, mutated(lambda b: struct.pack_into("<Q", b, relro_at + 40, relro_memsz - 8))))

    # Altered DT_NEEDED library name and stray hirsel_core_* symbol.
    libc_at = _find_unique(raw, b"libc.so.6\x00")
    _expect_refusal("needed", lambda: read_empty_shell(triple, mutated(lambda b: b.__setitem__(slice(libc_at, libc_at + 9), b"libm.so.6"))))
    csu_at = _find_unique(raw, b"__libc_csu_init\x00")
    _expect_refusal("hirsel_core_symbol", lambda: read_empty_shell(triple, mutated(lambda b: b.__setitem__(slice(csu_at, csu_at + 15), b"hirsel_core_bad"))))


def check_compiler_laws(compiler: Path, shell_bytes: bytes, descriptor: str, expect_admit: bool) -> None:
    def invoke(source: bytes, grants: list[str], desc: str = descriptor):
        args = [str(compiler), "standalone", "--shell", str(len(shell_bytes)), "--descriptor", desc, *grants, f"main:{len(source)}"]
        return subprocess.run(args, input=shell_bytes + source, capture_output=True, env={"LC_ALL": "C"})

    # 1. A program requiring runtime imports (Tasks) MUST refuse the empty shell.
    tasks_src = b"pub fn main(t: Tasks) -> Result[(), Exit] waits { Ok(()) }\n"
    r_tasks = invoke(tasks_src, ["--grant", "Tasks"])
    if r_tasks.returncode != 70 or r_tasks.stdout or not r_tasks.stderr:
        raise AssertionError(f"Tasks program was not refused on empty shell: {r_tasks}")

    # 2. A stale/wrong descriptor MUST be refused.
    plain_src = b"fn main() -> i64 { 37 }\n"
    r_bad = invoke(plain_src, [], desc="0" * 64)
    if r_bad.returncode != 70 or r_bad.stdout or not r_bad.stderr:
        raise AssertionError(f"wrong descriptor was not refused: {r_bad}")

    # 3. Ordinary zero-import program admission (requires Compiler 8de90572's standalone.hirsel cut).
    if expect_admit:
        r_ok = invoke(plain_src, [])
        if r_ok.returncode != 0 or r_ok.stderr or not r_ok.stdout:
            raise AssertionError(f"zero-import program failed on empty shell: {r_ok}")
        for marker in FORBIDDEN_MARKERS:
            if marker in r_ok.stdout:
                raise AssertionError(f"filled empty-shell binary contains {marker!r}")
        with tempfile.TemporaryDirectory(prefix="hirsel-empty-shell-") as tmp:
            exe = Path(tmp) / "prog"
            exe.write_bytes(r_ok.stdout)
            exe.chmod(0o500)
            run = subprocess.run(_bwrap_cmd("x86_64-unknown-linux-gnu", exe), capture_output=True, env={"LC_ALL": "C"})
            if run.returncode != 37 or run.stdout or run.stderr:
                raise AssertionError(f"filled zero-import program returned {run}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", default="x86_64-unknown-linux-gnu", choices=sorted(TARGETS))
    parser.add_argument("--shell", type=Path, required=True)
    parser.add_argument("--map", type=Path, required=True)
    parser.add_argument("--regular-shell", type=Path)
    parser.add_argument("--compiler", type=Path)
    parser.add_argument("--expect-admit", action="store_true")
    args = parser.parse_args()

    raw = args.shell.read_bytes()
    map_text = args.map.read_text()
    link_info = verify_link_map(map_text)
    info = read_empty_shell(args.target, raw)
    check_unfilled_execution(args.target, args.shell)
    regular_raw = args.regular_shell.read_bytes() if args.regular_shell else None
    check_negative_oracles(args.target, raw, map_text, info, regular_raw)
    if args.compiler:
        check_compiler_laws(args.compiler, raw, info["descriptor_digest"], args.expect_admit)
    print(
        f"PASS {args.target} size={info['size']} image={info['image_sha256']} "
        f"abi={info['abi_digest']} descriptor={info['descriptor_digest']} "
        f"inventory={info['inventory_sha256']} inputs={link_info['inputs']} "
        f"needed={info['needed']} symtab={info['symtab_count']}"
    )


if __name__ == "__main__":
    main()
