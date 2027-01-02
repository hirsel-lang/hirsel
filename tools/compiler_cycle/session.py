"""Compiler self-rebuild checks from the pinned seed and an installed prefix."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
from typing import Any
import tempfile
import time

from tools.lib.hashutil import fetch_verified

from .errors import Refused
from .cache import ROOT, _read_regular_nofollow
from .seed import native_seed_pin, unpacked_seed

BWRAP = Path("/usr/bin/bwrap")


def _isolation() -> list[str]:
    if not BWRAP.is_file():
        raise Refused(f"bubblewrap unavailable at {BWRAP}")
    cmd = [
        str(BWRAP),
        "--unshare-all",
        "--clearenv",
        "--die-with-parent",
        "--new-session",
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--setenv",
        "LC_ALL",
        "C",
    ]
    for sys_path in ("/usr/lib", "/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(sys_path).exists():
            cmd.extend(["--ro-bind", sys_path, sys_path])
    return cmd


def _check_compared(receipt: dict) -> None:
    if (receipt.get("fixpoint") != "compared" or receipt.get("c2_eq_c3") is not True
            or not receipt["digest"] == receipt.get("c2_digest") == receipt.get("c3_digest")):
        raise Refused("the driver receipt does not establish C2 == C3")


def _empty_cache(work: Path) -> dict:
    cache = work / "cache"
    cache.mkdir(mode=0o700)
    return dict(os.environ, HIRSEL_CACHE_DIR=str(cache))


def _generation_sizes(pid: int, sizes: dict[str, int], seen: set[str],
                      seen_exes: set[tuple[int, int, int, int]] | None = None) -> None:
    """Add the size of each compiler generation that bootstrap `pid` is running, by digest."""
    try:
        children = Path(f"/proc/{pid}/task/{pid}/children").read_text().split()
    except OSError:
        return
    for child in children:
        if child in seen:
            continue
        try:
            if not Path(f"/proc/{child}/cmdline").read_bytes().startswith(b"hirsel-compiler\0"):
                continue
            exe_path = f"/proc/{child}/exe"
            if seen_exes is not None:
                st = os.stat(exe_path)
                if (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns) in seen_exes:
                    seen.add(child)
                    continue
            fd = os.open(exe_path, os.O_RDONLY | os.O_CLOEXEC)
            try:
                st = os.fstat(fd)
                exe_key = (st.st_dev, st.st_ino, st.st_size, st.st_mtime_ns)
                if seen_exes is not None and exe_key in seen_exes:
                    seen.add(child)
                    continue
                h = hashlib.sha256()
                total = 0
                while chunk := os.read(fd, 1 << 20):
                    total += len(chunk)
                    h.update(chunk)
                sizes[h.hexdigest()] = total
                if seen_exes is not None:
                    seen_exes.add(exe_key)
                seen.add(child)
            finally:
                os.close(fd)
        except OSError:
            pass  # The child ended first.


def _compare_generations(seed: Path, compiler: Path, env: dict) -> tuple[subprocess.CompletedProcess, dict[str, int]]:
    cmd = [str(seed), "self-host", "bootstrap-driver", "--fresh", "--compiler", str(compiler.relative_to(ROOT))]
    sizes, seen, seen_exes = {}, set(), set()
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        proc = subprocess.Popen(cmd, cwd=ROOT, env=env, stdout=out, stderr=err)
        while proc.poll() is None:
            _generation_sizes(proc.pid, sizes, seen, seen_exes)
            time.sleep(0.1)
        out.seek(0)
        err.seek(0)
        return subprocess.CompletedProcess(cmd, proc.returncode, out.read().decode(), err.read().decode()), sizes


def _seed_fixpoint(seed: Path, work: Path) -> dict:
    env = _empty_cache(work)
    proc, sizes = _compare_generations(seed, ROOT / "compiler", env)
    if proc.returncode:
        raise Refused(proc.stderr.strip() or f"native bootstrap failed ({proc.returncode})")
    receipt = json.loads(proc.stdout)
    _check_compared(receipt)
    if receipt["c1_digest"] not in sizes:
        raise Refused("C1 was never seen running, so its size is unknown")
    warm = subprocess.run([str(seed), "self-host", "bootstrap-driver"], cwd=ROOT, env=env, capture_output=True, text=True)
    if warm.returncode:
        raise Refused(f"the warm bootstrap failed: {warm.stderr.strip()}")
    reused = json.loads(warm.stdout)
    if reused["fixpoint"] != "reused" or reused["digest"] != receipt["digest"]:
        raise Refused(f"an unchanged compiler was not reused: {warm.stdout.strip()}")
    return {"c1_bytes": sizes[receipt["c1_digest"]], "c3_bytes": receipt["bytes"],
            **{key: receipt[key] for key in ("c1_digest", "c2_digest", "c3_digest", "elapsed_ms")},
            "warm_ms": reused["elapsed_ms"]}


def _aging_compiler(dest: Path) -> Path:
    """A compiler that reads one of its own literals as one more, so each generation differs from its parent."""
    shutil.copytree(ROOT / "compiler", dest)
    source = dest / "hirsel-compiler/check_number.hirsel"
    text = source.read_text()
    plain = " => Ok((ty, source.number.word(v))),"
    if text.count(plain) != 1:
        raise Refused(f"{source.name} no longer reads integer literals where the control changes them")
    source.write_text(text.replace(plain, " => Ok((ty, aged(source.number.word(v)))),")
                      + "\nfn aged(x: u64) -> u64 {\n    if x == 7130317 { 7130318 } else { x }\n}\n")
    return dest


def _different_c3(seed: Path, work: Path) -> dict:
    proc, _ = _compare_generations(seed, _aging_compiler(work / "compiler"), _empty_cache(work))
    found = re.search(r"no fixpoint: C2 ([0-9a-f]{64}) differs from C3 ([0-9a-f]{64})", proc.stderr)
    if proc.returncode == 0 or not found or found[1] == found[2]:
        raise Refused(f"a compiler whose C3 differs was not refused for it ({proc.returncode}): {proc.stderr.strip()}")
    return {"c2_digest": found[1], "c3_digest": found[2]}


def check_fixpoint() -> dict:
    """Prove with the pinned seed that this checkout's compiler rebuilds itself identically, and that a different C3 is refused."""
    _, pin = native_seed_pin()
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="fixpoint-") as held, ThreadPoolExecutor(2) as pool:
        work = Path(held)
        archive = work / "seed.tar.gz"
        fetch_verified(pin["url"], archive, sha256=pin["archive_sha256"])
        with unpacked_seed(archive, pin, scratch=work) as seed:
            for name in ("same", "different"):
                (work / name).mkdir()
            same = pool.submit(_seed_fixpoint, seed, work / "same")
            different = pool.submit(_different_c3, seed, work / "different")
            return {**same.result(), "refused_control": different.result()}


def _rebuild_from_prefix(prefix: Path, work: Path) -> dict:
    """Stage HEAD's sources where only they, an empty cache and the installed `prefix` exist."""
    source = work / "source"
    source.mkdir(parents=True)
    with subprocess.Popen(["git", "archive", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE) as git:
        with tarfile.open(fileobj=git.stdout, mode="r|") as files:
            files.extractall(source, filter="data")
    if git.returncode:
        raise Refused(f"git archive failed ({git.returncode})")
    cache = work / "cache"
    cache.mkdir(mode=0o700)
    jobs = os.environ.get("HIRSEL_MAX_JOBS")
    cmd = [*_isolation(), "--proc", "/proc", "--dev", "/dev", "--ro-bind", str(prefix), "/prefix",
           "--bind", str(source), "/source", "--bind", str(cache), "/cache", "--setenv", "HIRSEL_CACHE_DIR", "/cache",
           *(["--setenv", "HIRSEL_MAX_JOBS", jobs] if jobs else []), "--chdir", "/source", "--", "/prefix/hirsel", "self-host", "stage", "--fresh", "--out", "target/kit"]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"rebuild from the installed prefix failed: {proc.stderr.strip()}")
    receipt = json.loads(proc.stdout)
    if receipt["driver_fixpoint"] != "compared":
        raise Refused("the rebuild from the installed prefix did not compare C2 with C3")
    changed = subprocess.run(["git", f"--work-tree={source}", "diff", "--name-only", "HEAD"], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout.split()
    if changed:
        raise Refused("the installed prefix regenerates different sources: " + ", ".join(changed))
    return receipt


def check_prefix(prefix: Path) -> dict:
    """Prove that the kit at `prefix` rebuilds its own compiler alone, and that one reaching outside itself cannot."""
    installed = json.loads(_read_regular_nofollow(prefix / "record.json"))["driver_digest"]
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="prefix-") as held:
        work = Path(held)
        reaching = work / "reaching"
        reaching.mkdir()
        (reaching / "hirsel").symlink_to(prefix / "hirsel")
        subprocess.run([reaching / "hirsel", "--version"], check=True, capture_output=True)
        try:
            _rebuild_from_prefix(reaching, work / "outside")
        except Refused as refusal:
            if "No such file or directory" not in str(refusal):
                raise
            refused = str(refusal)
        else:
            raise Refused("a prefix that reaches outside itself was rebuilt")
        receipt = _rebuild_from_prefix(prefix, work / "inside")
    if receipt["driver_digest"] != installed:
        raise Refused(f"the installed compiler {installed} rebuilt itself as {receipt['driver_digest']}")
    return {"driver_digest": installed, "elapsed_ms": receipt["elapsed_ms"], "refused_control": refused}


# --- Repo-owned build & test gate CLI (`tools/compiler-cycle gate ...`) ---

MANIFEST_REL = "tools/compiler_cycle/kit-tests.hdata"

COMPILER_BUILD_PREFIXES = (
    "compiler",
    "core/core",
    "core/std",
    "runtime",
    "tools/self-hosting",
    "tools/native-toolchain",
    "tools/compiler-cycle",
    "tools/compiler_cycle",
)

FULL_FAST_SCOPE_PREFIXES = COMPILER_BUILD_PREFIXES

AFFECTED_PACKAGE_ROOTS = (
    "core/programs/",
    "core/hosts/",
    "tools/perf/",
    "runtime/",
)

RELEASE_PROGRAMS = (
    "dev",
    "prof",
    "fleet_pair",
    "fleet_join",
    "fleet_link",
    "fleet_redeem",
    "host-units",
    "places_harness",
    "store_desk",
    "store_tool",
    "store_seal",
    "store_open",
    "store_erase",
    "read_fork_point",
    "found_fork_bucket",
    "place-client",
)

AUTO_SHARD_THRESHOLD = 80
AUTO_SHARD_TARGET_SIZE = 200
AUTO_SHARD_MAX = 8

HEX64_RE = re.compile(r"^[0-9a-f]{64}$")
PROOF_ATOM_RE = re.compile(r"^[A-Za-z0-9_/@.-]+$")

RECIPE_STRESS = """code="target/parallel-compile-stress-code"
rm -rf "$code"
mkdir -p "$code"
first=''
for i in {1..20}; do
  HIRSEL_NO_RESIDENT=1 HIRSEL_MAX_JOBS=4 timeout -k 10s 120 "$cli" build compiler/hirsel-runtime-build --local --frozen --package-store "$store" --emit recipe --code-store "$code" > "$gate/root"
  d=$(cat "$gate/root")
  [[ $d =~ ^[0-9a-f]{64}$ && -f "$code/recipes/$d" ]] || { echo 'missing stress recipe' >&2; exit 1; }
  if [[ -z $first ]]; then first=$d; fi
  [[ $first == "$d" ]] || { echo "parallel-compile-stress recipe digest drift: $first $d" >&2; exit 1; }
done
echo "$first\""""

PACKED_WRITE = """cd "$gate"
cp -r "$fleet/ops/packed_smoke" smoke
objects=$HOME/.cache/hirsel/self-host-prove-objects
mkdir -p "$objects"
status=0
timeout -k 10s 540 "$fleet/bin/hirsel-packed-place-smoke" smoke "$kit" "$objects" || status=$?
for f in smoke/{hub,slot}.recipe; do if [[ -s $f ]]; then echo "$f $(cat "$f")"; fi; done
exit "$status\""""

STARTER_BUILD = """cd "$gate"
timeout -k 10s 60 "$cli" new starter --place
timeout -k 10s 120 "$cli" build starter --package-store "$store" -o starter/place --plan > app-ask.log
timeout -k 10s 1500 "$cli" build starter --compile-timeout 25m --package-store "$store" -o starter/place
cd starter
timeout -k 10s 60 ./place/app/app --hirsel-n-place=16777216 --hirsel-describe > ../description
test -s ../description"""

STORE_PROOF = """cd "$gate"
cp -r "$fleet/ops/store_smoke" .
mkdir rows
timeout -k 10s 60 "$cli" lock store_smoke --offline
timeout -k 10s 1500 "$cli" build store_smoke --dir . --grant Clock --grant Random --grant Tasks --compile-timeout 25m -o smoke
cd rows
timeout -k 10s 60 ../smoke
timeout -k 10s 60 ../smoke"""

CALLBACK_PROOF = """cd "$gate"
cp -r "$fleet/ops/callback_smoke" .
timeout -k 10s 60 "$cli" lock callback_smoke --offline
timeout -k 10s 600 "$cli" build callback_smoke --grant Tasks --compile-timeout 9m -o callback
rc=0
timeout -k 10s 60 ./callback || rc=$?
if [[ $rc != 49 ]]; then echo "callback expected 49, got $rc" >&2; if [[ $rc == 0 ]]; then exit 1; else exit "$rc"; fi; fi"""

APP_RECIPE_PROOF = """cd "$gate"
timeout -k 10s 60 "$cli" new starter --place
cd starter
timeout -k 10s 900 "$cli" build . --compile-timeout 15m --package-store "$store" --emit recipe --code-store code-store > recipe
root=$(cat recipe)
[[ $root =~ ^[0-9a-f]{64}$ && -f code-store/recipes/$root ]]
echo "$root\""""

RUNTIME_TEST_GRANTS = (
    "--grant Tasks --grant Fs --grant Clock --grant Random --grant Telemetry "
    "--grant Net --grant Env --grant Stdout --grant Stderr"
)


def proof_part(
    *,
    name: str,
    kind: str,
    body: str,
    setup: str = "",
    json_mode: bool = False,
    refusals: bool = False,
    selectors: list[str] | None = None,
) -> dict[str, Any]:
    return {
        "name": name,
        "kind": kind,
        "body": body,
        "setup": setup,
        "json": json_mode,
        "refusals": refusals,
        "selectors": list(selectors) if selectors is not None else [],
    }


def fast_fixed_proofs() -> list[dict[str, Any]]:
    return [
        proof_part(
            name="launcher",
            kind="launcher",
            body="timeout -k 10s 180 $cli self-host check",
        ),
        proof_part(
            name="queue-runtime-smoke",
            kind="smoke",
            body="test -x $cli && $cli --version >/dev/null",
        ),
        proof_part(
            name="saved-build",
            kind="saved-build",
            body="compiler/hirsel-compiler",
            json_mode=True,
            selectors=[
                "local/hirsel_compiler@0/laws/appended_private_function_keeps_the_saved_build_schedule",
                "local/hirsel_compiler@0/laws/reused_bodies_resolve_every_saved_target_kind_after_renumbering",
            ],
        ),
        proof_part(name="store", kind="smoke", body=STORE_PROOF),
        proof_part(name="callback", kind="smoke", body=CALLBACK_PROOF),
        proof_part(
            name="float-to-int-release",
            kind="law",
            body="compiler/hirsel-compiler",
            json_mode=True,
            selectors=[
                "local/hirsel_compiler@0/laws/paired_u64_float_conversions_keep_bound_definitions_live_across_blocks",
                "local/hirsel_compiler@0/laws/paired_f32_float_conversions_keep_bound_definitions_live_across_blocks",
                "local/hirsel_compiler@0/laws/paired_float_conversions_survive_option_branch_consumers",
                "local/hirsel_compiler@0/laws/bound_elision_invariant_rejects_live_successor_registers",
                "local/hirsel_compiler@0/laws/float_to_int_all_targets_and_adversarial_inputs_keep_bounds_live",
            ],
        ),
    ]


def release_fixed_proofs() -> list[dict[str, Any]]:
    return [
        proof_part(
            name="platform",
            kind="smoke",
            body=(
                "mkdir -p $gate/catalog/groups && cd $gate/catalog && "
                "timeout -k 10s 60 $kit/toolchain/libexec/hirsel/platform_main catalog-key && "
                "timeout -k 10s 60 $kit/toolchain/libexec/hirsel/platform_main catalog-key"
            ),
        ),
        proof_part(name="packed-place-write", kind="integration", body=PACKED_WRITE),
        proof_part(
            name="recipe",
            kind="recipe",
            body=(
                'timeout -k 10s 900 $cli build --recipe "$(cat $kit/recipe-root)" '
                "--code-store $kit/code-store -o $gate/rt-build && test -x $gate/rt-build"
            ),
        ),
        proof_part(
            name="packed-differential",
            kind="integration",
            body="timeout -k 10s 900 $fleet/bin/hirsel-packed-differential $PWD $cli",
        ),
        proof_part(
            name="packed-assembly",
            kind="integration",
            body="$gate/pack/assembly/program",
            setup="make -sf tools/pack-host/Makefile OUT=$gate/pack assembly-sources >&2",
            json_mode=True,
            selectors=[
                "local/assembly_worker@0/main/a_packed_reply_longer_than_one_read_arrives_whole",
                "local/assembly_worker@0/main/a_packed_build_ends_only_when_its_compiler_completes_nothing",
            ],
        ),
        proof_part(name="app", kind="launcher", body=STARTER_BUILD),
        proof_part(
            name="app-test",
            kind="integration",
            body="starter",
            setup="cd $gate && timeout -k 10s 60 $cli new starter --place >&2",
            json_mode=True,
        ),
        proof_part(name="app-recipe", kind="recipe", body=APP_RECIPE_PROOF),
        proof_part(name="parallel-compile-stress", kind="recipe", body=RECIPE_STRESS),
    ]


# --- Minimal structural .hdata parser ---


@dataclass(frozen=True)
class HRecord:
    name: str
    args: tuple[Any, ...]
    fields: dict[str, Any]


@dataclass(frozen=True)
class HIdent:
    name: str


def _tokenize_hdata(text: str) -> list[tuple[str, Any]]:
    tokens: list[tuple[str, Any]] = []
    i = 0
    n = len(text)
    while i < n:
        ch = text[i]
        if ch in " \t\r\n":
            i += 1
            continue
        if ch == "/" and i + 1 < n and text[i + 1] == "/":
            nl = text.find("\n", i + 2)
            i = n if nl == -1 else nl + 1
            continue
        if ch in "()[]:,":
            tokens.append((ch, ch))
            i += 1
            continue
        if ch == '"':
            i += 1
            buf: list[str] = []
            while i < n and text[i] != '"':
                if text[i] == "\\" and i + 1 < n:
                    esc = text[i + 1]
                    buf.append({"n": "\n", "r": "\r", "t": "\t", '"': '"', "\\": "\\"}.get(esc, esc))
                    i += 2
                else:
                    buf.append(text[i])
                    i += 1
            if i >= n:
                raise ValueError("unterminated string literal in hdata")
            i += 1
            tokens.append(("STR", "".join(buf)))
            continue
        if ch == "-" or ch.isdigit():
            start = i
            if ch == "-":
                i += 1
            while i < n and text[i].isdigit():
                i += 1
            raw = text[start:i]
            if raw == "-":
                raise ValueError("unexpected '-' in hdata")
            tokens.append(("INT", int(raw)))
            continue
        if ch.isalpha() or ch == "_":
            start = i
            while i < n and (text[i].isalnum() or text[i] in "_."):
                i += 1
            ident = text[start:i]
            if ident == "true":
                tokens.append(("BOOL", True))
            elif ident == "false":
                tokens.append(("BOOL", False))
            else:
                tokens.append(("IDENT", ident))
            continue
        raise ValueError(f"unexpected character {ch!r} in hdata at offset {i}")
    tokens.append(("EOF", None))
    return tokens


class _HDataParser:
    def __init__(self, tokens: list[tuple[str, Any]]) -> None:
        self.tokens = tokens
        self.pos = 0

    def peek(self, offset: int = 0) -> tuple[str, Any]:
        idx = self.pos + offset
        return self.tokens[idx] if idx < len(self.tokens) else ("EOF", None)

    def consume(self, expected: str | None = None) -> tuple[str, Any]:
        tok = self.peek()
        if expected is not None and tok[0] != expected:
            raise ValueError(f"expected {expected!r}, got {tok!r}")
        self.pos += 1
        return tok

    def parse_value(self) -> Any:
        kind, val = self.peek()
        if kind in ("STR", "INT", "BOOL"):
            self.pos += 1
            return val
        if kind == "[":
            self.pos += 1
            items: list[Any] = []
            while self.peek()[0] != "]":
                items.append(self.parse_value())
                if self.peek()[0] == ",":
                    self.pos += 1
                else:
                    break
            self.consume("]")
            return items
        if kind == "(":
            self.pos += 1
            items = []
            while self.peek()[0] != ")":
                items.append(self.parse_value())
                if self.peek()[0] == ",":
                    self.pos += 1
                else:
                    break
            self.consume(")")
            return tuple(items)
        if kind == "IDENT":
            self.pos += 1
            if self.peek()[0] != "(":
                return HIdent(val)
            self.pos += 1
            args: list[Any] = []
            fields: dict[str, Any] = {}
            while self.peek()[0] != ")":
                if self.peek()[0] == "IDENT" and self.peek(1)[0] == ":":
                    field_name = self.consume("IDENT")[1]
                    self.consume(":")
                    fields[field_name] = self.parse_value()
                else:
                    args.append(self.parse_value())
                if self.peek()[0] == ",":
                    self.pos += 1
                else:
                    break
            self.consume(")")
            return HRecord(name=val, args=tuple(args), fields=fields)
        raise ValueError(f"unexpected token {self.peek()!r} in hdata")


def parse_hdata(text: str) -> Any:
    parser = _HDataParser(_tokenize_hdata(text))
    val = parser.parse_value()
    if parser.peek()[0] != "EOF":
        raise ValueError(f"trailing token {parser.peek()!r} in hdata")
    return val


# --- Manifest & package metadata ---


@dataclass(frozen=True)
class ManifestGroup:
    name: str
    package: str
    test_files: tuple[str, ...]
    parts: int
    kit: str
    source_paths: tuple[str, ...]
    holds_kit: bool


@dataclass(frozen=True)
class PackageTestMeta:
    pkg_name: str
    major: str
    file_modules: tuple[tuple[str, str], ...]
    grouped_defs: frozenset[str]


def is_proof_atom(value: str) -> bool:
    return (
        bool(value)
        and not value.startswith("/")
        and ".." not in value
        and PROOF_ATOM_RE.match(value) is not None
    )


def parse_kit_tests_manifest(text: str) -> list[ManifestGroup]:
    doc = parse_hdata(text)
    if not isinstance(doc, HRecord) or doc.name != "kit_tests_v1.Manifest":
        raise ValueError("kit-tests.hdata must start with kit_tests_v1.Manifest(...)")
    raw_groups = doc.fields.get("groups")
    if not isinstance(raw_groups, list) or not raw_groups:
        raise ValueError("empty kit-tests manifest")

    groups: list[ManifestGroup] = []
    seen_names: set[str] = set()
    seen_files: set[str] = set()
    for item in raw_groups:
        if not isinstance(item, HRecord) or item.name != "Group":
            raise ValueError(f"expected Group(...) in kit-tests.hdata, got {item!r}")
        name = item.fields.get("name")
        package = item.fields.get("package")
        test_files = item.fields.get("test_files")
        parts = item.fields.get("parts")
        kit_val = item.fields.get("kit")
        source_paths = item.fields.get("source_paths")
        holds_kit = item.fields.get("holds_kit")

        if not isinstance(name, str) or not name.strip():
            raise ValueError("group has empty name")
        if not isinstance(package, str) or not package.strip():
            raise ValueError(f"group {name} has empty package")
        if not isinstance(parts, int) or parts <= 0:
            raise ValueError(f"group {name} has invalid parts: {parts!r}")
        if not isinstance(kit_val, HIdent) or kit_val.name not in ("Compiler", "Full"):
            raise ValueError(f"group {name} has invalid kit: {kit_val!r}")
        if not isinstance(test_files, list) or not all(isinstance(f, str) for f in test_files):
            raise ValueError(f"group {name} has invalid test_files")
        if not isinstance(source_paths, list) or not all(isinstance(s, str) for s in source_paths):
            raise ValueError(f"group {name} has invalid source_paths")
        if not isinstance(holds_kit, bool):
            raise ValueError(f"group {name} has invalid holds_kit")
        if name in seen_names:
            raise ValueError(f"duplicate group name: {name}")
        seen_names.add(name)

        for tf in test_files:
            if not tf.strip():
                raise ValueError(f"group {name} has empty test_file")
            key = f"{package}/{tf}"
            if key in seen_files:
                raise ValueError(f"duplicate test_file across groups: {key}")
            seen_files.add(key)

        groups.append(
            ManifestGroup(
                name=name,
                package=package,
                test_files=tuple(test_files),
                parts=parts,
                kit=kit_val.name,
                source_paths=tuple(source_paths),
                holds_kit=holds_kit,
            )
        )
    return groups


def parse_package_test_meta(hdata_text: str) -> PackageTestMeta:
    doc = parse_hdata(hdata_text)
    if not isinstance(doc, HRecord) or doc.name != "pkg_v1.Package":
        raise ValueError("expected pkg_v1.Package(...) in hirsel.hdata")
    pkg_name = doc.fields.get("name")
    version = doc.fields.get("version")
    if not isinstance(pkg_name, str) or not pkg_name:
        raise ValueError("missing package name in hirsel.hdata")
    if not isinstance(version, str) or not version:
        raise ValueError("missing package version in hirsel.hdata")
    major = version.split(".", 1)[0]

    file_modules: list[tuple[str, str]] = []
    grouped_defs: set[str] = set()

    tests_opt = doc.fields.get("tests")
    if isinstance(tests_opt, HRecord) and tests_opt.name == "Some" and tests_opt.args:
        tests_rec = tests_opt.args[0]
        if isinstance(tests_rec, HRecord) and tests_rec.name == "Tests":
            sources = tests_rec.fields.get("sources") or []
            for entry in sources:
                if isinstance(entry, tuple) and len(entry) == 2 and all(isinstance(x, str) for x in entry):
                    file_modules.append((entry[0], entry[1]))
            runs = tests_rec.fields.get("runs") or []
            for run_entry in runs:
                if isinstance(run_entry, tuple) and len(run_entry) == 2:
                    def_name, run_cfg = run_entry
                    if (
                        isinstance(def_name, str)
                        and isinstance(run_cfg, HRecord)
                        and isinstance(run_cfg.fields.get("group"), HRecord)
                        and run_cfg.fields["group"].name == "Some"
                    ):
                        grouped_defs.add(def_name)

    return PackageTestMeta(
        pkg_name=pkg_name,
        major=major,
        file_modules=tuple(file_modules),
        grouped_defs=frozenset(grouped_defs),
    )


def extract_test_fn_names(source_text: str) -> list[str]:
    """Match kits/manifest.hirsel's exact @test function name extraction."""
    names: list[str] = []
    pending_test = False
    for raw_line in source_text.splitlines():
        line = raw_line.strip()
        if line == "@test" or line.startswith("@test(") or line.startswith("@test "):
            pending_test = True
            continue
        if not pending_test:
            continue
        if line == "" or line.startswith("//") or line.startswith("@"):
            continue
        if line.startswith("fn "):
            fn_rest = line[3:]
        elif line.startswith("pub fn "):
            fn_rest = line[7:]
        else:
            pending_test = False
            continue
        head = fn_rest.split("(", 1)[0].strip()
        clean = head.split("[", 1)[0].strip()
        if clean:
            names.append(clean)
        pending_test = False
    return names


def module_selector_path(module_name: str) -> str:
    return module_name.replace(".", "/")


def resolve_group_selectors(
    repo_root: Path,
    package: str,
    test_files: list[str],
    meta: PackageTestMeta | None = None,
) -> list[str]:
    hdata_path = repo_root / package / "hirsel.hdata"
    if meta is None:
        meta = parse_package_test_meta(hdata_path.read_text(encoding="utf-8"))
    file_to_mod = dict(meta.file_modules)
    out: list[str] = []
    seen: set[str] = set()
    for tf in test_files:
        if tf not in file_to_mod:
            raise ValueError(f"{package}/hirsel.hdata: test file not listed in tests.sources: {tf}")
        mod_path = module_selector_path(file_to_mod[tf])
        src_path = repo_root / package / tf
        src = src_path.read_text(encoding="utf-8")
        for fn_name in extract_test_fn_names(src):
            selector = f"{meta.pkg_name}@{meta.major}/{mod_path}/{fn_name}"
            if selector not in meta.grouped_defs and selector not in seen:
                seen.add(selector)
                out.append(selector)
    return out


# --- Path classification & scoping ---


def _matches_prefix(path: str, prefix: str) -> bool:
    return path == prefix or path.startswith(prefix + "/")


def needs_compiler_build_for_paths(changed_paths: list[str]) -> bool:
    if not changed_paths:
        return True
    for path in changed_paths:
        if not path or path.startswith('"'):
            return True
        if any(_matches_prefix(path, prefix) for prefix in COMPILER_BUILD_PREFIXES):
            return True
    return False


def normalize_fast_scope_paths(changed_paths: list[str]) -> list[str]:
    """Return [] for full fast scope, or the scoped changed paths list."""
    if not changed_paths:
        return []
    for path in changed_paths:
        if not path or path.startswith('"') or path == MANIFEST_REL:
            return []
        if any(_matches_prefix(path, prefix) for prefix in FULL_FAST_SCOPE_PREFIXES):
            return []
    return list(changed_paths)


def affected_group(group: ManifestGroup, paths: list[str]) -> bool:
    if not paths:
        return True
    pkg_prefix = f"{group.package}/"
    for path in paths:
        if path.startswith(pkg_prefix):
            return True
        for source in group.source_paths:
            if path == source or (source.endswith("/") and path.startswith(source)):
                return True
    return False


def _runtime_workspace_members(repo_root: Path) -> set[str]:
    ws_path = repo_root / "runtime" / "hirsel.hdata"
    if not ws_path.is_file():
        return set()
    doc = parse_hdata(ws_path.read_text(encoding="utf-8"))
    if isinstance(doc, HRecord) and doc.name == "pkg_v1.Workspace":
        members = doc.fields.get("members") or []
        return {f"runtime/{m}" for m in members if isinstance(m, str)}
    return set()


def discover_standalone_runtime_packages(repo_root: Path) -> list[tuple[str, bool]]:
    """Return sorted (package_rel, has_tests) for locked standalone pkg_v1.Package under runtime/."""
    runtime_dir = repo_root / "runtime"
    if not runtime_dir.is_dir():
        return []
    ws_members = _runtime_workspace_members(repo_root)
    found: list[tuple[str, bool]] = []
    for hdata in sorted(runtime_dir.rglob("hirsel.hdata")):
        pkg_dir = hdata.parent
        rel = pkg_dir.relative_to(repo_root).as_posix()
        if rel == "runtime" or rel in ws_members:
            continue
        if not (pkg_dir / "hirsel.lock").is_file():
            continue
        text = hdata.read_text(encoding="utf-8")
        try:
            doc = parse_hdata(text)
        except ValueError:
            continue
        if not isinstance(doc, HRecord) or doc.name != "pkg_v1.Package":
            continue
        tests_opt = doc.fields.get("tests")
        has_tests = isinstance(tests_opt, HRecord) and tests_opt.name == "Some"
        found.append((rel, has_tests))
    return found


def _runtime_slug(package: str) -> str:
    rel = package[len("runtime/") :] if package.startswith("runtime/") else package
    return rel.replace("/", "-")


def _runtime_test_proof(package: str) -> dict[str, Any]:
    if not is_proof_atom(package):
        raise ValueError(f"invalid runtime package: {package}")
    name = f"runtime-test-{_runtime_slug(package)}"
    if not is_proof_atom(name) or "/" in name:
        raise ValueError(f"invalid runtime proof name: {name}")
    body = (
        f"timeout -k 10s 300 $cli test {package} --workspace-root {package} "
        f"--local --package-store $store --frozen --no-cache -j 4 "
        f"--test-timeout 60 --compile-timeout 10m {RUNTIME_TEST_GRANTS}"
    )
    return proof_part(name=name, kind="package", body=body)


def _runtime_check_proof(package: str) -> dict[str, Any]:
    if not is_proof_atom(package):
        raise ValueError(f"invalid runtime package: {package}")
    name = f"runtime-check-{_runtime_slug(package)}"
    if not is_proof_atom(name) or "/" in name:
        raise ValueError(f"invalid runtime proof name: {name}")
    body = (
        f"timeout -k 10s 300 $cli check {package} --workspace-root {package} "
        "--package-store $store --frozen --no-cache"
    )
    return proof_part(name=name, kind="check", body=body)


def build_package_proofs(repo_root: Path, package: str) -> list[dict[str, Any]]:
    if not is_proof_atom(package):
        raise ValueError(f"invalid affected package: {package}")
    ws_members = _runtime_workspace_members(repo_root)
    if package.startswith("runtime/") and package not in ws_members:
        return [_runtime_test_proof(package)]

    hdata_path = repo_root / package / "hirsel.hdata"
    meta = parse_package_test_meta(hdata_path.read_text(encoding="utf-8"))
    all_files = [f for f, _ in meta.file_modules]
    defs = resolve_group_selectors(repo_root, package, all_files, meta=meta)
    pkg_hash = hashlib.sha256(package.encode("utf-8")).hexdigest()

    if len(defs) > AUTO_SHARD_THRESHOLD:
        num_shards = min(
            AUTO_SHARD_MAX,
            max(2, math.ceil(len(defs) / AUTO_SHARD_TARGET_SIZE)),
        )
        for d in defs:
            if not is_proof_atom(d):
                raise ValueError(f"invalid proof selector: {d}")
        shards: list[dict[str, Any]] = []
        for idx in range(num_shards):
            selected = defs[idx::num_shards]
            shards.append(
                proof_part(
                    name=f"package-{pkg_hash}-{idx}",
                    kind="law",
                    body=package,
                    json_mode=True,
                    refusals=(idx == 0),
                    selectors=selected,
                )
            )
        return shards

    return [
        proof_part(
            name=f"package-{pkg_hash}",
            kind="package",
            body=package,
            json_mode=True,
        )
    ]


def affected_package_proofs(
    repo_root: Path,
    paths: list[str],
    groups: list[ManifestGroup],
) -> list[dict[str, Any]]:
    covered: set[str] = {g.package for g in groups}
    parts: list[dict[str, Any]] = []
    for p in paths:
        if not any(p.startswith(root) for root in AFFECTED_PACKAGE_ROOTS):
            continue
        cur = Path(p)
        while True:
            parent = cur.parent.as_posix()
            if parent in ("", ".") or parent == cur.as_posix() or parent in covered:
                break
            hdata = repo_root / parent / "hirsel.hdata"
            if hdata.is_file():
                covered.add(parent)
                text = hdata.read_text(encoding="utf-8")
                if "pkg_v1.Package(" in text and "tests: Some(" in text:
                    parts.extend(build_package_proofs(repo_root, parent))
                break
            cur = cur.parent
    return parts


def _expand_manifest_groups(
    repo_root: Path,
    all_groups: list[ManifestGroup],
    selected_groups: list[ManifestGroup],
    seen_names: set[str],
) -> list[dict[str, Any]]:
    parts: list[dict[str, Any]] = []
    for g in selected_groups:
        if not is_proof_atom(g.name) or "/" in g.name or not is_proof_atom(g.package):
            raise ValueError(f"invalid proof group {g.name}")
        files = list(g.test_files)
        remainder = len(files) == 0
        meta = parse_package_test_meta(
            (repo_root / g.package / "hirsel.hdata").read_text(encoding="utf-8")
        )
        if remainder:
            sibling_covered: set[str] = set()
            for other in all_groups:
                if other.package == g.package:
                    sibling_covered.update(other.test_files)
            files = [f for f, _ in meta.file_modules if f not in sibling_covered]
        for f in files:
            if not is_proof_atom(f):
                raise ValueError(f"invalid proof file {f}")
        defs = resolve_group_selectors(repo_root, g.package, files, meta=meta)
        if len(defs) < g.parts:
            raise ValueError(f"empty proof shard in {g.name} ({len(defs)} defs < {g.parts} parts)")
        for d in defs:
            if not is_proof_atom(d):
                raise ValueError(f"invalid proof selector {d}")
        for idx in range(g.parts):
            name = g.name if g.parts == 1 else f"{g.name}-{idx}"
            if name in seen_names:
                raise ValueError(f"duplicate proof name {name}")
            seen_names.add(name)
            parts.append(
                proof_part(
                    name=name,
                    kind="law",
                    body=g.package,
                    json_mode=True,
                    refusals=(remainder and idx == 0),
                    selectors=defs[idx :: g.parts],
                )
            )
    return parts


def scoped_fast_fixed_proofs(paths: list[str]) -> list[dict[str, Any]]:
    all_fast = fast_fixed_proofs()
    if not paths:
        return all_fast
    keep = {"queue-runtime-smoke", "launcher"}
    for p in paths:
        if p.startswith("core/programs/runner/"):
            keep.update({"store", "callback"})
    return [part for part in all_fast if part["name"] in keep]


def compute_plan_fast(repo_root: Path, changed_paths: list[str]) -> list[dict[str, Any]]:
    scope_paths = normalize_fast_scope_paths(changed_paths)
    manifest_text = (repo_root / MANIFEST_REL).read_text(encoding="utf-8")
    all_groups = parse_kit_tests_manifest(manifest_text)

    parts = scoped_fast_fixed_proofs(scope_paths)
    seen_names: set[str] = {p["name"] for p in parts}

    if not scope_paths:
        for pkg, has_tests in discover_standalone_runtime_packages(repo_root):
            if has_tests:
                part = _runtime_test_proof(pkg)
                if part["name"] in seen_names:
                    raise ValueError(f"duplicate proof name {part['name']}")
                seen_names.add(part["name"])
                parts.append(part)
    else:
        for part in affected_package_proofs(repo_root, scope_paths, all_groups):
            if part["name"] in seen_names:
                raise ValueError(f"duplicate proof name {part['name']}")
            seen_names.add(part["name"])
            parts.append(part)

    compiler_groups = [
        g for g in all_groups if g.kit == "Compiler" and affected_group(g, scope_paths)
    ]
    parts.extend(_expand_manifest_groups(repo_root, all_groups, compiler_groups, seen_names))
    return parts


def compute_plan_release(repo_root: Path) -> list[dict[str, Any]]:
    manifest_text = (repo_root / MANIFEST_REL).read_text(encoding="utf-8")
    all_groups = parse_kit_tests_manifest(manifest_text)

    parts = release_fixed_proofs()
    seen_names: set[str] = {p["name"] for p in parts}

    full_groups = [g for g in all_groups if g.kit == "Full"]
    parts.extend(_expand_manifest_groups(repo_root, all_groups, full_groups, seen_names))

    for pkg, _has_tests in discover_standalone_runtime_packages(repo_root):
        part = _runtime_check_proof(pkg)
        if part["name"] in seen_names:
            raise ValueError(f"duplicate proof name {part['name']}")
        seen_names.add(part["name"])
        parts.append(part)

    return parts


# --- Subcommand handlers ---


def cmd_classify(repo_root: Path, base: str, head: str) -> dict[str, Any]:
    if not base or not head or base == "genesis":
        return {"needs_compiler_build": True, "changed_paths": []}
    proc = subprocess.run(
        ["git", "-C", str(repo_root), "diff", "--no-renames", "--name-only", f"{base}..{head}"],
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return {"needs_compiler_build": True, "changed_paths": []}
    changed = [line.strip() for line in proc.stdout.splitlines() if line.strip()]
    return {
        "needs_compiler_build": needs_compiler_build_for_paths(changed),
        "changed_paths": changed,
    }


def _build_env() -> dict[str, str]:
    env = os.environ.copy()
    env.setdefault("HIRSEL_OFFLINE", "1")
    return env


def _verify_kit_basics(out_dir: Path) -> None:
    for rel in ("hirsel", "revision", "record.json"):
        target = out_dir / rel
        if not target.is_file():
            raise RuntimeError(f"missing staged kit artifact: {target}")


def cmd_build_fast(repo_root: Path, out_dir: Path, seed_dir: Path) -> int:
    cmd = [
        sys.executable,
        "-uB",
        str(repo_root / "tools" / "compiler-cycle"),
        "kit",
        str(out_dir),
        "--compiler-kit",
        "--seed",
        str(seed_dir),
    ]
    proc = subprocess.run(cmd, cwd=repo_root, env=_build_env(), check=False)
    if proc.returncode != 0:
        return proc.returncode
    _verify_kit_basics(out_dir)
    return 0


def cmd_build_release(
    repo_root: Path,
    out_dir: Path,
    seed_dir: Path,
    remote_client: Path,
) -> int:
    env = _build_env()
    stage_cmd = [
        sys.executable,
        "-uB",
        str(repo_root / "tools" / "compiler-cycle"),
        "kit",
        str(out_dir),
        "--seed",
        str(seed_dir),
        "--remote-client",
        str(remote_client),
        *RELEASE_PROGRAMS,
    ]
    stage_proc = subprocess.run(stage_cmd, cwd=repo_root, env=env, check=False)
    if stage_proc.returncode != 0:
        return stage_proc.returncode
    _verify_kit_basics(out_dir)

    code_store = out_dir / "code-store"
    code_store.mkdir(parents=True, exist_ok=True)
    recipe_cmd = [
        str(out_dir / "hirsel"),
        "build",
        "compiler/hirsel-runtime-build",
        "--frozen",
        "--package-store",
        "core/vendor",
        "--local",
        "--emit",
        "recipe",
        "--code-store",
        str(code_store),
    ]
    recipe_proc = subprocess.run(
        recipe_cmd,
        cwd=repo_root,
        env=env,
        stdout=subprocess.PIPE,
        text=True,
        check=False,
    )
    if recipe_proc.returncode != 0:
        return recipe_proc.returncode

    root = recipe_proc.stdout.strip()
    if not HEX64_RE.match(root):
        raise RuntimeError(f"invalid recipe root digest: {root!r}")
    recipe_file = code_store / "recipes" / root
    if not recipe_file.is_file():
        raise RuntimeError(f"missing emitted recipe artifact: {recipe_file}")
    (out_dir / "recipe-root").write_text(f"{root}\n", encoding="utf-8")
    return 0


def _read_changed_paths_file(path: Path | None) -> list[str]:
    if path is None:
        return []
    text = path.read_text(encoding="utf-8")
    return [line.strip() for line in text.splitlines() if line.strip()]


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(prog="tools/compiler-cycle gate")
    sub = parser.add_subparsers(dest="command", required=True)

    p_classify = sub.add_parser("classify")
    p_classify.add_argument("--base", required=True)
    p_classify.add_argument("--head", required=True)

    p_fast = sub.add_parser("build-fast")
    p_fast.add_argument("--out", required=True)
    p_fast.add_argument("--seed", required=True)

    p_release = sub.add_parser("build-release")
    p_release.add_argument("--out", required=True)
    p_release.add_argument("--seed", required=True)
    p_release.add_argument("--remote-client", required=True)

    p_plan_fast = sub.add_parser("plan-fast")
    p_plan_fast.add_argument("--changed-paths-file", default=None)

    sub.add_parser("plan-release")
    return parser


def gate_main(argv: list[str] | None = None, repo_root: Path = ROOT) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.command == "classify":
            result = cmd_classify(repo_root, args.base, args.head)
            print(json.dumps(result, separators=(",", ":")))
            return 0
        if args.command == "build-fast":
            return cmd_build_fast(
                repo_root,
                Path(args.out).resolve(),
                Path(args.seed).resolve(),
            )
        if args.command == "build-release":
            return cmd_build_release(
                repo_root,
                Path(args.out).resolve(),
                Path(args.seed).resolve(),
                Path(args.remote_client).resolve(),
            )
        if args.command == "plan-fast":
            changed_file = Path(args.changed_paths_file).resolve() if args.changed_paths_file else None
            changed_paths = _read_changed_paths_file(changed_file)
            plan = compute_plan_fast(repo_root, changed_paths)
            print(json.dumps(plan, separators=(",", ":")))
            return 0
        if args.command == "plan-release":
            plan = compute_plan_release(repo_root)
            print(json.dumps(plan, separators=(",", ":")))
            return 0
    except (OSError, RuntimeError, ValueError) as exc:
        print(f"compiler-cycle gate: {exc}", file=sys.stderr)
        return 1
    return 2
