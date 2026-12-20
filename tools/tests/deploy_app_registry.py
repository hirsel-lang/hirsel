"""Publish a synthetic signed two-Place App to a disposable registry."""

import argparse
import base64
from contextlib import contextmanager
import hashlib
import http.client
import json
import os
from pathlib import Path
import shutil
import ssl
import subprocess
import tempfile

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from deploy_e2e_golden_path import run_json


def compact(data):
    return json.dumps(data, separators=(",", ":")).encode()


def publisher(index):
    # RFC 8032 section 7.1, test vectors 1 and 2.
    seed = (
        "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
    )[index]
    key = Ed25519PrivateKey.from_private_bytes(bytes.fromhex(seed))
    public = key.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
    subject = ["ed25519", base64.b64encode(public).decode()]
    grants = [["owner", subject]]

    def part(raw):
        return len(raw).to_bytes(8, "little") + raw

    digest = hashlib.sha256(part(b"hirsel.key-scope.v1") + part(compact(grants))).digest()
    scope = "k.hirsel.ai/" + base64.b32encode(digest).decode().lower()[:26]
    return scope, key, grants


def enroll(info, work, index=0):
    """Enroll each fixture publisher in order, before either publishes."""
    url = info["url"]
    port = int(url.rsplit(":", 1)[1])
    assert url == f"https://127.0.0.1:{port}"
    context = ssl.create_default_context(cafile=info["ca"])
    scope, key, grants = publisher(index)
    subject = grants[0][1]
    intent = ["hirsel-intent-v1", url, "enroll", scope, "0", None, grants]
    signature = base64.b64encode(key.sign(compact(intent))).decode()
    data = compact([intent, subject, signature, [], []])
    conn = http.client.HTTPSConnection("127.0.0.1", port, context=context)
    try:
        conn.request("POST", "/v1/submit", len(data).to_bytes(4, "big") + data,
                     {"Content-Type": "application/octet-stream"})
        response = conn.getresponse()
        assert response.status == 200 and json.load(response) == [url[8:] + "/log", str(index), str(index + 1), None]
    finally:
        conn.close()
    pem = work / ("publisher.pem" if index == 0 else "second.pem")
    pem.touch(mode=0o600)
    pem.write_bytes(key.private_bytes(serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8,
                                      serialization.NoEncryption()))
    if index:
        return scope + "/notes", pem
    config = work / "config/hirsel"
    config.mkdir(parents=True)
    fields = ", ".join(f"{k}: {json.dumps(info[k])}" for k in ("url", "release_key", "status_key", "legal_key"))
    (config / "config.hcfg").write_text(f"user_v1.Config(routes: [Route(prefix: Global, {fields}, quorum: Preview)])\n")
    return scope + "/notes", pem


def exercise(hirsel, work, info):
    name, pem = enroll(info, work)
    env = dict(os.environ, XDG_CONFIG_HOME=str(work / "config"),
               XDG_STATE_HOME=str(work / "state"), XDG_CACHE_HOME=str(work / "cache"),
               SSL_CERT_FILE=info["ca"], NO_PROXY="127.0.0.1", HIRSEL_NO_RESIDENT="1")
    for key in ("SSL_CERT_DIR", "SSH_AUTH_SOCK", "HIRSEL_OWNER_KEY", "HIRSEL_SIGNING_KEY",
                "HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"):
        env.pop(key, None)
    root = work / "project"
    root.mkdir()
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["api", "jobs"])')
    for member in ("api", "jobs"):
        directory = root / member
        directory.mkdir()
        (directory / "hirsel.hcfg").write_text(
            f'pkg_v1.Package(name: "local/{member}", version: "1.0.0", min_hirsel: "0.6.0", '
            'charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [], '
            'program: Some(Program(grants: Some([]))))'
        )
        (directory / "main.hirsel").write_text("pub fn main() -> Result[(), ()] { Ok(()) }")
    source = root / "app.hirsel"
    source.write_text('''pub fn compose() -> app.App {
    let a = app.place("api", "api")
    app.new("notes", [app.host(a), app.host(app.place("jobs", "jobs")), http.publish(http.site(app.origin("web"), a))])
}''')
    archive = work / "notes.hpkg"
    cache = work / "packages"
    def run(*args, expected=0):
        return run_json(hirsel, env, *args, "--package-store", cache, "--json", expected_code=expected, cwd=work)

    packed = run("pack", source, "--version", "1.2.0+a", "--app-name", name, "--key", pem, "-o", archive)["result"]
    shutil.rmtree(root)
    review = run("publish", archive, "--dry-run")["result"]
    assert review["root"] == packed["root"] and review["effects"] == "none"
    intent = review["submission"]["intent"]
    assert intent[:6] == ["hirsel-intent-v1", info["url"], "publish-app", name.rsplit("/", 1)[0], "1", review["mapping"]]
    assert hashlib.sha256(compact(intent)).hexdigest() == review["submission"]["intent_sha256"]
    logged = work / "logged.hpkg"
    other = work / "other.pem"
    other.touch(mode=0o600)
    _, second_key, _ = publisher(1)
    other.write_bytes(second_key.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()
    ))
    wrong = run("publish", archive, "--key", other, "-o", logged, expected=6)
    assert "no signer permitted for App" in str(wrong) and wrong["outcome"]["effect"] == "none", wrong
    assert not logged.exists()
    before = archive.read_bytes()
    overwrite = run("publish", archive, "--key", pem, "-o", archive, expected=6)
    assert "output already exists" in str(overwrite) and archive.read_bytes() == before, overwrite
    port = int(info["url"].rsplit(":", 1)[1])
    conn = http.client.HTTPSConnection("127.0.0.1", port, context=ssl.create_default_context(cafile=info["ca"]))
    try:
        conn.request("GET", "/log/checkpoint")
        checkpoint = conn.getresponse()
        assert checkpoint.status == 200 and checkpoint.read().splitlines()[1] == b"1"
    finally:
        conn.close()
    first = run("publish", archive, "--key", pem, "-o", logged)["result"]
    second = run("publish", archive, "--key", pem)["result"]
    assert first["inclusion"] == second["inclusion"]
    assert first["inclusion"]["index"] == "1" and first["inclusion"]["size"] == "2"
    assert first["mapping"] == second["mapping"] == review["mapping"]
    recipient = work / "empty"
    inspected = run_json(hirsel, env, "inspect", logged, "--offline", "--package-store", recipient, "--json", cwd=work)["result"]
    assert inspected["verified_file_prefix"]["inclusion"] == first["inclusion"]["index"]
    assert inspected["root"] == packed["root"] and inspected["declarations"] == packed["declarations"]
    assert "registry inclusion verified" in inspected["provenance"]
    review_update = run_json(hirsel, env, "update", "--instance", "work", logged, "--offline", "--plan", "--set", "deploy.origin.web=work.example", "--package-store", recipient, "--json", cwd=work)
    assert review_update["result"]["distribution"]["action"] == "update"
    assert review_update["result"]["distribution"]["reviewable"] is False
    print("verified publish, replay and inclusion", first["mapping"], first["inclusion"])


@contextmanager
def running_registry(hirsel, boot):
    # Exercise the same compiler in the registry and its client.
    env = dict(os.environ, HIRSEL_LAUNCH_COMPILER=str(hirsel))
    with subprocess.Popen([boot.resolve()], stdout=subprocess.PIPE, text=True, env=env) as proc:
        try:
            ready = proc.stdout.readline()
            if not ready:
                raise AssertionError("registry boot closed stdout before reporting readiness")
            yield json.loads(ready)
        finally:
            if proc.poll() is None:
                assert subprocess.check_output(["ps", "-o", "comm=", "-p", str(proc.pid)]).strip() in (b"sh", b"dash", b"boot")
                proc.terminate()
            proc.wait(timeout=10)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("hirsel", type=Path)
    parser.add_argument("boot", type=Path)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        with running_registry(args.hirsel.resolve(), args.boot) as info:
            exercise(args.hirsel.resolve(), Path(work), info)


if __name__ == "__main__":
    main()
