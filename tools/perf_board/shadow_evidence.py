"""Read-only checks on the controller's existing plans, archives and sealed acquisitions."""

from datetime import date, timedelta
from hashlib import sha256
import subprocess
from tempfile import TemporaryFile

from perf_board import nightly, output, planner, wire
from perf_board.incremental import digest, partition
from perf_producer import digest as producer_digest


def read(path):
    return wire.decode(path.read_bytes())


def sources(revision):
    """Hash tracked bytes at the given revision, independent of the current checkout."""
    wire.digest(revision, "source revision", (40,))
    git = ["git", "-C", planner.ROOT]
    tree = subprocess.check_output([*git, "ls-tree", "-rz", revision])
    entries = []
    with TemporaryFile() as batch:
        for record in tree.split(b"\0")[:-1]:
            header, path = record.split(b"\t", 1)
            mode, kind, oid = header.split()
            wire.require(kind == b"blob", "unresolved repository dependency")
            batch.write(oid + b"\n")
            entries.append((path.decode(), mode.decode(), oid))
        batch.seek(0)
        files = []
        with subprocess.Popen([*git, "cat-file", "--batch"], stdin=batch, stdout=subprocess.PIPE) as blobs:
            try:
                for path, mode, oid in entries:
                    identity, kind, size = blobs.stdout.readline().split()
                    wire.require((identity, kind) == (oid, b"blob"), "missing source blob")
                    content = blobs.stdout.read(int(size))
                    wire.require(blobs.stdout.read(1) == b"\n", "truncated source blob")
                    files.append((path, mode, sha256(content).hexdigest()))
            finally:
                blobs.stdout.close()
            wire.require(blobs.wait() == 0, "source read failed")
    return partition(files), partition(item for item in files if item[0].startswith(("tools/", "bench/", "core/tools/")))


def ledger(state, night):
    day = date.fromisoformat(night)
    root = state / "nightly"
    with output.renderer_lock(state, wait=False):
        archive = root / "nights"
        history = sorted(path for path in archive.glob("*.json") if path.stem < night)
        latest = read(history[-1]) if history else {}
        anchor = None
        for path in reversed(history):
            record = read(path)
            if record["outcome"] in nightly.ANCHORS:
                anchor = record
                break
        days = [(day - timedelta(days=n)).isoformat() for n in range(1, nightly.DRIFT_NIGHTS)]
        slots = {key: nightly.read_json(archive / f"{key}.json", None) for key in days}
        eligible, failures = nightly.eligibility(root, latest)
        policy = nightly.read_json(root / "admission.json", {})
        for key, slot in slots.items():
            wire.require(slot is None or slot["night"] == key, "misdated history")
        current = read(root / "latest.json")
        wire.require(current == nightly.read_json(archive / (night + ".json"), latest), "latest/archive mismatch")
        return {"slots": slots, "latest": latest, "anchor": anchor, "eligible": eligible, "failures": failures,
                "policy": policy, "deployment": read(state / "deployment.json")}


def plans(root, night, base, head, reservation, expected=None):
    directory = root / "evidence" / night / "plans"
    requests, hashes = [], []
    for index in range(nightly.PAIR_COUNT):
        raw = (directory / f"plan-{index + 1}.json").read_bytes()
        plan = wire.decode(raw)
        wire.object_fields(plan, {"lease", "order", "reservation", "arms"})
        wire.uuid(plan["lease"], "lease")
        first = (date.fromisoformat(night).toordinal() + index) % 2 == 0
        wire.require(plan["order"] == (["base", "head"] if first else ["head", "base"])
                     and plan["reservation"] == reservation, "wrong window order or reservation")
        wire.object_fields(plan["arms"], {"base", "head"})
        wire.require(not requests or requests[0]["arms"] == plan["arms"], "window inputs changed")
        requests.append(plan)
        hashes.append(sha256(raw).hexdigest())
    wire.require(len({plan["lease"] for plan in requests}) == len(requests), "repeated lease")
    perf_pair, _ = planner._pair_tools()
    bundles, pins, contracts = {}, {}, {}
    for arm, commit in (("base", base), ("head", head)):
        request = requests[0]["arms"][arm]
        wire.require(request["commit"] == commit, "wrong producer revision")
        pins[arm] = {}
        for kit, asset in request["kits"].items():
            wire.require(kit in planner.KITS and asset["path"] == f"{arm}/{kit}/kit", "unexpected kit path")
            path = directory / asset["path"]
            wire.require(path.resolve(strict=True) == path.absolute(), "redirected kit")
            for link in path.rglob("*"):
                if link.is_symlink():
                    wire.require(link.resolve(strict=True).is_relative_to(path.absolute()), "escaping kit link")
            pins[arm][kit] = {k: v for k, v in asset.items() if k != "path"}
        bundles[arm], cases, _ = perf_pair.inputs(directory.resolve(), request)
        contracts[arm] = {row: value[0] for row, value in cases.items()}
    wire.require(list(contracts["head"].items()) == list(contracts["base"].items()), "inventory or contract changed")
    result = {"kits": bundles, "base": base, "head": head, "workloads": len(contracts["head"]),
              "rows": sorted(contracts["head"]),
              "reservation": producer_digest(reservation)}
    wire.require(expected is None or expected == [result] * nightly.PAIR_COUNT, "preflight mismatch")
    return {"plans": hashes, "pins": pins, "preflight": result, "contracts": [[r, c] for r, c in contracts["head"].items()]}


def verify_build(root, pins, commit):
    wire.require(read(root / "kits" / commit / "pins.json") == pins, "stored pins changed")
    producers = {asset["producer"] for asset in pins.values()}
    builds = [path.parent for path in (root / "evidence").glob("*/build/build-id")
              if {path.read_text().strip()} == producers]
    wire.require(len(builds) == 1, "missing or ambiguous build receipt")
    ran = (builds[0] / "what-ran.jsonl").read_text()
    for kit, pin in pins.items():
        wire.require(planner.action(ran, kit) == pin["action"] and pin["source_commit"] == commit,
                     "unverified action or producer")


def host_key(reservation, facts, pair):
    method = facts["method"]
    fields = {"cpu", "kernel", "governors", "visible_smt_siblings", "reserved_cpus"}
    wire.object_fields(method, fields | {"host", "microcode"})
    wire.require(all(method[key] == facts[key] for key in fields)
                 and pair["host"] == method["host"] == reservation["hostname"] == nightly.i9_host()
                 and facts["cpu"] == reservation["cpu"] and facts["core_kind"] == reservation["core_kind"]
                 and facts["boot"] == pair["boot"] and producer_digest(method) == pair["environment"]
                 and facts["cpus"] == reservation["cpus"] == {"measure": [4]}
                 and reservation["physical"] is True and reservation["slice"] == "hirsel_perf.slice"
                 and facts["governors"]["4"] == reservation.get("governor", facts["governors"]["4"]),
                 "unverified host method")
    siblings = set(facts["visible_smt_siblings"])
    reserved = set(facts["reserved_cpus"])
    places = reserved - {4} - siblings
    busy = facts["smt_busy_percent"]
    wire.require(places and reserved == set(reservation["reserved_cpus"]) and {4} | siblings <= reserved
                 and set(busy) == set(map(str, siblings))
                 and all(0 <= value <= reservation.get("max_smt_busy_percent", 0) for value in busy.values()),
                 "missing reserved core or SMT interference")
    counters = facts["counters"]["4"]
    events = ({"cpu_core/instructions/u", "cpu_core/cycles/u"} if facts["core_kind"].lower() in ("p", "p-core")
              else {"instructions:u", "cycles:u"})
    wire.require(set(counters) == events and all(c["active_percent"] == 100 and c["value"] > 0
                                                and c["running_ns"] > 0 for c in counters.values()),
                 "invalid calibration")
    return digest("host", [reservation, method, pair["environment"], pair["boot"], min(places)])


def receipts(root, hashes, mode):
    files = [root / "pairs" / (wire.digest(key, "pair") + ".json") for key in hashes]
    count = nightly.PAIR_COUNT if mode == "ab" else nightly.QUALIFY_COUNT
    pairs = nightly.windows(files, count, mode)
    wire.require([pair["receipt_sha256"] for pair in pairs] == hashes, "pair hash or order mismatch")
    return pairs


def epoch(root, record, inputs, reservation, pairs):
    evidence = root / "evidence" / record["night"]
    methods = set()
    for index, pair in enumerate(pairs, 1):
        acquisition = evidence / "box" / str(index) / "acquisition"
        plan = read(acquisition / "plan.json")
        wire.require(sha256(wire.canonical(plan)).hexdigest() == inputs["plans"][index - 1]
                     and pair["lease"] == plan["lease"] and pair["order"] == plan["order"]
                     and (pair["base"], pair["head"]) == (record["base"], record["head"])
                     and pair["started_at"][:10] == pair["restored_at"][:10] == record["night"]
                     and all(pair["arms"][arm]["kit_sha256"] == bundle
                             for arm, bundle in inputs["preflight"]["kits"].items()), "foreign sealed arm")
        methods.add(host_key(reservation, read(acquisition / "host.json"), pair))
    wire.require(len(methods) == 1, "host changed between windows")
    return methods.pop()


def validate_origin(snapshot, pairs, contracts):
    anchor, policy = snapshot["anchor"], snapshot["policy"]
    wire.require(snapshot["latest"]["outcome"] in ("unchanged", "complete")
                 and anchor["outcome"] == "complete" and not snapshot["failures"] and policy == snapshot["eligible"]
                 and not any(anchor[k] for k in ("suspects", "partial", "drift", "evicted", "stale", "retired", "failures")),
                 "unhealthy anchor or eligibility")
    wire.require(policy and set(anchor["compared"]) == set(policy) <= contracts.keys(), "admission roster changed")
    for pair in pairs:
        for arm in pair["arms"].values():
            wire.require({row: sample["contract"] for row, sample in arm["samples"].items()} == contracts,
                         "origin inventory changed")
    for row, rule in policy.items():
        wire.require(anchor["compared"][row] == {key: rule[key] for key in ("contract", "generation")}
                     and rule["environment"] == pairs[0]["environment"] and rule["contract"] == contracts[row]
                     and nightly.paired_samples(pairs, row, rule["contract"]) is not None, "unqualified origin")


def controls(root, policy, scratch):
    ladders = {}
    scratch.mkdir(parents=True, exist_ok=True)
    for row, rule in policy.items():
        pairs = receipts(root, rule["controls"], "aa")
        files = [root / "pairs" / (pair["receipt_sha256"] + ".json") for pair in pairs]
        ladders[row] = planner.bounds(row)
        wire.require(nightly.admit(scratch, row, ladders[row], files) == rule, "unverified admission policy")
    return ladders
