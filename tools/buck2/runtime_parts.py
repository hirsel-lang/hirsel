#!/usr/bin/env python3
"""Derive a self-contained runtime archive and its compiler builtins.

The builtins archive holds the runtime archive's `compiler_builtins` members in
archive order. These give program libraries the same integer and float helpers
the runtime archive gives executables. Both archives are deterministic.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile


def quote_mri(path):
    path = str(path)
    if any(c in path for c in '\n\r"'):
        raise ValueError("archive artifact path cannot be represented in MRI")
    return '"' + path + '"'


def bundle(ar, output, archives, objects, environment):
    # ADDLIB expands thin archives without losing identical member names.
    script = ["CREATE " + quote_mri(output)]
    script.extend("ADDLIB " + quote_mri(path) for path in archives)
    script.extend("ADDMOD " + quote_mri(path) for path in objects)
    script.extend(["SAVE", "END", ""])
    subprocess.run([ar, "-M"], input="\n".join(script), text=True, check=True, env=environment)


def associate_elf_section(path, name, section_type, size, owner_suffixes):
    """Tie an init or fini array to the section that needs it."""
    data = bytearray(path.read_bytes())
    header = struct.Struct("<16sHHIQQQIHHHHHH")
    identity, kind, _, _, _, _, offset, _, _, _, _, stride, count, strings = header.unpack_from(data)
    section = struct.Struct("<IIQQQQIIQQ")
    if identity[:6] != b"\x7fELF\x02\x01" or kind != 1 or stride != section.size:
        raise ValueError(f"{path.name}: expected a little-endian ELF64 object")
    string_start = section.unpack_from(data, offset + strings * stride)[4]
    names = {}
    owners = []
    for index in range(count):
        fields = section.unpack_from(data, offset + index * stride)
        start = string_start + fields[0]
        candidate = bytes(data[start:data.index(0, start)])
        names[candidate] = index
        if fields[2] & 2 and candidate.endswith(owner_suffixes):  # SHF_ALLOC
            owners.append(index)
    if len(owners) != 1:
        raise ValueError(f"{path.name}: expected one section ending in {owner_suffixes}")
    entry = offset + names[name] * stride
    fields = list(section.unpack_from(data, entry))
    if fields[1] != section_type or fields[5] != size or fields[6] != 0:
        raise ValueError(f"{path.name}: unexpected lifecycle section {name!r}")
    fields[2] |= 0x80  # SHF_LINK_ORDER
    fields[6] = owners[0]  # sh_link
    section.pack_into(data, entry, *fields)
    path.write_bytes(data)


# S_MOD_INIT_FUNC_POINTERS, S_MOD_TERM_FUNC_POINTERS,
# S_THREAD_LOCAL_INIT_FUNCTION_POINTERS and S_INIT_FUNC_OFFSETS.
MACHO_INITIALIZERS = {0x09, 0x0a, 0x15, 0x16}


def archive_members(data):
    """Yield (name, bytes) for each member of a GNU or BSD archive."""
    if data[:8] != b"!<arch>\n":
        raise ValueError("not an archive")
    at = 8
    while at < len(data):
        name = data[at:at + 16].rstrip(b" ").decode()
        size = int(data[at + 48:at + 58])
        body = data[at + 60:at + 60 + size]
        if name.startswith("#1/"):
            length = int(name[3:])
            name, body = body[:length].rstrip(b"\0").decode(), body[length:]
        yield name, body
        at += 60 + size + size % 2


def macho_initializers(data):
    """The initializer sections of a 64-bit Mach-O object, as SEGMENT,SECTION."""
    if data[:4] != b"\xcf\xfa\xed\xfe":
        return []
    count, = struct.unpack_from("<I", data, 16)
    found = []
    at = 32
    for _ in range(count):
        command, size = struct.unpack_from("<II", data, at)
        if command == 0x19:  # LC_SEGMENT_64
            sections, = struct.unpack_from("<I", data, at + 64)
            for index in range(sections):
                section = at + 72 + 80 * index
                length, = struct.unpack_from("<Q", data, section + 40)
                flags, = struct.unpack_from("<I", data, section + 64)
                if length and flags & 0xff in MACHO_INITIALIZERS:
                    names = data[section:section + 32]
                    found.append(names[16:].rstrip(b"\0").decode() + "," + names[:16].rstrip(b"\0").decode())
        at += size
    return found


# Program archives supply Hirsel executables and embed archives. They refuse
# Mach-O initializers but preserve ELF lifecycle sections (EMB-1). Host archives
# supply standalone host tools, which may need Mach-O initializers, such as
# mimalloc's `override` constructor in the Store retain helper.
ROLES = ("program", "host", "desktop")


def refuse_macho_initializers(archive):
    # A Hirsel Mach-O image carries no initializers (docs/spec/foreign.md);
    # a program member that brings one fails every Darwin link that keeps it.
    found = [f"{name}: {section}"
             for name, body in archive_members(Path(archive).read_bytes())
             for section in macho_initializers(body)]
    if found:
        raise SystemExit(f"{archive}: Mach-O initializers in program runtime members: {found}")


def elf_sections(data):
    if data[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<HH", data, 16) != (1, 62):
        return None
    table, = struct.unpack_from("<Q", data, 40)
    stride, count = struct.unpack_from("<HH", data, 58)
    section = struct.Struct("<IIQQQQIIQQ")
    if stride != section.size:
        raise ValueError("unexpected x86-64 section table")
    return [section.unpack_from(data, table + n * stride) for n in range(count)]


def hidden_hs_symbols(archive):
    blob = archive.read_bytes()
    if blob[:8] != b"!<arch>\n":
        return set()
    names, pos = set(), 8
    while pos + 60 <= len(blob):
        size = int(blob[pos + 48:pos + 58])
        member = blob[pos + 60:pos + 60 + size]
        pos += 60 + size + (size & 1)
        sections = elf_sections(member)
        if not sections:
            continue
        for _, kind, _, _, offset, sz, link, _, _, entry in sections:
            if kind != 2 or entry != 24:  # SHT_SYMTAB
                continue
            strings = sections[link]
            str_start, str_end = strings[4], strings[4] + strings[5]
            for at in range(offset, offset + sz, entry):
                st_name, _, st_other, st_shndx = struct.unpack_from("<IBBH", member, at)
                if st_other & 3 == 2 and 0 < st_shndx < 0xff00:
                    nul = member.find(b"\0", str_start + st_name, str_end)
                    if nul > str_start + st_name:
                        names.add(member[str_start + st_name:nul + 1])
    return names


def relax_hidden_hs_calls(data, hidden):
    sections = elf_sections(data)
    if not sections:
        return 0
    changed = 0
    for _, kind, _, _, offset, size, link, target, _, entry in sections:
        if kind != 4 or entry != 24:  # SHT_RELA
            continue
        code, symbols = sections[target], sections[link]
        if not code[2] & 4 or symbols[1] != 2 or symbols[9] != 24:
            continue
        strings = sections[symbols[6]]
        str_start, str_end = strings[4], strings[4] + strings[5]
        for at in range(offset, offset + size, entry):
            disp, reloc, index, addend = struct.unpack_from("<QIIq", data, at)
            if reloc != 9 or addend != -4 or not 2 <= disp <= code[5] - 4:
                continue
            name, info, _, defined = struct.unpack_from("<IBBH", data, symbols[4] + index * 24)
            if defined or info >> 4 != 1:
                continue
            nul = data.find(b"\0", str_start + name, str_end)
            if nul < 0 or bytes(data[str_start + name:nul + 1]) not in hidden:
                continue
            end = code[4] + disp
            if data[end - 2:end] in (b"\xff\x15", b"\xff\x25"):
                struct.pack_into("<I", data, at + 8, 41)  # R_X86_64_GOTPCRELX
                changed += 1
            elif disp >= 3 and data[end - 3] in (0x48, 0x4c) and data[end - 2] == 0x8b and data[end - 1] & 0xc7 == 0x05:
                struct.pack_into("<I", data, at + 8, 42)  # R_X86_64_REX_GOTPCRELX
                changed += 1
    return changed


def relax_host(ar, archive, environment, scratch, listing):
    members = re.findall(r"^hirsel_(?:native|rt)_host-[^/\n]+\.rcgu\.o$", listing, re.MULTILINE)
    if not members:
        return
    hidden = None
    for name in members:
        subprocess.run([ar, "x", archive, name], check=True, env=environment, cwd=scratch)
        data = bytearray((scratch / name).read_bytes())
        if not elf_sections(data):
            continue
        if hidden is None:
            hidden = hidden_hs_symbols(archive)
        if hidden and relax_hidden_hs_calls(data, hidden):
            (scratch / name).write_bytes(data)
            subprocess.run([ar, "rcsD", archive, name], check=True, env=environment, cwd=scratch)


def gate_aws_lc_lifecycle(tool, archive, environment, scratch):
    # The fat-LTO Rust object refers to AWS-LC even when none of those calls
    # survive GC. LLD follows SHF_LINK_ORDER from live state to its init and
    # fini arrays, so extracting the native members no longer roots them.
    ar = tool("llvm-ar")
    archive = Path(archive).resolve()
    listing = subprocess.check_output([ar, "t", archive], text=True, env=environment)
    relax_host(ar, archive, environment, scratch, listing)
    members = re.findall(r"^([a-f0-9]{16}-(?:bcm|crypto|cpucap)\.o)$", listing, re.MULTILINE)
    if not any(member.endswith("-bcm.o") for member in members):
        return
    by_name = {member.split("-", 1)[1]: member for member in members}
    if len(members) != 3 or set(by_name) != {"bcm.o", "crypto.o", "cpucap.o"}:
        raise ValueError(f"{archive}: ambiguous AWS-LC lifecycle members")
    bcm, crypto, cpucap = (by_name[name] for name in ("bcm.o", "crypto.o", "cpucap.o"))
    subprocess.run([ar, "x", archive, bcm, crypto, cpucap], check=True, env=environment, cwd=scratch)
    if (scratch / bcm).read_bytes()[:4] != b"\x7fELF":
        return

    # crypto.c initializes the architecture's capability word in cpucap.c.
    # An ELF link-order association stays within one object.
    cpu = "aws-lc-cpu.o"
    subprocess.run([tool("ld.lld"), "-r", "-o", cpu, crypto, cpucap],
                   check=True, env=environment, cwd=scratch)
    associate_elf_section(scratch / cpu, b".init_array", 14, 8,
                          (b"_OPENSSL_ia32cap_P", b"_OPENSSL_armcap_P"))
    # Every public or private RNG request enters rand_bytes_impl before it
    # can establish the thread or global jitter state cleaned up at exit.
    associate_elf_section(scratch / bcm, b".fini_array", 15, 16, (b".text.rand_bytes_impl",))
    subprocess.run([ar, "d", archive, crypto, cpucap], check=True, env=environment)
    subprocess.run([ar, "rcsD", archive, bcm, cpu], check=True, env=environment, cwd=scratch)


def bind_component(ar, runtime, component, table, adapter, environment, *, output=None):
    literal = table.read_text().split("pub const TABLE: String =", 1)[1].lstrip()
    value, _ = json.JSONDecoder().raw_decode(literal)
    digest = hashlib.sha256(value.encode()).digest()
    if adapter.suffix == ".hirsel":
        pin = adapter.read_text().split("const component: Inline[u64,4] = [", 1)[1].split("]", 1)[0]
        expected = struct.pack("<4Q", *(int(n, 16) for n in pin.split(",")))
    else:
        pin = adapter.read_text().split("pub const COMPONENT: Digest = [", 1)[1].split("]", 1)[0]
        expected = bytes(int(n, 16) for n in re.findall(r"0x[0-9a-f]{2}", pin))
    if expected != digest:
        raise ValueError("the decode adapter and component have different tables")
    members = subprocess.check_output([ar, "t", component], text=True, env=environment).splitlines()
    if members != ["hirsel_data_decode_component.o"]:
        raise ValueError(f"{component}: expected one closed object")
    obj = subprocess.check_output([ar, "p", component, members[0]], env=environment)
    archive = Path(runtime)
    data = archive.read_bytes()
    marker = b"HDWseal1"
    if data.count(marker + bytes(96)) != 1:
        raise ValueError(f"{runtime}: expected one unbound decode entry")
    seal = digest + hashlib.sha256(obj).digest() + hashlib.sha256(component.read_bytes()).digest()
    Path(output or archive).write_bytes(data.replace(marker + bytes(96), marker + seal))


def check_decode_members(nm, archive, environment):
    names = ("hirsel_core_data_decode", "hirsel_data_decode_component",
             "hirsel_pack_open_pool", "hirsel_core_step_leave")
    defined = {name: [] for name in names}
    imported = {name: [] for name in names}
    listing = subprocess.check_output(
        [nm, "-A", "--extern-only", archive], text=True, env=environment)
    for line in listing.splitlines():
        member, _, fields = line.rpartition(": ")
        parts = fields.split()
        if len(parts) < 2:
            continue
        kind, name = parts[-2:]
        name = name.removeprefix("_")
        if name in defined:
            if kind not in ("T", "U"):
                raise ValueError(f"{archive}: expected a strong function or import: {line}")
            (defined if kind == "T" else imported)[name].append(member)
    form, component, pool, step = names
    if not defined[step]:
        return
    if (len(defined[form]) != 1 or defined[component] or
            imported[component] != defined[form] or imported[form] != defined[pool] or
            len(defined[pool]) > 1 or imported[pool] or
            len(set(defined[step] + defined[form] + defined[pool])) != 2 + len(defined[pool])):
        raise ValueError(f"{archive}: decode members are not independent: {defined}, {imported}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--llvm", required=True, help="the pinned LLVM tree")
    parser.add_argument("--archive", required=True)
    parser.add_argument("--output", required=True)
    parser.add_argument("--keep-dwarf", action="store_true")
    parser.add_argument("--strip-eh-frame", action="store_true")
    parser.add_argument("--role", required=True, choices=ROLES)
    parser.add_argument("--builtins")
    parser.add_argument("--component", type=Path)
    parser.add_argument("--table", type=Path)
    parser.add_argument("--adapter", type=Path)
    parser.add_argument("--native-archive", action="append", default=[])
    parser.add_argument("--native-object", action="append", default=[])
    args = parser.parse_args()
    tree = Path(args.llvm).resolve()
    environment = {"LD_LIBRARY_PATH": str(tree / "lib"), "PATH": "/usr/bin:/bin"}
    tool = lambda name: str(tree / "bin" / name)
    for output in filter(None, [args.output, args.builtins]):
        Path(output).parent.mkdir(parents=True, exist_ok=True)
    if args.role == "desktop":
        refuse_macho_initializers(args.archive)
        check_decode_members(tool("llvm-nm"), args.archive, environment)
        bind_component(tool("llvm-ar"), args.archive, args.component, args.table, args.adapter, environment,
                       output=args.output)
        return
    with tempfile.TemporaryDirectory(prefix="hirsel-runtime-bundle-") as scratch:
        rust_archive = args.archive
        if args.strip_eh_frame:
            members = subprocess.check_output(
                [tool("llvm-ar"), "t", rust_archive], text=True, env=environment,
            ).splitlines()
            rust_members = [m for m in members if m.endswith(".rcgu.o")]
            if rust_members:
                work = Path(scratch) / "eh"
                work.mkdir()
                stripped = Path(scratch) / "rust-noeh.a"
                bundle(tool("llvm-ar"), stripped, [rust_archive], [], environment)
                subprocess.run(
                    [tool("llvm-ar"), "x", str(stripped), *rust_members],
                    check=True, cwd=work, env=environment,
                )
                for member in rust_members:
                    subprocess.run(
                        [tool("llvm-objcopy"),
                         "--remove-section=.eh_frame",
                         "--remove-section=.rela.eh_frame",
                         "--remove-section=.gcc_except_table",
                         "--remove-section=.rela.gcc_except_table",
                         str(work / member)],
                        check=True, env=environment,
                    )
                subprocess.run(
                    [tool("llvm-ar"), "d", str(stripped), *rust_members],
                    check=True, env=environment,
                )
                subprocess.run(
                    [tool("llvm-ar"), "rcsD", str(stripped), *rust_members],
                    check=True, cwd=work, env=environment,
                )
                rust_archive = stripped
        source = rust_archive
        if args.native_archive or args.native_object:
            source = Path(scratch) / "runtime.a"
            bundle(tool("llvm-ar"), source, [rust_archive, *args.native_archive],
                   args.native_object, environment)
        # Wasmtime's raw libcalls use #[used] to survive Rust LTO. Once Rust has
        # emitted native objects, the VM's builtin table supplies their live
        # relocations. Remove the ELF retention markers so that programs with
        # no contained modules can discard the VM at the final link.
        debug_flags = [] if args.keep_dwarf else ["--strip-debug"]
        subprocess.run([tool("llvm-objcopy"), *debug_flags, "--wildcard",
                        "--remove-section=.data.rel.ro.*8wasmtime7runtime2vm8libcalls3raw*9I_AM_USED",
                        source, args.output],
                       check=True, env=environment)
        if args.role == "program":
            refuse_macho_initializers(args.output)
            check_decode_members(tool("llvm-nm"), args.output, environment)
        gate_aws_lc_lifecycle(tool, args.output, environment, Path(scratch))
        if args.component:
            bind_component(tool("llvm-ar"), args.output, args.component, args.table, args.adapter, environment)
    if args.builtins:
        members = subprocess.check_output([tool("llvm-ar"), "t", args.output], text=True, env=environment).split()
        chosen = [m for m in members if m.startswith("compiler_builtins-")]
        if not chosen or len(set(chosen)) != len(chosen):
            raise SystemExit(f"{args.output}: {len(chosen)} compiler_builtins members, or duplicate names")
        with tempfile.TemporaryDirectory(prefix="hirsel-runtime-parts-") as scratch:
            subprocess.run([tool("llvm-ar"), "x", f"--output={scratch}", str(Path(args.output).resolve()), *chosen], check=True, env=environment)
            subprocess.run([tool("llvm-ar"), "rcsD", str(Path(args.builtins).resolve()), *chosen], check=True, cwd=scratch, env=environment)


if __name__ == "__main__":
    main()
