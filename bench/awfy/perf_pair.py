"""Measure one AB/BA or A/A window from locked release kits on the i9."""

import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import socket
import stat
import subprocess
import sys

import awfy_measure
import build
from bench_cpus import sibling_cpus, smt_activity
from perf_language import PINS, cases_for, evidence, runtime_id, runtime_metrics
import receipt

sys.path.insert(0, str(build.ROOT / "tools"))
sys.path.insert(0, str(build.ROOT / "bench/cross-place"))
import cross_place_bench
sys.path.insert(0, str(build.ROOT / "bench/perf-canary"))
from board_kits import CORE_STD_APPROVAL, CORE_STD_ARMS, CORE_STD_METHOD, CORE_STD_POLICY, CORE_STD_RUNNER
from perf_board import wire
from perf_board.nightly import IncompatibleMethod, KITS, PAIR_SCHEMA, i9_host, kit_inventory, verify_metric_contract
from perf_board_guest import calibrate
from perf_producer import digest
import pair_frames




class CoreStd:
    """The core-std family: the kit's native `core-std-bench` times every case of the kit's cases.json."""

    ROWS = tuple(f"core-std/{case['id']}" for case in json.loads((build.ROOT / "bench/core-std/cases.json").read_text()))

    @staticmethod
    def inputs(kit, locked):
        """Validate a locked core-std kit before the lease starts; {row: (contract, None)}."""
        wire.object_fields(locked, {"suite", "peers", "files", "identities"})
        wire.require(locked["suite"] == "core-std" and locked["peers"] == {}, "foreign core-std kit")
        if locked["identities"] != CORE_STD_METHOD:
            raise IncompatibleMethod("foreign core-std method")
        for image in (*CORE_STD_ARMS.values(), CORE_STD_RUNNER):
            wire.require(os.access(kit / image, os.X_OK) and image in locked["files"], f"missing {image}")
        for name in (CORE_STD_POLICY, "cases.json"):
            wire.require(name in locked["files"], f"missing {name}")
        cases = json.loads((kit / "cases.json").read_text())
        return {f"core-std/{case['id']}": (digest((f"core-std/{case['id']}", CORE_STD_METHOD)), None) for case in cases}

    @staticmethod
    def observe(kit, output):
        """Measure every case in place; {row: board sample}. A failed case fails its row only."""
        output.mkdir(parents=True, exist_ok=True)
        result = subprocess.run([kit / CORE_STD_RUNNER, CORE_STD_APPROVAL, "measure", ".", "--json"],
                                cwd=kit, capture_output=True, text=True)
        (output / "measure.json").write_text(result.stdout)
        (output / "measure.err").write_text(result.stderr)
        try:
            rows = json.loads(result.stdout)["rows"]
        except (ValueError, KeyError, TypeError):
            reason = f"core-std-bench exited {result.returncode}: {' '.join(result.stderr.split())[-400:]}"
            rows = {}
        else:
            reason = "not measured"
        return {row: rows.get(row, {"outcome": "invalid-oracle", "reason": reason}) for row in CoreStd.ROWS}


FAMILIES = {"frames": pair_frames, "cross-place": cross_place_bench, "core-std": CoreStd}


def tree_digest(kit):
    """Digest of every entry under `kit`: its path, kind, executable bit and content or link target."""
    entries = []
    for directory, names, files in os.walk(kit, followlinks=False):
        for name in [*names, *files]:
            path = Path(directory, name)
            mode = path.lstat().st_mode
            relative = path.relative_to(kit).as_posix()
            if stat.S_ISLNK(mode):
                entries.append([relative, "link", False, sha256(os.readlink(path).encode()).hexdigest()])
            elif stat.S_ISREG(mode):
                entries.append([relative, "file", bool(mode & stat.S_IXUSR), build.sha256(path)])
            else:
                wire.require(stat.S_ISDIR(mode), f"kit holds an unsupported file type at {relative}")
    return sha256(wire.canonical(sorted(entries))).hexdigest()


def inputs(root, arm, *, parent=False):
    """Return the full pin digest, runnable rows and reasons for any unavailable parent rows."""
    wire.object_fields(arm, {"commit", "kits"})
    wire.digest(arm["commit"], "kit source", (40,))
    names = kit_inventory(arm["kits"], parent=parent)
    plans, manifests = {}, {}
    missing = {row: f"missing base kit for {name}" for name, family in FAMILIES.items()
               if name not in names for row in family.ROWS}
    for name in names:
        asset = arm["kits"][name]
        wire.object_fields(asset, {"path", "tree", "manifest", "action", "producer", "source_commit"})
        wire.require(asset["source_commit"] == arm["commit"], "kit was produced for a different source commit")
        wire.digest(asset["action"], "kit action")
        wire.text(asset["producer"], "original kit execution")
        relative = Path(asset["path"])
        kit = (root / relative).resolve()
        wire.require(not relative.is_absolute() and kit.is_relative_to(root), "kit escaped staged inputs")
        wire.require(build.sha256(kit / "kit.json") == wire.digest(asset["manifest"], "kit manifest"),
                     "kit manifest differs from dispatched action output")
        # The tree digest also sees files kit.json does not name: extra, missing or with another mode.
        wire.require(tree_digest(kit) == wire.digest(asset["tree"], "kit tree"),
                     f"{name} kit tree differs from the produced kit")
        locked = receipt.read(kit / "kit.json")
        wire.require(locked["suite"] == name, "foreign workload fixture")
        for path, digest_value in locked["files"].items():
            file = (kit / path).resolve()
            wire.require(file.is_relative_to(kit) and build.sha256(file) == digest_value,
                         f"prepared {path} differs from its locked input")
        manifests[name] = {key: asset[key] for key in ("tree", "manifest", "action", "producer", "source_commit")}
        if name in FAMILIES:
            family = FAMILIES[name]
            try:
                rows = family.inputs(kit, locked)
            except IncompatibleMethod as error:
                if not parent:
                    raise
                missing.update(dict.fromkeys(family.ROWS, str(error)))
            else:
                wire.require(tuple(rows) == tuple(family.ROWS), f"{name}: incomplete workload inventory")
                plans |= rows
            continue
        wire.require(locked["peers"][name] == PINS[name], "foreign workload fixture")
        release = locked["release"]
        for suite, identities in locked["identities"].items():
            directory = kit / ("arena" if suite == "arena" else "awfy")
            config = directory / "run.js" if suite == "arena" else None
            upstream = kit / "upstream" if suite != "arena" else None
            workloads = cases_for(suite, directory, upstream, config)
            expected = awfy_measure.EXPECTED[awfy_measure.SUITES[suite]]
            wire.require(len(workloads) == len(identities) and set(identities) == {case for case, _ in workloads}
                         == set(expected),
                         f"{suite}: staged workload inventory differs from the oracle")
            for case, commands in workloads:
                command, marker = commands["hirsel"]
                identity = identities[case]
                record = identity["build_record"]
                wire.require(identity["mode"] == "release" and "--release" in record["flags"]
                             and record["accepted"] is True and record["linked"] is True
                             and all(identity[key] == release[key] for key in ("compiler_sha256", "runtime_archive_sha256")),
                             f"{suite}/{case}: missing matching release build")
                wire.require((identity["argv"], identity["marker"], identity["image_sha256"]) ==
                             ([f"./{command[0].name}", *map(str, command[1:])], marker.decode(),
                              build.sha256(command[0])) and os.access(command[0], os.X_OK),
                             f"{suite}/{case}: executable or oracle differs from the release kit")
                method = tuple(identity[key] for key in ("argv", "marker", "fixture_sha256", "mode", "flags"))
                plans[runtime_id(suite, case)] = (digest((2, method)), identity | {
                    "cwd": str(directory), "line_marker": True})
    wire.require(all(any(name.startswith(prefix) for name in plans) for prefix in ("awfy/", "pool/", "arena/")),
                 "nightly kit omitted an expected workload family")
    return digest(manifests), plans, missing


def request_kit(plan, arm, name):
    return (plan.resolve().parent / arm["kits"][name]["path"]).resolve()


def observe_compute(case, identity, location, env, siblings):
    run = receipt.observe(identity, location, env, siblings, cycles=True, label=case)
    evidence(location / "qualification.json", {"row": case, "identity": identity, "sample": run})
    try:
        values = runtime_metrics(run)
    except ValueError as error:
        outcome = ("counter-unavailable" if run["status"] in ("inactive-counter", "missing-counter")
                   else "timeout" if run["status"] == "timeout" else "invalid-oracle")
        return {"outcome": outcome, "reason": " ".join(str(error).split())}
    verify_metric_contract(case, values)
    return {"outcome": "ok", "metrics": values}


def acquire(plan, destination, *, preflight=False, started_at=None, expected_plan=None):
    raw_plan = plan.read_bytes()
    plan_hash = sha256(raw_plan).hexdigest()
    if expected_plan is not None:
        wire.require(plan_hash == expected_plan, "pair plan changed after preflight")
    request = wire.decode(raw_plan)
    wire.object_fields(request, {"lease", "order", "reservation", "arms"})
    wire.uuid(request["lease"], "pair lease")
    wire.require(request["order"] in (["base", "head"], ["head", "base"]), "unsupported arm order")
    host = i9_host()
    reservation = request["reservation"]
    wire.require(reservation.get("cpus") == {"measure": [4]} and reservation.get("hostname") == host
                 and reservation.get("slice") == "hirsel_perf.slice" and reservation.get("physical") is True,
                 "timed pair requires the configured i9 host's physical CPU 4 reservation")
    wire.object_fields(request["arms"], {"base", "head"})
    base, head = (request["arms"][name]["commit"] for name in ("base", "head"))
    staged = {name: inputs(plan.resolve().parent, arm, parent=name == "base" and base != head)
              for name, arm in request["arms"].items()}
    missing = staged["base"][2]
    wire.require(staged["base"][1].keys() | missing.keys() == staged["head"][1].keys(),
                 "arms have different workload inventories")
    if base == head:
        wire.require(staged["base"][0] == staged["head"][0], "A/A uses different release kit outputs")
    if preflight:
        return {"base": base, "head": head, "workloads": len(staged["head"][1]),
                "rows": sorted(staged["head"][1]),
                **({"missing_base": missing} if missing else {}),
                "kits": {name: staged[name][0] for name in staged}, "reservation": digest(reservation)}
    wire.utc(started_at)
    wire.require(socket.gethostname() == host, "physical pairs require the configured i9 host")
    wire.require(float(Path("/proc/loadavg").read_text().split()[0]) < 1, "i9 load1 is at least 1")
    facts = calibrate(reservation)
    cpu = facts["cpus"]["measure"][0]
    os.sched_setaffinity(0, {cpu})
    siblings = sibling_cpus((cpu,))
    destination.mkdir()
    raw = destination / "raw"
    raw.mkdir()
    evidence(destination / "plan.json", request)
    env = build.capped_env(raw) | {"LC_ALL": "C"}
    boot = Path("/proc/sys/kernel/random/boot_id").read_text().strip()
    method = {name: facts[name] for name in ("cpu", "kernel", "governors", "visible_smt_siblings", "reserved_cpus")}
    method["host"] = host
    method["microcode"] = Path(f"/sys/devices/system/cpu/cpu{cpu}/microcode/version").read_text().strip()
    evidence(destination / "host.json", facts | {"boot": boot, "method": method})
    place_cpus = set(facts["reserved_cpus"]) - {cpu} - set(siblings)
    wire.require(bool(place_cpus), "the reservation has no second physical core for the Frames Place")
    for arm in request["arms"].values():
        awfy = request_kit(plan, arm, "awfy")
        awfy_measure.answer_controls(awfy / "awfy", awfy / "upstream", awfy_measure.case_images(
            awfy_measure.answer_cases(awfy / "awfy", awfy / "upstream"), ("hirsel",)))
    arms = {}
    for name in request["order"]:
        kit_id, cases, _ = staged[name]
        output = raw / name
        output.mkdir()
        samples = {row: {"contract": staged["head"][1][row][0], "outcome": "incomparable", "reason": reason}
                   for row, reason in missing.items()}
        frames = {}
        cross_place = {}
        core_std = {}
        for index, (case, (contract, identity)) in enumerate(cases.items()):
            if case in missing:
                continue
            if case.startswith("frames/"):
                frames[case] = contract
                continue
            if case in cross_place_bench.ROWS:
                cross_place[case] = contract
                continue
            if case in CoreStd.ROWS:
                core_std[case] = contract
                continue
            samples[case] = {"contract": contract} | observe_compute(case, identity, output / f"{index:03d}", env, siblings)
        if frames:
            frames_kit = request_kit(plan, request["arms"][name], "frames")
            observed = pair_frames.observe(frames_kit, output / "frames", env, cpu, min(place_cpus), siblings)
            samples |= {row: {"contract": contract} | observed[row] for row, contract in frames.items()}
        if cross_place:
            cross_kit = request_kit(plan, request["arms"][name], "cross-place")
            place_cpu = min(place_cpus)
            cross_siblings = sibling_cpus((cpu, place_cpu))
            observed = cross_place_bench.observe(
                cross_kit, output / "cross-place", env, place_cpu=place_cpu,
                activity=lambda arm: smt_activity(cross_siblings, f"cross-place/{arm}"))
            samples |= {row: {"contract": contract} | observed[row] for row, contract in cross_place.items()}
        if core_std:
            observed = CoreStd.observe(request_kit(plan, request["arms"][name], "core-std"), output / "core-std")
            samples |= {row: {"contract": contract} | observed[row] for row, contract in core_std.items()}
        arms[name] = {"kit_sha256": kit_id, "release_platform": "//tools/buck2:release", "samples": samples}
    result = {"schema": PAIR_SCHEMA, "lease": request["lease"], "base": base, "head": head,
              "mode": "aa" if base == head else "ab", "host": host, "boot": boot,
              "environment": digest(method), "started_at": started_at, "order": request["order"],
              "arms": arms}
    evidence(destination / "acquisition.json", result)
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    pair = commands.add_parser("pair")
    pair.add_argument("plan", type=Path)
    pair.add_argument("destination", type=Path)
    pair.add_argument("--preflight", action="store_true")
    pair.add_argument("--lease-start")
    pair.add_argument("--plan-sha256")
    args = parser.parse_args()
    result = acquire(args.plan, args.destination, preflight=args.preflight, started_at=args.lease_start,
                     expected_plan=args.plan_sha256)
    if args.preflight:
        print(wire.canonical(result).decode())
