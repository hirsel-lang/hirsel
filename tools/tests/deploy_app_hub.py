"""Exercise the owner-selected recovered inbox of a synthetic installed Hub."""

from copy import deepcopy
import hashlib
import json
import shutil
import subprocess
import time

from deploy_e2e_golden_path import (
    FIXTURE_ROOT, approve_creation, free_address, product_env, run_cli, run_json, running_launcher, wait_ready,
)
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
    # Published children receive their asset root without the sidecar's CLI flags.
    body = body[:body.index("fn has_flag(")] + body[body.index("fn session_config("):]
    guard = '    if !has_flag(args, "--tag") {'
    assert body.count(guard) == 1
    body = body.replace(guard, f'''    let mut edition: Bytes = list.with_capacity(32u64)
    std.file.read(site, mut edition, "version.txt") ?=> |_| Exit(status: 2u8)
    if edition != b"edition {version}" {{''')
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
    packed = run_json(hirsel, env, "pack", source, "--offline", "-o", archive, "--json", cwd=work)["result"]
    result = run_json(hirsel, env, "inspect", archive, "--member", "api", "--offline", "--json", cwd=work)["result"]
    assert result["root"] == packed["root"] and result["declarations"] == packed["declarations"]
    [offer] = result["permissions"]["hub"]
    assert (offer["key"], offer["kind"], offer["recovery"]) == ("accept", "Transact", "Recovered")
    staged(result, result)
    manager = checkout / "hub/main.hirsel"
    original = manager.read_text()
    assert original.count("code.identity(code.describe(accept))") == 1
    manager.write_text(original.replace("code.identity(code.describe(accept))", "code.identity(code.describe(remember))"))
    refused = work / "private-attempt.hpkg"
    response = run_json(hirsel, env, "pack", source, "--offline", "-o", refused, "--json", expected_code=2, cwd=work)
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
                          "--version", f"1.{edition - 1}.0", "-o", archive, "--json", cwd=work)["result"]
        inspected = run_json(hirsel, env, "inspect", archive, "--member", "api", "--offline",
                             "--package-store", work / "recipient", "--json", cwd=work)["result"]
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


def host_manager(hirsel, work, env, data):
    """Prepare only the manager's service recipe. Child code comes from checked publications."""
    hub = work / "a1/hub"
    recipe, _ = run_cli(
        hirsel, product_env(env), "build", hub, "--entry", "local/hub@1/main/main",
        "--emit", "recipe", "--backend", "direct", "--code-store", work / "code", "--offline", cwd=work,
    )
    recipe = recipe.strip()
    assert len(bytes.fromhex(recipe)) == 32
    shutil.rmtree(hub.parent)
    data["recipe"] = recipe


def install_manager(hirsel, work, env, data):
    address = free_address()
    review = work / "manager.json"
    plan = run_json(hirsel, env, "deploy", work / "a1.hpkg", "--as", "site", "--offline",
                    "--set", "deploy.tenant.hub=test", "--set", "deploy.trusted.hub=true",
                    "--set", "deploy.listen.hub=" + address, "--recipe", "hub=" + data["recipe"],
                    "--code-store", work / "code", "--package-store", work / "recipient",
                    "--plan-out", review, "--json")
    assert plan["result"]["distribution"]["reviewable"] and plan["outcome"]["effect"] == "none"
    staged(plan["result"]["distribution"], data["releases"]["a1"])
    [data["manager"]] = plan["result"]["distribution"]["physical_groups"]
    saved = run_json(hirsel, env, "op", "decide", f"@{review}", "--wait", "--json", expected_code=75)
    [creation] = saved["result"]["roots"]
    approve_creation(hirsel, env, creation)
    data["manager_revision"] = saved["result"]["revision"]
    wait_ready(address)


def installed(hirsel, work, env, data):
    state = work / "host"
    state.mkdir(mode=0o700)
    with running_launcher(hirsel, state, env, work / "launcher.log"):
        install_manager(hirsel, work, env, data)
        data["first"] = attach(hirsel, work, env, data, "a1", "create")
        siblings(hirsel, work, env, data)


def scope(alias):
    return ["--tenant", "test", "--instance", alias, "--member", "hub" if alias == "site" else "api"]


def page(hirsel, env, alias):
    return run_json(hirsel, env, "call", *scope(alias), "--list")


def refused_child(hirsel, work, env, manager, key, why):
    [inbox] = manager["offers"]
    path = work / f"refused-{key}.json"
    run_json(hirsel, env, "deploy", work / "b1.hpkg", "--as", "refused", "--offline",
             "--package-store", work / "recipient", "--set", "deploy.tenant.hub=test",
             "--set", f"deploy.attach.hub.items=site,{key},create",
             "--set", "deploy.manager=" + inbox["selection"], "--plan-out", path, "--json")
    response = run_json(hirsel, env, "op", "decide", f"@{path}", "--json", expected_code=1)
    assert response["outcome"]["effect"] == "none" and response["error"]["code"] == "denied", response
    assert why in response["error"]["message"], response


def attach(hirsel, work, env, data, tag, action, previous=None):
    alias = tag[0]
    key = {"a": "01", "b": "02"}[alias]
    manager = page(hirsel, env, "site")
    assert manager["revision"] == data["manager_revision"]
    [offer] = manager["offers"]
    assert offer["recovery"] == "Recovered" and offer["key"] == "accept"
    command = (["update", "--instance", alias, work / f"{tag}.hpkg"] if previous
               else ["deploy", work / f"{tag}.hpkg", "--as", alias])
    if previous:
        command.extend(["--set", "deploy.previous_revision=" + previous["revision"]])
    command.extend(["--offline", "--package-store", work / "recipient", "--set", "deploy.tenant.hub=test",
                    "--set", f"deploy.attach.hub.items=site,{key},{action}"])
    if alias == "a":
        refused = run_json(hirsel, env, *command, "--json", expected_code=2)
        assert "exact recovered deploy.manager selection" in str(refused) and refused["outcome"]["effect"] == "none"
        authority, selected = offer["selection"].split("/")
        foreign = f"{int(authority, 16) ^ 1:032x}/{selected}"
        refused = run_json(hirsel, env, *command, "--set", "deploy.manager=" + foreign, "--json", expected_code=2)
        assert "current reviewed recovered manager interface" in str(refused) and refused["outcome"]["effect"] == "none"
    path = work / f"{tag}-{action}.json"
    planned = run_json(hirsel, env, *command, "--set", "deploy.manager=" + offer["selection"],
                       "--plan-out", path, "--json")
    review = planned["result"]["distribution"]
    inspected = data["releases"][tag]
    staged(review, inspected)
    binding = review["attachment"]
    assert binding["revision"] == manager["revision"] and binding["group"] == data["manager"]
    assert binding["key"] == key and review["manager_interface"]["selection"] == offer["selection"]
    target = {k: binding[k] for k in ("manager", "revision", "group", "birth", "activation", "store",
                                      "class_birth", "retirement_revision", "ceiling", "class")}
    if "target" not in data:
        data["target"] = target
    assert data["target"] == target
    assert planned["result"]["members"] == [] and review["effective_grants"] == {}
    assert review["recipes"] == {} and review["site_reviews"] == []
    if previous:
        assert review["installation"] == previous["distribution"]["installation"]
        assert review["attachment"]["expected"] == previous["child"]
    decision = [str(hirsel), "op", "decide", f"@{path}", "--json"]
    response = run_json(hirsel, env, *decision[1:], expected_code=75)
    assert response["outcome"]["kind"] == "AwaitManager"
    pending = response["result"]
    assert pending["settled"] is False and response["outcome"]["effect"] == "partial"
    assert "child" not in pending and "endpoint" not in pending
    assert pending["distribution"]["attachment"] == binding
    assert pending["distribution"]["operation"] == review["operation"]

    def submit(intent, tag, value):
        arg = inbox_message(intent, inspected)
        assert len(arg) + 4 <= offer["args_max"]
        reply = run_json(hirsel, env, "call", *scope("site"), "--allow", offer["selection"],
                         "--", offer["entry"], "--arg", arg.hex())
        assert reply == {"tag": "Returned", "value": {"tag": tag, "value": value}}, reply

    if alias == "a":
        # Recover the saved operation before the manager has received any work.
        replay = run_json(hirsel, env, *decision[1:], expected_code=75)
        assert replay["outcome"]["kind"] == "AwaitManager" and replay["result"] == pending
    submit(pending, "Ok", 1)
    if alias == "a":
        # A fresh call reaches the recovered inbox with the same installation operation.
        submit(pending, "Ok", 0)
        changed = bytearray.fromhex(pending["revision"])
        changed[0] ^= 1
        submit(dict(pending, revision=changed.hex()), "Error", 3)
    # The catalog has already acknowledged the exact intent. The CLI will only
    # observe this operation while that head is current.
    deadline = time.monotonic() + 300
    while time.monotonic() < deadline:
        observed = subprocess.run(decision, env=env, text=True, capture_output=True)
        assert observed.returncode in (0, 75), (observed.stdout, observed.stderr)
        answer = json.loads(observed.stdout)
        result = answer["result"]
        assert result["revision"] == pending["revision"] and result["distribution"] == pending["distribution"]
        if observed.returncode == 0:
            assert result["settled"] and answer["outcome"]["kind"] == ("Retired" if action == "retire" else "Installed")
            if action == "retire":
                assert "child" not in result and "endpoint" not in result
            else:
                assert result["endpoint"] == "Private"
            print("settled", tag, action, result["revision"], flush=True)
            return result
        assert answer["outcome"]["kind"] == "AwaitManager"
        assert result == pending
        time.sleep(0.5)
    raise AssertionError(f"unsettled {tag} {action} {pending['revision']}")


def siblings(hirsel, work, env, data):
    first = data["first"]
    before = page(hirsel, env, "a")
    offers = {o["key"]: o["selection"] for o in before["offers"]}
    assert before["installation"] == first["distribution"]["installation"]

    def current(name):
        row = run_json(hirsel, env, "status", "--group", name, "--json")["result"]
        assert not row["stale"] and row["store_id"]
        return {k: row[k] for k in ("incarnation", "activation", "assembly", "generation", "store_id", "recipe")}

    manager = current(data["manager"])
    child = current(first["child"]["name"])
    assert manager["recipe"] == data["recipe"] and manager["store_id"] == data["target"]["store"]
    assert child["store_id"] == first["child"]["store"] != manager["store_id"]
    assert before["revision"] == first["revision"]
    manager_permissions = page(hirsel, env, "site")
    args = [str(hirsel), "mcp", *scope("a"), "--allow", offers["bump"], "--allow", offers["total"]]
    with subprocess.Popen(args, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE) as session:
        counter = 0

        def request(method, **params):
            nonlocal counter
            counter += 1
            session.stdin.write(json.dumps({"jsonrpc": "2.0", "method": method, "id": counter, "params": params}) + "\n")
            session.stdin.flush()
            answer = json.loads(session.stdout.readline())
            assert answer["id"] == counter and "error" not in answer, answer
            return answer["result"]

        def unchanged():
            assert current(data["manager"]) == manager
            assert current(first["child"]["name"]) == child
            assert page(hirsel, env, "site") == manager_permissions
            assert page(hirsel, env, "a") == before
            [resource] = request("resources/read", uri="hirsel://place/main/total")["contents"]
            cut = json.loads(resource["text"])
            assert cut["complete"] is True and cut["value"] == 7

        request("initialize", protocolVersion="2025-03-26", capabilities={}, clientInfo={"name": "law", "version": "1"})
        write = request("tools/call", name="main.bump", arguments={"arg": 7})
        assert write["structuredContent"]["value"] == {"tag": "Ok", "value": 7}, write
        refused_child(hirsel, work, env, manager_permissions, "01", "the child key belongs to another installation")
        unchanged()
        other = attach(hirsel, work, env, data, "b1", "create")
        assert other["child"]["store"] != first["child"]["store"]
        assert other["distribution"]["installation"] != before["installation"]
        second = page(hirsel, env, "b")
        assert second["release"]["lineage"] != before["release"]["lineage"]
        assert second["revision"] == other["revision"] and second["root"] == before["root"]
        assert second["installation"] == other["distribution"]["installation"]
        total = next(o for o in second["offers"] if o["key"] == "total")
        assert total["selection"] != offers["total"]
        fresh = run_json(hirsel, env, "call", *scope("b"), "--allow", total["selection"], "--", "main/total")
        assert fresh["tag"] == "Cut" and fresh["complete"] is True and fresh["value"] == 0
        stdout, stderr = run_cli(hirsel, env, "call", *scope("b"), "--allow", offers["total"],
                                 "--", "main/total", expected_code=2)
        assert not stdout and "stale or foreign application selection" in stderr
        refused_child(hirsel, work, env, manager_permissions, "03", "the reviewed class has no free child slot")
        unchanged()
        upgraded = attach(hirsel, work, env, data, "b2", "upgrade,empty", other)
        assert upgraded["child"]["store"] == other["child"]["store"]
        assert upgraded["child"]["activation"] != other["child"]["activation"]
        changed = page(hirsel, env, "b")
        assert changed["installation"] == second["installation"]
        assert changed["revision"] == upgraded["revision"] and changed["root"] != second["root"]
        assert changed["release"]["lineage"] == second["release"]["lineage"]
        unchanged()
        removed = attach(hirsel, work, env, data, "b2", "retire", upgraded)
        assert "child" not in removed
        stdout, stderr = run_cli(hirsel, env, "call", *scope("b"), "--list", expected_code=2)
        assert not stdout and "no current authorized App member" in stderr
        unchanged()
        session.stdin.close()
        assert session.wait() == 0
