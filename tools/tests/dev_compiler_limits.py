"""Compare one Compiler Place as a direct member and a pinned Process across dev restarts."""

import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

from dev_pinned import child, ensure, member, native, probe


def setup(prefix, work):
    root = work / "workspace"
    root.mkdir()
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["hub", "checks"])\n')
    member(root, "checks", [("service", "Compiler")], ", Compiler", r'''
    let caps = result.unwrap(compiler.limits(app.service))
    let body = "\(caps.cpu_seconds) \(caps.wall_ms) \(caps.memory_bytes)"''')
    member(root, "hub", [("checks", "places.Places")], probe=ensure("app.checks", 'b"item"'))
    (root / "direct.hirsel").write_text('''pub fn compose() -> app.App {
    let checks = app.place("checks", "checks")
    app.new("direct", [app.host(checks), app.limits(checks, 536870912u64)])
}
''')
    (root / "app.hirsel").write_text('''pub fn compose() -> app.App {
    let hub = app.place("hub", "hub")
    let checks = app.template("checks", "checks")
    app.new("pinned", [
        app.host(hub),
        app.limits(hub, 536870912u64),
        app.class(hub, "checks", app.pinned(checks), app.ClassPolicy(
            children: 1u64, memory: 268435456u64, retire: app.Keep, room: app.Process,
            fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None,
        )),
    ])
}
''')
    subprocess.run([prefix / "hirsel", "lock", "."], cwd=root, check=True)
    recipe = subprocess.check_output(
        [prefix / "hirsel", "build", "checks", "--emit", "recipe", "--backend", "direct",
         "--code-store", "code"], cwd=root, text=True,
    ).strip()
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        (work / "inputs.json").write_text(json.dumps([recipe, sock.getsockname()[1]]))


def exercise(prefix, work, phase):
    hirsel = prefix / "hirsel"
    root = work / "workspace"
    recipe, port = json.loads((work / "inputs.json").read_text())
    direct = phase.startswith("direct")
    restart = phase.endswith("restart")
    command = [hirsel, "dev", "direct.hirsel" if direct else "app.hirsel",
               "--backend", "direct", "--json", "--no-reload", "--port", str(port)]
    platform = prefix / "libexec/hirsel/platform_main"
    if platform.is_file():
        command.extend(["--platform-host", platform])
    if restart:
        settings = root / "dev.hcfg"
        settings.write_text("""host_v1.DevSession(host: DevHost(registry: Some(DevRegistry(
            check: Some(DevCheck(cpu_seconds: Some(2), wall_ms: Some(3), memory_bytes: Some(335544320)))
        ))))""")
        command.extend(["--settings", settings.name])
        expected = "2 3 335544320"
    else:
        command.extend(["--set", "host.registry.check.cpu_seconds=1",
                        "--set", "host.registry.check.wall_ms=1",
                        "--set", "host.registry.check.memory_bytes=268435456"])
        expected = "1 1 268435456"
    if phase == "direct-refusals":
        for override in ("--hirsel-compiler-set=host.registry.check.wall_ms=60000",
                         "--hirsel-compiler-settings=/tmp/other"):
            refused = subprocess.run([*command, "--", override], cwd=root, text=True,
                                     stdin=subprocess.DEVNULL, capture_output=True)
            assert refused.returncode and "Compiler grant settings must come from operator" in (
                refused.stdout + refused.stderr), refused
            assert '"state":"Serving"' not in refused.stdout
        print("compiler setting and file overrides refused", flush=True)
        return
    if not direct:
        command.extend(["--recipe", "checks=" + recipe, "--code-store", "code"])
        if phase == "review":
            review = subprocess.run(command, cwd=root, text=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
            row = json.loads(review.stdout.splitlines()[0])["payload"]
            assert review.returncode and row["event"] == "class-approval" and recipe in str(row["lines"]), row
            (work / "digest").write_text(row["digest"])
            print(row["lines"], flush=True)
            return
        if phase == "prepare":
            subprocess.run([*command, "--approve-classes", (work / "digest").read_text(),
                            "--prepare-class", "hub/checks"], cwd=root, check=True)
            return
        if phase == "prepare-hub":
            subprocess.run([*command, "--prepare"], cwd=root, check=True, stdin=subprocess.DEVNULL)
            return
    with subprocess.Popen(command, cwd=root, text=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as dev:
        try:
            for line in dev.stdout:
                print(line, end="", flush=True)
                row = json.loads(line)["payload"]
                assert not row.get("error") and not row.get("cause") and row.get("state") != "Failed", row
                if row.get("state") == "Serving":
                    assert row["listen"] == f"127.0.0.1:{port}"
                    break
            else:
                raise AssertionError(dev.wait())
            if direct:
                assert probe(port) == expected
            else:
                reach = probe(port)
                saved = work / "reach"
                if restart:
                    assert reach == saved.read_text()
                else:
                    saved.write_text(reach)
                assert child(reach) == expected
                native(reach, 1, 2 if restart else 1)
        finally:
            if dev.poll() is None:
                subprocess.run([hirsel, "dev", "stop", "checks" if direct else "hub"], check=True, cwd=root)
                dev.communicate()


if __name__ == "__main__":
    prefix = Path(sys.argv[1]).resolve()
    phases = ("direct-refusals", "review", "prepare", "prepare-hub",
              "launch", "restart", "direct", "direct-restart")
    if len(sys.argv) == 4:
        work = Path(sys.argv[2]).resolve()
        phase = sys.argv[3]
        if phase == "setup":
            setup(prefix, work)
        else:
            assert phase in phases
            exercise(prefix, work, phase)
    else:
        with tempfile.TemporaryDirectory() as directory:
            setup(prefix, Path(directory))
            for phase in phases:
                exercise(prefix, Path(directory), phase)
