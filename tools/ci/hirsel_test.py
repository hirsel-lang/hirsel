#!/usr/bin/env python3
"""Run Hirsel package @test laws directly via a pinned `hirsel test`, without Buck or `.buck2`.

Reuses `hirsel`'s native store/test-cache and `core/tools/law_report.py` verdicts.
Records distinct producer identity (`rust-built` vs `rust-free`), preserves compile-time
refusals and per-test `TestRun` budgets/grants, maps failures to `known-reds.toml` `law:*`
labels, and refuses zero-selection or incomplete runs.
"""
from __future__ import annotations

import argparse
from contextlib import nullcontext
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import re
import signal
import stat
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(ROOT / "core/tools") not in sys.path:
    sys.path.insert(0, str(ROOT / "core/tools"))
if str(ROOT / "tools/ci") not in sys.path:
    sys.path.insert(0, str(ROOT / "tools/ci"))

import law_board
from law_report import Source, Terminal, read_test_report, render_timing
import runner_rest
import store_tests
import tiers

HEX64 = re.compile(r"^[0-9a-f]{64}$")
SHARD_SPEC = re.compile(r"^([1-9][0-9]*)/([1-9][0-9]*)$")
TEST_DEF = re.compile(r"^@test\s*\n(?:pub\s+)?fn\s+([a-z_][a-z0-9_]*)\s*\(", re.M)
MAX_U64 = (1 << 64) - 1
STORE_CRASH_SIM_DEF = "store@1/store/test_store_crash_sim"
RUNNER_GENERATION_FILES = (
    "runner_generation_laws.hirsel",
    "runner_generation_http_laws.hirsel",
)
RUNNER_APP_HTTP_FILTER = "runner@1/runner/app_http_"
RUNNER_FRONT_WATCH_DEF = "runner@1/runner/front_watch_verdict_freezes_delivered_frames"
RUNNER_APP_HTTP_SSE_DEF = "runner@1/runner/app_http_refuses_sse_handoff_over_budget"
RUNNER_OPERATE_BUDGETS_DEF = "runner@1/runner/operate_derived_budgets"
RUST_PRODUCER_MARKERS = (
    b"rustc version",
    b"hirsel_core_rt",
    b"__rust_alloc",
    b"libstd-",
    b"_Unwind_Resume",
)
STORE_S1_BACKENDS = ("cranelift", "llvm", "llvm-release")
RUNNER_FRONT_PR = ("h2", "h3", "route", "edge", "edge-idle", "fairness", "row", "h3-early")
RUNNER_FRONT_ALL = (*runner_rest.FRONT_FILES, "edge-idle")
SHUTDOWN_SIGNALS = (signal.SIGTERM, signal.SIGINT)


class Refused(ValueError):
    """Raised when inputs, pins, producer identity, or test selection fail closed."""


@dataclass(frozen=True)
class SuiteSpec:
    name: str
    package: str
    backend: str
    shard: tuple[int, int] | None = None
    exact: tuple[str, ...] = ()
    filters: tuple[str, ...] = ()
    require_places_harness: bool = False
    jobs: int | None = None
    seed: int | None = None
    laws: bool = False
    repeat: int = 1
    check_crash_sim_trace: bool = False
    force_rerun: bool = False


def sha256_file(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def parse_shard(spec: str) -> tuple[int, int]:
    match = SHARD_SPEC.fullmatch(spec)
    if not match:
        raise argparse.ArgumentTypeError(f"invalid shard {spec!r}: expected I/N with 1 <= I <= N")
    index, total = int(match[1]), int(match[2])
    if index > total:
        raise argparse.ArgumentTypeError(f"invalid shard {spec!r}: index {index} exceeds {total}")
    return index, total


def _checked_executable(path: Path, role: str) -> Path:
    if path.is_symlink() or not path.is_file():
        raise Refused(f"{role} missing or symlinked: {path}")
    info = path.stat()
    if not stat.S_ISREG(info.st_mode) or not os.access(path, os.X_OK):
        raise Refused(f"{role} is not an executable regular file: {path}")
    return path


def _detect_rust_markers(path: Path) -> list[str]:
    found = []
    head = b""
    tail = b""
    max_len = max(len(m) for m in RUST_PRODUCER_MARKERS)
    with path.open("rb") as stream:
        first = stream.read(4)
        if first != b"\x7fELF":
            raise Refused(f"producer is not an ELF executable: {path}")
        head = first
        stream.seek(0)
        remaining = set(RUST_PRODUCER_MARKERS)
        while remaining and (chunk := stream.read(1 << 20)):
            buf = tail + chunk
            for marker in list(remaining):
                if marker in buf:
                    found.append(marker.decode("ascii"))
                    remaining.remove(marker)
            tail = buf[-(max_len - 1):] if max_len > 1 else b""
    del head
    return sorted(found)


def inspect_producer(
    binary: Path,
    *,
    expected_sha256: str | None = None,
    expect_producer: str | None = None,
    require_places_harness: bool = False,
) -> dict:
    """Verify the pinned `hirsel` binary and classify `rust-built` vs `rust-free`."""
    binary = _checked_executable(binary.absolute(), "hirsel producer")
    digest = sha256_file(binary)
    if expected_sha256 is not None:
        if not HEX64.fullmatch(expected_sha256):
            raise Refused(f"invalid --hirsel-sha256: {expected_sha256!r}")
        if digest != expected_sha256:
            raise Refused(f"hirsel producer sha256 mismatch: expected {expected_sha256}, got {digest}")

    harness = binary.parent / "libexec/hirsel/places_harness"
    harness_sha256 = None
    if harness.exists() or harness.is_symlink():
        harness_sha256 = sha256_file(_checked_executable(harness, "places_harness"))
    elif require_places_harness:
        raise Refused(f"places_harness missing from pinned hirsel prefix: {harness}")

    markers = _detect_rust_markers(binary)
    elf_kind = "rust-built" if markers else "rust-free"

    proc = subprocess.run([str(binary), "version", "--json"], capture_output=True, text=True, check=False)
    if proc.returncode != 0:
        raise Refused(f"hirsel version --json failed (exit {proc.returncode}): {proc.stderr.strip()}")
    try:
        envelope = json.loads(proc.stdout)
        info = envelope["result"] if isinstance(envelope, dict) and envelope.get("v") == 2 else envelope
        if not isinstance(info, dict):
            raise ValueError("version payload is not an object")
    except (ValueError, KeyError, TypeError) as error:
        raise Refused(f"invalid hirsel version --json output: {error}") from None

    declared_kind = info.get("producer_kind") or info.get("producer")
    if declared_kind is not None:
        if declared_kind not in ("rust-built", "rust-free"):
            raise Refused(f"unknown declared producer_kind {declared_kind!r}")
        if declared_kind != elf_kind:
            raise Refused(
                f"producer identity conflict: binary claims {declared_kind!r} but ELF markers classify {elf_kind!r}"
            )
    if expect_producer is not None and elf_kind != expect_producer:
        raise Refused(f"producer kind mismatch: expected {expect_producer!r}, got {elf_kind!r}")

    return {
        "kind": elf_kind,
        "binary": str(binary),
        "sha256": digest,
        "compiler_id": info.get("compiler"),
        "version": info.get("version"),
        "commit": info.get("commit"),
        "target": info.get("target"),
        "toolchain_sha256": info.get("toolchain_sha256"),
        "places_harness_sha256": harness_sha256,
        "rust_markers_found": markers,
    }


def _runner_file_laws(root: Path, files: tuple[str, ...]) -> tuple[str, ...]:
    names: list[str] = []
    for filename in files:
        source = (root / "core/programs/runner" / filename).read_text(encoding="utf-8")
        found = [f"runner@1/runner/{name}" for name in TEST_DEF.findall(source)]
        if not found:
            raise Refused(f"core/programs/runner/{filename} declares no @test")
        names.extend(found)
    return tuple(names)


def _extract_crash_sim_trace(row: dict) -> tuple[str, str]:
    witnessed = [
        label
        for law in row.get("laws") or ()
        if isinstance(law, dict) and law.get("callee") == "sometimes"
        for label, count in (law.get("witnessed") or {}).items()
        if count == 1
    ]
    traces = [label for label in witnessed if label.startswith("crash sim trace world=")]
    faults = [
        label.removeprefix("crash sim reached fault ")
        for label in witnessed
        if label.startswith("crash sim reached fault ")
    ]
    if len(traces) != 1 or len(faults) != 1:
        raise ValueError(
            f"expected one crash sim trace and one reached fault, got {len(traces)} trace(s) and {len(faults)} fault(s)"
        )
    return traces[0], faults[0]


def resolve_suite(root: Path, name: str) -> SuiteSpec:
    """Resolve one declarative CI suite name into package, backend and selection."""
    direct = {
        "store-s1-llvm-release-smoke": SuiteSpec(
            name, "core/programs/store", "llvm-release", exact=tuple(store_tests.RELEASE_SMOKE),
        ),
        "store-crash-cranelift": SuiteSpec(
            name, "core/programs/store-crash", "cranelift", require_places_harness=True,
        ),
        "store-crash-sim": SuiteSpec(
            name, "core/programs/store", "cranelift", exact=(STORE_CRASH_SIM_DEF,),
            seed=0, laws=True, repeat=2, check_crash_sim_trace=True, force_rerun=True,
        ),
        "runner-cranelift": SuiteSpec(
            name, "core/programs/runner", "cranelift", require_places_harness=True, jobs=2,
        ),
        "runner-app-http-cranelift": SuiteSpec(
            name, "core/programs/runner", "cranelift", filters=(RUNNER_APP_HTTP_FILTER,),
            require_places_harness=True, jobs=2,
        ),
        "runner-front-watch-cranelift": SuiteSpec(
            name, "core/programs/runner", "cranelift", exact=(RUNNER_FRONT_WATCH_DEF,), require_places_harness=True,
        ),
        "runner-app-http-sse-llvm-release": SuiteSpec(
            name, "core/programs/runner", "llvm-release", exact=(RUNNER_APP_HTTP_SSE_DEF,), require_places_harness=True,
        ),
        "runner-operate-budgets-llvm-release": SuiteSpec(
            name, "core/programs/runner", "llvm-release", exact=(RUNNER_OPERATE_BUDGETS_DEF,), require_places_harness=True,
        ),
    }
    if name in direct:
        return direct[name]
    if name == "runner-generation-cranelift":
        return SuiteSpec(
            name, "core/programs/runner", "cranelift",
            exact=_runner_file_laws(root, RUNNER_GENERATION_FILES), require_places_harness=True, jobs=2,
        )
    for backend in STORE_S1_BACKENDS:
        prefix = f"store-s1-{backend}-"
        if name.startswith(prefix):
            tail = name.removeprefix(prefix)
            if tail.isdigit() and 1 <= int(tail) <= store_tests.S1_NATIVE_SHARDS:
                return SuiteSpec(
                    name=name,
                    package="core/programs/store",
                    backend=backend,
                    shard=(int(tail), store_tests.S1_NATIVE_SHARDS),
                )
    if name.startswith("runner-front-"):
        rest = name.removeprefix("runner-front-")
        leaf, _, backend = rest.rpartition("-")
        if backend in ("cranelift", "direct") and leaf in RUNNER_FRONT_ALL:
            # Both native engines use the complete partition, including the separate idle law.
            selected = runner_rest.front_selection(root, "front-" + leaf, None, "cranelift")
            if not selected:
                raise Refused(f"suite {name!r} selected zero Front laws")
            return SuiteSpec(
                name=name,
                package="core/programs/runner",
                backend=backend,
                exact=tuple(f"runner@1/runner/{law}" for _, law in selected),
                require_places_harness=(leaf == "route"),
                jobs=2,
            )
    raise Refused(f"unknown CI suite {name!r}")


def resolve_suite_group(name: str, *, front_backend: str = "cranelift") -> tuple[str, ...]:
    front_all = tuple(f"runner-front-{leaf}-{front_backend}" for leaf in RUNNER_FRONT_ALL)
    store_cranelift = tuple(f"store-s1-cranelift-{i}" for i in range(1, store_tests.S1_NATIVE_SHARDS + 1))
    store_llvm = tuple(f"store-s1-llvm-{i}" for i in range(1, store_tests.S1_NATIVE_SHARDS + 1))
    store_release = tuple(f"store-s1-llvm-release-{i}" for i in range(1, store_tests.S1_NATIVE_SHARDS + 1))
    groups = {
        "runner-front-pr": tuple(f"runner-front-{leaf}-{front_backend}" for leaf in RUNNER_FRONT_PR),
        "runner-front-all": front_all,
        "store-s1-cranelift": store_cranelift,
        "store-s1-llvm": store_llvm,
        "store-s1-llvm-release": store_release,
        "store-s1-all": (*store_cranelift, *store_llvm, *store_release, "store-s1-llvm-release-smoke"),
        "store-crash-all": ("store-crash-cranelift", "store-crash-sim"),
        "store-runner-nightly": (
            *store_cranelift,
            *store_llvm,
            *store_release,
            "store-s1-llvm-release-smoke",
            "store-crash-cranelift",
            "store-crash-sim",
            *front_all,
            "runner-generation-cranelift",
            "runner-app-http-cranelift",
            "runner-app-http-sse-llvm-release",
            "runner-operate-budgets-llvm-release",
        ),
    }
    if name not in groups:
        raise Refused(f"unknown CI suite group {name!r}; expected one of {', '.join(sorted(groups))}")
    return groups[name]


def slice_part(items: tuple[str, ...], part: tuple[int, int]) -> tuple[str, ...]:
    index, total = part
    selected = items[index - 1 :: total]
    if not selected:
        raise Refused(f"zero-selection refused: part {index}/{total} of {len(items)} suites is empty")
    return selected


def _base_command(
    hirsel: Path,
    root: Path,
    package_dir: Path,
    *,
    backend: str,
    runtime: Path | None,
    locked: bool,
    source_libs: bool,
    package_store: Path | None,
    store_dir: Path | None,
    test_cache: Path | None,
    core_product: Path | None,
) -> list[str]:
    cli_backend = "llvm" if backend == "llvm-release" else backend
    cmd = [str(hirsel), "test", "--all", str(package_dir)]
    if (root / "core").is_dir():
        cmd += ["--libraries", str(root / "core")]
    if source_libs:
        cmd += ["--source-core", "--source-std"]
    cmd += ["--backend", cli_backend]
    if backend == "llvm-release":
        cmd.append("--release")
    if locked:
        cmd += ["--locked", "--offline"]
    if package_store is not None:
        cmd += ["--package-store", str(package_store)]
    if runtime is not None:
        cmd += ["--runtime", str(runtime)]
    if store_dir is not None:
        cmd += ["--store", str(store_dir)]
    if test_cache is not None:
        cmd += ["--test-cache", str(test_cache)]
    if core_product is not None:
        cmd += ["--core-product", str(core_product)]
    return cmd


def list_definitions(base_cmd: list[str], root: Path, env: dict[str, str], filters: tuple[str, ...] = ()) -> list[str]:
    cmd = [*base_cmd, "--list", "--json"]
    for item in filters:
        cmd += ["--filter", item]
    proc = subprocess.run(cmd, cwd=root, env=env, capture_output=True, text=True, check=False)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout).strip()[-2000:]
        raise Refused(f"hirsel test --all --list failed (exit {proc.returncode}): {detail}")
    try:
        envelope = json.loads(proc.stdout)
        body = envelope["result"] if isinstance(envelope, dict) and envelope.get("v") == 2 else envelope
        rows = body["tests"]
        defs = sorted({row["definition"] for row in rows})
    except (ValueError, KeyError, TypeError) as error:
        raise Refused(f"invalid hirsel test --all --list --json output: {error}") from None
    if not defs:
        raise Refused("zero-selection refused: hirsel test --all --list discovered 0 tests")
    return defs


def select_definitions(
    base_cmd: list[str],
    root: Path,
    env: dict[str, str],
    *,
    shard: tuple[int, int] | None,
    exact: tuple[str, ...],
    filters: tuple[str, ...],
) -> tuple[list[str], str]:
    if exact:
        ordered = sorted(dict.fromkeys(d.strip() for d in exact if d.strip()))
        if not ordered:
            raise Refused("zero-selection refused: --exact selection is empty")
        if shard is not None:
            index, total = shard
            selected = ordered[index - 1 :: total]
            if not selected:
                raise Refused(f"zero-selection refused: shard {index}/{total} of {len(ordered)} exact tests is empty")
            return selected, f"exact-shard:{index}/{total}"
        return ordered, "exact"

    discovered = list_definitions(base_cmd, root, env, filters=filters)
    if shard is not None:
        index, total = shard
        selected = discovered[index - 1 :: total]
        if not selected:
            raise Refused(f"zero-selection refused: shard {index}/{total} of {len(discovered)} tests is empty")
        return selected, f"shard:{index}/{total}"
    return discovered, "filter" if filters else "package"


def _package_prefix(definitions: list[str], package_rel: str) -> str:
    if definitions:
        head = definitions[0].split("/", 1)[0]
        if "@" in head:
            return head
        parts = definitions[0].split("/")
        for index, part in enumerate(parts):
            if "@" in part:
                return "/".join(parts[: index + 1])
    return f"{Path(package_rel).name}@1"


def _load_known_reds(path: Path | None) -> set[str]:
    if path is None or not path.is_file():
        return set()
    reds, _ = tiers.load_baseline(path)
    return set(reds)


def run_selection(
    *,
    root: Path,
    hirsel: Path,
    producer: dict,
    package: str,
    backend: str,
    shard: tuple[int, int] | None = None,
    exact: tuple[str, ...] = (),
    filters: tuple[str, ...] = (),
    rerun: bool = False,
    locked: bool = True,
    source_libs: bool = True,
    runtime: Path | None = None,
    record_runtime: Path | None = None,
    package_store: Path | None = None,
    cache_dir: Path | None = None,
    store_dir: Path | None = None,
    test_cache: Path | None = None,
    core_product: Path | None = None,
    test_timeout: int = 300,
    jobs: int | None = None,
    seed: int | None = None,
    laws: bool = False,
    repeat: int = 1,
    check_crash_sim_trace: bool = False,
    known_reds_path: Path | None = None,
    allow_known_reds: bool = False,
    list_only: bool = False,
    suite_name: str | None = None,
) -> tuple[int, dict]:
    if repeat < 1:
        raise Refused(f"invalid repeat count {repeat!r}: expected >= 1")
    if seed is not None and not (0 <= seed <= MAX_U64):
        raise Refused(f"invalid seed {seed!r}: expected 0 <= seed <= {MAX_U64}")
    package_dir = Path(package)
    if not package_dir.is_absolute():
        package_dir = (root / package_dir).resolve()
    if not (package_dir / "hirsel.hcfg").is_file():
        raise Refused(f"package manifest missing: {package_dir / 'hirsel.hcfg'}")
    package_rel = package_dir.relative_to(root).as_posix() if package_dir.is_relative_to(root) else str(package_dir)

    if package_store is None and locked and (root / "core/vendor").is_dir():
        package_store = root / "core/vendor"

    env = dict(os.environ)
    if cache_dir is not None:
        env["HIRSEL_CACHE_DIR"] = str(cache_dir.resolve())

    cwd = root
    if backend == "direct":
        if any((runtime, record_runtime, store_dir, test_cache, core_product)):
            raise Refused("Direct uses the staged runtime and cache. Use --cache-dir for its cache.")
        cwd = package_dir.parent if (package_dir.parent / "hirsel.hcfg").is_file() else package_dir
        base_cmd = [str(hirsel), "test", str(package_dir.relative_to(cwd)), "--all", "--backend", "direct"]
        if locked:
            base_cmd.append("--frozen")
        if package_store:
            base_cmd += ["--package-store", os.path.relpath(package_store.resolve(), cwd)]
    else:
        effective_runtime = record_runtime if (laws and record_runtime is not None) else runtime
        base_cmd = _base_command(
            hirsel,
            root,
            package_dir,
            backend=backend,
            runtime=effective_runtime.resolve() if effective_runtime else None,
            locked=locked,
            source_libs=source_libs,
            package_store=package_store.resolve() if package_store else None,
            store_dir=store_dir.resolve() if store_dir else None,
            test_cache=test_cache.resolve() if test_cache else None,
            core_product=core_product.resolve() if core_product else None,
        )

    selected, selection_mode = select_definitions(
        base_cmd, cwd, env, shard=shard, exact=exact, filters=filters
    )
    if list_only:
        receipt = {
            "schema": "hirsel-ci-test/1",
            "suite": suite_name,
            "producer": producer,
            "package": package_rel,
            "backend": backend,
            "release": backend == "llvm-release",
            "selection_mode": selection_mode,
            "selected_count": len(selected),
            "selected_definitions": selected,
        }
        return 0, receipt

    run_cmd = [*base_cmd, "--json"]
    if test_timeout > 0:
        run_cmd += ["--test-timeout", str(test_timeout)]
    if jobs is not None:
        run_cmd += ["-j", str(jobs)]
    if rerun:
        run_cmd.append("--rerun")
    if seed is not None:
        run_cmd += ["--seed", str(seed)]
    if laws and backend != "direct":
        run_cmd.append("--laws")
    if selection_mode != "package":
        for definition in selected:
            run_cmd += ["--exact", definition]

    pkg_prefix = _package_prefix(selected, package_rel)
    problems: list[str] = []
    failed_labels_set: set[str] = set()
    failure_details: dict[str, str] = {}
    executed_defs_set: set[str] = set()
    cached_defs_set: set[str] = set()
    refusal_defs_set: set[str] = set()
    total_wall_ns = 0
    total_reported_bodies = 0
    total_executed = 0
    total_cached = 0
    total_passed_bodies = 0
    total_failed_bodies = 0
    total_refusal_passed = 0
    total_refusal_failed = 0
    cli_exit = 0
    stderr_tail = ""
    first_trace: str | None = None
    first_fault: str | None = None

    for iteration in range(1, repeat + 1):
        prefix = f"run {iteration}/{repeat}: " if repeat > 1 else ""
        with law_board.package_environment(suite_name or Path(package_rel).name) as pkg_env, \
                tempfile.TemporaryDirectory(prefix="hirsel-ci-report-") as report_dir:
            run_env = pkg_env | env
            report_file = Path(report_dir) / "report.jsonl"
            stderr_file = Path(report_dir) / "stderr.log"
            report_file.write_bytes(b"")
            if backend != "direct":
                run_env["HIRSEL_LAW_REPORT"] = str(report_file)
            started = time.monotonic_ns()
            with stderr_file.open("w", encoding="utf-8") as log, (
                report_file.open("w", encoding="utf-8") if backend == "direct" else nullcontext(log)
            ) as output:
                proc = subprocess.run(run_cmd, cwd=cwd, env=run_env, stdout=output, stderr=log, check=False)
            wall_ns = time.monotonic_ns() - started
            total_wall_ns += wall_ns
            iter_stderr_tail = stderr_file.read_text(encoding="utf-8", errors="replace")[-4000:]
            if proc.returncode != 0 and cli_exit == 0:
                cli_exit = proc.returncode
                stderr_tail = iter_stderr_tail
            elif not stderr_tail and iter_stderr_tail:
                stderr_tail = iter_stderr_tail

            parse_error = None
            evidence = None
            try:
                evidence = read_test_report(report_file)
            except ValueError as error:
                parse_error = str(error)

        if evidence is not None:
            render_timing(evidence, wall_ns)

        iter_problems: list[str] = []
        if parse_error:
            iter_problems.append(f"{prefix}invalid test report: {parse_error}")
        elif evidence is None or not evidence.report:
            iter_problems.append(f"{prefix}test report incomplete (missing final v2 envelope)")

        tests = evidence.tests if evidence and evidence.report else []
        refusals = [row for row in tests if row.row.get("refusal") is True]
        bodies = [row for row in tests if row.row.get("refusal") is not True]

        if not iter_problems and not bodies:
            iter_problems.append(f"{prefix}zero-selection refused: 0 test bodies reported")

        body_defs = [row.definition for row in bodies]
        if not iter_problems and len(body_defs) != len(set(body_defs)):
            iter_problems.append(f"{prefix}duplicate test body definitions reported")
        if not iter_problems and sorted(set(body_defs)) != sorted(selected):
            missing = sorted(set(selected) - set(body_defs))
            extra = sorted(set(body_defs) - set(selected))
            iter_problems.append(f"{prefix}selection mismatch (missing={missing[:5]}, extra={extra[:5]})")

        if not iter_problems and rerun:
            cached_bodies = sorted(row.definition for row in bodies if not row.ran_body and row.terminal is Terminal.CACHED)
            if cached_bodies:
                iter_problems.append(f"{prefix}--rerun returned cached verdict(s): {cached_bodies[:5]}")

        if not iter_problems and seed is not None:
            wrong_seed = [
                f"{row.definition}={row.row.get('seed')!r}"
                for row in bodies
                if row.row.get("seed") != seed
            ]
            if wrong_seed:
                iter_problems.append(f"{prefix}seed mismatch (expected {seed}): {wrong_seed[:5]}")

        iter_failed = False
        for row in bodies:
            if row.terminal is Terminal.PASSED:
                continue
            if row.terminal is Terminal.CACHED and not rerun:
                continue
            iter_failed = True
            label = row.definition if row.definition.startswith(f"{pkg_prefix}/") else f"{pkg_prefix}/{row.definition}"
            key = f"law:{label}"
            failed_labels_set.add(key)
            failure_details[key] = row.describe()
        for row in refusals:
            if row.terminal is not Terminal.PASSED:
                iter_failed = True
                label = row.definition if row.definition.startswith(f"{pkg_prefix}/") else f"{pkg_prefix}/{row.definition}"
                key = f"law:{label}"
                failed_labels_set.add(key)
                failure_details[key] = row.describe()

        if check_crash_sim_trace and not iter_problems and not iter_failed and proc.returncode == 0:
            if len(bodies) != 1:
                iter_problems.append(f"{prefix}expected 1 crash sim body, got {len(bodies)}")
            else:
                try:
                    trace, fault = _extract_crash_sim_trace(bodies[0].row)
                except ValueError as error:
                    iter_problems.append(f"{prefix}{error}")
                else:
                    if first_trace is None:
                        first_trace, first_fault = trace, fault
                    elif (trace, fault) != (first_trace, first_fault):
                        iter_problems.append(
                            f"{prefix}nondeterministic crash sim trace: "
                            f"run 1=({first_trace!r}, {first_fault!r}) vs run {iteration}=({trace!r}, {fault!r})"
                        )

        problems.extend(iter_problems)
        iter_executed = [row.definition for row in bodies if row.ran_body]
        iter_cached = [row.definition for row in bodies if row.source is Source.CACHED]
        iter_passed = sum(
            row.terminal is Terminal.PASSED or (row.terminal is Terminal.CACHED and not rerun)
            for row in bodies
        )
        iter_refusal_passed = sum(row.terminal is Terminal.PASSED for row in refusals)

        executed_defs_set.update(iter_executed)
        cached_defs_set.update(iter_cached)
        refusal_defs_set.update(row.definition for row in refusals)
        total_reported_bodies += len(bodies)
        total_executed += len(iter_executed)
        total_cached += len(iter_cached)
        total_passed_bodies += iter_passed
        total_failed_bodies += len(bodies) - iter_passed
        total_refusal_passed += iter_refusal_passed
        total_refusal_failed += len(refusals) - iter_refusal_passed

    failed_labels = sorted(failed_labels_set)
    if (problems or cli_exit != 0) and not failed_labels:
        failed_labels.append(f"law:{pkg_prefix}:infra")

    known_reds = _load_known_reds(known_reds_path)
    known_red_labels = sorted(label for label in failed_labels if label in known_reds)
    new_red_labels = sorted(label for label in failed_labels if label not in known_reds)

    if problems:
        exit_code = 1
    elif failed_labels:
        exit_code = 0 if (allow_known_reds and not new_red_labels) else 1
    elif cli_exit != 0:
        exit_code = cli_exit
    else:
        exit_code = 0

    receipt = {
        "schema": "hirsel-ci-test/1",
        "suite": suite_name,
        "producer": producer,
        "package": package_rel,
        "backend": backend,
        "release": backend == "llvm-release",
        "selection_mode": selection_mode,
        "rerun": rerun,
        "cli_exit": cli_exit,
        "exit_code": exit_code,
        "wall_ms": round(total_wall_ns / 1_000_000.0, 2),
        "counts": {
            "selected": len(selected) * repeat,
            "reported_bodies": total_reported_bodies,
            "executed": total_executed,
            "cached": total_cached,
            "passed": total_passed_bodies,
            "failed": total_failed_bodies,
            "refusal_passed": total_refusal_passed,
            "refusal_failed": total_refusal_failed,
        },
        "selected_definitions": selected,
        "executed_definitions": sorted(executed_defs_set),
        "refusal_definitions": sorted(refusal_defs_set),
        "failed_labels": failed_labels,
        "failure_details": failure_details,
        "known_red_labels": known_red_labels,
        "new_red_labels": new_red_labels,
        "problems": problems,
    }
    if seed is not None:
        receipt["seed"] = seed
    if laws:
        receipt["laws"] = True
    if repeat > 1:
        receipt["repeat"] = repeat
    if first_trace is not None:
        receipt["crash_sim_trace"] = first_trace
        receipt["crash_sim_reached_fault"] = first_fault
    if exit_code != 0 and stderr_tail:
        receipt["stderr_tail"] = stderr_tail
    return exit_code, receipt


def _print_summary(receipt: dict) -> None:
    prod = receipt["producer"]
    name = receipt.get("suite") or f"{receipt['package']} ({receipt['backend']})"
    if "counts" not in receipt:
        print(
            f"hirsel-test: {name} LIST {receipt['selected_count']} tests "
            f"[producer={prod['kind']} sha256={prod['sha256'][:12]}]",
            flush=True,
        )
        return
    c = receipt["counts"]
    status = "PASS" if receipt["exit_code"] == 0 else "FAIL"
    print(
        f"hirsel-test: {name} {status} "
        f"bodies={c['passed']}/{c['selected']} (executed={c['executed']}, cached={c['cached']}, failed={c['failed']}) "
        f"refusals={c['refusal_passed']}/{c['refusal_passed'] + c['refusal_failed']} "
        f"wall={receipt['wall_ms']}ms "
        f"[producer={prod['kind']} sha256={prod['sha256'][:12]} compiler={str(prod.get('compiler_id') or 'none')[:12]}]",
        flush=True,
    )
    details = receipt.get("failure_details") or {}
    for problem in receipt["problems"]:
        print(f"  problem: {problem}", file=sys.stderr, flush=True)
    for label in receipt["new_red_labels"]:
        detail = details.get(label)
        suffix = f" — {detail}" if detail and detail != label.removeprefix("law:") else ""
        print(f"  new-red: {label}{suffix}", file=sys.stderr, flush=True)
    for label in receipt["known_red_labels"]:
        print(f"  known-red: {label}", flush=True)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--hirsel", type=Path, default=os.environ.get("HIRSEL_PINNED_BIN"),
                        help="Pinned hirsel executable (or set HIRSEL_PINNED_BIN)")
    parser.add_argument("--hirsel-sha256", help="Expected 64-hex SHA-256 of --hirsel")
    parser.add_argument("--expect-producer", choices=("rust-built", "rust-free"))
    parser.add_argument("--require-places-harness", action="store_true")
    parser.add_argument("--runtime", type=Path, default=None)
    parser.add_argument("--record-runtime", type=Path, default=os.environ.get("HIRSEL_CORE_RT_RECORD_ARCHIVE") or None)

    target = parser.add_mutually_exclusive_group(required=True)
    target.add_argument("--package", help="Package directory (e.g. core/programs/store)")
    target.add_argument("--suite", action="append", help="Declarative CI suite name (repeatable)")
    target.add_argument("--suite-group", help="Declarative CI suite group (e.g. runner-front-pr)")

    parser.add_argument("--backend", choices=("cranelift", "llvm", "llvm-release", "direct"), default="cranelift")
    parser.add_argument("--shard", type=parse_shard, metavar="I/N")
    parser.add_argument("--part", type=parse_shard, metavar="I/N", help="1-based slice I/N of --suite-group")
    parser.add_argument("--exact", action="append", default=[])
    parser.add_argument("--exact-file", type=Path)
    parser.add_argument("--filter", action="append", default=[])
    parser.add_argument("--seed", type=int, default=None)
    parser.add_argument("--laws", action="store_true")
    parser.add_argument("--rerun", action="store_true")
    parser.add_argument("--no-locked", action="store_true")
    parser.add_argument("--no-source-libs", action="store_true")
    parser.add_argument("--package-store", type=Path)
    parser.add_argument("--cache-dir", type=Path)
    parser.add_argument("--store", type=Path)
    parser.add_argument("--test-cache", type=Path)
    parser.add_argument("--core-product", type=Path)
    parser.add_argument("--test-timeout", type=int, default=300)
    parser.add_argument("-j", "--jobs", type=int, default=None)
    parser.add_argument("--known-reds", type=Path, default=None)
    parser.add_argument("--allow-known-reds", action="store_true")
    parser.add_argument("--report", type=Path)
    parser.add_argument("--labels", type=Path)
    parser.add_argument("--bodies", type=Path)
    parser.add_argument("--list-only", action="store_true")
    return parser.parse_args(argv)


def _exit_on_signal(signum, _frame):
    raise SystemExit(128 + signum)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv)
    if args.hirsel is None:
        print("hirsel-test: --hirsel (or HIRSEL_PINNED_BIN) is required", file=sys.stderr)
        return 2
    root = args.root.resolve()
    known_reds = args.known_reds if args.known_reds is not None else (root / "tools/ci/known-reds.toml")

    try:
        if args.package is not None:
            if args.part is not None:
                raise Refused("--part is only valid with --suite-group")
            exact = list(args.exact)
            if args.exact_file is not None:
                lines = [line.strip() for line in args.exact_file.read_text(encoding="utf-8").splitlines()
                         if line.strip() and not line.lstrip().startswith("#")]
                if not lines:
                    raise Refused(f"zero-selection refused: {args.exact_file} is empty")
                exact.extend(lines)
            specs = [SuiteSpec(
                name=f"{args.package}:{args.backend}",
                package=args.package,
                backend=args.backend,
                shard=args.shard,
                exact=tuple(exact),
                require_places_harness=args.require_places_harness,
                jobs=args.jobs,
            )]
        else:
            if args.exact or args.exact_file or args.filter or args.shard:
                raise Refused("--suite / --suite-group cannot be combined with --exact, --filter or --shard")
            if args.part is not None and not args.suite_group:
                raise Refused("--part requires --suite-group")
            front_backend = "direct" if args.backend == "direct" else "cranelift"
            names = (resolve_suite_group(args.suite_group, front_backend=front_backend)
                     if args.suite_group else tuple(args.suite))
            if args.part is not None:
                names = slice_part(names, args.part)
            specs = [resolve_suite(root, name) for name in names]

        need_harness = args.require_places_harness or any(spec.require_places_harness for spec in specs)
        producer = inspect_producer(
            Path(args.hirsel),
            expected_sha256=args.hirsel_sha256,
            expect_producer=args.expect_producer,
            require_places_harness=need_harness,
        )
        print(
            f"hirsel-test: producer={producer['kind']} sha256={producer['sha256'][:12]} "
            f"compiler={str(producer.get('compiler_id') or 'none')[:12]} "
            f"version={producer.get('version') or 'unknown'} "
            f"places_harness={str(producer.get('places_harness_sha256') or 'none')[:12]}",
            flush=True,
        )

        receipts = []
        overall_rc = 0
        all_labels: list[str] = []
        total_bodies = 0
        for spec in specs:
            rc, receipt = run_selection(
                root=root,
                hirsel=Path(producer["binary"]),
                producer=producer,
                package=spec.package,
                backend=spec.backend,
                shard=spec.shard,
                exact=spec.exact,
                filters=tuple(args.filter) if args.filter else spec.filters,
                rerun=args.rerun or spec.force_rerun,
                locked=not args.no_locked,
                source_libs=not args.no_source_libs,
                runtime=args.runtime,
                record_runtime=Path(args.record_runtime) if args.record_runtime else None,
                package_store=args.package_store,
                cache_dir=args.cache_dir,
                store_dir=args.store,
                test_cache=args.test_cache,
                core_product=args.core_product,
                test_timeout=args.test_timeout,
                jobs=args.jobs if args.jobs is not None else spec.jobs,
                seed=args.seed if args.seed is not None else spec.seed,
                laws=args.laws or spec.laws,
                repeat=spec.repeat,
                check_crash_sim_trace=spec.check_crash_sim_trace,
                known_reds_path=known_reds,
                allow_known_reds=args.allow_known_reds,
                list_only=args.list_only,
                suite_name=spec.name if (args.suite or args.suite_group) else None,
            )
            _print_summary(receipt)
            if args.list_only:
                for definition in receipt["selected_definitions"]:
                    print(definition)
            receipts.append(receipt)
            overall_rc = overall_rc or rc
            all_labels.extend(receipt.get("failed_labels", ()))
            total_bodies += receipt.get("counts", {}).get("executed", 0)

        payload = receipts[0] if len(receipts) == 1 else {
            "schema": "hirsel-ci-test-batch/1",
            "producer": producer,
            "exit_code": overall_rc,
            "runs": receipts,
        }
        if args.report is not None:
            args.report.parent.mkdir(parents=True, exist_ok=True)
            args.report.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        if args.labels is not None:
            args.labels.parent.mkdir(parents=True, exist_ok=True)
            args.labels.write_text(json.dumps(sorted(set(all_labels)), indent=1) + "\n", encoding="utf-8")
        if args.bodies is not None:
            args.bodies.parent.mkdir(parents=True, exist_ok=True)
            args.bodies.write_text(f"{total_bodies}\n", encoding="utf-8")
        return overall_rc
    except (Refused, OSError, ValueError) as error:
        print(f"hirsel-test: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    for sig in SHUTDOWN_SIGNALS:
        signal.signal(sig, _exit_on_signal)
    raise SystemExit(main())
