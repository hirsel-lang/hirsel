import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import time

from scratch_xdg import scratch_xdg


def listening(operator):
    with socket.socket(socket.AF_UNIX) as peer:
        try:
            peer.connect(str(operator))
            return True
        except OSError:
            return False


RECORD_DIGEST = slice(64, 96)
RECORD_MODE = 144
RECORD_LEN = RECORD_MODE + 1


def release_artifact(state, digest):
    state = Path(state)
    image = state / "objects/images" / digest
    if image.is_file():
        return image
    target = bytes.fromhex(digest)
    assemblies = state / "objects/assemblies"
    if assemblies.is_dir():
        for entry in sorted(assemblies.iterdir()):
            if entry.name.startswith(".tmp") or not entry.is_file():
                continue
            raw = entry.read_bytes()
            if len(raw) == RECORD_LEN and raw[RECORD_DIGEST] == target and raw[RECORD_MODE] == 2:
                module = state / "objects/modules" / entry.name
                if module.is_file():
                    return module
    return image


def pin_host(state, path):
    with socket.socket(socket.AF_UNIX) as peer:
        peer.connect(str(state / "operator.sock"))
        peer.sendall(struct.pack("<II", 4, 10))
        with peer.makefile("rb") as reply:
            if struct.unpack("<I", reply.read(4))[0] != 20:
                raise ValueError("invalid host identification")
            tag, hi, lo = struct.unpack("<IQQ", reply.read(20))
            if tag != 9:
                raise ValueError("expected catalog identity")
    authority = f"{hi:016x}{lo:016x}"
    path.write_text(json.dumps({"active": "job", "entries": {"job": {
        "kind": "local", "state": str(state), "authority": authority,
    }}}) + "\n")
    os.chmod(path, 0o600)
    return authority


def group_dir(state, name):
    leaf = "".join(chr(b) if chr(b) in "abcdefghijklmnopqrstuvwxyz0123456789-_" else f"={b:02x}"
                   for b in name.encode())
    return Path(state) / "groups" / leaf


def deploy_fixture(directory, name, address, recording=False, front=None, tenant=None):
    """Declare the fixture's release and select host bindings needed for its observations.
    The group's Store is its group directory, `group_dir(state, name)`, and a recorded
    group's tapes are its `recordings/<ID hex>.tape`."""
    directory = Path(directory)
    directory.mkdir(exist_ok=True, parents=True)
    package = (
        f'pkg_v1.Package(name: {json.dumps("local/" + name)}, version: "1.0.0", min_hirsel: "0.4.4", '
        'charge: ChargeV1, sources: [], dependencies: [], program: Some(Program()))\n'
    )
    bindings = ["--set", "deploy.trusted=true", "--set", f"deploy.listen={address}"]
    if tenant:
        bindings.extend(["--set", f"deploy.tenant={tenant}"])
    if not recording and not front:
        (directory / "hirsel.hdata").write_text(package)
        return [str(directory), *bindings]

    member_dir = directory / name
    member_dir.mkdir(exist_ok=True)
    member_package = (
        f'pkg_v1.Package(name: {json.dumps("local/" + name)}, version: "1.0.0", min_hirsel: "0.6.0", '
        'charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program()))\n'
    )
    (member_dir / "hirsel.hdata").write_text(member_package)
    (member_dir / "main.hirsel").write_text("pub fn main() {}\n")
    (directory / "hirsel.hdata").write_text(f'pkg_v1.Workspace(members: [{json.dumps(name)}])\n')
    setup = [f'    let root = app.place({json.dumps(name)}, {json.dumps(name)})']
    decls = ['        app.host(root),']
    if recording:
        decls.append('        app.retention(root, 2592000u64),')
    if front:
        decls.append(f'        {front},')
    (directory / "app.hirsel").write_text(
        'pub fn compose() -> app.App {\n'
        + '\n'.join(setup)
        + f'\n\n    app.new({json.dumps(name)}, [\n'
        + '\n'.join(decls)
        + '\n    ])\n}\n'
    )
    return [str(directory), *bindings]


def submit_fixture(command, *, run=subprocess.run, placed=True, exit=0, single_root=False, **kwargs):
    context = command[command.index("--context") + 1]
    pin = Path(context)
    kwargs.setdefault("env", dict(os.environ, **scratch_xdg(pin.parent / "operator-cache", pin.parent / "operator-state")))
    result = run(command, capture_output=True, text=True, **kwargs)
    output = json.loads(result.stdout)
    if single_root:
        assert result.returncode == 75 and output["outcome"]["kind"] == "DeploymentSaved", output
        revision = output["result"]["revision"]
        root, = output["result"]["roots"]
        assert root["outcome"]["kind"] == "AwaitDecision", root
        result = run([command[0], "op", "get", root["operation"], "--context", context, "--wait", "--json"],
                     capture_output=True, text=True, **kwargs)
        output = json.loads(result.stdout)
        assert output["operation"]["id"] == root["operation"] and output["result"] == root["result"], output
    seen = set()
    while result.returncode == 75 and output["outcome"]["kind"] == "AwaitDecision":
        plan = output["result"]
        facts = plan["facts"]
        stage = facts["stage"]
        if stage in seen or stage not in ("creation", "admission"):
            raise AssertionError(f"unexpected hold: {plan}")
        if stage == "admission" and (facts["root"] != command[command.index("--recipe") + 1]
                                     or facts["approvals"] is not None):
            raise AssertionError(f"unexpected genesis admission: {plan}")
        seen.add(stage)
        doc = f'host_v1.Decision(plan_digest: "{plan["plan_digest"]}", verdict: Approve, entries: [])'
        operation = output["operation"]["id"]
        wait = ["--wait"] if placed or stage != "admission" else []
        result = run([command[0], "op", "decide", operation, "--context", context, "--decision", "-",
                      "--json", *wait], input=doc, capture_output=True, text=True, **kwargs)
        output = json.loads(result.stdout)
        if not wait and not result.returncode:
            deadline = time.monotonic() + 600
            while output["outcome"].get("effect") != "awaiting_store":
                if (output["outcome"]["kind"] not in ("Accepted", "Observed")
                        or output["result"].get("phase") in ("failed", "installed")):
                    raise AssertionError(f"admission did not await its Store: {output}")
                if time.monotonic() > deadline:
                    raise AssertionError(f"admission still not awaiting its Store: {output}")
                time.sleep(.05)
                result = run([command[0], "op", "get", operation, "--context", context, "--json"],
                             capture_output=True, text=True, **kwargs)
                output = json.loads(result.stdout)
    if result.returncode != exit:
        raise AssertionError(f"operator returned {result.returncode}: {output}\n{result.stderr}")
    if single_root:
        assert output["result"]["phase"] == "installed", output
        return revision
    return output


def check_deploy_plans(command):
    pin = Path(command[command.index("--context") + 1])
    check_app_plan(command[0], pin, command[command.index("--recipe") + 1],
                     command[command.index("--code-store") + 1], pin.parent)
    state = pin.parent / "operator-state"
    env = dict(os.environ, **scratch_xdg(pin.parent / "operator-cache", state))
    def call(args, code, **kwargs):
        result = subprocess.run(args, env=env, capture_output=True, text=True, **kwargs)
        assert result.returncode == code, (result.stdout, result.stderr)
        return json.loads(result.stdout), result.stderr
    plan, log = call([*command, "--plan"], 0)
    assert plan["contract"] == "plan" and plan["outcome"]["effect"] == "none", plan
    operation = plan["operation"]["id"]
    assert operation in log and plan["result"]["facts"]["stage"] == "creation"
    receipt = state / "hirsel/operations" / (operation.replace("/", "-") + ".json")
    assert json.loads(receipt.read_text())["intent_digest"] == plan["result"]["intent_digest"]
    args = [command[0], "op", "get", operation, "--context", str(pin), "--json"]
    held, _ = call([*args, "--wait"], 75)
    assert held["outcome"]["kind"] == "AwaitDecision", held
    decide = [command[0], "op", "decide", operation, "--context", str(pin), "--json"]
    required, _ = call(decide, 75, start_new_session=True)
    assert required["error"]["code"] == "decision_input_required" and required["outcome"]["effect"] == "none"
    doc = f'host_v1.Decision(plan_digest: "{plan["result"]["plan_digest"]}", verdict: Refuse, entries: [])'
    refused, _ = call([*decide, "--decision", "-", "--wait"], 1, input=doc)
    assert refused["result"]["phase"] == "failed", refused
    observed, _ = call(args, 0)
    assert observed["result"]["phase"] == "failed", observed


def render_app_plan():
    """Render the two-root `control` + `media` App composition for `check_app_plan`."""
    return (
        'pub fn compose() -> app.App {\n'
        '    let control = app.place("control", "control")\n'
        '    let media = app.place("media", "media")\n'
        '    let media_http = http.site("media.example.org", media)\n'
        '    let media_turn = turn.site("turn.example.org", media, 14400u64)\n'
        '\n'
        '    app.new("control", [\n'
        '        app.host(control),\n'
        '        app.host(media),\n'
        '        http.publish(media_http),\n'
        '        turn.publish(media_turn),\n'
        '        app.readiness(control, media, app.Healthy),\n'
        '    ])\n'
        '}\n'
    )


def check_app_plan(compiler, pin, recipe, code_store, work):
    app_dir = work / "app"
    app_dir.mkdir()
    (app_dir / "hirsel.hdata").write_text('pkg_v1.Workspace(members: ["control", "media"])\n')
    (app_dir / "app.hirsel").write_text(render_app_plan())
    for name in ("control", "media"):
        member_dir = app_dir / name
        member_dir.mkdir()
        (member_dir / "hirsel.hdata").write_text(
            f'pkg_v1.Package(name: "local/{name}", version: "1.0.0", min_hirsel: "0.6.0", '
            'charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], program: Some(Program()))\n'
        )
        (member_dir / "main.hirsel").write_text("pub fn main() {}\n")
    env = dict(os.environ, **scratch_xdg(work / "operator-cache", work / "operator-state"))
    command = [
        compiler, "deploy", str(app_dir),
        "--recipe", f"control={recipe}", "--recipe", f"media={recipe}",
        "--context", str(pin), "--code-store", str(code_store),
        "--set", "deploy.trusted=true", "--request-id", "ca" * 16, "--json", "--plan",
    ]
    def plan():
        response = subprocess.run(command, env=env, capture_output=True, text=True)
        assert response.returncode == 0, (response.stdout, response.stderr)
        output = json.loads(response.stdout)
        assert output["outcome"]["kind"] == "DeploymentSaved", output
        return output["result"]
    first = plan()
    assert plan() == first, "repeating a saved deployment revision changed the plan"
    roots = {row["group"]: row for row in first["roots"]}
    assert roots["control"]["blocked"] == ["media"], roots
    observed = roots["media"]["result"]
    assert roots["media"]["outcome"]["kind"] == "Planned" and observed["facts"]["stage"] == "creation", roots
    assert observed["subject"]["name"] == "media" and observed["desired_digest"] == first["desired_digest"]
    assert observed["create"]["fronts"] == [
        {"names": [{"name": "media.example.org", "challenge": "tls-alpn-01"}], "forward": "http"},
        {"names": [{"name": "turn.example.org", "challenge": "tls-alpn-01"}], "forward": "turn"},
    ], observed
    assert roots["control"]["operation"] != roots["media"]["operation"]
    doc = f'host_v1.Decision(plan_digest: "{observed["plan_digest"]}", verdict: Refuse, entries: [])'
    result = subprocess.run([compiler, "op", "decide", roots["media"]["operation"], "--context", str(pin),
                             "--decision", "-", "--wait", "--json"], env=env, input=doc, capture_output=True, text=True)
    assert result.returncode == 1 and json.loads(result.stdout)["result"]["phase"] == "failed", result
