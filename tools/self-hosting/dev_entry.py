"""The checkout's development entry for the verified private launcher.

`python3 -B tools/self-hosting/dev_entry.py stage` builds the launcher once through
the authenticated component cache and records which cache entry and launcher input
closure it belongs to. `tools/hirsel ARGS` then serves the command line from any project
directory: it refuses a missing, stale or changed staging, reads the launcher bytes
back from the authenticated cache and executes them with the staged toolchain on
descriptor 3, which the launcher verifies against its own pins.
"""

from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import diag_catalogue
import prepared_build
from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.cache import cache_root
from tools.compiler_cycle.errors import Refused

UNAVAILABLE = 69
STAGE = "python3 -B tools/self-hosting/dev_entry.py stage"


def staged_dir() -> Path:
    return cache_root() / "development-cli" / sha256(str(ROOT).encode()).hexdigest()[:32]


INPUTS = (
    "compiler/**/*.hirsel", "compiler/**/hirsel.hcfg", "compiler/**/hirsel.lock",
    "core/core/**/*.hirsel", "core/core/**/*.hcfg", "core/std/**", "core/front/cases/**",
    "docs/spec/**/*.md", "docs/index.md", "docs/PRIMER.md", "docs/FIRST-DAY.md", "docs/COOKBOOK.md",
    "tools/self-hosting/*", "tools/compiler_cycle/**/*.py", "tools/lib/*.py",
)


def git(root: Path, data: bytes, *args: str) -> bytes:
    r = subprocess.run(["git", *args], cwd=root, input=data, capture_output=True)
    if r.returncode:
        raise Refused(f"git {args[0]} failed while identifying the launcher inputs: {r.stderr.decode().strip()}")
    return r.stdout


def launcher_inputs(root: Path = ROOT) -> str:
    import config_export
    specs = [f":(glob){spec}" for spec in INPUTS] + [*config_export.inventory(), config_export.HOST]
    listed = git(root, b"", "ls-files", "-z", "-c", "-o", "--exclude-standard", "--", *specs)
    paths = sorted({p for p in listed.decode().split("\0") if p and (root / p).is_file()})
    blobs = git(root, "".join(f"{p}\n" for p in paths).encode(), "hash-object", "--stdin-paths").decode().split()
    if len(blobs) != len(paths):
        raise Refused("could not identify the launcher inputs")
    return sha256("".join(f"{b} {p}\n" for b, p in zip(blobs, paths)).encode()).hexdigest()


def stage(dest: Path | None = None) -> dict:
    dest = staged_dir() if dest is None else dest
    inputs = launcher_inputs()
    dest.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with NativeBuildCache.open() as cache, tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        work = Path(tmp)
        built, _ = prepared_build.launcher(cache, work / "build")
        _, diag_data_sha = diag_catalogue.stage_unit(ROOT, cache=cache)
        if launcher_inputs() != inputs:
            raise Refused("launcher inputs changed during staging")
        new = work / "staged"
        (new / "toolchain").mkdir(mode=0o700, parents=True)
        for item in sorted((work / "build/toolchain").iterdir()):
            shutil.copyfile(item, new / "toolchain" / item.name)
            (new / "toolchain" / item.name).chmod(0o400)
        (new / "hirsel").write_bytes(built.data)
        (new / "hirsel").chmod(0o500)
        record = {
            "inputs": inputs, "scope": built.scope, "key": built.key, "digest": built.digest,
            "hit": built.hit, "diag_data_sha256": diag_data_sha,
        }
        (new / "record.json").write_text(json.dumps(record, sort_keys=True))
        (new / "record.json").chmod(0o400)
        old = work / "old"
        if dest.exists():
            dest.rename(old)
        new.rename(dest)
    return record


def launcher_image(dest: Path) -> bytes:
    try:
        record = json.loads((dest / "record.json").read_text())
    except FileNotFoundError:
        raise Refused(f"no staged development launcher; run {STAGE}") from None
    if launcher_inputs() != record["inputs"]:
        raise Refused(f"the staged development launcher is stale; run {STAGE}")
    with NativeBuildCache.open(create=False) as cache:
        found = cache.lookup(bytes.fromhex(record["scope"]), bytes.fromhex(record["key"]))
    if found is None or sha256(found[0]).hexdigest() != record["digest"]:
        raise Refused(f"the staged development launcher is not in the authenticated cache; run {STAGE}")
    unit = ROOT / diag_catalogue.UNIT_STAGED_REL
    if unit.is_symlink() or not unit.is_file() or sha256(unit.read_bytes()).hexdigest() != record["diag_data_sha256"]:
        raise Refused(f"the staged diagnostic unit is missing or changed; run {STAGE}")
    return found[0]


def verified_executable(dest: Path, image: bytes) -> int:
    fd = os.open(dest / "hirsel", os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.geteuid()
                or stat.S_IMODE(info.st_mode) != 0o500 or info.st_nlink != 1 or info.st_size != len(image)):
            raise Refused(f"the staged development launcher image is invalid; run {STAGE}")
        chunks = []
        offset = 0
        while offset < len(image):
            chunk = os.pread(fd, min(1 << 20, len(image) - offset), offset)
            if not chunk:
                break
            chunks.append(chunk)
            offset += len(chunk)
        if b"".join(chunks) != image:
            raise Refused(f"the staged development launcher image changed; run {STAGE}")
        return fd
    except Exception:
        os.close(fd)
        raise


def serve(args: list[str], dest: Path | None = None) -> None:
    dest = staged_dir() if dest is None else dest
    try:
        image = launcher_image(dest)
        toolchain = os.open(dest / "toolchain", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
        if toolchain != 3:
            os.dup2(toolchain, 3)
            os.close(toolchain)
        os.set_inheritable(3, True)
        executable = verified_executable(dest, image)
    except (Refused, OSError, ValueError, KeyError) as error:
        sys.stderr.write(f"hirsel: {error}\n")
        sys.exit(UNAVAILABLE)
    os.execve(executable, ["hirsel", *args], {})


if __name__ == "__main__":
    if sys.argv[1:] != ["stage"]:
        sys.exit(f"usage: {STAGE}")
    print(json.dumps(stage()))
