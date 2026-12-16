"""Run with a complete native toolchain prefix, including code_publish and local_bucket."""

import http.client
import json
from pathlib import Path
import re
import shutil
from string import Template
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit


FIXTURES = Path(__file__).resolve().parent / "fixtures"
SOURCE = FIXTURES / "dev-pinned"
PINS = ("manager", "pieces", "checks")


def ensure(handle, key):
    return f'''    let reach = match result.unwrap(places.ensure({handle}, {key}, b"")) {{
        Created(take r) => take r,
        Exists(take r) => take r,
    }}
    let body = string.from(reach.base)'''


def stage(root, hirsel):
    root.mkdir()
    shutil.copyfile(SOURCE / "app.hirsel", root / "app.hirsel")
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["hub", "manager", "pieces", "checks"])\n')
    manifest = (FIXTURES / "deploy-golden-path/sidecar/hirsel.hcfg").read_text()
    place = Template((SOURCE / "place.hirsel.in").read_text())

    def member(name, slots=(), extra="", probe=None):
        directory = root / name
        directory.mkdir()
        grants = 'Dir("."), Clock, Random, Tasks, Stderr' + extra
        spec = manifest.replace("golden_sidecar", name).replace(
            "    build:", f"    program: Some(Program(grants: Some([{grants}]))),\n    build:"
        )
        # Each dedicated Place opens its own Store and native HTTP service.
        spec = spec.replace("root_limit: Some(134217728)", "root_limit: Some(268435456)")
        if probe is None:
            spec = spec.replace('sources: [("main.hirsel", "main")]', 'sources: []')
        (directory / "hirsel.hcfg").write_text(spec)
        if probe is not None:
            params = "".join(f"    {key}: {kind},\n" for key, kind in slots)
            source = place.substitute(
                fields=params or "    ok: bool,\n",
                params=params,
                copy=", ".join(f"{key}: s.{key}" for key, _ in slots) or "ok: s.ok",
                seed=", ".join(key for key, _ in slots) or "ok: true",
                probe=probe,
                # The Hub's publish request includes a native build.
                handler_ms=300000 if name == "hub" else 10000,
            )
            (directory / "main.hirsel").write_text(source)

    member("pieces", probe='    let body = string.from("piece")')
    member("checks", [("service", "Compiler")], ", Compiler",
           '    let _ = result.unwrap(compiler.limits(app.service))\n    let body = string.from("compiler")')
    member("manager", [("parts", "places.Places")], ', Places(parameter: "parts", class: "pieces")',
           r'''    let mut key = option.unwrap(places.delegated_prefix(app.parts))
    list.append(mut key, b"\x04part")
''' + ensure("app.parts", "key"))
    # Publish a standalone workspace. The ceiling must approve the external
    # packages pinned by its installed Runner and Store.
    published = root.parent / "published"
    shutil.copytree(root / "pieces", published)
    subprocess.run([hirsel, "lock", published], check=True, cwd=published)
    pins = re.findall(
        r'\("([^"]+)@(\d+)", LockRow\(\s+kind: Published\(\s+version: "[^"]+",\s+root: "(sha256:[0-9a-f]{64})",',
        (published / "hirsel.lock").read_text(),
    )
    approvals = "".join(
        f'("approved_{i}", Published(package: "{name}", major: {major}, root: "{pin}", locator: Store, authority: [])),'
        for i, (name, major, pin) in enumerate(pins)
    )
    member("open")
    ceiling = root / "open/hirsel.hcfg"
    ceiling.write_text(ceiling.read_text().replace("dependencies: [", "dependencies: [" + approvals))
    files = ", ".join(
        f'places.TreeFile(path: "{name}", content: b{json.dumps((published / name).read_text())})'
        for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel")
    )
    member("hub", [(name, "places.Places") for name in (*PINS, "open")], probe='''    let class = match std.http.field(req, b"x-class") {
        Some(v) if v == b"checks" => app.checks,
        Some(v) if v == b"open" => {
            let tree = places.Tree(package: ".", grants: [], files: [''' + files + '''], assets: None)
            let publication = match places.publish(app.open, tree) {
                Ok(take value) => take value,
                Error(Invalid(why)) => {
                    return Ok(Reply(std.http.response(500u16, clone(string.as_bytes(why)), false)?))
                },
                Error(Uncompiled(why)) => {
                    return Ok(Reply(std.http.response(500u16, clone(string.as_bytes(why)), false)?))
                },
                Error(Denied(why)) => {
                    return Ok(Reply(std.http.response(500u16, clone(string.as_bytes(why)), false)?))
                },
                Error(_) => return Ok(Reply(std.http.response(500u16, b"publication failed", false)?)),
            }
            places.on(app.open, publication.template)
        },
        _ => app.manager,
    }
''' + ensure("class", 'b"item"'))


def probe(port, host="127.0.0.1", kind=""):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=300 if kind == "open" else 60)
    try:
        connection.request("GET", "/probe", headers={"Host": f"{host}:{port}", "x-class": kind, "Connection": "close"})
        reply = connection.getresponse()
        body = reply.read().decode()
        assert reply.status == 200, (host, kind, reply.status, body)
        return body
    finally:
        connection.close()


def child(base):
    # Reach carries the bound listener's port. The Hub's public dev proxy
    # has a separate listener.
    address = urlsplit(base)
    assert address.scheme == "http" and address.path == "/hirsel" and address.port, base
    assert re.fullmatch(r"c[a-z2-7]{40}\.localhost", address.hostname or ""), base
    return probe(address.port, address.hostname)


def exercise(prefix, work):
    hirsel = prefix / "hirsel"
    root, store = work / "workspace", work / "code"
    stage(root, hirsel)
    roots = {
        key: subprocess.check_output(
            [hirsel, "build", key, "--emit", "recipe", "--backend", "cranelift", "--code-store", store],
            cwd=root, text=True,
        ).strip()
        for key in PINS
    }
    command = [hirsel, "dev", "app.hirsel", "--json", "--backend", "cranelift", "--no-reload", "--code-store", store,
               "--set", "host.places.image_bytes=536870912", "--set", "host.places.publish.memory_bytes=2147483648"]
    platform = prefix / "libexec/hirsel/platform_main"
    if platform.is_file():
        command.extend(["--platform-host", platform])

    def bindings(**overrides):
        return [word for key, value in (roots | overrides).items() for word in ("--recipe", f"{key}={value}")]

    def refusal(message, *args):
        p = subprocess.run([*command, *args], cwd=root, text=True, stdin=subprocess.DEVNULL, capture_output=True)
        assert p.returncode and message in p.stdout, (p.returncode, p.stdout, p.stderr)
        rows = [json.loads(line)["payload"] for line in p.stdout.splitlines()]
        assert not any(row.get("state") == "Serving" for row in rows)
        return rows[0]

    refusal("does not support --record", *bindings(), "--record")
    refusal("missing attested recipe")
    refusal("recipe " + "0" * 64, *bindings(manager="0" * 64))
    refusal("recipe does not serve Place package", *bindings(manager=roots["pieces"]))
    review = refusal("APP-APPROVAL", *bindings())
    assert review["event"] == "class-approval" and len(review["pending"]) == 4, review
    assert all(value in str(review["lines"]) for value in roots.values()), review
    assert "Places:parts=pieces" in str(review["lines"]), review
    manifest = root / "manager/hirsel.hcfg"
    original = manifest.read_text()
    manifest.write_text(original.replace('class: "pieces"', 'class: "checks"'))
    refusal("names another review", *bindings(), "--approve-classes", review["digest"])
    manifest.write_text(original)

    # A store entry under the approved name still has to hash to that name.
    altered = work / "altered/recipes"
    altered.mkdir(parents=True)
    for name, digest in roots.items():
        source = roots["pieces"] if name == "manager" else digest
        shutil.copyfile(store / "recipes" / source, altered / digest)
    command[command.index(store)] = altered.parent
    refusal(f"Hash({roots['manager']})", *bindings(), "--approve-classes", review["digest"])
    command[command.index(altered.parent)] = store

    # A new approval cannot add a missing binding or conceal excess authority.
    service = root / "checks/hirsel.hcfg"
    spec = service.read_text()
    for grants, expected in (
        ("Stderr, Stdin, Compiler", "missing grant: Stdin"),
        ("Stderr", "unapproved grant: Compiler"),
    ):
        service.write_text(spec.replace("Stderr, Compiler", grants))
        changed = refusal("APP-APPROVAL", *bindings())
        assert changed["digest"] != review["digest"]
        with subprocess.Popen([*command, *bindings(), "--approve-classes", changed["digest"]],
                              cwd=root, text=True, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as dev:
            try:
                refused = False
                for line in dev.stdout:
                    print(line, end="", flush=True)
                    refused |= f"Places `checks`: {expected}" in line
                    if line.startswith("{"):
                        row = json.loads(line)["payload"]
                        assert row.get("state") != "Serving" and row.get("phase") != "started", row
                        if row.get("state") == "Failed":
                            assert refused, row
                            break
                else:
                    raise AssertionError(dev.wait())
            finally:
                if dev.poll() is None:
                    subprocess.run([hirsel, "dev", "stop", root / "hub"], check=True, cwd=root)
                    dev.communicate()
                service.write_text(spec)

    with subprocess.Popen([*command, *bindings(), "--approve-classes", review["digest"]],
                          cwd=root, text=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as dev:
        try:
            for line in dev.stdout:
                print(line, end="", flush=True)
                row = json.loads(line)["payload"]
                assert not row.get("error") and not row.get("cause"), row
                if row.get("state") == "Serving":
                    ip, number = row["listen"].split(":")
                    assert ip == "127.0.0.1"
                    port = int(number)
                    break
            else:
                raise AssertionError(dev.wait())
            manager = probe(port, kind="manager")
            piece = child(manager)
            assert child(piece) == "piece"
            checks = probe(port, kind="checks")
            assert child(checks) == "compiler"
            published = probe(port, kind="open")
            assert child(published) == "piece"
            assert len({manager, piece, checks, published}) == 4
        finally:
            if dev.poll() is None:
                subprocess.run([hirsel, "dev", "stop", root / "hub"], check=True, cwd=root)
                dev.communicate()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        exercise(Path(sys.argv[1]).resolve(), Path(directory))
