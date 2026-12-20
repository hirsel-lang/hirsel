"""Private Linux x86-64 custody laws on freshly emitted Direct members."""
import argparse
from hashlib import sha256
import json
import re
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))

import cli_dev_loop
from package_capture import capture
from package_shell_laws import FILES
from tools.compiler_cycle import session
from tools.compiler_cycle.cache import _native_tasks_shell, stage_hirsel, staged_hirsel


def check_contract_refusals(driver, kit):
    contract = (HERE / "prepared_contract.hirsel").read_bytes()
    shell, descriptor = kit
    flags = ["--shell", str(len(shell)), "--descriptor", descriptor]
    files = dict(FILES)
    files["app/entry.hirsel"] += contract
    raw = capture(files)
    for args, source, location in [
        ([*flags, f"prepared_run:{len(contract)}"], contract, b"prepared_run:3:1"),
        (["--package", "app", sha256(raw).hexdigest(), *flags], raw, b"app/entry.hirsel:4:1"),
    ]:
        r = subprocess.run([*session.isolated_command(driver), "standalone", *args],
                           input=shell + source, capture_output=True)
        assert (r.returncode, r.stdout, r.stderr) == (65, b"", location + b": construct outside the source subset\n"), r
    print("prepared contract package and standalone signatures refused")


def emit(driver, kit, work):
    shell, descriptor = kit
    files = dict(FILES)
    files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
        b"    program:", b'    tests: Some(Tests(sources: [("laws.hirsel", "laws")], grants: [], runs: [])),\n    program:')
    for name in ("member", "holding", "passing", "failing"):
        tests = name in ("passing", "failing")
        files["app/entry.hirsel"] = (b"pub fn run() -> Result[(), Exit] { loop {} }\n"
                                     if name == "holding" else FILES["app/entry.hirsel"])
        if tests:
            files["app/laws.hirsel"] = (
                b"@test\nfn passing() -> Result[(), ()] { Ok(()) }\n"
                b"@test\nfn failing() -> Result[(), ()] { Error(()) }\n")
        data = capture(files)
        args = ["test" if tests else "standalone", "--package", "app", sha256(data).hexdigest(),
                "--shell", str(len(shell)), "--descriptor", descriptor]
        if tests:
            args.extend(["--exact", "local/app@1/laws/" + name])
        proc = subprocess.run([*session.isolated_command(driver), *args],
                              input=shell + data, capture_output=True)
        assert proc.returncode == 0 and not proc.stderr and proc.stdout.startswith(b"\x7fELF"), proc.stderr
        (work / name).write_bytes(proc.stdout)


def probe(work):
    # Link only these fixed compiler results into the law. No executable input at runtime.
    subprocess.run(["ld", "-r", "-b", "binary", "member", "holding", "passing", "failing", "-o", "images.o"],
                   cwd=work, check=True)
    subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-O2", "-Wl,-z,noexecstack,--gc-sections",
                    "-Wa,-I," + str(HERE), ROOT / "tools/tests/prepared-run-probe.s", HERE / "checker-stat-x86_64.s",
                    ROOT / "tools/tests/prepared-run.c", "images.o", "-o", "probe"], cwd=work, check=True)
    proc = subprocess.run([work / "probe"], cwd=work, env={}, stdin=subprocess.DEVNULL, capture_output=True)
    assert (proc.returncode, proc.stdout, proc.stderr) == (0, b"41 0 1\n", b""), proc
    print("prepared run passed: member 41, exact pass 0, exact failure 1, seal, stale, replay, cancellation, reap")


def exercise(work):
    workspace = work / "workspace"
    files = cli_dev_loop.workspace()
    files["app/tests/laws.hirsel"] += b"@test\nfn ordinary_error() -> Result[(), ()] { Error(()) }\n"
    cli_dev_loop.write(workspace, files)

    def invoke(*args):
        r = subprocess.run(["/usr/bin/dash", "-c", 'exec 3<"$1/toolchain"; exe="$1/hirsel"; shift; exec "$exe" "$@"',
                            "hirsel", work, *args], input=b"", cwd=workspace, env={}, capture_output=True)
        print(args, r.returncode, r.stdout[:1024], r.stderr[:512], flush=True)
        return r.returncode, r.stdout, r.stderr

    assert invoke("run", "app") == (41, b"", b"")
    assert invoke("build", "app", "-o", "program") == (0, b"", b"")
    image = workspace / "program"
    assert image.stat().st_mode & 0o777 == 0o700
    assert subprocess.run([image], cwd=workspace, env={}).returncode == 41
    stale = image.read_bytes()
    (workspace / "out").mkdir()
    assert invoke("build", "app", "-o", "out/member") == (0, b"", b"")
    assert (workspace / "out/member").read_bytes() == stale
    cli_dev_loop.write(workspace, {cli_dev_loop.LIB: files[cli_dev_loop.LIB].replace(b"Number(n: 41)", b"Number(n: 42)")})
    assert invoke("run", "app") == (42, b"", b"")
    assert image.read_bytes() == stale
    assert invoke("build", "app", "-o", "program") == (0, b"", b"")
    assert subprocess.run([image], cwd=workspace, env={}).returncode == 42 and image.stat().st_mode & 0o777 == 0o700
    assert sorted(p.name for p in workspace.iterdir() if p.name.startswith(".program")) == []
    cli_dev_loop.write(workspace, {cli_dev_loop.LIB: files[cli_dev_loop.LIB]})
    prefix = "local/app@1/laws/"
    names = [prefix + n for n in ("fail_answer", "ordinary_error", "pass_answer")]
    assert invoke("test", "--all", "app", "--list") == (0, ("\n".join(names) + "\n").encode(), b"")
    code, out, err = invoke("test", "--all", "app")
    assert code == 1 and not err
    assert re.findall(rb"^(?:pass|fail) executed ([^:\s]+)", out, re.M) == [n.encode() for n in names]
    assert b"exit status 101" in out and b"app/tests/laws.hirsel:8:5" in out and b"differ: 41 vs 0" in out
    assert b"returned an error, exit status 1" in out
    assert b"test result: 1 passed, 2 failed, 0 timed out, 0 cached, 0 not run" in out
    for name in names[:2]:
        assert f"  repro: hirsel test app --all --exact {name}".encode() in out
    code, out, err = invoke("test", "--all", "app", "--exact", names[2])
    assert code == 0 and not err and b"test result: 1 passed, 0 failed" in out
    assert re.search(rb"pass executed local/app@1/laws/pass_answer \([0-9]+\.[0-9]{3} ms\)", out)
    code, out, err = invoke("test", "--all", "app", "--filter", "pass", "--filter", "absent")
    assert code == 2 and not out and b"absent" in err
    # The ordinary shell is embedded. Tasks loads a separately pinned file.
    cli_dev_loop.write(workspace, {
        "app/hirsel.hcfg": files["app/hirsel.hcfg"].replace(b"grants: Some([])", b"grants: Some([Tasks])")
            .replace(b"grants: []", b"grants: [Tasks]"),
        "app/entry.hirsel": b"pub fn run(t: Tasks) -> Result[(), Exit] waits { let _ = t\n    Error(Exit(status: value())) }\n",
        "app/tests/laws.hirsel": b"@test\nfn pass_answer(t: Tasks) waits { let _ = t }\n",
    })
    task_test = ("test", "--all", "app", "--exact", names[2], "--grant", "Tasks", "--rerun", "--json")
    assert invoke("run", "app") == (41, b"", b"")
    code, out, err = invoke(*task_test)
    assert code == 0 and not err and json.loads(out)["result"]["summary"]["passed"] == 1, (code, out, err)
    shell = work / "toolchain/tasks-shell"
    saved = shell.read_bytes()
    shell.chmod(0o600)
    shell.write_bytes(saved + b"!")
    shell.chmod(0o400)
    assert invoke("run", "app") == (1, b"", b"hirsel: the launcher refused app\n")
    code, out, err = invoke(*task_test)
    assert code == 1 and not err, (code, out, err)
    tampered_doc = json.loads(out)
    assert tampered_doc["exit"] == 1 and tampered_doc["exit_class"] == "negative"
    assert tampered_doc["error"]["code"] == "launch_failed"
    assert tampered_doc["error"]["message"] == "the launcher refused app"
    assert tampered_doc["diagnostics"][0]["kind"] == "runtime"
    shell.chmod(0o600)
    shell.write_bytes(saved)
    shell.chmod(0o400)
    assert invoke("run", "app") == (41, b"", b"")
    cli_dev_loop.write(workspace, files)

    # Stable typed native-lowering CompileFailed preserves placed reason and exit 70 in text and JSON, then recovers.
    cli_dev_loop.write(workspace, {
        "app/entry.hirsel": b'pub fn run() -> Result[(), Exit] { core.target.unsupported("absent") }\n',
    })
    code, out, err = invoke("run", "app")
    assert code == 70 and not out, (code, out, err)
    run_reason = err.decode().strip()
    assert run_reason.startswith("app/entry.hirsel:1:") and "outside the native subset" in run_reason, run_reason
    assert str(work) not in run_reason and "pub fn run" not in run_reason, run_reason
    cli_dev_loop.write(workspace, {"app/entry.hirsel": files["app/entry.hirsel"]})
    assert invoke("run", "app") == (41, b"", b"")

    bad_law = files["app/tests/laws.hirsel"] + b'@test\nfn unsupported_native() -> Result[(), ()] {\n    core.target.unsupported("absent")\n}\n'
    cli_dev_loop.write(workspace, {"app/tests/laws.hirsel": bad_law})
    listed_code, listed_out, listed_err = invoke("test", "--all", "app", "--list")
    assert listed_code == 0 and not listed_err and b"local/app@1/laws/unsupported_native" in listed_out
    code, out, err = invoke("test", "--all", "app", "--exact", "local/app@1/laws/unsupported_native")
    assert code == 70 and not out, (code, out, err)
    test_reason = err.decode().strip()
    assert test_reason.startswith("app/tests/laws.hirsel:") and "outside the native subset" in test_reason, test_reason
    assert str(work) not in test_reason and "fn unsupported_native" not in test_reason, test_reason
    code, out, err = invoke("test", "--all", "app", "--exact", "local/app@1/laws/unsupported_native", "--json")
    assert code == 70 and not err, (code, out, err)
    doc = json.loads(out)
    assert doc["v"] == 2 and doc["command"] == "test" and doc["contract"] == "execute"
    assert doc["exit"] == 70 and doc["exit_class"] == "forwarded"
    assert doc["outcome"] == {"kind": "Refused", "effect": "none"} and doc["result"] is None
    assert doc["diagnostics"][0]["kind"] == "compiler" and doc["diagnostics"][0]["code"] == "failed"
    assert doc["diagnostics"][0]["message"] == test_reason
    assert doc["error"]["code"] == "failed" and doc["error"]["message"] == test_reason
    cli_dev_loop.write(workspace, {"app/tests/laws.hirsel": files["app/tests/laws.hirsel"]})
    code, out, err = invoke("test", "--all", "app", "--exact", names[2])
    assert code == 0 and not err and b"test result: 1 passed, 0 failed" in out

    cli_dev_loop.write(workspace, {
        "app/hirsel.hcfg": files["app/hirsel.hcfg"].replace(b"grants: Some([])", b"grants: Some([Stdin, Stdout, Stderr])"),
        "app/entry.hirsel": b'''pub fn run(argv: Args, input: Stdin, out: Stdout, err: Stderr) -> Result[(), Exit] waits {
    let Some(arg) = args.get(argv, 0) else { return Error(Exit(status: 9)) }
    let _ = stdout.write(out, arg)
    let _ = stderr.write(err, "diagnostic")
    Error(Exit(status: 37))
}
''',
    })
    assert invoke("run", "app", "--", "one word") == (37, b"one word", b"diagnostic")
    print("checked run, stale output, executable build, ordered suite, exact selection and input refusals passed")


def bootstrap_both_ways(hirsel, work):
    """A fresh run compares C2 with C3 even on a warm cache. Reuse then serves the same
    image without claiming a comparison. The consumer runs on the compared driver."""
    receipts = {}
    for mode, flags in (("compared", ["--fresh"]), ("reused", [])):
        rel = f"target/prepared-run-laws-{mode}/driver"
        out = ROOT / rel
        try:
            r = subprocess.run(
                [str(hirsel), "self-host", "bootstrap-driver", *flags, "--cache", "target/hirsel-cache", "--out", rel],
                cwd=ROOT, capture_output=True, text=True, check=True,
            )
            doc = json.loads(r.stdout)
            image = out.read_bytes()
            if mode == "compared":
                shutil.copy2(out, work / "driver")
                (work / "driver").chmod(0o500)
        finally:
            shutil.rmtree(out.parent, ignore_errors=True)
        assert doc["fixpoint"] == mode and sha256(image).hexdigest() == doc["digest"], doc
        receipts[mode] = doc
    compared, reused = receipts["compared"], receipts["reused"]
    assert compared["c2_eq_c3"] is True and compared["c2_digest"] == compared["c3_digest"] == compared["digest"], compared
    assert compared["cache"] in ("stored", "confirmed"), compared
    assert "c2_eq_c3" not in reused and "c2_digest" not in reused and reused["digest"] == compared["digest"], reused
    print("driver compared", compared["digest"], f"C2 == C3, cache {compared['cache']}; reuse serves it without a comparison")
    return work / "driver"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--hirsel", type=Path, help="staged hirsel with a pinned Tasks shell")
    supplied = parser.parse_args().hirsel
    hirsel = supplied.resolve() if supplied else staged_hirsel()
    if not supplied:
        shell = _native_tasks_shell(ROOT, hirsel.parent)
        if not shell:
            parser.error("set HIRSEL_TARGET_SHELL_X86_64 or supply --hirsel with a pinned Tasks shell")
        stage_hirsel(refresh_units=False, tasks_shell=shell)
    staged = hirsel.parent
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        shutil.copytree(staged / "toolchain", work / "toolchain")
        shutil.copy2(hirsel, work / "hirsel")
        driver = bootstrap_both_ways(hirsel, work)
        kit = ((work / "toolchain/shell").read_bytes(), (work / "toolchain/descriptor").read_text())
        check_contract_refusals(driver, kit)
        emit(driver, kit, work)
        probe(work)
        exercise(work)


if __name__ == "__main__":
    main()
