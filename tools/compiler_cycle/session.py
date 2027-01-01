"""Compiler self-rebuild checks from the pinned seed and an installed prefix."""

from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tarfile
import tempfile
import time

from tools.lib.hashutil import fetch_verified, sha256_bytes

from .errors import Refused
from .cache import ROOT, _read_regular_nofollow
from .seed import native_seed_pin, unpacked_seed

BWRAP = Path("/usr/bin/bwrap")


def _isolation() -> list[str]:
    if not BWRAP.is_file():
        raise Refused(f"bubblewrap unavailable at {BWRAP}")
    cmd = [
        str(BWRAP),
        "--unshare-all",
        "--clearenv",
        "--die-with-parent",
        "--new-session",
        "--tmpfs",
        "/tmp",
        "--chdir",
        "/tmp",
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "TMPDIR",
        "/tmp",
        "--setenv",
        "LC_ALL",
        "C",
    ]
    for sys_path in ("/usr/lib", "/lib", "/lib64", "/etc/ld.so.cache"):
        if Path(sys_path).exists():
            cmd.extend(["--ro-bind", sys_path, sys_path])
    return cmd


def _check_compared(receipt: dict) -> None:
    if (receipt.get("fixpoint") != "compared" or receipt.get("c2_eq_c3") is not True
            or not receipt["digest"] == receipt.get("c2_digest") == receipt.get("c3_digest")):
        raise Refused("the driver receipt does not establish C2 == C3")


def _empty_cache(work: Path) -> dict:
    cache = work / "cache"
    cache.mkdir(mode=0o700)
    return dict(os.environ, HIRSEL_CACHE_DIR=str(cache))


def _generation_sizes(pid: int, sizes: dict[str, int], seen: set[str]) -> None:
    """Add the size of each compiler generation that bootstrap `pid` is running, by digest."""
    try:
        children = Path(f"/proc/{pid}/task/{pid}/children").read_text().split()
    except OSError:
        return
    for child in children:
        if child in seen:
            continue
        try:
            if Path(f"/proc/{child}/cmdline").read_bytes().startswith(b"hirsel-compiler\0"):
                image = Path(f"/proc/{child}/exe").read_bytes()
                sizes[sha256_bytes(image)] = len(image)
                seen.add(child)
        except OSError:
            pass  # The child ended first.


def _compare_generations(seed: Path, compiler: Path, env: dict) -> tuple[subprocess.CompletedProcess, dict[str, int]]:
    cmd = [str(seed), "self-host", "bootstrap-driver", "--fresh", "--compiler", str(compiler.relative_to(ROOT))]
    sizes, seen = {}, set()
    with tempfile.TemporaryFile() as out, tempfile.TemporaryFile() as err:
        proc = subprocess.Popen(cmd, cwd=ROOT, env=env, stdout=out, stderr=err)
        while proc.poll() is None:
            _generation_sizes(proc.pid, sizes, seen)
            time.sleep(0.1)
        out.seek(0)
        err.seek(0)
        return subprocess.CompletedProcess(cmd, proc.returncode, out.read().decode(), err.read().decode()), sizes


def _seed_fixpoint(seed: Path, work: Path) -> dict:
    env = _empty_cache(work)
    proc, sizes = _compare_generations(seed, ROOT / "compiler", env)
    if proc.returncode:
        raise Refused(proc.stderr.strip() or f"native bootstrap failed ({proc.returncode})")
    receipt = json.loads(proc.stdout)
    _check_compared(receipt)
    if receipt["c1_digest"] not in sizes:
        raise Refused("C1 was never seen running, so its size is unknown")
    warm = subprocess.run([str(seed), "self-host", "bootstrap-driver"], cwd=ROOT, env=env, capture_output=True, text=True)
    if warm.returncode:
        raise Refused(f"the warm bootstrap failed: {warm.stderr.strip()}")
    reused = json.loads(warm.stdout)
    if reused["fixpoint"] != "reused" or reused["digest"] != receipt["digest"]:
        raise Refused(f"an unchanged compiler was not reused: {warm.stdout.strip()}")
    return {"c1_bytes": sizes[receipt["c1_digest"]], "c3_bytes": receipt["bytes"],
            **{key: receipt[key] for key in ("c1_digest", "c2_digest", "c3_digest", "elapsed_ms")},
            "warm_ms": reused["elapsed_ms"]}


def _aging_compiler(dest: Path) -> Path:
    """A compiler that reads one of its own literals as one more, so each generation differs from its parent."""
    shutil.copytree(ROOT / "compiler", dest)
    source = dest / "hirsel-compiler/check_number.hirsel"
    text = source.read_text()
    plain = " => Ok((ty, source.number.word(v))),"
    if text.count(plain) != 1:
        raise Refused(f"{source.name} no longer reads integer literals where the control changes them")
    source.write_text(text.replace(plain, " => Ok((ty, aged(source.number.word(v)))),")
                      + "\nfn aged(x: u64) -> u64 {\n    if x == 7130317 { 7130318 } else { x }\n}\n")
    return dest


def _different_c3(seed: Path, work: Path) -> dict:
    proc, _ = _compare_generations(seed, _aging_compiler(work / "compiler"), _empty_cache(work))
    found = re.search(r"no fixpoint: C2 ([0-9a-f]{64}) differs from C3 ([0-9a-f]{64})", proc.stderr)
    if proc.returncode == 0 or not found or found[1] == found[2]:
        raise Refused(f"a compiler whose C3 differs was not refused for it ({proc.returncode}): {proc.stderr.strip()}")
    return {"c2_digest": found[1], "c3_digest": found[2]}


def check_fixpoint() -> dict:
    """Prove with the pinned seed that this checkout's compiler rebuilds itself identically, and that a different C3 is refused."""
    _, pin = native_seed_pin()
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="fixpoint-") as held, ThreadPoolExecutor(2) as pool:
        work = Path(held)
        archive = work / "seed.tar.gz"
        fetch_verified(pin["url"], archive, sha256=pin["archive_sha256"])
        with unpacked_seed(archive, pin, scratch=work) as seed:
            for name in ("same", "different"):
                (work / name).mkdir()
            same = pool.submit(_seed_fixpoint, seed, work / "same")
            different = pool.submit(_different_c3, seed, work / "different")
            return {**same.result(), "refused_control": different.result()}


def _rebuild_from_prefix(prefix: Path, work: Path) -> dict:
    """Stage HEAD's sources where only they, an empty cache and the installed `prefix` exist."""
    source = work / "source"
    source.mkdir(parents=True)
    with subprocess.Popen(["git", "archive", "HEAD"], cwd=ROOT, stdout=subprocess.PIPE) as git:
        with tarfile.open(fileobj=git.stdout, mode="r|") as files:
            files.extractall(source, filter="data")
    if git.returncode:
        raise Refused(f"git archive failed ({git.returncode})")
    cache = work / "cache"
    cache.mkdir(mode=0o700)
    jobs = os.environ.get("HIRSEL_MAX_JOBS")
    cmd = [*_isolation(), "--proc", "/proc", "--dev", "/dev", "--ro-bind", str(prefix), "/prefix",
           "--bind", str(source), "/source", "--bind", str(cache), "/cache", "--setenv", "HIRSEL_CACHE_DIR", "/cache",
           *(["--setenv", "HIRSEL_MAX_JOBS", jobs] if jobs else []), "--chdir", "/source", "--", "/prefix/hirsel", "self-host", "stage", "--fresh", "--out", "target/kit"]
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"rebuild from the installed prefix failed: {proc.stderr.strip()}")
    receipt = json.loads(proc.stdout)
    if receipt["driver_fixpoint"] != "compared":
        raise Refused("the rebuild from the installed prefix did not compare C2 with C3")
    changed = subprocess.run(["git", f"--work-tree={source}", "diff", "--name-only", "HEAD"], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout.split()
    if changed:
        raise Refused("the installed prefix regenerates different sources: " + ", ".join(changed))
    return receipt


def check_prefix(prefix: Path) -> dict:
    """Prove that the kit at `prefix` rebuilds its own compiler alone, and that one reaching outside itself cannot."""
    installed = json.loads(_read_regular_nofollow(prefix / "record.json"))["driver_digest"]
    target = ROOT / "target"
    target.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=target, prefix="prefix-") as held:
        work = Path(held)
        reaching = work / "reaching"
        reaching.mkdir()
        (reaching / "hirsel").symlink_to(prefix / "hirsel")
        subprocess.run([reaching / "hirsel", "--version"], check=True, capture_output=True)
        try:
            _rebuild_from_prefix(reaching, work / "outside")
        except Refused as refusal:
            if "No such file or directory" not in str(refusal):
                raise
            refused = str(refusal)
        else:
            raise Refused("a prefix that reaches outside itself was rebuilt")
        receipt = _rebuild_from_prefix(prefix, work / "inside")
    if receipt["driver_digest"] != installed:
        raise Refused(f"the installed compiler {installed} rebuilt itself as {receipt['driver_digest']}")
    return {"driver_digest": installed, "elapsed_ms": receipt["elapsed_ms"], "refused_control": refused}
