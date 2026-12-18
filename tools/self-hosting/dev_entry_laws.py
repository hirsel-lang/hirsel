"""tools/hirsel serves a clean project and the checkout itself from one staged launcher, stays fresh
across its own outputs and refuses missing, stale or changed staging. Usage: dev_entry_laws.py."""

from contextlib import contextmanager
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import cli_dev_loop
import dev_entry


def entry(cwd, env=None):
    def invoke(*args):
        r = subprocess.run([ROOT / "tools/hirsel", *args], input=b"", cwd=cwd, env=env, capture_output=True,
                           timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def refused(result, words):
    status, out, err = result
    assert status == dev_entry.UNAVAILABLE and out == b"" and words in err, result


def isolated_objects(writes):
    common = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"], cwd=ROOT,
                            check=True, capture_output=True).stdout.decode().strip()
    return {**os.environ, "GIT_OBJECT_DIRECTORY": str(writes), "GIT_ALTERNATE_OBJECT_DIRECTORIES": f"{common}/objects"}


@contextmanager
def changed(path, data):
    saved = path.read_bytes() if path.exists() else None
    try:
        if data is None:
            path.unlink()
        else:
            path.write_bytes(data)
        yield
    finally:
        if saved is None:
            path.unlink(missing_ok=True)
        else:
            path.write_bytes(saved)


def main():
    staged = dev_entry.staged_dir()
    first = dev_entry.stage()
    again = dev_entry.stage()
    assert again["hit"] and again["digest"] == first["digest"], (first, again)
    print("staged", first["digest"], "restaged from the authenticated cache", flush=True)

    with tempfile.TemporaryDirectory() as tmp:
        project = Path(tmp) / "project"
        cli_dev_loop.write(project, cli_dev_loop.workspace())
        invoke = entry(project)
        assert invoke("explain", "index") == (0, (ROOT / "docs/index.md").read_bytes(), b"")
        status, out, err = invoke("check", "app")
        assert status == 0 and out.startswith(b"accepted: ") and err == b"", (status, out, err)
        assert invoke("build", "app", "-o", "program") == (0, b"", b"")
        assert (project / "program").stat().st_mode & 0o777 == 0o700
        assert subprocess.run([project / "program"], cwd=project, env={}).returncode == 41
        assert invoke("run", "app") == (41, b"", b"")
        listed = b"local/app@1/laws/fail_answer\nlocal/app@1/laws/pass_answer\n"
        assert invoke("test", "app", "--list") == (0, listed, b"")
        status, out, err = invoke("test", "app", "--list", "--json")
        assert status == 0 and err == b"", (status, out, err)
        listed_doc = json.loads(out)
        assert listed_doc["v"] == 2 and listed_doc["command"] == "test" and listed_doc["contract"] == "read"
        assert [row["definition"] for row in listed_doc["result"]["tests"]] == [
            "local/app@1/laws/fail_answer",
            "local/app@1/laws/pass_answer",
        ]
        status, out, err = invoke("test", "app")
        assert status == 1 and err == b"" and b"1 passed, 1 failed" in out, (status, out, err)
        status, out, err = invoke("test", "app", "--json")
        assert status == 1 and err == b"", (status, out, err)
        fail_doc = json.loads(out)
        assert fail_doc["v"] == 2 and fail_doc["exit"] == 1 and fail_doc["error"]["code"] == "test_failed"
        assert fail_doc["result"]["passed"] is False and fail_doc["result"]["summary"]["passed"] == 1
        assert fail_doc["result"]["summary"]["failed"] == 1 and len(fail_doc["diagnostics"]) == 1
        status, out, err = invoke("test", "app", "--exact", "local/app@1/laws/pass_answer", "--json")
        assert status == 0 and err == b"", (status, out, err)
        pass_doc = json.loads(out)
        assert pass_doc["v"] == 2 and pass_doc["exit"] == 0 and pass_doc["error"] is None
        assert pass_doc["result"]["passed"] is True and pass_doc["result"]["tests"][0]["source"] == "executed"
        status, out, err = invoke("test", "lib", "--json")
        assert status == 2 and err == b"", (status, out, err)
        empty_doc = json.loads(out)
        assert empty_doc["v"] == 2 and empty_doc["exit"] == 2 and empty_doc["error"]["code"] == "no_tests"
        shell = staged / "toolchain/shell"
        saved = shell.read_bytes()
        shell.chmod(0o600)
        with changed(shell, saved + b"!"):
            assert invoke("run", "app") == (1, b"", b"hirsel: the launcher refused app\n")
        shell.chmod(0o400)
        assert invoke("run", "app") == (41, b"", b"")

    writes = Path(tempfile.mkdtemp())
    checkout = entry(ROOT / "compiler", isolated_objects(writes))
    output = ROOT / "compiler" / f".dev-entry-output-{first['digest'][:12]}"
    try:
        accepted = checkout("check", "hirsel-read-source")
        assert accepted[0] == 0 and accepted[1].startswith(b"accepted: "), accepted
        assert checkout("build", "hirsel-read-source", "-o", output.name) == (0, b"", b"")
        built = output.read_bytes()
        assert checkout("check", "hirsel-read-source") == accepted
        assert checkout("build", "hirsel-read-source", "-o", output.name) == (0, b"", b"")
        assert output.read_bytes() == built and output.stat().st_mode & 0o777 == 0o700
        assert checkout("check", "hirsel-read-source") == accepted
    finally:
        output.unlink(missing_ok=True)
    assert not any(writes.rglob("*")), sorted(writes.rglob("*"))

    for path, data in ((ROOT / "compiler/hirsel-cli-args/dev_entry_probe.hirsel", b"fn probe() {}\n"),
                       (ROOT / "docs/spec/language.md", (ROOT / "docs/spec/language.md").read_bytes() + b"\n"),
                       (ROOT / "docs/COOKBOOK.md", None)):
        with changed(path, data):
            refused(checkout("check", "hirsel-read-source"), b"stale")
        assert checkout("check", "hirsel-read-source") == accepted

    record = staged / "record.json"
    saved = record.read_bytes()
    record.chmod(0o600)
    with changed(record, json.dumps(dict(json.loads(saved), digest="0" * 64)).encode()):
        refused(checkout("check", "hirsel-read-source"), b"not in the authenticated cache")
    record.chmod(0o400)

    aside = staged.with_name(staged.name + ".aside")
    staged.rename(aside)
    try:
        refused(checkout("check", "hirsel-read-source"), b"no staged development launcher")
    finally:
        aside.rename(staged)
    assert checkout("check", "hirsel-read-source") == accepted
    assert not any(writes.rglob("*")), sorted(writes.rglob("*"))
    writes.rmdir()
    print("tools/hirsel served a clean project and the checkout with its own outputs and no object writes; "
          "cache reuse, source addition, change and removal, missing staging, changed toolchain and record refused")


if __name__ == "__main__":
    main()
