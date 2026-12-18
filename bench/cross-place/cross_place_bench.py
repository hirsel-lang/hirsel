"""Measure serial calls from a Hub Place to its class child over a Tier 0 link and a Tier 1
link, and to a separately hosted Place over ordinary Wire."""

import argparse
from contextlib import ExitStack, contextmanager, nullcontext
from hashlib import file_digest
import json
import math
import os
from pathlib import Path
import re
import select
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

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
SOURCES = ("hirsel.hcfg", "place.hirsel", "probe.hirsel", "workload.hirsel", "link_laws.hirsel")
# The carrier each arm's launcher must mint for the caller's one link; the public arm mints none.
# The hosted callee shares the caller's tenant pool, so no arm adds a process for it.
MINTED = {"tier0": "Tier 0", "tier1": "Tier 1", "public": None}
MINT = re.compile(r"^hirsel host: link to registration (\d+): (Tier [01])$")
METHOD = {
    "version": 4, "warmup": WARMUP, "samples": SAMPLES,
    "near_memory": BUILD_LIMIT, "apart_memory": BUILD_LIMIT,
    "publication": "kit sources and locked recipe hashes, published in the deployment's compiler cache",
    "placement": "Hub caller; callee a class child, packed beside it (tier0) or in its own process (tier1), "
                 "or a separately hosted Place packed beside it (public)",
    "transport": "serial warm Wire over a places.wire link (tier0, tier1) "
                 "or TCP to the hosted callee's own loopback listener (public)",
    "disk": "Directory", "place_backend": "cranelift",
    "value": "seeded u64 cell", "probe_poll_ms": 10,
    "durability": "durable caller step, recovered callee write, durable caller fold",
}


def hash_file(path):
    with path.open("rb") as source:
        return file_digest(source, "sha256").hexdigest()


def write_json(path, value):
    path.write_bytes(wire.canonical(value) + b"\n")


def publish(hirsel, work, env, *, laws=False):
    """Check the Place sources staged in `work` and publish the three recipes into its code store.

    A recipe that uses core work cursors assembles only against the compiler cache that
    checked its sources, so the launcher must run under this same `env`."""
    common = [hirsel, "build", work / "source", "--release", "--set", f"build.root_limit={BUILD_LIMIT}",
              "--grant", "Clock", "--grant", "Random", "--grant", "Tasks"]
    place = [*common, "--backend", METHOD["place_backend"], "--emit", "recipe", "--code-store", work / "code",
             "--set", f"place.n_place={N_PLACE}", "--dir", "."]
    callee = "law_callee" if laws else "callee"
    law_grants = []
    if laws:
        law_grants = ["--grant", "Net=Listen 127.0.0.1/32 0-65535", "--grant", "Process",
                      "--grant", "Stderr", "--grant", "Telemetry"]
    recipes = {
        "caller": [*place, "--entry", "local/cross_place@1/place/caller", "--grant", NETWORK,
                   "--grant", "Telemetry", "--grant", "Process", "--grant", "Stderr"],
        "callee": [*place, "--entry", f"local/cross_place@1/place/{callee}", *law_grants],
        "control": [*place, "--entry", "local/cross_place@1/place/control", "--grant", NETWORK,
                    "--grant", "Telemetry", "--grant", "Process", "--grant", "Stderr"],
    }
    for name, command in recipes.items():
        recipes[name] = subprocess.check_output(command, cwd=work, env=env, text=True).strip()
        wire.digest(recipes[name], f"{name} recipe")
    return common, recipes


def prepare(toolchain, kit, *, laws=False):
    """Build the release probe and lock the three recipes with the staged release toolchain."""
    kit.mkdir()
    prefix = kit / "toolchain"
    shutil.copytree(toolchain, prefix, symlinks=True)
    hirsel = prefix / "hirsel"
    meta = kit / "recipes.json"
    sources = kit / "source"
    sources.mkdir()
    for name in SOURCES:
        shutil.copyfile(HERE / name, sources / name)
    with tempfile.TemporaryDirectory(prefix="cross-place-build-") as scratch:
        work = Path(scratch)
        shutil.copytree(sources, work / "source")
        env = os.environ | {"HIRSEL_JOBS": "2", "HIRSEL_MEMORY_LIMIT": "2G", "HIRSEL_NO_RESIDENT": "1",
                            "XDG_CONFIG_HOME": str(work / "config")}
        if "HIRSEL_CACHE_DIR" not in env:
            env |= scratch_xdg(work / "cache", work / "state")
        common, recipes = publish(hirsel, work, env, laws=laws)
        subprocess.run([*common, "--grant", NETWORK, "--backend", "llvm", "--entry", "local/cross_place@1/probe/main",
                        "--grant", "Stdout", "-o", kit / "probe"], cwd=work, env=env, check=True)
    write_json(meta, recipes)
    files = {path.relative_to(kit).as_posix(): hash_file(path)
             for path in (hirsel, kit / "probe", meta, *(sources / name for name in SOURCES))}
    write_json(kit / "kit.json", {"suite": "cross-place", "peers": {}, "files": files,
                                 "identities": METHOD})


def inputs(kit, locked):
    """Validate the locked images and method before the nightly lease starts."""
    wire.object_fields(locked, {"suite", "peers", "files", "identities"})
    wire.require(locked["suite"] == "cross-place" and locked["peers"] == {}, "foreign cross-Place kit")
    for image in ("toolchain/hirsel", "probe"):
        wire.require(os.access(kit / image, os.X_OK) and image in locked["files"], f"missing {image}")
    if locked["identities"] != METHOD:
        raise nightly.IncompatibleMethod("foreign cross-Place method")
    if not {"recipes.json", *(f"source/{name}" for name in SOURCES)} <= locked["files"].keys():
        raise nightly.IncompatibleMethod("recipes or their sources are not locked")
    recipes = wire.decode((kit / "recipes.json").read_bytes())
    wire.object_fields(recipes, {"caller", "callee", "control"})
    for name, recipe in recipes.items():
        wire.digest(recipe, f"{name} recipe")
    return {row: (digest((row, METHOD)), None) for row in ROWS}


def render_app():
    """The Hub caller, the callee Template its two classes pin, and the hosted callee: `near`
    births share the caller's tenant pool, `apart` births run in their own process."""
    return (
        'pub fn compose() -> app.App {\n'
        '    let caller = app.place("caller", "caller")\n'
        '    let callee = app.template("callee", "callee")\n'
        '    let control = app.place("control", "control")\n'
        '\n'
        '    app.new("cross-place", [\n'
        '        app.host(caller),\n'
        '        app.host(control),\n'
        f'        app.class(caller, "near", app.pinned(callee), app.ClassPolicy(children: 1u64, memory: {METHOD["near_memory"]}u64, retire: app.Keep, room: app.Packed, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),\n'
        f'        app.class(caller, "apart", app.pinned(callee), app.ClassPolicy(children: 1u64, memory: {METHOD["apart_memory"]}u64, retire: app.Keep, room: app.Process, fork: false, origin: None, asset_bytes: 0, net_allowances: None, delegation: None)),\n'
        '    ])\n'
        '}\n'
    )


def stage_app(directory, *, laws=False):
    """Stage the cross-place `app.hirsel` workspace and clean member package manifests."""
    common = ('version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1, '
              'sources: [("main.hirsel", "main")], '
              'dependencies: [("std", Toolchain(package: "std", major: 1, authority: [])), '
              '("store", Toolchain(package: "store", major: 1, authority: [])), '
              '("runner", Toolchain(package: "runner", major: 1, authority: []))]')
    grants = 'Dir("."), Clock, Random, Tasks'
    if laws:
        grants += ', Net(Listen(cidr: "127.0.0.1/32", first_port: 0, last_port: 65535)), Process, Stderr, Telemetry'
    directory.mkdir(parents=True, exist_ok=True)
    (directory / "hirsel.hcfg").write_text('pkg_v1.Workspace(members: ["caller", "callee", "control"])\n')
    (directory / "app.hirsel").write_text(render_app())
    for member, pkg_name, program in (
        ("caller", "local/cross_place_caller", "Program()"),
        ("callee", "local/cross_place_callee", f"Program(grants: Some([{grants}]))"),
        ("control", "local/cross_place_control", "Program()"),
    ):
        member_dir = directory / member
        member_dir.mkdir(exist_ok=True)
        (member_dir / "hirsel.hcfg").write_text(
            f'pkg_v1.Package(name: "{pkg_name}", {common}, program: Some({program}))\n'
        )
        (member_dir / "main.hirsel").write_text("pub fn main() {}\n")
    return directory / "app.hirsel"


def deploy(hirsel, state, work, env, recipes, code, *, laws=False):
    """Deploy the App and wait for both hosted Places to serve; returns their Wire ports."""
    from operator_fixture import pin_host
    from tools.tests.fleet_deploy_delivery import address, until

    pin = work / "context.hcfg"
    pin_host(state, pin)
    app_dir = work / "app"
    stage_app(app_dir, laws=laws)
    addr, control = address(), address()
    command = [
        hirsel, "deploy", app_dir,
        "--recipe", f'caller={recipes["caller"]}',
        "--recipe", f'callee={recipes["callee"]}',
        "--recipe", f'control={recipes["control"]}',
        "--code-store", code, "--context", pin,
        "--set", f"deploy.tenant.caller={TENANT}",
        "--set", "deploy.trusted.caller=true",
        "--set", f"deploy.listen.caller={addr}",
        "--set", f"deploy.tenant.control={TENANT}",
        "--set", "deploy.trusted.control=true",
        "--set", f"deploy.listen.control={control}",
        "--wait", "--json",
    ]
    done = subprocess.run(command, env=env, capture_output=True, text=True, timeout=300)
    wire.require(done.returncode in (0, 75), f"the App deploy failed: {done.stdout} {done.stderr}")
    # Each creation, then the caller's first admission, waits on the operator's approval.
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
        wire.require(row["outcome"]["kind"] == "Completed", f"a hosted Place did not install: {row}")

    def serving(group):
        got = subprocess.check_output([hirsel, "status", "--group", group, "--context", pin, "--json"],
                                      env=env, timeout=15)
        return json.loads(got)["result"]["health"] == "Serving"

    for group in ("caller", "control"):
        until(f"the {group} did not reach Serving", lambda: serving(group))
    return tuple(int(each.rsplit(":", 1)[1]) for each in (addr, control))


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
    return [tier for _, tier in opens(log)]


def opens(log):
    return [match.groups() for line in log.splitlines() if (match := MINT.fullmatch(line))]


@contextmanager
def deployment(kit, output, env, disk_root, place_cpu=None, *, gate_writes=False, laws=False):
    from tools.tests.fleet_deploy_delivery import process

    filesystem = subprocess.check_output(["stat", "-f", "-c", "%T", disk_root], text=True).strip()
    wire.require(filesystem not in ("tmpfs", "ramfs"), "Disk requires a disk-backed scratch directory")
    output.mkdir()
    with tempfile.TemporaryDirectory(prefix="hirsel-xp-", dir=disk_root) as scratch, ExitStack() as stack:
        work = Path(scratch)
        state = work / "host"
        state.mkdir(mode=0o700)
        gate = None
        if gate_writes:
            from journal_gate import gated_groups
            gate = stack.enter_context(gated_groups(work, state / "groups"))
        env = env | {"XDG_CONFIG_HOME": str(work / "config"), "HIRSEL_NO_RESIDENT": "1"}
        hirsel = kit / "toolchain/hirsel"
        recipes = wire.decode((kit / "recipes.json").read_bytes())
        shutil.copytree(kit / "source", work / "source")
        _, checked = publish(hirsel, work, env, laws=laws)
        wire.require(checked == recipes, f"the kit's sources publish {checked}, not its locked {recipes}")
        command = [hirsel, "dev", "launcher", "--control", state / "launcher.sock", "--state", state,
                   "--operator-listen", state / "operator.sock",
                   "--set", "host.max_places=4", "--set", "host.idle_ms=120000"]
        log_path = output / "launcher.log"
        log = stack.enter_context(log_path.open("wb"))
        if place_cpu is not None:
            command = ["taskset", "-c", str(place_cpu), *command]
        host = stack.enter_context(process(command, env, state / "operator.sock", stderr=log))
        port, control = deploy(hirsel, state, work, env, recipes, work / "code", laws=laws)
        yield host, port, control, work, env, gate


def session(kit, output, arm, warmup, samples, env, disk_root, place_cpu, activity):
    with deployment(kit, output, env, disk_root, place_cpu) as (host, port, control, work, env, _gate):
        with (output / "stdout").open("wb") as out, (output / "stderr").open("wb") as err:
            with activity(arm) if activity else nullcontext():
                subprocess.run([kit / "probe", str(port), arm, str(warmup), str(samples), str(control)],
                               cwd=work, env=env,
                               stdout=out, stderr=err, timeout=120, check=True)
        packed, own = placement(host, arm)
        carriers = minted((output / "launcher.log").read_text(errors="replace"))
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


def in_flight(kit, host, port, work, env, case, gate):
    from tools.tests.fleet_deploy_delivery import process, until

    with socket.socket() as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        listener.settimeout(30)
        control_port = listener.getsockname()[1]
        cmd = [kit / "probe", str(port), case, str(control_port)]
        with process(cmd, env, cwd=work) as probe, listener.accept()[0] as peer:
            peer.settimeout(15)
            wire.require(peer.recv(1) == b"P", "the named Tier 1 session did not warm")
            _, (holder,) = placement(host, "tier1")
            holder = int(holder)
            fd = os.pidfd_open(holder)
            paused = False

            def tell(sig):
                comm = subprocess.check_output(["ps", "-o", "comm=", "-p", str(holder)], text=True).strip()
                argv = Path(f"/proc/{holder}/cmdline").read_bytes().split(b"\0")
                wire.require(comm and comm not in {"systemd", "dbus-daemon", "sshd", "tmux", "t3",
                                                   "orca-ide", "claude", "codex"}
                             and b"--hirsel-wake" in argv and str(holder) in placement(host, "tier1")[1],
                             "the selected pid is not this deployment's dedicated holder")
                signal.pidfd_send_signal(fd, sig)

            try:
                if case == "mid-call-close":
                    tell(signal.SIGSTOP)
                    paused = True
                    until("holder did not stop", lambda: "State:\tT" in Path(f"/proc/{holder}/status").read_text())
                else:
                    gate.arm(holder)
                peer.sendall(b"P")
                wire.require(peer.recv(1) == b"K", "the caller did not spend the recovered item's credit")
                if case == "mid-call-close":
                    tell(signal.SIGKILL)
                    paused = False
                    peer.sendall(b"K")
                else:
                    gate.wait()
                    try:
                        if case == "drain":
                            # The launcher's SuspendServing sends SIGTERM to this same process.
                            began = time.monotonic()
                            tell(signal.SIGTERM)
                        peer.sendall(b"K")
                        wire.require(peer.recv(1) == b"R", "the caller saw an outcome during the hold")
                    finally:
                        gate.release()
                    peer.sendall(b"R")
                    if case == "drain":
                        # cfg.stop.grace_ms is 2000. Watch the original pidfd, even after reaping.
                        remaining = began + 2 - time.monotonic()
                        wire.require(remaining > 0 and select.select([fd], [], [], remaining)[0],
                                     "the draining holder did not exit before its grace expired")
                wire.require(probe.wait(timeout=45) == 0, f"{case} failed at the caller")
            finally:
                if paused:
                    tell(signal.SIGCONT)
                os.close(fd)


def check_deployed_links(kit, output, cases, disk_root, *, gate_writes):
    errors = []
    with deployment(kit, output, os.environ.copy(), disk_root, laws=True,
                    gate_writes=gate_writes) as (host, port, _control, work, env, gate):
        log = output / "launcher.log"
        for case in cases:
            before = len(opens(log.read_text()))
            try:
                if case in ("mid-call-close", "held-release", "drain"):
                    in_flight(kit, host, port, work, env, case, gate)
                else:
                    subprocess.run([kit / "probe", str(port), case], cwd=work, env=env, check=True, timeout=120)
                opened = opens(log.read_text())[before:]
                expected = {"covered-reads": ["Tier 0"] * 2, "idle-floor": ["Tier 0"], "admission": ["Tier 0"] * 5,
                            "held-release": ["Tier 1"], "drain": ["Tier 1"],
                            "mid-call-close": ["Tier 1"] * 2}[case]
                wire.require([tier for _, tier in opened] == expected, f"{case} minted {opened}")
                if case == "mid-call-close":
                    wire.require(opened[0][0] != opened[1][0], "reopen reused the ended registration")
                print(f"{case} passed", flush=True)
            except (AssertionError, ValueError, RuntimeError, OSError, subprocess.SubprocessError) as err:
                print(f"{case} failed: {err}", file=sys.stderr, flush=True)
                errors.append(case)
    return errors


def check_links(kit, output, cases, disk_root):
    # The crash never shares a deployment with the drain. The drain ends its holder by
    # SIGTERM, an end the host did not order, so a crash of the same birth is its second
    # unsuccessful end: the host waits host.restart.backoff_first, and until then a link
    # open is refused Gone.
    held = {"held-release", "drain"}
    output.mkdir()
    errors = []
    for group, gated in (("disk", False), ("held", True)):
        selected = [case for case in cases if (case in held) == gated]
        if selected:
            errors.extend(check_deployed_links(kit, output / group, selected, disk_root, gate_writes=gated))
    if errors:
        raise RuntimeError(f"real-link laws failed: {', '.join(errors)}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    build = sub.add_parser("prepare")
    build.add_argument("toolchain", type=Path)
    build.add_argument("kit", type=Path)
    build.add_argument("--laws", action="store_true", help="bind a named Caller on the law holder")
    smoke = sub.add_parser("smoke")
    smoke.add_argument("kit", type=Path)
    smoke.add_argument("output", type=Path)
    smoke.add_argument("--disk-root", type=Path, default=Path("/var/tmp"))
    check = sub.add_parser("laws")
    check.add_argument("kit", type=Path)
    check.add_argument("output", type=Path)
    check.add_argument("cases", nargs="+", choices=("covered-reads", "idle-floor", "admission", "held-release", "drain", "mid-call-close"))
    check.add_argument("--disk-root", type=Path, default=Path("/var/tmp"))
    args = parser.parse_args()
    if args.action == "laws":
        check_links(args.kit.resolve(), args.output.resolve(), args.cases, args.disk_root)
        return 0
    if args.action == "prepare":
        prepare(args.toolchain.resolve(), args.kit.resolve(), laws=args.laws)
        return 0
    results = observe(args.kit.resolve(), args.output.resolve(), os.environ.copy(),
                      disk_root=args.disk_root, warmup=2, samples=3)
    print(json.dumps(results, indent=2))
    return 0 if all(row["outcome"] == "ok" for row in results.values()) else 1


if __name__ == "__main__":
    sys.exit(main())
