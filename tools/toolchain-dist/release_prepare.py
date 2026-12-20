"""Build and qualify exact release candidates in retained Linux worktrees."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

import linux_cut
import release_decision
from hcfg import verify
from release_queue import read_json, remember, sync_directory, sync_files, write_bytes, write_json
from release_record import check, decode, sha

DIST = Path("tools/toolchain-dist")
X86, ARM = linux_cut.TARGETS
MEMORY_FLOOR = 25 * 10**9


def available_memory():
    for line in Path("/proc/meminfo").read_text().splitlines():
        if line.startswith("MemAvailable:"):
            return int(line.split()[1]) * 1024
    raise ValueError("no MemAvailable in /proc/meminfo")


def run_in(checkout, *args, **kwargs):
    inherited = kwargs.pop("env", os.environ)
    env = {name: value for name, value in inherited.items()
           if not name.startswith(("AWS_", "CLOUDFLARE_", "HIRSEL_CONFIG_"))
           and name not in ("GH_TOKEN", "GITHUB_TOKEN")}
    kwargs.setdefault("check", True)
    return subprocess.run(args, cwd=checkout, env=env, **kwargs)


def checkout_at(queue, name, commit):
    path = queue.directory / name
    if not (path / ".git").exists():
        queue.git("worktree", "add", "--detach", str(path), commit)
    status = queue.git("-C", str(path), "status", "--porcelain", "--untracked-files=all")
    check(not status, f"retained builder has local inputs: {path}")
    if queue.git("-C", str(path), "rev-parse", "HEAD") != commit:
        queue.git("-C", str(path), "checkout", "--quiet", "--detach", commit)
    return path


def gates(directory, request, checkout):
    """Run the release gates at the candidate's commit; canary and prerelease share this fast gate."""
    gate_path = directory / "gates.json"
    if result := read_json(gate_path):
        return result
    started = time.monotonic()
    failure = directory / "gate-failure.json"
    try:
        run_in(checkout, DIST / "release-gates", "--tag", request["tag"], "--work", directory, "--failure", failure)
    except subprocess.CalledProcessError as error:
        if request["kind"] == "canary" and (reported := read_json(failure)):
            remember(directory / "failure-gates.json", checkout, request["commit"],
                     reported["check"], f"release-gates exit {error.returncode}", reported["inputs"])
        raise
    result = {"release_gates": "passed", "seconds": round(time.monotonic() - started, 3)}
    write_json(gate_path, result)
    return result


def diagnose(checkout, report, invoke):
    if not report:
        return
    actions = verify("failed-actions", report=report)
    if not actions:
        return
    sources = invoke(".buck2/bin/buck2", "uquery", actions["query"], "--json", stdout=subprocess.PIPE, text=True)
    tracked = subprocess.check_output(["git", "-C", checkout, "ls-tree", "-rtz", "--name-only", "HEAD"], text=True)
    inputs = verify("failure-inputs", sources=list(json.loads(sources.stdout)), tracked=tracked.split("\0")[:-1])
    if inputs:
        return actions["owners"], actions["error"], inputs


def build_one(directory, request, checkout, target, cache, *, docs_signing_key=None):
    finished = directory / target
    if finished.is_dir():
        return read_json(finished / "build.json")
    start = time.monotonic()
    run = partial(run_in, checkout)
    if target == ARM:
        # The ARM sysroot is needed before the distribution build starts.
        run(sys.executable, "tools/buck2/prepare.py")
    with TemporaryDirectory(prefix=f".{target}-", dir=directory) as raw:
        scratch = Path(raw)
        destination = scratch / target
        assets = destination / "assets"
        assets.mkdir(parents=True)
        work = destination / "build"
        try:
            linux_cut.build_host(checkout, target, request["tag"], work, assets,
                                 invoke=run, rolling=request["kind"] == "canary", archive_cache=cache,
                                 docs_signing_key=docs_signing_key)
        except subprocess.CalledProcessError:
            if request["kind"] == "canary":
                try:
                    for name in ("bundle-buck.json", "helpers-buck.json"):
                        if failure := diagnose(checkout, read_json(work / name), run):
                            _, message, inputs = failure
                            remember(directory / f"failure-{target}.json", checkout, request["commit"], name, message, inputs)
                            break
                except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
                    print(f"cut: cannot fingerprint {target} build failure: {error}", file=sys.stderr)
            raise
        result = dict(seconds=round(time.monotonic() - start, 3),
                      assets={path.name: sha(path) for path in assets.iterdir()})
        write_json(destination / "build.json", result)
        sync_files(assets)
        sync_files(destination / "build")
        sync_directory(destination)
        destination.replace(finished)
        sync_directory(directory)
        return result


def seal(directory, request, checkout, timed):
    with TemporaryDirectory(prefix=".qualify-", dir=directory) as raw:
        work = Path(raw)
        release = work / "release"
        release.mkdir()
        for target in linux_cut.TARGETS:
            host = directory / target
            (work / target).mkdir()
            (work / target / "fault-worker").hardlink_to(host / "build/fault-worker")
            for asset in (host / "assets").iterdir():
                (release / asset.name).hardlink_to(asset)
        (work / X86 / "hirsel-candidate").hardlink_to(directory / X86 / "build/hirsel-candidate")
        assets = {}
        for build in timed["builds"].values():
            check(assets.keys().isdisjoint(build["assets"]), "duplicate host output in the candidate")
            assets.update(build["assets"])
        start = time.monotonic()
        candidate = linux_cut.qualify(checkout, linux_cut.TARGETS, request["tag"], request["commit"],
                                      work, release, rolling=request["kind"] == "canary",
                                      invoke=partial(run_in, checkout), asset_digests=assets)
        candidate_body = (candidate / "candidate.json").read_bytes()
        sealed = decode(candidate_body)
        sync_files(release)
        sync_files(candidate)
        release.replace(directory / "release")
        candidate.replace(directory / "candidate")
        if request["kind"] == "canary":
            write_bytes(directory / "qualified.json", (work / "qualified.json").read_bytes())
        sync_directory(directory)
        return dict(candidate=sealed, install_run_at=time.time(),
                    install_run_seconds=round(time.monotonic() - start, 3), **timed)


def prepare(queue, directory, request, *, docs_signing_key=None):
    if ready := read_json(directory / "ready.json"):
        return ready
    status = directory / "preparation.json"
    started = time.time()
    write_json(status, {"started_at": started, "result": "running"})
    try:
        if docs_signing_key is not None:
            ready = build_candidate(queue, directory, request, docs_signing_key=docs_signing_key)
        else:
            ready = build_candidate(queue, directory, request)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        write_json(status, {"started_at": started, "finished_at": time.time(),
                            "result": "failed", "reason": str(error)})
        raise
    write_json(directory / "ready.json", ready)
    write_json(status, {"started_at": started, "finished_at": time.time(), "result": "ready"})
    return ready


def build_candidate(queue, directory, request, *, docs_signing_key=None):
    check(available_memory() >= MEMORY_FLOOR, "release builder is short of memory")
    check(shutil.disk_usage(directory).free >= 12 * 1024**3, "release builder needs 12 GiB free")
    for scratch in directory.iterdir():
        if scratch.is_dir() and scratch.name.startswith("."):
            shutil.rmtree(scratch)
    for name in ("candidate", "release"):
        shutil.rmtree(directory / name, ignore_errors=True)
    source = request["commit"]
    x86 = checkout_at(queue, "checkout-x86-64", source)
    arm = checkout_at(queue, "checkout-arm64", source)
    started = time.monotonic()
    proven = gates(directory, request, x86)
    cache = queue.directory / "archives"
    if (directory / X86).is_dir():
        # A resumed generation may have retained outputs while its checkout
        # moved on. The sealer still needs projections for this exact source.
        run_in(x86, sys.executable, "tools/buck2/prepare.py")
    with ThreadPoolExecutor(max_workers=2) as pool:
        x86_build = pool.submit(build_one, directory, request, x86, X86, cache,
                                docs_signing_key=docs_signing_key)
        arm_build = pool.submit(build_one, directory, request, arm, ARM, cache,
                                docs_signing_key=docs_signing_key)
        builds = {X86: x86_build.result(), ARM: arm_build.result()}
    ready = seal(directory, request, x86, {"gates": proven, "builds": builds})
    ready["attempt_seconds"] = round(time.monotonic() - started, 3)
    return ready


def prepared(directory, request):
    ready = release_decision.read_ready(directory)
    record = (directory / "candidate/candidate.json").read_bytes()
    checksums = directory / "release/SHA256SUMS"
    check(decode(record) == ready["candidate"] and ready["candidate"]["sums_sha256"] == sha(checksums),
          "sealed candidate metadata or inventory changed")
    check(all(ready["candidate"][key] == request[key] for key in ("tag", "commit"))
          and ready["candidate"]["class"] == request["kind"], "ready evidence names another candidate")
    proof = ready["gates"]
    check(proof["release_gates"] == "passed", "release gates did not pass")
    return ready


def evidence(directory, request):
    ready = prepared(directory, request)
    release_decision.validate(ready.get("verification"), request["tag"], request["commit"],
                              darwin=(directory / "darwin/receipt.json").is_file())
    return ready
