#!/usr/bin/env python3
"""Native standalone `hirsel eval` laws."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for p in (ROOT, HERE):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

from tools.compiler_cycle.cache import staged_hirsel

CLEAN_ENV = {"PATH": "/usr/bin:/bin", "HOME": "/nonexistent"}


def run_eval(binary, args, *, cwd, stdin_text=None):
    return subprocess.run(
        [str(binary), "eval", *args],
        cwd=cwd,
        input=stdin_text,
        text=True,
        capture_output=True,
        env=CLEAN_ENV,
    )


def expect_json(proc, expected_rc):
    assert proc.returncode == expected_rc, (
        f"rc={proc.returncode} != {expected_rc}\nstdout={proc.stdout!r}\nstderr={proc.stderr!r}"
    )
    assert proc.stderr == "", f"unexpected stderr in --json mode: {proc.stderr!r}"
    data = json.loads(proc.stdout)
    assert data["exit_code"] == expected_rc, data
    return data


def test_pure_expressions(binary, tmp):
    p = run_eval(binary, ["1u64 + 2u64 * 3u64"], cwd=tmp)
    assert p.returncode == 0 and p.stdout == "7\n" and p.stderr == "", (p.returncode, p.stdout, p.stderr)

    data = expect_json(run_eval(binary, ["1u64 + 2u64 * 3u64", "--json"], cwd=tmp), 0)
    assert data["value"] == "7" and data["json"] == 7, data
    assert data["receipt"]["status"] == "complete", data
    assert data["receipt"]["steps"] > 0 and data["receipt"]["peak_bytes"] > 0, data

    # Strings and escapes
    data = expect_json(run_eval(binary, ['"hirsel"', "--json"], cwd=tmp), 0)
    assert data["value"] == '"hirsel"' and data["json"] == "hirsel", data

    data = expect_json(run_eval(binary, ['"a\\nb\\"c"', "--json"], cwd=tmp), 0)
    assert data["value"] == '"a\\nb\\"c"' and data["json"] == 'a\nb"c', data

    # Signed integers including extremes
    data = expect_json(run_eval(binary, ["(-42i64)", "--json"], cwd=tmp), 0)
    assert data["value"] == "-42" and data["json"] == -42, data

    data = expect_json(run_eval(binary, ["(-127i8 - 1i8)", "--json"], cwd=tmp), 0)
    assert data["value"] == "-128" and data["json"] == -128, data

    data = expect_json(
        run_eval(binary, ["(-9223372036854775807i64 - 1i64)", "--json"], cwd=tmp), 0
    )
    assert data["value"] == "-9223372036854775808" and data["json"] == -9223372036854775808, data

    # Bool, char, unit, float, bytes, tuple, list, Option, Result
    data = expect_json(run_eval(binary, ["true", "--json"], cwd=tmp), 0)
    assert data["value"] == "true" and data["json"] is True, data

    data = expect_json(run_eval(binary, ["'x'", "--json"], cwd=tmp), 0)
    assert data["value"] == "'x'" and data["json"] == "x", data

    data = expect_json(run_eval(binary, ["()", "--json"], cwd=tmp), 0)
    assert data["value"] == "()" and data["json"] is None, data

    data = expect_json(run_eval(binary, ["1.5f64", "--json"], cwd=tmp), 0)
    assert data["value"] == "1.5" and data["json"] == 1.5, data

    data = expect_json(run_eval(binary, ["(-2.25f32)", "--json"], cwd=tmp), 0)
    assert data["value"] == "-2.25" and data["json"] == -2.25, data

    data = expect_json(run_eval(binary, ["float.from_bits64(0x7ff8000000000000)", "--json"], cwd=tmp), 0)
    assert data["value"] == "NaN" and data["json"] is None, data

    data = expect_json(run_eval(binary, ['b"hi"', "--json"], cwd=tmp), 0)
    assert data["value"] == "[104, 105]" and data["json"] == [104, 105], data

    data = expect_json(run_eval(binary, ['(1u64, true, "ok")', "--json"], cwd=tmp), 0)
    assert data["value"] == '(1, true, "ok")' and data["json"] == [1, True, "ok"], data

    data = expect_json(run_eval(binary, ["[10u64, 20u64, 30u64]", "--json"], cwd=tmp), 0)
    assert data["value"] == "[10, 20, 30]" and data["json"] == [10, 20, 30], data

    data = expect_json(run_eval(binary, ["Some(42u64)", "--json"], cwd=tmp), 0)
    assert data["value"] == "Some(42)" and data["json"] == {"Some": 42}, data

    data = expect_json(run_eval(binary, ["let x: Option[u64] = None; x", "--json"], cwd=tmp), 0)
    assert data["value"] == "None" and data["json"] == "None", data

    data = expect_json(
        run_eval(binary, ['let x: Result[u64, String] = Ok(7u64); x', "--json"], cwd=tmp), 0
    )
    assert data["value"] == "Ok(7)" and data["json"] == {"Ok": 7}, data

    data = expect_json(
        run_eval(binary, ['let x: Result[u64, String] = Error("nope"); x', "--json"], cwd=tmp), 0
    )
    assert data["value"] == 'Error("nope")' and data["json"] == {"Error": "nope"}, data

    # std.* access in standalone eval
    data = expect_json(run_eval(binary, ["std.char.to_ascii_upper('h')", "--json"], cwd=tmp), 0)
    assert data["value"] == "'H'" and data["json"] == "H", data

    data = expect_json(run_eval(binary, ["std.char.is_ascii_digit('7')", "--json"], cwd=tmp), 0)
    assert data["value"] == "true" and data["json"] is True, data


def test_modules_and_user_types(binary, tmp):
    mod_src = (
        "type Pair { a: u64, b: bool }\n"
        "pub fn main() -> Pair { Pair(a: 42u64, b: true) }\n"
    )
    script = tmp / "pair.hirsel"
    script.write_text(mod_src)

    p = run_eval(binary, ["pair.hirsel"], cwd=tmp)
    assert p.returncode == 0 and p.stdout == "Pair(a: 42, b: true)\n" and p.stderr == "", (
        p.returncode, p.stdout, p.stderr
    )

    data = expect_json(run_eval(binary, ["pair.hirsel", "--json"], cwd=tmp), 0)
    assert data["value"] == "Pair(a: 42, b: true)" and data["json"] == {"a": 42, "b": True}, data

    # Generic record + sum variants (unit, unary, tuple, named)
    sum_src = (
        "type Wrap[T] { item: T }\n"
        "type Shape = Unit | One(u64) | Two(u64, bool) | Named(x: i64, y: i64)\n"
        "pub fn main() -> (Wrap[u64], Shape, Shape, Shape, Shape) {\n"
        "    (Wrap(item: 9u64), Unit, One(5u64), Two(1u64, true), Named(x: -3i64, y: 4i64))\n"
        "}\n"
    )
    shapes_file = tmp / "shapes.hirsel"
    shapes_file.write_text(sum_src)
    data = expect_json(run_eval(binary, ["shapes.hirsel", "--json"], cwd=tmp), 0)
    assert data["value"] == "(Wrap(item: 9), Unit, One(5), Two(1, true), Named(x: -3, y: 4))", data
    assert data["json"] == [
        {"item": 9},
        "Unit",
        {"One": 5},
        {"Two": [1, True]},
        {"Named": {"x": -3, "y": 4}},
    ], data


def test_in_package(binary, tmp):
    pkg = tmp / "my_pkg"
    pkg.mkdir()
    (pkg / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "local/my_pkg",\n'
        '    version: "1.0.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [\n'
        '        ("math.hirsel", "math"),\n'
        '    ],\n'
        '    dependencies: [],\n'
        ')\n'
    )
    (pkg / "hirsel.lock").write_text(
        '// hirsel.lock: written by hirsel; do not edit.\n'
        'pkg_v1.Lock(\n'
        '    packages: [\n'
        '        ("local/my_pkg@1", LockRow(\n'
        '            kind: Member(\n'
        '                version: "1.0.0",\n'
        '                dir: ".",\n'
        '            ),\n'
        '            edges: [],\n'
        '        )),\n'
        '    ],\n'
        ')\n'
    )
    (pkg / "math.hirsel").write_text(
        "pub type Point { x: i64, y: i64 }\n"
        "pub fn triple(n: u64) -> u64 { n * 3u64 }\n"
        "pub fn make_point(x: i64, y: i64) -> Point { Point(x: x, y: y) }\n"
    )

    data = expect_json(run_eval(binary, ["math.triple(14u64)", "--in-package", "my_pkg", "--json"], cwd=tmp), 0)
    assert data["value"] == "42" and data["json"] == 42, data

    data = expect_json(
        run_eval(binary, ["math.make_point(3i64, -4i64)", "--in-package", ".", "--json"], cwd=pkg), 0
    )
    assert data["value"] == "Point(x: 3, y: -4)" and data["json"] == {"x": 3, "y": -4}, data


def test_diagnostics_and_admission(binary, tmp):
    # E-L1: desk must not resolve in pure eval
    data = expect_json(run_eval(binary, ['desk.count(db, "notes")', "--json"], cwd=tmp), 1)
    assert "value" not in data and data["diagnostics"], data
    assert data["receipt"]["status"] == "diagnostics", data

    # Text mode diagnostic
    p = run_eval(binary, ["1u64 + true"], cwd=tmp)
    assert p.returncode == 1 and p.stdout == "" and "error" in p.stderr, (p.returncode, p.stdout, p.stderr)

    # Closed-graph admission refusal (`unique.new()`)
    data = expect_json(run_eval(binary, ["let _ = unique.new(); 1u64", "--json"], cwd=tmp), 1)
    assert data["diagnostics"][0]["rule"] == "EVAL-ADMIT", data
    assert "unique.new" in data["diagnostics"][0]["message"], data


def test_runtime_failures(binary, tmp):
    fail_file = tmp / "fail_mod.hirsel"
    fail_file.write_text('pub fn main() -> u64 { fail("replay event budget exhausted") }\n')
    data = expect_json(run_eval(binary, ["fail_mod.hirsel", "--json"], cwd=tmp), 2)
    assert data["receipt"]["status"] == "failed" and "value" not in data, data
    assert data["causes"], data

    # Constant underflow caught at check time
    data = expect_json(run_eval(binary, ["0u64 - 1u64", "--json"], cwd=tmp), 1)
    assert data["diagnostics"][0]["rule"] == "LANG-3", data

    # Runtime overflow & division by zero
    data = expect_json(run_eval(binary, ["let a = 0u64; a - 1u64", "--json"], cwd=tmp), 2)
    assert data["receipt"]["status"] == "failed" and data["causes"] == ["Overflow"], data

    p = run_eval(binary, ["let b = 0u64; 1u64 / b"], cwd=tmp)
    assert p.returncode == 2 and p.stdout == "" and p.stderr == "failed: Division\n", (
        p.returncode, p.stdout, p.stderr
    )


def test_resource_caps(binary, tmp):
    # Step limit
    loop_file = tmp / "loop_mod.hirsel"
    loop_file.write_text("pub fn main() -> u64 { let mut n = 0u64; while n < 1000u64 { n += 1u64 }; n }\n")
    data = expect_json(run_eval(binary, ["loop_mod.hirsel", "--step-limit", "50", "--json"], cwd=tmp), 3)
    assert data["receipt"]["status"] == "capped step-limit", data
    assert data["receipt"]["cap"] == "step-limit" and "value" not in data, data

    p = run_eval(binary, ["loop_mod.hirsel", "--step-limit", "50"], cwd=tmp)
    assert p.returncode == 3 and p.stdout == "" and p.stderr.startswith("capped step-limit ("), (
        p.returncode, p.stdout, p.stderr
    )

    # Byte limit
    data = expect_json(run_eval(binary, ["1u64 + 2u64", "--byte-limit", "64", "--json"], cwd=tmp), 3)
    assert data["receipt"]["cap"] == "byte-limit", data

    # Activations limit (deep recursion)
    rec_file = tmp / "rec_mod.hirsel"
    rec_file.write_text(
        "fn dive(n: u64) -> u64 { if n == 0u64 { 0u64 } else { 1u64 + dive(n - 1u64) } }\n"
        "pub fn main() -> u64 { dive(200u64) }\n"
    )
    data = expect_json(run_eval(binary, ["rec_mod.hirsel", "--json"], cwd=tmp), 3)
    assert data["receipt"]["cap"] == "activations", data


def test_flag_validation_and_dev_forwarding(binary, tmp):
    p = run_eval(binary, [], cwd=tmp)
    assert p.returncode == 2 and "requires an expression" in p.stderr, (p.returncode, p.stderr)

    # Bare `-` matches Rust `hirsel-cli-args` parser refusal (`cli_args_differential.py`)
    p = run_eval(binary, ["-"], cwd=tmp)
    assert p.returncode == 2 and "unknown option `-` for eval" in p.stderr, (p.returncode, p.stderr)

    p = run_eval(binary, ["1u64", "--step-limit", "0"], cwd=tmp)
    assert p.returncode == 2 and "at least 1" in p.stderr, (p.returncode, p.stderr)

    p = run_eval(binary, ["1u64", "--step-limit", "abc"], cwd=tmp)
    assert p.returncode == 2 and "positive integer" in p.stderr, (p.returncode, p.stderr)

    p = run_eval(binary, ["1u64", "--what-if"], cwd=tmp)
    assert p.returncode == 2 and "--what-if requires --dev or --store" in p.stderr, (p.returncode, p.stderr)

    p = run_eval(binary, ["1u64", "--store", "remote:foo"], cwd=tmp)
    assert p.returncode == 2 and "dev[:DIR]" in p.stderr, (p.returncode, p.stderr)

    data = expect_json(run_eval(binary, ["1u64", "--at", "bogus", "--json"], cwd=tmp), 1)
    assert data["diagnostics"][0]["rule"] == "EVAL" and "unsupported --at selector" in data["diagnostics"][0]["message"], data

    # --dev and --store dev:. cleanly forward through confined libexec/hirsel/dev-control
    p = run_eval(binary, ["1u64", "--dev"], cwd=tmp)
    assert p.returncode == 1 and "no live hirsel dev session" in p.stderr, (p.returncode, p.stdout, p.stderr)

    p = run_eval(binary, ["1u64", "--store", "dev:."], cwd=tmp)
    assert p.returncode == 1 and "no live hirsel dev session" in p.stderr, (p.returncode, p.stdout, p.stderr)


def main():
    binary = staged_hirsel()
    with tempfile.TemporaryDirectory(prefix="hirsel-eval-laws-") as td:
        tmp = Path(td)
        test_pure_expressions(binary, tmp)
        test_modules_and_user_types(binary, tmp)
        test_in_package(binary, tmp)
        test_diagnostics_and_admission(binary, tmp)
        test_runtime_failures(binary, tmp)
        test_resource_caps(binary, tmp)
        test_flag_validation_and_dev_forwarding(binary, tmp)
    print("eval_laws: all tests passed")


if __name__ == "__main__":
    main()
