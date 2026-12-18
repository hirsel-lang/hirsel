#!/usr/bin/env python3
"""Generate Buck2 build files from Cargo manifests and Cargo.lock.

All generated.BUILD_INPUTS are gitignored:
- `third-party/Cargo.toml` and `third-party/Cargo.lock`: one standalone package
  that depends on every external crate a workspace member names, at the
  version and with the features Cargo resolved for the workspace;
- `third-party/BUCK`, by running the pinned Reindeer over that manifest
  (`third-party/reindeer.toml`, `third-party/fixups/`);
- the root `BUCK`: a library, binary, example, build script and test target
  for every Cargo target of every workspace member;
- the `.bzl` files of measured requests and native pins, and the workspace
  metadata a test reads.

All first-party targets live in the root package, so a crate's source tree in a
compile action keeps its repository layout and `include_str!("../../x")`
reaches files elsewhere in the repository. Compile inputs outside a target's
own directory are found by following literal `include*!` and `#[path]`
references, plus the files an `include_str!(concat!("<prefix>", $arg))` macro
names through the file's string literals.

Generation has two parts, each stamped with exactly what it read
(generated.py): third-party dependency generation reads the Cargo manifests,
Cargo.lock, the Rust toolchain pin, the Reindeer pin, config and fixups;
first-party inventory generation reads the manifests, Cargo's target layout,
the Rust sources it inspects (compile-time includes, `#[path]` modules,
doctests, the memory guard) and the measurements and pins it renders. Both read this generator's own code.
Either part writes an output only when its bytes change.

Without flags, sync.py regenerates both parts. `--if-stale` regenerates only
the parts whose outputs are missing or edited or whose inputs read differently
since they were generated. Generation runs on this host with the pinned Rust
toolchain and Reindeer that prepare.py installed, in every execution mode, so
only edits that change the source facts it uses rerun the inventory. prepare.py
generates a fresh checkout's inputs on RE instead, where the action cache
serves a tree another checkout already prepared. Both also update the committed Apple target records.
`--check` refuses stale Apple records and regenerates stale gitignored parts.
"""

from __future__ import annotations

import argparse
import ast
import collections
import functools
import json
import pathlib
import subprocess
import sys
import tempfile
import tomllib

from action_sizes_from_log import CPU_CLASSES
import apple_records
import bootstrap
import bootstrap_store
import compiler_source
import generated
from generated import write
import prepare
import rust_environment
import supply_chain
from cargo_units import CARGO_ONLY_BUILD_SCRIPTS, PlatformValue, Resolution, configured, executable_target_prefix, native_deps, reindeer_config, relocate
from distribution_gates import apple_metadata_gate, archive_slots, crate_archives, distribution_gates, native_toolchain_pins, runtime_product_bzl
from runner_gates import runner_gates
from python_gates import python_gates
from starlark_emit import (
    HEADER,
    Raw,
    call,
    emit_core_and_tool_script_gates,
    emit_native_driver_and_llvm_gates,
    execution_sizes_bzl,
    starlark,
    static_archive_rule as _static_archive_rule,
    std_schema_vector_expr,
    third_party_manifest,
)
from test_inputs import DOC_CHECK_HARNESS, DOC_REGISTRY, RUNTIME_DATA, TEST_DATA, TEST_FILES_ENV, gated_doc_inputs
from build_script_inputs import workspace_inputs
from core_gates import NATIVE_RUNTIME_FIXTURES, core_gates, native_host, runtime_fixtures
from test_sizes_from_usage import requests_bzl


ROOT = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/native-toolchain"))

HERE = ROOT / "tools/buck2"
THIRD_PARTY = ROOT / "third-party"
REINDEER = HERE / "bin/reindeer"

READS = generated.Reads(ROOT)

# What each build script reads besides its own file, as repository paths.
BUILD_SCRIPT_SOURCES = {"hirsel-config-schema": ["crates/hirsel-config-schema/build.rs", "crates/hirsel-config-schema/src/rules.rs"], "hirsel-bundled": ["crates/hirsel-bundled/build.rs", "crates/hirsel-bundled/src/installed.rs", "crates/hirsel-bundled/build/vendor.rs"], "hirsel-core-diag": ["crates/hirsel-core-diag/build.rs", "crates/hirsel-core-diag/build/catalogue_source.rs", "core/front/support/cases.rs"]}

IGNORED = ("target", ".git", "buck-out", ".buck2")


def metadata(manifest: pathlib.Path, env: dict, cargo_home: pathlib.Path, locked: bool = True) -> dict:
    command = [env["CARGO"], "metadata", "--format-version", "1", "--manifest-path", str(manifest)]
    if locked:
        command.append("--locked")
    result = rust_environment.run_offline(command, cwd=ROOT, env=env,
                                          label=f"Cargo metadata ({manifest})")
    # Keep the shared unit-graph cache key independent of the temporary home.
    return relocate(json.loads(result.stdout), {}, env["CARGO_HOME"], str(cargo_home))


THIRD_PARTY_OUTPUTS = ("BUCK", "Cargo.toml", "Cargo.lock", "lib.rs", "units.json")


def write_third_party(meta: dict, out: pathlib.Path, resolution: Resolution,
                      env: dict, cargo_home: pathlib.Path) -> generated.Reads:
    """Run Reindeer in a scratch package, then replace the outputs whose bytes
    changed; returns what it read."""
    reads = generated.Reads(ROOT)
    cargo_reads(reads, meta, layout=False)
    reads.bytes(ROOT / "deny.toml")
    deny_pin = bootstrap_store.host_pin(json.loads(reads.text(HERE / "pins.json")), "cargo-deny")
    if supply_chain.check(ROOT, deny_pin, ("bans", "licenses", "sources"), env, offline=True):
        raise SystemExit("Cargo dependency policy failed (deny.toml)")
    reads.bytes(HERE / "reindeer-lock.json")  # the Reindeer that bootstrap installed
    with tempfile.TemporaryDirectory(prefix="hirsel-third-party-") as scratch:
        work = pathlib.Path(scratch)
        for fixup in reads.glob(THIRD_PARTY / "fixups", "**/*"):
            if reads.is_file(fixup):
                copy = work / "fixups" / fixup.relative_to(THIRD_PARTY / "fixups")
                copy.parent.mkdir(parents=True, exist_ok=True)
                copy.write_bytes(reads.bytes(fixup))
        (work / "reindeer.toml").write_text(reindeer_config(reads.text(THIRD_PARTY / "reindeer.toml")))
        (work / "Cargo.toml").write_text(third_party_manifest(meta), encoding="utf-8")
        (work / "lib.rs").write_text("// The package Reindeer reads; it has no code (tools/buck2/sync.py).\n", encoding="utf-8")
        # Start from the workspace's own lock so every version stays exactly as
        # Cargo resolved it; Cargo then drops the workspace members and adds this
        # package, choosing nothing new.
        lock = reads.bytes(ROOT / "Cargo.lock")
        (work / "Cargo.lock").write_bytes(lock)
        metadata(work / "Cargo.toml", env, cargo_home, locked=False)
        workspace_lock = tomllib.loads(lock.decode())
        workspace = {(p["name"], p["version"]) for p in workspace_lock["package"]}
        for package in tomllib.loads((work / "Cargo.lock").read_text())["package"]:
            if package["name"] != "hirsel-third-party" and (package["name"], package["version"]) not in workspace:
                raise SystemExit(f"third-party resolution chose {package['name']} {package['version']}, which Cargo.lock does not have")
        result = rust_environment.run_offline(
            [str(REINDEER), "--cargo-path", env["CARGO"], "--config", str(work / "reindeer.toml"), "buckify"],
            cwd=work, env=env, label="Reindeer buckify", stdout=subprocess.DEVNULL,
        )
        sys.stderr.write(result.stderr)
        buck = resolution.third_party((work / "BUCK").read_text())
        write(work / "BUCK", crate_archives(buck, workspace_lock, cargo_home / "registry", call))
        write(work / "units.json", resolution.external_json())
        for name in THIRD_PARTY_OUTPUTS:
            write(out / name, (work / name).read_bytes())
    return reads


def optional(reads: generated.Reads, path: pathlib.Path) -> None:
    if reads.is_file(path):
        reads.bytes(path)


def cargo_reads(reads: generated.Reads, meta: dict, layout: bool) -> None:
    """Record what `cargo metadata` read: the root and member manifests, the
    lock, the toolchain pin, the repository's Cargo config and the members a
    workspace glob finds; with `layout`, also the files Cargo discovers each
    member's targets from (its lib, main and build script, and the binaries,
    tests, examples and benches beside them)."""
    workspace = tomllib.loads(reads.text(ROOT / "Cargo.toml")).get("workspace", {})
    reads.bytes(ROOT / "Cargo.lock")
    reads.bytes(THIRD_PARTY / "reindeer.toml")
    for path in ("rust-toolchain.toml", "rust-toolchain", ".cargo/config.toml", ".cargo/config"):
        optional(reads, ROOT / path)
    for pattern in workspace.get("members", []) + workspace.get("exclude", []):
        reads.glob(ROOT, f"{pattern}/Cargo.toml")
    for package in meta["packages"]:
        if package["source"] is not None:
            continue
        manifest = pathlib.Path(package["manifest_path"])
        reads.bytes(manifest)
        if layout:
            for path in ("src/lib.rs", "src/main.rs", "build.rs"):
                reads.is_file(manifest.parent / path)
            for directory in ("src/bin", "tests", "examples", "benches"):
                reads.glob(manifest.parent / directory, "*.rs")
                reads.glob(manifest.parent / directory, "*/main.rs")


def code_reads(reads: generated.Reads) -> None:
    """Record this generator's own code: every loaded module from tools/buck2."""
    for module in list(sys.modules.values()):
        path = getattr(module, "__file__", None)
        if path and pathlib.Path(path).resolve().parent == pathlib.Path(__file__).resolve().parent:
            reads.bytes(path)


def relative(path: pathlib.Path) -> str:
    return path.resolve().relative_to(ROOT).as_posix()


@functools.cache
def _direct(source: pathlib.Path, facts: generated.Source) -> tuple[frozenset[str], tuple[pathlib.Path, ...]]:
    """What one source file names at compile time: repository paths, and the
    files to scan next. Every target that reaches the file shares the scan."""
    found = set()
    follow = []
    for prefix in facts.prefixes:
        for literal in facts.literals:
            target = (source.parent / (prefix + literal)).resolve()
            if target.is_relative_to(ROOT) and READS.is_file(target):
                found.add(relative(target))
    for include in facts.includes:
        target = (source.parent / include).resolve()
        found.add(relative(target))
        if target.suffix == ".rs":
            follow.append(target)
    for module in facts.modules:
        # `#[path]` is relative to the directory of the file holding it, or of a
        # non-mod.rs file's own module directory; both resolve in one of these.
        for base in (source.parent, source.with_suffix("")):
            target = (base / module).resolve()
            if READS.is_file(target):
                # Its own `mod x;` items live beside it, so take its directory.
                found.add("dir:" + relative(target.parent))
                follow.append(target)
                follow.extend(READS.glob(target.parent, "**/*.rs"))
                break
    return frozenset(found), tuple(follow)


def references(source: pathlib.Path, seen: set[pathlib.Path]) -> set[str]:
    """Repository paths of the files `source` pulls in at compile time, transitively."""
    found: set[str] = set()
    pending = [source]
    while pending:
        source = pending.pop()
        if source in seen or not READS.is_file(source):
            continue
        seen.add(source)
        direct, follow = _direct(source, READS.source(source, errors="replace"))
        found |= direct
        pending.extend(follow)
    return found


def guarded(crate_root: pathlib.Path) -> bool:
    """Whether a binary's or test harness's root, or a module the root names by
    `#[path]`, installs the memory guard."""
    # The Exec helper installs no guard: its children inherit its limits (EXEC-3, EMB-3).
    if relative(crate_root) == 'crates/hirsel-exec-helper/src/main.rs':
        return True
    facts = READS.source(crate_root)
    if facts.guard:
        return True
    return any(READS.source(target).guard
               for target in ((crate_root.parent / module).resolve() for module in facts.modules)
               if READS.is_file(target))


def test_only(root_dir: pathlib.Path, crate_root: pathlib.Path) -> tuple[set[pathlib.Path], set[pathlib.Path]]:
    """What under `root_dir` only a test build compiles: each `#[cfg(test)]` file
    module, and its module directory."""
    files: set[pathlib.Path] = set()
    dirs: set[pathlib.Path] = set()
    for source in [crate_root, *READS.glob(root_dir, "**/*.rs")]:
        source = source.resolve()
        if source in files or any(source.is_relative_to(d) for d in dirs):
            continue
        own = source == crate_root or source.name == "mod.rs"
        for name, path in READS.source(source, errors="replace").test_modules:
            if path:
                candidates = [(source.parent / path).resolve()]
            else:
                base = source.parent if own else source.with_suffix("")
                candidates = [base / f"{name}.rs", base / name / "mod.rs"]
            for module in candidates:
                if READS.is_file(module) and module.resolve().is_relative_to(root_dir.resolve()):
                    module = module.resolve()
                    if module.name == "mod.rs":
                        dirs.add(module.parent)
                    else:
                        files.add(module)
                        dirs.add(module.with_suffix(""))
                    break
    return files, dirs


def sources(root_dir: pathlib.Path, crate_root: pathlib.Path, test: bool = True) -> Raw:
    """A target's own directory, and the files it reaches outside it. A library
    (`test=False`) leaves out its test-only modules and what they include."""
    own = relative(root_dir)
    files, test_dirs = (set(), set()) if test else test_only(root_dir, crate_root)
    seen = files | {p.resolve() for d in test_dirs for p in READS.glob(d, "**/*.rs")}
    found: set[str] = set()
    for path in READS.glob(root_dir, "**/*.rs"):
        found |= references(path, seen)
    found |= references(crate_root, seen)
    found.add(relative(crate_root))
    # A file a production module still reaches stays in.
    files = {p for p in files if relative(p) not in found}
    dirs = [own] + sorted({p.removeprefix("dir:") for p in found if p.startswith("dir:")})
    dirs = [d for d in dirs if not any(d.startswith(o + "/") for o in dirs if o != d)]
    extra = sorted(p for p in found if not p.startswith("dir:") and not any(p.startswith(d + "/") for d in dirs))
    exclude = sorted([relative(p) for p in files] + [relative(d) + "/**" for d in test_dirs if READS.glob(d, "**/*")])
    if exclude:
        expression = f"glob({starlark([d + '/**' for d in dirs], 4)}, exclude = {starlark(exclude, 4)})"
    else:
        expression = f"glob({starlark([d + '/**' for d in dirs], 4)})"
    if extra:
        expression += " + " + starlark(extra, 4)
    return Raw(expression)


def has_doctests(package_dir):
    """Whether any documentation comment in the crate's src/ opens a code block."""
    return any(READS.source(path).doctests for path in READS.glob(package_dir / "src", "**/*.rs"))


def target_dir(package_dir: pathlib.Path, src: pathlib.Path) -> pathlib.Path:
    """The directory a Cargo target's sources live in."""
    rel = src.relative_to(package_dir)
    top = rel.parts[0]
    if top in ("src", "examples", "benches") and len(rel.parts) > 1:
        if top == "src":
            return package_dir / "src"
        return src.parent if src.name == "main.rs" else package_dir / top
    if top == "tests":
        # tests/it/main.rs owns tests/it; tests/x.rs owns tests/ but not
        # another binary's directory.
        return src.parent if src.name == "main.rs" else package_dir / "tests"
    return package_dir


def test_data(binary: str, package: str, package_dir: pathlib.Path, src: pathlib.Path) -> Raw:
    """What a test binary reads at run time: its crate's RUNTIME_DATA, its own
    TEST_DATA, and the non-Rust files of its own directory. A single-file
    `tests/<name>.rs` has no directory of its own: `tests/` holds its siblings.
    The package manifest keeps the directory the test runs from in its inputs.
    Inputs in a nested Buck package are export_file labels, not root globs."""
    paths = RUNTIME_DATA.get(package, []) + TEST_DATA.get(binary, []) + [relative(package_dir / "Cargo.toml")]
    labels = [path for path in paths if path.startswith("//")]
    expression = f"glob({starlark([path for path in paths if path not in labels], 4)})"
    if labels:
        expression += f" + {starlark(labels, 4)}"
    if binary == DOC_CHECK_HARNESS:
        docs = gated_doc_inputs(READS.text(ROOT / DOC_REGISTRY))
        expression += f" + {starlark(docs, 4)}"
    if binary == "hirsel-core-driver-test-layering":
        expression += ' + ["//tools/buck2:workspace-metadata.json"]'
    own = target_dir(package_dir, src)
    if own != package_dir / "tests" and binary != "hirsel-pack-test-pack_export_abi":
        directory = relative(own)
        excluded = [directory + "/**/*.rs"]
        expression += f" + glob([{json.dumps(directory + '/**')}], exclude = {starlark(excluded, 4)})"
    return Raw(expression)


def static_archive_rule(name: str, attrs: dict, runtime_deps, fixture_deps, slots=None) -> str:
    if slots is None and name == "hirsel-core-rt":
        slots = archive_slots(READS)
    return _static_archive_rule(name, attrs, runtime_deps, fixture_deps, slots, native_host)


def first_party(meta: dict, resolution: Resolution) -> str:
    fixture_deps = resolution.runtime_fixture_deps
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    slots = archive_slots(READS)
    unguarded = []
    out = [
        HEADER,
        'load("//tools/buck2:apple_check.bzl", "apple_metadata_checks")\n',
        'load("//tools/buck2:platforms.bzl", "default_budget", "special_budget")\n',
        'load("//tools/buck2:rust_rules.bzl", "suite")\n',
        'load("//tools/buck2:direct_producer.bzl", "hirsel_direct_producer")\n',
        'load("//tools/buck2:guest_install.bzl", "hirsel_guest_check")\n',
        'load("//tools/buck2:defs.bzl", "cargo_platforms", "hirsel_binary", "hirsel_build_script", "hirsel_compiler_identity", "hirsel_core_llvm_native_test", "hirsel_core_driver_native_test", "hirsel_driver_archive_test", "hirsel_compiler_pair", "hirsel_core_image", "hirsel_ios_gate_inputs", "hirsel_library", "hirsel_pic_staticlib", "hirsel_core_runtime_archives", "hirsel_script_test", "hirsel_repro_install", "hirsel_toolchain_package", "hirsel_toolchain_packages", "hirsel_test", "hirsel_toolchain_base", "hirsel_toolchain_bundle", "hirsel_toolchain_helpers", "hirsel_toolchain_images", "hirsel_store_retain", "hirsel_data_decode_component", "hirsel_release_zstd_component", "hirsel_std_release", "hirsel_darwin_foreign_kit", "hirsel_dev_fixture_cache", "hirsel_place_test_install", "hirsel_read_source_worker")\n',
        'load("//tools/buck2:store_crash.bzl", "hirsel_store_crash")\n',
    ]
    out.append(call("hirsel_direct_producer", name="hirsel-direct-producer"))
    out.append(apple_metadata_gate(READS, starlark))
    out.append("\n" + call("cxx_library", name="native-fault", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/fault.c"], compiler_flags=["-std=c11", "-Oz"]))
    out.append("\n" + call("cxx_library", name="native-resolver", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/resolver.c"],
                            compiler_flags=["-Oz", "-fvisibility=hidden"]))
    resolver_archives = {}
    for platform in ("x86_64", "aarch64", "darwin", "ios", "ios-sim"):
        name = "native-resolver-" + platform
        out.append("\n" + call("configured_alias", name=name, actual=":native-resolver",
                                platform="//tools/buck2:runtime-" + platform))
        resolver_archives["RESOLVER_" + platform.upper().replace("-", "_")] = "//:" + name + "[static-pic]"
    out.append("\n" + call("hirsel_script_test", name="test-resolver-imports", script="tools/tests/resolver_imports.py",
                            data=[], files_env=resolver_archives))
    out.append("\n" + call("cxx_library", name="native-prof", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/prof.S"]))
    out.append("\n" + call("cxx_library", name="native-spawn", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/spawn.c", "crates/hirsel-core-layout/src/stack/child.S"],
                            compiler_flags=["-Oz", "-ffreestanding", "-fno-stack-protector"]))
    out.append("\n" + call("cxx_library", name="native-trust-roots", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/trust_roots.c"],
                            headers={"trust_roots.h": "crates/hirsel-core-layout/src/stack/trust_roots.h"},
                            header_namespace="", compiler_flags=["-std=c11", "-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_binary", name="trust-roots-law", deps=[":native-trust-roots"],
                            srcs=["tools/tests/trust_roots.c"], header_namespace="",
                            headers={"trust_roots.h": "crates/hirsel-core-layout/src/stack/trust_roots.h"}))
    out.append("\n" + call("hirsel_script_test", name="test-trust-roots", script=":trust-roots-law",
                            data=[], needs_llvm=False))
    out.append("\n" + call("cxx_library", name="native-trust-apple", preferred_linkage="static",
                            srcs=["crates/hirsel-core-layout/src/stack/trust_apple.c"],
                            headers={"trust_apple.h": "crates/hirsel-core-layout/src/stack/trust_apple.h"},
                            header_namespace="", compiler_flags=["-std=c11", "-Oz", "-fno-stack-protector", "-fvisibility=hidden"]))
    trust_apple_archives = {}
    for platform in ("darwin", "ios", "ios-sim"):
        name = "native-trust-apple-" + platform
        out.append("\n" + call("configured_alias", name=name, actual=":native-trust-apple",
                                platform="//tools/buck2:runtime-" + platform))
        trust_apple_archives["TRUST_APPLE_" + platform.upper().replace("-", "_")] = "//:" + name + "[static-pic]"
    out.append("\n" + call("hirsel_script_test", name="test-trust-apple-imports", script="tools/tests/trust_apple_imports.py",
                            data=["tools/native-toolchain/ios/Security.symbols",
                                  "tools/native-toolchain/ios/CoreFoundation.symbols",
                                  "tools/native-toolchain/darwin/Security.symbols"],
                            files_env=trust_apple_archives))
    out.append("\n" + call("cxx_binary", name="trust-apple-law",
                            srcs=["crates/hirsel-core-layout/src/stack/trust_apple.c", "tools/tests/trust_apple.c"],
                            headers={"trust_apple.h": "crates/hirsel-core-layout/src/stack/trust_apple.h"},
                            header_namespace="", compiler_flags=["-std=c11", "-DHIRSEL_TRUST_APPLE_HOST_TEST", "-Wall", "-Wextra", "-Werror"]))
    out.append("\n" + call("hirsel_script_test", name="test-trust-apple", script=":trust-apple-law",
                            data=[], needs_llvm=False))
    stack = "crates/hirsel-core-layout/src/stack/"
    out.append("\n" + call("cxx_library", name="native-net-linux", preferred_linkage="static",
                            target_compatible_with=["prelude//os:linux", "prelude//cpu:x86_64"],
                            srcs=[stack + "net_linux.c"], headers={"net_linux.h": stack + "net_linux.h"},
                            header_namespace="", compiler_flags=["-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_binary", name="net-linux-law", deps=[":native-net-linux"],
                            srcs=["tools/tests/net_linux.c"], header_namespace="",
                            headers={"net_linux.h": stack + "net_linux.h"}))
    out.append("\n" + call("hirsel_script_test", name="test-net-linux", script=":net-linux-law",
                            data=[], needs_llvm=False))
    out.append("\n" + call("cxx_library", name="native-sched-linux", preferred_linkage="static",
                            target_compatible_with=["prelude//os:linux", "prelude//cpu:x86_64"],
                            srcs=[stack + "sched_linux.c"], headers={"sched_linux.h": stack + "sched_linux.h"},
                            header_namespace="", compiler_flags=["-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_binary", name="sched-linux-law", deps=[":native-sched-linux", ":native-net-linux"],
                            srcs=["tools/tests/sched_linux.c"], header_namespace="",
                            headers={"sched_linux.h": stack + "sched_linux.h", "net_linux.h": stack + "net_linux.h"},
                            linker_flags=["-pthread"]))
    out.append("\n" + call("hirsel_script_test", name="test-sched-linux", script=":sched-linux-law",
                            data=[], needs_llvm=False))
    out.append("\n" + call("cxx_library", name="native-resolver-stream", preferred_linkage="static",
                            target_compatible_with=["prelude//os:linux"],
                            srcs=[stack + "resolver_stream.c", stack + "resolver_right.S"],
                            headers={name: stack + name for name in ("receive_right.inc", "resolver_stream.h")},
                            header_namespace="", compiler_flags=["-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_binary", name="resolver-stream-law", deps=[":native-resolver-stream"],
                            srcs=["tools/tests/resolver_stream.c"], header_namespace="",
                            headers={"resolver_stream.h": stack + "resolver_stream.h"}))
    out.append("\n" + call("hirsel_script_test", name="test-resolver-stream", script=":resolver-stream-law",
                            data=[], needs_llvm=False))
    out.append("\n" + call("cxx_library", name="native-resolver-slot", preferred_linkage="static",
                            target_compatible_with=["prelude//os:linux"], srcs=[stack + "resolver_slot.c"],
                            headers={"resolver_stream.h": stack + "resolver_stream.h"}, header_namespace="",
                            compiler_flags=["-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_library", name="native-resolver-worker", preferred_linkage="static",
                            srcs=[stack + "resolver_worker.c"], compiler_flags=["-Oz", "-fvisibility=hidden"]))
    out.append("\n" + call("cxx_library", name="native-resolver-spawn", preferred_linkage="static",
                            target_compatible_with=["prelude//os:macos", "prelude//cpu:arm64"],
                            srcs=[stack + "resolver_spawn.c"], compiler_flags=["-Oz", "-fvisibility=hidden"]))
    for law, deps, flags in (
        ("resolver-slot", [":native-resolver-slot"], []),
        ("resolver-worker", [":native-resolver-worker", ":native-resolver"], ["-pthread", "-Wl,--wrap=pthread_create"]),
        ("spawn-resolver", [":native-spawn"], []),
    ):
        out.append("\n" + call("cxx_binary", name=law + "-law", deps=deps,
                                target_compatible_with=["prelude//os:linux"],
                                srcs=["tools/tests/" + law.replace("-", "_") + ".c"], linker_flags=flags))
        out.append("\n" + call("hirsel_script_test", name="test-" + law, script=":" + law + "-law",
                                data=[], needs_llvm=False))
    out.append("\n" + call("cxx_library", name="native-stack", preferred_linkage="static",
                            srcs=Raw('select({"prelude//cpu:arm64": ["crates/hirsel-core-layout/src/stack/aarch64.S"], '
                                     '"prelude//cpu:x86_64": ["crates/hirsel-core-layout/src/stack/x86_64.S"]})')))
    out.append("\n" + call("cxx_library", name="hirsel-abort-renderer",
                            srcs=["tools/native-toolchain/wasm32/rt/abort.c"],
                            compiler_flags=["-std=c11", "-ffreestanding", "-Oz", "-ffunction-sections",
                                            "-fdata-sections"], preferred_linkage="static"))
    out.append("\n" + call("export_file", name="reviewed-http1-bundle", src="core/tests/decoder-corpus/http1.json", visibility=["PUBLIC"]))
    out.append("\n" + call("hirsel_core_image", name="hirsel-core-image", srcs=Raw('glob(["core/core/*.hirsel", "core/std/**/*.hirsel", "core/std/hirsel.hcfg"], exclude = ["core/std/tests/**"])')))
    out.append("\n" + call("hirsel_script_test", name="test-filter", script="tools/tests/test_filter.py",
                           data=["tools/test-filter", "tools/consumers", "//tools/buck2:event_logs.py",
                                 "//tools/buck2:stall_watch.py", "//tools/buck2:generated.py"]))
    out.append("\n" + call("hirsel_script_test", name="test-consumers", script="tools/tests/consumers.py",
                           args=["-v"],
                           data=Raw('["tools/consumers", "tools/capped", '
                                    '"//tools/buck2:sync.py", "//tools/buck2:starlark_emit.py", "//tools/buck2:host_test_timing.py", "//tools/buck2:runner_gates.py", "//tools/buck2:test_inputs.py", '
                                    '"//tools/buck2:core_gates.py", "//tools/buck2:distribution_gates.py", "//tools/buck2:python_gates.py", '
                                    '"//tools/buck2:generated.py", "//tools/buck2:action_sizes_from_log.py", '
                                    '"//tools/buck2:test_sizes_from_usage.py", "//tools/buck2:test_requirements.bzl"]')))

    python_gates(out, READS, ROOT)

    def label(package_id: str) -> str:
        package = packages[package_id]
        return f"//:{package['name']}" if package_id in members else f"//third-party:{package['name']}"

    for member in sorted(members, key=lambda i: packages[i]["name"]):
        package = packages[member]
        name = package["name"]
        target_prefix = executable_target_prefix(name)
        package_dir = pathlib.Path(package["manifest_path"]).parent
        manifest_dir = relative(package_dir)
        features = sorted(nodes[member]["features"])
        deps = {"normal": set(), "dev": set(), "build": set()}
        for dep in nodes[member]["deps"]:
            if dep["pkg"] == member:
                continue
            for kind in dep["dep_kinds"]:
                deps[kind["kind"] or "normal"].add(label(dep["pkg"]))
        common = {"manifest_dir": manifest_dir, "package_name": name, "version": package["version"], "edition": package["edition"]}

        def test_attrs(binary: str, src: pathlib.Path) -> dict:
            sdk_manifest = binary == "hirsel-cli-test-sdk_manifest"
            program_cl = binary.startswith("hirsel-core-program-tests-test-cranelift_source")
            program_llvm = binary in ("hirsel-core-program-tests-test-llvm_source", "hirsel-core-program-tests-test-native_differential")
            arm = binary.endswith("cranelift_source_aarch64") or binary == "hirsel-cranelift-test-core_aarch64"
            core_native = program_cl or binary in ("hirsel-cranelift-test-core_native", "hirsel-cranelift-test-core_aarch64")
            files_env = ({"HIRSEL_CORE_RT_ARCHIVE": "//:core-cranelift-runtime-fixtures[aarch64]",
                          "HIRSEL_TOOLCHAIN_ARM": "//tools/buck2/native-toolchain:arm",
                          "HIRSEL_TOOLCHAIN_QEMU": "//tools/buck2/native-toolchain:qemu"} if arm else
                         {"HIRSEL_CORE_RT_ARCHIVE": "//:core-native-runtime-fixture-pic"} if core_native
                          else {
                              "HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic", "HIRSEL_STORE_RETAIN": "//:store-retain",
                              "HIRSEL_CORE_RT_BASE_ARCHIVE": "//:core-driver-base-runtime-pic",
                              "HIRSEL_DEV_TEST_DRIVER": "//:hirsel-cli-bin-hirsel",
                              "HIRSEL_CORE_RT_RECORD_ARCHIVE": "//:core-driver-record-runtime-pic",
                              "HIRSEL_CORE_RT_OBSERVED_ARCHIVE": "//:core-driver-observed-runtime-pic",
                              "HIRSEL_CORE_RT_OBSERVED_RECORD_ARCHIVE": "//:hirsel-core-rt-observed-record-archives[x86_64]",
                              "HIRSEL_CORE_RT_PROF_ARCHIVE": "//:hirsel-core-rt-prof-archives[x86_64]",
                              "HIRSEL_CORE_RT_PROF_RECORD_ARCHIVE": "//:hirsel-core-rt-prof-record-archives[x86_64]",
                              "HIRSEL_CORE_RT_SCRIPTED_RECORD_ARCHIVE": "//:core-scripted-record-runtime-pic",
                          } if binary in ("hirsel-core-check-unittest", "hirsel-core-driver-unittest", "hirsel-driver-tests-test-native_laws", "hirsel-cli-unittest", "hirsel-cli-launcher-unittest")
                          else {"HIRSEL_CORE_RT_ARCHIVE": "//:core-driver-runtime-pic"} if sdk_manifest
                          else {"HIRSEL_CORE_RT_ARCHIVE": "//:core-native-runtime-fixture-pic"} if binary == "hirsel-llvm-unittest" or program_llvm else None)
            return dict(data=test_data(binary, name, package_dir, src),
                        files_env=(files_env or {}) | TEST_FILES_ENV.get(binary, {}) or None,
                        native_tools=True if core_native or program_llvm or sdk_manifest or name == "hirsel-driver-tests" or binary in ("hirsel-llvm-unittest", "hirsel-core-check-unittest", "hirsel-core-driver-unittest", "hirsel-cli-unittest", "hirsel-cli-launcher-unittest", "hirsel-cli-operator-unittest", "hirsel-cli-package-unittest", "hirsel-test-runner-unittest") else None)
        lib = next((t for t in package["targets"] if set(t["kind"]) & {"lib", "rlib", "staticlib"}), None)
        build = next((t for t in package["targets"] if t["kind"] == ["custom-build"]), None)
        build_script = None
        if build and name not in CARGO_ONLY_BUILD_SCRIPTS:
            build_script = f"{name}-build-script"
            src = pathlib.Path(build["src_path"])
            script_srcs = BUILD_SCRIPT_SOURCES.get(name)
            inputs, exclude, input_paths = workspace_inputs(READS, ROOT, name, member, nodes, packages, members)
            out.append("\n" + call(
                "hirsel_build_script",
                name=build_script,
                crate_root=relative(src),
                srcs=Raw(f"glob({starlark(script_srcs, 4)})") if script_srcs else [relative(src)],
                deps=sorted(deps["build"]),
                inputs=Raw(f"glob({starlark(inputs, 4)}, exclude = {starlark(exclude, 4)})"),
                input_paths=input_paths,
                features=features,
                **common,
            ))
        deps["normal"].update(native_deps(name, features))
        normal = sorted(deps["normal"])
        test_deps = sorted(deps["normal"] | deps["dev"])
        if lib:
            src = pathlib.Path(lib["src_path"])
            attrs = dict(
                crate=lib["name"],
                crate_root=relative(src),
                srcs=sources(target_dir(package_dir, src), src, test=False),
                features=features,
                build_script=build_script and ":" + build_script,
                **common,
            )
            out.append("\n" + call("hirsel_library", name=name, deps=normal, doctests=has_doctests(package_dir) or None,
                                    **attrs))
            if "staticlib" in lib["crate_types"]:
                out.append("\n" + static_archive_rule(name, attrs, resolution.runtime_deps, fixture_deps, slots))
            if lib.get("test", True):
                binary = "hirsel-intern-id-salt" if name == "hirsel-intern" else f"{name}-unittest"
                test_attrs_for_lib = attrs | {"srcs": sources(target_dir(package_dir, src), src)}
                if name == "hirsel-intern":
                    test_attrs_for_lib["features"] = sorted(set(features) | {"id-salt"})
                out.append("\n" + call("hirsel_test", name=binary, deps=test_deps,
                                        **test_attrs(binary, src), **test_attrs_for_lib))
        own = [f"//:{name}"] if lib else []
        if lib and lib.get("test", True) and not guarded(pathlib.Path(lib["src_path"])):
            unguarded.append(relative(pathlib.Path(lib["src_path"])))
        for target in package["targets"]:
            kind = target["kind"][0]
            if (kind not in ("bin", "test", "example", "bench")
                    or kind == "bench" and not set(target.get("required-features", ())) <= set(features)):
                continue
            src = pathlib.Path(target["src_path"])
            if not guarded(src):
                unguarded.append(relative(src))
            attrs = dict(
                crate=target["name"].replace("-", "_"),
                crate_root=relative(src),
                srcs=sources(target_dir(package_dir, src), src),
                features=features,
                **common,
            )
            if kind == "bin":
                out.append("\n" + call("hirsel_binary", name=f"{target_prefix}-bin-{target['name']}", bin_name=target["name"], deps=own + normal, **attrs))
                if target.get("test", True):
                    out.append("\n" + call("hirsel_test", name=f"{target_prefix}-bin-{target['name']}-unittest", deps=own + test_deps,
                                             **test_attrs(f"{target_prefix}-bin-{target['name']}-unittest", src), **attrs))
            elif kind in ("example", "bench"):
                example_lib = own
                if name == "hirsel-core-rt" and target["name"] == "tape_cost":
                    example_lib = ["//:hirsel-core-rt-record"]
                    attrs["features"] = sorted(set(features) | {"record"})
                out.append("\n" + call("hirsel_binary", name=f"{target_prefix}-{kind}-{target['name']}", bin_name=target["name"], deps=example_lib + test_deps, **attrs))
            else:
                binaries = {
                    t["name"]: f"//:{target_prefix}-bin-{t['name']}"
                    for t in package["targets"] if t["kind"] == ["bin"]
                }
                out.append("\n" + call("hirsel_test", name=f"{target_prefix}-test-{target['name']}", deps=own + test_deps, bin_exes=binaries,
                                          **test_attrs(f"{target_prefix}-test-{target['name']}", src), **attrs))
    cli = next(m for m in members if packages[m]["name"] == "hirsel-cli-bin")
    id_globs, id_exclude, id_files, id_groups = compiler_source.identity_inputs(
        READS, ROOT, cli, nodes, packages, members)

    def render_platform(value):
        return Raw(f"cargo_platforms({starlark(value.values, 4)})") if isinstance(value, PlatformValue) else value

    out.append("\n" + call(
        "hirsel_compiler_identity",
        name="compiler-identity",
        x86_closure_name="compiler-x86-closure",
        inputs=Raw(f"glob({starlark(id_globs, 4)}, exclude = {starlark(id_exclude, 4)})"),
        input_files=id_files,
        input_groups=id_groups,
        lists="//tools/buck2:compiler_source.toml",
        operator_wire="//:operator-wire",
        bundled=render_platform(resolution.build_script_of("hirsel-cli-bin-hirsel", "hirsel-bundled")),
        foreign_x86_closure="//:foreign-x86-closure",
    ))
    core_gates(out, call, Raw, READS, fixture_deps, json.loads(READS.text(HERE / "test-sizes.json")),
               json.loads(READS.text(HERE / "action-sizes.json"))["special_requests"])
    std_schema_vectors = std_schema_vector_expr()
    emit_native_driver_and_llvm_gates(out, std_schema_vectors)
    runtime_fixtures(out, call, Raw, fixture_deps, resolution.runtime_deps)
    if unguarded:
        raise SystemExit("these binary and test roots do not install the memory guard; add "
                         "`hirsel_guard::install!();` (`#[cfg(test)]` in a library): " + ", ".join(unguarded))
    emit_core_and_tool_script_gates(
        out,
        std_schema_vectors,
        lambda: distribution_gates(out, call, Raw, READS, slots),
        lambda: runner_gates(out),
    )
    return "".join(out)


def execution_sizes() -> str:
    """Measured requests stay separate from crate BUCK files."""
    return execution_sizes_bzl(json.loads(READS.text(HERE / "action-sizes.json")))


def check_classes(buck: str) -> None:
    """Every CPU_CLASSES row names a compile target: a renamed or split crate
    must not silently fall off the fast workers."""
    for profile, targets in CPU_CLASSES.items():
        for target in targets:
            if f'    name = "{target.removesuffix("-harness")}",\n' not in buck:
                raise SystemExit(f"CPU_CLASSES names no target: {profile}/{target} (tools/buck2/action_sizes_from_log.py)")


def check_test_data(buck: str) -> None:
    """Every TEST_DATA row names a test binary: a renamed one must not lose its data."""
    for binary in TEST_DATA:
        if f'    name = "{binary}",\n' not in buck:
            raise SystemExit(f"TEST_DATA names no test binary: {binary} (tools/buck2/sync.py)")


def generate(out_root: pathlib.Path, parts=tuple(generated.PARTS)) -> dict[str, generated.Reads]:
    """Write the named parts' outputs under `out_root`, each only where its
    bytes change; returns what each part read."""
    found = {}
    product_inputs = generated.Reads(ROOT)
    slots = archive_slots(product_inputs)
    runtime_features = [slot["features"] for slot in slots.values()]
    # Each slot's base twin leaves out the contained Wasm runtime.
    runtime_features.extend([f for f in features if f != "contained"] for features in list(runtime_features))
    runtime_features.extend([["contained", "standalone", "allocation-count"], ["contained"], ["contained", "record"],
                             ["contained", "sim-world"], *NATIVE_RUNTIME_FIXTURES.values()])
    env = rust_environment.environment(ROOT)
    cargo_home = rust_environment.cargo_home(ROOT, env)
    with tempfile.TemporaryDirectory(prefix="hirsel-sync-cargo-") as temporary:
        offline = rust_environment.private_cargo_environment(
            pathlib.Path(temporary), env, cargo_home, rust_environment.cargo_config(cargo_home),
        )
        meta = metadata(ROOT / "Cargo.toml", offline, cargo_home)
        resolution = Resolution(ROOT, meta, runtime_features)
        if "third-party" in parts:
            found["third-party"] = write_third_party(meta, out_root / "third-party", resolution, offline, cargo_home)
    # Both generators use the same Cargo identities. When only first-party
    # inventory is stale the current third-party output supplies the templates.
    if "first-party" in parts:
        if "third-party" not in parts:
            resolution.load_external((out_root / "third-party/units.json").read_text())
        found["first-party"] = write_first_party(meta, out_root, resolution)
    for reads in found.values():
        for path, digest in product_inputs.files.items():
            reads.note_bytes(path, digest)
        code_reads(reads)
    return found


def write_first_party(meta: dict, out_root: pathlib.Path, resolution: Resolution) -> generated.Reads:
    global READS
    _direct.cache_clear()
    READS = generated.Reads(ROOT)
    READS.text(out_root / "third-party/units.json")
    for path in (apple_records.SOURCE, apple_records.RUST, apple_records.STARLARK):
        READS.bytes(ROOT / path)
    cargo_reads(READS, meta, layout=True)
    workspace = {p["id"] for p in meta["packages"] if p["id"] in meta["workspace_members"]}
    packages = [{"name": p["name"], "features": p["features"],
        "targets": [{"kind": target["kind"]} for target in p["targets"]], "dependencies": [
        {key: (str(pathlib.Path(value).relative_to(ROOT)) if key == "path" and value else value)
         for key, value in dependency.items() if key in ("name", "kind", "path", "req", "optional", "target", "uses_default_features")}
        for dependency in p["dependencies"]]} for p in meta["packages"] if p["id"] in workspace]
    contents = {
        "tools/buck2/workspace-metadata.json": json.dumps({"packages": packages}, indent=2, sort_keys=True) + "\n",
        "BUCK": root_buck(meta, resolution),
        "tools/buck2/exec_sizes.bzl": execution_sizes(),
        "tools/buck2/test_sizes.bzl": requests_bzl(json.loads(READS.text(HERE / "test-sizes.json"))),
        "tools/native-toolchain/pins.bzl": native_toolchain_pins(READS, HEADER),
        "tools/toolchain-dist/product.bzl": runtime_product_bzl(READS, starlark, HEADER),
    }
    assert set(contents) == set(generated.PARTS["first-party"])
    for path, content in contents.items():
        write(out_root / path, content)
    return READS


def root_buck(meta: dict, resolution: Resolution) -> str:
    buck = resolution.first_party(first_party(meta, resolution), starlark)
    check_classes(buck)
    check_test_data(buck)
    policy = json.loads(READS.text(HERE / "production-features.json"))
    declared = {f"{p['name']}/{feature}" for p in meta["packages"]
                if p["id"] in meta["workspace_members"] for feature in p["features"]}
    classified = set(policy["features"])
    if declared != classified:
        raise SystemExit("production feature inventory changed; audit and classify: "
                         + ", ".join(sorted(declared ^ classified)))
    check_production_features(buck, policy, strict=True)
    return buck


def check_production_features(buck: str, policy: dict, strict: bool = False, platform=None) -> list[str]:
    """Audit generated first-party features along normal and build-script edges.

    Audit each target configuration for checked, release and dist. A runtime
    archive's root is its library, so the audit follows the library graph.
    Third-party features are outside this first-party inventory.
    """
    if platform is None:
        platforms = {name for node in ast.walk(ast.parse(buck))
                     if isinstance(node, ast.Call) and isinstance(node.func, ast.Name)
                     and node.func.id == "cargo_platforms"
                     for name in ast.literal_eval(node.args[0])}
        if platforms:
            return sorted({finding for name in sorted(platforms)
                           for finding in check_production_features(buck, policy, strict, name)})
    if set(policy["features"].values()) - {"test-only", "runtime-option"}:
        raise SystemExit("unknown production feature classification")
    rules = {}
    for statement in ast.parse(buck).body:
        if not isinstance(statement, ast.Expr) or not isinstance(call := statement.value, ast.Call):
            continue
        if not isinstance(call.func, ast.Name) or call.func.id not in {"hirsel_library", "hirsel_binary", "hirsel_build_script"}:
            continue
        try:  # A unit with no variant on this platform; a root or dependency naming it still fails below.
            attrs = {k.arg: configured(k.value, platform) for k in call.keywords
                     if k.arg in {"name", "package_name", "features", "deps", "build_script"}}
        except KeyError: continue
        rules[attrs["name"]] = attrs
    findings, errors = [], []
    for root, exceptions in policy["roots"].items():
        pending, seen, leaks = [root], set(), set()
        while pending:
            name = pending.pop()
            if name in seen:
                continue
            seen.add(name)
            if name in {"hirsel-abort-renderer", "native-stack", "native-fault", "native-prof", "native-spawn", "native-trust-roots"}:
                continue
            if name not in rules:
                raise SystemExit(f"production feature audit has no first-party target: {name}")
            attrs = rules[name]
            for feature in attrs["features"]:
                key = f"{attrs['package_name']}/{feature}"
                if key not in policy["features"]:
                    raise SystemExit(f"production feature audit has no classification: {key}")
                if policy["features"][key] == "test-only":
                    leaks.add(f"{name}/{feature}")
            for dep in attrs.get("deps", []) + ([attrs["build_script"]] if attrs.get("build_script") else []):
                if dep.startswith("//:") or dep.startswith(":"):
                    pending.append(dep.split(":", 1)[1])
        findings += [f"{root}: {leak}" for leak in sorted(leaks)]
        allowed = set() if strict else set(exceptions)
        errors += [f"{root}: unapproved test feature {leak}" for leak in sorted(leaks - allowed)]
        if not strict:
            errors += [f"{root}: remove resolved feature exception {leak}" for leak in sorted(allowed - leaks)]
    if errors:
        raise SystemExit("production feature audit failed:\n" + "\n".join(errors))
    return findings


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--if-stale", action="store_true",
                        help="regenerate only the parts whose outputs or inputs changed since they were generated")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true",
                      help="reject stale Apple target records and regenerate stale gitignored files")
    parser.add_argument("--strict-production-features", action="store_true",
                        help="fail on every production test feature, including the explicitly recorded baseline leaks")
    mode.add_argument("--for-build", choices=("configured", "offline"),
                      help="refresh only ignored inputs in a prepared checkout before Buck reads the graph")
    args = parser.parse_args()
    if args.for_build:
        with bootstrap.preparation_lock(ROOT / ".buck2"):
            return synchronize(args)
    return synchronize(args)


def synchronize(args) -> int:
    if not args.for_build:
        prepare.configure_test_executor(ROOT)
    apple_records.sync(ROOT, args.check or bool(args.for_build))
    if not REINDEER.is_file():
        raise SystemExit("Reindeer is missing. Run `python3 tools/buck2/prepare.py`.")
    parts = generated.stale(ROOT, refresh=True) if args.if_stale or args.check or args.for_build else list(generated.PARTS)
    if parts:
        if args.for_build:
            import bootstrap_reindeer
            import bootstrap_rust_toolchain as rust

            if not rust.check(rust.DEFAULT_OUTPUT, rust.load_lock()):
                raise SystemExit("Missing or stale Rust toolchain. Run python3 tools/buck2/prepare.py.")
            if "third-party" in parts and not bootstrap_reindeer.current(REINDEER, bootstrap_reindeer.load_lock()):
                raise SystemExit("Missing or stale Reindeer. Run python3 tools/buck2/prepare.py.")
            prepare.refresh_projections(offline=args.for_build == "offline")
        for part, reads in generate(ROOT, parts).items():
            generated.record(ROOT, part, reads)
    if args.strict_production_features:
        check_production_features((ROOT / "BUCK").read_text(),
                                  json.loads((HERE / "production-features.json").read_text()), strict=True)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"sync: {error}") from None
