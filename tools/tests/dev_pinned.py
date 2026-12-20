"""Run with a complete native toolchain prefix, including code_publish and local_bucket."""

import base64
import hashlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import socket
from string import Template
import struct
import subprocess
import sys
import tempfile
from urllib.parse import urlsplit



# Hirsel WebSocket session frames: just enough to call one entry and read its outcome.
def ws_send_binary(sock: socket.socket, payload: bytes):
    mask = os.urandom(4)
    n = len(payload)
    hdr = bytearray([0x82])
    if n <= 125:
        hdr.append(0x80 | n)
    elif n <= 65535:
        hdr.append(0x80 | 126)
        hdr.extend(struct.pack(">H", n))
    else:
        hdr.append(0x80 | 127)
        hdr.extend(struct.pack(">Q", n))
    hdr.extend(mask)
    masked = bytes(b ^ mask[i & 3] for i, b in enumerate(payload))
    sock.sendall(bytes(hdr) + masked)


def recv_exact(sock: socket.socket, n: int) -> bytes:
    out = bytearray()
    while len(out) < n:
        chunk = sock.recv(n - len(out))
        if not chunk:
            raise RuntimeError("WS EOF")
        out.extend(chunk)
    return bytes(out)


def ws_recv_binary(sock: socket.socket) -> bytes:
    while True:
        h = recv_exact(sock, 2)
        op = h[0] & 0x0F
        ln = h[1] & 0x7F
        if ln == 126:
            ln = struct.unpack(">H", recv_exact(sock, 2))[0]
        elif ln == 127:
            ln = struct.unpack(">Q", recv_exact(sock, 8))[0]
        body = recv_exact(sock, ln) if ln else b""
        if op == 2:
            return body
        if op == 9:
            ws_send_binary(sock, body)
        elif op == 8:
            raise RuntimeError(f"WS closed: {body!r}")


def enc_hello(manifest: dict, item_sizes: list[int]) -> bytes:
    # Frame::Hello includes the entry's recovery mode and the initial call demand.
    out = bytearray(struct.pack("<II", 0, len(manifest["entries"])))
    for e in manifest["entries"]:
        ident = bytes(e["identity"])
        out.extend(struct.pack("<I", len(ident)))
        out.extend(ident)
        out.extend(struct.pack("<QQ", int(e["args_fp"]), int(e["result_fp"])))
        recovery = e["recovery"]
        out.extend(struct.pack("<I", 0) if recovery is None else
                   struct.pack("<II", 1, {"recovered": 0, "unrecovered": 1}[recovery]))
    out.extend(struct.pack("<IQIII", len(item_sizes), sum(item_sizes), item_sizes[0], 0, 0xFFFFFFFF))
    return bytes(out)


def enc_call(stream_t: int, stream_n: int, p: int, want: int, deadline_ms: int, args: bytes) -> bytes:
    return (
        struct.pack("<IIIIQQQIII", 1, 1, 0, len(args), stream_t, stream_n, p, want, deadline_ms, len(args))
        + args + struct.pack("<II", 0, 0)
    )


def parse_welcome_now_ms(payload: bytes) -> int:
    # Frame::Welcome (tag 4): caller, epoch, grant, frame limit, budget,
    # digest Bytes, target String, n_place u64, now_ms u64, retention_ms u64
    off = 0
    (tag,) = struct.unpack_from("<I", payload, off)
    assert tag == 4, f"expected Welcome tag 4, got {tag}"
    off += 4
    off += 1  # caller.issuer
    (subj_len,) = struct.unpack_from("<I", payload, off)
    off += 4 + subj_len
    off += struct.calcsize("<QQQIQIQ")  # epoch, grant (QQIQ), frame limit, budget
    (dig_len,) = struct.unpack_from("<I", payload, off)
    off += 4 + dig_len
    (tgt_len,) = struct.unpack_from("<I", payload, off)
    off += 4 + tgt_len
    off += 8  # n_place
    (now_ms,) = struct.unpack_from("<Q", payload, off)
    return now_ms


def extract_first_outcome_from_batch(payload: bytes) -> bytes:
    # Frame::Batch (tag 6): version u64, serving node, age_ms, groups list<Group>, outcomes list<Done>, local list<LocalDone>
    off = 0
    tag, version, by, age_ms, n_groups = struct.unpack_from("<IQIQI", payload, off)
    assert (by, age_ms) == (0, 0)
    assert tag == 6, f"expected Batch tag 6, got {tag}"
    off += 28
    for _ in range(n_groups):
        # Complete (0): sub, value, rows, covers. Delta (1): sub, Option[value], rows, events, covers.
        kind, _ = struct.unpack_from("<II", payload, off)
        off += 8
        if kind == 1:
            (present,) = struct.unpack_from("<I", payload, off)
            off += 4
        if kind == 0 or present == 1:
            (vlen,) = struct.unpack_from("<I", payload, off)
            off += 4 + vlen
        (n_rows,) = struct.unpack_from("<I", payload, off)
        off += 4
        for _ in range(n_rows):
            _, klen = struct.unpack_from("<HI", payload, off)
            off += 6 + klen
            (opt,) = struct.unpack_from("<I", payload, off)
            off += 4
            if opt == 1:
                (rlen,) = struct.unpack_from("<I", payload, off)
                off += 4 + rlen
        if kind == 1:
            (n_events,) = struct.unpack_from("<I", payload, off)
            off += 4
            for _ in range(n_events):
                _, plen = struct.unpack_from("<II", payload, off)
                off += 8 + plen
        off = skip_covers(payload, off)
    (n_out,) = struct.unpack_from("<I", payload, off)
    assert n_out == 1, "expected one outcome in Batch"
    off += 4
    # Done carries the stream and position, then the outcome: Returned (0) is its result bytes.
    off += 24
    kind, length = struct.unpack_from("<II", payload, off)
    assert kind == 0, f"expected a Returned outcome, got {kind}"
    end = off + 8 + length
    # The empty local and ordered outcome lists follow, then Option[CallCredit] and Option[Round].
    assert payload[end:end + 8] == bytes(8), "expected empty local and ordered outcome lists"
    return payload[off:end]


def skip_covers(payload: bytes, off: int) -> int:
    # List[SlotCover]: slot u16, then Coverage Opaque (0) or Covered (1) spans and Option[u64] tail.
    def bound(off):
        (present,) = struct.unpack_from("<I", payload, off)
        return off + 4 + (4 + struct.unpack_from("<I", payload, off + 4)[0] if present else 0)
    (n_covers,) = struct.unpack_from("<I", payload, off)
    off += 4
    for _ in range(n_covers):
        _, kind = struct.unpack_from("<HI", payload, off)
        off += 6
        if kind == 1:
            (n_spans,) = struct.unpack_from("<I", payload, off)
            off += 4
            for _ in range(n_spans):
                off = bound(bound(off))
            (tail,) = struct.unpack_from("<I", payload, off)
            off += 4 + (8 if tail else 0)
    return off


def recv_batch(sock: socket.socket) -> bytes:
    while True:
        payload = ws_recv_binary(sock)
        (tag,) = struct.unpack_from("<I", payload)
        if tag != 13:  # Credit may be written before the Batch.
            return payload


def recv_batch_outcome(sock: socket.socket) -> str:
    return extract_first_outcome_from_batch(recv_batch(sock)).hex()


FIXTURES = Path(__file__).resolve().parent / "fixtures"
SOURCE = FIXTURES / "dev-pinned"
PINS = ("manager", "pieces", "checks")


def ensure(handle, key, *, owner=None):
    verification = ""
    if owner:
        verification = f'''    let rows = result.unwrap(places.list({owner}, None, 2u32))
    assert(list.len(rows) == 1u64 && rows[0].key == {key})
    assert(rows[0].reach.place == reach.place && rows[0].reach.base == reach.base)
    let Ok(Private) = places.endpoint({owner}, reach.place) else {{
        return Ok(Reply(std.http.response(500u16, b"expected private endpoint", false)?))
    }}
'''
    return f'''    let reach = match result.unwrap(places.ensure({handle}, {key}, b"")) {{
        Created(take r) => take r,
        Exists(take r) => take r,
    }}
{verification}    let body = string.from(reach.base)'''


def member(root, name, slots=(), extra="", probe=None):
    manifest = (FIXTURES / "deploy-golden-path/sidecar/hirsel.hcfg").read_text()
    place = Template((SOURCE / "place.hirsel.in").read_text())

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


def stage(root, hirsel):
    root.mkdir()
    shutil.copyfile(SOURCE / "app.hirsel", root / "app.hirsel")
    (root / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["hub", "manager", "pieces", "checks"])\n')
    member(root, "pieces", probe='    let body = string.from("piece")')
    member(root, "checks", [("service", "Compiler")], ", Compiler",
           '    let _ = result.unwrap(compiler.limits(app.service))\n    let body = string.from("compiler")')
    member(root, "manager", [("parts", "places.Places")], ', Places(parameter: "parts", class: "pieces")',
           r'''    let mut key = option.unwrap(places.delegated_prefix(app.parts))
    list.append(mut key, b"\x04part")
''' + ensure("app.parts", "key"))
    # Publish a standalone workspace. The ceiling must approve the external
    # packages pinned by its installed Runner and Store.
    published = root.parent / "published"
    shutil.copytree(root / "pieces", published)
    subprocess.run([hirsel, "lock", "."], check=True, cwd=published)
    pins = re.findall(
        r'\("([^"]+)@(\d+)", LockRow\(\s+kind: Published\(\s+version: "[^"]+",\s+root: "(sha256:[0-9a-f]{64})",',
        (published / "hirsel.lock").read_text(),
    )
    approvals = "".join(
        f'("approved_{i}", Published(package: "{name}", major: {major}, root: "{pin}", locator: Store, authority: [])),'
        for i, (name, major, pin) in enumerate(pins)
    )
    member(root, "open")
    ceiling = root / "open/hirsel.hcfg"
    ceiling.write_text(ceiling.read_text().replace("dependencies: [", "dependencies: [" + approvals))
    files = ", ".join(
        f'places.TreeFile(path: "{name}", content: b{json.dumps((published / name).read_text())})'
        for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel")
    )
    member(root, "hub", [(name, "places.Places") for name in (*PINS, "open")], probe='''    let (class, owner) = match std.http.field(req, b"x-class") {
        Some(v) if v == b"checks" => (app.checks, app.checks),
        Some(v) if v == b"retire" => {
            let prior = match places.inspect(app.checks, b"item") {
                Ok(take value) => take value,
                Error(Conflict) => return Ok(Reply(std.http.response(500u16, b"inspect Conflict", false)?)),
                Error(Gone) => return Ok(Reply(std.http.response(500u16, b"inspect Gone", false)?)),
                Error(Denied) => return Ok(Reply(std.http.response(500u16, b"inspect Denied", false)?)),
                Error(Unavailable) => return Ok(Reply(std.http.response(500u16, b"inspect Unavailable", false)?)),
                Error(Unpublished) => return Ok(Reply(std.http.response(500u16, b"inspect Unpublished", false)?)),
                Error(Busy) => return Ok(Reply(std.http.response(500u16, b"inspect Busy", false)?)),
                Error(InDoubt) => return Ok(Reply(std.http.response(500u16, b"inspect InDoubt", false)?)),
                Error(RequestTooLarge) => return Ok(Reply(std.http.response(500u16, b"inspect RequestTooLarge", false)?)),
                Error(Full(_)) => return Ok(Reply(std.http.response(500u16, b"inspect Full", false)?)),
            }
            match places.remove(app.checks, b"item", prior.place) {
                Ok(_) => {},
                Error(Conflict) => return Ok(Reply(std.http.response(500u16, b"remove Conflict", false)?)),
                Error(Gone) => return Ok(Reply(std.http.response(500u16, b"remove Gone", false)?)),
                Error(Denied) => return Ok(Reply(std.http.response(500u16, b"remove Denied", false)?)),
                Error(Unavailable) => return Ok(Reply(std.http.response(500u16, b"remove Unavailable", false)?)),
                Error(Unpublished) => return Ok(Reply(std.http.response(500u16, b"remove Unpublished", false)?)),
                Error(Busy) => return Ok(Reply(std.http.response(500u16, b"remove Busy", false)?)),
                Error(InDoubt) => return Ok(Reply(std.http.response(500u16, b"remove InDoubt", false)?)),
                Error(RequestTooLarge) => return Ok(Reply(std.http.response(500u16, b"remove RequestTooLarge", false)?)),
                Error(Full(_)) => return Ok(Reply(std.http.response(500u16, b"remove Full", false)?)),
            }
            return Ok(Reply(std.http.response(200u16, b"retired", false)?))
        },
        Some(v) if v == b"listed" => {
            let rows = result.unwrap(places.list(app.open, None, 2u32))
            assert(list.len(rows) == 1u64 && rows[0].key == b"item")
            let Ok(Private) = places.endpoint(app.open, rows[0].reach.place) else {
                return Ok(Reply(std.http.response(500u16, b"expected private publication", false)?))
            }
            let base = clone(string.as_bytes(rows[0].reach.base))
            return Ok(Reply(std.http.response(200u16, take base, false)?))
        },
        Some(v) if v == b"open" => {
            let tree = places.Tree(package: ".", grants: [], files: [''' + files + '''], assets: None)
            let publication = match places.publish(app.open, tree, b"publish-00000001", None) {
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
                Error(Red(rows)) => {
                    return Ok(Reply(std.http.response(500u16, clone(string.as_bytes(rows[0u64])), false)?))
                },
                Error(Full(BuildMemory(_))) => return Ok(Reply(std.http.response(500u16, b"build memory", false)?)),
                Error(Full(ImageBytes(_))) => return Ok(Reply(std.http.response(500u16, b"image bytes", false)?)),
                Error(Full(Wall)) => return Ok(Reply(std.http.response(500u16, b"wall limit", false)?)),
                Error(Full(_)) => return Ok(Reply(std.http.response(500u16, b"publication full", false)?)),
                Error(InDoubt) | Error(Gone) | Error(Conflict) => return Ok(Reply(std.http.response(500u16, b"publication unresolved", false)?)),
                Error(Busy) => return Ok(Reply(std.http.response(500u16, b"publication busy", false)?)),
                Error(Unavailable) => return Ok(Reply(std.http.response(500u16, b"publication unavailable", false)?)),
            }
            (places.on(app.open, publication.template), app.open)
        },
        _ => (app.manager, app.manager),
    }
''' + ensure("class", 'b"item"', owner="owner"))


def probe(port, host="127.0.0.1", kind="", *, refused=False):
    connection = http.client.HTTPConnection("127.0.0.1" if refused else host, port, timeout=300 if kind == "open" else 60)
    try:
        connection.request("GET", "/probe", headers={"Host": f"{host}:{port}", "x-class": kind, "Connection": "close"})
        reply = connection.getresponse()
        body = reply.read().decode()
        print("GET", host, port, kind, reply.status, body, flush=True)
        if refused:
            assert reply.status in (403, 404, 410, 421), (host, reply.status, body)
        else:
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


def native(base, delta=None, expected=None):
    address = urlsplit(base)
    connection = http.client.HTTPConnection(address.hostname, address.port, timeout=30)
    try:
        if delta is not None:
            connection.request("GET", address.path + "/manifest.json", headers={"Connection": "close"})
            manifest = connection.getresponse()
            assert manifest.status == 200, (base, manifest.status)
            entries = json.loads(manifest.read())["entries"]
            bump, = [e for e in entries if e["name"] == "bump" and e["module"] == ["main"]]
        connection.request("GET", address.path, headers={
            "Connection": "Upgrade", "Upgrade": "websocket",
            "Sec-WebSocket-Version": "13", "Sec-WebSocket-Protocol": "hirsel.17",
            "Sec-WebSocket-Key": base64.b64encode(b"the sample nonce").decode("ascii"),
        })
        with connection.sock.dup() as sock, connection.getresponse() as reply:
            print("Upgrade", base, reply.status, flush=True)
            assert reply.status == 101 and reply.getheader("Sec-WebSocket-Protocol") == "hirsel.17", base
            assert reply.getheader("Sec-WebSocket-Accept") == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
            if delta is None:
                return
            argument = struct.pack("<Q", delta)
            ws_send_binary(sock, enc_hello({"entries": [bump]}, [48 + len(argument)]))
            now = parse_welcome_now_ms(ws_recv_binary(sock))
            assert struct.unpack_from("<I", ws_recv_binary(sock))[0] == 5
            ws_send_binary(sock, enc_call(now, 1, 0, 0, 5000, argument))
            result = recv_batch_outcome(sock)
            print("bump", base, delta, result, flush=True)
            assert result == struct.pack("<IIIQ", 0, 12, 0, expected).hex(), (base, result, expected)
    finally:
        connection.close()


def plain_birth_refusals(rows):
    upgrade = {
        "Connection": "Upgrade", "Upgrade": "websocket",
        "Sec-WebSocket-Version": "13", "Sec-WebSocket-Protocol": "hirsel.17",
        "Sec-WebSocket-Key": base64.b64encode(b"the sample nonce").decode("ascii"),
    }
    for kind, base in rows:
        address = urlsplit(base)
        prefix = address.path.removesuffix("/hirsel")
        for suffix, headers in (("/probe", {}), ("/hirsel/manifest.json", {}), ("/hirsel", upgrade)):
            connection = http.client.HTTPConnection("127.0.0.1", address.port, timeout=60)
            try:
                connection.request("GET", prefix + suffix, headers={"Connection": "close", **headers})
                reply = connection.getresponse()
                body = reply.read()
                assert (reply.status, body) == (403, b""), (kind, base, suffix, reply.status, body)
            finally:
                connection.close()


def private_classes(port, work, phase):
    # Only the Hub has a published site. Its children share a separate
    # loopback listener and carry their birth in the private route.
    path = work / "reaches.json"
    original = {} if phase == "private-cold" else json.loads(path.read_text())
    listener = None

    def reach(kind):
        nonlocal listener
        base = probe(port, kind=kind)
        match = re.fullmatch(r"http://127\.0\.0\.1:([1-9][0-9]{0,4})/place/c[a-z2-7]{40}/hirsel", base)
        assert match, (kind, base)
        number = int(match[1])
        assert number <= 65535 and number != port, base
        if listener is None:
            listener = number
        assert number == listener, (kind, base, listener)
        return base

    current = {name: reach(name) for name in ("manager", "checks")}
    assert current["manager"] != current["checks"]
    if phase == "restart":
        current["open"] = reach("listed")
    if phase != "private-cold":
        assert current == original, (current, original)
    native(f"http://127.0.0.1:{port}/hirsel", 1, {"private-cold": 1, "private-warm": 2, "restart": 3}[phase])
    if phase == "private-warm":
        print("publishing", flush=True)
        published = reach("open")
        assert published == reach("listed")
        assert published not in current.values()
        current["open"] = published
    retired = None
    if phase == "restart":
        old = urlsplit(current["checks"]).path.split("/")[2]
        probe(listener, "c" + "a" * 40 + ".localhost", refused=True)
        assert probe(port, kind="retire") == "retired"
        replacement = reach("checks")
        assert replacement not in current.values()
        probe(listener, old + ".localhost", refused=True)
        retired, current["checks"] = current["checks"], replacement
    unknown = f"http://127.0.0.1:{listener}/place/c{'a' * 40}/hirsel"
    assert unknown not in current.values() and unknown != retired
    rows = (
        ("manager", current["manager"]),
        ("checks", current["checks"]),
        ("published", current.get("open")),
        ("retired", retired),
        ("unknown", unknown),
    )
    plain_birth_refusals((kind, base) for kind, base in rows if base is not None)
    if phase != "restart":
        path.write_text(json.dumps(current))
    print(phase, "passed", current, flush=True)


def setup(prefix, work):
    hirsel = prefix / "hirsel"
    root = work / "workspace"
    stage(root, hirsel)
    subprocess.run([hirsel, "lock", "."], cwd=root, check=True)
    roots = {
        key: subprocess.check_output(
            [hirsel, "build", key, "--emit", "recipe", "--backend", "direct", "--code-store", "code"],
            cwd=root, text=True,
        ).strip()
        for key in PINS
    }
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    (work / "inputs.json").write_text(json.dumps([roots, port]))
    print(roots, port, flush=True)


def exercise(prefix, work, phase):
    hirsel = prefix / "hirsel"
    root = work / "workspace"
    roots, fixed = json.loads((work / "inputs.json").read_text())
    command = [hirsel, "dev", "app.hirsel", "--json", "--backend", "direct", "--no-reload", "--code-store", "code", "--port", str(fixed),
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
        print("refused", message, flush=True)
        return rows[0]

    digest_file = work / "digest"
    if phase == "review":
        refusal("cannot be combined with --fresh", *bindings(), "--prepare", "--fresh")
        refusal("cannot be combined with --prepare-class", *bindings(), "--prepare", "--prepare-class", "hub/manager")
        refusal("does not support --record", *bindings(), "--prepare", "--record")
        refusal("cannot be combined with --fresh", *bindings(), "--prepare-class", "hub/manager", "--fresh")
        refusal("expected a selected", *bindings(), "--prepare-class", "unknown/manager")
        refusal("is Published", *bindings(), "--prepare-class", "hub/open")
        refusal("missing attested recipe", "--prepare-class", "hub/manager", "--recipe", "manager=" + roots["manager"])
        assert not (root / ".hirsel-dev").exists()
        refusal("does not support --record", *bindings(), "--record")
        refusal("missing attested recipe")
        refusal("recipe " + "0" * 64, *bindings(manager="0" * 64))
        refusal("recipe does not serve Place package", *bindings(manager=roots["pieces"]))
        review = refusal("APP-APPROVAL", *bindings(), "--prepare")
        assert review["event"] == "class-approval" and len(review["pending"]) == 4, review
        assert all(value in str(review["lines"]) for value in roots.values()), review
        assert "Places:parts=pieces" in str(review["lines"]), review
        assert refusal("APP-APPROVAL", *bindings()) == review
        manifest = root / "manager/hirsel.hcfg"
        original = manifest.read_text()
        manifest.write_text(original.replace('class: "pieces"', 'class: "checks"'))
        refusal("names another review", *bindings(), "--approve-classes", review["digest"])
        manifest.write_text(original)

        # A store entry under the approved name still has to hash to that name.
        altered = root / "altered/recipes"
        altered.mkdir(parents=True)
        for name, digest in roots.items():
            source = roots["pieces"] if name == "manager" else digest
            shutil.copyfile(root / "code/recipes" / source, altered / digest)
        command[command.index("code")] = "altered"
        refusal(f"Hash({roots['manager']})", *bindings(), "--approve-classes", review["digest"])
        command[command.index("altered")] = "code"

        digest_file.write_text(review["digest"])
        print("review", review, flush=True)
        return
    digest = digest_file.read_text()
    approved = [*command, *bindings(), "--approve-classes", digest]
    if phase == "reuse":
        select = ["--prepare-class", "hub/manager"]

        def prepare(expected):
            p = subprocess.run([*approved, *select], cwd=root, text=True, stdin=subprocess.DEVNULL,
                               capture_output=True, env=dict(os.environ, HIRSEL_TRACE_ASSEMBLY_MEMORY="1"))
            print(p.stderr, file=sys.stderr, end="")
            assert p.returncode == 0, (p.stdout, p.stderr)
            rows = [json.loads(line)["payload"] for line in p.stdout.splitlines()]
            assert rows[-1]["outcome"]["kind"] == "ClassPrepared", rows
            results = re.findall(r"hirsel-describe phase=result .*? joined=(\d+) evaluations=(\d+)", p.stderr)
            assert len(results) == 1, results
            joined, evaluations = map(int, results[0])
            assert joined > 1 and (evaluations == 1 if expected else evaluations > 1), results
            return joined

        joined = prepare(True)
        directory, = root.rglob("objects/preparations")
        path, = [file for file in directory.iterdir()
                 if (directory.parent / "assemblies" / file.name).read_bytes()[:32].hex() == roots["manager"]]
        original = path.read_bytes()

        def install(data):
            replacement = path.with_suffix(".new")
            replacement.write_bytes(data)
            replacement.chmod(0o400)
            replacement.replace(path)

        def sealed(payload):
            h = hashlib.sha256()
            for item in (b"hirsel.describe-preparation.v1", bytes.fromhex(path.name), payload):
                h.update(struct.pack("<Q", len(item)))
                h.update(item)
            return h.digest() + payload

        def flip(data, index):
            return data[:index] + bytes([data[index] ^ 1]) + data[index + 1:]

        try:
            install(flip(original, len(original) - 1))
            refusal("corrupt Describe preparation", *bindings(), "--approve-classes", digest, *select)
            install(sealed(flip(original[32:], 32)))
            refusal("prepared Describe result mismatch", *bindings(), "--approve-classes", digest, *select)
            install(sealed(original[32:128]))
            refusal("incomplete prepared Describe", *bindings(), "--approve-classes", digest, *select)
            install(original)
            app = root / "app.hirsel"
            source = app.read_text()
            approval = directory.parent.parent / "class-approval"
            prior = approval.read_bytes()
            try:
                app.write_text(source.replace("children: 2u64", "children: 3u64", 1))
                changed = refusal("APP-APPROVAL", *bindings(), *select)
                approved[-1] = changed["digest"]
                assert prepare(False) == joined
                assert path.read_bytes() != original
            finally:
                app.write_text(source)
                approval.write_bytes(prior)
        finally:
            install(original)
        return
    if phase in PINS or phase == "prepare":
        if phase == "pieces":
            # The manager's successful preparation grants no authority over an absent pin.
            refusal("missing attested recipe", "--recipe", "manager=" + roots["manager"], "--approve-classes", digest)
        selection = ["--prepare"] if phase == "prepare" else ["--prepare-class", f"hub/{phase}"]
        p = subprocess.run([*approved, *selection], cwd=root,
                           text=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE)
        print(p.stdout, end="", flush=True)
        assert p.returncode == 0
        rows = [json.loads(line)["payload"] for line in p.stdout.splitlines()]
        pins = sorted(PINS) if phase == "prepare" else [phase]
        assert sorted((row for row in rows if row.get("event") == "class-prepared"), key=lambda row: row["class"]) == [
            {"event": "class-prepared", "member": "hub", "class": pin, "recipe": roots[pin]} for pin in pins
        ]
        assert rows[-1]["outcome"]["kind"] == ("ClassesPrepared" if phase == "prepare" else "ClassPrepared")
        assert not any(row.get("state") or row.get("event") in ("child", "address") for row in rows)
        return
    if phase == "collision":
        reaches = json.loads((work / "reaches.json").read_text())
        port = urlsplit(reaches["manager"]).port
        with socket.socket() as held:
            held.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            held.bind(("127.0.0.1", port))
            held.listen()
            refusal(f"class listener 127.0.0.1:{port}", *bindings(), "--approve-classes", digest)
        return
    if phase == "refusals":
        refusal("names another review", *bindings(), "--approve-classes", "0" * 64)
        refusal("missing attested recipe", "--recipe", "manager=" + roots["manager"])
        command[command.index("code")] = "altered"
        refusal(f"Hash({roots['manager']})", *bindings(), "--approve-classes", digest)
        command[command.index("altered")] = "code"
        # A new approval cannot add a missing binding or conceal excess authority.
        service = root / "checks/hirsel.hcfg"
        spec = service.read_text()
        for grants, expected in (
            ("Stderr, Stdin, Compiler", "missing grant: Stdin"),
            ("Stderr", "unapproved grant: Compiler"),
        ):
            service.write_text(spec.replace("Stderr, Compiler", grants))
            changed = refusal("APP-APPROVAL", *bindings())
            assert changed["digest"] != digest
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
                        subprocess.run([hirsel, "dev", "stop", "hub"], check=True, cwd=root)
                        dev.communicate()
                    service.write_text(spec)

        return
    assert phase in ("private-cold", "private-warm", "restart")
    with subprocess.Popen(approved,
                          cwd=root, text=True, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE) as dev:
        try:
            for line in dev.stdout:
                print(line, end="", flush=True)
                row = json.loads(line)["payload"]
                assert not row.get("error") and not row.get("cause") and row.get("state") != "Failed", row
                if row.get("state") == "Serving":
                    ip, number = row["listen"].split(":")
                    assert ip == "127.0.0.1"
                    port = int(number)
                    break
            else:
                raise AssertionError(dev.wait())
            assert port == fixed
            private_classes(port, work, phase)
        finally:
            if dev.poll() is None:
                subprocess.run([hirsel, "dev", "stop", "hub"], check=True, cwd=root)
                dev.communicate()


if __name__ == "__main__":
    prefix = Path(sys.argv[1]).resolve()
    if len(sys.argv) == 4:
        work = Path(sys.argv[2]).resolve()
        phase = sys.argv[3]
        if phase == "setup":
            setup(prefix, work)
        else:
            exercise(prefix, work, phase)
    else:
        with tempfile.TemporaryDirectory() as directory:
            setup(prefix, Path(directory))
            for phase in ("review", "prepare", "reuse", "private-cold", "private-warm", "collision", "restart", "refusals"):
                exercise(prefix, Path(directory), phase)
