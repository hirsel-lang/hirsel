"""Build, cache, stage, and verify the checked Hirsel diagnostic catalogue generator and explain path."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
DIAG_DIR = ROOT / "compiler/hirsel-core-diag"
DIAG_SOURCES = ("types.hirsel", "spec.hirsel", "cases.hirsel", "codec.hirsel", "explain.hirsel")
DIAG_STD = (
    "string-find",
    "string-unicode",
    "string",
    "char",
    "list",
    "int",
    "path_pattern",
    "path",
    "file",
    "dir",
    "io",
    "sha256",
)
GENERATOR_LIMIT = 8 << 20
CLI_LIMIT = 12 << 20
STAGED_REL = Path("tools/buck2/toolchains/core-diag-catalogue.dat")
_HEX64 = re.compile(r"^[0-9a-f]{64}$")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def diag_units(root: Path = ROOT) -> list[tuple[str, bytes]]:
    """The checked Hirsel diagnostic library units (std-only dependency)."""
    diag_dir = root / "compiler/hirsel-core-diag"
    return [("diag", (diag_dir / name).read_bytes()) for name in DIAG_SOURCES]


def std_units(root: Path = ROOT) -> list[tuple[str, bytes]]:
    return [
        (f"std.{stem.partition('-')[0]}", (root / f"core/std/{stem}.hirsel").read_bytes())
        for stem in DIAG_STD
    ]


def generator_units(root: Path = ROOT) -> list[tuple[str, bytes]]:
    return std_units(root) + diag_units(root) + [
        ("main", (root / "compiler/hirsel-core-diag/generator.hirsel").read_bytes())
    ]


def build_generator(compiler: str, kit: tuple[bytes, str], out: Path, root: Path = ROOT) -> Path:
    """Compile the standalone Hirsel diagnostic catalogue generator under Direct."""
    from registered_shell import standalone

    return standalone(
        compiler, kit, generator_units(root), ["--grant", "ReadOnlyDir=."], out, GENERATOR_LIMIT
    )


def run_generator(generator: Path, repo: Path = ROOT, mode: tuple[str, ...] = (), timeout: int = 60) -> bytes:
    """Run the compiled Hirsel generator read-only in bwrap against repo and return stdout bytes."""
    cmd = [
        "bwrap",
        "--unshare-all",
        "--die-with-parent",
        "--new-session",
        "--ro-bind", "/usr", "/usr",
        "--ro-bind", "/lib", "/lib",
        "--ro-bind", "/lib64", "/lib64",
        "--ro-bind", str(generator), "/gen",
        "--ro-bind", str(repo), "/repo",
        "--chdir", "/repo",
        "/gen",
        *mode,
    ]
    res = subprocess.run(cmd, capture_output=True, env={}, timeout=timeout)
    if res.returncode != 0 or res.stderr:
        raise SystemExit(
            f"diag generator failed (rc={res.returncode}): {res.stderr.decode(errors='replace').strip()}"
        )
    return res.stdout


def _ensure_paths() -> None:
    for entry in (str(ROOT / "tools/self-hosting"), str(ROOT)):
        if entry not in sys.path:
            sys.path.insert(0, entry)


def inputs_fingerprint(root: Path = ROOT) -> str:
    """Deterministic SHA-256 of the spec Markdown and front-end case sources."""
    h = hashlib.sha256()
    h.update(b"hirsel.core-diag.inputs.v1\0")
    spec_root = root / "docs/spec"
    for name in sorted(p.name for p in spec_root.iterdir() if p.is_file() and p.name.endswith(".md")):
        h.update(b"\0spec:")
        h.update(name.encode("utf-8"))
        h.update(b"\0")
        h.update((spec_root / name).read_bytes())
    cases_root = root / "core/front/cases"
    case_rels = sorted(
        p.relative_to(cases_root).as_posix()
        for p in cases_root.rglob("*.hirsel")
        if p.is_file()
    )
    for rel in case_rels:
        h.update(b"\0case:")
        h.update(rel.encode("utf-8"))
        h.update(b"\0")
        h.update((cases_root / rel).read_bytes())
    return h.hexdigest()


def _take_usize(buf: bytes, pos: int) -> tuple[int, int]:
    from tools.compiler_cycle.errors import Refused

    nl = buf.find(b"\n", pos)
    if nl == -1:
        raise Refused("malformed diagnostic catalogue: missing length")
    head = buf[pos:nl]
    if not head or not head.isdigit():
        raise Refused("malformed diagnostic catalogue: invalid length")
    return int(head), nl + 1


def _take_str(buf: bytes, pos: int) -> tuple[str, int]:
    from tools.compiler_cycle.errors import Refused

    n, pos = _take_usize(buf, pos)
    end = pos + n
    if end >= len(buf) or buf[end : end + 1] != b"\n":
        raise Refused("malformed diagnostic catalogue: truncated field")
    try:
        value = buf[pos:end].decode("utf-8")
    except UnicodeDecodeError as exc:
        raise Refused("malformed diagnostic catalogue: invalid UTF-8") from exc
    return value, end + 1


def validate_catalogue_data(
    data: bytes, *, expected_inputs: str | None = None
) -> tuple[str, int, int]:
    """Strictly validate framed `hirsel-diag-v1` catalogue bytes and optional input digest."""
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused

    if not data.startswith(b"hirsel-diag-v1\ninputs "):
        raise Refused("malformed diagnostic catalogue: invalid header")
    nl = data.find(b"\n", 15)
    if nl == -1:
        raise Refused("malformed diagnostic catalogue: missing inputs digest")
    try:
        inputs_hex = data[22:nl].decode("ascii")
    except UnicodeDecodeError as exc:
        raise Refused("malformed diagnostic catalogue: non-ASCII inputs digest") from exc
    if not _HEX64.match(inputs_hex):
        raise Refused("malformed diagnostic catalogue: invalid inputs digest")
    if expected_inputs is not None and inputs_hex != expected_inputs:
        raise Refused(
            f"stale diagnostic catalogue: inputs {inputs_hex} differ from current {expected_inputs}"
        )

    pos = nl + 1
    rules_s, pos = _take_str(data, pos)
    examples_s, pos = _take_str(data, pos)
    if pos != len(data):
        raise Refused("malformed diagnostic catalogue: unexpected trailing bytes")

    rb = rules_s.encode("utf-8")
    rpos = 0
    rule_count, rpos = _take_usize(rb, rpos)
    if rule_count == 0:
        raise Refused("malformed diagnostic catalogue: empty rule list")
    prev_id: str | None = None
    for _ in range(rule_count):
        rid, rpos = _take_str(rb, rpos)
        _, rpos = _take_str(rb, rpos)
        _, rpos = _take_str(rb, rpos)
        _, rpos = _take_str(rb, rpos)
        stmt, rpos = _take_str(rb, rpos)
        if not rid or not stmt:
            raise Refused("malformed diagnostic catalogue: empty rule id or statement")
        if prev_id is not None and rid <= prev_id:
            raise Refused("malformed diagnostic catalogue: rules are not strictly sorted")
        prev_id = rid
    call_count, rpos = _take_usize(rb, rpos)
    for _ in range(call_count):
        _, rpos = _take_str(rb, rpos)
        for _ in range(5):
            _, rpos = _take_str(rb, rpos)
    if rpos != len(rb):
        raise Refused("malformed diagnostic catalogue: trailing bytes in rules section")

    eb = examples_s.encode("utf-8")
    epos = 0
    src_count, epos = _take_usize(eb, epos)
    for _ in range(src_count):
        _, epos = _take_str(eb, epos)
    ex_count, epos = _take_usize(eb, epos)
    prev_key: tuple[str, str] | None = None
    for _ in range(ex_count):
        eid, epos = _take_str(eb, epos)
        shape, epos = _take_str(eb, epos)
        idx, epos = _take_usize(eb, epos)
        _, epos = _take_str(eb, epos)
        if idx >= src_count:
            raise Refused("malformed diagnostic catalogue: example source index out of range")
        key = (eid, shape)
        if prev_key is not None and key <= prev_key:
            raise Refused("malformed diagnostic catalogue: examples are not strictly sorted")
        prev_key = key
        acount, epos = _take_usize(eb, epos)
        for _ in range(acount):
            _, epos = _take_str(eb, epos)
    if epos != len(eb):
        raise Refused("malformed diagnostic catalogue: trailing bytes in examples section")
    return inputs_hex, rule_count, ex_count


def stage(root: Path = ROOT) -> Path | None:
    """Ensure tools/buck2/toolchains/core-diag-catalogue.dat holds verified Hirsel-generated data.

    Uses the shared authenticated NativeBuildCache when the development producer is installed.
    On hosts without the development producer, refuses bogus or stale staged files and returns
    None when absent so unrelated targets remain buildable.
    """
    _ensure_paths()
    from tools.compiler_cycle.errors import Refused
    from tools.lib.atomic import atomic_write_bytes

    dest = root / STAGED_REL
    if dest.is_symlink():
        raise Refused(f"symlinked diagnostic catalogue: {dest}")
    inputs_digest = inputs_fingerprint(root)
    state = None
    try:
        from tools.compiler_cycle import development

        state = development.state_path()
    except (ImportError, Refused):
        state = None
    if state is None or not state.is_dir():
        if not dest.exists():
            return None
        if not dest.is_file():
            raise Refused(f"expected a regular diagnostic catalogue file: {dest}")
        validate_catalogue_data(dest.read_bytes(), expected_inputs=inputs_digest)
        return dest

    from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache

    gen_spec = ComponentSpec(
        name="core-diag.generator",
        units=tuple(generator_units(root)),
        flags=("--grant", "ReadOnlyDir=."),
    )
    with NativeBuildCache.open() as build_cache:
        gen_res = build_cache.build_component(gen_spec)
        if len(gen_res.data) > GENERATOR_LIMIT:
            raise Refused(
                f"core-diag generator exceeds {GENERATOR_LIMIT}-byte budget ({len(gen_res.data)})"
            )

        def emit_catalogue(producer: dict, _units: list[tuple[str, bytes]], work: Path) -> bytes:
            gen_path = work / "generator"
            atomic_write_bytes(gen_path, gen_res.data, mode=0o500)
            development.check_image(producer["kit"], gen_path, "core-diag.generator")
            raw = run_generator(gen_path, repo=root, mode=("--data",))
            if inputs_fingerprint(root) != inputs_digest:
                raise Refused("diagnostic catalogue inputs changed during generation")
            validate_catalogue_data(raw, expected_inputs=inputs_digest)
            return raw

        cat_spec = ComponentSpec(
            name="core-diag.catalogue.dat",
            units=(("inputs", inputs_digest.encode("ascii")),),
            deps=(("generator", gen_res.digest), ("inputs", inputs_digest)),
        )
        cat_res = build_cache.build_component(cat_spec, builder=emit_catalogue)

    if inputs_fingerprint(root) != inputs_digest:
        raise Refused("diagnostic catalogue inputs changed during lookup")
    validate_catalogue_data(cat_res.data, expected_inputs=inputs_digest)
    if dest.is_file() and dest.read_bytes() == cat_res.data:
        return dest
    atomic_write_bytes(dest, cat_res.data, mode=0o444)
    return dest


def run_laws(root: Path = ROOT) -> dict:
    """Run compiler/hirsel-core-diag package laws through the staged development CLI."""
    import dev_entry

    dev_entry.stage()
    res = subprocess.run(
        [str(root / "tools/hirsel"), "test", "hirsel-core-diag"],
        cwd=root / "compiler",
        capture_output=True,
        text=True,
        timeout=120,
    )
    if res.returncode != 0 or res.stderr:
        raise SystemExit(f"diag package laws failed: rc={res.returncode} out={res.stdout!r} err={res.stderr!r}")
    passed = [line for line in res.stdout.splitlines() if line.startswith("pass executed ")]
    if not passed:
        raise SystemExit(f"diag package laws executed 0 tests: out={res.stdout!r}")
    return {"passed": len(passed)}


def invoke_cli(program: Path, argv: list[str], work: Path) -> tuple[int, bytes, bytes]:
    with tempfile.TemporaryDirectory(dir=work) as cwd:
        env = {"PATH": "/usr/bin:/bin", "HOME": cwd, "TMPDIR": cwd, "HIRSEL_OFFLINE": "1"}
        res = subprocess.run([str(program), *argv], cwd=cwd, env=env, capture_output=True, timeout=30)
        return res.returncode, res.stdout, res.stderr


def verify_live_explain(cli: Path, work: Path) -> dict:
    """Drive explain list, named/shape, call rules, unasserted fallback, guides, library guidance, JSON, and refusals."""
    rc, out, err = invoke_cli(cli, ["explain", "--list", "--json"], work)
    assert rc == 0 and not err, (rc, err)
    listed = json.loads(out)
    assert listed["command"] == "explain" and listed["exit"] == 0
    rules = listed["result"]
    assert len(rules) > 300
    by_id = {r["id"]: r for r in rules}
    assert by_id["LANG-7"]["title"] == "Names" and by_id["LANG-7"]["anchor"] == "lang-7-names"
    assert by_id["LANG-7"]["spec_file"] == "docs/spec/language.md"

    rc, out, err = invoke_cli(cli, ["explain", "--list"], work)
    assert rc == 0 and not err and len(out.decode().splitlines()) == len(rules)

    rc, out, err = invoke_cli(cli, ["explain", "OWN-7", "--shape", "unmarked | mut", "--json"], work)
    assert rc == 0 and not err
    own_mut = json.loads(out)["result"]
    rc, out, err = invoke_cli(cli, ["explain", "OWN-7", "--shape", "view | take", "--json"], work)
    assert rc == 0 and not err
    own_view = json.loads(out)["result"]
    assert own_mut["example"]["path"] != own_view["example"]["path"]

    rc, out, err = invoke_cli(cli, ["explain", "LANG-17", "--shape", "missing_pattern", "--json"], work)
    assert rc == 0 and not err
    l17 = json.loads(out)["result"]
    assert any(a.endswith(" | missing_pattern") for a in l17["example"]["assertions"])

    shape = "core@1/core/String | u64"
    rc, out, err = invoke_cli(cli, ["explain", "LANG-21", "--shape", shape, "--json"], work)
    assert rc == 0 and not err
    l21_j = json.loads(out)["result"]
    assert l21_j["shape"] == shape and "example" not in l21_j
    rc, out, err = invoke_cli(cli, ["explain", "LANG-21", "--shape", shape], work)
    assert rc == 0 and not err
    assert f'No asserted example for shape "{shape}"; showing the rule\'s example.' in out.decode()
    assert "One example (" in out.decode()

    for call_shape, prefix in (
        ("call.arity", "A call has exactly one argument"),
        ("call.shared_type", "A parameter determined twice"),
        ("call.waits", "A callable fits a callable type"),
        ("call.parameter_mode", "A callable fits a callable type"),
    ):
        rc, out, err = invoke_cli(cli, ["explain", "LANG-11", "--shape", call_shape, "--json"], work)
        assert rc == 0 and not err
        call_res = json.loads(out)["result"]
        assert call_res["statement"].startswith(prefix), (call_shape, call_res["statement"][:80])
        assert call_res["example"]["path"] == "core/front/cases/body/diag-call-comparison.hirsel"

    for topic in ("index", "primer", "first-day", "cookbook"):
        rc, out, err = invoke_cli(cli, ["explain", topic, "--json"], work)
        assert rc == 0 and not err and json.loads(out)["result"]["name"] == topic
    rc, out, err = invoke_cli(cli, ["explain", "debug-lines", "--json"], work)
    assert rc == 0 and not err and json.loads(out)["result"]["option"] == "--debug-lines"

    for name, mod in (("clock", "clock"), ("std.string", "string"), ("Bytes", "core"), ("net", "net"), ("Args", "args")):
        rc, out, err = invoke_cli(cli, ["explain", name, "--json"], work)
        assert rc == 0 and not err and json.loads(out)["result"]["module"] == mod

    refusals = [
        (["explain"], "explain requires a rule or --list"),
        (["explain", "--list", "LANG-7"], "explain --list takes no rule"),
        (["explain", "--shape", "x", "--list"], "explain --shape requires a specification rule"),
        (["explain", "--shape", "x", "index"], "explain --shape requires a specification rule"),
        (["explain", "LANG4"], "did you mean `LANG-4`?"),
        (["explain", "net.listen"], "the socket operation is `host.listen`"),
        (["explain", "not-a-rule"], "use `hirsel explain --list`"),
    ]
    for argv, snippet in refusals:
        rc, out, err = invoke_cli(cli, argv, work)
        assert rc == 2 and not out and snippet in err.decode(), (argv, rc, out, err)
        rc_j, out_j, err_j = invoke_cli(cli, [*argv, "--json"], work)
        assert rc_j == 2 and not err_j and snippet in json.loads(out_j)["error"]["message"]

    return {"rules": len(rules), "refusals_verified": len(refusals) * 2}


def build_cli_with_explain(
    compiler: str, kit: tuple[bytes, str], data_unit: bytes, out: Path
) -> Path:
    """Assemble the actual self-hosted Hirsel CLI with the Hirsel-generated diag_data unit."""
    import cli_args_differential
    from registered_shell import standalone

    return standalone(compiler, kit, cli_args_differential.units(data_unit), ["--dir", "."], out, CLI_LIMIT)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stage", action="store_true", help="Stage verified catalogue.dat using the shared development cache")
    parser.add_argument("--dev-input", type=Path, help="Optional explicit frozen development producer input dir")
    parser.add_argument("--pin", help="Independent SHA-256 of binding.json (defaults to development.PIN)")
    parser.add_argument("--work", type=Path, help="Private scratch directory")
    parser.add_argument("--emit-data", type=Path, help="Optional output path for generated diag_data.hirsel")
    parser.add_argument("--verify-cli", action="store_true", help="Also build and exercise the self-hosted CLI explain path")
    args = parser.parse_args()

    _ensure_paths()
    os.chdir(ROOT)
    if args.stage:
        path = stage(ROOT)
        if path is None:
            raise SystemExit("diag_catalogue: shared development producer is not installed")
        print(path)
        return

    from tools.compiler_cycle import declared, development
    from tools.compiler_cycle.errors import Refused

    if args.work is None:
        raise SystemExit("--work is required unless --stage is passed")
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    pin = args.pin or development.PIN

    if args.dev_input is not None:
        state = work / "state"
        dev = args.dev_input.resolve()
        if not (state / "producer").exists():
            declared.establish_declared(
                state, dev / "compiler", dev / "seed", dev / "shell", dev / "binding.json", pin
            )
        try:
            with tempfile.TemporaryDirectory(dir=work) as tmp:
                declared.open_declared(state, "0" * 64, dev / "compiler", Path(tmp))
        except Refused:
            pass
        else:
            raise SystemExit("wrong-pin control was not refused")
        open_prod = lambda tmp: declared.open_declared(state, pin, dev / "compiler", Path(tmp))
    else:
        open_prod = lambda tmp: development.open_development(Path(tmp))

    with tempfile.TemporaryDirectory(dir=work) as tmp:
        prod = open_prod(tmp)
        compiler = str(prod["path"])
        kit = prod["kit"]
        laws_info = run_laws(ROOT)
        gen = build_generator(compiler, kit, work / "diag-generator")
        data1 = run_generator(gen)
        data2 = run_generator(gen)
        assert data1 == data2, "non-deterministic diag_data generation"
        raw1 = run_generator(gen, mode=("--data",))
        raw2 = run_generator(gen, mode=("--data",))
        assert raw1 == raw2, "non-deterministic catalogue.dat generation"
        expected_inputs = inputs_fingerprint(ROOT)
        inputs_hex, rule_count, example_count = validate_catalogue_data(
            raw1, expected_inputs=expected_inputs
        )
        for bad, expected_in in (
            (b"bogus\n", None),
            (raw1 + b"extra", None),
            (raw1[:40], None),
            (raw1, "0" * 64),
        ):
            try:
                validate_catalogue_data(bad, expected_inputs=expected_in)
            except Refused:
                pass
            else:
                raise SystemExit("bogus/stale diagnostic catalogue was not refused")
        if args.emit_data is not None:
            args.emit_data.write_bytes(data1)
        receipt = {
            "pin": pin,
            "producer_sha256": prod["record"]["producer_sha256"],
            "laws": laws_info,
            "generator_bytes": gen.stat().st_size,
            "generator_sha256": sha256_bytes(gen.read_bytes()),
            "diag_data_bytes": len(data1),
            "diag_data_sha256": sha256_bytes(data1),
            "catalogue_dat_bytes": len(raw1),
            "catalogue_dat_sha256": sha256_bytes(raw1),
            "catalogue_inputs_sha256": inputs_hex,
            "catalogue_rules": rule_count,
            "catalogue_examples": example_count,
            "deterministic": True,
        }
        if args.verify_cli:
            cli = build_cli_with_explain(compiler, kit, data1, work / "hirsel-cli-explain")
            explain_info = verify_live_explain(cli, work)
            receipt["cli_bytes"] = cli.stat().st_size
            receipt["cli_sha256"] = sha256_bytes(cli.read_bytes())
            receipt["explain"] = explain_info
        print(json.dumps(receipt, indent=2))


if __name__ == "__main__":
    main()
