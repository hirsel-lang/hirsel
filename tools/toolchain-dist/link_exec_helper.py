"""Link a target runtime program (the Exec helper's Rust main, or a target
shell's startup object and runtime archive) against the pinned desktop kit."""

import hashlib
import json
from pathlib import Path
import subprocess
import sys

_SEAL_TAG = b"HDWseal1"
_COMPONENT_ARCHIVE = "libhirsel_data_decode_component.a"
_COMPONENT_OBJECT = "hirsel_data_decode_component.o"
_COMPONENT_TABLE_DIGEST = bytes.fromhex(
    "e2243e4dbf0ff56ccf1bd2ea57aaea61be35e6bb51e43944aa4095fea36b2b81"
)


def _archive_members(data):
    if data[:8] != b"!<arch>\n":
        raise ValueError("not an ar archive")
    at = 8
    long_names = b""
    while at < len(data):
        raw_name = data[at:at + 16].rstrip(b" ")
        size = int(data[at + 48:at + 58])
        body = data[at + 60:at + 60 + size]
        at += 60 + size + (size & 1)
        if raw_name in (b"/", b"/SYM64/"):
            continue
        if raw_name == b"//":
            long_names = body
            continue
        if raw_name.startswith(b"#1/"):
            nlen = int(raw_name[3:])
            name = body[:nlen].rstrip(b"\0").decode()
            body = body[nlen:]
        elif raw_name.startswith(b"/"):
            off = int(raw_name[1:])
            end = long_names.index(b"/\n", off)
            name = long_names[off:end].decode()
        else:
            name = raw_name.rstrip(b"/").decode()
        if name in ("__.SYMDEF", "__.SYMDEF SORTED", "__.SYMDEF_64", "__.SYMDEF_64 SORTED"):
            continue
        yield name, body


def verify_decode_component(archive):
    """Verify the companion decode component archive against archive's HDWseal1."""
    if archive is None:
        raise ValueError("decode component requires a runtime archive")
    component = archive.with_name(_COMPONENT_ARCHIVE)
    if not component.is_file():
        raise ValueError(f"missing companion decode component: {component}")
    rt_bytes = archive.read_bytes()
    entries = [body for name, body in _archive_members(rt_bytes) if name == "entry.c.pic.o"]
    if len(entries) != 1:
        raise ValueError(f"{archive}: expected one entry.c.pic.o member, found {len(entries)}")
    entry = entries[0]
    if entry.count(_SEAL_TAG) != 1:
        raise ValueError(f"{archive}: expected one {_SEAL_TAG.decode()} seal")
    start = entry.index(_SEAL_TAG) + len(_SEAL_TAG)
    seal = entry[start:start + 96]
    if len(seal) != 96:
        raise ValueError(f"{archive}: truncated decode component seal")
    if seal[:32] != _COMPONENT_TABLE_DIGEST:
        raise ValueError(f"{archive}: decode operation table digest mismatch")
    comp_bytes = component.read_bytes()
    if seal[64:96] != hashlib.sha256(comp_bytes).digest():
        raise ValueError(f"{component}: archive digest mismatch against HDWseal1")
    members = list(_archive_members(comp_bytes))
    if len(members) != 1 or members[0][0] != _COMPONENT_OBJECT:
        raise ValueError(f"{component}: expected single member {_COMPONENT_OBJECT}")
    if seal[32:64] != hashlib.sha256(members[0][1]).digest():
        raise ValueError(f"{component}: object digest mismatch against HDWseal1")
    return component


def main(kit, target, archive, output, objects=(), decode_component=False):
    row = json.loads((kit / 'manifest.json').read_text())['targets'][target]
    directory = kit / target
    libraries = [directory / name for name in row['libraries']]
    runtime = [archive] if archive is not None else []
    if decode_component:
        runtime.append(verify_decode_component(archive))
    if target.endswith('-apple-darwin'):
        floor = row['floor']
        args = ['-flavor', 'darwin', '-arch', 'arm64',
                '-platform_version', row['platform_version_name'], floor, floor,
                '-adhoc_codesign', '-dead_strip', '-dead_strip_dylibs', '-S', *runtime, *objects, *libraries]
    else:
        unwind = [directory / row['unwind_script']] if archive is not None else []
        args = ['-pie', '--eh-frame-hdr', '--hash-style=gnu', '-z', 'noexecstack',
                '--gc-sections', '--strip-debug', '-dynamic-linker', row['interpreter'],
                *row['options'], *(directory / name for name in row['start']), *runtime, *objects,
                *unwind, '--as-needed', *libraries,
                directory / row['nonshared'], *(directory / name for name in row['end'])]
    subprocess.run([kit / 'ld.lld', *args, '-o', output], check=True)


if __name__ == '__main__':
    argv = sys.argv[1:]
    decode_component = False
    if argv and argv[0] == '--decode-component':
        decode_component = True
        argv = argv[1:]
    archive = None if argv[2] == '-' else Path(argv[2])
    main(Path(argv[0]), argv[1], archive, Path(argv[3]), argv[4:], decode_component=decode_component)
