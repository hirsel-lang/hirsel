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
    row = before[before.index("        runner.PermissionOffer("):before.index("    ]", before.index("        runner.PermissionOffer("))]
    second = row.replace('key: "double"', 'key: "another"').replace("args_max: 8", "args_max: 7")
    member.write_text(before.replace(row, row + second))
    two = pack(work / "two.hpkg")
    assert two["declarations"] != first["declarations"]
    member.write_text(before.replace(row, second + row))
    pack(work / "unordered.hpkg", "duplicate or unordered permission")
    member.write_text(before.replace(row, row + row.replace("args_max: 8", "args_max: 7")))
    pack(work / "duplicate.hpkg", "duplicate or unordered permission")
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



def check_publication(hirsel, work, env):
    checkout = work / "publications"
    shutil.copytree(FIXTURE, checkout)
    manager = checkout / "worker/main.hirsel"
    manager.write_text(manager.read_text().replace("main(a: Args,", "main(items: places.Places, a: Args,"))
    ceiling = checkout / "ceiling"
    ceiling.mkdir()
    (ceiling / "hirsel.hcfg").write_text(
        'pkg_v1.Package(name: "local/ceiling", version: "1.0.0", min_hirsel: "0.6.0", '
        'charge: ChargeV1, sources: [], dependencies: [], program: Some(Program(grants: Some([Clock]))))'
    )
    source = checkout / "app.hirsel"
    original = source.read_text().replace("app.host(a)", "app.local(a)").replace(
        "app.host(b),",
        '''app.host(b),
        app.class(b, "items", app.published(app.template("child", "ceiling"), 3),
            app.ClassPolicy(children: 2, memory: 4096, retire: app.Keep, room: app.Process,
                fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),
        app.publication(b, "items", a),''',
    )

    def packed(name, refusal=None):
        target = work / f"{name}.hpkg"
        report = run_json(hirsel, env, "pack", source, "--offline", "-o", target, "--json",
                          expected_code=2 if refusal else 0)
        if refusal:
            assert refusal in str(report) and not target.exists(), report
            return None
        result = run_json(hirsel, env, "inspect", target, "--offline", "--json")["result"]
        [publication] = result["publications"]
        assert publication["hub"] == "worker" and publication["param"] == "items"
        assert publication["member_key"] == "api"
        assert publication["permissions"] == result["permissions"]["api"]
        assert publication["assets"] is None
        assert report["result"]["declarations"] == result["declarations"]
        assert report["result"]["root"] == result["root"]
        return result["declarations"], publication["tree"], result["root"]

    source.write_text(original)
    first, tree, _ = packed("publication")
    child = checkout / "api/main.hirsel"
    registered = child.read_text()
    body = registered[:registered.index("fn app_permissions")]
    empty = "fn app_permissions() -> List[runner.PermissionOffer] { [] }\n"
    prior = tree
    for label, declaration in [("absent", ""), ("empty", empty)]:
        child.write_text(body + declaration)
        digest, current, root = packed(label)
        assert current != prior and digest != first
        review = run_json(hirsel, env, "deploy", work / f"{label}.hpkg", "--as", "example",
                          "--root", root, "--offline", "--plan", "--json")["result"]["distribution"]
        [row] = review["publications"]
        assert row["tree"] == current and row["permissions"] == review["permissions"]["api"] == []
        assert review["declarations"] == digest and review["reviewable"] is False
        prior = current
    policy = """
fn check(_context: runner.PermissionContext, _offer: runner.PermissionOffer, _args: Bytes) -> bool {
    false
}
"""
    child.write_text(body.replace(
        "runner.compute(mut r, code.describe(double), 65536u64, runner.DEFAULT_STEPS)",
        "runner.on_permission(mut r, check)",
    ) + policy)
    packed("missing-operation", "publication requires a checked Runner operation")
    child.write_text(registered.replace("number * 2u64", "number + number"))
    changed, next_tree, _ = packed("successor")
    assert first != changed and tree != next_tree
    for old, new, refusal in [
        ('app.publication(b, "items", a)', 'app.publication(b, "other", a)', "requires a class"),
        ('app.publication(b, "items", a)', 'app.publication(b, "items", b)', "unknown publication"),
        ('app.publication(b, "items", a)', 'app.publication(b, "items", a), app.publication(b, "items", a)', "conflicting destination"),
        ('app.Runner', 'app.Http', "requires a class and Runner export"),
        ('app.published(app.template("child", "ceiling"), 3)', 'app.pinned(app.template("child", "ceiling"))', "requires a Published class"),
    ]:
        assert original.count(old) == 1
        source.write_text(original.replace(old, new))
        packed("refused", refusal)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hirsel", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        check_permissions(args.hirsel.resolve(), Path(work), None)
        check_publication(args.hirsel.resolve(), Path(work), None)


if __name__ == "__main__":
    main()
