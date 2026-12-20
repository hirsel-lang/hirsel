"""Check the iOS rows as part of the native toolchain proof."""

import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

from link_kit import IOS_RUNTIME_EXPORTS, symbol_names, tbd_exports

COMPONENT = "libhirsel_data_decode_component.a"
COMPONENT_MEMBER = "hirsel_data_decode_component.o"
SEAL = b"HDWseal1"
EMBED_EXPORTS = {"___hirsel_default_embed", "_hirsel_embed_archive_start", *(
    f"_hirsel_embed_v4_{operation}"
    for operation in ("manifest", "start", "dial", "hangup", "send", "recv", "wait", "stop"))}


def undefined(nm, obj):
    command = [nm, "-u", "--no-demangle", "--format=posix", obj]
    return {line.split()[0] for line in subprocess.check_output(command, text=True).splitlines()
            if line and not line.endswith(":")}


def same_symbols(label, actual, expected):
    if actual != expected:
        raise SystemExit(f"{label}: missing {sorted(expected - actual)}, extra {sorted(actual - expected)}")


def defined(nm, archive):
    command = [nm, "-gj", "--defined-only", "--no-demangle", archive]
    return set(subprocess.check_output(command, text=True).split())


def prove_runtime(llvm, runtime, target, lists):
    nm = llvm / "bin/llvm-nm"
    ar = llvm / "bin/llvm-ar"
    members = subprocess.check_output([ar, "t", runtime], text=True).split()
    if members != ["runtime.o", "entry.c.pic.o"]:
        raise SystemExit(f"{runtime}: expected the Hirsel runtime.o and the decode entry, found {members}")
    exports = defined(nm, runtime)
    same_symbols(f"{runtime} embed entry points", EMBED_EXPORTS - exports, set())
    gate = {name for name in exports if name.startswith("_hirsel_embed_gate_")}
    same_symbols(f"{runtime} shipping gate controls", gate, set())

    # The seal binds the decode table, then the component object and archive digests.
    component = runtime.with_name(COMPONENT)
    data = runtime.read_bytes()
    at = data.find(SEAL)
    if data.count(SEAL) != 1 or data[at + 40:at + 104] != (
            hashlib.sha256(subprocess.check_output([ar, "p", component, COMPONENT_MEMBER])).digest()
            + hashlib.sha256(component.read_bytes()).digest()):
        raise SystemExit(f"{runtime}: the decode seal does not bind {component}")
    provided = exports | defined(nm, component)
    imports = (undefined(nm, runtime) | undefined(nm, component)) - provided
    same_symbols(f"{runtime} imports outside libSystem", imports - lists["libSystem"], set())
    if "_hirsel_data_decode_component" not in provided or any(name.startswith("_hirsel") for name in imports):
        raise SystemExit(f"{runtime}: the archive pair leaves Hirsel symbols unresolved: {sorted(imports)}")

    tool = llvm / "bin/llvm-readobj"
    headers = subprocess.check_output([tool, "--file-headers", "--macho-version-min", runtime], text=True)
    objects = headers.split("\nFile: ")[1:]
    if not objects:
        raise SystemExit(f"{runtime}: no Mach-O objects")
    platform = target["platform_version_name"].replace("-", "")
    floor = tuple(map(int, target["floor"].split("."))) + (0,)
    for header in objects:
        member = header.splitlines()[0]
        versions = re.findall(r"Cmd: LC_BUILD_VERSION\s+Size: \d+\s+Platform: (\w+)\s+Version: ([\d.]+)", header)
        if ("Format: Mach-O arm64\n" not in header or "FileType: Relocatable" not in header
                or len(versions) != 1 or versions[0][0] != platform):
            raise SystemExit(f"{member}: expected one relocatable arm64 {platform} build version")
        version = tuple(map(int, versions[0][1].split(".")))
        if version > floor:
            raise SystemExit(f"{member}: minimum {versions[0][1]} exceeds {target['floor']}")
    print(f"{target['triple']}: checked {len(objects)} runtime members, {len(EMBED_EXPORTS)} embed entry points, "
          f"the bound decode entry and {len(imports)} libSystem imports", flush=True)


def main():
    llvm, kit, work, generator, records, runtimes, system, cf, security = map(Path, sys.argv[1:])
    targets = json.loads(records.read_text())
    manifest = json.loads((kit / "manifest.json").read_text())["targets"]
    source_lists = {library: set(symbol_names(path)) for library, path in
                    (("libSystem", system), ("CoreFoundation", cf), ("Security", security))}
    source_lists["libSystem"].update(IOS_RUNTIME_EXPORTS)

    nm = llvm / "bin/llvm-nm"
    for target in targets:
        triple = target["triple"]
        row = manifest[triple]
        for field in ("floor", "llvm_triple", "platform_version_name"):
            if row[field] != target[field]:
                raise SystemExit(f"{triple}: manifest {field} differs from its Apple target record")
        same_symbols(f"{triple} stub names", set(row["libraries"]),
                     {name + ".tbd" for name in source_lists})
        platform = row["platform_version_name"]
        stubs = [kit / triple / name for name in row["libraries"]]
        # The Swift static-library audit reads these same target stubs.
        lists = {stub.stem: tbd_exports(stub.read_text(), platform) for stub in stubs}
        for library, exports in lists.items():
            same_symbols(f"{triple} {library}.tbd exports", exports, source_lists[library])
        names = set.union(*lists.values())
        prove_runtime(llvm, runtimes / triple / "libhirsel_core_rt.a", target, lists)
        fixture = work / f"{triple}.o"
        subprocess.run(["python3", generator, "symbol-fixture", "--llvm", llvm, "--kit", kit,
                        "--target", triple, "--output", fixture], check=True)
        same_symbols(f"{triple} fixture imports", undefined(nm, fixture), names)
        dylib = fixture.with_suffix(".dylib")
        floor = row["floor"]
        subprocess.run([kit / "ld.lld", "-flavor", "darwin", "-dylib", "-arch", "arm64", "-platform_version",
                        platform, floor, floor, "-dead_strip", fixture, *stubs, "-o", dylib], check=True)
        same_symbols(f"{triple} linked fixture imports", undefined(nm, dylib), names)
        print(f"{triple}: all {len(names)} fixture references linked against the kit at {floor}", flush=True)


if __name__ == "__main__":
    main()
