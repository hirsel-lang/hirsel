"""The checkout's development entry for the verified private launcher.

`python3 -B tools/self-hosting/dev_entry.py stage` builds the launcher once through
the authenticated component cache and records which cache entry and checkout tree
it belongs to. `tools/hirsel ARGS` then serves the command line from any project
directory: it refuses a missing, stale or changed staging, reads the launcher bytes
back from the authenticated cache and executes them with the staged toolchain on
descriptor 3, which the launcher verifies against its own pins.
"""

from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path[:0] = [str(HERE), str(ROOT)]
import prepared_build
from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.cache import cache_root
from tools.compiler_cycle.errors import Refused

UNAVAILABLE = 69
STAGE = "python3 -B tools/self-hosting/dev_entry.py stage"


def staged_dir() -> Path:
    return cache_root() / "development-cli" / sha256(str(ROOT).encode()).hexdigest()[:32]


def checkout_tree(root: Path = ROOT) -> str:
    def git(*args, env=None):
        return subprocess.run(["git", *args], cwd=root, env=env, check=True, capture_output=True).stdout.decode().strip()
    with tempfile.TemporaryDirectory() as tmp:
        index = Path(tmp) / "index"
        shutil.copyfile(root / git("rev-parse", "--git-path", "index"), index)
        env = {**os.environ, "GIT_INDEX_FILE": str(index)}
        git("add", "-A", "--", ".", env=env)
        return git("write-tree", env=env)


def stage(dest: Path | None = None) -> dict:
    dest = staged_dir() if dest is None else dest
    tree = checkout_tree()
    dest.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with NativeBuildCache.open() as cache, tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        work = Path(tmp)
        built, _ = prepared_build.launcher(cache, work / "build")
        if checkout_tree() != tree:
            raise Refused("checkout changed during staging")
        new = work / "staged"
        (new / "toolchain").mkdir(mode=0o700, parents=True)
        for item in sorted((work / "build/toolchain").iterdir()):
            shutil.copyfile(item, new / "toolchain" / item.name)
            (new / "toolchain" / item.name).chmod(0o400)
        record = {"tree": tree, "scope": built.scope, "key": built.key, "digest": built.digest, "hit": built.hit}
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
    if checkout_tree() != record["tree"]:
        raise Refused(f"the staged development launcher is stale; run {STAGE}")
    with NativeBuildCache.open(create=False) as cache:
        found = cache.lookup(bytes.fromhex(record["scope"]), bytes.fromhex(record["key"]))
    if found is None or sha256(found[0]).hexdigest() != record["digest"]:
        raise Refused(f"the staged development launcher is not in the authenticated cache; run {STAGE}")
    return found[0]


def serve(args: list[str], dest: Path | None = None) -> None:
    dest = staged_dir() if dest is None else dest
    try:
        image = launcher_image(dest)
        toolchain = os.open(dest / "toolchain", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
    except (Refused, OSError, ValueError, KeyError) as error:
        sys.stderr.write(f"hirsel: {error}\n")
        sys.exit(UNAVAILABLE)
    if toolchain != 3:
        os.dup2(toolchain, 3)
    os.set_inheritable(3, True)
    executable = os.memfd_create("hirsel")
    view = memoryview(image)
    while view:
        view = view[os.write(executable, view):]
    os.execve(executable, ["hirsel", *args], {})


if __name__ == "__main__":
    if sys.argv[1:] != ["stage"]:
        sys.exit(f"usage: {STAGE}")
    print(json.dumps(stage()))
