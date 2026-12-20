"""Private native catalog launch law. Supply a diagnostic CLI, runtime and matching libraries."""

from pathlib import Path
import os
import select
import shutil
import socket
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
PORT = 18443
sys.path.insert(0, str(ROOT / "tools"))
from loopback_peer import accept_from


def fixture(work, port):
    package = work / "entry"
    package.mkdir()
    (work / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["entry", "net_client"])\n')
    shutil.copytree(ROOT / "core/net_client", work / "net_client", ignore=shutil.ignore_patterns("hirsel.lock"))
    rows = []

    def unit(path, module):
        shutil.copyfile(path, package / path.name)
        rows.append(f'("{path.name}", "{module}")')

    cli = ROOT / "compiler/hirsel-cli-args"
    for stem in ("types", "commands", "flags", "tool_flags", "operate_commands", "profile_commands"):
        unit(cli / f"{stem}.hirsel", "table")
    unit(cli / "parse.hirsel", "parse")
    unit(ROOT / "compiler/hirsel-guest-eval/place_url.hirsel", "place_url")
    for stem in ("cli_place_catalog", "cli_place_catalog_laws"):
        unit(ROOT / f"tools/self-hosting/{stem}.hirsel", "main")
    (package / "port.hirsel").write_text(f"const PORT: u16 = {port}\n")
    rows.append('("port.hirsel", "main")')
    (package / "hirsel.hcfg").write_text(f"""pkg_v1.Package(
    name: "local/place_catalog", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(rows)}],
    dependencies: [
        ("client", Path(package: "hirsel.ai/network_client", major: 1, path: "../net_client",
                        authority: [Dir, Clock, Net, Random, Tasks, Secret])),
        ("std", Toolchain(package: "std", major: 1, authority: [])),
    ],
    program: Some(Program(module: Some("main"), grants: Some([
        Net(Connect(cidr: "127.0.0.1/32", first_port: {port}, last_port: {port})),
        Clock, Random, Tasks, Env(["PLACE_TEST"]), Stdout,
    ]))),
    build: Some(Build(root_limit: Some(134217728))),
)
""")
    return package


def build(work, port, compiler, runtime, libraries):
    package = fixture(work, port)
    binary = work / "hirsel"
    cmd = [compiler, "build", package, "--libraries", libraries, "--source-core", "--source-std",
           "--backend", "direct", "-o", binary]
    env = dict(os.environ, HIRSEL_HOME=str(work / "home"))
    missing = subprocess.run(cmd, env=env, capture_output=True)
    assert missing.returncode == 2 and not binary.exists() and not missing.stdout, missing
    diagnostic = missing.stderr.removeprefix(b"hirsel: created hirsel.lock\n")
    assert diagnostic.startswith(b"hirsel: no core runtime archive for x86_64-unknown-linux-gnu."), diagnostic
    subprocess.run([*cmd, "--runtime", runtime], env=env, check=True)
    return binary


def quiet(listener):
    assert not select.select([listener], [], [], 0)[0], "unexpected connection"


def exercise(binary, listener):
    url = f"ws://127.0.0.1:{listener.getsockname()[1]}/place/?tenant=test"
    for command, options in (("call", ["--list"]), ("mcp", ["--credential-env", "PLACE_TEST"])):
        argv = [binary, command, "--url", url, *options]
        env = {"PLACE_TEST": "c0ffee"} if command == "mcp" else {}
        for wrong in (url + "2", url.replace("/place/", "/other/"), url.replace("ws:", "wss:")):
            denied = subprocess.run([*argv[:3], wrong, *options], env=env, capture_output=True)
            assert (denied.returncode, denied.stdout, denied.stderr) == (2, b"", b""), denied
            quiet(listener)
        if command == "mcp":
            missing = subprocess.run(argv, env={}, capture_output=True)
            assert (missing.returncode, missing.stdout, missing.stderr) == (2, b"", b""), missing
            quiet(listener)
        for status in (200, 302):
            with subprocess.Popen(argv, env=env, stdin=subprocess.DEVNULL,
                                  stdout=subprocess.PIPE, stderr=subprocess.PIPE) as child:
                with accept_from(listener, child.pid) as peer:
                    peer.settimeout(10)
                    request = bytearray()
                    while not request.endswith(b"\r\n\r\n"):
                        data = peer.recv(4096)
                        assert data and len(request) + len(data) <= 8192
                        request.extend(data)
                    assert request.startswith(b"GET /place/manifest.json HTTP/1.1\r\n"), request
                    assert b"authorization:" not in request.lower() and b"c0ffee" not in request.lower()
                    body = os.urandom(32)
                    head = b"200 OK" if status == 200 else b"302 Found\r\nLocation: /other"
                    peer.sendall(b"HTTP/1.1 " + head + b"\r\nContent-Length: 32\r\nConnection: close\r\n\r\n" + body)
                out, err = child.communicate()
                expected = (0, body, b"") if status == 200 else (3, b"", b"")
                assert (child.returncode, out, err) == expected, (command, child.returncode, out, err)
            quiet(listener)
        print(f"{command} reached the native catalog once per request and refused redirect and wrong authority")


def loopback():
    with socket.socket() as listener:
        listener.bind(("127.0.0.1", PORT))
        listener.listen()
        listener.settimeout(10)
        exercise("/hirsel", listener)


if __name__ == "__main__":
    if sys.argv[1:] == ["--loopback"]:
        loopback()
    else:
        with tempfile.TemporaryDirectory() as tmp:
            image = build(Path(tmp), PORT, *(Path(arg).resolve(strict=True) for arg in sys.argv[1:]))
            command = ["bwrap", "--unshare-net", "--die-with-parent", "--clearenv", "--proc", "/proc",
                       "--dev", "/dev", "--tmpfs", "/tmp", "--chdir", "/tmp",
                       "--ro-bind", image, "/hirsel", "--ro-bind", __file__, "/tools/tests/place_catalog.py",
                       "--ro-bind", ROOT / "tools/loopback_peer.py", "/tools/loopback_peer.py"]
            for path in ("/usr", "/lib", "/lib64", "/etc/ld.so.cache"):
                if Path(path).exists():
                    command.extend(["--ro-bind", path, path])
            subprocess.run([*command, "--", "/usr/bin/python3", "-B", "/tools/tests/place_catalog.py",
                            "--loopback"], check=True)
