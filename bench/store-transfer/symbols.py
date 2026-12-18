"""Resolve the Store operation symbols the fixed transfer cohort counts."""

import hashlib
import json
import re
import subprocess
from pathlib import Path

OPERATIONS = {
    "fetches": ("store@1/store/fetch", "store@1/store/fetch_bytes"),
    "puts": ("store@1/store/put",),
    "admissions": ("store@1/store/admit_while",),
}
LINKAGE = re.compile(r"^h[0-9a-f]{64}(?:\.[a-z.]+)?$")
PROBE_SITE = re.compile(r"h[0-9a-f]{64}(?:\.[a-z.]+)?(?:@0x[0-9a-f]+)?")


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def elf_notes(path):
    return subprocess.check_output(["readelf", "-n", str(path)], text=True)


def build_id(path):
    match = re.search(r"Build ID: ([0-9a-f]+)", elf_notes(path))
    return match[1] if match else None


def debug_file(executable):
    """Find and verify the detached DWARF beside a Hirsel executable."""
    executable = Path(executable).resolve(strict=True)
    note_build = build_id(executable)
    image_digest = None
    if note_build:
        relative = Path(".build-id") / note_build[:2] / f"{note_build[2:]}.debug"
        candidates = [executable.parent / relative, Path("/usr/lib/debug") / relative]
    else:
        domain = b"hirsel.text.v1"
        image = executable.read_bytes()
        prefix = len(domain).to_bytes(8, "little") + domain + len(image).to_bytes(8, "little")
        digest = hashlib.sha256(prefix)
        digest.update(image)
        image_digest = digest.hexdigest()
        candidates = [executable.parent / ".hirsel-debug" / f"{image_digest}.debug"]
    debug = next((path for path in candidates if path.is_file()), None)
    if debug is None:
        raise ValueError(f"{executable}: no matching detached DWARF")
    if note_build and build_id(debug) != note_build:
        raise ValueError(f"{debug}: build ID differs from {executable}")
    if image_digest:
        marker = "Displaying notes found in: .note.hirsel.image-digest"
        note = elf_notes(debug).partition(marker)[2].partition("Displaying notes found in:")[0]
        recorded = re.search(r"description data: ([0-9a-f ]+)", note)
        if not recorded or recorded[1].replace(" ", "") != image_digest:
            raise ValueError(f"{debug}: Hirsel image digest differs from {executable}")
    return debug


def dwarf_functions(debug):
    """Map fully-qualified Hirsel body names to linkage symbols in detached DWARF."""
    process = subprocess.Popen(["llvm-dwarfdump", "--debug-info", str(debug)], text=True,
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    assert process.stdout is not None
    functions = {}
    name = linkage = None
    for line in process.stdout:
        if "DW_TAG_subprogram" in line:
            if name and linkage:
                functions.setdefault(name, set()).add(linkage)
            name = linkage = None
            continue
        if match := re.search(r'DW_AT_name\s+\("([^"]+)"\)', line):
            name = match[1]
        elif match := re.search(r'DW_AT_linkage_name\s+\("([^"]+)"\)', line):
            linkage = match[1]
    if name and linkage:
        functions.setdefault(name, set()).add(linkage)
    if process.wait() != 0:
        raise ValueError(f"{debug}: llvm-dwarfdump failed")
    return functions


def executable_symbols(executable):
    output = subprocess.check_output(["nm", "-an", str(executable)], text=True, stderr=subprocess.DEVNULL)
    result = set()
    for line in output.splitlines():
        fields = line.split()
        if len(fields) >= 3 and LINKAGE.fullmatch(fields[-1]):
            result.add(fields[-1])
    if not result:
        raise ValueError(f"{executable}: no Hirsel linkage symbols")
    return result


def stack_switch_symbols(executable):
    """Resolve the actual switch entry addresses in the serving image."""
    command = ["nm", "-an", str(executable)]
    raw = subprocess.check_output(command, text=True)
    switches = []
    for line in raw.splitlines():
        fields = line.split()
        if len(fields) == 3 and fields[1] in ("t", "T") and fields[2] in ("hs_switch", "hs_switch_abandon"):
            switches.append(fields[2])
    if switches.count("hs_switch") != 1 or switches.count("hs_switch_abandon") > 1:
        raise ValueError(f"{executable}: missing or ambiguous stack switch entries: {switches}")
    return {"switches": sorted(switches)}


def call_sites(executable, symbol):
    """Resolve each direct call target and its return address."""
    output = subprocess.check_output([
        "llvm-objdump", "-d", "--no-show-raw-insn", f"--disassemble-symbols={symbol}", str(executable),
    ], text=True)
    target = None
    for line in output.splitlines():
        instruction = re.match(r"\s*([0-9a-f]+):\s+(\S+)(?:\s+(.*))?", line)
        if not instruction:
            continue
        address, opcode, operand = instruction.groups()
        if target:
            yield target, f"{target}@0x{address}"
        target = None
        if opcode in ("call", "callq") and (direct := re.search(r"<([^>]+)>", operand or "")):
            target = direct[1]


def operation_symbols(executable):
    """Count the Store calls in every emitted transfer body, including checked clones."""
    debug = debug_file(executable)
    functions = dwarf_functions(debug)
    present = executable_symbols(executable)
    transfer_symbols = sorted({symbol for name, symbols in functions.items()
                               if name.endswith("/transfer") for symbol in symbols & present})
    entries = {metric: {symbol for name in names for symbol in functions.get(name, ()) if symbol in present}
               for metric, names in OPERATIONS.items()}
    sites = [site for symbol in transfer_symbols for site in call_sites(executable, symbol)]
    # A release body may call the typed fetch wrapper for one read and inline it for
    # another. Count one call instruction in either case and exclude nested wrapper calls.
    selected = {metric: sorted({site for target, site in sites if target in entries[metric]})
                for metric in ("fetches", "puts")}
    selected["admissions"] = sorted(entries["admissions"])
    missing = [metric for metric, symbols in selected.items() if not symbols]
    if missing:
        raise ValueError(f"could not resolve count symbols for {', '.join(missing)}")
    if any(not PROBE_SITE.fullmatch(site) for sites in selected.values() for site in sites):
        raise ValueError("invalid resolved ELF symbol list")
    return {"counts": selected, "debug": str(debug),
            "executable_sha256": sha256(executable), "debug_sha256": sha256(debug)}


def write_symbols(executable, output):
    resolved = operation_symbols(Path(executable))
    Path(output).write_text(json.dumps(resolved["counts"], indent=2) + "\n")
    return resolved
