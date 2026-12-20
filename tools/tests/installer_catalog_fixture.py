"""Synthetic Ed25519 release catalog builder and catalog/selection test suite."""

import base64
import hashlib
import http.client
import json
import os
import selectors
import socket
import ssl
import subprocess

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

from loopback_peer import owned_by


COMMIT = "0123456789abcdef0123456789abcdef01234567"
TARGET = "x86_64-unknown-linux-gnu"
ALT_TARGET = "aarch64-unknown-linux-gnu"


def pub_bytes(key: Ed25519PrivateKey) -> bytes:
    return key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)


def seal(domain: bytes, key: Ed25519PrivateKey, payload: bytes) -> bytes:
    pub = pub_bytes(key)
    sig = key.sign(domain + payload)
    return json.dumps({
        "key_id": hashlib.sha256(pub).hexdigest(),
        "payload": base64.b64encode(payload).decode(),
        "signature": base64.b64encode(sig).decode(),
    }).encode()


def make_keys(root: Ed25519PrivateKey, grants: list[dict], sequence: int = 1) -> bytes:
    payload = json.dumps({"schema": 2, "sequence": sequence, "keys": grants}).encode()
    return seal(b"hirsel.release.keys.v2\0", root, payload)


def make_host_row(tag: str, host: str, archive_sha: str, size: int, launcher_sha: str) -> dict:
    return {
        "host": host,
        "name": f"hirsel-{tag}-{host}.tar.gz",
        "size": size,
        "sha256": archive_sha,
        "targets": [host],
        "assets": [
            {"role": "launcher", "name": f"hirsel-launcher-{host}", "host": host, "sha256": launcher_sha},
        ],
    }


def make_record(
    signer: Ed25519PrivateKey,
    tag: str,
    hosts: list[dict],
    *,
    release_class: str = "stable",
    commit: str = COMMIT,
    published_at: int = 1766000000,
    schema: int = 3,
) -> tuple[bytes, str]:
    payload = json.dumps({
        "schema": schema,
        "tag": tag,
        "commit": commit,
        "class": release_class,
        "published_at": published_at,
        "sums_sha256": hashlib.sha256(b"sums").hexdigest(),
        "hosts": hosts,
    }).encode()
    return seal(b"hirsel.release.record.v2\0", signer, payload), hashlib.sha256(payload).hexdigest()


def make_pointer(
    signer: Ed25519PrivateKey,
    selector: str,
    tag: str,
    record_digest: str,
    *,
    sequence: int = 1,
    valid_from: int = 1766000000,
    expires: int = 1766100000,
) -> bytes:
    payload = json.dumps({
        "schema": 2,
        "sequence": sequence,
        "valid_from": valid_from,
        "expires": expires,
        "selector": selector,
        "tag": tag,
        "record_sha256": record_digest,
    }).encode()
    return seal(b"hirsel.release.pointer.v2\0", signer, payload)


def make_channels(*, stable=None, latest=None, pre=None) -> bytes:
    obj = {}
    if stable is not None:
        obj["stable"] = json.loads(stable)
    if latest is not None:
        obj["latest"] = json.loads(latest)
    if pre is not None:
        obj["pre"] = json.loads(pre)
    return json.dumps(obj).encode()


def build_synthetic_authority(archive_sha: str, size: int, launcher_sha: str):
    root = Ed25519PrivateKey.generate()
    rec_key = Ed25519PrivateKey.generate()
    ptr_key = Ed25519PrivateKey.generate()
    grants = [
        {"public_key": base64.b64encode(pub_bytes(rec_key)).decode(), "role": "record", "scope": "*"},
        {"public_key": base64.b64encode(pub_bytes(ptr_key)).decode(), "role": "pointer", "scope": "channel-and-series"},
    ]
    keys_env = make_keys(root, grants, sequence=1)
    row_x86 = make_host_row("v1.2.3", TARGET, archive_sha, size, launcher_sha)
    row_arm = make_host_row("v1.2.3", ALT_TARGET, hashlib.sha256(b"arm64").hexdigest(), size, launcher_sha)
    rec1, d1 = make_record(rec_key, "v1.2.3", [row_x86])
    rec2, d2 = make_record(rec_key, "v1.2.3", [row_x86, row_arm])
    rec_mod, d_mod = make_record(rec_key, "v1.2.3", [make_host_row("v1.2.3", TARGET, hashlib.sha256(b"other").hexdigest(), size, launcher_sha)])
    ptr_latest = make_pointer(ptr_key, "latest", "v1.2.3", d1, sequence=2)
    ptr_stable = make_pointer(ptr_key, "stable", "v1.2.3", d1, sequence=3)
    return {
        "root": root,
        "rec_key": rec_key,
        "ptr_key": ptr_key,
        "keys_env": keys_env,
        "rec1": (rec1, d1),
        "rec2": (rec2, d2),
        "rec_mod": (rec_mod, d_mod),
        "ptr_latest": ptr_latest,
        "ptr_stable": ptr_stable,
    }


def run_catalog_suite(install, driver, root, client):
    units = [("hirsel_install_statements", "catalog"),
             ("hirsel_install_catalog", "catalog"), ("hirsel_install_online", "catalog"),
             ("hirsel_install_catalog_laws", "main")]
    off_dir = root / "cat-off"
    off_dir.mkdir()
    off_bin = install.build(driver, off_dir, units, 'Dir("."), Stdout', "offline", client)
    work = root / "cat-local"
    cat = work / "catalog"
    (cat / "records").mkdir(parents=True)
    (cat / "tags").mkdir(parents=True)
    state = work / "state"
    state.mkdir()

    def run_off(args, expected, ok=False):
        r = install.offline(off_bin, work, *args)
        assert (r.returncode, r.stdout, r.stderr) == (0 if ok else 1, (expected + "\n").encode(), b""), r

    run_off(["unit"], "unit ok", ok=True)

    auth = build_synthetic_authority(install.SHA, len(install.BODY), install.LAUNCHER_SHA)
    (work / "root.pub").write_bytes(pub_bytes(auth["root"]))

    # Trust refusals: missing, forged signature, wrong root, replayed sequence, root-as-delegated, duplicate.
    run_off(["trust", "0"], "missing")
    bad_keys = json.loads(auth["keys_env"])
    sig_raw = bytearray(base64.b64decode(bad_keys["signature"]))
    sig_raw[0] ^= 1
    bad_keys["signature"] = base64.b64encode(bytes(sig_raw)).decode()
    (cat / "keys.json").write_text(json.dumps(bad_keys))
    run_off(["trust", "0"], "integrity invalid release signature")

    stranger = Ed25519PrivateKey.generate()
    (cat / "keys.json").write_bytes(make_keys(stranger, [], sequence=1))
    run_off(["trust", "0"], "integrity wrong signing key")

    dup_grant = {"public_key": base64.b64encode(pub_bytes(auth["rec_key"])).decode(), "role": "record", "scope": "*"}
    (cat / "keys.json").write_bytes(make_keys(auth["root"], [dup_grant, dup_grant], sequence=1))
    run_off(["trust", "0"], "integrity invalid or duplicate delegated key")

    root_grant = {"public_key": base64.b64encode(pub_bytes(auth["root"])).decode(), "role": "record", "scope": "*"}
    (cat / "keys.json").write_bytes(make_keys(auth["root"], [root_grant], sequence=1))
    run_off(["trust", "0"], "integrity invalid or duplicate delegated key")

    (cat / "keys.json").write_bytes(auth["keys_env"])
    run_off(["trust", "1"], "integrity stale or unsupported key authorization")
    run_off(["trust", "0"], "seq 1", ok=True)

    # Mirror catalog resolution: symlink refusal, oversize refusal, expired/replayed pointer, fallback & stable.
    rec1, d1 = auth["rec1"]
    rec2, d2 = auth["rec2"]
    rec_mod, d_mod = auth["rec_mod"]
    (cat / "records" / f"{d1}.json").write_bytes(rec1)
    (cat / "tags" / "v1.2.3.json").write_bytes(rec2)

    other_ch = cat / "other-channels.json"
    other_ch.write_bytes(make_channels(latest=auth["ptr_latest"]))
    (cat / "channels.json").symlink_to(other_ch.name)
    run_off(["mirror-bootstrap", "default", "1766050000", "0"], "filesystem")
    (cat / "channels.json").unlink()

    (cat / "channels.json").write_bytes(b" " * (3 * 131072 + 2048))
    run_off(["mirror-bootstrap", "default", "1766050000", "0"], "integrity statement exceeds its size limit")

    # Fallback default -> latest when stable is null.
    (cat / "channels.json").write_bytes(make_channels(latest=auth["ptr_latest"]))
    run_off(["mirror-bootstrap", "default", "1766050000", "0"], "v1.2.3 2 true", ok=True)
    # Expired pointer refused.
    run_off(["mirror-bootstrap", "default", "1766200000", "0"], "integrity pointer outside validity interval")
    # Replayed sequence refused.
    run_off(["mirror-bootstrap", "latest", "1766050000", "2"], "integrity replayed pointer sequence")
    # Stable takes precedence when present.
    (cat / "channels.json").write_bytes(make_channels(stable=auth["ptr_stable"], latest=auth["ptr_latest"]))
    run_off(["mirror-bootstrap", "default", "1766050000", "0"], "v1.2.3 3 true", ok=True)

    # same_release: identical digest, host append (both directions), replaced host refused, wrong tag refused.
    (state / f"record-{d1}.json").write_bytes(rec1)
    (state / f"record-{d1}.tag").write_text(json.dumps("v1.2.3"))
    (state / f"record-{d_mod}.json").write_bytes(rec_mod)
    (state / f"record-{d_mod}.tag").write_text(json.dumps("v1.2.3"))
    run_off(["same-release", "v1.2.3", d2], "same", ok=True)
    run_off(["same-release", "v1.2.3", d1], "same", ok=True)
    run_off(["same-release", "v1.2.3", d_mod], "different", ok=True)
    (state / f"record-{d1}.tag").write_text(json.dumps("v9.9.9"))
    run_off(["same-release", "v1.2.3", d1], "different", ok=True)
    print("catalog offline: Ed25519 trust, channels, pointer replay/expiry and same_release verified", flush=True)

    # Online HTTPS catalog transport.
    peer, roots = install.loopback(root)
    on_dir = root / "cat-on"
    on_dir.mkdir()
    digest = hashlib.sha256(roots).hexdigest()
    grants = f'''Dir("."), Stdout, Clock, Random, Tasks,
        Net(Connect(cidr: "127.0.0.1/32", first_port: 1024, last_port: 65535)),
        Net(Tls("127.0.0.1 1024-65535 Roots=sha256:{digest}"))'''
    on_bin = install.build(driver, on_dir, units, grants, "main", client)
    cwork = root / "cat-net"
    cwork.mkdir()
    (cwork / "ca.pem").write_bytes(roots)
    (cwork / "root.pub").write_bytes(pub_bytes(auth["root"]))

    with socket.create_server(("127.0.0.1", 0)) as first, socket.create_server(("127.0.0.1", 0)) as other:
        def run_net(args, script, expected, ok=False):
            trace = []
            env = {"HOME": str(cwork), "HIRSEL_HOME": str(cwork / "home")}
            with subprocess.Popen([on_bin, *args], cwd=cwork, env=env, stdout=subprocess.PIPE,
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
                                wanted, path, response = script[len(trace)]
                                assert listener is wanted, (args, path)
                                assert owned_by(child.pid, conn), "unexpected loopback peer"
                                with peer.wrap_socket(conn, server_side=True) as tls:
                                    with tls.makefile("rb") as stream:
                                        line = stream.readline()
                                        headers = http.client.parse_headers(stream)
                                    trace.append((line, list(headers.items())))
                                    assert line == f"GET {path} HTTP/1.1\r\n".encode(), trace
                                    assert headers.get_all("Authorization", []) == [], trace
                                    try:
                                        tls.sendall(response)
                                        tls.unwrap().close()
                                    except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
                                        pass
                out, err = child.communicate()
                assert (child.returncode, out, err) == (
                    0 if ok else 1, (expected + "\n").encode(), b""), (args, trace, expected, child.returncode, out, err)
                assert len(trace) == len(script), (args, trace)

        base = install.origin(first) + "/releases/v2"
        # HTTP base refused before any connection.
        run_net([base.replace("https:", "http:"), "tag", "v1.2.3"], [], "invalid")
        # Redirect refused with zero connection to other peer.
        run_net([base, "tag", "v1.2.3+build.1"],
                [(first, "/releases/v2/tags/v1.2.3%2Bbuild.1.json",
                  install.reply(302, b"", f"Location: {install.origin(other)}/x"))],
                "unavailable release mirror refused redirect")
        # 404 returns None cleanly.
        run_net([base, "tag", "v1.2.3+build.1"],
                [(first, "/releases/v2/tags/v1.2.3%2Bbuild.1.json", install.reply(404))],
                "none", ok=True)
        # Oversize statement refused.
        run_net([base, "tag", "v1.2.3"],
                [(first, "/releases/v2/tags/v1.2.3.json", install.reply(200, b"a" * (131072 + 1)))],
                "integrity body exceeds limit")
        # End-to-end signed HTTPS resolution (keys -> channels -> record), no Authorization header.
        ch_bytes = make_channels(stable=auth["ptr_stable"], latest=auth["ptr_latest"])
        run_net([base, "bootstrap", "1766050000"], [
            (first, "/releases/v2/keys.json", install.reply(200, auth["keys_env"])),
            (first, "/releases/v2/channels.json", install.reply(200, ch_bytes)),
            (first, f"/releases/v2/records/{d1}.json", install.reply(200, rec1)),
        ], f"v1.2.3 {install.SHA}", ok=True)
    print("catalog online: HTTPS-only, + encoded as %2B, redirect refused and signed resolution verified", flush=True)
