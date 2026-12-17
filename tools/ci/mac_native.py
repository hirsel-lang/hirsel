#!/usr/bin/env python3
"""Build and run native Mac CI tests and stage their cross-built inputs."""

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
from contextlib import contextmanager, suppress
import ctypes
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
import struct
import subprocess
import sys
import tarfile
import tempfile
import time

from mac_cargo_fixtures import (
    CONFIG_PROJECTIONS,
    DATA_DECODE_COMPONENT_ENV,
    DATA_DECODE_COMPONENT_REL,
    DATA_DECODE_COMPONENT_TARGET,
    RELEASE_ZSTD,
    RELEASE_ZSTD_TARGET,
    RELEASE_ZSTD_ENV,
    checked_release_archive,
    release_identity,
    MAPPED_SRCS_ENV,
    PROJECTIONS_ENV,
    RUST_RULES,
    discover_mapped_srcs,
    stage_built_mapped_srcs,
    staged_cargo_fixtures,
)

RUNTIME_TESTS = ("--lib", (
    "host::tls::tests::platform::system_trust_laws",
    "provider_tests::exec_group_identity_and_early_exit_schedules",
    "provider_tests::exec_release_and_signal_under_transport_backpressure",
    "provider_tests::exec_helper_releases_groups_on_caller_death",
    "provider_tests::exec_provider_tests::exec_provider_runs_in_place_and_uses_directional_pipes",
    "provider_tests::paths_cannot_escape_grants_and_tree_drop_never_follows_links",
    "host::entry::startup_host_tests::sealed_grant_enters_only_with_its_pipe_right",
))
FAST_SUITES = {
    "hirsel-cli-launcher": ("--lib", (
        "launcher::supervision_laws::old_readiness_batch_cannot_fire_a_replacement_watch",
        "launcher::supervision_laws::slow_exec_does_not_block_unrelated_start",
    )),
    "hirsel-core-rt": RUNTIME_TESTS,
}
SUITES = {
    "hirsel-guard": ("--lib", (
        "tests::an_eight_mib_limit_cannot_allow_a_nine_mib_allocation",
    )),
    "hirsel-rt-reactor": ("--lib", (
        "reactor::socket_send::tests::socket_send_buffer_law",
    )),
    "hirsel-core-rt": RUNTIME_TESTS,
    "hirsel-native-link": ("--lib", (
        "incremental_link::tests::a_patched_link_is_the_lld_link_of_the_edited_objects",
        "incremental_link::tests::an_edited_static_patches_beside_another_members_static_of_its_index",
        "incremental_link::tests::a_function_body_edit_patches_the_weak_definition_lld_kept",
        "incremental_link::tests::an_edited_weak_copy_lld_did_not_keep_falls_back",
        "native_debug::side::tests::indexed_scalar_positions_match_the_source_map",
        "native_debug::side::tests::link_rebinds_rows_and_inline_calls_without_changing_native_code",
        "module_link::tests::a_link_resolves_each_reference_kind_to_its_laid_out_target",
        "module_link::tests::a_link_resolves_the_aarch64_reference_forms",
        "module_link::tests::a_link_refuses_what_a_module_cannot_hold",
        "module_link::tests::local_data_aarch64_relocations_keep_the_symbol_offset",
        "module_link::tests::local_data_pc32_uses_instruction_end_and_checks_target",
        "module_link::tests::pc32_text_accepts_both_signed_limits_and_refuses_overflow",
    )),
    "hirsel-llvm": ("--lib", (
        "core::target_tests::linux_c_results_execute_with_mixed_fields_padding_and_hfas",
        "core::target_tests::checked_arithmetic_preserves_status_context_and_cause_copies",
        "core::target_tests::wasm32_object_requires_exactly_the_compute_features",
        "core::tests::cancelled_child_inside_isolate_passes_through_and_refunds_cell",
        "core::tests::c_results_and_indirect_calls_match_evaluator",
    )),
    "hirsel-cranelift": ("--test=core_native", (
        "slots_loops_calls_and_c_struct_returns_match_evaluator",
    )),
}

ROOT = Path(__file__).resolve().parents[2]
PINNED_LLVM_PREFIX = ROOT / "tools/buck2/toolchains/llvm-files"
DRIVER = "hirsel-core-driver"
DRIVER_DIR = ROOT / "crates" / DRIVER
CLI_DIR = ROOT / "crates/hirsel-cli"
ARGS_DIR = ROOT / "crates/hirsel-cli-args"
RUNNER_DIR = ROOT / "crates/hirsel-test-runner"
DRIVER_WORKERS = 2
# A recovery law can build four distinct requests. Each can take 158 seconds
# on the Mac runner even with all checked bodies and native objects cached.
MULTI_BUILD_DEV_CASES = {
    f"native::tests::dev_laws::{case}"
    for case in (
        "stage_law::package_dev_packed_stage_recovers_misreported_answers",
        "package_dev_s1_persistence_and_fencing",
        "package_dev_s1_recovers_after_store_install",
        "package_dev_s1_recovers_before_state_publication_and_after_refused_edits",
        "package_dev_s1_recovers_before_store_install",
        "package_dev_s1_store_ownership",
        "package_dev_releases_held_runs",
    )
}
FAULT_RESOLVER_CASE = "native::tests::cli_replays_resolution_without_resolver"
FAULT_DEV_CASES = {
    case for case in MULTI_BUILD_DEV_CASES
    if "recovers_" in case or case.endswith("::package_dev_releases_held_runs")
}
# The place_starter laws copy the installation build-driver stages once in the
# bundle, so these budgets hold each law's own exercise only.
PLACE_STARTER = "native::tests::dev_laws::place_starter::"
PLACE_CASE_SETUP_SECONDS = {
    PLACE_STARTER + "generated_place_serves_authenticated_rows": 660,
    PLACE_STARTER + "workspace_serves_edits_and_restarts": 60,
    PLACE_STARTER + "nested_exec_dies_with_its_caller": 60,
}
COMMAND = "hirsel-driver-tests"
COMMAND_DIR = ROOT / "crates" / COMMAND
LINUX_ONLY = "launcher::laws::cgroup_lifecycle"
COMPILER_IDENTITY_LAW = "a_link_id_is_not_the_compiler"
LINK_KIT = "root//tools/buck2/native-toolchain:kit"
MAC_COMPILER = "root//:hirsel-cli-bin-hirsel"
MAC_RUNTIME = "root//:hirsel-core-rt-archives[aarch64-apple-darwin]"
DECODE_COMPONENT = DATA_DECODE_COMPONENT_TARGET
PLACE_PACKAGES = "root//:place-starter-packages"
WASMTIME_CRATE = "wasmtime-48.0.10"
WASMTIME_PATCH = ROOT / "third-party/fixups/wasmtime/checkpoints.py"
DRIVER_RUNTIMES = {
    "HIRSEL_CORE_RT_ARCHIVE": "hirsel-core-rt-archives",
    "HIRSEL_CORE_RT_SCRIPTED_ARCHIVE": "core-scripted-runtime-archives",
    "HIRSEL_CORE_RT_RECORD_ARCHIVE": "hirsel-core-rt-record-archives",
    "HIRSEL_CORE_RT_OBSERVED_ARCHIVE": "hirsel-core-rt-observed-archives",
    "HIRSEL_CORE_RT_OBSERVED_RECORD_ARCHIVE": "hirsel-core-rt-observed-record-archives",
    "HIRSEL_CORE_RT_PROF_ARCHIVE": "hirsel-core-rt-prof-archives",
    "HIRSEL_CORE_RT_PROF_RECORD_ARCHIVE": "hirsel-core-rt-prof-record-archives",
}
INSTALL_HELPERS = ("supervisor", "store_desk", "local_bucket", "fleet_control", "fleet_janitor")
DARWIN_MAP_PRIVATE = 0x0002
DARWIN_MAP_ANON = 0x1000
DARWIN_MAP_JIT = 0x0800
DARWIN_PROT_NONE = 0x00
DARWIN_PROT_READ = 0x01
DARWIN_PROT_WRITE = 0x02
DARWIN_PROT_EXEC = 0x04
DARWIN_JIT_WINDOW = 64 * 1024
# A Loader that cannot register or reserve its MAP_JIT band refuses as Unsupported.
LOADER_REFUSAL = re.compile(r"\bUnsupported\b")


def run_timed(label, command, **kwargs):
    started = time.monotonic()
    try:
        return subprocess.run(command, **kwargs)
    finally:
        elapsed = time.monotonic() - started
        print(f"[mac-driver] {label}: {elapsed:.1f}s", flush=True)


def probe_darwin_jit(libc=None, page_size=None):
    """Probe the runner's Darwin JIT write window and MAP_JIT reservation."""
    if libc is None:
        if sys.platform != "darwin":
            return None
        libc = ctypes.CDLL("/usr/lib/libSystem.B.dylib", use_errno=True)
        libc.pthread_jit_write_protect_supported_np.argtypes = []
        libc.pthread_jit_write_protect_supported_np.restype = ctypes.c_int
        libc.mmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int64]
        libc.mmap.restype = ctypes.c_void_p
        libc.mprotect.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int]
        libc.mprotect.restype = ctypes.c_int
        libc.munmap.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        libc.munmap.restype = ctypes.c_int
    page = os.sysconf("SC_PAGESIZE") if page_size is None else page_size
    band = max(page, DARWIN_JIT_WINDOW)
    map_failed = ctypes.c_void_p(-1).value
    flags = DARWIN_MAP_PRIVATE | DARWIN_MAP_ANON | DARWIN_MAP_JIT
    rwx = DARWIN_PROT_READ | DARWIN_PROT_WRITE | DARWIN_PROT_EXEC
    supported = int(libc.pthread_jit_write_protect_supported_np())
    ctypes.set_errno(0)
    at = libc.mmap(None, 2 * band, DARWIN_PROT_NONE, flags, -1, 0)
    if at != map_failed:
        mmap_prot_none = "ok"
        mmap_rwx = "skipped"
        ctypes.set_errno(0)
        rc = libc.mprotect(at, band, rwx)
        err = 0 if rc == 0 else ctypes.get_errno()
        mprotect = "ok" if rc == 0 else f"errno={err}({os.strerror(err)})"
        libc.munmap(at, 2 * band)
        reserved = rc == 0
    else:
        err = ctypes.get_errno()
        mmap_prot_none = f"errno={err}({os.strerror(err)})"
        ctypes.set_errno(0)
        at = libc.mmap(None, 2 * band, rwx, flags, -1, 0)
        if at == map_failed:
            err2 = ctypes.get_errno()
            mmap_rwx = f"errno={err2}({os.strerror(err2)})"
            mprotect = "skipped"
            reserved = False
        else:
            mmap_rwx = "ok"
            ctypes.set_errno(0)
            rc = libc.mprotect(at + band, band, DARWIN_PROT_NONE)
            err2 = 0 if rc == 0 else ctypes.get_errno()
            mprotect = "ok" if rc == 0 else f"errno={err2}({os.strerror(err2)})"
            libc.munmap(at, 2 * band)
            reserved = rc == 0
    return {
        "write_protect_supported": supported,
        "mmap_prot_none": mmap_prot_none,
        "mmap_rwx": mmap_rwx,
        "mprotect": mprotect,
        "ready": bool(supported and reserved),
    }


def describe_jit(jit):
    status = "ok" if jit["ready"] else "unsupported"
    return (f"Darwin JIT probe ({status}): "
            f"pthread_jit_write_protect_supported_np={jit['write_protect_supported']} "
            f"mmap_prot_none={jit['mmap_prot_none']} "
            f"mmap_rwx={jit['mmap_rwx']} "
            f"mprotect={jit['mprotect']}")


def loader_refusal(failure, jit):
    """Attribute an Unsupported refusal to the runner or to the product, from the JIT probe."""
    if jit is None or not LOADER_REFUSAL.search(failure):
        return None
    if jit["ready"]:
        return "this runner reserves a Darwin JIT band, so the Unsupported refusal is the product's own"
    return "this runner refuses the Darwin JIT window or MAP_JIT reservation, so PACK-5 refuses to serve"


def install_helpers(source, install):
    libexec = install / "libexec/hirsel"
    libexec.mkdir(parents=True, exist_ok=True)
    for helper in INSTALL_HELPERS:
        shutil.copy2(source / helper / helper, libexec / helper)


@contextmanager
def patched_cargo_home(env=None):
    """Build Cargo crates against a private CARGO_HOME carrying the Wasmtime checkpoint patch."""
    base_env = os.environ if env is None else env
    base_home = Path(base_env.get("CARGO_HOME") or Path.home() / ".cargo")
    cache_root = base_home / "registry/cache"
    archives = sorted(cache_root.glob(f"*/{WASMTIME_CRATE}.crate"))
    if not archives:
        raise SystemExit(
            f"missing {WASMTIME_CRATE}.crate in {cache_root}; run `cargo fetch --locked` "
            "or review the Wasmtime continuation patch before upgrading"
        )
    with tempfile.TemporaryDirectory(prefix="hirsel-cargo-home-") as scratch:
        home = Path(scratch)
        registry = home / "registry"
        src_root = registry / "src"
        src_root.mkdir(parents=True)
        os.symlink(cache_root, registry / "cache")
        for relative in ("registry/index", "git", "config.toml", "config"):
            source = base_home / relative
            if source.exists():
                os.symlink(source, home / relative)
        for archive in archives:
            index_src = src_root / archive.parent.name
            index_src.mkdir(parents=True, exist_ok=True)
            with tarfile.open(archive, "r:gz") as crate:
                if hasattr(tarfile, "data_filter"):
                    crate.extractall(index_src, filter="data")
                else:
                    crate.extractall(index_src)
            unpacked = index_src / WASMTIME_CRATE
            if not unpacked.is_dir():
                raise SystemExit(f"{archive}: expected extracted directory {WASMTIME_CRATE}")
            subprocess.run([sys.executable, str(WASMTIME_PATCH), str(unpacked)], check=True)
            (unpacked / ".cargo-ok").write_text('{"v":1}')
        yield dict(base_env, CARGO_HOME=str(home))


def cargo_executable(command, env, *, test):
    with subprocess.Popen([*command, "--message-format=json"], stdout=subprocess.PIPE,
                          text=True, env=env) as cargo:
        candidates = []
        for line in cargo.stdout:
            event = json.loads(line)
            match event["reason"]:
                case "compiler-message":
                    print(event["message"]["rendered"] or "", end="", flush=True)
                case "compiler-artifact":
                    if event["profile"]["test"] == test and event["executable"]:
                        candidates.append(event["executable"])
        if cargo.wait():
            raise SystemExit(cargo.returncode)
        if len(candidates) != 1:
            raise SystemExit(f"{command}: expected one executable, saw {candidates}")
        return candidates[0]


def darwin_sdk_path(base_env):
    if sdk := base_env.get("SDKROOT"):
        return sdk
    try:
        sdk = subprocess.check_output(
            ["xcrun", "--sdk", "macosx", "--show-sdk-path"], text=True,
        ).strip()
    except (OSError, subprocess.SubprocessError) as error:
        raise SystemExit(
            f"Unable to locate macOS SDK via xcrun for hirsel-core-rt ASan build: {error}"
        ) from error
    if not sdk:
        raise SystemExit("xcrun returned an empty macOS SDK path for hirsel-core-rt ASan build")
    return sdk


def ensure_llvm_prefix(env):
    if not env.get("LLVM_SYS_231_PREFIX"):
        env["LLVM_SYS_231_PREFIX"] = str(PINNED_LLVM_PREFIX.absolute())
    return env


def asan_cc_env(base_env):
    llvm_prefix = (
        Path(base_env["LLVM_SYS_231_PREFIX"])
        if base_env.get("LLVM_SYS_231_PREFIX")
        else PINNED_LLVM_PREFIX
    )
    clang = (llvm_prefix / "bin/clang").absolute()
    if not clang.is_file():
        raise SystemExit(
            f"Missing pinned LLVM clang for hirsel-core-rt ASan build: {clang}; "
            "run python3 tools/buck2/bootstrap_llvm.py or set LLVM_SYS_231_PREFIX"
        )
    sdk = darwin_sdk_path(base_env)
    extra_cflags = f"-isysroot {shlex.quote(sdk)} -arch arm64 -fsanitize=address"
    existing_cflags = base_env.get("CFLAGS_aarch64_apple_darwin", "").strip()
    cflags = f"{existing_cflags} {extra_cflags}".strip() if existing_cflags else extra_cflags
    return {
        "LLVM_SYS_231_PREFIX": str(llvm_prefix.absolute()),
        "CC": str(clang),
        "CC_aarch64_apple_darwin": str(clang),
        "SDKROOT": sdk,
        "CFLAGS_aarch64_apple_darwin": cflags,
    }


def resolve_supervisor_dir(supervisor_dir=None, *, default_dir=None, env=None):
    environ = os.environ if env is None else env
    if supervisor_dir is not None:
        candidate = Path(supervisor_dir)
    elif env_dir := environ.get("HIRSEL_TEST_SUPERVISOR"):
        candidate = Path(env_dir)
    elif default_dir is not None:
        candidate = Path(default_dir)
    else:
        raise SystemExit(
            "Missing Darwin supervisor directory for HIRSEL_TEST_SUPERVISOR; "
            "pass --supervisor <dir> or set HIRSEL_TEST_SUPERVISOR"
        )
    if not candidate.is_dir():
        raise SystemExit(
            f"Missing Darwin supervisor directory: {candidate}; "
            "pass --supervisor <dir> or set HIRSEL_TEST_SUPERVISOR"
        )
    resolved = candidate.resolve(strict=True)
    binary = resolved / "supervisor"
    if not binary.is_file():
        raise SystemExit(
            f"Missing Darwin supervisor binary: {binary}; "
            "build the supervisor helper before running hirsel-cli-launcher tests"
        )
    return resolved


def build(destination, suites=SUITES, *, mapped_srcs_dir=None):
    harnesses = {}
    with (patched_cargo_home(os.environ) as base_env,
          staged_cargo_fixtures(ROOT, mapped_srcs_dir=mapped_srcs_dir, env=base_env)):
        ensure_llvm_prefix(base_env)
        for package, (selection, _) in suites.items():
            command = ["cargo", "test", "--locked", "--no-run", "-p", package, selection]
            env = base_env.copy()
            if package == "hirsel-core-rt":
                command.extend(["--features", "record", "--target=aarch64-apple-darwin"])
                env["RUSTC_BOOTSTRAP"] = "1"
                env["RUSTFLAGS"] = f"{env.get('RUSTFLAGS', '')} -Zsanitizer=address"
                env.update(asan_cc_env(env))
            harnesses[package] = cargo_executable(command, env, test=True)
    destination.write_text(json.dumps(harnesses) + "\n")


def one_pass(output):
    summary = re.findall(r"^test result: ((?:ok|FAILED)\. .*)$", output, re.MULTILINE)
    return len(summary) == 1 and re.fullmatch(
        r"ok\. 1 passed; 0 failed; 0 ignored; 0 measured; \d+ filtered out;.*", summary[0]) is not None


def run(source, suites=SUITES, *, supervisor_dir=None):
    binaries = json.loads(source.read_text())
    needs_supervisor = "hirsel-cli-launcher" in suites
    resolved_supervisor = None
    if needs_supervisor or supervisor_dir is not None:
        resolved_supervisor = resolve_supervisor_dir(
            supervisor_dir,
            default_dir=source.resolve().parent / "supervisor",
        )
    failures = []
    for package, (_, cases) in suites.items():
        case_env = None
        if package == "hirsel-cli-launcher" and resolved_supervisor is not None:
            case_env = dict(os.environ, HIRSEL_TEST_SUPERVISOR=str(resolved_supervisor))
        for case in cases:
            print(f"{package}: {case}", flush=True)
            try:
                result = subprocess.run([binaries[package], "--exact", case, "--nocapture"],
                                        stdout=subprocess.PIPE, text=True, timeout=300, env=case_env)
                print(result.stdout, end="", flush=True)
                if result.returncode == 0 and one_pass(result.stdout):
                    continue
            except (OSError, subprocess.SubprocessError) as error:
                print(error, flush=True)
            failures.append(case.rsplit("::", 1)[-1])
    with open(os.environ["GITHUB_OUTPUT"], "a") as output:
        print(f"failures={json.dumps(failures)}", file=output)
    return bool(failures)


def verify_darwin_macho(path):
    with path.open("rb") as stream:
        header = stream.read(32)
    if len(header) != 32:
        raise SystemExit(f"{path}: incomplete Mach-O header")
    magic, cpu, _, kind = struct.unpack_from("<IiiI", header)
    if (magic, cpu, kind) != (0xFEEDFACF, 0x0100000C, 2):
        raise SystemExit(f"{path}: expected an arm64 Mach-O executable")


def export_supervisor(destination):
    built = buck_outputs(MAC_COMPILER, MAC_RUNTIME, LINK_KIT, PLACE_PACKAGES)
    compiler = (ROOT / built[MAC_COMPILER]).resolve()
    runtime = (ROOT / built[MAC_RUNTIME]).resolve()
    kit = (ROOT / built[LINK_KIT]).resolve()
    packages = (ROOT / built[PLACE_PACKAGES]).resolve()
    target = "aarch64-apple-darwin"
    sys.path.insert(0, str(ROOT / "tools/toolchain-dist"))
    import toolchain_programs

    destination.mkdir(parents=True, exist_ok=True)
    image = destination / "supervisor"
    with tempfile.TemporaryDirectory(prefix="hirsel-mac-supervisor-") as scratch:
        work = Path(scratch)
        prefix = work / "prefix"
        subprocess.run(
            [compiler, "core-product", "--install", prefix, "--runtime", runtime,
             "--target", target, "--link-kit", kit],
            check=True, stdout=subprocess.DEVNULL,
        )
        subprocess.run(
            [compiler, "std-product", "--install", prefix],
            check=True, stdout=subprocess.DEVNULL,
        )
        for package in packages.glob("*.hpkg"):
            shutil.copyfile(package, prefix / "core-packages" / package.name)
        toolchain_programs.Helpers(
            ROOT / "tools/toolchain-dist/product.hcfg",
            prefix,
            ROOT / "core/programs/platform",
            work / "helper",
            target=target,
        ).build("supervisor", image)
    verify_darwin_macho(image)
    image.chmod(0o755)
    return image


def export_release_zstd(destination, built=None):
    if built is None:
        built = buck_outputs(RELEASE_ZSTD_TARGET)
    destination.mkdir(parents=True, exist_ok=True)
    path = destination / RELEASE_ZSTD
    shutil.copyfile(ROOT / built[RELEASE_ZSTD_TARGET], path)
    path.with_suffix(".json").write_text(json.dumps(release_identity(ROOT, path)) + "\n")


def export_mapped_srcs(destination, *, rules_path=RUST_RULES):
    """Build every generated Buck2 mapped_srcs target and stage it under destination."""
    mapped = discover_mapped_srcs(rules_path)
    if not mapped:
        raise SystemExit(f"No Buck2 mapped_srcs discovered in {rules_path}")
    mapped[DATA_DECODE_COMPONENT_REL] = DATA_DECODE_COMPONENT_TARGET
    built = buck_outputs(*dict.fromkeys(mapped.values()), RELEASE_ZSTD_TARGET)
    export_release_zstd(destination, built)
    stage_built_mapped_srcs(destination, mapped, built, root=ROOT)
    projections = ROOT / CONFIG_PROJECTIONS
    if projections.is_file() and projections.stat().st_size > 0:
        dest_proj = destination / CONFIG_PROJECTIONS
        dest_proj.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(projections, dest_proj)


def export_driver_inputs(destination, part, release_runtimes=None):
    """Export one part of the driver inputs; the two parts' directories merge into one."""
    archives = {}
    if part == "packages":
        mapped = discover_mapped_srcs()
        built = buck_outputs("root//:place-starter-packages", *dict.fromkeys(mapped.values()))
        destination.mkdir(parents=True)
        shutil.copytree(ROOT / built["root//:place-starter-packages"], destination / "place-packages")
        stage_built_mapped_srcs(destination / "mapped-srcs", mapped, built, root=ROOT)
        projections = ROOT / CONFIG_PROJECTIONS
        if projections.is_file() and projections.stat().st_size > 0:
            dest_proj = destination / "mapped-srcs" / CONFIG_PROJECTIONS
            dest_proj.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(projections, dest_proj)
        return
    targets = {name: f"root//:{name}[aarch64-apple-darwin]" for name in DRIVER_RUNTIMES.values()}
    if release_runtimes is not None:
        sys.path.insert(0, str(ROOT / "tools/toolchain-dist"))
        from product import load, runtime_slots

        macos = "aarch64-apple-darwin"
        archives = {
            slot: f"root//:hirsel-core-rt{config['buck_suffix']}-archives[{macos}]"
            for slot, config in runtime_slots(load(), macos).items()
        }
    built = buck_outputs(LINK_KIT, DECODE_COMPONENT, RELEASE_ZSTD_TARGET, *dict.fromkeys([*targets.values(), *archives.values()]))
    destination.mkdir(parents=True)
    export_release_zstd(destination, built)
    shutil.copytree(ROOT / built[LINK_KIT], destination / "kit")
    shutil.copyfile(ROOT / built[DECODE_COMPONENT], destination / "libhirsel_data_decode_component.a")
    for name, target in targets.items():
        shutil.copyfile(ROOT / built[target], destination / f"{name}.a")
    if release_runtimes is not None:
        release_runtimes.mkdir()
        export_release_zstd(release_runtimes, built)
        for slot, target in archives.items():
            shutil.copyfile(ROOT / built[target], release_runtimes / f"{slot}.a")


def buck_outputs(*targets):
    return json.loads(subprocess.check_output(
        [ROOT / ".buck2/bin/buck2", "build", "-j4", "--show-json-output", *targets], cwd=ROOT, text=True,
    ))


UNIT_TESTS = {
    "harness": DRIVER, "cli": "hirsel-cli", "launcher": "hirsel-cli-launcher",
    "operator": "hirsel-cli-operator", "runner": "hirsel-test-runner", "grammar": "hirsel-cli-args",
}
INTEGRATION_TESTS = {
    "command": COMMAND, "record": COMMAND, "native": COMMAND,
    "check": "hirsel-check-tests", "link": "hirsel-check-tests",
}
# The pinned LLVM tree a compiler outside its Cargo profile directory needs beside
# it: resolve_engine loads lib/libLLVM.23.1.dylib, and std-product installs the
# bin/ld.lld and archive tools next to that engine, which load it from ../lib.
LLVM_FILES = ("lib/libLLVM.23.1.dylib", "bin/ld.lld", "bin/llvm-ar", "bin/llvm-objcopy")
DRIVER_PARTS = {
    "unit": tuple(UNIT_TESTS),
    "integration": tuple(INTEGRATION_TESTS),
    "tools": ("compiler_identity", "compiler", "pack_host", "scripted_record", "libhirsel_store_retain.a",
              *(Path(path).name for path in LLVM_FILES)),
    "fault": ("package", "fault-cli", "fault-compiler", "fault-resolver", "fault-runtime.a"),
}


def driver_cargo_outputs(part, env):
    options = ["--locked", "--profile", "checked", "-p"]
    if part in ("unit", "integration"):
        suites = UNIT_TESTS if part == "unit" else INTEGRATION_TESTS
        return {
            name: cargo_executable(
                ["cargo", "test", *options, package, *(["--lib"] if part == "unit" else ["--test", name]),
                 "--no-run"], env, test=True,
            )
            for name, package in suites.items()
        }
    cli_bin = [*options, "hirsel-cli-bin"]
    if part == "fault":
        fault_env = dict(env, RUSTFLAGS=f"{env.get('RUSTFLAGS', '')} --cfg hirsel_fault_laws")
        return fault_outputs(options, cli_bin, fault_env)
    identity = cargo_executable(
        ["cargo", "test", *cli_bin, "--test", "compiler_identity", "--no-run"], env, test=True,
    )
    compiler = cargo_executable(["cargo", "build", *cli_bin, "--bin", "hirsel"], env, test=False)
    pack_host = cargo_executable(["cargo", "build", *cli_bin, "--bin", "hirsel-pack-host"], env, test=False)
    subprocess.run(
        ["cargo", "rustc", "--locked", "--profile", "checked", "-p", "hirsel-core-rt", "--lib",
         "--features", "contained,testing,memcheck,charge-observation,record", "--crate-type", "staticlib"],
        check=True, env=env,
    )
    subprocess.run(["cargo", "build", "--locked", "--profile", "checked",
                    "-p", "hirsel-store-retain"], check=True, env=env)
    checked = Path(compiler).parent
    return {
        "compiler_identity": identity, "compiler": compiler, "pack_host": pack_host,
        "scripted_record": checked / "libhirsel_core_rt.a",
        "libhirsel_store_retain.a": checked / "libhirsel_store_retain.a",
        **{Path(path).name: Path(env["LLVM_SYS_231_PREFIX"]) / path for path in LLVM_FILES},
    }


def fault_outputs(options, cli_bin, fault_env):
    cli = [*options, "hirsel-cli"]
    package = cargo_executable(
        ["cargo", "test", *options, "hirsel-cli-package", "--lib", "--no-run"], fault_env, test=True,
    )
    fault_cli = cargo_executable(["cargo", "test", *cli, "--lib", "--no-run"], fault_env, test=True)
    fault_resolver = cargo_executable(
        ["cargo", "test", "--locked", "--profile", "checked", "-p", COMMAND,
         "--test", "native_laws", "--no-run"], fault_env, test=True,
    )
    fault_compiler = cargo_executable(["cargo", "build", *cli_bin, "--bin", "hirsel"], fault_env, test=False)
    subprocess.run(
        ["cargo", "rustc", "--locked", "--profile", "checked", "-p", "hirsel-core-rt", "--lib",
         "--features", "contained,standalone", "--crate-type", "staticlib"], check=True, env=fault_env,
    )
    return {
        "package": package, "fault-cli": fault_cli, "fault-compiler": fault_compiler,
        "fault-resolver": fault_resolver, "fault-runtime.a": Path(fault_compiler).parent / "libhirsel_core_rt.a",
    }


def driver_manifest(directory, part):
    digests = {}
    for name in DRIVER_PARTS[part]:
        path = directory / name
        if path.is_symlink() or not path.is_file() or not path.stat().st_size:
            raise SystemExit(f"Invalid Mac driver file: {path}")
        with path.open("rb") as binary:
            digests[name] = hashlib.file_digest(binary, "sha256").hexdigest()
    source = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    return {"source": source, "part": part, "sha256": digests}


def build_driver_part(destination, part, *, mapped_srcs_dir=None):
    with (patched_cargo_home(os.environ) as env,
          staged_cargo_fixtures(ROOT, mapped_srcs_dir=mapped_srcs_dir, env=env)):
        ensure_llvm_prefix(env)
        files = driver_cargo_outputs(part, env)
        destination.mkdir(parents=True)
        for name, path in files.items():
            shutil.copyfile(path, destination / name)
        manifest = driver_manifest(destination, part)
        (destination / "manifest.json").write_text(json.dumps(manifest) + "\n")


def collect_driver_parts(parts, destination):
    # Keep downloads separate until every role and digest matches this checkout.
    attempt = os.environ.get("GITHUB_RUN_ATTEMPT", "local")
    directories = {f"mac-driver-part-{attempt}-{part}": part for part in DRIVER_PARTS}
    if {path.name for path in parts.iterdir()} != directories.keys():
        raise SystemExit("Unexpected Mac driver build parts")
    files = {}
    for folder, part in directories.items():
        directory = parts / folder
        expected = {*DRIVER_PARTS[part], "manifest.json"}
        if directory.is_symlink() or {p.name for p in directory.iterdir()} != expected:
            raise SystemExit(f"Unexpected Mac driver inventory: {part}")
        manifest = directory / "manifest.json"
        if manifest.is_symlink() or json.loads(manifest.read_text()) != driver_manifest(directory, part):
            raise SystemExit(f"Invalid Mac driver manifest: {part}")
        for name in DRIVER_PARTS[part]:
            if name in files:
                raise SystemExit(f"Duplicate Mac driver file: {name}")
            files[name] = directory / name
    archive = files.pop("libhirsel_store_retain.a")
    destination.mkdir(parents=True)
    for path in LLVM_FILES:
        files[path] = files.pop(Path(path).name)
    for name, path in files.items():
        output = destination / name
        output.parent.mkdir(exist_ok=True)
        shutil.copyfile(path, output)
        # upload-artifact does not preserve executable permissions.
        if name not in ("scripted_record", "fault-runtime.a", LLVM_FILES[0]):
            output.chmod(0o755)
    return archive


def build_driver(destination, inputs, parts):
    archive = collect_driver_parts(parts, destination)
    compiler = destination / "compiler"
    pack_host = destination / "pack_host"
    env = os.environ
    # The cross-built kit's linker is a Linux executable.
    llvm = Path(env["LLVM_SYS_231_PREFIX"])
    kit = inputs / "kit"
    linker = kit / "ld.lld"
    linker.unlink()
    linker.symlink_to(llvm / "bin/ld.lld")
    run_timed(
        "store-retain link",
        ["python3", ROOT / "tools/toolchain-dist/store_retain.py", "link",
         compiler, ROOT / "tools/toolchain-dist/product.hcfg", ROOT / "core",
         archive, kit, llvm / "bin/llvm-ar",
         parts / "store-retain-work", destination / "store-retain"],
        check=True, env=dict(env, HIRSEL_JOBS="1"),
    )
    with (tempfile.TemporaryDirectory(prefix="hirsel-ci-platform-host-") as scratch,
          ThreadPoolExecutor(max_workers=2) as seeds):
        work = Path(scratch)
        install = destination / "place-install"
        runtime = inputs / f"{DRIVER_RUNTIMES['HIRSEL_CORE_RT_ARCHIVE']}.a"
        helper_env = dict(env, HIRSEL_JOBS="1", HIRSEL_CORE_RT_ARCHIVE=str(runtime),
                          HIRSEL_LINK_KIT=str(kit))
        fault_env = dict(helper_env, HIRSEL_CORE_RT_ARCHIVE=str(destination / "fault-runtime.a"))
        # Each dev cache is a chain of compiler builds. Seed both once for every
        # shard, beside the installations.
        caches = [
            seeds.submit(seed_dev_cache, compiler, destination / "dev-cache", helper_env),
            seeds.submit(seed_dev_cache, destination / "fault-compiler", destination / "fault-dev-cache",
                         fault_env, dedicated=True),
        ]
        place_test_install(compiler, inputs, install, helper_env, pack_host, label="place-install")
        for name, folder in (("platform_main", "platform-host"), ("supervisor", "supervisor"),
                             ("store_desk", "store_desk"), ("local_bucket", "local_bucket"),
                             ("fleet_control", "fleet_control"), ("fleet_janitor", "fleet_janitor")):
            run_timed(
                f"helper {folder}",
                ["python3", ROOT / "tools/toolchain-dist/toolchain_programs.py", "helper",
                 ROOT / "tools/toolchain-dist/product.hcfg", install,
                 ROOT / "core/programs/platform", work / folder, name, destination / folder],
                check=True, env=helper_env,
            )
        install_helpers(destination, install)
        fault_install = destination / "fault-install"
        place_test_install(destination / "fault-compiler", inputs, fault_install, fault_env,
                           pack_host, label="fault-install")
        install_helpers(destination, fault_install)
        for cache in caches:
            cache.result()


def seed_dev_cache(compiler, cache, env, *, dedicated=False):
    testdata = ROOT / "crates/hirsel-cli/src/testdata"
    prefix = "fault-dev-cache" if dedicated else "dev-cache"
    Path(cache).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="hirsel-ci-dev-") as directory:
        work = Path(directory)
        run_timed(
            f"{prefix}: dev_fixture.sh",
            ["/bin/sh", testdata / "dev_fixture.sh", ROOT / "core", testdata, work],
            check=True,
        )
        dev = work / "runner/.hirsel-dev"
        (dev / "stores/1/app").mkdir(parents=True)
        source = (testdata / "dev_place.hirsel").read_text()
        net = "Net=Listen 127.0.0.1/32 0-65535"
        if dedicated:
            net += ";UdpBind 127.0.0.1/32 32000-32000"
        for release, backend in [(i, "cranelift") for i in range(4)] + [(4, "cranelift") if dedicated else (2, "llvm")]:
            (work / "runner/dev_place.hirsel").write_text(source.replace(
                "DEV_FIXTURE_RELEASE: u64 = 0u64", f"DEV_FIXTURE_RELEASE: u64 = {release}u64",
            ))
            run_timed(
                f"{prefix}: release {release} ({backend})",
                [compiler, "build", work / "runner",
                 "--dir", dev / "stores/1/app", "--backend", backend, "--source-core", "--source-std",
                 "--runtime", env["HIRSEL_CORE_RT_ARCHIVE"], "--libraries", work / "libraries",
                 "--set", "build.root_limit=1610612736", "--set", "place.n_place=8388608",
                 "--grant", "Clock", "--grant", "Random", "--grant", "Telemetry",
                 "--grant", "Tasks", "--grant", "Process", "--grant", "Stderr",
                 "--grant", net, "--output", work / "place"],
                check=True, cwd=work, env=dict(env, XDG_CACHE_HOME=str(cache),
                                               XDG_STATE_HOME=str(Path(cache) / "state")),
            )


def place_test_install(compiler, inputs, install, env, pack_host, *, label="place-install"):
    # The installation //:place-test-install makes on Linux, from this compiler.
    run_timed(
        f"{label}: std-product",
        [compiler, "std-product", "--install", install, "--runtime", env["HIRSEL_CORE_RT_ARCHIVE"],
         "--link-kit", env["HIRSEL_LINK_KIT"]],
        check=True, env=env, stdout=subprocess.DEVNULL,
    )
    for package in (inputs / "place-packages").glob("*.hpkg"):
        shutil.copyfile(package, install / "core-packages" / package.name)
    helpers = install / "libexec/hirsel"
    helpers.mkdir(parents=True, exist_ok=True)
    shutil.copy2(pack_host, helpers / "pack_host")
    run_timed(
        f"{label}: toolchain-images",
        [compiler, "toolchain-images", install],
        check=True, env=env, stdout=subprocess.DEVNULL,
    )


def driver_inventory(harness, env, *flags, cwd=DRIVER_DIR):
    listed = subprocess.check_output([harness, "--list", *flags], cwd=cwd, env=env, text=True)
    rows = [line for line in listed.splitlines() if line]
    names = {line.removesuffix(": test") for line in rows[:-1] if line.endswith(": test")}
    summary = re.fullmatch(r"(\d+) tests?, 0 benchmarks", rows[-1]) if rows else None
    if not summary or int(summary[1]) != len(names) or len(names) != len(rows) - 1:
        raise SystemExit(f"Invalid {DRIVER} inventory: {listed!r}")
    return names


def driver_cases(harness, env, *, cwd=DRIVER_DIR):
    all_cases = driver_inventory(harness, env, cwd=cwd)
    ignored = driver_inventory(harness, env, "--ignored", cwd=cwd)
    if not ignored <= all_cases or not all_cases - ignored or LINUX_ONLY in all_cases:
        raise SystemExit(f"Unexpected Mac driver inventory. {LINUX_ONLY} must be Linux-only, "
                         "and the default cases must be a nonempty partition.")
    print(f"Platform exclusion: {LINUX_ONLY} (Linux cgroups)")
    print(f"::group::{len(ignored)} explicitly ignored driver tests")
    for case in sorted(ignored):
        print(case)
    print("::endgroup::", flush=True)
    return sorted(all_cases - ignored)


def run_driver_case(harness, env, case, *, cwd=DRIVER_DIR):
    command = [harness, "--exact", case, "--test-threads=1"]
    timeout = 720 if case in MULTI_BUILD_DEV_CASES else 300
    if setup := PLACE_CASE_SETUP_SECONDS.get(case):
        timeout += setup
        env = dict(env, RUST_TEST_NOCAPTURE="1")
    with tempfile.TemporaryFile(mode="w+t", encoding="utf-8", errors="replace") as log:
        with subprocess.Popen(command, cwd=cwd, env=env, stdout=log,
                              stderr=subprocess.STDOUT, start_new_session=True) as process:
            try:
                status = process.wait(timeout=timeout)
            except subprocess.TimeoutExpired:
                # A compiler worker can still be writing when its law times out.
                with suppress(ProcessLookupError):
                    os.killpg(process.pid, signal.SIGKILL)
                process.wait()
                status = "timeout"
        log.seek(0)
        output = log.read()
    if status == 0 and one_pass(output):
        return None
    return f"{case} (exit {status})\n{output}"


def run_driver(source, inputs, shard=0, shards=1):
    source = source.resolve()
    inputs = inputs.resolve()
    kit = inputs / "kit"
    (kit / "manifest.json").resolve(strict=True)
    scripted_record = (source / "scripted_record").resolve(strict=True)
    node = shutil.which("node")
    if node is None:
        raise SystemExit("The place starter law requires Node")
    env = dict(os.environ, HIRSEL_JOBS="1", HIRSEL_LINK_KIT=str(kit),
               HIRSEL_DEV_TEST_DRIVER=str(source / "compiler"),
               HIRSEL_PACKAGE_FAULT_COMPILER=str(source / "fault-compiler"),
               HIRSEL_RESOLVER_FAULT_COMPILER=str(source / "fault-compiler"),
               HIRSEL_REQUEST_TEST_HARNESS=str(source / "cli"),
               HIRSEL_PACK_HOST_TEST_HELPER=str(source / "pack_host"),
               HIRSEL_CORE_RT_SCRIPTED_RECORD_ARCHIVE=str(scripted_record),
               HIRSEL_STORE_RETAIN=str((source / "store-retain").resolve(strict=True)),
               HIRSEL_PLACE_TEST_NODE=node,
               HIRSEL_TEST_SUPERVISOR=str((source / "supervisor").resolve(strict=True)),
               HIRSEL_PLACE_TEST_HOST=str((source / "platform-host").resolve(strict=True)),
               HIRSEL_FLEET_TEST_CONTROL=str((source / "fleet_control").resolve(strict=True)),
               HIRSEL_FLEET_TEST_JANITOR=str((source / "fleet_janitor").resolve(strict=True)),
               HIRSEL_PLACE_TEST_PACKAGES=str((inputs / "place-packages").resolve(strict=True)),
               # build-driver stages the installations and dev caches once for every shard.
               HIRSEL_PLACE_TEST_INSTALL=str((source / "place-install").resolve(strict=True)),
               HIRSEL_DEV_TEST_CACHE=str((source / "dev-cache").resolve(strict=True)),
               HIRSEL_PLACE_FAULT_INSTALL=str((source / "fault-install").resolve(strict=True)),
               HIRSEL_DEV_FAULT_CACHE=str((source / "fault-dev-cache").resolve(strict=True)),
               HIRSEL_DEV_FAULT_RUNTIME=str((source / "fault-runtime.a").resolve(strict=True)))
    for variable, name in DRIVER_RUNTIMES.items():
        env[variable] = str((inputs / f"{name}.a").resolve(strict=True))
    if jit := probe_darwin_jit():
        print(describe_jit(jit), flush=True)
    checks = ROOT / "crates/hirsel-check-tests"
    harnesses = {
        "harness": DRIVER_DIR,
        "cli": CLI_DIR,
        "launcher": CLI_DIR.with_name("hirsel-cli-launcher"),
        "operator": CLI_DIR.with_name("hirsel-cli-operator"),
        "package": CLI_DIR.with_name("hirsel-cli-package"),
        "grammar": ARGS_DIR,
        "runner": RUNNER_DIR,
        "command": COMMAND_DIR,
        "record": COMMAND_DIR,
        "native": COMMAND_DIR,
        "check": checks,
        "link": checks,
    }
    ordinary_cases = [
        (case, source / harness, cwd)
        for harness, cwd in harnesses.items()
        for case in driver_cases(source / harness, env, cwd=cwd)
    ]
    fault_cases = set(driver_cases(source / "fault-cli", env, cwd=CLI_DIR))
    if missing := FAULT_DEV_CASES - fault_cases:
        raise SystemExit(f"Fault dev laws missing from the Mac harness: {sorted(missing)}")
    resolver = source / "fault-resolver"
    if FAULT_RESOLVER_CASE not in driver_cases(resolver, env, cwd=COMMAND_DIR):
        raise SystemExit(f"Resolver law missing from the Mac harness: {FAULT_RESOLVER_CASE}")
    all_cases = sorted(ordinary_cases
                       + [(case, source / "fault-cli", CLI_DIR) for case in FAULT_DEV_CASES]
                       + [(FAULT_RESOLVER_CASE, resolver, COMMAND_DIR)])
    cases = all_cases[shard::shards]
    if not cases:
        raise SystemExit(f"Empty shard {shard} of {shards} for {len(all_cases)} driver cases")
    failures = 0
    # Some tests launch the driver or mutate process state. Give each
    # case its own harness and keep APFS contention below the host CPU count.
    with ThreadPoolExecutor(max_workers=DRIVER_WORKERS) as pool:
        jobs = {
            pool.submit(run_driver_case, executable, env, case, cwd=cwd): case
            for case, executable, cwd in cases
        }
        for job in as_completed(jobs):
            case = jobs[job]
            failure = job.result()
            if failure:
                failures += 1
                print(f"FAIL {failure}", flush=True)
                if note := loader_refusal(failure, jit):
                    print(f"JIT {case}: {note}", flush=True)
            else:
                print(f"PASS {case}", flush=True)
    print(f"{len(cases) - failures}/{len(cases)} default driver tests passed "
          f"(shard {shard + 1}/{shards}, inventory {len(all_cases)}).")
    if shard != 0:
        return bool(failures)
    failure = run_driver_case(source / "compiler_identity", env, COMPILER_IDENTITY_LAW, cwd=CLI_DIR.with_name("hirsel-cli-bin"))
    if failure:
        print(f"FAIL {failure}", flush=True)
    else:
        print(f"PASS {COMPILER_IDENTITY_LAW}", flush=True)
    return bool(failures or failure)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("build", "run", "export-release-zstd", "check-release-zstd", "export-driver-inputs", "export-mapped-srcs",
                                            "export-supervisor", "build-driver-part", "build-driver", "run-driver"))
    parser.add_argument("path", type=Path)
    parser.add_argument("inputs", type=Path, nargs="?")
    parser.add_argument("--release-runtimes", type=Path)
    parser.add_argument("--mapped-srcs", type=Path)
    parser.add_argument("--supervisor", type=Path)
    parser.add_argument("--part")
    parser.add_argument("--parts", type=Path)
    parser.add_argument("--fast", action="store_true")
    parser.add_argument("--shard", type=int, default=0)
    parser.add_argument("--shards", type=int, default=1)
    args = parser.parse_args()
    if (args.command in ("build-driver", "run-driver")) != (args.inputs is not None):
        parser.error("build-driver and run-driver require a driver inputs directory")
    choices = {"export-driver-inputs": ("packages", "runtimes"), "build-driver-part": DRIVER_PARTS}
    if args.part not in choices.get(args.command, (None,)):
        parser.error(f"Invalid or missing --part for {args.command}")
    if (args.parts is not None) != (args.command == "build-driver"):
        parser.error("build-driver requires --parts, and only it takes one")
    if args.release_runtimes is not None and args.part != "runtimes":
        parser.error("--release-runtimes requires export-driver-inputs --part runtimes")
    if args.mapped_srcs is not None and args.command not in ("build", "build-driver-part"):
        parser.error("--mapped-srcs requires build or build-driver-part")
    if args.supervisor is not None and args.command != "run":
        parser.error("--supervisor requires run")
    if args.fast and args.command not in ("build", "run"):
        parser.error("--fast requires build or run")
    if not 0 <= args.shard < args.shards:
        parser.error("shard must be in 0..shards")
    match args.command:
        case "build":
            build(args.path, FAST_SUITES if args.fast else SUITES, mapped_srcs_dir=args.mapped_srcs)
        case "run":
            return run(args.path, FAST_SUITES if args.fast else SUITES, supervisor_dir=args.supervisor)
        case "export-release-zstd":
            export_release_zstd(args.path)
        case "check-release-zstd":
            print(checked_release_archive(ROOT, args.path / RELEASE_ZSTD))
        case "export-driver-inputs":
            export_driver_inputs(args.path, args.part, args.release_runtimes)
        case "export-mapped-srcs":
            export_mapped_srcs(args.path)
        case "export-supervisor":
            export_supervisor(args.path)
        case "build-driver-part":
            build_driver_part(args.path, args.part, mapped_srcs_dir=args.mapped_srcs)
        case "build-driver":
            build_driver(args.path, args.inputs, args.parts)
        case "run-driver":
            return run_driver(args.path, args.inputs, args.shard, args.shards)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
