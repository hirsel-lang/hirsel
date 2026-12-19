"""Minimal Linux x86-64 ELF/ASM/C-ABI kernel custody probe for dir-view-x86_64.s (9849).

Slot/grant parsing parity and private contract / non-mintable Exec compiler laws now run as
native Hirsel `@test` laws in `compiler/hirsel-cli-args/dir_view_laws.hirsel` and
`compiler/hirsel-compiler/tests/dir_view_contract_laws.hirsel`. This probe keeps only the
low-level assembler (`as --64`), ELF relocation (`readelf -r`), and Linux C/ASM `openat2` /
`fchmod` fault-injection (`tools/tests/dir-view.c`) custody gate.
"""
from hashlib import sha256
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(HERE))

from package_capture import capture
from package_shell_laws import FILES
from tools.compiler_cycle import development, seed, session


def check_no_launch_tokens():
    for path in (
        HERE / "dir_view_contract.hirsel",
        HERE / "dir_view.hirsel",
        ROOT / "compiler/hirsel-cli-args/dir_view_parse.hirsel",
    ):
        code = re.sub(rb"//[^\n]*", b"", path.read_bytes())
        assert not re.search(rb"\b(Exec|Proc|exec)\b", code), f"unexpected launch token in {path.name}"


def probe(driver, kit, work):
    shell, descriptor = kit
    data = capture(FILES)
    args = ["standalone", "--package", "app", sha256(data).hexdigest(),
            "--shell", str(len(shell)), "--descriptor", descriptor]
    proc = subprocess.run([*session.isolated_command(driver), *args],
                          input=shell + data, capture_output=True)
    assert proc.returncode == 0 and not proc.stderr and proc.stdout.startswith(b"\x7fELF"), proc.stderr
    (work / "app").write_bytes(proc.stdout)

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
    run = subprocess.run([work / "probe"], cwd=sandbox, env={}, stdin=subprocess.DEVNULL, capture_output=True)
    assert (run.returncode, run.stdout, run.stderr) == (
        0, b"dir_view ok: plain=126 built=41 nested=41 created_failed=1\n", b""), run
    assert os.access(sandbox / "built-app", os.X_OK)
    assert (sandbox / "built-app").stat().st_mode & 0o777 == 0o700
    assert not os.access(sandbox / "plain-app", os.X_OK)
    print(run.stdout.decode().strip())


def main():
    check_no_launch_tokens()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        loaded = development.open_development(work)
        _, units = seed.read_sources(ROOT / "compiler")
        driver = work / "driver"
        result = session.fresh_layout(loaded["path"], loaded["kit"], units, driver,
                                       expected_sha256=development.SEED)
        assert result["rc"] == 0, result["stderr"]
        probe(driver, loaded["kit"], work)


if __name__ == "__main__":
    main()
