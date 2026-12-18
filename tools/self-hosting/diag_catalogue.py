"""Build and verify the checked Hirsel diagnostic catalogue generator, laws, and CLI explain path."""
import argparse
import hashlib
import json
import os
from pathlib import Path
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
)
GENERATOR_LIMIT = 4 << 20
CLI_LIMIT = 8 << 20


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def diag_units() -> list[tuple[str, bytes]]:
    """The checked Hirsel diagnostic library units (std-only dependency)."""
    return [("diag", (DIAG_DIR / name).read_bytes()) for name in DIAG_SOURCES]


def std_units() -> list[tuple[str, bytes]]:
    return [
        (f"std.{stem.partition('-')[0]}", (ROOT / f"core/std/{stem}.hirsel").read_bytes())
        for stem in DIAG_STD
    ]


def build_generator(compiler: str, kit: tuple[bytes, str], out: Path) -> Path:
    """Compile the standalone Hirsel diagnostic catalogue generator under Direct."""
    from registered_shell import standalone

    units = std_units() + diag_units() + [("main", (DIAG_DIR / "generator.hirsel").read_bytes())]
    return standalone(compiler, kit, units, ["--dir", "."], out, GENERATOR_LIMIT)


def run_generator(generator: Path, repo: Path = ROOT, timeout: int = 60) -> bytes:
    """Run the compiled Hirsel generator read-only in bwrap against repo and return the emitted diag_data unit."""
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
    ]
    res = subprocess.run(cmd, capture_output=True, env={}, timeout=timeout)
    if res.returncode != 0 or res.stderr:
        raise SystemExit(
            f"diag generator failed (rc={res.returncode}): {res.stderr.decode(errors='replace').strip()}"
        )
    return res.stdout


def run_laws(compiler: str, kit: tuple[bytes, str], work: Path) -> dict:
    """Compile and run compiler/hirsel-core-diag/laws.hirsel under Direct."""
    from registered_shell import standalone

    units = std_units() + diag_units() + [("main", (DIAG_DIR / "laws.hirsel").read_bytes())]
    prog = standalone(compiler, kit, units, [], work / "diag-laws", GENERATOR_LIMIT)
    res = subprocess.run([str(prog)], capture_output=True, env={}, timeout=30)
    if res.returncode != 0 or res.stdout != b"PASS core-diag laws\n" or res.stderr:
        raise SystemExit(f"diag laws failed: rc={res.returncode} out={res.stdout!r} err={res.stderr!r}")
    return {"bytes": prog.stat().st_size, "sha256": sha256_bytes(prog.read_bytes())}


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

    # Text --list
    rc, out, err = invoke_cli(cli, ["explain", "--list"], work)
    assert rc == 0 and not err and len(out.decode().splitlines()) == len(rules)

    # Named + shaped examples + unasserted fallback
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

    # Call-rule statement overrides (LANG-11)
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

    # Guides & debug-lines
    for topic in ("index", "primer", "first-day", "cookbook"):
        rc, out, err = invoke_cli(cli, ["explain", topic, "--json"], work)
        assert rc == 0 and not err and json.loads(out)["result"]["name"] == topic
    rc, out, err = invoke_cli(cli, ["explain", "debug-lines", "--json"], work)
    assert rc == 0 and not err and json.loads(out)["result"]["option"] == "--debug-lines"

    # Library guidance
    for name, mod in (("clock", "clock"), ("std.string", "string"), ("Bytes", "core"), ("net", "net"), ("Args", "args")):
        rc, out, err = invoke_cli(cli, ["explain", name, "--json"], work)
        assert rc == 0 and not err and json.loads(out)["result"]["module"] == mod

    # Refusals (text + JSON)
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

    base = cli_args_differential.units()
    main_mod, main_src = base[-1]
    assert main_mod == "main"
    if b"Explain() =>" in main_src:
        units = base[:-1] + diag_units() + [("diag_data", data_unit), (main_mod, main_src)]
    else:
        adapter = (
            b"\nfn explain_shape(commands: List[table.Command], request: parse.Request) -> Option[String] {\n"
            b"    for option in request.options {\n"
            b"        if commands[request.command].options[option.option].names[0] == \"--shape\" {\n"
            b"            return clone(option.value)\n"
            b"        }\n"
            b"    }\n"
            b"    None\n"
            b"}\n\n"
            b"fn explain_request(commands: List[table.Command], request: parse.Request, json: bool) -> render.Output {\n"
            b"    let shape = explain_shape(commands, request)\n"
            b"    let list_flag = parse.has_option(commands, request, \"--list\")\n"
            b"    let res = diag.explain_run(\n"
            b"        diag_data.rules_text(),\n"
            b"        diag_data.examples_text(),\n"
            b"        diag_data.guides_text(),\n"
            b"        diag_data.modules_text(),\n"
            b"        request.positional,\n"
            b"        shape,\n"
            b"        list_flag,\n"
            b"        json,\n"
            b"        \"main\",\n"
            b"    )\n"
            b"    render.Output(status: res.status, out: clone(res.out), err: clone(res.err))\n"
            b"}\n"
        )
        patched = main_src.replace(
            b"                Fmt() => supplied.fmt_request(commands, request),\n",
            b"                Fmt() => supplied.fmt_request(commands, request),\n"
            b"                Explain() => Done(explain_request(commands, request, json)),\n",
        ) + adapter
        assert patched != main_src, "could not locate Fmt() arm in compiler/hirsel-cli-args/main.hirsel"
        units = base[:-1] + diag_units() + [("diag_data", data_unit), (main_mod, patched)]
    return standalone(compiler, kit, units, ["--dir", "."], out, CLI_LIMIT)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dev-input", type=Path, required=True, help="Frozen development producer input dir")
    parser.add_argument("--pin", required=True, help="Independent SHA-256 of binding.json")
    parser.add_argument("--work", type=Path, required=True, help="Private scratch directory")
    parser.add_argument("--emit-data", type=Path, help="Optional output path for generated diag_data.hirsel")
    parser.add_argument("--verify-cli", action="store_true", help="Also build and exercise the self-hosted CLI explain path")
    args = parser.parse_args()

    sys.path[:0] = [str(ROOT / "tools/self-hosting"), str(ROOT)]
    from tools.compiler_cycle import declared
    from tools.compiler_cycle.errors import Refused

    os.chdir(ROOT)
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    state = work / "state"
    dev = args.dev_input.resolve()
    if not (state / "producer").exists():
        declared.establish_declared(
            state, dev / "compiler", dev / "seed", dev / "shell", dev / "binding.json", args.pin
        )

    # Wrong-pin control
    try:
        with tempfile.TemporaryDirectory(dir=work) as tmp:
            declared.open_declared(state, "0" * 64, dev / "compiler", Path(tmp))
    except Refused:
        pass
    else:
        raise SystemExit("wrong-pin control was not refused")

    with tempfile.TemporaryDirectory(dir=work) as tmp:
        prod = declared.open_declared(state, args.pin, dev / "compiler", Path(tmp))
        compiler = str(prod["path"])
        kit = prod["kit"]
        laws_info = run_laws(compiler, kit, work)
        gen = build_generator(compiler, kit, work / "diag-generator")
        data1 = run_generator(gen)
        data2 = run_generator(gen)
        assert data1 == data2, "non-deterministic diag_data generation"
        if args.emit_data is not None:
            args.emit_data.write_bytes(data1)
        receipt = {
            "pin": args.pin,
            "producer_sha256": prod["record"]["producer_sha256"],
            "laws": laws_info,
            "generator_bytes": gen.stat().st_size,
            "generator_sha256": sha256_bytes(gen.read_bytes()),
            "diag_data_bytes": len(data1),
            "diag_data_sha256": sha256_bytes(data1),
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
