"""Run checked installer consumer laws with a development compiler and synthetic inputs."""

import argparse
import fcntl
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import selectors
import shutil
import socket
import ssl
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
from loopback_peer import owned_by


SOURCES = ROOT / "tools/self-hosting"
TAG = "v1.2.3"
TARGET = "x86_64-unknown-linux-gnu"
NAME = f"hirsel-{TAG}-{TARGET}.tar.gz"
LAUNCHER_NAME = f"hirsel-launcher-{TARGET}"
LAUNCHER_BODY = hashlib.shake_256(b"synthetic launcher image").digest(4096)
LAUNCHER_SHA = hashlib.sha256(LAUNCHER_BODY).hexdigest()


def build(driver, root, units, grants, entry="main", client=None):
    package = root / "consumer"
    package.mkdir()
    rows = []
    for stem, module in units:
        file = f"{stem}.hirsel"
        shutil.copyfile(SOURCES / file, package / file)
        rows.append(f'("{file}", "{module}")')
        if stem == "cli_generation":
            platform = "cli_generation_platform.hirsel"
            shutil.copyfile(ROOT / "tools/self-hosting" / platform, package / platform)
            rows.append(f'("{platform}", "{module}")')
    dependency = ""
    if client:
        (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["consumer", "net_client"])\n')
        shutil.copytree(client, root / "net_client", ignore=shutil.ignore_patterns("hirsel.lock"))
        dependency = """("client", Path(package: "hirsel.ai/network_client", major: 1,
                         path: "../net_client", authority: [Dir, Clock, Net, Random, Tasks, Secret])),"""
    (package / "hirsel.hcfg").write_text(f"""pkg_v1.Package(
    name: "local/install_consumer", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(rows)}],
    dependencies: [{dependency} ("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), function: Some("{entry}"), grants: Some([{grants}]))),
    build: Some(Build(root_limit: Some(134217728))),
)
""")
    binary = root / "install-consumer"
    compiler, flags = driver
    subprocess.run([compiler, "build", package, *flags, "-o", binary],
                   env=dict(os.environ, HIRSEL_HOME=str(root / "compiler-home")), check=True)
    return binary


def offline(binary, work, *args, env=None):
    trace = work.parent / "trace"
    cmd = ["bwrap", "--unshare-net", "--die-with-parent", "--clearenv", "--proc", "/proc",
           "--dev", "/dev", "--tmpfs", "/tmp", "--setenv", "HOME", "/tmp",
           "--setenv", "HIRSEL_HOME", "/work/home", "--bind", work, "/work", "--chdir", "/work",
           "--ro-bind", binary, "/install-consumer", "--ro-bind", "/usr/bin/strace", "/strace"]
    for path in ("/lib", "/lib64", "/usr/lib", "/etc/ld.so.cache"):
        if Path(path).exists():
            cmd.extend(["--ro-bind", path, path])
    for key, value in (env or {}).items():
        cmd.extend(["--setenv", key, value])
    trace.touch()
    cmd.extend(["--bind", trace, "/trace", "--", "/strace", "-qq", "-f",
                "-e", "trace=network,execve,execveat", "-o", "/trace", "/install-consumer", *args])
    run = subprocess.run(cmd, capture_output=True)
    lines = trace.read_text().splitlines()
    calls = [line for line in lines if re.search(r"execve(at)?\(", line)]
    assert len(calls) == 1 and 'execve("/install-consumer"' in calls[0], (calls, run.stderr)
    assert not any("AF_INET" in line or "connect(" in line for line in lines), lines
    return run


def retained(driver, root):
    binary = build(driver, root, [("cli_generation", "generation"), ("hirsel_install", "installer"),
                                  ("hirsel_install_retained_laws", "main")], 'Dir("."), Stdout')
    work = root / "empty"
    home = work / "home"
    home.mkdir(mode=0o700, parents=True)
    state = home / ".install"
    digest = hashlib.sha256(b"synthetic release bytes").hexdigest()
    lease = state / f"lease-{digest}"
    history = state / f"generation-{hashlib.sha256(TAG.encode()).hexdigest()}.json"
    folder = home / "toolchains" / TAG / TARGET / digest
    receipt = folder / "install-receipt.json"
    owner = "12" * 16

    def check(expected):
        run = offline(binary, work)
        assert (run.returncode, run.stdout, run.stderr) == (0, (expected + "\n").encode(), b""), run

    check("refused retained generation has no managed lease")
    state.mkdir(mode=0o700)
    folder.mkdir(parents=True)
    (state / "owner.json").write_text(json.dumps(dict(v=2, install_id=owner)))
    record = dict(tag=TAG, archive=digest, inventory="34"*32, record="56"*32, compiler_leases=True)
    history.write_text(json.dumps(record | dict(archive="ab"*32)))
    check("refused physical compiler differs from generation history")
    history.write_text(json.dumps(record))
    lease.touch(mode=0o400)
    fields = dict(v=1, product="hirsel", install_id=owner, method="standalone",
                  installed_by="hirsel toolchain", version=TAG[1:], target=TARGET,
                  archive_sha256=digest, prefix="/work/home",
                  path=dict(policy="no-modify", status="skipped"))
    receipt.write_text(json.dumps(fields | dict(install_id="ab"*16)))
    check("refused installer receipt does not bind this installation, generation and host")
    receipt.write_text(json.dumps(fields | dict(archive_sha256="ab"*32)))
    check("refused generation receipt differs from signed archive")
    receipt.write_text(json.dumps(fields))
    with lease.open("rb") as collector:
        fcntl.flock(collector, fcntl.LOCK_EX | fcntl.LOCK_NB)
        check("busy")
    check("retained")
    print("retained generation: 5 refusals and managed reuse, no network or child exec", flush=True)


BODY = hashlib.shake_256(b"synthetic release archive").digest(151237)
SHA = hashlib.sha256(BODY).hexdigest()
CUT = 72961
PREFIX = BODY[:CUT]
TAIL = BODY[CUT:]


def download_binary(driver, root, client, roots=None):
    grants = 'Dir("."), Stdout'
    if roots is not None:
        digest = hashlib.sha256(roots).hexdigest()
        grants += f''', Clock, Random, Tasks,
        Net(Connect(cidr: "127.0.0.1/32", first_port: 1024, last_port: 65535)),
        Net(Tls("127.0.0.1 1024-65535 Roots=sha256:{digest}"))'''
    return build(driver, root, [("cli_generation", "generation"), ("hirsel_install", "installer"),
                                ("hirsel_install_download", "installer"),
                                ("hirsel_install_download_laws", "main")], grants,
                 "offline" if roots is None else "main", client)


def directory(driver, root, client):
    binary = download_binary(driver, root, client)
    for label, content, expected in (
        ("short", BODY[:-1], "integrity length differs from signed size"),
        ("long", BODY + b"!", "integrity length differs from signed size"),
        ("changed", bytes([BODY[0] ^ 1]) + BODY[1:], "integrity archive checksum or size mismatch"),
        ("complete", BODY, "accepted"),
    ):
        cold = root / label
        cold.mkdir()
        (cold / "independent").write_bytes(content)
        run = offline(binary, cold, "supplied", "independent", str(len(BODY)), SHA)
        success = expected == "accepted"
        assert (run.returncode, run.stdout, run.stderr) == (
            0 if success else 1, (expected + "\n").encode(), b""), run
        assert not (cold / "home").exists()
        if success:
            assert (cold / "staging").read_bytes() == BODY
    print("supplied archive: 3 refusals and exact staging without an installation", flush=True)

    work = root / "cold"
    mirror = work / "mirror"
    mirror.mkdir(parents=True)
    asset = mirror / NAME
    partial = work / "partial"

    def check(expected):
        partial.write_bytes(b"stale")
        run = offline(binary, work, "directory", "file:///mirror", str(len(BODY)), SHA)
        success = expected == "accepted"
        assert (run.returncode, run.stdout, run.stderr) == (
            0 if success else 1, (expected + "\n").encode(), b""), run
        if success:
            assert partial.read_bytes() == BODY

    check("missing")
    good = mirror / "other"
    good.write_bytes(BODY)
    asset.symlink_to(good.name)
    check("filesystem")
    asset.unlink()
    for corrupt in (BODY[:-1], BODY + b"!"):
        asset.write_bytes(corrupt)
        check("integrity length differs from signed size")
    asset.write_bytes(bytes([BODY[0] ^ 1]) + BODY[1:])
    check("integrity checksum mismatch")
    asset.write_bytes(BODY)
    check("accepted")
    print("directory mirror: 5 refusals and exact restart, no network or child exec", flush=True)

    lwork = root / "launcher-local"
    lmirror = lwork / "mirror"
    lmirror.mkdir(parents=True)
    lasset = lmirror / LAUNCHER_NAME

    def check_launcher(args, expected):
        out = lwork / "launcher.out"
        if out.exists():
            out.unlink()
        run = offline(binary, lwork, *args)
        success = expected == "accepted"
        assert (run.returncode, run.stdout, run.stderr) == (
            0 if success else 1, (expected + "\n").encode(), b""), run
        if success:
            assert out.read_bytes() == LAUNCHER_BODY
        else:
            assert not out.exists()

    check_launcher(["launcher-offline", LAUNCHER_SHA], "missing")
    check_launcher(["launcher-dir", "file:///mirror", LAUNCHER_SHA], "missing")
    other_bin = lmirror / "other"
    other_bin.write_bytes(LAUNCHER_BODY)
    lasset.symlink_to(other_bin.name)
    check_launcher(["launcher-dir", "file:///mirror", LAUNCHER_SHA], "filesystem")
    lasset.unlink()
    lasset.write_bytes(bytes([LAUNCHER_BODY[0] ^ 1]) + LAUNCHER_BODY[1:])
    check_launcher(["launcher-dir", "file:///mirror", LAUNCHER_SHA], "integrity launcher checksum mismatch")
    lasset.write_bytes(LAUNCHER_BODY)
    check_launcher(["launcher-dir", "file:///mirror", LAUNCHER_SHA], "accepted")
    print("launcher image local: offline refusal, symlink/digest refusals and verified directory read", flush=True)

    ework = root / "export-admit"
    ework.mkdir()
    (ework / "verified").write_bytes(BODY)
    (ework / "corrupt").write_bytes(bytes([BODY[0] ^ 1]) + BODY[1:])
    (ework / "taken").write_bytes(b"existing")
    for args, expected in (
        (["export", "verified", str(len(BODY)), SHA, "taken"], "invalid"),
        (["export", "corrupt", str(len(BODY)), SHA, "exported.tar.gz"], "integrity archive checksum or size mismatch"),
        (["export", "verified", str(len(BODY)), SHA, "exported.tar.gz"], "accepted"),
    ):
        run = offline(binary, ework, *args)
        success = expected == "accepted"
        assert (run.returncode, run.stdout, run.stderr) == (
            0 if success else 1, (expected + "\n").encode(), b""), run
    assert (ework / "taken").read_bytes() == b"existing"
    assert (ework / "exported.tar.gz").read_bytes() == BODY

    # Admission pre-checks, store cache reuse, offline refusal and supplied+export.
    awork = root / "admit-local"
    awork.mkdir()
    (awork / "taken").write_bytes(b"keep")
    bad_sha = hashlib.sha256(b"wrong").hexdigest()
    for args, expected in (
        (["admit-local", "offline", str(len(BODY)), SHA, bad_sha, "-"],
         "integrity signed archive differs from required checksum"),
        (["admit-local", "offline", str(len(BODY)), SHA, "-", "taken"], "invalid"),
        (["admit-local", "offline", str(len(BODY)), SHA, "-", "-"], "missing"),
    ):
        run = offline(binary, awork, *args)
        assert (run.returncode, run.stdout, run.stderr) == (1, (expected + "\n").encode(), b""), run
    assert (awork / "taken").read_bytes() == b"keep"

    (awork / "archives").mkdir()
    (awork / "archives" / SHA).write_bytes(bytes([BODY[0] ^ 1]) + BODY[1:])
    run = offline(binary, awork, "admit-local", "offline", str(len(BODY)), SHA, "-", "-")
    assert (run.returncode, run.stdout, run.stderr) == (
        1, b"integrity archive checksum or size mismatch\n", b""), run
    (awork / "archives" / SHA).write_bytes(BODY)
    run = offline(binary, awork, "admit-local", "offline", str(len(BODY)), SHA, SHA, "from-cache.tar.gz")
    assert (run.returncode, run.stdout, run.stderr) == (0, b"store\n", b""), run
    assert (awork / "from-cache.tar.gz").read_bytes() == BODY

    (awork / "independent").write_bytes(BODY)
    (awork / "partial").unlink()
    run = offline(binary, awork, "admit-local", "supplied", str(len(BODY)), SHA, SHA, "from-supplied.tar.gz")
    assert (run.returncode, run.stdout, run.stderr) == (0, b"archive\n", b""), run
    assert (awork / "from-supplied.tar.gz").read_bytes() == BODY
    print("export & admit local: non-clobber export, checksum guard, store reuse and supplied export", flush=True)


def tls_peer(root):
    peer = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    peer.set_alpn_protocols(["http/1.1"])
    peer.load_cert_chain(root / "peer.pem", root / "peer.key")
    return peer


def make_certificate(root):
    key, cert = root / "peer.key", root / "peer.pem"
    subprocess.run(["openssl", "req", "-new", "-x509", "-nodes", "-days", "1",
                    "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                    "-subj", "/CN=loopback", "-addext", "subjectAltName=IP:127.0.0.1",
                    "-addext", "basicConstraints=critical,CA:FALSE",
                    "-addext", "extendedKeyUsage=serverAuth",
                    "-keyout", key, "-out", cert], check=True, capture_output=True)
    return cert.read_bytes()


def loopback(root):
    roots = make_certificate(root)
    return tls_peer(root), roots


def reply(status, body=b"", *headers, length=True):
    fields = [f"HTTP/1.1 {status} Fixture", "Connection: close", *headers]
    if length:
        fields.append(f"Content-Length: {len(body)}")
    return ("\r\n".join(fields) + "\r\n\r\n").encode() + body


def chunks(content, end=b"0\r\n\r\n"):
    return f"{len(content):x}\r\n".encode() + content + b"\r\n" + end


def exchange(binary, work, peer, listeners, args, script, expected):
    trace = []
    env = {"HOME": str(work), "HIRSEL_HOME": str(work / "home")}
    with subprocess.Popen([binary, *args], cwd=work, env=env, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE) as child, selectors.DefaultSelector() as events:
        with os.fdopen(os.pidfd_open(child.pid), "rb") as done:
            events.register(done, selectors.EVENT_READ)
            for listener in listeners:
                events.register(listener, selectors.EVENT_READ)
            while True:
                ready = [key.fileobj for key, _ in events.select()]
                if ready == [done]:
                    break
                for listener in ready:
                    if listener is done:
                        continue
                    conn, _ = listener.accept()
                    with conn:
                        assert len(trace) < len(script), ("unexpected connection", args, trace)
                        wanted, path, bearer, byte_range, response = script[len(trace)]
                        assert listener is wanted, (args, path)
                        if path is None and response == b"":
                            # TLS-3 checks the grant on an already connected socket.
                            assert conn.recv(1) == b"", "ungranted TLS handshake"
                            trace.append("no handshake")
                            continue
                        assert owned_by(child.pid, conn), "unexpected loopback peer"
                        try:
                            tls = peer.wrap_socket(conn, server_side=True)
                        except ssl.SSLError:
                            assert response is None
                            trace.append("refused TLS")
                            continue
                        with tls:
                            assert response is not None, "accepted an untrusted TLS peer"
                            with tls.makefile("rb") as stream:
                                line = stream.readline()
                                headers = http.client.parse_headers(stream)
                            trace.append((line, list(headers.items())))
                            assert line == f"GET {path} HTTP/1.1\r\n".encode(), trace
                            assert headers.get_all("Host") == [f"127.0.0.1:{wanted.getsockname()[1]}"], trace
                            assert headers.get_all("Authorization", []) == (
                                ["Bearer pencil"] if bearer else []), trace
                            assert headers.get_all("Range", []) == (
                                [f"bytes={byte_range}-"] if byte_range else []), trace
                            assert headers.get_all("Accept-Encoding") == ["identity"], trace
                            try:
                                tls.sendall(response)
                                tls.unwrap().close()
                            except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
                                pass  # A refused head can close the connection before the body.
        out, err = child.communicate()
        success = expected in ("accepted", "received", "store", "archive", "downloaded")
        assert (child.returncode, out, err) == (
            0 if success else 1, (expected + "\n").encode(), b""), (args, trace, expected, child.returncode, out, err)
        assert len(trace) == len(script), (args, trace)


def online(driver, root, client, test):
    roots = make_certificate(root)
    binary = download_binary(driver, root, client, roots)
    work = root / "isolated"
    work.mkdir()
    if test is redirects:
        url = f"https://github.com/hirsel-lang/hirsel/releases/download/{TAG}/{NAME}"
        result = offline(binary, work, "published", url, str(len(BODY)), SHA)
        assert (result.returncode, result.stdout, result.stderr) == (0, b"published\n", b""), result
        print("published: exact GitHub archive and redirect query, no network or child exec", flush=True)
    if test is mirror:
        (root / "stranger").mkdir()
        make_certificate(root / "stranger")
    (work / "ca.pem").write_bytes(roots)
    # Keep both the TLS listeners and the socket ownership table private to this
    # fixture. No other host job can race the expected child on either port.
    cmd = ["bwrap", "--unshare-net", "--die-with-parent", "--clearenv", "--proc", "/proc",
           "--dev", "/dev", "--tmpfs", "/tmp", "--ro-bind", "/usr", "/usr",
           "--ro-bind", __file__, "/tools/tests/installer_download.py",
           "--ro-bind", ROOT / "tools/loopback_peer.py", "/tools/loopback_peer.py",
           "--ro-bind", root, "/case", "--bind", work, "/case/isolated", "--chdir", "/tools/tests"]
    for path in ("/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(path).exists():
            cmd.extend(["--ro-bind", path, path])
    subprocess.run([*cmd, "--", "/usr/bin/python3", "-B", "-c",
                    "import installer_download as f, sys\nf.run_peers(sys.argv[1])", test.__name__],
                   check=True)


def run_peers(case):
    test = {"mirror": mirror, "redirects": redirects}[case]
    root = Path("/case")
    binary, work = root / "install-consumer", root / "isolated"
    peer, roots = tls_peer(root), (work / "ca.pem").read_bytes()
    with socket.create_server(("127.0.0.1", 0)) as first, socket.create_server(("127.0.0.1", 0)) as other:
        def run(args, script, expected):
            exchange(binary, work, peer, (first, other), args, script, expected)

        partial = work / "partial"
        if test is mirror:
            stranger = tls_peer(root / "stranger")
            ungranted = (root / "stranger/peer.pem").read_bytes()
            partial.write_bytes(PREFIX)
            args = ["mirror", origin(first), str(len(BODY)), SHA, f"{origin(first)}/{TAG}/{NAME}"]
            (work / "ca.pem").write_bytes(ungranted)
            run(args, [(first, None, False, None, b"")], "unavailable release route refused")
            assert partial.read_bytes() == PREFIX
            (work / "ca.pem").write_bytes(roots)
            exchange(binary, work, stranger, (first, other), args,
                     [(first, None, False, None, None)],
                     "unavailable TLS verification or handshake failed")
            assert partial.read_bytes() == PREFIX
        test(run, partial, first, other)


def origin(site):
    return f"https://127.0.0.1:{site.getsockname()[1]}"


def redirects(run, partial, first, other):
    url = origin(first) + "/start"

    def check(expected, links):
        script = [(site, path, i == 0, None, response)
                  for i, (site, path, response) in enumerate(links)]
        run(["request", url, url], script, expected)

    run(["request", url.replace("https:", "http:"), url], [], "invalid")
    refused = "unavailable release route refused"
    run(["request", url, origin(other) + "/start"], [], refused)
    run(["request", url, url + "-stale"], [], refused)
    for site in first, other:
        check(refused, [(first, "/start", reply(302, b"", f"Location: {origin(site)}/denied"))])
    check("unavailable refused redirect outside HTTPS", [
        (first, "/start", reply(308, b"", f"Location: http://127.0.0.1:{other.getsockname()[1]}/end"))])
    check("unavailable invalid redirect", [
        (first, "/start", reply(302, b"", "Location: /one", "Location: /two"))])
    chain = [(first, "/start", reply(301, b"", "Location: /one")),
             (first, "/one", reply(302, b"", f"Location: {origin(other)}/two")),
             (other, "/two", reply(303, b"", "Location: three")),
             (other, "/three", reply(307, b"", "Location: /four")),
             (other, "/four", reply(308, b"", "Location: /five"))]
    check("unavailable exceeded five redirects",
          chain + [(other, "/five", reply(302, b"", "Location: /six"))])
    check("received", chain + [(other, "/five", reply(200, b"received"))])
    print("redirects: HTTPS only, five hops, credentials restricted to the initial request", flush=True)


def mirror(run, partial, first, other):
    url = origin(first) + "/mirror/"
    path = f"/mirror/{TAG}/{NAME}"
    size = len(BODY)
    interval = f"Content-Range: bytes {CUT}-{size-1}/{size}"
    invalid = "integrity invalid partial response"
    chunked = "Transfer-Encoding: chunked"

    def check(response, expected, before=PREFIX, *, base=url, authority=origin(first) + path, unchanged=True):
        if before is None:
            before = partial.read_bytes()
        else:
            partial.write_bytes(before)
        inode = partial.stat().st_ino
        script = [] if response is None else [(first, path, False, len(before), response)]
        run(["mirror", base, str(size), SHA, authority], script, expected)
        assert not partial.with_name("replacement").exists()
        if expected == "accepted":
            assert partial.read_bytes() == BODY
            restarted = bool(before) and response.startswith(b"HTTP/1.1 200 ")
            assert (partial.stat().st_ino != inode) == restarted
        elif unchanged:
            assert partial.read_bytes() == before and partial.stat().st_ino == inode
        else:
            assert partial.stat().st_size <= size

    for wrong in (origin(other) + path, origin(first) + path + ".stale"):
        check(None, "unavailable release route refused", authority=wrong)
    check(None, "invalid", base=url.replace("https:", "http:"))
    check(None, "invalid", base=url + "%2e%2e/")
    check(reply(302, b"", f"Location: {origin(other)}/asset"), "unavailable release mirror refused redirect")
    check(reply(404), "missing")
    check(reply(416), "unavailable HTTP 416")
    for fields in ((), (interval, interval),
                   (f"Content-Range: bytes {CUT-1}-{size-1}/{size}",),
                   (f"Content-Range: bytes {CUT}-{size-2}/{size}",),
                   (f"Content-Range: bytes {CUT}-{size-1}/{size+1}",),
                   (interval, "Content-Type: Multipart/ByteRanges; boundary=q")):
        check(reply(206, TAIL, *fields), invalid)
    check(reply(206, TAIL, interval, length=False), invalid)
    check(reply(206, TAIL[:-1], interval), invalid)
    check(reply(206, chunks(TAIL), interval, chunked, length=False), invalid)
    check(reply(206, BODY, f"Content-Range: bytes 0-{size-1}/{size}"), invalid, b"")
    check(reply(200, BODY, interval), "integrity unexpected Content-Range")
    check(reply(200, BODY, "Content-Encoding: gzip"), "integrity unexpected content encoding")
    check(reply(200, BODY[:-1]), "integrity length differs from signed size")
    check(reply(200, BODY + b"!"), "integrity body exceeds limit")
    print("mirror: refused wrong origins, status, range, encoding and length before writing", flush=True)

    def streamed(response, expected, before=PREFIX):
        check(response, expected, before, unchanged=False)

    stale = bytes([PREFIX[0] ^ 1]) + PREFIX[1:]
    resume = reply(206, TAIL, interval)
    streamed(resume, "integrity checksum mismatch", stale)
    streamed(reply(206, TAIL[:-1] + bytes([TAIL[-1] ^ 1]), interval), "integrity checksum mismatch")
    interrupted = "interrupted integrity truncated body"
    streamed(reply(206, TAIL[:-1], interval, f"Content-Length: {len(TAIL)}", length=False), interrupted)
    assert partial.read_bytes() == BODY[:-1]
    check(reply(206, BODY[-1:], f"Content-Range: bytes {size-1}-{size-1}/{size}"), "accepted", None)
    streamed(reply(200, chunks(BODY[:-1]), chunked, length=False), interrupted)
    assert partial.read_bytes() == BODY[:-1]
    streamed(reply(200, chunks(BODY, b""), chunked, length=False), interrupted)
    assert partial.read_bytes() == BODY
    streamed(reply(200, chunks(PREFIX, b"Z\r\n"), chunked, length=False), "integrity invalid body framing", stale)
    assert partial.read_bytes() == PREFIX
    streamed(reply(200, chunks(BODY, b"1\r\n!\r\n0\r\n\r\n"), chunked, length=False),
             "integrity body exceeds limit")
    check(reply(200, BODY), "accepted", b"")
    check(reply(200, BODY), "accepted", stale)
    check(reply(200, chunks(BODY), chunked, length=False), "accepted")
    check(resume, "accepted")
    print("mirror: complete digest, framing and EOF, exact 200 restart and 206 resume", flush=True)

    # Online launcher image and admitted download+export checks.
    lpath = f"/mirror/{TAG}/{LAUNCHER_NAME}"
    lauth = origin(first) + lpath
    lout = partial.with_name("launcher.out")
    if lout.exists():
        lout.unlink()
    run(["launcher-mirror", url, LAUNCHER_SHA, origin(other) + lpath], [],
        "unavailable release route refused")
    run(["launcher-mirror", url, LAUNCHER_SHA, lauth],
        [(first, lpath, False, None, reply(302, b"", f"Location: {origin(other)}/bin"))],
        "unavailable release mirror refused redirect")
    run(["launcher-mirror", url, LAUNCHER_SHA, lauth],
        [(first, lpath, False, None, reply(200, bytes([LAUNCHER_BODY[0] ^ 1]) + LAUNCHER_BODY[1:]))],
        "integrity launcher checksum mismatch")
    assert not lout.exists()
    run(["launcher-mirror", url, LAUNCHER_SHA, lauth],
        [(first, lpath, False, None, reply(200, LAUNCHER_BODY))],
        "accepted")
    assert lout.read_bytes() == LAUNCHER_BODY

    taken = partial.with_name("taken-export")
    taken.write_bytes(b"untouched")
    partial.write_bytes(PREFIX)
    bad_sha = hashlib.sha256(b"wrong").hexdigest()
    run(["admit-mirror", url, str(size), SHA, origin(first) + path, bad_sha, "-"], [],
        "integrity signed archive differs from required checksum")
    run(["admit-mirror", url, str(size), SHA, origin(first) + path, "-", "taken-export"], [],
        "invalid")
    assert taken.read_bytes() == b"untouched"
    exported = partial.with_name("admitted.tar.gz")
    if exported.exists():
        exported.unlink()
    run(["admit-mirror", url, str(size), SHA, origin(first) + path, SHA, "admitted.tar.gz"],
        [(first, path, False, CUT, resume)],
        "downloaded")
    assert exported.read_bytes() == BODY
    print("mirror launcher & admit: refused redirect/digest/checksum/clobber and exported resumed archive", flush=True)


def snappy_literal(data: bytes) -> bytes:
    out = bytearray()
    n = len(data)
    while True:
        b = n & 0x7F
        n >>= 7
        out.append(b | (0x80 if n else 0))
        if not n:
            break
    assert 0 < len(data) <= 60
    out.append((len(data) - 1) << 2)
    out.extend(data)
    return bytes(out)


def provenance(driver, root, client):
    units = [("hirsel_install_provenance", "provenance"),
             ("hirsel_install_provenance_laws", "main")]
    off_dir = root / "prov-off"
    off_dir.mkdir()
    off_bin = build(driver, off_dir, units, 'Dir("."), Stdout', "offline", client)
    work = root / "prov-local"
    work.mkdir()
    run = offline(off_bin, work, "unit")
    assert (run.returncode, run.stdout, run.stderr) == (0, b"unit ok\n", b""), run

    commit = "0123456789abcdef0123456789abcdef01234567"
    att = work / f"{NAME}.attestation.json"

    def check_local(expected):
        r = offline(off_bin, work, "local", NAME, SHA, commit)
        ok = expected == "accepted"
        assert (r.returncode, r.stdout, r.stderr) == (0 if ok else 1, (expected + "\n").encode(), b""), r

    check_local("integrity no accepted build attestation")
    real = work / "real.json"
    real.write_text(json.dumps(dict(sha256=SHA, commit=commit)))
    att.symlink_to(real.name)
    check_local("integrity no accepted build attestation")
    att.unlink()
    att.write_text(json.dumps(dict(sha256=hashlib.sha256(b"other").hexdigest(), commit=commit)))
    check_local("integrity no accepted build attestation")
    att.write_text(json.dumps(dict(sha256=SHA, commit="f" * 40)))
    check_local("integrity no accepted build attestation")
    att.write_text(json.dumps(dict(sha256=SHA, commit=commit, extra=1)))
    check_local("integrity no accepted build attestation")
    att.write_text(json.dumps(dict(sha256=SHA, commit=commit)))
    check_local("accepted")
    print("provenance offline: snappy vectors, workflow rules and local attestations verified", flush=True)

    peer, roots = loopback(root)
    on_dir = root / "prov-on"
    on_dir.mkdir()
    digest = hashlib.sha256(roots).hexdigest()
    grants = f'''Dir("."), Stdout, Clock, Random, Tasks,
        Net(Connect(cidr: "127.0.0.1/32", first_port: 1024, last_port: 65535)),
        Net(Tls("127.0.0.1 1024-65535 Roots=sha256:{digest}"))'''
    on_bin = build(driver, on_dir, units, grants, "main", client)
    pwork = root / "prov-net"
    pwork.mkdir()
    (pwork / "ca.pem").write_bytes(roots)

    list_path = f"/repos/hirsel-lang/hirsel/attestations/sha256:{SHA}"
    with socket.create_server(("127.0.0.1", 0)) as first, socket.create_server(("127.0.0.1", 0)) as other:
        def run_net(args, script, expected, ok=False):
            trace = []
            env = {"HOME": str(pwork), "HIRSEL_HOME": str(pwork / "home")}
            with subprocess.Popen([on_bin, *args], cwd=pwork, env=env, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE) as child, selectors.DefaultSelector() as events:
                with os.fdopen(os.pidfd_open(child.pid), "rb") as done:
                    events.register(done, selectors.EVENT_READ)
                    for listener in (first, other):
                        events.register(listener, selectors.EVENT_READ)
                    while True:
                        ready = [key.fileobj for key, _ in events.select()]
                        if ready == [done]:
                            break
                        for listener in ready:
                            if listener is done:
                                continue
                            conn, _ = listener.accept()
                            with conn:
                                assert len(trace) < len(script), ("unexpected connection", args, trace)
                                wanted, path, bearer, response = script[len(trace)]
                                assert listener is wanted, (args, path)
                                assert owned_by(child.pid, conn), "unexpected loopback peer"
                                with peer.wrap_socket(conn, server_side=True) as tls:
                                    with tls.makefile("rb") as stream:
                                        line = stream.readline()
                                        headers = http.client.parse_headers(stream)
                                    trace.append((line, list(headers.items())))
                                    assert line == f"GET {path} HTTP/1.1\r\n".encode(), trace
                                    assert headers.get_all("Authorization", []) == (
                                        ["Bearer pencil"] if bearer else []), trace
                                    tls.sendall(response)
                                    try:
                                        tls.unwrap().close()
                                    except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
                                        pass
                out, err = child.communicate()
                assert (child.returncode, out, err) == (
                    0 if ok else 1, (expected + "\n").encode(), b""), (args, trace, expected, child.returncode, out, err)
                assert len(trace) == len(script), (args, trace)

        # Canary and cleartext HTTP fail with zero network connections.
        run_net([origin(first), "v0.5.0-canary.20261218000000.g1234567", SHA], [],
                "integrity canary releases carry none")
        run_net([origin(first).replace("https:", "http:"), TAG, SHA], [], "invalid")
        # 404, empty list, malformed JSON.
        run_net([origin(first), TAG, SHA], [(first, list_path, True, reply(404))],
                "integrity GitHub lists none for its digest")
        run_net([origin(first), TAG, SHA],
                [(first, list_path, True, reply(200, b'{"attestations":[]}'))],
                "integrity GitHub lists none for its digest")
        run_net([origin(first), TAG, SHA],
                [(first, list_path, True, reply(200, b'not-json'))],
                "integrity GitHub returned an unreadable attestation")
        # Redirect from list drops bearer and accepts inline bundle.
        inline_page = b'{"attestations":[{"bundle":{"ok":1}}]}'
        run_net([origin(first), TAG, SHA], [
            (first, list_path, True, reply(302, b"", f"Location: {origin(other)}/page")),
            (other, "/page", False, reply(200, inline_page)),
        ], '{"ok":1}', ok=True)
        # Cleartext bundle_url refused with zero request to bundle host.
        http_bundle = json.dumps({"attestations": [{"bundle_url": f"http://127.0.0.1:{other.getsockname()[1]}/b"}]}).encode()
        run_net([origin(first), TAG, SHA], [(first, list_path, True, reply(200, http_bundle))], "invalid")
        # HTTPS bundle_url receives NO Authorization header; corrupt Snappy and non-JSON refused.
        https_bundle = json.dumps({"attestations": [{"bundle_url": f"{origin(other)}/bundle.snappy"}]}).encode()
        run_net([origin(first), TAG, SHA], [
            (first, list_path, True, reply(200, https_bundle)),
            (other, "/bundle.snappy", False, reply(200, b"\x80")),
        ], "integrity GitHub returned an unreadable attestation")
        run_net([origin(first), TAG, SHA], [
            (first, list_path, True, reply(200, https_bundle)),
            (other, "/bundle.snappy", False, reply(200, snappy_literal(b"not-json"))),
        ], "integrity GitHub returned an unreadable attestation")
        # Valid Snappy bundle fetched without credentials, decoded and returned.
        bundle_json = b'{"mediaType":"application/vnd.dev.sigstore.bundle+json"}'
        run_net([origin(first), TAG, SHA], [
            (first, list_path, True, reply(200, https_bundle)),
            (other, "/bundle.snappy", False, reply(200, snappy_literal(bundle_json))),
        ], bundle_json.decode(), ok=True)
    print("provenance online: bearer confined to list, HTTPS-only, snappy decoded and verified", flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("driver", type=Path)
    parser.add_argument("case", choices=["retained", "directory", "redirects", "mirror", "provenance", "catalog", "worker"])
    parser.add_argument("--runtime", type=Path, help="LLVM diagnostic runtime for source core and std")
    parser.add_argument("--network-client", type=Path, default=ROOT / "core/net_client")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(dir="/tmp") as tmp:
        flags = ["--backend", "cranelift"]
        if args.runtime:
            flags = ["--backend", "llvm", "--runtime", args.runtime.resolve(strict=True),
                     "--libraries", ROOT / "core", "--source-core", "--source-std"]
        driver = args.driver.resolve(strict=True), flags
        if args.case == "retained":
            retained(driver, Path(tmp))
        elif args.case == "directory":
            directory(driver, Path(tmp), args.network_client)
        elif args.case == "provenance":
            provenance(driver, Path(tmp), args.network_client)
        elif args.case == "catalog":
            import installer_catalog_fixture as catalog_fixture
            catalog_fixture.run_catalog_suite(sys.modules[__name__], driver, Path(tmp), args.network_client)
        elif args.case == "worker":
            import installer_worker_fixture as worker_fixture
            worker_fixture.run_worker_suite(sys.modules[__name__], driver, Path(tmp), args.network_client)
        else:
            online(driver, Path(tmp), args.network_client, {"redirects": redirects, "mirror": mirror}[args.case])
