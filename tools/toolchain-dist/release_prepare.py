"""Build and qualify exact release candidates in retained Linux worktrees."""
from concurrent.futures import ThreadPoolExecutor
from functools import partial
import os
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

import release_decision
from hdata import query, verify
from release_queue import read_json, remember, sync_directory, sync_files, write_bytes, write_json
from release_record import check, decode, encode

DIST = Path("tools/toolchain-dist")
# Linux ARM64 follows once its kit assembles without Buck.
TARGETS = ("x86_64-unknown-linux-gnu",)
X86, = TARGETS
STRIP = "/usr/bin/llvm-strip"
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


def build_host(checkout, target, tag, work, release, *, invoke, rolling=False, archive_cache=None,
               docs_signing_key=None, docs_trust_root=None, docs_trust_keys=None):
    environment = dict(os.environ, RELEASE_TAG=tag)
    work.mkdir(parents=True)
    prefix = work / 'prefix'
    plan = verify("linux-plan", target=target, tag=tag, work=str(work), release=str(release), rolling=rolling,
                  cache=str(archive_cache) if archive_cache else None,
                  key=str(docs_signing_key) if docs_signing_key else environment.get("HIRSEL_DOCS_SIGNING_KEY") or None,
                  root=str(docs_trust_root) if docs_trust_root else environment.get("HIRSEL_DOCS_TRUST_ROOT") or None,
                  keys=str(docs_trust_keys) if docs_trust_keys else environment.get("HIRSEL_DOCS_TRUST_KEYS") or None)
    invoke(*plan["assemble"], env=environment)
    # The candidate compiler stages each distribution program inside the checkout.
    staged = checkout / "target" / f"distribution-{target}"
    shutil.rmtree(staged, ignore_errors=True)
    for name, destination, worker in plan["helpers"]:
        invoke(prefix / "hirsel", "self-host", "stage", "--distribution", name,
               "--out", staged.relative_to(checkout), env=environment)
        asset = Path(destination)
        shutil.copyfile(staged / name, asset)
        asset.chmod(0o755)
        if worker:
            invoke(STRIP, asset)
    shutil.rmtree(staged)
    invoke(*plan["check"])
    invoke(*plan["pack"], env=environment)
    if plan["signer"]:
        invoke(*plan["signer"], env=dict(environment, HIRSEL=str((prefix / "hirsel").resolve())))
    shutil.rmtree(prefix)
    shutil.rmtree(work / "prefix-work", ignore_errors=True)


def smoke(checkout, target, tag, digest, mount, invoke, *, public=False, rolling=False):
    plan = verify("linux-smoke", target=target, tag=tag, digest=digest, mount=str(mount),
                  smoke=str(checkout / DIST / "smoke"), public=public, rolling=rolling)
    invoke(*plan["build"], input=plan["recipe"].encode(), stdout=subprocess.DEVNULL)
    invoke(*plan["run"])


def qualify_host(checkout, target, tag, work, release, candidate, digest, invoke):
    stage = work / target / "candidate"
    shutil.copytree(candidate, stage)
    invoke(DIST / "candidate", "stage", target, release, work / target / "fault-worker", stage)
    smoke(checkout, target, tag, digest, stage, invoke)
    shutil.rmtree(stage)


def qualify(checkout, tag, commit, work, release, *, rolling, invoke=None, builds=None):
    """Qualify the same sealed inventory for every host in its candidate record."""
    invoke = invoke or partial(run_in, checkout)
    if not rolling:
        script = release / 'install.sh'
        with script.open('xb') as stream:
            invoke(sys.executable, DIST / 'hdata.py', 'installer', tag, release, '--linux', stdout=stream)
    sums = query("release-sums", directory=release, builds=builds, commit=commit, installer=not rolling)
    (release / 'SHA256SUMS').write_text(sums)
    candidate = work / 'candidate'
    signer = work / X86 / 'hirsel-candidate'
    invoke(DIST / 'candidate', 'build', tag, commit, release, signer, candidate,
           *[arg for target in TARGETS for arg in ('--host', target)])
    proof = verify("linux-qualification", sealed=(candidate / "candidate.json").read_text())
    with ThreadPoolExecutor(max_workers=len(TARGETS)) as pool:
        smokes = [pool.submit(qualify_host, checkout, target, tag, work, release, candidate,
                              proof["install_run"][target], invoke) for target in TARGETS]
        for job in smokes:
            job.result()
    if rolling:
        (work / "qualified.json").write_bytes(encode(proof))
    return candidate


def build_one(directory, request, checkout, target, cache, *, docs_signing_key=None):
    finished = directory / target
    if finished.is_dir():
        done = read_json(finished / "build.json")
        if done and done.get("commit") == request["commit"] and done.get("target") == target:
            return done
        # A finished build of another revision is never reused for this one.
        shutil.rmtree(finished)
    start = time.monotonic()
    run = partial(run_in, checkout)
    with TemporaryDirectory(prefix=f".{target}-", dir=directory) as raw:
        scratch = Path(raw)
        destination = scratch / target
        assets = destination / "assets"
        assets.mkdir(parents=True)
        work = destination / "build"
        build_host(checkout, target, request["tag"], work, assets,
                   invoke=run, rolling=request["kind"] == "canary", archive_cache=cache,
                   docs_signing_key=docs_signing_key)
        result = dict(commit=request["commit"], target=target, seconds=round(time.monotonic() - start, 3),
                      assets=query("build-assets", directory=assets))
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
        for target in TARGETS:
            host = directory / target
            (work / target).mkdir()
            (work / target / "fault-worker").hardlink_to(host / "build/fault-worker")
            for asset in (host / "assets").iterdir():
                (release / asset.name).hardlink_to(asset)
        (work / X86 / "hirsel-candidate").hardlink_to(directory / X86 / "build/hirsel-candidate")
        start = time.monotonic()
        candidate = qualify(checkout, request["tag"], request["commit"],
                            work, release, rolling=request["kind"] == "canary",
                            invoke=partial(run_in, checkout), builds=timed["builds"])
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
    started = time.monotonic()
    proven = gates(directory, request, x86)
    cache = queue.directory / "archives"
    builds = {X86: build_one(directory, request, x86, X86, cache, docs_signing_key=docs_signing_key)}
    ready = seal(directory, request, x86, {"gates": proven, "builds": builds})
    ready["attempt_seconds"] = round(time.monotonic() - started, 3)
    return ready


def prepared(directory, request):
    ready = release_decision.read_ready(directory)
    query("prepared", directory=directory, ready=ready, request=request)
    return ready


def evidence(directory, request):
    ready = prepared(directory, request)
    release_decision.validate(ready.get("verification"), request["tag"], request["commit"],
                              darwin=(directory / "darwin/receipt.json").is_file())
    return ready
