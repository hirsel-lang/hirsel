"""Build, cache, stage, and verify the native Hirsel source tools (reader and pin binder)."""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import re
import stat
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
TOOLCHAINS_REL = Path("tools/buck2/toolchains")
READER = "hirsel-read-source"
BINDER = "hirsel-pin-source"
PACKAGE_CODEC = "package-codec-law"
PACKAGE_CODEC_DIR = Path("tools/tests/fixtures/package-codec")
COMMAND_LAWS = "command-laws-law"
COMMAND_LAWS_DIR = Path("tools/tests/fixtures/command-laws")
FIXTURE_PACKAGES: dict[str, tuple[Path, str]] = {
    PACKAGE_CODEC: (PACKAGE_CODEC_DIR, "package-codec"),
    COMMAND_LAWS: (COMMAND_LAWS_DIR, "command-laws"),
}
TOOLS = (READER, BINDER, *FIXTURE_PACKAGES)
TOOL_LIMIT = 16 << 20
RECEIPT_VERSION = "hirsel-source-tool-v1"
_HEX64 = re.compile(r"^[0-9a-f]{64}$")
_SOURCE_SUFFIXES = (".hirsel", ".hcfg", ".s", ".lock")
_PIN_MANIFEST_SOURCES = b'sources: [("main.hirsel", "main")]'


def _sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def _ensure_paths() -> None:
    for entry in (str(ROOT / "tools/self-hosting"), str(ROOT)):
        if entry not in sys.path:
            sys.path.insert(0, entry)


def _read_regular_nofollow(path: Path, *, max_bytes: int | None = None) -> bytes:
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"cannot open {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise Refused(f"expected a regular file: {path}")
        if max_bytes is not None and st.st_size > max_bytes:
            raise Refused(f"file exceeds limit ({st.st_size} > {max_bytes}): {path}")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            data = stream.read() if max_bytes is None else stream.read(max_bytes + 1)
        if max_bytes is not None and len(data) > max_bytes:
            raise Refused(f"file grew past limit while reading: {path}")
        return data
    finally:
        os.close(fd)


def staged_paths(root: Path = ROOT) -> dict[str, tuple[Path, Path]]:
    base = root / TOOLCHAINS_REL
    return {name: (base / name, base / f"{name}.sha256") for name in TOOLS}


def _hash_tree(h: hashlib._Hash, base: Path, label: str) -> None:
    if not base.is_dir():
        return
    paths: list[str] = []
    for dirpath, dirnames, filenames in os.walk(base, followlinks=False):
        dirnames[:] = sorted(d for d in dirnames if not (Path(dirpath) / d).is_symlink())
        rel_dir = Path(dirpath).relative_to(base)
        for fname in sorted(filenames):
            if fname.endswith(_SOURCE_SUFFIXES):
                paths.append((rel_dir / fname).as_posix())
    paths.sort()
    for rel in paths:
        data = _read_regular_nofollow(base / rel)
        h.update(f"\0{label}:{rel}\0".encode("utf-8"))
        h.update(data)


def inputs_fingerprint(root: Path = ROOT, tool: str = READER) -> str:
    """Deterministic SHA-256 of the compiler, standard library, and tool inputs."""
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    if tool not in TOOLS:
        raise Refused(f"unknown source tool: {tool}")
    h = hashlib.sha256()
    h.update(f"hirsel.source-tool.inputs.v1\0{tool}\0".encode("ascii"))
    _hash_tree(h, root / "compiler", "compiler")
    _hash_tree(h, root / "core/std", "std")
    fixture = FIXTURE_PACKAGES.get(tool)
    if fixture is not None:
        pkg_rel, label = fixture
        pkg_dir = root / pkg_rel
        if pkg_dir.is_symlink():
            raise Refused(f"symlinked {tool} source tree: {pkg_dir}")
        _hash_tree(h, pkg_dir, label)
    return h.hexdigest()


def format_receipt(binary_hex: str, inputs_hex: str) -> bytes:
    return f"{RECEIPT_VERSION}\nbinary {binary_hex}\ninputs {inputs_hex}\n".encode("ascii")


def validate_receipt(raw: bytes, *, expected_inputs: str | None = None) -> tuple[str, str]:
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    try:
        text = raw.decode("ascii")
    except UnicodeDecodeError as exc:
        raise Refused("malformed source tool receipt: non-ASCII") from exc
    if not text.endswith("\n"):
        raise Refused("malformed source tool receipt: missing trailing newline")
    lines = text[:-1].split("\n")
    if len(lines) != 3 or lines[0] != RECEIPT_VERSION:
        raise Refused("malformed source tool receipt: invalid header")
    if not lines[1].startswith("binary ") or not lines[2].startswith("inputs "):
        raise Refused("malformed source tool receipt: invalid fields")
    binary_hex = lines[1][7:]
    inputs_hex = lines[2][7:]
    if not _HEX64.match(binary_hex) or not _HEX64.match(inputs_hex):
        raise Refused("malformed source tool receipt: invalid digest")
    if expected_inputs is not None and inputs_hex != expected_inputs:
        raise Refused(
            f"stale source tool receipt: inputs {inputs_hex} differ from current {expected_inputs}"
        )
    return binary_hex, inputs_hex


def validate_binary(
    data: bytes,
    *,
    role: str,
    expected_sha256: str | None = None,
    require_abi: bool = True,
) -> str:
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    if len(data) < 64 or data[:7] != b"\x7fELF\x02\x01\x01" or data[18:20] != b"\x3e\x00":
        raise Refused(f"malformed {role}: expected an x86-64 ELF executable")
    if len(data) > TOOL_LIMIT:
        raise Refused(f"{role} exceeds {TOOL_LIMIT}-byte budget ({len(data)})")
    try:
        from tools.compiler_cycle.seed import check_abi
    except ImportError as exc:
        if require_abi:
            raise Refused(f"cannot verify {role} ABI: {exc}") from exc
    else:
        try:
            check_abi(data, "empty", role)
        except ValueError as exc:
            raise Refused(str(exc)) from exc
    digest = _sha256_bytes(data)
    if expected_sha256 is not None and digest != expected_sha256:
        raise Refused(f"{role} digest {digest} differs from receipt {expected_sha256}")
    return digest


def _validate_staged_pair(
    name: str,
    binary_path: Path,
    receipt_path: Path,
    expected_inputs: str,
    *,
    require_abi: bool = False,
) -> str:
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    for path in (binary_path, receipt_path):
        if path.is_symlink():
            raise Refused(f"symlinked {name} artifact: {path}")
        if not path.exists():
            raise Refused(f"missing {name} artifact: {path}")
        if not path.is_file():
            raise Refused(f"expected a regular {name} file: {path}")
    binary_hex, _ = validate_receipt(
        _read_regular_nofollow(receipt_path, max_bytes=1024),
        expected_inputs=expected_inputs,
    )
    data = _read_regular_nofollow(binary_path, max_bytes=TOOL_LIMIT)
    return validate_binary(data, role=name, expected_sha256=binary_hex, require_abi=require_abi)


def _plan_member(driver: Path, base: Path, member: str) -> tuple[dict[str, bytes], bool]:
    _ensure_paths()
    import package_capture
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.session import isolated_command

    items = {"hirsel.hcfg": _read_regular_nofollow(base / "hirsel.hcfg")}
    head = ""
    for need in ("manifests", "sources"):
        raw = package_capture.capture(items)
        args = ["capture-paths", "--package", member, _sha256_bytes(raw)]
        proc = subprocess.run([*isolated_command(driver), *args], input=raw, capture_output=True, env={})
        if proc.returncode != 0 or proc.stderr:
            msg = proc.stderr.decode("utf-8", errors="replace").strip()
            raise Refused(f"capture-paths for {member} ({need}) failed ({proc.returncode}): {msg}")
        lines = proc.stdout.decode("utf-8").splitlines()
        if not lines:
            raise Refused(f"empty capture-paths reply for {member}")
        head, *names = lines
        if head not in (need, f"{need} std@1"):
            raise Refused(f"unexpected capture-paths header for {member}: {head!r}")
        for rel in names:
            parts = rel.split("/")
            if not rel or rel.startswith("/") or any(p in ("", ".", "..") for p in parts) or rel in items:
                raise Refused(f"invalid capture-paths entry for {member}: {rel!r}")
            items[rel] = _read_regular_nofollow(base / rel)
    return items, head.endswith(" std@1")


def _build_package(
    root: Path,
    kit: tuple[bytes, str],
    driver: Path,
    base: Path,
    member: str,
    role: str,
    expected_inputs: str,
) -> bytes:
    _ensure_paths()
    import package_capture
    from tools.compiler_cycle.cache import stage_config_export
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.session import isolated_command

    items, uses_std = _plan_member(driver, base, member)
    cap_raw = package_capture.capture(items)
    args = ["--package", member, _sha256_bytes(cap_raw)]
    payload = cap_raw
    if uses_std:
        exp = stage_config_export(root)
        std_files = package_capture.standard_library(root / "core/std", Path(exp["exporter"]))
        std_raw = package_capture.capture(std_files)
        args.extend(["--std", str(len(std_raw)), _sha256_bytes(std_raw)])
        payload = std_raw + payload
    shell, descriptor = kit
    args.extend(["--shell", str(len(shell)), "--descriptor", descriptor])
    payload = shell + payload
    proc = subprocess.run([*isolated_command(driver), "standalone", *args], input=payload, capture_output=True, env={})
    if proc.returncode != 0 or proc.stderr or not proc.stdout:
        msg = proc.stderr.decode("utf-8", errors="replace").strip()
        raise Refused(f"{role} standalone build failed ({proc.returncode}): {msg}")
    data = proc.stdout
    validate_binary(data, role=role, require_abi=True)
    if inputs_fingerprint(root, role) != expected_inputs:
        raise Refused(f"{role} inputs changed during build")
    return data


def _build_binder(
    root: Path,
    kit: tuple[bytes, str],
    driver: Path,
    driver_digest: str,
    work: Path,
    expected_inputs: str,
) -> bytes:
    _ensure_paths()
    from tools.compiler_cycle import session as producer
    from tools.compiler_cycle.errors import Refused

    folder = root / "compiler" / BINDER
    manifest = _read_regular_nofollow(folder / "hirsel.hcfg")
    if _PIN_MANIFEST_SOURCES not in manifest:
        raise Refused(f"unexpected {BINDER} manifest sources")
    _read_regular_nofollow(folder / "hirsel.lock")
    std_stems = ("string-find", "string-unicode", "string", "char", "list", "int",
                 "path_pattern", "path", "file", "dir", "io", "sha256")
    units = [(f"std.{s.partition('-')[0]}", _read_regular_nofollow(root / f"core/std/{s}.hirsel")) for s in std_stems]
    units.append(("main", _read_regular_nofollow(folder / "main.hirsel")))
    dest = work / BINDER
    res = producer.fresh_layout(driver, kit, units, dest, expected_sha256=driver_digest)
    if res["rc"] != 0:
        raise Refused(f"{BINDER} layout failed ({res['rc']}): {res['stderr'].strip()}")
    data = _read_regular_nofollow(dest, max_bytes=TOOL_LIMIT)
    if _sha256_bytes(data) != res["candidate_sha256"]:
        raise Refused(f"{BINDER} bytes changed after layout")
    validate_binary(data, role=BINDER, require_abi=True)
    if inputs_fingerprint(root, BINDER) != expected_inputs:
        raise Refused(f"{BINDER} inputs changed during build")
    return data


def _stage_generated_units(root: Path, cache) -> dict[Path, str]:
    """Ensure the three generated compiler units exist and are verified before fingerprinting."""
    del cache
    _ensure_paths()
    from tools.compiler_cycle.cache import gen_units
    from tools.compiler_cycle.errors import Refused

    witness_src = root / "crates/hirsel-config-schema/rules/pkg_v1.Lock.witness"
    diag_rel = Path("compiler/hirsel-cli-args/diag_data.hirsel")
    links_rel = Path("compiler/hirsel-lsp/rule_links.hirsel")
    witness_rel = Path("compiler/hirsel-cli-args/lock_witness_data.hirsel")
    if witness_src.is_symlink() or not witness_src.is_file():
        raise Refused(f"missing or non-regular lock witness input: {witness_src}")
    for rel, label in (
        (diag_rel, "diagnostic unit"),
        (links_rel, "rule links unit"),
        (witness_rel, "lock witness unit"),
    ):
        dest = root / rel
        if dest.is_symlink():
            raise Refused(f"symlinked {label}: {dest}")
        if dest.exists() and not dest.is_file():
            raise Refused(f"expected a regular {label} file: {dest}")
    try:
        doc = gen_units(root, write=True)
    except (OSError, ValueError, SystemExit) as exc:
        raise Refused(str(exc)) from exc
    staged = {
        root / diag_rel: doc["diag_data"],
        root / links_rel: doc["rule_links"],
        root / witness_rel: doc["lock_witness_data"],
    }
    for path, expected in staged.items():
        if _sha256_bytes(_read_regular_nofollow(path)) != expected:
            raise Refused(f"generated compiler unit changed after staging: {path}")
    return staged


def build_all(root: Path = ROOT, *, cache_root: Path | None = None) -> dict[str, tuple[bytes, str, str, bool]]:
    """Return {tool: (binary_bytes, binary_sha256, inputs_sha256, cache_hit)} via NativeBuildCache."""
    _ensure_paths()
    from tools.compiler_cycle import development, session as producer
    from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.seed import read_sources

    with NativeBuildCache.open(cache_root, repo=root) as cache, tempfile.TemporaryDirectory(
        prefix="hirsel-source-tools-"
    ) as tmp:
        generated = _stage_generated_units(root, cache)
        compiler_manifest, _ = read_sources(root / "compiler")
        compiler_hex = compiler_manifest["manifest_sha256"]
        expected_inputs = {name: inputs_fingerprint(root, name) for name in TOOLS}
        work = Path(tmp)
        os.chmod(work, 0o700)
        dev_work = work / "dev"
        dev_work.mkdir(mode=0o700)
        loaded = development.open_development(dev_work)
        driver_state: list[tuple[Path, str]] = []

        def ensure_driver() -> tuple[Path, str]:
            if not driver_state:
                dest = work / "driver"
                built = producer.cached_driver(cache, root / "compiler", dest)
                driver_state.append((dest, built.digest))
            return driver_state[0]

        def tool_spec(name: str, inputs_hex: str) -> ComponentSpec:
            return ComponentSpec(
                name=f"source-tools.{name}",
                units=(("inputs", inputs_hex.encode("ascii")),),
                deps=(
                    ("compiler", compiler_hex),
                    ("descriptor", development.DESCRIPTOR),
                    ("inputs", inputs_hex),
                    ("shell", development.SHELL),
                ),
            )

        def emit_reader(_seed: dict, _units: list[tuple[str, bytes]], _work: Path) -> bytes:
            driver, _ = ensure_driver()
            return _build_package(
                root, loaded["kit"], driver, root / "compiler", READER, READER, expected_inputs[READER]
            )

        def emit_binder(_seed: dict, _units: list[tuple[str, bytes]], build_work: Path) -> bytes:
            driver, driver_digest = ensure_driver()
            return _build_binder(root, loaded["kit"], driver, driver_digest, build_work, expected_inputs[BINDER])

        def build_fixture(name: str, pkg_rel: Path):
            def emit(_seed: dict, _units: list[tuple[str, bytes]], _work: Path) -> bytes:
                driver, _ = ensure_driver()
                return _build_package(
                    root, loaded["kit"], driver, root / pkg_rel, ".", name, expected_inputs[name]
                )
            return emit

        results = {
            READER: cache.build_component(tool_spec(READER, expected_inputs[READER]), producer=loaded, builder=emit_reader),
            BINDER: cache.build_component(tool_spec(BINDER, expected_inputs[BINDER]), producer=loaded, builder=emit_binder),
        }
        for name, (pkg_rel, _label) in FIXTURE_PACKAGES.items():
            results[name] = cache.build_component(
                tool_spec(name, expected_inputs[name]), producer=loaded, builder=build_fixture(name, pkg_rel)
            )

    for path, expected in generated.items():
        if _sha256_bytes(_read_regular_nofollow(path)) != expected:
            raise Refused(f"generated compiler unit changed during build or lookup: {path}")
    for role in TOOLS:
        res = results[role]
        if inputs_fingerprint(root, role) != expected_inputs[role]:
            raise Refused(f"{role} inputs changed during lookup")
        validate_binary(res.data, role=role, expected_sha256=res.digest, require_abi=True)
    return {
        role: (results[role].data, results[role].digest, expected_inputs[role], results[role].hit)
        for role in TOOLS
    }


def stage(root: Path = ROOT, *, cache_root: Path | None = None) -> dict[str, Path] | None:
    """Ensure tools/buck2/toolchains holds verified native Hirsel source tools.

    Uses NativeBuildCache when the Linux x86-64 development producer is installed.
    Without it, refuses symlinked, malformed, tampered, half-staged, or stale files,
    and returns None when absent so unrelated targets remain buildable.
    """
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused
    from tools.lib.atomic import atomic_write_bytes

    paths = staged_paths(root)
    for name, (binary_path, receipt_path) in paths.items():
        for path in (binary_path, receipt_path):
            if path.is_symlink():
                raise Refused(f"symlinked {name} artifact: {path}")

    state = None
    try:
        from tools.compiler_cycle import development

        state = development.state_path()
    except (ImportError, Refused):
        state = None

    if state is None or not state.is_dir():
        present = [p for pair in paths.values() for p in pair if p.exists()]
        if not present:
            return None
        for name, (binary_path, receipt_path) in paths.items():
            _validate_staged_pair(name, binary_path, receipt_path, inputs_fingerprint(root, name))
        return {name: pair[0] for name, pair in paths.items()}

    built = build_all(root, cache_root=cache_root)
    out: dict[str, Path] = {}
    for name, (data, binary_hex, inputs_hex, _hit) in built.items():
        binary_path, receipt_path = paths[name]
        receipt = format_receipt(binary_hex, inputs_hex)
        binary_ok = (
            binary_path.is_file()
            and not binary_path.is_symlink()
            and os.access(binary_path, os.X_OK)
            and binary_path.read_bytes() == data
        )
        receipt_ok = (
            receipt_path.is_file()
            and not receipt_path.is_symlink()
            and receipt_path.read_bytes() == receipt
        )
        if not binary_ok:
            atomic_write_bytes(binary_path, data, mode=0o555)
        if not receipt_ok:
            atomic_write_bytes(receipt_path, receipt, mode=0o444)
        out[name] = binary_path
    return out


def verify(root: Path = ROOT, *, cache_root: Path | None = None) -> dict[str, dict]:
    """Build (or reuse) both tools and exercise their real protocols and pin controls."""
    _ensure_paths()
    import registered_shell
    import runpy
    import unittest
    from tools.lib.atomic import atomic_write_bytes

    results = build_all(root, cache_root=cache_root)
    with tempfile.TemporaryDirectory(prefix="hirsel-source-tools-verify-") as tmp:
        work = Path(tmp)
        reader_path = work / READER
        binder_path = work / BINDER
        atomic_write_bytes(reader_path, results[READER][0], mode=0o500)
        atomic_write_bytes(binder_path, results[BINDER][0], mode=0o500)

        archive = (
            b"\x07\x00\x06\x00\x17github.com/example/leaf\x01\x00\x00\x00\x09charge-v1"
            b"\x80\x80\x80\x08\x80\x80\x80 \x80 \x80\x80\x80\x10\x00\x02\x10src/empty.hirsel"
            b"\x01\x05empty\x00\x0esrc/one.hirsel\x01\x04leaf\x0d// \xe7\x8c\xab\x0a// \xce\xb1\x0a\x00\x00"
        )
        registered_shell.check_reader_frames(reader_path, archive, b"// \xe7\x8c\xab\n// \xce\xb1\n")

        prev_binder = os.environ.get("SOURCE_BINDER")
        os.environ["SOURCE_BINDER"] = str(binder_path)
        try:
            law = runpy.run_path(str(root / "tools/tests/source_worker_pins.py"))
            suite = unittest.TestSuite([law["SourcePins"]("test_multiple_records_and_invalid_inputs")])
            verdict = unittest.TextTestRunner(verbosity=2).run(suite)
            if not verdict.wasSuccessful() or verdict.testsRun != 1:
                raise SystemExit("source_worker_pins verification failed")
        finally:
            if prev_binder is None:
                os.environ.pop("SOURCE_BINDER", None)
            else:
                os.environ["SOURCE_BINDER"] = prev_binder

        digest = hashlib.sha256(
            registered_shell.words(16) + b"hirsel.worker.v1" + registered_shell.words(len(results[READER][0]))
            + results[READER][0]
        ).digest()
        pin = subprocess.run([binder_path, str(len(results[READER][0]))], input=results[READER][0], capture_output=True)
        if (pin.returncode, pin.stdout, pin.stderr) != (0, digest, b""):
            raise SystemExit(f"binder registration mismatch: rc={pin.returncode} err={pin.stderr!r}")

        codec_path = work / PACKAGE_CODEC
        atomic_write_bytes(codec_path, results[PACKAGE_CODEC][0], mode=0o500)
        seeds = subprocess.run([codec_path, "seeds"], env={}, capture_output=True)
        if seeds.returncode != 0 or seeds.stderr:
            raise SystemExit(f"{PACKAGE_CODEC} seeds failed: rc={seeds.returncode} err={seeds.stderr!r}")
        seed_list = seeds.stdout.decode("ascii").splitlines()
        if len(seed_list) != 2:
            raise SystemExit(f"{PACKAGE_CODEC} expected 2 seeds, got {seed_list!r}")
        lengths = []
        for seed in seed_list:
            gen = subprocess.run([codec_path, "first", seed], env={}, capture_output=True)
            if gen.returncode != 0 or gen.stderr:
                raise SystemExit(f"{PACKAGE_CODEC} first {seed} failed: rc={gen.returncode} err={gen.stderr!r}")
            lengths.append(len(gen.stdout))
        if lengths != [10960, 11299]:
            raise SystemExit(f"{PACKAGE_CODEC} unexpected first-seed lengths {lengths!r}")
        bad_seed = subprocess.run([codec_path, "first", "not-a-seed"], env={}, capture_output=True)
        if bad_seed.returncode == 0:
            raise SystemExit(f"{PACKAGE_CODEC} accepted invalid seed")

        cmd_laws_path = work / COMMAND_LAWS
        atomic_write_bytes(cmd_laws_path, results[COMMAND_LAWS][0], mode=0o500)
        manifest = subprocess.run([cmd_laws_path, "model-manifest"], env={}, capture_output=True)
        if manifest.returncode != 0 or manifest.stderr or b"std" not in manifest.stdout:
            raise SystemExit(f"{COMMAND_LAWS} model-manifest failed: rc={manifest.returncode} err={manifest.stderr!r}")
        refusals = subprocess.run([cmd_laws_path, "refusal-list"], env={}, capture_output=True)
        if refusals.returncode != 0 or refusals.stderr or len(refusals.stdout.decode("utf-8").splitlines()) != 13:
            raise SystemExit(f"{COMMAND_LAWS} refusal-list failed: rc={refusals.returncode} err={refusals.stderr!r}")
        preloads = "".join(f'<link rel="modulepreload" href="/m{i}.js">' for i in range(8))
        imports = ",".join(f'"m{i}":"/m{i}.js"' for i in range(8))
        valid_html = f'{preloads}<script type="importmap">{{"imports":{{{imports}}}}}</script>'.encode("utf-8")
        bad_html = f'{preloads}<script type="importmap">{{"imports":{{"m0":"/m0.js",bad}}}}</script>'.encode("utf-8")
        want_urls = [f"/m{i}.js" for i in range(8)]
        for step, html, expect_ok in (("valid-1", valid_html, True), ("bad", bad_html, False), ("valid-2", valid_html, True)):
            check = subprocess.run([cmd_laws_path, "assets-check-html", "root"], input=html, env={}, capture_output=True)
            if expect_ok:
                if check.returncode != 0 or check.stderr or check.stdout.decode("utf-8").splitlines() != want_urls:
                    raise SystemExit(f"{COMMAND_LAWS} importmap {step} failed: rc={check.returncode} out={check.stdout!r} err={check.stderr!r}")
            elif check.returncode == 0:
                raise SystemExit(f"{COMMAND_LAWS} accepted invalid importmap JSON")

    return {
        name: {"bytes": len(data), "sha256": digest, "hit": hit}
        for name, (data, digest, _inputs, hit) in results.items()
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", action="store_true", help="Stage verified native source tools for Buck2")
    parser.add_argument("--verify", action="store_true", help="Exercise the reader protocol and binder pin laws")
    parser.add_argument("--cache", type=Path, help="Optional explicit NativeBuildCache directory")
    args = parser.parse_args()
    if not args.stage and not args.verify:
        parser.error("pass --stage and/or --verify")
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    try:
        if args.stage:
            staged = stage(ROOT, cache_root=args.cache)
            if staged is None:
                raise SystemExit("source_tools: Linux x86-64 development producer is not installed")
            for name in TOOLS:
                print(staged[name])
        if args.verify:
            summary = verify(ROOT, cache_root=args.cache)
            for name in TOOLS:
                row = summary[name]
                print(f"{name}: {row['bytes']} B sha256={row['sha256']} hit={row['hit']}")
    except (OSError, Refused, ValueError) as exc:
        raise SystemExit(f"source_tools: {exc}") from exc


if __name__ == "__main__":
    main()
