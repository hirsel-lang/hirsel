"""Encode the macOS 26 arm64 Direct runtime members and checked libSystem call sites."""
import argparse
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ASSEMBLY = Path(__file__).with_name("darwin-aarch64.s")
OUTPUT = ROOT / "compiler/hirsel-compiler/native_darwin.hirsel"
LIBSYSTEM_SYMBOLS = ROOT / "tools/native-toolchain/darwin/libSystem.symbols"

INTERNAL_CALLS = {"__hirsel_entry", "__hirsel_sha256_blocks"}

# Strict allowlist of unprefixed macOS 26 libSystem.B.dylib functions callable
# from Direct Darwin runtime members (including cd240193's arm_darwin_live_metadata).
ALLOWED_IMPORTS = (
    "_NSGetExecutablePath",
    "__error",
    "_exit",
    "clock_gettime",
    "close",
    "closedir",
    "connect",
    "fcntl",
    "fdopendir",
    "fstat",
    "fstatat",
    "getentropy",
    "geteuid",
    "getpeereid",
    "getpid",
    "getsockopt",
    "mmap",
    "mprotect",
    "munmap",
    "nanosleep",
    "openat",
    "poll",
    "proc_pidinfo",
    "pthread_fchdir_np",
    "read",
    "readdir",
    "shutdown",
    "signal",
    "socket",
    "write",
    "writev",
)


def byte_literal(data: bytes) -> str:
    return 'b"' + "".join(f"\\x{b:02x}" for b in data) + '"'


def assemble_sections() -> list[tuple[str, bytes, int, list[tuple[int, str]]]]:
    text = ASSEMBLY.read_text(encoding="utf-8")
    members = re.findall(r"^\.section \.text\.(\w+)", text, re.M)
    with tempfile.TemporaryDirectory() as tmp:
        obj = Path(tmp) / "darwin-runtime.o"
        subprocess.run(["aarch64-linux-gnu-as", "-o", obj, ASSEMBLY], check=True)

        # Parse relocations per section: R_AARCH64_CALL26 (+ 0) and __hirsel_region ADRP/ADD.
        relocs_by_section: dict[str, list[tuple[int, str]]] = {}
        current_section: str | None = None
        for line in subprocess.check_output(["readelf", "-rW", obj], text=True).splitlines():
            sec_match = re.match(r"^Relocation section '\.rela(\.text\.\w+)'", line)
            if sec_match:
                current_section = sec_match.group(1)
                relocs_by_section[current_section] = []
                continue
            if "R_AARCH64_" not in line:
                continue
            if current_section is None:
                raise ValueError(f"relocation outside .text.* section: {line}")
            match = re.fullmatch(
                r"([0-9a-f]+)\s+[0-9a-f]+\s+(R_AARCH64_CALL26|R_AARCH64_ADR_PREL_PG_HI21|R_AARCH64_ADD_ABS_LO12_NC)\s+0+\s+(\w+) \+ 0",
                line.strip(),
            )
            if not match:
                raise ValueError(f"unsupported Darwin relocation in {current_section}: {line}")
            offset = int(match.group(1), 16)
            kind = match.group(2)
            symbol = match.group(3)
            if kind == "R_AARCH64_CALL26":
                if symbol not in INTERNAL_CALLS and symbol not in ALLOWED_IMPORTS:
                    raise ValueError(f"disallowed Darwin import {symbol!r} in {current_section}")
                relocs_by_section[current_section].append((offset, symbol))
            else:
                if symbol != "__hirsel_region":
                    raise ValueError(f"unexpected Darwin address relocation {kind} {symbol!r} in {current_section}")
                tag = "@region_page" if kind == "R_AARCH64_ADR_PREL_PG_HI21" else "@region_off"
                relocs_by_section[current_section].append((offset, tag))

        # Locate trailing $d literal pools per section.
        sections, ends = {}, {}
        for row in subprocess.check_output(["readelf", "-sW", obj], text=True).splitlines():
            fields = row.split()
            if len(fields) == 8:
                section, name = fields[-2:]
                if name.startswith(".text."):
                    sections[section] = name
                if name == "$d" and section in sections:
                    ends.setdefault(sections[section], int(fields[1], 16))

        rows = []
        for name in members:
            section = ".text." + name
            raw = Path(tmp) / name
            subprocess.run(["aarch64-linux-gnu-objcopy", "-O", "binary", "-j", section, obj, raw], check=True)
            code = raw.read_bytes()
            code_len = ends.get(section, len(code))
            literal = len(code) - code_len
            if code_len % 4 != 0:
                raise ValueError(f"{section}: misaligned instruction region {code_len}")
            refs = sorted(relocs_by_section.get(section, []))
            calls = []
            for pos, (word,) in enumerate(struct.iter_unpack("<I", code[:code_len])):
                if word >> 26 == 0x25:
                    if word != 0x94000000:
                        raise ValueError(f"{section}: nonzero BL displacement at {4 * pos}")
                    calls.append(4 * pos)
                if word & 0xFFE0001F == 0xD4000001:
                    raise ValueError(f"{section}: raw svc instruction at {4 * pos}")
            call_refs = [offset for offset, sym in refs if not sym.startswith("@")]
            if calls != call_refs:
                raise ValueError(f"{section}: BL sites {calls} != relocations {refs}")
            for offset, sym in refs:
                if sym == "@region_page":
                    word, = struct.unpack_from("<I", code, offset)
                    if (word & 0x9F000000) != 0x90000000 or (word & 0x60FFFFE0) != 0:
                        raise ValueError(f"{section}: invalid ADRP at {offset}: 0x{word:08x}")
                elif sym == "@region_off":
                    word, = struct.unpack_from("<I", code, offset)
                    if (word & 0xFFC00000) != 0x91000000 or (word & 0x003FFC00) != 0:
                        raise ValueError(f"{section}: invalid ADD at {offset}: 0x{word:08x}")
            rows.append((name, code, literal, refs))
        return rows


def generate() -> str:
    lib = json.loads(LIBSYSTEM_SYMBOLS.read_text(encoding="utf-8"))
    if lib["install_name"] != "/usr/lib/libSystem.B.dylib" or lib["floor"] != "26.0":
        raise ValueError("libSystem.symbols install_name or floor mismatch")
    for name in ALLOWED_IMPORTS:
        entry = lib["symbols"].get("_" + name)
        if entry is None or entry.get("kind") != "function":
            raise ValueError(f"_{name} missing or not a function in libSystem.symbols")

    rows = assemble_sections()
    lines = [
        "// Generated by tools/self-hosting/darwin-runtime.py.",
        "fn darwin_imports() -> List[String] {",
        "    [",
        *(f'        "{name}",' for name in ALLOWED_IMPORTS),
        "    ]",
        "}",
        "",
        "fn arm_darwin(name: String) -> Option[(Bytes, u64, List[(u64, String)])] {",
        "    match name {",
    ]
    for name, code, literal, refs in rows:
        if not refs:
            lines.append(f'        "{name}" => Some(({byte_literal(code)}, {literal}, [])),')
        else:
            calls_expr = ", ".join(f'({offset}, "{sym}")' for offset, sym in refs)
            lines.append(f'        "{name}" => Some(({byte_literal(code)}, {literal}, [{calls_expr}])),')
    lines.extend([
        "        _ => None,",
        "    }",
        "}",
        "",
    ])
    return "\n".join(lines)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    output = generate()
    if args.check:
        if OUTPUT.read_text(encoding="utf-8") != output:
            raise SystemExit("Darwin arm64 runtime members are out of date")
    else:
        OUTPUT.write_text(output, encoding="utf-8")
