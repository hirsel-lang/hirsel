"""Measure serial calls from a Hub Place to its class child over a Tier 0 link, a Tier 1
link and the public route."""

import argparse
from contextlib import ExitStack, nullcontext
from hashlib import file_digest
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).absolute().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(ROOT / path) for path in ("tools", "core/tools", "tools/tests", ".")]

from perf_board import nightly, wire
from perf_producer import digest
from scratch_xdg import scratch_xdg

ROWS = nightly.CROSS_PLACE_ROWS
ARMS = nightly.CROSS_PLACE_ARMS
TENANT = "cross-place"
WARMUP = 16
SAMPLES = 128
N_PLACE = 1048576
BUILD_LIMIT = 2147483648
NETWORK = "Net=Listen 127.0.0.0/8 0-65535;Connect 127.0.0.0/8 1024-65535"
SOURCES = ("hirsel.hcfg", "place.hirsel", "probe.hirsel", "workload.hirsel")
# The carrier each arm's launcher must mint for the caller's one link; the public arm mints none.
MINTED = {"tier0": "Tier 0", "tier1": "Tier 1", "public": None}
MINT = re.compile(r"^hirsel host: link to registration \d+: (Tier [01])$")
METHOD = {
    "version": 2, "warmup": WARMUP, "samples": SAMPLES,
    "placement": "Hub caller; callee a class child, packed beside it (tier0, public) or in its own process (tier1)",
    "transport": "serial warm Wire over a places.wire link (tier0, tier1) or the public loopback route (public)",
    "disk": "Directory", "place_backend": "cranelift",
    "value": "seeded u64 cell", "probe_poll_ms": 10,
    "durability": "durable caller step, recovered callee write, durable caller fold",
}


def hash_file(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def write_json(path, value):
    path.write_bytes(wire.canonical(value) + b"\n")


def prepare(toolchain, kit):
    """Build the release probe and both recipes with the staged release toolchain."""
    kit.mkdir()
    prefix = kit / "toolchain"
    shutil.copytree(toolchain, prefix, symlinks=True)
    hirsel = prefix / "hirsel"
    meta = kit / "recipes.json"
    code = kit / "code"
    with tempfile.TemporaryDirectory(prefix="cross-place-build-") as scratch:
        work = Path(scratch)
        source = work / "source"
        source.mkdir()
        for name in SOURCES:
            shutil.copyfile(HERE / name, source / name)
        env = os.environ | {"HIRSEL_JOBS": "2", "HIRSEL_MEMORY_LIMIT": "2G", "HIRSEL_NO_RESIDENT": "1",
                            "XDG_CONFIG_HOME": str(work / "config")}
        if "HIRSEL_CACHE_DIR" not in env:
            env |= scratch_xdg(work / "cache", work / "state")
        common = [hirsel, "build", source, "--release", "--set", f"build.root_limit={BUILD_LIMIT}",
                  "--grant", "Clock", "--grant", "Random", "--grant", "Tasks"]
        place = [*common, "--backend", METHOD["place_backend"], "--emit", "recipe", "--code-store", code,
                 "--set", f"place.n_place={N_PLACE}", "--dir", "."]
        recipes = {
            "caller": [*place, "--entry", "local/cross_place@1/place/caller", "--grant", NETWORK,
                       "--grant", "Telemetry", "--grant", "Process", "--grant", "Stderr"],
            "callee": [*place, "--entry", "local/cross_place@1/place/callee"],
        }
        for name, command in recipes.items():
            recipes[name] = subprocess.check_output(command, cwd=work, env=env, text=True).strip()
            wire.digest(recipes[name], f"{name} recipe")
        subprocess.run([*common, "--grant", NETWORK, "--backend", "llvm", "--entry", "local/cross_place@1/probe/main",
                        "--grant", "Stdout", "-o", kit / "probe"], cwd=work, env=env, check=True)
    write_json(meta, recipes)
    files = {path.relative_to(kit).as_posix(): hash_file(path)
             for path in (hirsel, kit / "probe", meta)}
    write_json(kit / "kit.json", {"suite": "cross-place", "peers": {}, "files": files,
                                 "identities": METHOD})


def inputs(kit, locked):
    """Validate the locked images and method before the nightly lease starts."""
    wire.object_fields(locked, {"suite", "peers", "files", "identities"})
    wire.require(locked["suite"] == "cross-place" and locked["peers"] == {}
                 and locked["identities"] == METHOD, "foreign cross-Place method")
    for image in ("toolchain/hirsel", "probe"):
        wire.require(os.access(kit / image, os.X_OK) and image in locked["files"], f"missing {image}")
    recipes = wire.decode((kit / "recipes.json").read_bytes())
    wire.object_fields(recipes, {"caller", "callee"})
    wire.require("recipes.json" in locked["files"], "recipes are not locked")
    for name, recipe in recipes.items():
        wire.digest(recipe, f"{name} recipe")
    return {row: (digest((row, METHOD)), None) for row in ROWS}


def stack(recipes):
    """The Hub caller and the callee Template its two classes pin: `near` births share the
    caller's tenant pool, `apart` births run in their own process."""
    package = ('name: "local/cross_place", version: "1.0.0", min_hirsel: "0.5.0", charge: ChargeV1, '
               'sources: [("place.hirsel", "place"), ("probe.hirsel", "probe"), ("workload.hirsel", "workload")], '
               'dependencies: [("std", Toolchain(package: "std", major: 1, authority: [])), '
               '("store", Toolchain(package: "store", major: 1, authority: [])), '
               '("runner", Toolchain(package: "runner", major: 1, authority: []))]')
    classes = ", ".join(
        f'Class(param: "{param}", code: Pinned("callee"), children: 1, retire: Keep{room})'
        for param, room in (("near", ""), ("apart", ", room: Some(Process)")))
    return (f'pkg_v1.Stack(members: [\n'
            f'("caller", StackMember(role: Root, recipe: Some("{recipes["caller"]}"), tenant: Some("{TENANT}"), '
            f'trusted: Some(true), package: Package({package}, program: Some(Program()), '
            f'deploy: Some(Deploy(places: [{classes}], tenant: Some("{TENANT}"), trusted: Some(true)))))),\n'
            f'("callee", StackMember(role: Template, recipe: Some("{recipes["callee"]}"), '
            f'package: Package({package}, program: Some(Program(grants: Some([Dir("."), Clock, Random, Tasks]))), '
            f'deploy: Some(Deploy(places: []))))),\n])\n')


def deploy(hirsel, state, work, env, recipes, code):
    """Deploy the Stack and wait for the caller to serve; returns its Wire port."""
    from operator_fixture import pin_host
    from tools.tests.fleet_deploy_delivery import address, until

    pin = work / "context.hcfg"
    pin_host(state, pin)
    manifest = work / "stack.hcfg"
    manifest.write_text(stack(recipes))
    addr = address()
    command = [hirsel, "deploy", manifest, "--code-store", code, "--context", pin,
               "--set", f"deploy.listen.caller={addr}", "--wait", "--json"]
    done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=300)
    wire.require(done.returncode in (0, 75), f"the Stack deploy failed: {done.stdout} {done.stderr}")
    # The caller's creation, then its first admission, wait on the operator's approval.
    for row in json.loads(done.stdout)["result"]["roots"]:
        while row["outcome"]["kind"] == "AwaitDecision":
            stage = row["result"]["facts"]["stage"]
            wire.require(stage in ("creation", "admission"), f"unexpected hold: {row}")
            doc = f'host_v1.Decision(plan_digest: "{row["result"]["plan_digest"]}", verdict: Approve, entries: [])'
            decided = subprocess.run([hirsel, "op", "decide", row["operation"]["id"] if isinstance(row["operation"], dict)
                                      else row["operation"], "--context", pin, "--decision", "-", "--wait", "--json"],
                                     input=doc, env=env, capture_output=True, text=True, timeout=1800)
            wire.require(decided.returncode in (0, 75), f"the {stage} decision failed: {decided.stdout} {decided.stderr}")
            row = json.loads(decided.stdout)
        wire.require(row["outcome"]["kind"] == "Completed", f"the caller did not install: {row}")

    def serving():
        got = subprocess.check_output([hirsel, "status", "--group", "caller", "--context", pin, "--json"],
                                      env=env, timeout=15)
        return json.loads(got)["result"]["health"] == "Serving"

    until("the caller did not reach Serving", serving)
    return int(addr.rsplit(":", 1)[1])


def placement(host, arm):
    """The pack host, with the callee beside the caller, or in its own process for tier1."""
    from tools.tests.fleet_deploy_delivery import descendants, serving

    packs = [pid for pid, argv in descendants(host.pid) if Path(argv[0]).name == "pack_host"]
    own = serving(host)
    wire.require(len(packs) == 1 and len(own) == (arm == "tier1"),
                 f"{arm} expected one pack host and {int(arm == 'tier1')} dedicated callee, "
                 f"found {len(packs)} and {len(own)}")
    return packs[0], own


def minted(log):
    """The carriers the launcher minted, in order."""
    return [m.group(1) for line in log.splitlines() if (m := MINT.match(line))]


def session(kit, output, arm, warmup, samples, env, disk_root, place_cpu, activity):
    from tools.tests.fleet_deploy_delivery import process

    filesystem = subprocess.check_output(["stat", "-f", "-c", "%T", disk_root], text=True).strip()
    wire.require(filesystem not in ("tmpfs", "ramfs"), "Disk requires a disk-backed scratch directory")
    output.mkdir()
    with tempfile.TemporaryDirectory(prefix="hirsel-xp-", dir=disk_root) as scratch, ExitStack() as stack:
        work = Path(scratch)
        state = work / "host"
        state.mkdir(mode=0o700)
        env = env | {"XDG_CONFIG_HOME": str(work / "config"), "HIRSEL_NO_RESIDENT": "1"}
        hirsel = kit / "toolchain/hirsel"
        recipes = wire.decode((kit / "recipes.json").read_bytes())
        command = [hirsel, "dev", "launcher", "--control", state / "launcher.sock", "--state", state,
                   "--operator-listen", state / "operator.sock",
                   "--set", "host.max_places=4", "--set", "host.idle_ms=120000"]
        log_path = output / "launcher.log"
        log = stack.enter_context(log_path.open("wb"))
        if place_cpu is not None:
            command = ["taskset", "-c", str(place_cpu), *command]
        host = stack.enter_context(process(command, env, state / "operator.sock", stderr=log))
        port = deploy(hirsel, state, work, env, recipes, kit / "code")
        with (output / "stdout").open("wb") as out, (output / "stderr").open("wb") as err:
            with activity(arm) if activity else nullcontext():
                subprocess.run([kit / "probe", str(port), arm, str(warmup), str(samples)], cwd=work, env=env,
                               stdout=out, stderr=err, timeout=120, check=True)
        packed, own = placement(host, arm)
        log.flush()
        carriers = minted(log_path.read_text(errors="replace"))
        expected = [] if MINTED[arm] is None else [MINTED[arm]]
        wire.require(carriers == expected, f"{arm} minted {carriers}, expected {expected}")
        metrics = parse((output / "stdout").read_text(), samples, warmup)
        write_json(output / "receipt.json", {"arm": arm, "minted": carriers, "pack_pid": packed,
                                            "callee_pids": [int(pid) for pid in own], "place_cpu": place_cpu,
                                            "warmup": warmup, "samples": samples, "metrics": metrics})
        return metrics


def percentiles(values):
    ordered = sorted(values)
    return {f"p{p}_ns": ordered[math.ceil(len(ordered) * p / 100) - 1] for p in (50, 99)}


def parse(stdout, samples, warmup):
    """Refuse a partial, misordered, retried or non-durable turn trace."""
    wire.require(type(samples) is int and samples > 0 and type(warmup) is int and warmup > 0,
                 "warmup and sample counts must be positive")
    lines = [line.split() for line in stdout.splitlines()]
    wire.require(len(lines) == 2 * samples + 1 and lines[-1] == ["done", str(samples + warmup)],
                 "missing completion or wrong sample count")
    reads, writes = [], []
    for expected, line in zip(["read"] * samples + ["write"] * samples, lines[:-1]):
        width = 4 if expected == "read" else 9
        wire.require(len(line) == width and line[0] == expected, f"invalid {expected} sample")
        wire.require(all(field.isascii() and field.isdecimal() for field in line[1:]), "invalid probe counter")
        (reads if expected == "read" else writes).append(tuple(map(int, line[1:])))
    wire.require(len({version for _, _, version in reads}) == 1
                 and all(0 < start < end for start, end, _ in reads), "read committed or has invalid clocks")

    previous = None
    for index, (start, sent, returned, end, before, folded, callee, value) in enumerate(writes, warmup + 2):
        wire.require(0 < start < sent < returned < end, "write boundaries are out of order")
        wire.require(folded == before + 2 and value == index, "missing caller start, fold or callee write")
        wire.require(previous is None or callee == previous + 1, "callee write did not advance one version")
        previous = callee

    read = percentiles(end - start for start, end, _ in reads)
    write = percentiles(end - start for start, _, _, end, *_ in writes)
    for name, durations in (
        ("caller_started", [sent - start for start, sent, *_ in writes]),
        ("callee_wire", [returned - sent for _, sent, returned, *_ in writes]),
        ("caller_fold", [end - returned for _, _, returned, end, *_ in writes]),
    ):
        write[f"{name}_p50_ns"] = percentiles(durations)["p50_ns"]
    # Reuse the measured warm read as the transport control for the same payload.
    # The residual includes callee mutation work, so it estimates the durable path.
    write["transport_p50_ns"] = read["p50_ns"]
    write["durable_path_p50_ns"] = write["p50_ns"] - read["p50_ns"]
    wire.require(write["durable_path_p50_ns"] > 0, "write and transport control could not be separated")
    return dict(zip(ROWS, (read, write)))


def observe(kit, output, env, *, disk_root=Path("/var/tmp"), warmup=WARMUP, samples=SAMPLES,
            place_cpu=None, activity=None):
    output.mkdir(parents=True)
    rows = {row: {"outcome": "ok", "metrics": {}} for row in ROWS}
    try:
        for arm in ARMS:
            results = session(kit, output / arm, arm, warmup, samples, env, disk_root, place_cpu, activity)
            for row, metrics in results.items():
                rows[row]["metrics"].update({f"{arm}_{name}": val for name, val in metrics.items()})
    except (AssertionError, OSError, ValueError, subprocess.SubprocessError) as error:
        outcome = "timeout" if isinstance(error, subprocess.TimeoutExpired) else "invalid-oracle"
        reason = " ".join(str(error).split()) or type(error).__name__
        return {row: {"outcome": outcome, "reason": f"{arm} run failed. {reason}"} for row in ROWS}
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    build = sub.add_parser("prepare")
    build.add_argument("toolchain", type=Path)
    build.add_argument("kit", type=Path)
    smoke = sub.add_parser("smoke")
    smoke.add_argument("kit", type=Path)
    smoke.add_argument("output", type=Path)
    smoke.add_argument("--disk-root", type=Path, default=Path("/var/tmp"))
    args = parser.parse_args()
    if args.action == "prepare":
        prepare(args.toolchain.resolve(), args.kit.resolve())
        return 0
    results = observe(args.kit.resolve(), args.output.resolve(), os.environ.copy(),
                      disk_root=args.disk_root, warmup=2, samples=3)
    print(json.dumps(results, indent=2))
    return 0 if all(row["outcome"] == "ok" for row in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
