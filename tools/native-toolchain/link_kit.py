#!/usr/bin/env python3
"""Check the desktop ABI catalog or generate the Apple link stubs.

The kit holds TBD v4 stubs generated from Hirsel's own symbol lists. Zig's
pinned libSystem.tbd checks the macOS libSystem names. The iOS SDK link checks
the iOS names using a linker response file. No Apple file is copied.
"""
from pathlib import Path
import argparse
import hashlib
import json
import re

from apple_records import AppleRecords


def darwin_libraries(registry):
    return {name: row["install_name"] for name, row in (registry["darwin"] | registry["darwin_runtime_only"]).items()}


DARWIN_BANNED = {"_fsync": "fcntl(F_FULLFSYNC)", "_fdatasync": "fcntl(F_FULLFSYNC)"}
LOADER_NAMES = {"dlopen", "dlsym", "dlvsym", "dlmopen", "__libc_dlopen_mode", "__libc_dlsym"}
# The compiler worker uses dlsym to resolve pinned guest exports. The hosted
# TLS provider uses AWS-LC, which links these libc and pthread entry points.
# Keep both sets of imports outside the foreign archive base list.
DARWIN_RUNTIME_EXPORTS = (
    "___cxa_atexit",
    "___memcpy_chk",
    "___memset_chk",
    "_bsearch",
    "_dlsym",
    "_pthread_rwlock_destroy",
    "_pthread_rwlock_init",
    "_pthread_rwlock_rdlock",
    "_pthread_rwlock_unlock",
    "_pthread_rwlock_wrlock",
    "_sscanf",
    "_strpbrk",
    "_strtol",
    "_strtoul",
    "_time",
)

# Both iOS archive variants use these AWS-LC imports. The foreign allowlist
# remains the audited subset of the macOS foreign list.
IOS_RUNTIME_EXPORTS = (
    "___cxa_atexit",
    "___memcpy_chk",
    "___memset_chk",
    "___stdinp",
    "_bsearch",
    "_clearerr",
    "_feof",
    "_ferror",
    "_fgets",
    "_fileno",
    "_fputc",
    "_fread",
    "_fseek",
    "_ftell",
    "_pthread_getspecific",
    "_pthread_key_create",
    "_pthread_key_delete",
    "_pthread_rwlock_destroy",
    "_pthread_rwlock_init",
    "_pthread_rwlock_rdlock",
    "_pthread_rwlock_tryrdlock",
    "_pthread_rwlock_unlock",
    "_pthread_rwlock_wrlock",
    "_pthread_setspecific",
    "_recvfrom",
    "_sscanf",
    "_strpbrk",
    "_strtol",
    "_strtoul",
    "_time",
)

def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        for chunk in iter(lambda: file.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def tbd_exports(text, platform):
    """Every symbol a TBD v4 file exports for the arm64 or arm64e platform."""
    # The kit emits one target and one JSON array per export group. The Zig
    # input below is LLVM's multi-document YAML, with multiline flow lists.
    marker = f"\nexports:\n  - targets: [ arm64-{platform} ]\n    symbols: "
    if marker in text:
        groups = text.split(marker, 1)[1].splitlines()
        return set(json.loads(groups[0])).union(*(json.loads(line.split(": ", 1)[1])
               for line in groups[1:] if line.startswith("    ")))
    found = set()
    item = re.compile(r"-\s*targets:\s*\[([^\]]*)\]((?:\s*[a-z-]+:\s*\[[^\]]*\])*)")
    for targets, lists in item.findall(text.partition("\nexports:")[2]):
        if not {t.strip() for t in targets.split(",")} & {f"arm64-{platform}", f"arm64e-{platform}"}:
            continue
        for kind, names in re.findall(r"([a-z-]+):\s*\[([^\]]*)\]", lists):
            if kind in ("symbols", "weak-symbols", "thread-local-symbols"):
                found.update(name.strip().strip("'\"") for name in names.split(",") if name.strip())
            elif kind == "objc-classes":
                for name in names.split(","):
                    name = name.strip().strip("'\"")
                    if name:
                        found.update((f"_OBJC_CLASS_$_{name}", f"_OBJC_METACLASS_$_{name}"))
    return found


def symbol_names(path):
    return [line for line in map(str.strip, Path(path).read_text().splitlines())
            if line and not line.startswith("#")]


def system_list(path, library, identity, floor=None):
    row = json.loads(path.read_text())
    if row["install_name" if floor else "soname"] != identity or floor and row["floor"] != floor:
        raise SystemExit(f"{path}: wrong install name or floor for {library}")
    return row


def unique_fields(pairs):
    row = dict(pairs)
    if len(row) != len(pairs):
        raise SystemExit("duplicate JSON field in system catalog or symbol map")
    return row


def system_maps(root, registry, abi, toolchain):
    maps = {}
    for platform, directory, base in (("linux", "linux", "glibc"),
                                      ("windows", "targets/x86_64-pc-windows-msvc/system", "kernel32"),
                                      ("darwin", "targets/aarch64-apple-darwin/system", "libSystem")):
        paths = sorted(p for p in (root / platform).glob("*.symbols") if p.name != "Security.symbols")
        if {p.stem for p in paths} != set(registry[platform]) | {base}:
            raise SystemExit(f"{platform}: symbol maps disagree with system-libraries.json")
        if toolchain:
            staged = toolchain / directory
            sources = [*paths, root / "system-abi.json", root / "system-libraries.json"]
            digests = {p.name: sha256(p) for p in sources}
            index = "".join(f"{digest}  {name}\n" for name, digest in digests.items())
            if (staged / "lists.sha256").read_text() != index or (staged / "Security.symbols").exists():
                raise SystemExit(f"{directory}: wrong system list index or runtime-only list")
            for name, digest in digests.items():
                if sha256(staged / name) != digest:
                    raise SystemExit(f"{directory}: staged {name} differs from source")
        for path in paths:
            row = maps[platform, path.stem] = json.loads(path.read_bytes(), object_pairs_hook=unique_fields)
            if platform == "darwin":
                if row["install_name"] != darwin_libraries(registry)[path.stem] or row["floor"] != abi["floors"]["darwin"]:
                    raise SystemExit(f"{path}: wrong Darwin identity")
            elif platform == "windows":
                if row["floor"] != abi["floors"]["windows"] and path.stem != "vulkan":
                    raise SystemExit(f"{path}: wrong Windows floor")
            elif row["floor"] != abi["floors"]["linux"][path.stem]:
                raise SystemExit(f"{path}: wrong Linux floor")
            elif path.stem != base and list(row["symbols"]) != sorted(row["symbols"]):
                raise SystemExit(f"{path}: unsorted symbols")
    return maps


def check_abi_entry(plan, targets, maps, name, entry):
    entries, platform = plan["entries"], plan["platform"]
    kind = entry["kind"]
    prototype = entries[entry["entry"]] if entry.get("entry") else entry
    if kind in ("Direct", "Vulkan", "ObjC") and name != "objc_msgSend" and not prototype.get("signature"):
        raise SystemExit(f"{name}: missing native signature")
    if kind == "Vulkan":
        resolver = {"instance": "vkGetInstanceProcAddr", "device": "vkGetDeviceProcAddr"}[entry["scope"]]
        if entry["resolver"] != resolver or entries[resolver]["kind"] not in ("Direct", "Loaded"):
            raise SystemExit(f"{name}: wrong Vulkan resolver")
    elif kind == "ObjC":
        selector = entry.get("selector", name)
        dispatch = plan.get("dispatch")
        if (not entry["receivers"] or selector.count(":") + 1 != entry["signature"].count(",")
                or dispatch and entries[dispatch["messenger"]]["prototypeFrom"] != kind):
            raise SystemExit(f"{name}: invalid Objective-C prototype")
    elif kind in ("Direct", "FixedData", "Loaded"):
        lib, symbol = entry["library"], entry["symbol"]
        row = maps[platform, lib]
        wanted = "object" if kind == "FixedData" else "function"
        if kind == "FixedData" and entry["access"] not in ("address", "load"):
            raise SystemExit(f"{name}: unknown data projection")
        for target in targets:
            if lib == "glibc":
                export = row["targets"][target]["libc.so.6"].get(symbol[target])
            elif lib == "kernel32":
                export = row["targets"][target]["KERNEL32.dll"].get(symbol)
            else:
                export = row["symbols"].get(symbol)
            if not export or not (export["kind"] == wanted or platform == "darwin" and export["kind"] is None):
                raise SystemExit(f"{target}: missing {lib} {wanted} {symbol}")
            if lib == "wayland-client" and kind == "FixedData" and export["size"] != plan["layouts"]["wl_interface"][0]:
                raise SystemExit(f"{name}: wrong interface size")
    elif kind not in ("InterfaceMethod", "CallbackOrOwner"):
        raise SystemExit(f"{name}: unknown system entry kind {kind}")


def check_system_abi(toolchain=None):
    """Resolve the closed catalog against its source lists and optional staged copies."""
    root = Path(__file__).resolve().parent

    def read(path):
        return json.loads(path.read_bytes(), object_pairs_hook=unique_fields)

    abi = read(root / "system-abi.json")
    registry = read(root / "system-libraries.json")
    expected_providers = {
        "gfx/vulkan@0", "gfx/win32@1", "gfx/metal@1", "miniaudio/coreaudio@1",
        "miniaudio/pipewire@1", "miniaudio/wasapi@1", "ui/darwin@1",
    }
    providers = abi.get("providers")
    if abi["version"] != 1 or not isinstance(providers, dict) or set(providers) != expected_providers:
        raise SystemExit("incomplete system ABI catalog")
    maps = system_maps(root, registry, abi, toolchain)
    for provider, plan in providers.items():
        platform, entries = plan["platform"], plan["entries"]
        targets = {t for t, spec in abi["targets"].items() if spec["platform"] == platform}
        base = {"linux": "glibc", "windows": "kernel32", "darwin": "libSystem"}[platform]
        used = {e["library"] for e in entries.values() if "library" in e} - {base}
        if not targets or sorted(used) != plan["system"] or not used <= registry[platform].keys():
            raise SystemExit(f"{provider}: wrong system library set")
        for key, binding in (plan["bindings"] | entries).items():
            if ("entry" in binding and binding["entry"]
                    and entries.get(binding["entry"], {}).get("kind") != "Direct"):
                raise SystemExit(f"{provider}: unresolved direct entry for {key}")
        ids = [e["id"] for e in entries.values() if "id" in e]
        if provider == "gfx/metal@1":
            keys = {(e["target"], e.get("selector", name), e["returns"])
                    for name, e in entries.items() if "id" in e}
            if len(keys) != len(ids) or len(keys) != 233:
                raise SystemExit(f"{provider}: incomplete or duplicate Objective-C call shape")
        cases = plan.get("packet", {}).get("cases", {})
        expected = {i for spans in cases.values() for lo, hi in spans for i in range(lo, hi + 1)}
        if (len(ids) != len(set(ids)) or set(ids) != expected
                or not cases.keys() <= plan["bindings"].keys()):
            raise SystemExit(f"{provider}: duplicate or missing packet case")
        for name, entry in entries.items():
            check_abi_entry(plan, targets, maps, name, entry)
    for lib, names in {
        "wayland-client": ["wl_proxy_add_dispatcher"],
        "xkbcommon": ["xkb_keymap_new_from_buffer@@V_0.5.0"],
        "pipewire-0.3": ["pw_stream_new", "pw_stream_add_listener", "pw_stream_disconnect", "pw_properties_new_dict"],
    }.items():
        lines = (root / "linux" / f"{lib}.symbols").read_text().splitlines()
        imports = {e["symbol"] for plan in abi["providers"].values() for e in plan["entries"].values()
                   if e.get("library") == lib and e["kind"] == "Direct"}
        for name in names:
            if name not in imports or f'    "{name}": {{"kind":"function"}},' not in lines:
                raise SystemExit(f"{lib}: missing or malformed function {name}")


def refused_darwin_symbol(name):
    # FFI-3 reserves loading, runtime hooks, and macOS durability operations.
    c_name = name.removeprefix('_')
    return (name.startswith('$ld$') or name in DARWIN_BANNED or c_name in LOADER_NAMES
            or c_name.startswith('objc_setHook_') or c_name in {
                'method_exchangeImplementations', 'method_setImplementation', 'class_replaceMethod', 'objc_addLoadImageFunc'})


def darwin_library(library, names, zig_tbd, platform, install_name, weak=(), tls=()):
    """Generate a stub from a sorted allowlist of unique Mach-O names."""
    problems = [f"{name}: never importable on Darwin; use {use}" for name, use in DARWIN_BANNED.items() if name in names]
    if names != sorted(set(names)):
        problems.append(f"{library}.symbols is not sorted and unique")
    all_names = names + list(weak) + list(tls)
    if any(list(group) != sorted(set(group)) for group in (weak, tls)) or len(set(all_names)) != len(all_names):
        problems.append(f"{library}.symbols has unordered or duplicated exports")
    if library == "libSystem" and zig_tbd is not None:
        exported = tbd_exports(zig_tbd, platform)
        problems += [f"{name}: not exported by libSystem for arm64 macOS (Zig's libSystem.tbd)"
                     for name in names if name not in exported]
    if problems:
        raise SystemExit("\n".join(problems))
    # JSON flow arrays are YAML too. Preserve punctuation (including commas,
    # quotes and brackets in real export names) without tokenising a C name.
    text = (f"--- !tapi-tbd\ntbd-version: 4\ntargets: [ arm64-{platform} ]\n"
            f"install-name: '{install_name}'\ncurrent-version: 1\nexports:\n"
            f"  - targets: [ arm64-{platform} ]\n")
    for group, key in ((names, "symbols"), (weak, "weak-symbols"), (tls, "thread-local-symbols")):
        if group or key == "symbols":
            text += f"    {key}: {json.dumps(group)}\n"
    text += "...\n"
    if tbd_exports(text, platform) != set(all_names):
        raise SystemExit(f"{library}: TBD exports differ from its symbol list")
    return text


def check_darwin_owner(owners, library, symbol, entry):
    previous, other = owners.setdefault(symbol, (library, entry))
    # Independently emitted weak definitions may link through either owner.
    if previous != library and (entry != other or entry.get('binding') != 'weak'):
        raise ValueError(f'{symbol}: conflicting Darwin owners {previous} and {library}')


def darwin_kit(output, allowlists, zig_tbd, apple, registry):
    """Write one Apple target's stubs under `output` and return its manifest row."""
    ios = apple["family"] == "ios"
    lists = "ios" if ios else "darwin"
    if ios:
        zig_tbd = None  # Zig has no iOS exports to check against.
    darwin = darwin_libraries(registry)
    libraries = registry["apple_runtime"] if ios else darwin
    if set(allowlists) != set(libraries):
        raise SystemExit(f"{lists} symbol lists must name exactly {sorted(libraries)}")
    target = output / apple["triple"]
    target.mkdir()
    platform = apple["platform_version_name"]
    files, owners = {}, {}
    for library in libraries:
        install_name = darwin[library]
        path = allowlists[library]
        weak, tls = [], []
        if ios or library == "Security":
            names = symbol_names(path)
            if ios and library == "libSystem":
                names = sorted([*names, *IOS_RUNTIME_EXPORTS])
        else:
            row = system_list(path, library, install_name, apple["floor"])
            names = []
            symbols = row["symbols"]
            if library == "libSystem":
                host = row["host_imports"]
                if symbols.keys() & host.keys():
                    raise SystemExit(f"{path}: duplicated host import")
                symbols = symbols | host
            for name, entry in sorted(symbols.items()):
                if (not name or any(ord(char) < 32 for char in name) or refused_darwin_symbol(name)
                        or entry["kind"] not in ("function", "object", None)):
                    raise SystemExit(f"{path}: invalid Darwin import {name}")
                check_darwin_owner(owners, library, name, entry)
                {"strong": names, "weak": weak, "thread_local": tls}[entry.get("binding", "strong")].append(name)
            if library == "libSystem":
                names = sorted([*names, *DARWIN_RUNTIME_EXPORTS])
        stub = target / f"{library}.tbd"
        if ios:
            # iOS frameworks have a flat bundle layout.
            install_name = install_name.replace("/Versions/A/", "/")
            checked = "Apple SDK link in the simulator gate"
        elif library == "libSystem":
            checked = "exported for arm64 macOS by Zig's libSystem.tbd; no fsync or fdatasync"
        else:
            checked = "no Zig stub; checked on the Mac day"
        stub.write_text(darwin_library(library, names, zig_tbd, platform, install_name, weak, tls))
        files[stub.name] = {
            "sha256": sha256(stub), "symbols": len(names) + len(weak) + len(tls),
            "source": f"tools/native-toolchain/{lists}/{library}.symbols",
            "checked": checked,
        }
    return {
        "floor": apple["floor"],
        "platform_version_name": platform,
        "libraries": [f"{library}.tbd" for library in registry["apple_runtime"]],
        "system": {} if ios else {
            library: f"{library}.tbd" for library in libraries if library in registry["darwin"]
        },
        "files": files,
    }


def write_manifest(output, manifest):
    text = json.dumps(manifest, indent=2, sort_keys=True) + "\n"
    (output / "manifest.json").write_text(text)
    (output / "digest").write_text(hashlib.sha256(text.encode()).hexdigest() + "\n")


def ios_kit(output):
    """Write both iOS rows and a linker response file requiring each stub export."""
    native = Path(__file__).resolve().parent
    registry = json.loads((native / "system-libraries.json").read_text())
    allowlists = {library: native / f"ios/{library}.symbols" for library in registry["apple_runtime"]}
    records = AppleRecords((native / "apple-targets.json").read_text()).rows
    output.mkdir(parents=True)
    targets = {}
    for apple in records.values():
        if apple["family"] != "ios":
            continue
        triple = apple["triple"]
        row = targets[triple] = darwin_kit(output, allowlists, None, apple, registry)
        names = set()
        for library in row["libraries"]:
            names |= tbd_exports((output / triple / library).read_text(), row["platform_version_name"])
        (output / f"{triple}.references").write_text("".join(f"-u {name}\n" for name in sorted(names)))
    write_manifest(output, {"targets": targets})


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-system-abi", action="store_true", help="check sources and optionally a staged toolchain directory")
    parser.add_argument("output", type=Path, nargs="?")
    args = parser.parse_args()
    if args.check_system_abi:
        check_system_abi(args.output)
    elif args.output:
        ios_kit(args.output)
    else:
        parser.error("provide the iOS output directory or --check-system-abi")
