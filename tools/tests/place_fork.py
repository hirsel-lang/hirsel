"""Fork a live Place through its deployed Hub, on Directory, local_bucket, or fleet_bucket.

HIRSEL_FORK_BACKING=local_bucket starts the host as a single-box Fleet founder (a loopback
host.control_listen) on local_bucket; HIRSEL_FORK_BACKING=fleet_bucket starts a single-box
Fleet founder on the loopback S3 simulator with sealed fleet_bucket credentials and a
streamed journal; any other value forks a Directory Place. Setting HIRSEL_FORK_RECORDED=1
runs the driver under HIRSEL_RECORD to verify fail-closed Unsupported (G-134)."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import json
import os
from pathlib import Path
import re
import socket
import struct
import sys
import tempfile
import time

from deploy_e2e_golden_manifest import SECRET_NAME, golden_deploy_args, stage_golden_app
from deploy_e2e_golden_path import (
    SECRET_VALUE, approve_creation, build_recipe, decide, free_address, http_json, merge_code_stores,
    product_env, run_cli, run_json, running_launcher, until, wait_ready, ws_call, ws_query,
)

FLEET_JOURNAL_PLAN = (
    'store.StreamPlan(sid: HostStreamId(hi: 9496, lo: 1), prefix: "journals", '
    'batching: Batching(max_wait_ms: Some(0), max_batch_bytes: Some(16781392)), '
    'stream: StreamSettings(max_slots: Some(9), max_pins: Some(9), hold_ms: Some(20000), '
    'idle_poll_ms: Some(250), index_every: Some(10000), pin_ttl_s: Some(0), '
    'slot_bytes: Some(131072), max_parked: Some(8)), '
    'pool: StreamPool(lanes: Some(2), reserve: Some(1)))'
)
UNSUPPORTED_REFUSAL_HEX = "0c000000"


def class_history_law(hirsel, env, state, context, birth, backing):
    # This fixture creates the first items class in an empty Catalog.
    group = f"hub@{birth}"

    def command(request, days, hub=group, param="items@1"):
        return ["fleet", "class-history", "--context", str(context), "--group", hub,
                "--class", param, "--days", str(days), "--request-id", str(request), "--json"]

    def decide(*args, code=0):
        return run_json(hirsel, env, *command(*args), expected_code=code)

    first = decide(1, 1)
    receipt = first["result"]
    assert first["contract"] == "submit" and first["operation"]["request_id"] == "1", first
    assert receipt["incarnation_source"] == "pinned_catalog_snapshot"
    assert first["outcome"]["effect"] == "committed" and receipt["revision"] == "1", first
    assert receipt["request_id"] == receipt["revision_request"] == "1" and not receipt["no_op"]
    assert receipt["days"] == 1 and receipt["class_incarnation"] == "1"
    assert receipt["group_incarnation"] == str(birth) and receipt["class"] == "items"
    assert receipt["fleet_key"] == (state / "identity/assign.pub").read_bytes().hex()
    assert len(receipt["prefix"]) == 1 and len(bytes.fromhex(receipt["prefix"][0]["signature"])) == 64
    if backing != "local_bucket":
        return

    for args in [(2, 2, f"hub@{int(birth) + 1}"), (2, 2, group, "items@2"), (2, 2, group, "missing@1")]:
        refused = decide(*args, code=1)
        assert refused["outcome"]["effect"] == "none" and "stale" in refused["error"]["message"], refused
    for days in (0, -1, 4294967296):
        assert decide(2, days, code=2)["outcome"]["effect"] == "none"
    unchanged = decide(2, 1)["result"]
    assert unchanged["no_op"] and unchanged["request_id"] == "2" and unchanged["revision_request"] == "1"
    assert unchanged["prefix"] == receipt["prefix"]
    conflict = decide(2, 2, code=1)
    assert "different days" in conflict["error"]["message"], conflict

    from fleet_deploy_delivery import exchange, field

    # Only the first request reaches Fleet. The proxy reuses its signed reply for the refusal cases.
    path, original = state / "fleet.sock", state / "real.sock"
    request = command(2**64 - 1, 2)
    path.rename(original)
    try:
        with socket.socket(socket.AF_UNIX) as listener, ThreadPoolExecutor(1) as pool:
            listener.bind(str(path))
            path.chmod(0o600)
            listener.listen()
            listener.settimeout(10)

            def intercept(damaged=None):
                with listener.accept()[0] as peer, peer.makefile("rb") as stream:
                    size, = struct.unpack("<I", stream.read(4))
                    body = stream.read(size)
                    assert len(body) == size
                    if damaged is None:
                        return exchange(original, body)
                    peer.sendall(field(damaged))

            lost = pool.submit(intercept)
            unknown = run_json(hirsel, env, *request, expected_code=75)
            reply = lost.result()
            assert unknown["outcome"]["effect"] == "possible", unknown
            retry = unknown["next"][0]["argv"]
            assert retry == ["hirsel", *request], retry

            signature = bytes.fromhex(receipt["prefix"][0]["signature"])
            assert reply.count(signature) == 1
            damaged = reply.replace(signature, bytes([signature[0] ^ 1]) + signature[1:])
            other = command(2**64 - 1, 2, group, "sessions@1")
            for argv, response, detail in [
                (request, reply + b"\0", "malformed"),
                (request, damaged, "signature"),
                (other, reply, "scope"),
            ]:
                sent = pool.submit(intercept, response)
                invalid = run_json(hirsel, env, *argv, expected_code=1)
                sent.result()
                assert invalid["error"]["code"] == "invalid_reply" and detail in invalid["error"]["message"], invalid
                assert invalid["outcome"]["effect"] == "possible" and invalid["next"][0]["argv"] == ["hirsel", *argv]
    finally:
        original.replace(path)
    recovered = run_json(hirsel, env, *retry[1:])["result"]
    assert recovered["revision"] == "2" and recovered["revision_request"] == str(2**64 - 1), recovered
    assert recovered["prefix"][:-1] == receipt["prefix"]
    assert decide(1, 1)["result"] == receipt
    assert decide(2, 1)["result"] == unchanged
    assert decide(3, 1)["result"]["revision"] == "3"


def unreviewed_placement(state, catalog, group, place):
    """Send a pinned new PlacementAsk that names no reviewed seat (review None = 0)."""
    from fleet_deploy_delivery import exchange, field

    request_id = os.urandom(16)
    body = (struct.pack("<I", 32) + field(request_id) + field(group.encode())
            + struct.pack("<QIIQ?II", place, 1, 1, 1, False, 1, 0) + field(b"")
            + struct.pack("<III", 0, 0, 0))
    return exchange(state / "operator.sock", struct.pack("<I", 11) + catalog + field(body))


def place_reviewed(hirsel, env, state, catalog, operation, group, admit, place, *, unreviewed_control):
    """Approve admission, review the held registration, approve it, then send its seat."""
    doc = f'host_v1.Decision(plan_digest: "{admit["result"]["plan_digest"]}", verdict: Approve, entries: [])'
    run_json(hirsel, env, "op", "decide", operation, "--decision", "-", "--json", stdin=doc)

    def held():
        cur = run_json(hirsel, env, "op", "get", operation, "--json")
        if cur["outcome"]["kind"] == "AwaitDecision":
            return cur
        if cur["outcome"]["kind"] not in ("Accepted", "Observed") or cur["result"].get("phase") in ("failed", "installed"):
            raise AssertionError(f"the registration was not held for its review: {cur}")
        return None

    registration = until("the registration is not held for its review", held, limit=600.0, interval=0.1)
    assert registration["result"]["facts"]["stage"] == "registration", registration
    if unreviewed_control:
        refused = unreviewed_placement(state, catalog, group, place)
        assert b"a new placement needs a reviewed seat" in refused, refused.hex()
    early = run_json(hirsel, env, "op", "decide", operation, "--decision", "-", "--json", expected_code=1,
                     stdin=f'host_v1.Decision(plan_digest: "{registration["result"]["plan_digest"]}", verdict: Approve, entries: [])')
    assert "review the registration's placement first" in early["error"]["message"], early
    reviewed = run_json(hirsel, env, "fleet", "review", "--group", group, "--registration", operation,
                        "--place", str(place), "--node", "1", "--json")
    assert reviewed["outcome"]["kind"] == "PlacementReviewed", reviewed
    request_id = reviewed["result"]["request_id"]
    again = run_json(hirsel, env, "fleet", "review", "--group", group, "--registration", operation,
                     "--place", str(place), "--node", "1", "--request-id", request_id, "--json")
    assert again["result"] == reviewed["result"], again
    doc = f'host_v1.Decision(plan_digest: "{registration["result"]["plan_digest"]}", verdict: Approve, entries: [])'
    out = run_json(hirsel, env, "op", "decide", operation, "--decision", "-", "--json", stdin=doc)

    def awaiting_store():
        cur = run_json(hirsel, env, "op", "get", operation, "--json")
        if cur["outcome"].get("effect") == "awaiting_store":
            return True
        if cur["outcome"]["kind"] not in ("Accepted", "Observed") or cur["result"].get("phase") in ("failed", "installed"):
            raise AssertionError(f"admission did not await its Store: {cur}")
        return False

    if out["outcome"].get("effect") != "awaiting_store":
        until("admission still not awaiting its Store", awaiting_store, limit=600.0, interval=0.1)
    placed = run_json(hirsel, env, "fleet", "place", "--request-id", request_id, "--json")
    assert placed["outcome"]["kind"] == "PlacementAccepted", placed
    assert (placed["result"]["group"], placed["result"]["place"], placed["result"]["node"]) == (
        group, str(place), "1"), placed
    resent = run_json(hirsel, env, "fleet", "place", "--request-id", request_id, "--json")
    assert resent["result"] == placed["result"], resent


def place_fork_law(hirsel, work, backing, *, recorded=False):
    """Call ensure_from in the served Hub and observe two independent writable Stores."""
    is_bucket = backing in ("local_bucket", "fleet_bucket")
    state = work / "host"
    state.mkdir(mode=0o700)
    config_home = work / "config"
    config_home.mkdir(mode=0o700)
    state_home = work / "operator"
    state_home.mkdir(mode=0o700)
    env = dict(
        os.environ,
        XDG_CONFIG_HOME=str(config_home),
        XDG_STATE_HOME=str(state_home),
        XDG_CACHE_HOME=str(work / "operator-cache"),
    )
    specs = [
        ("hub", "local/golden_hub@1/main/main",
         ["Clock", "Random", "Tasks", "Stdin", "Stderr", f"Secret:api_key=sealed:{SECRET_NAME} mac"]),
        ("sidecar", "local/golden_sidecar@1/main/main", ["Clock", "Random", "Tasks"]),
        ("item", "local/golden_item@1/main/main", ["Clock", "Random", "Tasks", "Hub:vendor=attest", "Places:sessions=sessions"]),
    ]
    recipes = {}
    stores = []
    for name, entry, grants in specs:
        _, recipes[name], partial = build_recipe(hirsel, product_env(env), work, name, entry, grants)
        stores.append(partial)
    code_store = work / "code"
    merge_code_stores(code_store, stores)
    app_dir = work / "app"
    stage_golden_app(app_dir, allow_fork=True)
    deploy_args = golden_deploy_args(
        recipes["hub"], recipes["sidecar"], recipes["item"], recipes["sidecar"],
    )
    addr = free_address()
    http = f"http://{addr}"
    bucket = None
    with ExitStack() as stack:
        if backing == "fleet_bucket":
            from fleet_deploy_delivery import SeatHandler, external_bucket_env, seal_writer
            from store_object_server import ObjectServer

            fixture = work / "objects.json"
            fixture.write_text("{}")
            bucket = stack.enter_context(ObjectServer(fixture))
            bucket.RequestHandlerClass = SeatHandler
            bucket.uploads = {}
            bucket.conditions, bucket.controller_reads, bucket.writer_responses = [], [], []
            seal_writer(hirsel, state, env)
            run_cli(hirsel, env, "store", "custody-init", "--state", state,
                    "--deployment", "dep/place-fork", "--tenant", "golden")
            launcher_env = external_bucket_env(env, bucket)
            settings = [
                f"host.control_listen={free_address()}",
                "host.bucket.cred=sealed:fleet_bucket",
                "host.journal=" + FLEET_JOURNAL_PLAN,
                "host.journal.op_ms=5000",
                "host.journal.lanes=1,1048576",
                "host.journal.janitor_share=2147483648",
            ]
        else:
            recovery, _ = run_cli(hirsel, env, "secret", "recovery-public", binary_stdin=os.urandom(32))
            run_cli(hirsel, env, "secret", "init", "--state", state, "--recovery-recipient", recovery.strip())
            if backing == "local_bucket":
                run_cli(hirsel, env, "store", "custody-init", "--state", state,
                        "--deployment", "dep/place-fork", "--tenant", "golden")
            launcher_env = dict(env)
            settings = [f"host.control_listen={free_address()}"] if backing == "local_bucket" else []
        if recorded:
            launcher_env = dict(launcher_env, HIRSEL_RECORD=str(work / "fork.tape"))
        idle_ms = 4000 if (is_bucket and not recorded) else 300000
        stack.enter_context(running_launcher(
            hirsel, state, launcher_env, work / "launcher.log", idle_ms=idle_ms, settings=settings,
        ))
        run_cli(hirsel, env, "secret", "set", SECRET_NAME, binary_stdin=SECRET_VALUE)
        run_cli(hirsel, env, "host", "quota", "set", "golden", "--groups", "4", "--live", "4",
                "--fork-capture-bytes", "134217728", "--fork-reseal-bytes", "134217728",
                "--fork-job-capture-bytes", "134217728", "--fork-job-reseal-bytes", "134217728",
                "--fork-workers", "1")
        submitted = run_json(hirsel, env, "deploy", app_dir, *deploy_args, "--code-store", code_store, "--wait",
                "--approve", "held", "--json",
                "--set", f"deploy.listen.hub={addr}", "--set", f"deploy.listen.sidecar={free_address()}",
                "--set", 'deploy.arguments.sidecar=["--tag","sidecar-app"]', expected_code=75)
        if is_bucket:
            from operator_fixture import pin_host

            until("founder not enrolled", lambda: run_json(hirsel, env, "host", "show", "--json")["result"]["node"] == "1")
            identity = pin_host(state, work / "pin.hcfg")
            catalog = struct.pack("<QQ", int(identity[:16], 16), int(identity[16:], 16))
            for idx, root in enumerate(submitted["result"]["roots"], start=1):
                operation = root["operation"]
                assert root["outcome"]["kind"] == "AwaitDecision", root
                assert root["result"]["facts"]["stage"] == "creation", root
                admit = decide(hirsel, env, operation, root, "Approve", expected_code=75)
                assert admit["operation"]["id"] == operation, admit
                assert admit["outcome"]["kind"] == "AwaitDecision", admit
                assert admit["result"]["facts"]["stage"] == "admission", admit
                place_reviewed(hirsel, env, state, catalog, operation, root["group"], admit, idx,
                               unreviewed_control=idx == 1)
        else:
            for root in submitted["result"]["roots"]:
                approve_creation(hirsel, env, root)
        def diag(group=None):
            parts = []
            for label, cmd in [
                ("hub", ("status", "--group", "hub", "--json")),
                ("sidecar", ("status", "--group", "sidecar", "--json")),
                *([(group, ("status", "--group", group, "--json"))] if group else []),
                ("host", ("host", "show", "--json")),
                *((f"op {root['operation']}", ("op", "get", root["operation"], "--json"))
                  for root in submitted["result"]["roots"]),
            ]:
                try:
                    parts.append(f"{label}: {json.dumps(run_json(hirsel, env, *cmd))}")
                except Exception as exc:
                    parts.append(f"{label}: <{exc}>")
            for name in dict.fromkeys(["hub", group] if group else ["hub"]):
                try:
                    logs, _ = run_cli(hirsel, env, "logs", "--group", name, "--json")
                    parts.append(f"{name} logs:\n" + "\n".join(logs.splitlines()[-8:]))
                except AssertionError as exc:
                    parts.append(f"{name} logs: <{exc}>")
            if bucket is not None:
                parts.append(f"simulator denials: {bucket.denied[-12:]}")
                place_replies = [row for row in bucket.writer_responses if "/place/" in row[1]]
                parts.append(f"simulator Place replies: {place_replies[-12:]}")
            log = work / "launcher.log"
            if log.is_file():
                output = log.read_text(errors="replace")
                refusals = [line for line in output.splitlines() if "fork " in line and " refused " in line]
                parts.extend(refusals[-8:])
                parts.append(f"launcher.log:\n{output[-4000:]}")
            return "\n".join(parts)

        wait_ready(addr, on_fail=diag)
        hub = run_json(hirsel, env, "status", "--group", "hub", "--json")["result"]
        item = next(row for row in hub["class_rollouts"] if row["param"] == "items")
        module = state / "objects/modules" / item["assembly"]

        def usage():
            return run_json(hirsel, env, "host", "quota", "get", "golden", "--json")["result"]["usage"]

        def route(action, **headers):
            return http_json(f"{http}/{action}", method="POST",
                             headers={f"X-Item-{k}": v for k, v in headers.items()})

        def service(reach, *, wait=True):
            path = re.search(r"(/place/[^/]+)/hirsel$", reach["base"]).group(1)
            group = path.rsplit("/", 1)[-1]
            if wait:
                wait_ready(addr, prefix=path, on_fail=lambda: diag(group))
            return f"ws://{addr}{path}/hirsel", group

        def write(url, value):
            assert ws_call(hirsel, env, module, url, "main/write_kv", json.dumps(["key", value])) == f"item-v1:{value}"

        def read(url):
            return ws_query(hirsel, env, module, url, "main/read_kv", "key")["value"]

        if is_bucket and not recorded:
            class_history_law(hirsel, env, state, work / "pin.hcfg", hub["incarnation"], backing)

        initial = route("spawn", Key="source", Seed="parent-seed")
        assert initial["status"] == "created", initial
        parent, parent_group = service(initial)
        write(parent, "before")
        if is_bucket and not recorded:
            # Let the streamed parent idle out so its first cut signs the base MANIFEST
            # via SlotSign, then wake it so serves_fork_source holds on this host.
            until(
                "parent did not idle to cut a signed base",
                lambda: run_json(hirsel, env, "status", "--group", parent_group, "--json")["result"]["health"] != "Serving",
                limit=60.0,
            )
            assert read(parent) == "before"
            until(
                "parent did not wake after streamed cut",
                lambda: run_json(hirsel, env, "status", "--group", parent_group, "--json")["result"]["health"] == "Serving",
                limit=60.0,
            )
            wait_ready(addr, on_fail=diag)
        before = usage()
        assert route("fork", Key="dest", Parent="source", Scope="dest") == {"status": "denied"}
        after = usage()
        for field in ("groups", "fork_workers", "fork_capture_bytes", "fork_reseal_bytes"):
            assert before[field] == after[field], (field, before, after)
        assert [row["key"] for row in http_json(f"{http}/children")] == ["source"]
        args = {"Key": "dest", "Parent": "source"}

        observations = []

        def fork_rows(table):
            try:
                rows = run_json(hirsel, env, "store", "rows", state / "catalog", "platform." + table,
                                "--limit", "4", "--json")["result"]["rows"]
                projected = []
                for row in rows:
                    value = row["value"]
                    fields = ("destination", "refusal", "place", "failed", "role")
                    kept = {key: value[key] for key in fields if key in value}
                    if "IssuedNumber" in value:
                        reservation, proof = value["IssuedNumber"]
                        kept.update(place=reservation["place"], held=proof is not None)
                    if "Parent" in value.get("origin", {}):
                        holder, _lapsed = value["origin"]["Parent"]
                        kept.update(holder=holder["holder"], issued=holder["issued"],
                                    settled=holder["settled"] is not None)
                    for key in ("settled", "pinned", "pin", "answer", "keys", "published",
                                "inspection", "founded", "seat", "order"):
                        if key in value:
                            kept[key] = value[key] is not None
                    projected.append(kept)
                return projected
            except (AssertionError, AttributeError, KeyError, TypeError) as exc:
                return str(exc)[-400:]

        def observe_fork_source():
            if is_bucket:
                snapshot = {name: fork_rows(name) for name in ("fork_jobs", "bucket_fork_sources")}
                if snapshot not in observations:
                    observations.append(snapshot)

        def fork_stages():
            tables = ("fork_jobs", "bucket_fork_sources", "bucket_founders", "fork_numbers", "bucket_fork_readers")
            status = run_json(hirsel, env, "status", "--group", parent_group, "--json")["result"]
            return {**{table: fork_rows(table) for table in tables}, "observations": observations,
                    "parent_health": status["health"], "parent_generation": status["generation"]}

        if recorded:
            blobs_dir = state / "bucket/blobs"
            blobs_before = set(blobs_dir.rglob("*")) if blobs_dir.is_dir() else set()

            def terminal_fork_result():
                reply = route("fork", **args)
                if reply == {"status": "busy"}:
                    observe_fork_source()
                    return None
                return reply

            try:
                result = until("recorded fork returned only Busy", terminal_fork_result)
                assert result == {"refused": UNSUPPORTED_REFUSAL_HEX}, result
            except AssertionError as err:
                raise AssertionError(f"{err}; Catalog rows: {fork_stages()}\n{diag()}") from err
            assert [row["key"] for row in http_json(f"{http}/children")] == ["source"]
            if (state / "forks").is_dir():
                assert not any((state / "forks").glob("bucket-*"))
            assert "ForkLinkOffered" not in (work / "launcher.log").read_text(errors="replace")
            if blobs_dir.is_dir():
                assert set(blobs_dir.rglob("*")) == blobs_before
            print(f"place_fork_law[{backing}:recorded]: PASS", flush=True)
            return
        fork_from = len(bucket.requests) if bucket is not None else 0
        old_heads = set(bucket.objects) if bucket is not None else set()
        result = route("fork", **args)
        if result.get("status") == "busy":
            # The caller leaves after the first handoff. Only a read-only list
            # observes publication. A second ensure must recognize that birth.
            def published():
                observe_fork_source()
                return any(row["key"] == "dest" for row in http_json(f"{http}/children"))

            try:
                until("fork remained pending after the caller left", published)
            except AssertionError as err:
                raise AssertionError(f"{err}; Catalog rows: {fork_stages()}\n{diag()}") from err
            result = route("fork", **args)
            assert result.get("status") == "exists", result
        else:
            assert result.get("status") == "created", result
        if bucket is not None:
            fork_requests = [r for r in bucket.requests[fork_from:] if not r[2].startswith("fleet/control/") and r[2]]
            assert any(method == "PUT" and key.startswith("fleet/place/") and key.endswith("/head")
                       and key not in old_heads for _, method, key, _ in fork_requests), fork_requests
            assert all(role == "expiry" for role, *_ in fork_requests), [
                r for r in fork_requests if r[0] != "expiry"
            ]
        child, child_group = service(result, wait=not is_bucket)
        assert parent_group != child_group
        # The first Wire upgrade must wake the Bucket fork and read its inherited value.
        # A readiness probe would issue its own arrivals before the upgrade.
        try:
            assert read(child) == "before"
        except AssertionError as err:
            raise AssertionError(f"{err}\n{diag(child_group)}") from err
        ids = [run_json(hirsel, env, "status", "--group", g, "--json")["result"]["store_id"]
               for g in (parent_group, child_group)]
        assert all(ids) and ids[0] != ids[1], ids
        def reclaimed():
            current = usage()
            assert int(current["groups"]) == int(before["groups"]) + 1, current
            return all(current[k] == "0" for k in ("fork_workers", "fork_capture_bytes", "fork_reseal_bytes"))
        until("founder scratch remained charged", reclaimed)
        write(parent, "parent-only")
        assert read(child) == "before"
        write(child, "child-only")
        assert read(parent) == "parent-only"
        if backing == "fleet_bucket":
            deadline = str(int(time.time() * 1000) + 600000)

            def pinned_cut():
                reply = route("pin", Parent="source", Until=deadline)
                if reply.get("status") == "busy":
                    return False
                assert reply.get("cut"), reply
                return reply["cut"]

            try:
                pinned = until("Promotable resolve did not pin the source", pinned_cut)
            except AssertionError as err:
                raise AssertionError(f"{err}; cut resolves: {fork_rows('cut_resolves')}\n{diag(parent_group)}") from err
        assert route("remove", Key="source") is True
        assert route("fork", **args) == {"status": "exists", "base": result["base"]}
        assert read(child) == "child-only"
        assert [row["key"] for row in http_json(f"{http}/children")] == ["dest"]
        if backing == "fleet_bucket":
            def fork_retired():
                reply = route("fork", Key="from-cut", Parent="source", Cut=pinned)
                if reply.get("status") == "busy":
                    return False
                assert reply.get("status") in ("created", "exists"), reply
                return reply

            try:
                published = until("fork from the retired parent's cut did not publish", fork_retired)
            except AssertionError as err:
                tables = ("fork_jobs", "bucket_fork_sources", "fork_numbers", "bucket_founders")
                rows = {table: fork_rows(table) for table in tables}
                raise AssertionError(f"{err}; Catalog rows: {rows}\n{diag()}") from err
            from_cut, _ = service(published)
            assert read(from_cut) == "parent-only"
        if is_bucket:
            # Publication hands the founder's attempt-private scratch to the drain.
            until("founder scratch outlived publication",
                  lambda: not any((state / "forks").glob("bucket-*")))
        if bucket is not None:
            assert not bucket.denied, bucket.denied
    print(f"place_fork_law[{backing}]: PASS", flush=True)


if __name__ == "__main__":
    hirsel = (Path(sys.argv[1]) if len(sys.argv) > 1
              else Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]) / "hirsel").resolve()
    backing = os.environ.get("HIRSEL_FORK_BACKING", "directory")
    recorded = os.environ.get("HIRSEL_FORK_RECORDED") == "1"
    with tempfile.TemporaryDirectory(prefix=f"{backing}-fork-", dir=os.environ.get("HIRSEL_OPERATOR_TEST_ROOT")) as tmp:
        place_fork_law(hirsel, Path(tmp), backing, recorded=recorded)
