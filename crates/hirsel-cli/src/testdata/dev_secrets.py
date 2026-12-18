from contextlib import contextmanager
import hmac
from http.client import HTTPConnection
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


def exercise(cli, host, root):
    env = dict(os.environ, XDG_CONFIG_HOME=str(root / "config"), XDG_RUNTIME_DIR=str(root / "run"))
    (root / "run").mkdir(mode=0o700)
    first, second = os.urandom(32), os.urandom(32)

    def invoke(*args, data=b"", code=0, refusal=None):
        p = subprocess.run([cli, *args], input=data, capture_output=True, env=env, cwd=root)
        for value in (first, second):
            assert all(value not in output for output in (p.stdout, p.stderr))
        assert p.returncode == code, (args, p.returncode, p.stdout, p.stderr)
        if refusal:
            assert refusal in p.stderr.decode(), (args, p.stderr)
        return p.stdout

    @contextmanager
    def serving(target):
        # Started from `root`, whose decoy `web` the Place's relative grant must not reach.
        command = [cli, "dev", target, "--platform-host", host, "--backend", "cranelift",
                   "--no-reload", "--json"]
        with subprocess.Popen(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                              stdout=subprocess.PIPE, text=True) as dev:
            try:
                for line in dev.stdout:
                    event = json.loads(line)["payload"]
                    assert not event.get("error") and not event.get("cause"), event
                    if event.get("state") == "Serving":
                        break
                else:
                    raise AssertionError(dev.wait())
                yield event["listen"]
            finally:
                if dev.poll() is None:
                    dev.terminate()
                dev.communicate()
        assert dev.returncode == 0

    def fetch(listen, path):
        connection = HTTPConnection(listen, timeout=10)
        try:
            connection.request("GET", path)
            response = connection.getresponse()
            return response.status, response.read()
        finally:
            connection.close()

    def serves_package_web(listen, package):
        # `ReadOnlyDir("web")` names the package's own `web`, not the caller's directory.
        assert fetch(listen, "/") == (200, (package / "web/dist/index.html").read_bytes())
        for path in ("/leak.txt", "/hirsel.hcfg"):
            assert fetch(listen, path)[0] == 404, path
        for path in ("/../hirsel.hcfg", "/%2e%2e/hirsel.hcfg"):
            status, body = fetch(listen, path)
            assert status in (400, 404) and DECOY not in body, (path, status, body)

    DECOY = b"ambient working directory"
    (root / "web/dist").mkdir(parents=True)
    for name in ("web/dist/index.html", "web/dist/leak.txt", "web/dist/hirsel.hcfg"):
        (root / name).write_bytes(DECOY)

    invoke("new", "app", "--place")
    app = root / "app"
    stock = root / "stock"
    shutil.copytree(app, stock)
    invoke("lock", "stock")
    with serving("stock") as listen:
        serves_package_web(listen, stock)
    manifest = app / "hirsel.hcfg"
    assert manifest.read_text().count('ReadOnlyDir("web")') == 1
    manifest.write_text(manifest.read_text().replace(
        "grants: Some([", 'grants: Some([Secret(parameter: "proof", source: Sealed("probe"), policy: "mac"),', 1))
    main = app / "main.hirsel"
    source = re.sub(r"(fn (?:main|serve)\()", r"\1proof: Secret[Bytes],", main.read_text())
    assert source.count("proof: Secret[Bytes]") == 2 and source.count("runner.serve_main(") == 1
    tag = "".join(f"\\x{byte:02x}" for byte in hmac.digest(second, b"boot", "sha256"))
    main.write_text(source.replace("runner.serve_main(", f'''
    if !result.unwrap(secret.verify_hmac_sha256(proof, b"boot", b"{tag}")) {{
        return Error(Exit(status: 1u8))
    }}
    runner.serve_main(''', 1))
    invoke("lock", "app")
    (root / "alias").symlink_to(app)
    composition = app / "app.hirsel"
    other = app / "other.hirsel"
    other.write_text(re.sub(r'app.new\(\s*"app"', 'app.new("other"', composition.read_text()))
    shutil.copytree(app, root / "copy")
    recovery = invoke("secret", "recovery-public", data=os.urandom(32)).decode().strip()
    init = ("init", "--recovery-recipient", recovery)
    verbs = [("set", "probe"), ("status",), ("rotate", "probe")]

    def refuse(*args, why):
        invoke("secret", *args, data=first, code=2, refusal=why)

    for verb in ("init", "status", "set", "rotate"):
        schema = json.loads(invoke("secret", verb, "--help", "--json"))["result"]
        assert ["--app", "--state", "--context"] in schema["result"]["mutually_exclusive"]
        assert schema["result"]["--app"]["creates"] == (verb == "init")
    for args in verbs:
        refuse(*args, "--app", "app", why="No such file")
    for option in ("--state", "--context"):
        refuse(*init, "--app", "app", option, "elsewhere", why="choose --app")
    refuse(*init, "--app", manifest, why="--app requires")
    assert not (app / ".hirsel-dev").exists() and not (root / "elsewhere").exists()

    invoke("secret", *init, "--app", "alias")
    home, = (app / ".hirsel-dev/apps").iterdir()
    catalog = home / "catalog"
    identity = catalog.stat()
    assert not (home / "members").exists()
    assert not (catalog / "ingress").exists()
    assert not (identity.st_mode & 0o077)

    def status(*args, code=0):
        report = invoke("secret", "status", "--app", "app", "--json", *args, code=code)
        return json.loads(report)["result"]

    assert status("--manifest", composition, code=1)["summary"]["missing"] == 1
    invoke("secret", "set", "probe", "--app", composition, data=first)
    assert status()["secrets"] == [{"name": "probe", "generation": 1}]
    invoke("secret", "rotate", "probe", "--app", "alias", data=second)
    assert status("--manifest", "app")["bindings"] == [
        dict(name="probe", generation=2, members=["app"], policies=["mac"], status="present")]
    for path in (other, "copy"):
        refuse("status", "--app", "app", "--manifest", path, why="must name the same workspace and App")
        refuse("rotate", "probe", "--app", path, why="No such file")
    catalog.chmod(0o755)
    refuse("rotate", "probe", "--app", "app", why="private directory")
    catalog.chmod(0o700)
    saved = root / "saved"
    catalog.rename(saved)
    catalog.symlink_to(saved)
    refuse("set", "wrong", "--app", "app", why="private App directory")
    catalog.unlink()
    catalog.mkdir(mode=0o700)
    refuse(*init, "--app", "app", why="No such file")
    assert not list(catalog.iterdir())
    catalog.rmdir()
    saved.rename(catalog)
    invoke("secret", *init, "--app", other)
    alternate, = (p / "catalog" for p in home.parent.iterdir() if p != home)
    alternate.rename(saved)
    catalog.rename(alternate)
    refuse("rotate", "probe", "--app", other, why="does not belong")
    alternate.rename(catalog)
    saved.rename(alternate)
    assert not (home / "members").exists()

    with serving(composition) as listen:
        serves_package_web(listen, app)
        assert os.path.samestat(identity, catalog.stat())
        assert (catalog / "ingress").is_dir()
        for args in [init, *verbs]:
            refuse(*args, "--app", "app", why="is locked")
    assert status()["secrets"] == [{"name": "probe", "generation": 2}]


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve(), Path.cwd())
