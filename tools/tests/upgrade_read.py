#!/usr/bin/env python3
"""Upgrade and launcher laws with an isolated, counted TLS release fixture."""
import base64
from contextlib import contextmanager
import fcntl
from hashlib import file_digest, sha256
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import socketserver
import ssl
import struct
import subprocess
import sys
import tempfile
import threading

from tools.tests._support.harness import certificate, make_tls_ca

sys.dont_write_bytecode = True

ORIGIN = "hirsel.ai:443"
ASSETS = "github.com:443"
INSTALL_ID = "a" * 32
CHECKSUM = "b" * 64


def write_json(path, data):
    path.write_text(json.dumps(data) + "\n")


def read_headers(stream):
    method, path, _ = stream.readline().decode("ascii").split()
    headers = {}
    while line := stream.readline():
        if line == b"\r\n":
            break
        name, value = line.decode("ascii").split(":", 1)
        headers[name.lower()] = value.strip()
    return method, path, headers


class ReleaseProxy(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def __init__(self, context):
        super().__init__(("127.0.0.1", 0), ProxyHandler)
        self.context = context
        self.routes = {}
        self.requests = []
        self.expected_auth = {}
        self.connects = []
        self.failures = []

    @property
    def url(self):
        return f"http://proxy-user:proxy-secret@127.0.0.1:{self.server_address[1]}"

    def response(self, host, path, body=b"", *, status=200, framing="length", location=None):
        self.routes[(host, path)] = (status, body, framing, location)

    def take_requests(self, expected, connects=None):
        assert not self.failures, self.failures
        assert self.requests == expected, (self.requests, expected)
        assert self.connects == (connects if connects is not None else [host for host, _ in expected])
        self.requests.clear()
        self.connects.clear()


def answer(server, tls, host):
    with tls.makefile("rb") as stream:
        method, path, headers = read_headers(stream)
    server.requests.append((host, path))
    assert method == "GET"
    assert not {"proxy-authorization", "cookie"} & headers.keys()
    assert headers.get("authorization") == server.expected_auth.get((host, path))
    assert headers["host"] + ("" if ":" in headers["host"] else ":443") == host
    route = server.routes[host, path]
    if callable(route):
        tls.sendall(route(headers))
        try:
            tls.unwrap()
        except OSError:
            pass
        return
    assert "range" not in headers
    status, body, framing, location = route
    parts = [f"HTTP/1.1 {status} Fixture\r\n", "Connection: close\r\n"]
    if location is not None:
        parts.append(f"Location: {location}\r\n")
    if framing == "chunked":
        parts.append("Transfer-Encoding: chunked\r\n")
        body = f"{len(body):x}\r\n".encode() + body + b"\r\n0\r\n\r\n"
    elif framing == "truncated":
        parts.append(f"Content-Length: {len(body) + 4}\r\n")
    elif framing == "oversized":
        parts.append(f"Content-Length: {3 << 30}\r\n")
    else:
        length = body.stat().st_size if isinstance(body, Path) else len(body)
        parts.append(f"Content-Length: {length}\r\n")
    tls.sendall("".join(parts).encode() + b"\r\n")
    if isinstance(body, Path):
        with body.open("rb") as archive:
            while block := archive.read(1 << 20):
                tls.sendall(block)
    else:
        tls.sendall(body)
    # Deliver a close_notify so a truncated HTTP body reaches the framing check.
    try:
        tls.unwrap()
    except (ssl.SSLError, OSError):
        pass


class DirectHandler(socketserver.BaseRequestHandler):
    """A loopback origin reached without the proxy, recorded in the proxy's ledger."""
    def handle(self):
        ledger = self.server.ledger
        try:
            self.request.settimeout(10)
            with ledger.context.wrap_socket(self.request, server_side=True) as tls:
                answer(ledger, tls, f"localhost:{self.server.server_address[1]}")
        except Exception as error:
            ledger.failures.append(repr(error))


class Direct(socketserver.ThreadingTCPServer):
    daemon_threads = True

    def __init__(self, ledger):
        super().__init__(("127.0.0.1", 0), DirectHandler)
        self.ledger = ledger


class ProxyHandler(socketserver.BaseRequestHandler):
    def handle(self):
        try:
            self.request.settimeout(10)
            with self.request.makefile("rb") as stream:
                method, host, headers = read_headers(stream)
            self.server.connects.append(host)
            assert method == "CONNECT" and host in (ORIGIN, ASSETS, "api.github.com:443"), (method, host)
            assert headers.get("proxy-authorization", "").startswith("Basic ")
            self.request.sendall(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            with self.server.context.wrap_socket(self.request, server_side=True) as tls:
                answer(self.server, tls, host)
        except ssl.SSLError as error:
            # A client refusing the certificate either alerts or closes the handshake.
            if not any(reason in str(error) for reason in ("UNKNOWN_CA", "UNEXPECTED_EOF", "BAD_CERTIFICATE", "CERTIFICATE_EXPIRED")):
                self.server.failures.append(str(error))
        except Exception as error:
            self.server.failures.append(repr(error))


@contextmanager
def serving(proxy):
    thread = threading.Thread(target=proxy.serve_forever)
    thread.start()
    try:
        yield proxy
    finally:
        proxy.shutdown()
        proxy.server_close()
        thread.join()


def flat_mirror(root, qualification, command, install, target, old, new, records, digests, projects):
    home = root / "flat-home"
    mirror = root / "flat mirror"
    mirror.mkdir()
    base = f"file://{mirror}"
    assets = root / "assets"
    launcher = home / "bin/hirsel"
    image = mirror / f"hirsel-launcher-{target}"
    def copy_archive(version):
        name = records[version]["hosts"][0]["name"]
        shutil.copyfile(assets / name, mirror / name)
    copy_archive(old)
    worker = ("--version", old, "--asset-base", base)
    image.symlink_to(assets / image.name)
    assert "filesystem" in install(home, *worker, code=75).stderr
    image.unlink()
    os.mkfifo(image)
    assert "integrity_failure" in install(home, *worker, code=1).stderr
    image.unlink()
    assert not launcher.exists()
    shutil.copyfile(assets / image.name, image)
    install(home, *worker)
    assert launcher.read_bytes() == image.read_bytes()
    copy_archive(new)
    project = projects[new]
    manifest = project / "hirsel.hcfg"
    before = manifest.read_bytes()
    def setup(*args, code=0, **env):
        return command([*qualification, "--as-launcher", launcher, "toolchain", "setup", *args],
                       cwd=project, code=code, HIRSEL_HOME=str(home), HIRSEL_DOWNLOAD_BASE=base, **env)
    setup("resolve", "--checkout-root", project)
    request = ("install", "--record", digests[new])
    result = setup(*request, code=1, HIRSEL_OFFLINE="1")
    assert "release_missing" in result.stderr, result
    generation = home / "toolchains" / f"v{new}" / target / records[new]["hosts"][0]["sha256"]
    assert not generation.exists()
    setup(*request)
    assert (generation / "hirsel").is_file() and manifest.read_bytes() == before
    mirror.rename(root / "unavailable")
    setup(*request, HIRSEL_OFFLINE="1")
    setup(*request)


def mirror_upgrade(root, qualification, command, install, target, old, skipped, new,
                   records, digests, first_image, update_image):
    """Run the actual worker and launcher against a counted HTTPS mirror."""
    home = root / "mirror-upgrade"
    state = home / ".install"
    active = state / "default.json"
    launcher = home / "bin/hirsel"
    assets = root / "assets"
    archive = assets / records[new]["hosts"][0]["name"]
    # Leave valid fallback bytes in the qualification directory throughout.
    helper = assets / f"hirsel-launcher-{target}"
    install(home, "--version", old)
    (state / "archives" / records[old]["hosts"][0]["sha256"]).unlink()
    before = active.read_bytes()
    helper.write_bytes(update_image)
    try:
        with serving(ReleaseProxy(make_tls_ca(root))) as proxy:
            tag = f"v{new}".replace("+", "%2B")
            image = (ASSETS, f"/bytes/{tag}/{helper.name}")
            data = (ASSETS, f"/bytes/{tag}/{archive.name.replace('+', '%2B')}")
            env = dict(HIRSEL_HOME=str(home), HIRSEL_DOWNLOAD_BASE="https://github.com/bytes",
                       SSL_CERT_FILE=str(root / "ca.pem"), HTTPS_PROXY=proxy.url)
            def upgrade(*flags, code=0, version=new):
                return command([*qualification, "--as-launcher", launcher, "upgrade",
                                "--version", version, *flags], code=code, **env)
            for flag, code in (("--check", 1), ("--dry-run", 0)):
                upgrade(flag, code=code)
                proxy.take_requests([])
                assert active.read_bytes() == before
            def refused(reason, requests, code=1):
                result = upgrade(code=code)
                proxy.take_requests(requests)
                assert reason in result.stderr, result
                assert active.read_bytes() == before and launcher.read_bytes() == first_image
            proxy.response(*image, status=404)
            refused("release mirror is missing hirsel-launcher-", [image])
            proxy.response(*image, status=302, location="https://github.com/other")
            refused("mirror refused HTTP redirect 302", [image], 75)
            proxy.response(*image, update_image)
            proxy.response(*data, status=404)
            refused("release mirror is missing hirsel-v", [image, data])
            proxy.response(*data, bytes(archive.stat().st_size))
            refused("checksum mismatch", [image, data])
            proxy.response(*data, archive)
            upgrade()
            proxy.take_requests([image, data])
            assert not (home / "toolchains" / f"v{skipped}").exists()
            assert json.loads(active.read_bytes())["record"] == digests[new]
            upgrade(version=old)
            upgrade()
            proxy.take_requests([])
    finally:
        helper.write_bytes(first_image)


def register(tree, target):
    targets = [
        ("x86_64-unknown-linux-gnu", "Linux", "X86_64"),
        ("aarch64-unknown-linux-gnu", "Linux", "Aarch64"),
        ("aarch64-apple-darwin", "Macos", "Aarch64"),
        ("aarch64-apple-ios", "Ios", "Aarch64"),
        ("aarch64-apple-ios-sim", "Ios", "Aarch64"),
        ("wasm32-unknown-unknown", "Freestanding", "Wasm32"),
    ]
    source_targets = [dict(triple=triple, os=os_, arch=arch,
                           layout="form-wasm32-v1" if arch == "Wasm32" else "form-le64-v1")
                      for triple, os_, arch in targets]
    runtimes = [dict(target=target, observation="none", record=False, embedded=False,
                     path=f"runtime/{target}/{'0' * 64}/libhirsel_core_rt.a")]
    write_json(tree / "hirsel-core-toolchain.json",
               dict(version=12, platform={}, prepared={}, source_targets=source_targets, products={}, runtimes=runtimes,
                    exec_helpers={}, links={}))


def link_binary(driver, dest):
    driver = Path(driver).resolve()
    try:
        os.link(driver, dest)
    except OSError:
        shutil.copy2(driver, dest)


def make_install(driver, prefix, current, target):
    tree = prefix / "versions" / current
    tree.mkdir(parents=True)
    (prefix / "bin").mkdir()
    (prefix / ".install").mkdir(mode=0o700)
    link_binary(driver, tree / "hirsel")
    (prefix / "bin/hirsel").symlink_to("../current/hirsel")
    (prefix / "current").symlink_to(f"versions/{current}")
    write_json(prefix / ".install/owner.json", dict(v=1, install_id=INSTALL_ID))
    write_json(tree / "hirsel-build.json", dict(version=current, commit="1" * 40, hirsel_sha256="2" * 64))
    register(tree, target)
    receipt = dict(v=1, product="hirsel", install_id=INSTALL_ID, method="standalone",
                   installed_by="install.sh", version=current, target=target,
                   archive_sha256=CHECKSUM, prefix=str(prefix),
                   path=dict(policy="no-modify", status="skipped"))
    write_json(tree / "install-receipt.json", receipt)
    return tree


def snapshot(prefix):
    def entry(path):
        if path.is_symlink():
            return ("link", os.readlink(path))
        if path.is_dir():
            return ("dir", path.stat().st_mode)
        with path.open("rb") as stream:
            return ("file", path.stat().st_mode, file_digest(stream, "sha256").hexdigest())
    return {str(path.relative_to(prefix)): entry(path) for path in prefix.rglob("*")}


def parse_response(output, code, error=None, command="upgrade"):
    assert output.returncode == code, output
    assert not output.stderr, output
    assert output.stdout.endswith(b"\n") and output.stdout.count(b"\n") == 1
    envelope = json.loads(output.stdout)
    assert set(envelope) - {"target", "operation"} == {
        "v", "command", "contract", "exit", "exit_class",
        "outcome", "result", "error", "diagnostics", "next",
    }, envelope
    assert envelope["v"] == 2 and envelope["command"] == command and envelope["exit"] == code
    assert envelope.get("operation") is None and envelope["outcome"]["effect"] == "none"
    if error:
        assert envelope["result"] is None and envelope["error"]["code"] == error, envelope
        assert envelope["outcome"]["kind"] == {1: "Refused", 2: "Invalid", 75: "Blocked"}[code]
        assert len(envelope["diagnostics"]) >= 1, envelope
    else:
        assert envelope["error"] is None, envelope
        assert envelope["diagnostics"] == [], envelope
    return envelope


def ownership_laws(run, driver, root, source, target, current, prefix, tree):
    def observed(executable, method, **env):
        result = parse_response(run(executable, "version", "--json", **env), 0, command="version")["result"]
        assert result["install_method"] == method, result
        return result

    def refused(executable, code, error, next_argv=None, **env):
        response = parse_response(run(executable, "upgrade", "--check", "--json", **env), code, error)
        if next_argv is not None:
            assert response["next"] == [{"kind": "argv", "argv": next_argv}], response
        assert response["contract"] == "read"
        return response

    legacy = run(driver, "--version")
    assert legacy.returncode == 0 and not legacy.stderr
    assert legacy.stdout.decode() == (
        f"hirsel {current}\ncompiler {source}\ndocs https://hirsel.ai\n"
        f"runtime {target} {'0' * 64}\n"
    )
    # `env` reads user configuration by design; the poisoned one is for the updater laws.
    clean_home = root / "clean-home"
    clean_home.mkdir()
    env = run(driver, "env", "--json", HOME=str(clean_home))
    assert env.returncode == 0, env
    existing = json.loads(env.stdout)["result"]
    assert existing["installed_root"] == str(tree) and "toolchain_sha256" not in existing

    # A compiler in a prefix of the installers from before the launcher, with
    # or without their records, reports the prefix and refuses to upgrade it.
    beside = "'" + f"{prefix}-hirsel".replace("'", "'\\''") + "'"
    for records in (True, False):
        if not records:
            shutil.rmtree(prefix / ".install")
            (tree / "install-receipt.json").unlink()
        before = snapshot(prefix)
        result = observed(driver, "unknown")
        assert (result["install_prefix"], result["receipt"], result["toolchain_sha256"]) \
            == (str(prefix), None, None), result
        for mode in ((), ("--check",), ("--dry-run",)):
            response = parse_response(run(driver, "upgrade", *mode, "--json"), 1, "unowned_prefix")
            assert "from before the launcher" in response["error"]["message"], response
            assert response["next"] == [{
                "kind": "argv",
                "argv": ["sh", "-c", f"curl -fsSL https://hirsel.ai/install.sh | env HIRSEL_INSTALL_DIR={beside} sh"],
            }], response
        assert snapshot(prefix) == before

    loose = root / "copied-hirsel"
    link_binary(driver, loose)
    observed(loose, "unknown")
    refused(loose, 1, "unowned_prefix")

    keg = root / "custom brew/Cellar/hirsel-tools/1.2.3_1"
    keg.mkdir(parents=True)
    brew_tree = make_install(driver, keg / "toolchain", current, target)
    brew = brew_tree / "hirsel"
    write_json(keg / "INSTALL_RECEIPT.json", dict(source=dict(
        path="/custom/tap/Formula/hirsel-tools.rb", tap="fixture/tools",
        versions=dict(stable="1.2.3")
    )))
    observed(brew, "homebrew")
    for mode in ((), ("--check",), ("--dry-run",)):
        answer = parse_response(
            run(brew, "upgrade", *mode, "--json"), 1, "externally_managed"
        )
        assert answer["next"] == [{"kind": "argv", "argv": ["brew", "upgrade", "fixture/tools/hirsel-tools"]}], answer

    pacman = root / "pacman"
    pacman.write_text(
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$PACMAN_LOG\"\n"
        'case "$1" in -Qqo) printf \'%s\\n\' hirsel-exact-pkg;; '
        '-Qn) test "$SYNC_PACKAGE" = yes;; *) exit 15;; esac\n'
    )
    pacman.chmod(0o755)
    log = root / "pacman.log"
    env = dict(PATH=str(root), PACMAN_LOG=str(log))
    observed(loose, "unknown", **env)
    assert not log.exists()
    refused(loose, 1, "unowned_prefix", **env, SYNC_PACKAGE="yes")
    observed(tree / "hirsel", "unknown", **env)
    assert not log.exists(), "a non-pacman installation started pacman"


def zero_network_laws(run, proxy, driver, source):
    for args in [("version",), ("version", "--json"), ("--version",),
                 ("help",), ("help", "upgrade", "--json"), ("upgrade", "--help"),
                 ("lsp",), ("build",), ("test",), ("run",)]:
        output = run(driver, *args)
        if args[0] in ("build", "test", "run"):
            assert output.returncode != 0 and output.stderr, output
        else:
            assert output.returncode == 0, (args, output)
        proxy.take_requests([])
    for args in [
        ("--check", "--dry-run"), ("--check", "--check"),
        ("--version", "vv1.0.0"), ("--version", "1.0"), ("--version", "1.0.0 "),
        ("--version", "1.0.0/x"), ("--version", ""), ("--version", ">1.0.0"),
        ("--version", "1.0.0", "--channel", "latest"), ("--version",),
        ("--check", "operand"), ("--unknown",), ("--json",),
    ]:
        parse_response(run(driver, "upgrade", *args, "--json"), 2, "invalid_input")
        proxy.take_requests([])
    help_ = json.loads(run(driver, "help", "upgrade", "--json").stdout)["result"]
    assert help_["usage"] == "upgrade [--check | --dry-run] [--version <ver> | --channel <name>] [--json]"
    assert {option["names"][0] for option in help_["options"]} == {
        "--check", "--dry-run", "--version", "--channel", "--json", "--help",
    }
    assert all(option["multiplicity"] == "once" for option in help_["options"]
               if option["names"][0] != "--help")
    parse_response(run(driver, "version", "--json", "--json"), 2, "invalid_input", "version")
    response = parse_response(run(source, "version", "--json"), 0, command="version")
    legacy = run(source, "--version")
    assert legacy.stdout.splitlines()[0] == f"hirsel {response['result']['version']}".encode()
    assert response["result"]["toolchain_sha256"] is None
    proxy.take_requests([])


def transfer(root, target, qualification, command, install, environment, key, authorization):
    from synthetic_releases import write_release
    fault, _, public, grants, catalog, _, _ = qualification
    release = Path(os.environ["HIRSEL_RELEASE_TOOL"]).resolve()
    work = root / "transfer"
    work.mkdir()
    images, entries, digests = {}, {}, {}
    helper = f"hirsel-launcher-{target}"
    old, new = "9.4.0", "9.4.1"

    def sign(version):
        tag = "v" + version
        sums = write_release(work, version, [target])
        image = b"launcher " + tag.encode()
        archive = work / f"hirsel-{tag}-{target}.tar.gz"
        digest = sha256(archive.read_bytes()).hexdigest()
        entry = dict(host=target, name=archive.name, sha256=digest, size=archive.stat().st_size,
                     targets=[target], assets=[dict(role="launcher", host=target, name=helper,
                                                    sha256=sha256(image).hexdigest())])
        record = dict(schema=3, tag=tag, commit="0"*40, published_at=1700000000,
                      sums_sha256=sha256(sums).hexdigest(), hosts=[entry])
        record["class"] = "stable"
        body = json.dumps(record, separators=(",", ":")).encode()
        raw = work / "payload"
        raw.write_bytes(body)
        wire = subprocess.check_output([release, "sign-record", public, grants, key, tag, raw])
        assert base64.b64decode(json.loads(wire)["payload"]) == body
        pin = sha256(body).hexdigest()
        (catalog / "tags" / f"{tag}.json").write_bytes(wire)
        (catalog / "records" / f"{pin}.json").write_bytes(wire)
        entries[version], images[version], digests[version] = entry, image, pin

    sign(old)
    sign(new)
    for base in ("", "http://example.test", "https://user@example.test", "https://example.test:bad",
                 "https://example.test/path?q", "https://example.test/path#fragment", "https://example.test/../a",
                 "https://example.test//a", "https://example.test/a%2Fb", "https://example.test/%2e%2e/a",
                 "https://example.test/a%5cb", "file://elsewhere/var/releases", "file://relative",
                 "file:////releases", "file:///var/../releases", "file:///var/releases?query",
                 "file:///var/releases#fragment", "file:///var/a%2fb", "file:///var/a\\b"):
        refused = command([*qualification, "--version"], HIRSEL_DOWNLOAD_BASE=base, code=2)
        assert "invalid_input" in refused.stderr and "HIRSEL_DOWNLOAD_BASE" in refused.stderr, refused

    context = make_tls_ca(work, sans=("DNS:github.com", "DNS:api.github.com"))
    with serving(ReleaseProxy(context)) as proxy:
        env = dict(SSL_CERT_FILE=str(work / "ca.pem"), HTTPS_PROXY=proxy.url)
        def routes(version, prefix="/bytes"):
            base = f"{prefix}/v{version}"
            return (ASSETS, base + "/" + helper), (ASSETS, base + "/" + entries[version]["name"])
        for version in (old, new):
            image, data = routes(version)
            proxy.response(*image, images[version])
            proxy.response(*data, work / entries[version]["name"])
        mirror = dict(env, HIRSEL_DOWNLOAD_BASE="https://github.com/bytes")
        def bootstrap(home, version=old, code=0):
            return install(home, "--version", version, "--asset-base", mirror["HIRSEL_DOWNLOAD_BASE"],
                           code=code, **env)

        def launch(home, *args):
            return [*qualification, "--as-launcher", home / "bin/hirsel", *args]

        def controlled(home, argv, point, during=None, code=0):
            plan = struct.pack("<4sQBBH", b"HFL1", 1, point, 8 if during else 3, 1)
            controller, subject = socket.socketpair()
            with controller, subject:
                controller.settimeout(120)
                controller.sendall(plan)
                fd = subject.fileno()
                args = [fault, "--hirsel-fault-controller", str(fd), *argv[1:]]
                with subprocess.Popen(args, cwd=work, env=dict(environment, **mirror, HIRSEL_HOME=str(home)),
                                      pass_fds=(fd,), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as proc:
                    subject.close()
                    try:
                        expected = bytes((0, 1, 3)) + plan
                        with controller.makefile("rb") as receipts:
                            receipt = receipts.read(len(expected))
                        if receipt != expected:
                            controller.shutdown(socket.SHUT_WR)
                            raise AssertionError((receipt, expected, proc.communicate(timeout=120)))
                        if during:
                            during()
                            controller.sendall(b"\x01")
                    finally:
                        if proc.returncode is None and during:
                            controller.shutdown(socket.SHUT_WR)
                    out, err = proc.communicate(timeout=120)
                    assert proc.returncode == code, (args, out, err)
                    return err

        home = work / "promotion"
        state = home / ".install"
        def partial(version):
            entry = entries[version]
            return state / f"partial-{entry['sha256']}-{entry['size']}"
        def cached(version):
            return state / "archives" / entries[version]["sha256"]
        observed = []
        def extracted():
            meta = partial(old).stat()
            assert meta.st_size == entries[old]["size"] and not cached(old).exists()
            observed.append(meta.st_ino)
        controlled(home, [*qualification, "--as-worker", "install", "--prefix", home, "--no-modify-path",
                          "--version", old, "--asset-base", mirror["HIRSEL_DOWNLOAD_BASE"]], 5, extracted)
        assert cached(old).stat().st_ino == observed[0]
        assert cached(old).read_bytes() == (work / entries[old]["name"]).read_bytes()
        proxy.take_requests(list(routes(old)))
        active = state / "default.json"
        before = active.read_bytes()
        upgrade = launch(home, "upgrade", "--version", new)
        stage = partial(new)
        generation = home / "toolchains" / f"v{new}" / target / entries[new]["sha256"]
        for attack in ("write", "swap", "compete"):
            def during():
                if attack == "compete":
                    busy = command(upgrade, HIRSEL_HOME=str(home), code=75, **mirror)
                    assert "busy" in busy.stderr and not cached(new).exists() and active.read_bytes() == before
                    stage.unlink()
                else:
                    if attack == "swap":
                        stage.rename(work / "moved")
                        shutil.copy(work / "moved", stage)
                    stage.write_bytes(bytes(entries[new]["size"]))
            err = controlled(home, upgrade, 5, during, 1)
            assert "integrity_failure" in err and ("archive changed" in err or "verified archive was replaced" in err), err
            assert active.read_bytes() == before and not cached(new).exists() and not stage.exists()
            assert not (state / "staging-generation").exists() and not generation.exists()
            proxy.take_requests(list(routes(new)) + ([routes(new)[0]] if attack == "compete" else []))
        controlled(home, upgrade, 10, code=-signal.SIGKILL)
        assert active.read_bytes() == before and not generation.exists()
        assert cached(new).read_bytes() == (work / entries[new]["name"]).read_bytes()
        proxy.take_requests(list(routes(new)))
        command(upgrade, HIRSEL_HOME=str(home), **mirror)
        proxy.take_requests([routes(new)[0]])
        assert json.loads(active.read_bytes())["record"] == digests[new] and (generation / "hirsel").is_file()

        image, data = routes(old)
        entry = entries[old]
        raw = (work / entry["name"]).read_bytes()
        size = len(raw)
        revoked = authorization(2, [])
        revoke = dict(sequence=2, digest=sha256(base64.b64decode(json.loads(revoked)["payload"])).hexdigest(),
                      envelope=revoked)
        for percent in (10, 50, 90):
            cut = size * percent // 100
            for reply in ("resume", "ignore", "expired", "changed", "different", "range", "length", "gzip", "revoke"):
                home = work / f"{percent}-{reply}"
                state = home / ".install"
                path = partial(old)
                def truncated(headers):
                    assert "range" not in headers
                    if percent == 10 and reply == "resume":
                        for action in (launch(home, "toolchain", "gc"),
                                       [*qualification, "--as-worker", "uninstall", "--prefix", home, "--quiesced"]):
                            busy = command(action, HIRSEL_HOME=str(home), code=75)
                            assert "busy" in busy.stderr and "another installer" in busy.stderr, busy
                        with (state / "lock").open() as lock:
                            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                    return f"HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n".encode() + raw[:cut]
                proxy.routes[data] = truncated
                failure = bootstrap(home, code=1)
                proxy.take_requests([image, data])
                assert "truncated" in failure.stderr and "checksum mismatch" not in failure.stderr, failure
                assert path.read_bytes() == raw[:cut]
                assert not (state / "archives").exists() and not (state / "default.json").exists()
                if reply in ("changed", "ignore"):
                    path.write_bytes(bytes(cut))
                if reply == "expired":
                    os.utime(path, (0, 0))

                def respond(headers):
                    if reply == "expired":
                        assert "range" not in headers
                    else:
                        assert headers["range"] == f"bytes={cut}-"
                    if reply == "revoke":
                        with (state / "lock").open() as lock:
                            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                            (state / "release-keys.json").write_text(json.dumps(revoke))
                            (state / "release-keys.json").chmod(0o600)
                    if reply in ("expired", "ignore"):
                        return f"HTTP/1.1 200 OK\r\nContent-Length: {size}\r\nConnection: close\r\n\r\n".encode() + raw
                    start = cut + int(reply == "range")
                    length = size - cut + int(reply == "length")
                    encoding = "Content-Encoding: gzip\r\n" if reply == "gzip" else ""
                    return (f"HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{size-1}/{size}\r\n"
                            f"Content-Length: {length}\r\n{encoding}Connection: close\r\n\r\n").encode() + raw[cut:]

                proxy.routes[data] = respond
                version = new if reply == "different" else old
                ok = reply in ("resume", "ignore", "expired", "different")
                result = bootstrap(home, version, 0 if ok else 1)
                proxy.take_requests(list(routes(version)))
                assert not path.exists()
                if ok:
                    assert cached(version).read_bytes() == (work / entries[version]["name"]).read_bytes()
                    assert (home / "bin/hirsel").read_bytes() == images[version]
                else:
                    assert "integrity_failure" in result.stderr, result
                    assert not cached(old).exists() and not (state / "default.json").exists()
                    if reply == "revoke":
                        assert "unauthorized signer for release scope" in result.stderr
                        assert not (home / "toolchains").exists() and not (home / "bin/hirsel").exists()

        for label in ("expired", "wrong-name", "untrusted"):
            if label == "untrusted":
                stranger = work / label
                stranger.mkdir()
                proxy.context = make_tls_ca(stranger)
            else:
                certificate(work, label, label, "DNS:localhost" if label == "wrong-name" else "DNS:github.com",
                            issuer="ca", days=-1 if label == "expired" else 1)
                proxy.context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
                proxy.context.load_cert_chain(work / f"{label}.pem", work / f"{label}.key")
            home = work / label / "rejected"
            home.parent.mkdir(exist_ok=True)
            failed = bootstrap(home, code=75)
            assert "TLS verification or handshake failed" in failed.stderr, (label, failed)
            proxy.take_requests([], connects=[ASSETS])
            assert not home.exists()
        proxy.context = context

        published = [*qualification, "--published"]
        image, data = routes(old, "/hirsel-lang/hirsel/releases/download")
        proxy.response(*image, images[old])
        for scenario, reason, exit_code in [(0, "", 0), (1, "", 0), (5, "", 0), (6, "exceeded five redirects", 75),
                                            ("http", "refused a redirect outside HTTPS", 75),
                                            ("missing", "returned HTTP 404", 1), ("oversize", "exceeds", 1)]:
            home = work / f"published-{scenario}"
            state = home / ".install"
            expected = [image, data]
            if isinstance(scenario, int):
                location = data
                for hop in range(scenario, 0, -1):
                    path = f"/hop/{hop}"
                    proxy.response(*location, status=302, location="https://github.com" + path)
                    location = ASSETS, path
                    if len(expected) < 7:
                        expected.append(location)
                proxy.response(*location, raw, framing="chunked")
            elif scenario == "http":
                proxy.response(*data, status=302, location="http://github.com/rejected")
            elif scenario == "missing":
                proxy.response(*data, status=404)
            else:
                proxy.response(*data, raw + b"x", framing="chunked")
            result = install(home, "--version", old, base=published, code=exit_code, **env)
            proxy.take_requests(expected)
            if exit_code:
                assert reason in result.stderr and not partial(old).exists(), result
                assert not cached(old).exists() and not (state / "default.json").exists()
                continue
            assert cached(old).read_bytes() == raw
            if scenario == 1:
                api = ("api.github.com:443", "/repos/hirsel-lang/hirsel/attestations/sha256:" + entry["sha256"])
                proxy.expected_auth[api] = "Bearer fixture-token"
                proxy.response(*api, status=302, location="https://github.com/attestations")
                proxy.response(ASSETS, "/attestations", b'{"attestations":[]}')
                result = command([*published, "--as-launcher", home / "bin/hirsel", "toolchain", "setup", "install",
                                  "--record", digests[old], "--verify", "signature+attestation"],
                                 input="fixture-token\n", HIRSEL_HOME=str(home), code=1, **env)
                proxy.take_requests([api, (ASSETS, "/attestations")])
                assert "GitHub lists none" in result.stderr, result
        print("Signed transfer passed promotion races, restart, 27 resume cases, TLS refusals and redirect policy.")



def signed_metadata(root, target, qualification, command, authorization, delegate, signed):
    fixtures = Path(__file__).resolve().parents[1] / "distribution/fixtures"
    corpus = json.loads((fixtures / "corpus.json").read_bytes())
    fault, _, public, _, _, assets, _ = qualification
    release = Path(os.environ["HIRSEL_RELEASE_TOOL"]).resolve()
    sdk = Path(os.environ["HIRSEL_UPGRADE_TEST_SDK"]).resolve()
    for kind in ("canary", "pre"):
        catalog = root / ("reader-" + kind)
        (catalog / "tags").mkdir(parents=True)
        record = corpus["record_expectations"][kind + "-release"]
        tag = record["tag"]
        grants = catalog / "keys.json"
        grants.write_text(authorization(1, [dict(role="record", scope=kind,
                                                public_key=base64.b64encode(delegate[1]).decode())]))
        path = catalog / "tags" / (tag + ".json")
        payload = catalog / "payload"
        payload.write_text(json.dumps(record, separators=(",", ":")))
        wire = subprocess.check_output([release, "sign-record", public, grants, delegate[0], tag, payload])
        assert json.loads(wire) == json.loads(signed(b"record", record, delegate)[1])
        cases = [(record, None), (dict(record, schema=2), None),
                 (dict(record, evidence={"selected_tests": "passed"}), "invalid release JSON")]
        if kind == "canary":
            first, *rest = record["hosts"]
            for hosts in (rest, [dict(first, assets=first["assets"][1:]), *rest]):
                cases.append((dict(record, hosts=hosts), "rolling record requires both Linux archives"))
        for index, (candidate, reason) in enumerate(cases):
            digest, envelope = signed(b"record", candidate, delegate)
            path.write_bytes(wire if index == 0 else envelope.encode())
            manager = catalog / str(index)
            host = next((h for h in record["hosts"] if h["host"] == target), None)
            if not host and not reason:
                reason = "host absent"
            checked = command([sdk, "dist", "verify-catalog", public.read_bytes().hex(), catalog.name, tag, target],
                              code=1 if reason else 0)
            if reason:
                diagnostic = "unsupported release host" if not host and reason == "host absent" else "invalid release record"
                assert diagnostic in checked.stderr and not checked.stdout, checked
            else:
                assert checked.stdout.split() == ["verified", digest], checked
            result = command([fault, "qualify", public, grants, catalog, assets, "--",
                              "toolchain", "setup", "resolve", "--version", tag, "--json"],
                             code=1 if reason else 0, HIRSEL_HOME=str(manager))
            reply = json.loads(result.stdout)
            if reason:
                assert reason in reply["error"]["message"] and not manager.exists(), reply
            else:
                selected = reply["result"]
                assert (selected["record_sha256"], selected["archive_sha256"]) == (digest, host["sha256"])


def discovery(root, target, qualification, command, install, versions, publish_pointers, digests, records):
    default, pinned, stable = versions
    manager = root / "selection"
    launcher = manager / "bin/hirsel"
    base = [*qualification, "--as-launcher", launcher]
    checkout = root / "checkout-discovery"
    app = checkout / "nested"
    app.mkdir(parents=True)
    (checkout / ".git").write_text("gitdir: /outside")
    manifest = app / "hirsel.hcfg"
    def project(release=pinned, request=pinned, record=digests[pinned]):
        return f'Some(ToolchainPin(request: "{request}", release: "{release}", record_sha256: "{record}"))'
    def write(pin):
        manifest.write_text(f"pkg_v1.Package(future: Extension(42), nested: Package(toolchain: Broken), toolchain: {pin})")

    def invoke(*args, cwd=app, **kwargs):
        return command([*base, *args], cwd=cwd, HIRSEL_HOME=str(manager), SYNTHETIC_SELECTION="1", **kwargs)

    def generation(version):
        archive = records[version]["hosts"][0]["sha256"]
        return manager / "toolchains" / f"v{version}" / target / archive

    publish_pointers(stable=stable)
    install(manager, "--version", default)
    invoke("toolchain", "install", pinned)
    product = generation(default)
    fresh = root / "fresh"
    fresh.mkdir()
    dry = [*qualification, "--as-worker", "install", "--dry-run", "--version", default, "--no-modify-path"]
    command(dry, HOME=str(fresh), PATH="/usr/bin:/bin")
    for directory in (product, launcher.parent):
        refused = command(dry, HOME=str(fresh), PATH=str(directory), code=1)
        assert "unowned_prefix" in refused.stderr and "outside the new prefix" in refused.stderr, refused
        assert not (fresh / ".hirsel").exists()

    compiler = product / "hirsel"
    commit = json.loads((product / "hirsel-build.json").read_text())["commit"]
    for path, args, reason in [
        (launcher, [], "launcher itself"),
        (compiler, ["--expect-commit", commit], "bare compiler"),
        (product, ["--expect-commit", "f"*40], "expected commit"),
    ]:
        refused = invoke("toolchain", "override", "set", path, *args, code=2)
        assert reason in refused.stderr, refused

    write(project())
    sources = {
        "project": (pinned, f"project:{manifest}"),
        "argument": (default, "+SPEC"),
        "environment": (stable, "HIRSEL_TOOLCHAIN"),
        "override": (default, f"private override at {app}"),
        "default": (default, "default"),
    }
    cached = manager / ".install" / f"record-{digests[pinned]}.json"
    def require_offline(argv, **env):
        hidden = root / "withheld"
        cached.rename(hidden)
        try:
            refused = invoke(*argv, code=1, **env)
            assert "release_missing" in refused.stderr and "verified local store" in refused.stderr, refused
            assert not cached.exists()
        finally:
            hidden.rename(cached)
    require_offline(["run"], HIRSEL_OFFLINE="1")
    rows = Path(__file__).resolve().parents[1] / "distribution/fixtures/discovery.json"
    for row in json.loads(rows.read_text()):
        if "override_at" in row:
            directory = checkout / row["override_at"]
            invoke("toolchain", "override", "set", product, "--expect-commit", commit, cwd=directory)
            if row.get("stale"):
                app.rename(root / "previous-checkout")
                app.mkdir()
                write(project())
        argv = row["argv"]
        if row.get("offline"):
            require_offline(argv)
        env = {"HIRSEL_TOOLCHAIN": row["env"]} if "env" in row else {}
        cwd = checkout / row["cwd"]
        result = invoke(*argv, cwd=cwd, **env)
        winner = row["winner"]
        version, source = sources[winner]
        if winner == "argument":
            cwd, argv = app, argv[3:]
        selector = str(product) if winner == "override" else "record:" + digests[version]
        expected = [version, argv, str(cwd), source, selector, str(generation(version))]
        assert json.loads(result.stdout) == expected, (row["bug"], result, expected)
        if "override_at" in row:
            invoke("toolchain", "override", "unset", cwd=directory)
    (qualification[4] / "channels.json").unlink()

    for invalid in ("Broken", project("2.0.0", "pre"), project(record="00"), project() + ", toolchain: None"):
        write(invalid)
        error = invoke("run", code=2)
        assert "invalid_input" in error.stderr and str(manifest) in error.stderr, error
    write(project("0.1.0", "0.1.0"))
    error = invoke("run", code=2)
    assert "unsupported_inline_toolchain" in error.stderr and "v0.1.0" in error.stderr, error
    write(project())
    outer = checkout / "hirsel.hcfg"
    outer.write_text('pkg_v1.Workspace(members: ["nested"])')
    assert "owning workspace" in invoke("run", code=2).stderr
    manifest.replace(outer)
    (app / ".git").mkdir()
    assert json.loads(invoke("run").stdout)[3] == "default"
    assert "release_missing" in invoke("+commit:" + "a"*40, "run", code=1).stderr


def main():
    os.umask(0o022)
    source = Path(os.environ["HIRSEL_UPGRADE_TEST_DRIVER"]).resolve()
    with tempfile.TemporaryDirectory(prefix="hirsel-upgrade-read-") as temp:
        root = Path(temp).resolve()
        cwd = root / "project"
        cwd.mkdir()
        (cwd / "hirsel.hcfg").write_text("poisoned project")
        home = root / "isolated-home"
        (home / ".config/hirsel").mkdir(parents=True)
        (home / ".config/hirsel/config.hcfg").write_text("poisoned user config")
        with serving(ReleaseProxy(make_tls_ca(root))) as proxy:
            def run(executable, *args, **env):
                env = {"HOME": str(home), "PATH": "/does-not-exist", "LC_ALL": "C",
                       "SSL_CERT_FILE": str(root / "ca.pem"), "HTTPS_PROXY": proxy.url, **env}
                return subprocess.run([str(executable), *args], cwd=cwd, env=env,
                                      input=b"", capture_output=True, timeout=30)
            initial = parse_response(run(source, "version", "--json"), 0, command="version")["result"]
            current, target = initial["version"], initial["target"]
            prefix = root / "quoted ' prefix"
            tree = make_install(source, prefix, current, target)
            # A relocated compiler authenticates its own LSP executable and both
            # source bundles. Copy them so no link points outside this prefix.
            shutil.copytree(source.parent / "toolchain/lsp", tree / "toolchain/lsp")
            driver = prefix / "bin/hirsel"
            zero_network_laws(run, proxy, driver, source)
            ownership_laws(run, driver, root, initial["compiler"], target, current, prefix, tree)
            proxy.take_requests([])
    print("upgrade read laws passed")


if __name__ == "__main__":
    main()
