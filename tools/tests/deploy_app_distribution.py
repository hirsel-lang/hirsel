"""Check static permission contracts through the installed App commands."""

import argparse
from pathlib import Path
import shutil
import tempfile

from deploy_e2e_golden_path import run_json


FIXTURE = Path("crates/hirsel-core-driver/src/app/distribution/permissions/fixture")


def check_permissions(hirsel, work, env):
    checkout = work / "checkout"
    shutil.copytree(FIXTURE, checkout)
    archive = work / "app.hpkg"

    def pack(output, refusal=None):
        answer = run_json(
            hirsel, env, "pack", checkout / "app.hirsel", "--offline",
            "-o", output, "--json", expected_code=2 if refusal else 0,
        )
        if refusal:
            assert refusal in str(answer), (refusal, answer)
            assert not output.exists()
            return None
        return answer["result"]

    first = pack(archive)
    inspect = run_json(hirsel, env, "inspect", archive, "--offline", "--json")["result"]
    assert first["root"] == inspect["root"]
    assert first["declarations"] == inspect["declarations"]
    entries = inspect["permissions"]
    assert entries["worker"] == []
    [offer] = entries["api"]
    assert bytes(offer["identity"]).startswith(b"\x03") and b"double" in bytes(offer["identity"])
    assert offer["key"] == "double" and offer["kind"] == "Compute"
    assert offer["interface"] == "numbers"
    assert offer["args_fp"] == offer["result_fp"] == 10214084778917392428
    member = checkout / "api/main.hirsel"
    before = member.read_text()
    member.write_text(before.replace("Double a number", "Double one number"))
    changed = pack(work / "changed.hpkg")
    assert first["declarations"] != changed["declarations"]
    assert first["root"] != changed["root"]
    for old, new, refusal in [
        ('interface: "numbers"', 'interface: "other"', "invalid permission member"),
        ('member: "api"', 'member: "worker"', "invalid permission member"),
        ("args_max: 8", "args_max: 0", "invalid permission double"),
        ("args_fp: 10214084778917392428", "args_fp: 1", "permission codec mismatch"),
        ("reply_max: 8192", "reply_max: 8191", "differs from registration"),
        ("code.identity(code.describe(double))", "code.identity(code.describe(schema))",
         "not registered by the selected Place"),
    ]:
        assert before.count(old) == 1
        member.write_text(before.replace(old, new))
        pack(work / "bad.hpkg", refusal)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hirsel", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        check_permissions(args.hirsel.resolve(), Path(work), None)


if __name__ == "__main__":
    main()
