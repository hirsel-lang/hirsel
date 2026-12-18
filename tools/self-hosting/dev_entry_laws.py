"""The development entry serves a clean project directory from one staged launcher and
refuses a missing, stale or changed staging. Usage: dev_entry_laws.py (from the checkout)."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import cli_dev_loop
import dev_entry

SERVE = "import sys, dev_entry; from pathlib import Path; dev_entry.serve(sys.argv[2:], Path(sys.argv[1]))"


def entry(staged, project):
    def invoke(*args):
        r = subprocess.run([sys.executable, "-IB", "-c", f"import sys; sys.path.insert(0, {str(HERE)!r}); {SERVE}",
                            str(staged), *args], input=b"", cwd=project, capture_output=True, timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def refused(result, words):
    status, out, err = result
    assert status == dev_entry.UNAVAILABLE and out == b"" and words in err, result


def main():
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        staged = work / "staged"
        project = work / "project"
        files = cli_dev_loop.workspace()
        cli_dev_loop.write(project, files)
        invoke = entry(staged, project)
        refused(invoke("check", "app"), b"no staged development launcher")

        first = dev_entry.stage(staged)
        again = dev_entry.stage(staged)
        assert again["hit"] and again["digest"] == first["digest"], (first, again)
        print("staged", first["digest"], "restaged from the authenticated cache", flush=True)

        assert invoke("explain", "index") == (0, (ROOT / "docs/index.md").read_bytes(), b"")
        status, out, err = invoke("check", "app")
        assert status == 0 and out.startswith(b"accepted: ") and err == b"", (status, out, err)
        assert invoke("build", "app", "-o", "program") == (0, b"", b"")
        program = project / "program"
        assert program.stat().st_mode & 0o777 == 0o700
        assert subprocess.run([program], cwd=project, env={}).returncode == 41
        assert invoke("run", "app") == (41, b"", b"")
        listed = b"local/app@1/laws/fail_answer\nlocal/app@1/laws/pass_answer\n"
        assert invoke("test", "app", "--list") == (0, listed, b"")
        status, out, err = invoke("test", "app")
        assert status == 1 and err == b"" and b"1 passed, 1 failed" in out, (status, out, err)

        probe = ROOT / f".dev-entry-stale-{work.name}"
        probe.write_bytes(b"stale")
        try:
            refused(invoke("check", "app"), b"stale")
        finally:
            probe.unlink()
        assert invoke("test", "app", "--list") == (0, listed, b"")

        shell = staged / "toolchain/shell"
        saved = shell.read_bytes()
        shell.chmod(0o600)
        shell.write_bytes(saved + b"!")
        assert invoke("run", "app") == (1, b"", b"hirsel: the launcher refused app\n")
        shell.write_bytes(saved)
        assert invoke("run", "app") == (41, b"", b"")

        record = staged / "record.json"
        saved = record.read_bytes()
        changed = dict(json.loads(saved), digest="0" * 64)
        record.chmod(0o600)
        record.write_text(json.dumps(changed))
        refused(invoke("run", "app"), b"not in the authenticated cache")
        record.write_bytes(saved)
        assert invoke("run", "app") == (41, b"", b"")
    print("development entry served explain, check, build, run and test from a clean project; "
          "cache reuse, missing, stale, changed toolchain and changed record refusals passed")


if __name__ == "__main__":
    main()
