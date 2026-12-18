"""Private Linux x86-64 custody laws on freshly emitted Direct members."""
from hashlib import sha256
from itertools import accumulate
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))

import cli_args_differential
from package_capture import capture
from package_shell_laws import FILES
from tools.compiler_cycle import development, producer, seed, session


def check_owner(driver, kit, compiler_units, pin, work):
    contract = (HERE / "prepared_contract.hirsel").read_bytes()
    owner = [("prepared_run", contract), ("prepared_run", (HERE / "prepared_run.hirsel").read_bytes()),
             ("driver", (HERE / "prepared_driver.hirsel").read_bytes()),
             *cli_args_differential.units(cli_args_differential.explain_data(driver, kit, work))]
    data = b"".join(source for _, source in owner)
    names = ", ".join(f'"{name}"' for name, _ in owner)
    ends = ", ".join(map(str, accumulate(len(source) for _, source in owner)))
    metadata = (f"fn unit_names() -> List[String] {{ [{names}] }}\n"
                f"fn unit_ends() -> List[u64] {{ [{ends}] }}\n").encode()
    checker = work / "check-owner"
    units = [u for u in compiler_units if u[0] != "main"]
    units.append(("main", (HERE.parent / "tests/prepared-run-check.hirsel").read_bytes() + metadata))
    result = producer.fresh_layout(driver, kit, units, checker, expected_sha256=pin)
    assert result["rc"] == 0, result["stderr"]
    replay = (b"fn replay(take p: prepared_run.Prepared) -> Result[u8, ExecError] waits {\n"
              b"    let _ = prepared_run.run(take p)?\n    prepared_run.run(take p)\n}\n")
    read = b"fn read(p: prepared_run.Prepared) -> u64 { p.inode }\n"
    for extra, error in [(b"", b""), (replay, b"`p` was moved"), (read, b"type is opaque outside its module")]:
        r = subprocess.run(session.isolated_command(checker), input=data + extra, capture_output=True)
        assert (r.returncode, r.stdout, r.stderr) == (65 if error else 0, b"", error), r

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
    print("prepared owner checked, replay and field access refused, package and standalone signatures refused")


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


def main():
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        loaded = development.open_development(work)
        _, units = seed.read_sources(ROOT / "compiler")
        driver = work / "driver"
        result = producer.fresh_layout(loaded["path"], loaded["kit"], units, driver,
                                       expected_sha256=development.SEED)
        assert result["rc"] == 0, result["stderr"]
        check_owner(driver, loaded["kit"], units, result["candidate_sha256"], work)
        emit(driver, loaded["kit"], work)
        probe(work)


if __name__ == "__main__":
    main()
