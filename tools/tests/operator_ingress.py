#!/usr/bin/env python3
"""Catalog boundary law. Drive its inherited UID socket and its private launcher handoff."""
from contextlib import contextmanager
import hashlib
import os
import select
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import time


KEY = bytes.fromhex("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")


def u32(n):
    return struct.pack("<I", n)


def u64(n):
    return struct.pack("<Q", n)


def field(data):
    return u32(len(data)) + data


def write(sock, body):
    sock.sendall(field(body))


def read(sock):
    with sock.makefile("rb", buffering=0) as source:
        def exact(n):
            data = bytearray()
            while len(data) < n:
                part = source.read(n - len(data))
                assert part, "host disconnected before its reply"
                data.extend(part)
            return bytes(data)
        return exact(struct.unpack("<I", exact(4))[0])


def listener(path):
    sock = socket.socket(socket.AF_UNIX)
    sock.bind(str(path))
    sock.listen()
    sock.settimeout(30)
    return sock


def local(state):
    sock = socket.socket(socket.AF_UNIX)
    sock.connect(str(state / "operator.sock"))
    sock.settimeout(30)
    return sock


def ask(sock, request):
    write(sock, request)
    return read(sock)


def tape_capture(name, duration_ms, incarnation=None):
    selection = u32(0) if incarnation is None else u32(1) + u64(incarnation)
    return u32(25) + field(name) + selection + u64(duration_ms)


def registration_for(name, listen=b"127.0.0.1:0"):
    return (field(name) + field(b"tenant") + b"\x01"
            + field(listen) + u32(0) * 6 + field(b"") + u32(0) * 5 + field(b""))


def tape_refusals(state, offered, pin):
    cases = (
        (tape_capture(b"", 60_000), 7),  # Invalid group selection
        (tape_capture(b"box", 0), 7),  # Invalid duration
        (tape_capture(b"certs@1", 60_000, 42), 3),  # Stale incarnation
        (tape_capture(b"box", 60_000)[:-1], 0),  # Truncated duration
        (tape_capture(b"certs@1", 60_000), 4),  # Cold group has no Ready generation
    )
    for request, error_class in cases:
        with local(state) as uid, offered() as key:
            local_answer = ask(uid, pin(request))
            assert local_answer.startswith(u32(4) + u32(error_class)), local_answer.hex()
            assert ask(key, pin(request)) == local_answer
            assert uid.recv(1) == b"" and key.recv(1) == b""


def restore_handoff(state, offered, ctl, pin):
    request_id = field(bytes(range(16)))
    plan = (u32(37) + request_id + field(b"/backup")
            + field(b"version:main,4") + field(b"/child"))
    requests = (plan, u32(38) + request_id, u32(39) + request_id + field(bytes(32)) + b"\x01")
    answer = u32(27) + field(b'{"boundary":"held","version":"4"}')
    for open_peer in (lambda: local(state), offered):
        for request in requests:
            with open_peer() as peer:
                write(peer, pin(request))
                while True:
                    ready = select.select([peer, ctl], [], [], 30)[0]
                    assert ready, "restore did not reach the launcher"
                    if peer in ready:
                        raise AssertionError(f"restore ended before launcher handling: {read(peer).hex()}")
                    forwarded = read(ctl)
                    if forwarded[:4] == u32(27):
                        break
                    assert (forwarded[:4] in (u32(1), u32(23))
                            or forwarded.startswith(u32(3) + field(b"certs@1"))), forwarded.hex()
                assert forwarded[12:] == field(pin(request))
                write(ctl, u32(30) + forwarded[4:12] + field(answer))
                got = read(peer)
                assert got == answer, (request[:4].hex(), got.hex())
    with offered() as remote:
        assert ask(remote, plan).startswith(u32(4) + u32(0))


def bucket_adopt_handoff(state, offered, pin):
    name = b"restored-bucket"
    registration = registration_for(name, b"127.0.0.1:18080")
    location = b"".join(field(part) for part in (
        b"https://objects.example", b"us-east-1", b"recovery", b"restored/",
    ))
    # Recovery: no path for a Directory child; a Bucket child carries its location and the
    # host's absolute Bucket profile.
    proof = (u64(1) + u64(2) + u64(3) + u64(4)
             + field(b"01") + b"".join(u64(n) for n in (0, 4, 10, 4, 10, 1))
             + field(b"ab" * 32) + field(b"00" * 32) + field(b"11" * 16)
             + u32(1) + field(b"A" * 32) + u32(1) + location + field(b"/bucket.json")
             + u32(0))
    with local(state) as uid:
        subject = ask(uid, pin(u32(12) + field(name)))
        assert subject[:4] == u32(10)
    duplicate = pin(u32(7) + field(hashlib.sha256(b"dup-" + name).digest()[:16])
                    + registration_for(name) + u32(3) + proof
                    + u32(0) * 2 + subject[4:] + b"\x01")
    with local(state) as uid:
        assert ask(uid, duplicate).startswith(u32(4) + u32(4))
    request_id = hashlib.sha256(name).digest()[:16]
    request = pin(u32(7) + field(request_id) + registration + u32(3) + proof
                  + u32(0) * 2 + subject[4:] + b"\x01")
    with offered() as key, local(state) as uid:
        proposed = ask(key, request)
        assert proposed.startswith(u32(0) + field(request_id) + u32(1) + field(KEY)), proposed.hex()
        assert ask(uid, request) == proposed
    with local(state) as uid:
        assert ask(uid, pin(u32(6) + field(name))).startswith(u32(4) + u32(3))


def pinned(catalog, request):
    return u32(11) + catalog[4:] + field(request)


def roster(state, catalog, *keys):
    with local(state) as owner:
        assert ask(owner, u32(10)) == catalog
        assert ask(owner, pinned(catalog, u32(42))) == u32(31) + u32(len(keys)) + b"".join(map(field, keys))


def approve(d, plan):
    return u32(8) + field(d) + plan[-36:] + u32(0) * 3


def refused_source(state, offered, catalog, case, submission, *, foreign=None, local_review=False):
    pin = lambda req: pinned(catalog, req)
    name = case.encode()
    d = hashlib.sha256(name).digest()[:16]
    digest = b"" if case == "unhashed" else hashlib.sha256(b"payload").digest()
    files = b"".join(field(path) + field(digest) + u64(7) for path in (b"a", b"b"))
    manifest = field(b"pkg") + u32(0) * 3 + u32(2) + files
    source = u32(2) + field(manifest)
    registration = registration_for(name)
    with local(state) as owner:
        subject = ask(owner, pin(u32(12) + field(name)))
        assert subject[:4] == u32(10)
    proposal = u32(7) + field(d) + registration + source + u32(0) * 2 + subject[4:] + b"\x00"
    with offered() as proposer:
        held = ask(proposer, pin(proposal))
        if case == "unhashed":
            assert held.startswith(u32(4) + u32(7)), held.hex()
            with local(state) as owner:
                assert ask(owner, pin(u32(4) + field(d))).startswith(u32(4) + u32(2))
            return
        assert held.startswith(u32(0) + field(d) + u32(1) + field(KEY)
                               + field(name) + u64(0) + source + u32(9)), held.hex()

    def reviewer():
        return local(state) if local_review else offered()

    with reviewer() as operator:
        plan = ask(operator, pin(u32(13) + field(d)))
        domain = u32(11) + field(b"hirsel.host.deploy.plan.v2")
        assert plan.startswith(domain + catalog[4:] + field(d) + field(hashlib.sha256(proposal).digest()))
        assert plan[-36:] == field(hashlib.sha256(plan[4:-36]).digest())
    if foreign is not None:
        issuer, prior = foreign
        assert prior.startswith(domain + issuer[4:])
        assert prior[len(domain) + 16:-36] == plan[len(domain) + 16:-36]
        assert prior[-36:] != plan[-36:]
        with offered() as operator:
            assert ask(operator, pinned(issuer, approve(d, prior))) == (
                u32(4) + u32(4) + field(b"catalog identity changed"))
        with offered() as operator:
            assert ask(operator, pin(approve(d, prior))) == plan
        with local(state) as owner:
            assert ask(owner, pin(u32(4) + field(d))) == held
        with local(state) as owner:
            assert ask(owner, pin(u32(12) + field(name))) == subject
    with reviewer() as owner:
        need = ask(owner, pin(approve(d, plan)))
        head = u32(1) + field(d)
        assert need.startswith(head), need.hex()
        attempt = need[len(head):len(head) + 16]
        assert need == head + attempt + u32(1) + u32(5) + field(digest) + b"\x01"
        active = read(owner)
        prefix = u32(0) + field(d) + u32(1) + field(KEY) + field(name)
        assert active.startswith(prefix), active.hex()
        state_prefix = active[:len(prefix) + 8] + source
        assert active == state_prefix + u32(0) + attempt, active.hex()
        if submission is None:
            write(owner, pin(u32(2) + field(d) + attempt))
        else:
            write(owner, pin(u32(1) + field(d) + attempt + field(submission)))
        failed = read(owner)
        reason = (b"the input ended within a" if submission is None
                  else b"the bytes sent for a do not match its digest")
        assert failed.startswith(state_prefix + u32(8) + u32(7) + field(reason)), failed.hex()
    with offered() as observer:
        assert ask(observer, pin(u32(4) + field(d))) == failed
    with local(state) as owner:
        assert ask(owner, pin(u32(6) + field(name))).startswith(u32(4) + u32(3))
    with offered() as observer:
        assert ask(observer, pin(u32(3) + field(d) + attempt + field(digest))).startswith(u32(4) + u32(0))
    return d, plan, failed


@contextmanager
def session(host, state, operator, control, ingress):
    # The inherited listener is FD 3 and the runtime checks our effective UID on accept.
    assert operator.fileno() == 3
    args = ["ctl", "launcher.sock", "4", "1000", "operator.sock",
            "600000", "1000", "4194304", "1048576", "4096", "16777216", "1", "300", "60",
            "60000", "1000", "64", "64", "64", "4096", "4096", "1", "10",
            "1048576", "60000", "-", "1", "1048576", "00" * 32, str(os.geteuid()), "-",
            "1048576", "65536", "268435456", "536870912", "262144", "1048576",
            str(state), f"{os.uname().machine}-unknown-linux-gnu", "4096", "4", "1"]
    bound = os.stat(state / "operator.sock")
    env = dict(os.environ,
               HIRSEL_OPERATOR_LISTEN=f"{os.getpid()}:3:{os.geteuid()}:{bound.st_dev}:{bound.st_ino}")
    with subprocess.Popen([host, *args], cwd=state, env=env, pass_fds=(3,)) as child:
        with control.accept()[0] as ctl:
            assert read(ctl) == u32(0), "host did not send Hello"
            write(ctl, u32(0) * 4)  # empty Inventory
            slot = 0

            def offered(invitation=None, offered_key=KEY):
                nonlocal slot
                slot += 1
                write(ctl, u32(29) + u64(slot) + field(offered_key) + bytes([invitation is not None]))
                conn = ingress.accept()[0]
                conn.settimeout(30)
                assert read(conn) == u64(slot)
                if invitation is not None:
                    write(conn, invitation)
                return conn
            yield offered, ctl
        assert child.wait() == 75


@contextmanager
def running(host, state):
    (state / "catalog").mkdir(exist_ok=True)
    for name in ("fleet-link.sock", "operator.sock", "launcher.sock", "launcher-operator.sock"):
        (state / name).unlink(missing_ok=True)
    with (listener(state / "operator.sock") as operator, listener(state / "launcher.sock") as ctl,
          listener(state / "launcher-operator.sock") as ingress,
          session(host, state, operator, ctl, ingress) as peers):
        yield peers


def law(host, state, sibling):
    key = KEY
    denied_key = u32(4) + u32(1) + field(b"operator key is not enrolled")
    unknown_request = u32(4) + u32(2) + field(b"no request has this ID")
    with running(host, state) as (offered, ctl):
        identify = u32(10)
        denied = u32(4) + u32(1)
        with offered() as unknown:
            assert ask(unknown, identify).startswith(denied)
        with local(state) as uid:
            catalog = ask(uid, identify)
            assert catalog[:4] == u32(9)
        hi, lo = struct.unpack("<QQ", catalog[4:])
        expiry = u64(int(time.time()) + 300)
        invitation = u64(lo) + u64(hi) + bytes(range(16)) + expiry
        with offered(invitation, bytes(32)) as invalid:
            assert invalid.recv(1) == b""
        with offered(u64(lo ^ 1) + invitation[8:]) as wrong:
            assert wrong.recv(1) == b""
        with offered() as unknown:
            assert ask(unknown, identify).startswith(denied)
        with offered(invitation) as pairing:
            assert read(pairing) == key + invitation
            assert read(pairing) == u32(24) + field(key) + b"\x01"

        with local(state) as uid, offered() as remote:
            assert ask(remote, identify) == catalog
            pin = lambda req: pinned(catalog, req)
            # Creation has no launcher effects until a decision. The request's
            # receipt must survive disconnection, replay, and a change of principal.
            subject = ask(uid, pin(u32(12) + field(b"box")))
            assert subject[:4] == u32(10)
            registration = registration_for(b"box")
            request_id = bytes(range(16))
            request = pin(u32(7) + field(request_id) + registration + u32(1)
                          + field(b"R" * 32) + u32(0) * 2 + subject[4:] + b"\x01")
            receipt = ask(remote, request)
            assert receipt.startswith(u32(0) + field(request_id) + u32(1) + field(key)), receipt.hex()
        with local(state) as replay:
            assert ask(replay, request) == receipt
        with offered() as replay:
            assert ask(replay, request) == receipt

        local_id = request_id[::-1]
        with local(state) as first:
            local_request = request.replace(request_id, local_id)
            local_receipt = ask(first, local_request)
            assert local_receipt.startswith(u32(0) + field(local_id) + u32(0) + u32(os.geteuid()))
        with offered() as remote:
            assert ask(remote, local_request) == local_receipt
        tape_refusals(state, offered, pin)
        restore_handoff(state, offered, ctl, pin)
        bucket_adopt_handoff(state, offered, pin)
        roster(state, catalog, key)
        shared, plan_a, result_a = refused_source(state, offered, catalog, "wrong", b"damaged")
        status = u32(4) + field(shared)
        refused_source(state, offered, catalog, "missing", None, local_review=True)
        refused_source(state, offered, catalog, "unhashed", None)

    with running(host, sibling) as (offered, _):
        with local(sibling) as owner:
            other = ask(owner, identify)
        assert other[:4] == u32(9) and other != catalog
        other_hi, other_lo = struct.unpack("<QQ", other[4:])
        with offered(invitation) as foreign:
            assert foreign.recv(1) == b""
        roster(sibling, other)
        with offered() as unknown:
            assert ask(unknown, pinned(other, status)) == denied_key
        with offered() as unknown:
            assert ask(unknown, pinned(other, approve(shared, plan_a))) == denied_key
        with local(sibling) as owner:
            assert ask(owner, pinned(other, status)) == unknown_request
        own = u64(other_lo) + u64(other_hi) + invitation[16:]
        with offered(own) as pairing:
            assert read(pairing) == key + own
            assert read(pairing) == u32(24) + field(key) + b"\x01"
        roster(sibling, other, key)
        with offered() as enrolled:
            assert ask(enrolled, pinned(other, status)) == unknown_request
        other_id, _, result_b = refused_source(sibling, offered, other, "wrong", None,
                                               foreign=(catalog, plan_a))
        assert shared == other_id and result_a != result_b

    with running(host, state) as (offered, _):
        roster(state, catalog, key)
        with offered() as enrolled:
            assert ask(enrolled, pin(status)) == result_a
        with offered() as live, local(state) as owner:
            assert ask(live, identify) == catalog
            assert ask(owner, pin(u32(33) + field(key) + b"\x00")) == u32(24) + field(key) + b"\x00"
            assert ask(live, pin(status)) == denied_key
        roster(state, catalog)
        with offered() as revoked:
            assert ask(revoked, request).startswith(denied)
        with offered() as revoked:
            assert ask(revoked, pin(tape_capture(b"box", 60_000))).startswith(denied)
        with local(state) as owner:
            assert ask(owner, pin(u32(4) + field(request_id))) == receipt
        second_key = bytes.fromhex("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
        second = u64(lo) + u64(hi) + bytes(range(16, 32)) + expiry
        with offered(second, second_key) as pairing:
            assert read(pairing) == second_key + second
            assert read(pairing) == u32(24) + field(second_key) + b"\x01"
    with running(host, state) as (offered, _):
        with offered() as revoked:
            assert ask(revoked, pin(status)) == denied_key
        roster(state, catalog, second_key)
        with local(state) as owner:
            assert ask(owner, pin(status)) == result_a
        with offered(invitation, second_key) as reused:
            assert reused.recv(1) == b""
        with offered(invitation) as reused:
            assert reused.recv(1) == b""
        with offered(offered_key=second_key) as enrolled:
            assert ask(enrolled, request) == receipt
        with offered() as revoked:
            assert ask(revoked, identify).startswith(denied)

    with running(host, sibling) as (offered, _):
        roster(sibling, other, key)
        with offered() as enrolled:
            assert ask(enrolled, pinned(other, status)) == result_b


if __name__ == "__main__":
    host = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(os.environ["HIRSEL_PLACE_TEST_HOST"]) / "platform_main"
    with tempfile.TemporaryDirectory() as first, tempfile.TemporaryDirectory() as second:
        law(host.resolve(), Path(first), Path(second))
