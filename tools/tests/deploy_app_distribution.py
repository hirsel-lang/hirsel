"""Check portable App declarations and the signed local installation lifecycle."""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path
import tempfile

from deploy_e2e_processes import descendants, fence_store_owner, store_holders
from deploy_e2e_golden_manifest import _package_manifest
from deploy_e2e_golden_path import (
    FIXTURE_ROOT, approve_creation, decide, free_address, product_env, run_cli,
    run_json, running_launcher, wait_ready, ws_call, ws_query,
)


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

    def binding(param, count):
        return f'''
        app.class(b, "{param}", app.published(app.template("child", "ceiling"), {count}),
            app.ClassPolicy(children: 2, memory: 4096, retire: app.Keep, room: app.Process,
                fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),
        app.publication(b, "{param}", a),'''

    original = source.read_text().replace("app.host(a)", "app.local(a)").replace(
        "app.host(b),", "app.host(b)," + binding("items", 3),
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
        ceiling = publication["ceiling"]
        assert (ceiling["code"], ceiling["count"], ceiling["package"]) == ("Published", 3, "ceiling")
        assert ceiling["grants"] == ["Clock"] and ceiling["front"] is None
        assert ceiling["policy"] == {
            "children": 2, "memory": 4096, "retire": "Keep", "room": "Process",
            "fork": False, "origin": None, "asset_bytes": 0, "net_allowances": None, "delegation": None,
        }
        assert publication["permissions"] == result["permissions"]["api"]
        assert publication["assets"] is None
        assert report["result"]["declarations"] == result["declarations"]
        assert report["result"]["root"] == result["root"]
        return result["declarations"], publication["tree"], result["root"]

    source.write_text(original)
    first, tree, _ = packed("publication")
    staged = run_json(hirsel, env, "inspect", work / "publication.hpkg",
                      "--member", "api", "--offline", "--json")["result"]["publication_input"]
    assert (staged["hub"], staged["param"], staged["member"]) == ("worker", "items", "api")
    assert staged["assets"] == {} and staged["asset_generation"] is None
    payload = bytes.fromhex(staged["payload"])

    def field(value):
        return len(value).to_bytes(8, "little") + value

    def digest(body):
        return hashlib.sha256(field(b"hirsel.app-publication.v1") + field(body)).digest()

    assert digest(payload) == bytes(tree) == bytes.fromhex(staged["tree"])
    assert digest(payload[:-1] + bytes([payload[-1] ^ 1])) != bytes(tree)
    assert payload.startswith(field(b"api") + (1).to_bytes(8, "little") + field(b"Clock"))
    assert field(b"hirsel.lock") in payload and field(b"hirsel.hcfg") in payload
    assert field(b"worker/main.hirsel") not in payload
    child = checkout / "api/main.hirsel"
    assert field(b"api/main.hirsel") + field(child.read_bytes()) in payload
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

    # The encoded parameter "z" sorts before "items" even though it was declared last.
    child.write_text(registered)
    manager.write_text(manager.read_text().replace("main(items:", "main(z: places.Places, items:"))
    source.write_text(original.replace(binding("items", 3), binding("items", 3) + binding("z", 7)))
    pair = work / "pair.hpkg"
    run_json(hirsel, env, "pack", source, "--offline", "-o", pair, "--json")
    rows = run_json(hirsel, env, "inspect", pair, "--offline", "--json")["result"]["publications"]
    assert [(r["hub"], r["param"], r["member_key"], r["ceiling"]["count"]) for r in rows] == [
        ("worker", "z", "api", 7), ("worker", "items", "api", 3),
    ]
    assert rows[0]["tree"] == rows[1]["tree"] == tree
    ambiguous = run_json(hirsel, env, "inspect", pair, "--member", "api", "--offline", "--json", expected_code=2)
    assert "ambiguous publication member" in str(ambiguous)


def counter_bindings(registration, member):
    """Offer one recovered callable under two limits and share bulk across members."""
    start = registration.index("        runner.PermissionOffer(")
    row = registration[start:registration.index("    ]", start)]
    bulk = row.replace('key: "double"', 'key: "bulk"').replace('member: "api"', f'member: "{member}"')
    if member == "api":
        bump = (bulk.replace("describe(double)", "describe(bump)")
                .replace("runner.Compute", "runner.Transact")
                .replace("recovery: None", "recovery: Some(runner.Recovered)")
                .replace("result_fp: 10214084778917392428", "result_fp: 4334356556634703463")
                .replace("Double a number", "Increment by at most 32"))
        write = bump.replace('key: "bulk"', 'key: "write"').replace("at most 32", "at most 4")
        # The compute identity encodes shorter than the transaction identity.
        bulk = bulk + bump + write + row
    return registration[registration.index("fn app_permissions"):].replace(row, bulk) + """
fn check(context: runner.PermissionContext, offer: runner.PermissionOffer, args: Bytes) -> bool {
    let Ok(value) = std.codec.decode(std.codec.of_u64(), args) else {
        return false
    }
    if list.len(context.caller) == 0 || list.len(context.grant) == 0
        || list.len(context.request) != 16 || list.len(context.intent) != 32
        || offer.interface != "numbers" {
        return false
    }
    if offer.identity == code.identity(code.describe(bump)) {
        return (offer.key == "write" && value <= 4) || (offer.key == "bulk" && value <= 32)
    }
    offer.identity == code.identity(code.describe(double))
        && (offer.key == "bulk" || offer.key == "double")
}
"""


def stage_sources(checkout, version, *, shared_keys=False):
    checkout.mkdir()
    (checkout / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["api", "worker"])')
    source = checkout / "app.hirsel"
    source.write_text((FIXTURE / "app.hirsel").read_text().replace(
        "app.host(b),", 'app.host(b),\n        http.publish(http.site(app.origin("web"), a)),'
        + ('\n        app.expose(app.endpoint(b, "numbers", app.Runner)),' if shared_keys else '')
    ))
    for member in ("api", "worker"):
        directory = checkout / member
        directory.mkdir()
        package = f"local/{member}"
        (directory / "hirsel.hcfg").write_text(_package_manifest(
            package, f"1.{version - 1}.0", ['Dir(".")', 'Clock', 'Random', 'Tasks'],
        ).replace("    program:", """    build: Some(Build(root_limit: Some(134217728))),
    place: Some(Place(n_place: Some(1048576))),
    program:"""))
        body = (FIXTURE_ROOT / "sidecar/main.hirsel").read_text().replace(
            "sidecar-v1", f"sidecar-v{version}"
        )
        if member == "api" or shared_keys:
            registration = (FIXTURE / "api/main.hirsel").read_text()
            body = body.replace("    runner.query(mut reg, code.describe(total)", """
    runner.on_permission(mut reg, check)?
    runner.compute(mut reg, code.describe(double), 65536u64, runner.DEFAULT_STEPS)?
    runner.query(mut reg, code.describe(total)""")
            body += '\n' + registration[registration.index("fn double"):registration.index("fn register")]
            if shared_keys:
                body += counter_bindings(registration, member)
            else:
                body += registration[registration.index("fn app_permissions"):] + """
fn check(context: runner.PermissionContext, offer: runner.PermissionOffer, args: Bytes) -> bool {
    list.len(context.caller) > 0u64 && offer.key == "double" && list.len(args) == 8u64
}
"""
        (directory / "main.hirsel").write_text(body)
    return source


def check_counter_permissions(hirsel, work, env):
    source = stage_sources(work / "counter", 1, shared_keys=True)
    archive = work / "counter.hpkg"
    packed = run_json(hirsel, env, "pack", source, "--offline", "-o", archive, "--json")["result"]
    opened = run_json(hirsel, env, "inspect", archive, "--offline", "--json")["result"]
    assert packed["root"] == opened["root"] and packed["declarations"] == opened["declarations"]
    offers = opened["permissions"]
    compute, bulk, write, original = offers["api"]
    [worker] = offers["worker"]
    assert [o["key"] for o in offers["api"]] == ["bulk", "bulk", "write", "double"]
    assert worker["key"] == "bulk"
    assert compute["identity"] == original["identity"] != worker["identity"]
    assert bulk["identity"] == write["identity"] and b"bump" in bytes(bulk["identity"])
    assert bulk["recovery"] == write["recovery"] == "Recovered"

    member = source.parent / "api/main.hirsel"
    member.write_text(member.read_text().replace("Some(runner.Recovered)", "Some(runner.Unrecovered)", 1))
    refused = work / "wrong-recovery.hpkg"
    report = run_json(hirsel, env, "pack", source, "--offline", "-o", refused, "--json", expected_code=2)
    assert "permission contract differs from registration" in str(report) and not refused.exists(), report


def stage_release(hirsel, work, env, name, key, version):
    """Build the same checked sources locally, then remove the checkout."""
    checkout = work / f"release-{version}"
    source = stage_sources(checkout, version, shared_keys=version == 1)
    recipes = {}
    for member in ("api", "worker"):
        directory = checkout / member
        package = f"local/{member}"
        recipe, _ = run_cli(
            hirsel, product_env(env), "build", directory, "--entry", f"{package}@1/main/main",
            "--emit", "recipe", "--backend", "cranelift", "--code-store", work / "code",
            "--offline", cwd=work,
        )
        print("local recipe", member, version, flush=True)
        recipes[member] = recipe.strip()
        assert len(bytes.fromhex(recipes[member])) == 32
    archive = work / f"release-{version}.hpkg"
    packed = run_json(hirsel, env, "pack", source, "--app-name", name, "--key", key,
                      "--version", f"1.{version - 1}.0", "-o", archive, "--json")["result"]
    shutil.rmtree(checkout)
    return archive, recipes, packed


def lifecycle(hirsel, work, env, data, phase):
    releases = {int(v): (work / f"release-{v}.hpkg", *row) for v, row in data["releases"].items()}
    state = work / "host"
    state.mkdir(mode=0o700, exist_ok=True)
    log = work / "launcher.log"
    recipient = work / "recipient"
    aliases = ("personal", "work")
    members = ("api", "worker")
    addresses = data["addresses"]
    groups = data.setdefault("groups", {})
    stores = data.setdefault("stores", {})
    consent = work / "check-consent"
    if phase == "personal":
        source = shutil.copytree(FIXTURE_ROOT / "consent", work / "consent")
        run_cli(hirsel, env, "build", source, "--offline", "--backend", "cranelift", "-o", consent, cwd=work)

    def run(*args, expected=0):
        return run_json(hirsel, env, *args, "--json", expected_code=expected)

    def plan(alias, version, previous=None):
        archive, recipes, packed = releases[version]
        upgrading = previous is not None
        command = ["update", "--instance", alias, archive] if upgrading else ["deploy", archive, "--as", alias]
        if upgrading:
            command.extend(["--set", f"deploy.previous_revision={previous}"])
        else:
            command.extend(["--set", f"deploy.origin.web={alias}.example"])
        command.extend(["--offline", "--code-store", work / "code", "--package-store", recipient])
        for member in members:
            command.extend([
                "--recipe", f"{member}={recipes[member]}",
                "--set", f"deploy.listen.{member}={addresses[alias][member]}",
                "--set", f"deploy.tenant.{member}=test",
                "--set", f"deploy.trusted.{member}=true",
                "--set", f'deploy.arguments.{member}=["--tag","counter"]',
            ])
        output = work / f"{alias}-{version}.json"
        if upgrading:
            swapped = command.copy()
            swapped[swapped.index(f"api={recipes['api']}")] = f"api={recipes['worker']}"
            wrong = run(*swapped, expected=2)
            assert "recipe entry differs" in str(wrong) and wrong["outcome"]["effect"] == "none", wrong
            stale = command.copy()
            stale[stale.index(f"deploy.previous_revision={previous}")] = "deploy.previous_revision=" + "00" * 32
            assert "predecessor conflict" in str(run(*stale, expected=2))
        result = run(*command, "--plan-out", output)
        assert result["outcome"]["effect"] == "none", result
        review = result["result"]["distribution"]
        assert review["reviewable"] and review["root"] == packed["root"], review
        assert review["declarations"] == packed["declarations"]
        assert review["bindings"] == [f"deploy.origin.web={alias}.example"]
        assert [o["key"] for o in review["permissions"]["api"]] == (
            ["bulk", "bulk", "write", "double"] if version == 1 else ["double"])
        assert [o["key"] for o in review["permissions"]["worker"]] == (["bulk"] if version == 1 else [])
        assert review["recipes"] == recipes
        assert result["result"]["previous"] == previous
        physical = dict(zip(result["result"]["members"], review["physical_groups"], strict=True))
        assert groups.setdefault(alias, physical) == physical
        assert json.loads(output.read_text())["result"] == result["result"]
        return output

    def submit(path, expected=75):
        return run("op", "decide", f"@{path}", "--wait", expected=expected)

    def verify(alias, version, totals):
        for member, amount in zip(members, totals, strict=True):
            group = groups[alias][member]
            status = run("status", "--group", group)["result"]
            assert status["recipe"] == releases[version][1][member], status
            assert status["store_id"] and stores.setdefault(group, status["store_id"]) == status["store_id"]
            address = addresses[alias][member]
            wait_ready(address, on_fail=lambda: log.read_text(errors="replace")[-2000:])
            module = state / "objects/modules" / status["assembly"]
            url = f"ws://{address}/hirsel"
            assert ws_query(hirsel, env, module, url, "main/version") == f"sidecar-v{version}"
            assert ws_query(hirsel, env, module, url, "main/total") == amount

    def bump(member, value, total):
        group = groups["work"][member]
        status = run("status", "--group", group)["result"]
        module = state / "objects/modules" / status["assembly"]
        url = f'ws://{addresses["work"][member]}/hirsel'
        assert ws_call(hirsel, env, module, url, "main/bump", str(value)) == total

    def permission(alias, version, previous=None):
        def target(member):
            return ["--tenant", "test", "--instance", alias, "--member", member]

        worker = run_json(hirsel, env, "call", *target("worker"), "--list")
        page = run_json(hirsel, env, "call", *target("api"), "--list")
        if version == 1:
            compute, bulk, write, offer = page["offers"]
            [other] = worker["offers"]
            assert bulk["key"] == compute["key"] == other["key"] == "bulk" and write["key"] == "write"
            assert bulk["entry"] == write["entry"] == "main/bump"
            assert bulk["identity"] == write["identity"] and bulk["recovery"] == write["recovery"] == "Recovered"
            assert compute["entry"] == other["entry"] == "main/double"
            assert compute["identity"] == offer["identity"] != other["identity"]
        else:
            [offer] = page["offers"]
            assert worker["offers"] == []
        assert offer["key"] == "double" and offer["entry"] == "main/double"
        selection = offer["selection"]
        invoke = ["--", offer["entry"], "--arg", "7"]
        if previous is not None:
            assert previous != selection
            stdout, stderr = run_cli(hirsel, env, "call", *target("api"), "--allow", previous,
                                     *invoke, expected_code=2)
            assert not stdout and "stale or foreign application selection" in stderr
        operation = os.urandom(16).hex()
        result = run_json(hirsel, env, "call", *target("api"), "--allow", selection,
                          "--request-id", operation, *invoke)
        assert result["tag"] == "Returned" and result["value"] == 14, result
        authority, encoded = selection.split("/")
        assert authority == page["authority"] and len(authority) == 32
        receipts = Path(env["XDG_STATE_HOME"]) / "hirsel/operations"
        issued = json.loads((receipts / f"call-{authority}-{operation}.issued").read_text())
        assert isinstance(issued, list) and len(bytes(issued)) == 16
        if phase == "personal":
            selections = [o["selection"] for o in (write, bulk, compute, other)]
            assert all(s.startswith(authority + "/") for s in selections)
            assert len(set(selections + [selection])) == 5
            subprocess.run([consent, authority[:16], authority[16:], encoded,
                            *(s.split("/")[1] for s in selections)], cwd=state, env=env, check=True)
            verify(alias, version, [17, 0])
            # The CLI must dispatch the narrower binding, even with bulk listed first.
            bump_args = ["call", *target("api"), "--allow", write["selection"], "--", write["entry"], "--arg"]
            stdout, stderr = run_cli(hirsel, env, *bump_args, "17", expected_code=2)
            assert not stdout and "App permission denied" in stderr
            reply = run_json(hirsel, env, *bump_args, "4")
            assert reply == {"tag": "Returned", "value": {"tag": "Ok", "value": 21}}, reply
            stdout, stderr = run_cli(hirsel, env, "mcp", *target("api"), "--allow", bulk["selection"],
                                     "--allow", write["selection"], expected_code=2, stdin="")
            assert not stdout and "one exact binding per MCP entry" in stderr
        request = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}) + "\n"
        for approved in (False, True):
            allow = ["--allow", selection] if approved else []
            reply = run_json(hirsel, env, "mcp", *target("api"), *allow, stdin=request)
            assert [r["name"] for r in reply["result"]["tools"]] == (["main.double"] if approved else [])
        return selection

    def completed(path):
        result = submit(path, 0)
        assert result["outcome"] == {"kind": "DeploymentSaved", "effect": "committed"}, result
        rows = result["result"]["roots"]
        assert len(rows) == 2 and {r["group"] for r in rows} == set(groups["work"].values())
        for row in rows:
            assert row["outcome"]["kind"] == "Completed" and row["result"]["phase"] == "installed", row
        return result["result"]["revision"]

    with running_launcher(hirsel, state, env, log) as proc:
        if phase == "review":
            plans = {alias: plan(alias, 1) for alias in aliases}
            releases[1][0].unlink()
            for field in ("bindings", "permissions"):
                changed = json.loads(plans["work"].read_text())
                review = changed["result"]["distribution"]
                if field == "bindings":
                    review["bindings"][0] = "deploy.origin.web=other.example"
                else:
                    [offer] = review["permissions"]["worker"]
                    assert offer["review"] == "Double a number"
                    offer["review"] = "Double one number"
                assert review["declarations"] == releases[1][2]["declarations"]
                tampered = work / f"changed-{field}.json"
                tampered.write_text(json.dumps(changed))
                refusal = submit(tampered, 2)
                assert "APP-STALE" in str(refusal) and refusal["outcome"]["effect"] == "none", refusal
        elif phase in aliases:
            saved = work / f"{phase}-1.json"
            first = submit(saved)["result"]
            assert len(first["roots"]) == 2
            # A member resumes from the saved review. Keep the archive and its digest and
            # change one saved offer: the member refuses, and the same decision then succeeds.
            operation = json.loads(saved.read_text())["operation"]["id"]
            frozen = Path(env["XDG_STATE_HOME"]) / "hirsel/operations" / (operation.replace("/", "-") + ".json")
            reviewed = frozen.read_bytes()
            archive = frozen.with_suffix(".hpkg").read_bytes()
            changed = json.loads(reviewed)
            [offer] = changed["result"]["distribution"]["permissions"]["worker"]
            assert offer["review"] == "Double a number"
            offer["review"] = "Double one number"
            frozen.write_text(json.dumps(changed))
            held = first["roots"][0]
            refusal = decide(hirsel, env, held["operation"], held, "Approve", expected_code=2)
            assert "APP-STALE" in str(refusal) and refusal["outcome"]["effect"] == "none", refusal
            assert frozen.with_suffix(".hpkg").read_bytes() == archive
            frozen.write_bytes(reviewed)
            for row in first["roots"]:
                approve_creation(hirsel, env, row)
            verify(phase, 1, [0, 0])
            data["selection"] = permission(phase, 1, data.get("selection"))
            assert submit(saved, 0)["outcome"] == {"kind": "AlreadyAt", "effect": "none"}
            if phase == "work":
                assert len(set(stores.values())) == 4
                bump("api", 7, 7)
                bump("worker", 3, 3)
                verify("personal", 1, [21, 0])
                data["previous"] = first["revision"]
        elif phase == "update":
            verify("work", 1, [7, 3])
            update = plan("work", 2, data["previous"])
            releases[2][0].unlink()
            data["revision"] = completed(update)
            data["selection"] = permission("work", 2, data["selection"])
        elif phase == "crash":
            verify("work", 2, [7, 3])
            bump("api", 4, 11)
            group = groups["work"]["api"]
            store = state / "groups" / group
            before = run("status", "--group", group)["result"]
            [pid] = store_holders(descendants(proc.pid), store)
            assert subprocess.check_output(["ps", "-o", "comm=", "-p", str(pid)]).strip() == b"pack_host"
            fence_store_owner(proc.pid, store, "pack_host")
            verify("work", 2, [11, 3])
            after = run("status", "--group", group)["result"]
            assert int(after["generation"]) > int(before["generation"])
            assert after["activation"] == before["activation"]
            data["selection"] = permission("work", 2, data["selection"])
            verify("personal", 1, [21, 0])
        elif phase == "rollback":
            rollback = work / "rollback.json"
            review = run("rollback", "--revision", data["revision"], "--plan", "--plan-out", rollback)
            assert review["outcome"] == {"kind": "Planned", "effect": "none"}
            assert review["result"]["previous"] == data["revision"]
            assert review["result"]["install_id"] == json.loads((work / "work-1.json").read_text())["result"]["install_id"]
            assert completed(rollback) != data["revision"]
            permission("work", 1, data["selection"])
            verify("work", 1, [11, 3])
            verify("personal", 1, [21, 0])
        assert subprocess.check_output(["ps", "-o", "comm=", "-p", str(proc.pid)]).strip() == b"hirsel"


PHASES = ("stage", "review", "personal", "work", "update", "crash", "rollback")


HUB_PHASES = ("hub-stage", "hub-recipe", "hub-live")


def check_lifecycle(hirsel, work, boot, phase):
    """Run each phase once in a fresh bounded scope with the same private working directory."""
    phases = HUB_PHASES if phase in HUB_PHASES else PHASES
    if phase == phases[0]:
        work.mkdir(mode=0o700)
    assert work.stat().st_uid == os.getuid() and work.stat().st_mode & 0o077 == 0
    position = phases.index(phase)
    # Refuse to repeat a phase after a lost reply. Inspect the saved operations first.
    (work / f"{phase}.started").touch(exist_ok=False)
    env = dict(os.environ, XDG_CONFIG_HOME=str(work / "config"), XDG_STATE_HOME=str(work / "state"),
               XDG_CACHE_HOME=str(work / "cache"), NO_PROXY="127.0.0.1")
    for key in ("SSL_CERT_DIR", "SSH_AUTH_SOCK", "HIRSEL_OWNER_KEY", "HIRSEL_SIGNING_KEY",
                "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"):
        env.pop(key, None)
    if phase == "hub-stage":
        from deploy_app_hub import sign_children
        data = {"releases": stage(hirsel, work, env, boot, sign_children)}
    elif phase == "stage":
        data = {"releases": stage(hirsel, work, env, boot)}
        data["addresses"] = {alias: {m: free_address() for m in ("api", "worker")} for alias in ("personal", "work")}
    else:
        data = json.loads((work / f"{phases[position - 1]}.done").read_text())
        if phase == "hub-recipe":
            from deploy_app_hub import host_manager
            host_manager(hirsel, work, env, data)
        elif phase == "hub-live":
            from deploy_app_hub import installed
            installed(hirsel, work, env, data)
        else:
            lifecycle(hirsel, work, env, data, phase)
    (work / f"{phase}.done").write_text(json.dumps(data))
    print("verified", phase, flush=True)


def stage(hirsel, work, env, boot, prepare=None):
    from deploy_app_registry import enroll
    with subprocess.Popen([boot.resolve()], stdout=subprocess.PIPE, text=True) as proc:
        try:
            info = json.loads(proc.stdout.readline())
            if prepare:
                return prepare(hirsel, work, env, info)
            name, pem = enroll(info, work)
            (work / "config").chmod(0o700)
            (work / "config/hirsel").chmod(0o700)
            env["SSL_CERT_FILE"] = info["ca"]
            releases = {v: stage_release(hirsel, work, env, name, pem, v) for v in (1, 2)}
        finally:
            if proc.poll() is None:
                assert subprocess.check_output(["ps", "-o", "comm=", "-p", str(proc.pid)]).strip() in (b"sh", b"dash", b"boot")
                proc.terminate()
            proc.wait(timeout=10)
    print("two signed releases staged, registry stopped", flush=True)
    pem.unlink()
    return {v: (recipes, packed) for v, (_, recipes, packed) in releases.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hirsel", type=Path)
    parser.add_argument("--phase", choices=PHASES + HUB_PHASES)
    parser.add_argument("--work", type=Path, help="new private directory for stage, then reuse it in phase order")
    parser.add_argument("--registry-boot", type=Path, help="disposable loopback registry for stage only")
    args = parser.parse_args()
    if bool(args.phase) != bool(args.work) or (args.phase in ("stage", "hub-stage")) != bool(args.registry_boot):
        parser.error("use --work with --phase and provide --registry-boot only for stage or hub-stage")
    if args.phase:
        check_lifecycle(args.hirsel.resolve(), args.work.resolve(), args.registry_boot, args.phase)
        return
    with tempfile.TemporaryDirectory() as work:
        check_permissions(args.hirsel.resolve(), Path(work), None)
        check_counter_permissions(args.hirsel.resolve(), Path(work), None)
        check_publication(args.hirsel.resolve(), Path(work), None)
        from deploy_app_hub import check_inbox
        check_inbox(args.hirsel.resolve(), Path(work), None)


if __name__ == "__main__":
    main()
