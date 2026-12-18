"""Private Linux x86-64 DirView(CreateExecutable) custody laws (9849 / dev loop)."""
from hashlib import sha256
from itertools import accumulate
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(HERE))

import cli_args_differential
from package_capture import capture
from package_shell_laws import FILES
from tools.compiler_cycle import development, producer, seed, session


def check_owner(driver, kit, compiler_units, pin, work):
    contract = (HERE / "dir_view_contract.hirsel").read_bytes()
    owner_src = (HERE / "dir_view.hirsel").read_bytes()
    # The view grants no launch: zero Exec or Proc in the checked Hirsel owner or contract.
    import re
    for src in (contract, owner_src):
        code = re.sub(rb"//[^\n]*", b"", src)
        assert not re.search(rb"\b(Exec|Proc|exec)\b", code), "unexpected launch token"
    owner = [("dir_view", contract), ("dir_view", owner_src),
             *cli_args_differential.units(cli_args_differential.explain_data(driver, kit, work))]
    data = b"".join(source for _, source in owner)
    names = ", ".join(f'"{name}"' for name, _ in owner)
    ends = ", ".join(map(str, accumulate(len(source) for _, source in owner)))
    metadata = (f"fn unit_names() -> List[String] {{ [{names}] }}\n"
                f"fn unit_ends() -> List[u64] {{ [{ends}] }}\n").encode()
    checker = work / "check-owner"
    units = [u for u in compiler_units if u[0] != "main"]
    units.append(("main", (HERE.parent / "tests/dir-view-check.hirsel").read_bytes() + metadata))
    result = producer.fresh_layout(driver, kit, units, checker, expected_sha256=pin)
    assert result["rc"] == 0, result["stderr"]
    bad_exec = b"fn mint_exec(d: Dir) -> Exec { d }\n"
    for extra, error in [(b"", b""), (bad_exec, b"expected Exec, found Dir")]:
        r = subprocess.run(session.isolated_command(checker), input=data + extra, capture_output=True)
        if not error:
            assert (r.returncode, r.stdout, r.stderr) == (0, b"", b""), r
        else:
            assert r.returncode == 65 and error in r.stderr, r

    # Private contract declarations are refused in standalone and package source.
    shell, descriptor = kit
    flags = ["--shell", str(len(shell)), "--descriptor", descriptor]
    files = dict(FILES)
    files["app/entry.hirsel"] += contract
    raw = capture(files)
    for args, source, label in [
        ([*flags, f"dir_view:{len(contract)}"], contract, "standalone"),
        (["--package", "app", sha256(raw).hexdigest(), *flags], raw, "package"),
    ]:
        r = subprocess.run([*session.isolated_command(driver), "standalone", *args],
                           input=shell + source, capture_output=True)
        assert r.returncode == 65 and b"construct outside the source subset" in r.stderr, (label, r)
    print("dir_view owner checked, no Exec/Proc, standalone and package signatures refused")


def emit_app(driver, kit, work):
    shell, descriptor = kit
    data = capture(FILES)
    args = ["standalone", "--package", "app", sha256(data).hexdigest(),
            "--shell", str(len(shell)), "--descriptor", descriptor]
    proc = subprocess.run([*session.isolated_command(driver), *args],
                          input=shell + data, capture_output=True)
    assert proc.returncode == 0 and not proc.stderr and proc.stdout.startswith(b"\x7fELF"), proc.stderr
    (work / "app").write_bytes(proc.stdout)


def check_slot_parser(driver, kit, work):
    shell, descriptor = kit
    owner_src = (HERE / "dir_view.hirsel").read_bytes()
    # Extract pure parse_slot / parse_grant + helpers (everything before create_executable).
    pure = owner_src.split(b"pub fn create_executable")[0]
    harness = b'''
fn must_ok(v: Option[dir_view.ParsedView], want_ro: bool, want_r: u8, want_p: Bytes) -> bool {
    let Some(p) = v else { return false }
    if p.read_only != want_ro || p.rights != want_r { return false }
    if list.len(p.path) != list.len(want_p) { return false }
    for i in 0u64 .. list.len(want_p) {
        if p.path[i] != want_p[i] { return false }
    }
    true
}
fn is_none(v: Option[dir_view.ParsedView]) -> bool {
    match v { None => true, Some(_) => false }
}
pub fn main() -> Result[(), Exit] {
    let mut slot: Bytes = [0u8]
    list.append(mut slot, b"view:rw:create_executable:.")
    if !must_ok(dir_view.parse_slot(slot), false, 4u8, b".") { return Error(Exit(status: 1)) }
    if !must_ok(dir_view.parse_grant(b"rw:create_executable,read_link_data:a:b"), false, 5u8, b"a:b") { return Error(Exit(status: 2)) }
    if !must_ok(dir_view.parse_grant(b"ro:classify_executable,read_link_data:sub"), true, 3u8, b"sub") { return Error(Exit(status: 3)) }
    if !must_ok(dir_view.parse_grant(b"rw::."), false, 0u8, b".") { return Error(Exit(status: 4)) }
    if !is_none(dir_view.parse_grant(b"ro:create_executable:.")) { return Error(Exit(status: 5)) }
    if !is_none(dir_view.parse_grant(b"rw:create_executable,create_executable:.")) { return Error(Exit(status: 6)) }
    if !is_none(dir_view.parse_grant(b"rw:bogus:.")) { return Error(Exit(status: 7)) }
    if !is_none(dir_view.parse_grant(b"rw:create_executable:")) { return Error(Exit(status: 8)) }
    if !is_none(dir_view.parse_grant(b"xx:create_executable:.")) { return Error(Exit(status: 9)) }
    if !is_none(dir_view.parse_slot(b"view:rw:create_executable:.")) { return Error(Exit(status: 10)) }
    Ok(())
}
'''
    units = [("dir_view", pure), ("main", harness)]
    r = subprocess.run(
        [*session.isolated_command(driver), "standalone", "--shell", str(len(shell)), "--descriptor", descriptor,
         *(f"{n}:{len(b)}" for n, b in units)],
        input=shell + b"".join(b for _, b in units), capture_output=True)
    assert r.returncode == 0 and not r.stderr and r.stdout.startswith(b"\x7fELF"), r.stderr
    exe = work / "slot-check"
    exe.write_bytes(r.stdout)
    exe.chmod(0o700)
    run = subprocess.run(session.isolated_command(exe), capture_output=True, env={}, timeout=60)
    assert run.returncode == 0, run
    print("dir_view slot/grant parser parity passed (10/10)")


def probe(work):
    # Verify standalone dir-view-x86_64.s assembles cleanly with zero text relocations.
    subprocess.run(["as", "--64", "-o", work / "dv.o", HERE / "dir-view-x86_64.s"], check=True)
    relocs = subprocess.check_output(["readelf", "-r", work / "dv.o"], text=True)
    assert "R_X86_64_PC32" in relocs or "There are no relocations" in relocs
    assert "R_X86_64_64" not in relocs and "R_X86_64_32" not in relocs, relocs

    subprocess.run(["ld", "-r", "-b", "binary", "app", "-o", "app.o"], cwd=work, check=True)
    subprocess.run(["cc", "-Wall", "-Wextra", "-Werror", "-O2", "-Wl,-z,noexecstack,--gc-sections",
                    "-Wa,-I," + str(HERE), ROOT / "tools/tests/dir-view-probe.s",
                    ROOT / "tools/tests/dir-view.c", HERE / "checker-files-x86_64.s",
                    HERE / "checker-stat-x86_64.s", "app.o", "-o", "probe"], cwd=work, check=True)
    sandbox = work / "sandbox"
    sandbox.mkdir()
    proc = subprocess.run([work / "probe"], cwd=sandbox, env={}, stdin=subprocess.DEVNULL, capture_output=True)
    assert (proc.returncode, proc.stdout, proc.stderr) == (
        0, b"dir_view ok: plain=126 built=41 nested=41 created_failed=1\n", b""), proc
    # Double-check from Python that built-app is executable with mode 0700 and plain-app is not.
    assert os.access(sandbox / "built-app", os.X_OK)
    assert (sandbox / "built-app").stat().st_mode & 0o777 == 0o700
    assert not os.access(sandbox / "plain-app", os.X_OK)
    print(proc.stdout.decode().strip())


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
        check_slot_parser(driver, loaded["kit"], work)
        emit_app(driver, loaded["kit"], work)
        probe(work)


if __name__ == "__main__":
    main()
