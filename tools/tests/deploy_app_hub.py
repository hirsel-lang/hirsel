"""Exercise the owner-selected recovered inbox of a synthetic installed Hub."""

from copy import deepcopy
import hashlib
from pathlib import Path
import shutil

from deploy_e2e_golden_path import FIXTURE_ROOT, run_json
from deploy_app_distribution import stage_sources
from deploy_e2e_golden_manifest import _package_manifest


def sources(root, version):
    source = stage_sources(root, version)
    shutil.rmtree(root / "worker")
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["api", "hub"])')
    hub = root / "hub"
    hub.mkdir()
    shutil.copyfile(FIXTURE_ROOT / "manager/main.hirsel", hub / "main.hirsel")
    (hub / "hirsel.hcfg").write_text(_package_manifest("local/hub", "1.0.0", [
        'Dir(".")', "Clock", "Random", "Tasks",
        'Net(Connect(cidr: "127.0.0.1/32", first_port: 1, last_port: 65535))',
    ]).replace("    program:", """    build: Some(Build(root_limit: Some(536870912))),
    place: Some(Place(n_place: Some(1048576))),
    program:"""))
    ceiling = root / "ceiling"
    ceiling.mkdir()
    (ceiling / "hirsel.hcfg").write_text(_package_manifest(
        "local/ceiling", "1.0.0", ['Dir(".")', "Clock", "Random", "Tasks", 'ReadOnlyDir("site")'],
        manifest_only=True,
    ))
    api = root / "api/main.hirsel"
    body = api.read_text().replace("pub fn main(\n", "pub fn main(\n    site: Dir,\n")
    body = body.replace("fn serve(\n", "fn serve(\n    site: Dir,\n")
    # Keep one recovered write and one slot-free read open on the first child.
    start = body.index("        runner.PermissionOffer(")
    end = body.index("    ]", start)
    bump = (body[start:end].replace('"double"', '"bump"').replace("describe(double)", "describe(bump)")
            .replace("runner.Compute", "runner.Transact").replace("recovery: None", "recovery: Some(runner.Recovered)")
            .replace("result_fp: 10214084778917392428", "result_fp: 4334356556634703463")
            .replace("Double a number", "Increment the count"))
    total = (body[start:end].replace('"double"', '"total"').replace("describe(double)", "describe(total)")
             .replace("runner.Compute", "runner.Query").replace("args_fp: 10214084778917392428", "args_fp: 7465576384521540656")
             .replace("result_fp: 10214084778917392428", "result_fp: 12732478069573859655")
             .replace("Double a number", "Read the count"))
    body = body[:start] + bump + total + body[start:]
    api.write_text(body.replace('offer.key == "double" && list.len(args) == 8u64',
                                '((offer.key == "total" && list.len(args) == 0u64) || ((offer.key == "bump" || offer.key == "double") && list.len(args) == 8u64))'))
    manifest = root / "api/hirsel.hcfg"
    manifest.write_text(manifest.read_text().replace('Dir("."),', 'ReadOnlyDir("site"),\n        Dir("."),'))
    (root / "assets").mkdir()
    (root / "assets/version.txt").write_text(f"edition {version}")
    source.write_text("""pub fn compose() -> app.App {
    let a = app.place("api", "api")
    let hub = app.place("hub", "hub")
    app.new("notes", [
        app.local(a),
        app.host(hub),
        app.expose(app.endpoint(a, "numbers", app.Runner)),
        app.expose(app.endpoint(hub, "inbox", app.Runner)),
        app.place_assets(a, "site", "assets"),
        app.class(hub, "items", app.published(app.template("worker", "ceiling"), 4u64),
            app.ClassPolicy(children: 2, memory: 268435456u64, retire: app.Keep, room: app.Packed,
                fork: false, origin: None, asset_bytes: 4096u64, net_allowances: None, delegation: None)),
        app.publication(hub, "items", a),
    ])
}
""")
    return source


def field(data):
    return len(data).to_bytes(4, "little") + data


def tree_body(payload):
    """Translate the reviewed Places fields into the fixture's std.codec Tree."""
    at = 0

    def count():
        nonlocal at
        assert at + 8 <= len(payload)
        n = int.from_bytes(payload[at:at + 8], "little")
        at += 8
        assert n <= len(payload)
        return n

    def read():
        nonlocal at
        length = count()
        assert at + length <= len(payload)
        at += length
        return payload[at - length:at]

    package = read()
    grants = [read() for _ in range(count())]
    files = [(read(), read()) for _ in range(count())]
    names = [name for name, _ in files]
    assert at == len(payload) and package == b"api"
    assert grants == sorted(set(grants)) and b"Clock" in grants
    assert names == sorted(set(names)) and {b"hirsel.lock", b"hirsel.hcfg", b"api/main.hirsel"} <= set(names)
    assert b"hub/main.hirsel" not in names and dict(files)[b"hirsel.lock"]
    return (field(package) + len(grants).to_bytes(4, "little") + b"".join(map(field, grants))
            + len(files).to_bytes(4, "little") + b"".join(field(p) + field(b) for p, b in files)
            + bytes(4))  # No caller-supplied asset handle.


def staged(review, inspected):
    def part(data):
        return len(data).to_bytes(8, "little") + data

    assert (review["root"], review["declarations"]) == (inspected["root"], inspected["declarations"])
    assert review["evidence"] == inspected["evidence"] and review["release"] == inspected["release"]
    [row] = review["publications"]
    assert row == inspected["publications"][0]
    source = inspected["publication_input"]
    assert (row["hub"], row["param"], row["member_key"]) == (source["hub"], source["param"], source["member"])
    payload = bytes.fromhex(source["payload"])
    tree = hashlib.sha256(part(b"hirsel.app-publication.v1") + part(payload)).digest()
    assert tree == bytes(row["tree"]) == bytes.fromhex(source["tree"])
    assert list(source["assets"]) == ["site"] and list(source["assets"]["site"]) == ["version.txt"]
    data = bytes.fromhex(source["assets"]["site"]["version.txt"])
    digest = hashlib.sha256(data).digest()
    one = (1).to_bytes(4, "little")
    generation = hashlib.sha256(b"hirsel.assets.generation\0" + one + field(b"site") + one
                                + field(b"site/version.txt") + digest + len(data).to_bytes(8, "little")).digest()
    assert generation == bytes(row["assets"]) == bytes.fromhex(source["asset_generation"])
    return digest + field(data) + tree_body(payload)


def check_inbox(hirsel, work, env):
    checkout = work / "manager"
    source = sources(checkout, 1)
    archive = work / "manager.hpkg"
    packed = run_json(hirsel, env, "pack", source, "--offline", "-o", archive, "--json")["result"]
    result = run_json(hirsel, env, "inspect", archive, "--member", "api", "--offline", "--json")["result"]
    assert result["root"] == packed["root"] and result["declarations"] == packed["declarations"]
    [offer] = result["permissions"]["hub"]
    assert (offer["key"], offer["kind"], offer["recovery"]) == ("accept", "Transact", "Recovered")
    staged(result, result)
    manager = checkout / "hub/main.hirsel"
    original = manager.read_text()
    assert original.count("code.identity(code.describe(accept))") == 1
    manager.write_text(original.replace("code.identity(code.describe(accept))", "code.identity(code.describe(remember))"))
    refused = work / "private-attempt.hpkg"
    response = run_json(hirsel, env, "pack", source, "--offline", "-o", refused, "--json", expected_code=2)
    assert "not registered by the selected Place" in str(response) and not refused.exists(), response


def inbox_message(result, inspected):
    """Build the argument to the synthetic Hub, retaining the reviewed operation."""
    review = result["distribution"]
    binding = review["attachment"]
    expected = binding["expected"]
    assert binding["fates"] in (None, "empty")
    seed = bytes.fromhex(review["installation"])
    operation = bytes.fromhex(review["operation"])
    revision = bytes.fromhex(result["revision"])
    assert len(seed) == len(operation) == 16 and len(revision) == 32
    return (field(operation) + field(revision) + field(seed) + field(bytes.fromhex(binding["key"]))
            + field(expected["name"].encode() if expected else b"")
            + (expected["activation"] if expected else 0).to_bytes(8, "little")
            + bytes([binding["retire"]]) + staged(review, inspected))


def sign_children(hirsel, work, env, info):
    from deploy_app_registry import enroll

    publishers = [enroll(info, work, i) for i in range(2)]
    (work / "config").chmod(0o700)
    (work / "config/hirsel").chmod(0o700)
    env["SSL_CERT_FILE"] = info["ca"]
    releases = {}
    for alias, index, edition in (("a", 0, 1), ("b", 1, 1), ("b", 1, 2)):
        tag = f"{alias}{edition}"
        name, pem = publishers[index]
        checkout = work / tag
        source = sources(checkout, edition)
        archive = work / f"{tag}.hpkg"
        report = run_json(hirsel, env, "pack", source, "--app-name", name, "--key", pem,
                          "--version", f"1.{edition - 1}.0", "-o", archive, "--json")["result"]
        inspected = run_json(hirsel, env, "inspect", archive, "--member", "api", "--offline",
                             "--package-store", work / "recipient", "--json")["result"]
        assert report["root"] == inspected["root"] and report["declarations"] == inspected["declarations"]
        staged(inspected, inspected)
        releases[tag] = inspected
        if tag != "a1":
            shutil.rmtree(checkout)
    assert publishers[0][0] != publishers[1][0]
    for _, pem in publishers:
        pem.unlink()
    a, b, next_b = releases["a1"], releases["b1"], releases["b2"]
    assert a["release"]["lineage"] != b["release"]["lineage"] == next_b["release"]["lineage"]
    assert a["root"] == b["root"] and a["evidence"] != b["evidence"]
    # Exercise the fixture codec before an installed host supplies real receipt IDs.
    operation, revision, seed = bytes(range(16)), bytes(range(32)), bytes(range(16, 32))
    binding = {"expected": None, "fates": None, "key": "02", "retire": False}
    review = dict(b, operation=operation.hex(), installation=seed.hex(), attachment=binding)
    message = inbox_message({"distribution": review, "revision": revision.hex()}, b)
    assert message == (field(operation) + field(revision) + field(seed) + field(b"\x02")
                       + field(b"") + bytes(9) + staged(b, b))
    for change in ("source", "lock", "assets", "publisher", "version"):
        wrong = deepcopy({"publisher": a, "version": next_b}.get(change, b))
        item = wrong["publication_input"]
        if change == "source":
            item["payload"] = item["payload"].replace(b"sidecar-v1".hex(), b"sidecar-v2".hex())
        if change == "lock":
            payload = bytearray.fromhex(item["payload"])
            name = len(b"hirsel.lock").to_bytes(8, "little") + b"hirsel.lock"
            start = payload.index(name) + len(name)
            size = int.from_bytes(payload[start:start + 8], "little")
            assert 0 < size <= len(payload) - start - 8
            payload[start + 8 + size // 2] ^= 1
            item["payload"] = payload.hex()
        if change == "assets":
            item["assets"]["site"]["version.txt"] = b"edition 2".hex()
        try:
            staged(b, wrong)
        except AssertionError:
            continue
        raise AssertionError(f"manager accepted changed {change}")
    assert releases["b2"]["root"] != releases["b1"]["root"]
    return releases
