"""The checkout's development staging entry for the verified standalone native `hirsel` binary.

`python3 -B tools/self-hosting/dev_entry.py stage` builds and stages the standalone
native launcher and its sibling `toolchain/` directory once through the authenticated
component cache and records which cache entry and launcher input closure it belongs to.
Callers materialize `<staged>/hirsel` via `dev_entry.ensure_staged()` (or
`dev_entry.stage()`) and invoke `<staged>/hirsel` directly with no Python runtime wrapper.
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
import lock_witness
import prepared_build
import settings_data
from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.cache import cache_root
from tools.compiler_cycle.errors import Refused

UNAVAILABLE = 69
STAGE = "python3 -B tools/self-hosting/dev_entry.py stage"


def staged_dir() -> Path:
    return cache_root() / "development-cli" / sha256(str(ROOT).encode()).hexdigest()[:32]


def staged_binary(dest: Path | None = None) -> Path:
    return (staged_dir() if dest is None else dest) / "hirsel"


def ensure_staged(dest: Path | None = None) -> Path:
    dest = staged_dir() if dest is None else dest
    try:
        image = launcher_image(dest)
        fd = verified_executable(dest, image)
        os.close(fd)
        want_tasks = os.environ.get("HIRSEL_TARGET_SHELL_X86_64")
        if want_tasks is not None:
            record = json.loads((dest / "record.json").read_text())
            if record.get("tasks_shell_digest") != _read_regular_sha256(Path(want_tasks).resolve(strict=True)):
                raise Refused("staged live tasks shell differs from HIRSEL_TARGET_SHELL_X86_64")
    except (Refused, OSError, ValueError, KeyError):
        stage(dest)
    return dest / "hirsel"


INPUTS = (
    "compiler/**/*.hirsel", "compiler/**/hirsel.hcfg", "compiler/**/hirsel.lock",
    "core/core/**/*.hirsel", "core/core/**/*.hcfg", "core/std/**", "core/front/cases/**",
    "docs/spec/**/*.md", "docs/index.md", "docs/PRIMER.md", "docs/FIRST-DAY.md", "docs/COOKBOOK.md",
    "docs/operator-settings.md", "docs/launch-settings.md",
    "tools/self-hosting/*", "tools/compiler_cycle/**/*.py", "tools/lib/*.py",
    "crates/hirsel-config-schema/rules/pkg_v1.Lock.witness", "proofs/checked-ir/contracts.json",
    "crates/hirsel-cli/src/place_starter/*.hirsel",
    "crates/hirsel-cli/src/place_starter/hirsel.hcfg",
    "crates/hirsel-cli/src/place_starter/web/*",
)


def git(root: Path, data: bytes, *args: str) -> bytes:
    r = subprocess.run(["git", *args], cwd=root, input=data, capture_output=True)
    if r.returncode:
        raise Refused(f"git {args[0]} failed while identifying the launcher inputs: {r.stderr.decode().strip()}")
    return r.stdout


def launcher_inputs(root: Path = ROOT) -> str:
    import config_export
    import toolchain_programs
    specs = [
        *(f":(glob){spec}" for spec in INPUTS),
        *config_export.inventory(),
        config_export.HOST,
        "tools/toolchain-dist/toolchain_programs.py",
        *(rel for _, rel in toolchain_programs.HCFG_SCHEMA_FILES),
    ]
    listed = git(root, b"", "ls-files", "-z", "-c", "-o", "--exclude-standard", "--", *specs)
    paths = sorted({p for p in listed.decode().split("\0") if p and (root / p).is_file()})
    blobs = git(root, "".join(f"{p}\n" for p in paths).encode(), "hash-object", "--stdin-paths").decode().split()
    if len(blobs) != len(paths):
        raise Refused("could not identify the launcher inputs")
    return sha256("".join(f"{b} {p}\n" for b, p in zip(blobs, paths)).encode()).hexdigest()


def _copy_toolchain(src: Path, dst: Path) -> None:
    dst.mkdir(mode=0o700, parents=True, exist_ok=True)
    for item in sorted(src.iterdir()):
        if item.is_symlink():
            raise Refused(f"symlink in staged toolchain: {item}")
        target = dst / item.name
        if item.is_dir():
            _copy_toolchain(item, target)
        else:
            shutil.copyfile(item, target)
            is_exec = (
                (item.parent.name == "lsp" and item.name == "hirsel-lsp")
                or (item.parent.name == "hirsel" and item.parent.parent.name == "libexec"
                    and item.name in ("dev-control", "place-starter", "secret-tool"))
            )
            target.chmod(0o500 if is_exec else 0o400)


def stage(dest: Path | None = None) -> dict:
    dest = staged_dir() if dest is None else dest
    inputs = launcher_inputs()
    dest.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    with NativeBuildCache.open() as cache, tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        work = Path(tmp)
        built, _ = prepared_build.launcher(cache, work / "build")
        diag_data_sha, rule_links_sha = diag_catalogue.stage_units(ROOT, cache=cache)
        _, lock_witness_sha = lock_witness.stage_unit(ROOT)
        _, settings_data_sha = settings_data.stage_unit(ROOT)
        if launcher_inputs() != inputs:
            raise Refused("launcher inputs changed during staging")
        new = work / "staged"
        _copy_toolchain(work / "build/toolchain", new / "toolchain")
        (new / "hirsel").write_bytes(built.data)
        (new / "hirsel").chmod(0o500)
        lsp_digest = _read_regular_sha256(new / "toolchain/lsp/hirsel-lsp")
        lsp_hcfg_schemas_digest = _read_regular_sha256(
            new / "toolchain/lsp/hcfg_schemas@1/hcfg_schemas@1.capture"
        )
        dev_control_digest = _read_regular_sha256(new / "toolchain/libexec/hirsel/dev-control")
        place_starter_digest = _read_regular_sha256(new / "toolchain/libexec/hirsel/place-starter")
        tasks_shell_digest = _read_regular_sha256(new / "toolchain/tasks-shell")
        secret_tool_digest = _read_regular_sha256(new / "toolchain/libexec/hirsel/secret-tool")
        if (lsp_digest is None or lsp_hcfg_schemas_digest is None
                or dev_control_digest is None or place_starter_digest is None
                or secret_tool_digest is None):
            raise Refused("missing staged lsp or libexec/hirsel helper")
        if os.environ.get("HIRSEL_TARGET_SHELL_X86_64") is not None and tasks_shell_digest is None:
            raise Refused("missing staged live tasks target shell")
        record = {
            "inputs": inputs, "scope": built.scope, "key": built.key, "digest": built.digest,
            "lsp_digest": lsp_digest,
            "lsp_hcfg_schemas_digest": lsp_hcfg_schemas_digest,
            "dev_control_digest": dev_control_digest,
            "place_starter_digest": place_starter_digest,
            "tasks_shell_digest": tasks_shell_digest,
            "secret_tool_digest": secret_tool_digest,
            "hit": built.hit,
            "diag_data_sha256": diag_data_sha, "rule_links_sha256": rule_links_sha,
            "lock_witness_sha256": lock_witness_sha,
            "settings_data_sha256": settings_data_sha,
        }
        (new / "record.json").write_text(json.dumps(record, sort_keys=True))
        (new / "record.json").chmod(0o400)
        old = work / "old"
        if dest.exists():
            dest.rename(old)
        new.rename(dest)
    return record


def _read_regular_sha256(path: Path) -> str | None:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError:
        return None
    try:
        if not stat.S_ISREG(os.fstat(fd).st_mode):
            return None
        with os.fdopen(fd, "rb", closefd=False) as stream:
            return sha256(stream.read()).hexdigest()
    finally:
        os.close(fd)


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
    for rel, key, label in (
        (diag_catalogue.UNIT_STAGED_REL, "diag_data_sha256", "diagnostic unit"),
        (diag_catalogue.LINKS_STAGED_REL, "rule_links_sha256", "rule links unit"),
        (lock_witness.UNIT_STAGED_REL, "lock_witness_sha256", "lock witness unit"),
        (settings_data.UNIT_STAGED_REL, "settings_data_sha256", "settings reference unit"),
    ):
        expected = record.get(key)
        if not isinstance(expected, str) or _read_regular_sha256(ROOT / rel) != expected:
            raise Refused(f"the staged {label} is missing or changed; run {STAGE}")
    return found[0]


def verified_executable(dest: Path, image: bytes, name: str = "hirsel") -> int:
    fd = os.open(dest / name, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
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


if __name__ == "__main__":
    if sys.argv[1:] != ["stage"]:
        sys.exit(f"usage: {STAGE}")
    print(json.dumps(stage()))
