"""Use the same per-user cache root as hirsel_config_schema::CacheRoot."""

from __future__ import annotations

from collections.abc import Callable
from contextlib import ExitStack
from dataclasses import dataclass
import fcntl
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import time

from .errors import Refused
from tools.lib.atomic import atomic_write_bytes, canonical_json
from tools.lib.hashutil import fetch_verified, sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
LINUX_X86_TRIPLE = "x86_64-unknown-linux-gnu"
UNAVAILABLE = 69
SELF_HOST_STAGE_CMD = "hirsel self-host stage --out target/self-host-stage"


@dataclass(frozen=True)
class ComponentSpec:
    name: str
    units: tuple[tuple[str, Path | bytes], ...]
    flags: tuple[str, ...] = ()
    deps: tuple[tuple[str, str], ...] = ()
    target: str = "x86_64-unknown-linux-gnu"


@dataclass(frozen=True)
class BuildResult:
    name: str
    scope: str
    key: str
    digest: str
    data: bytes
    hit: bool
    pack_path: Path
    elapsed_ms: float


Builder = Callable[[dict, list[tuple[str, bytes]], Path], bytes]


def _read_regular_nofollow(path: Path, *, max_bytes: int | None = None, single_link: bool = False) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"cannot open {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise Refused(f"expected a regular file: {path}")
        if single_link and st.st_nlink != 1:
            raise Refused(f"refusing multiply linked cache file: {path}")
        if max_bytes is not None and st.st_size > max_bytes:
            raise Refused(f"file exceeds limit ({st.st_size} > {max_bytes}): {path}")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            data = stream.read() if max_bytes is None else stream.read(max_bytes + 1)
        if max_bytes is not None and len(data) > max_bytes:
            raise Refused(f"file grew past limit while reading: {path}")
        return data
    finally:
        os.close(fd)


def _hash_field(h: hashlib._Hash, data: bytes) -> None:
    h.update(struct.pack("<Q", len(data)))
    h.update(data)


def cache_root() -> Path:
    if "HIRSEL_CACHE_DIR" in os.environ:
        root = Path(os.environ["HIRSEL_CACHE_DIR"])
        if not root.is_absolute():
            raise Refused("HIRSEL_CACHE_DIR must be absolute")
        return root
    base = Path(os.environ.get("XDG_CACHE_HOME", ""))
    if not base.is_absolute():
        home = Path(os.environ.get("HOME", ""))
        if not home.is_absolute():
            raise Refused("Hirsel's user cache needs an absolute HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME")
        base = home / ".cache"
    return base / "hirsel"


def staged_hirsel_dir(root: Path = ROOT) -> Path:
    return root / "target/self-host-stage"


def staged_hirsel(dest: Path | None = None, *, root: Path = ROOT) -> Path:
    return (staged_hirsel_dir(root) if dest is None else dest) / "hirsel"


def _has_self_host_seed(binary: Path) -> bool:
    return (
        binary.is_file()
        and os.access(binary, os.X_OK)
        and (binary.parent / "toolchain/launcher-shell").is_file()
    )


def native_cli_dir(root: Path = ROOT) -> Path:
    return root / "target/hirsel-native"


def find_hirsel_seed(root: Path = ROOT, *, checkout_native: bool = True) -> Path:
    env_bin = os.environ.get("HIRSEL_BIN")
    if env_bin:
        cand = Path(env_bin)
        if _has_self_host_seed(cand):
            return cand
    # The checkout's own native CLI runs this source's `self-host` verbs; an older seed may stage fewer tools.
    own = (native_cli_dir(root) / "hirsel",) if checkout_native else ()
    for cand in (*own, staged_hirsel(root=root), cache_root() / "self-host/hirsel"):
        if _has_self_host_seed(cand):
            return cand
    dev_cli = cache_root() / "development-cli"
    if dev_cli.is_dir():
        cands = [d / "hirsel" for d in dev_cli.iterdir() if d.is_dir() and _has_self_host_seed(d / "hirsel")]
        if cands:
            cands.sort(key=lambda p: p.stat().st_mtime, reverse=True)
            return cands[0]
    on_path = shutil.which("hirsel")
    if on_path and _has_self_host_seed(Path(on_path).resolve()):
        return Path(on_path).resolve()
    raise Refused("no standalone self-hosting hirsel seed found (set HIRSEL_BIN or install ~/.cache/hirsel/self-host/hirsel)")


def _bootstrap_recheck_layout(root: Path, source: Path, seed: Path, tasks_shell: bytes | None):
    # Seeds before contracts v2 emit one `recheck_claim()`: stage the v2 emitter from a view in that shape.
    listed = subprocess.run(["git", "ls-files", "-z", "-co", "--exclude-standard"], cwd=root, capture_output=True, check=True)
    present = [rel for rel in listed.stdout.split(b"\0") if rel and os.path.lexists(root / os.fsdecode(rel))]
    subprocess.run(["xargs", "-0", "cp", "-Pl", "--parents", "-t", str(source)], input=b"\0".join(present), cwd=root, check=True)
    contracts = json.loads((root / "proofs/checked-ir/contracts.json").read_text())
    claim_id, claim = next((k, c) for k, c in contracts["claims"].items() if "lean4" in c.get("consumers", {}))
    claim["consumers"]["lean4"].update(contracts["consumers"]["lean4"])
    cli = source / "tools/self-hosting/prepared_recheck_cli.hirsel"
    for path, text in ((source / "proofs/checked-ir/contracts.json", json.dumps({"claims": {claim_id: claim}})),
                       (cli, cli.read_text() + "\nfn recheck_claims() -> List[(String, String, Claim)] "
                        "{ [(recheck_claim_id(), recheck_claim_name(), recheck_claim())] }\n")):
        path.unlink()  # a hard link into the checkout
        path.write_text(text)
    stage_hirsel(source / "bootstrap", root=source, refresh_units=False, tasks_shell=tasks_shell, seed=seed)
    return source / "bootstrap/hirsel"


def stage_hirsel(
    dest: Path | None = None,
    *,
    root: Path = ROOT,
    refresh_units: bool = True,
    tasks_shell: bytes | None = None,
    launcher_shell: bytes | None = None,
    seed: Path | None = None,
) -> dict:
    """Stage standalone `hirsel` and its sibling `toolchain/` via native `hirsel self-host stage`."""
    target = staged_hirsel_dir(root) if dest is None else dest
    try:
        out_rel = str(target.resolve().relative_to(root.resolve()))
    except ValueError as exc:
        raise Refused(f"staging destination {target} must lie inside checkout {root}") from exc
    if seed is None:
        seed = find_hirsel_seed(root)
    cmd = [str(seed), "self-host", "stage", "--out", out_rel]
    if not refresh_units:
        cmd.append("--no-refresh-units")
    with ExitStack() as staging:
        def supply(flag: str, shell: bytes, *pin: str) -> None:
            # Native staging requires a checkout-relative regular file.
            work = staging.enter_context(tempfile.TemporaryDirectory(dir=root, prefix=".shell-"))
            local = Path(work) / "shell"
            local.write_bytes(shell)
            cmd.extend([flag, str(local.relative_to(root)), *pin])

        if tasks_shell is not None:
            supply("--tasks-shell", tasks_shell)
        if launcher_shell is not None:
            supply("--launcher-shell", launcher_shell, sha256_bytes(launcher_shell))

        def run_stage() -> subprocess.CompletedProcess:
            # Older seeds refuse this layout: stage a compiler that reads it, then rerun the checked stage with it.
            proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
            if proc.returncode and "contracts.json must pin exactly one rechecked claim" in proc.stderr:
                work = Path(staging.enter_context(tempfile.TemporaryDirectory(dir=root, prefix=".recheck-seed-")))
                cmd[0] = str(_bootstrap_recheck_layout(root, work, seed, tasks_shell))
                proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
            return proc
        profiler = (target == native_cli_dir(root) and (root / "tools/prof/build.sh").is_file()
                    and sys.platform == "linux" and platform.machine() == "x86_64")
        if profiler:
            # Bootstrap seeds may predate --prof-shell. Build the compiler that will pin the helper first.
            seed_record = seed.parent / "record.json"
            if not (seed_record.is_file() and "prof_digest" in json.loads(_read_regular_nofollow(seed_record))):
                proc = run_stage()
                if proc.returncode:
                    raise Refused(f"profiler bootstrap failed: {proc.stderr.strip()}")
                cmd[0] = str(target / "hirsel")
            shell_dir = Path(staging.enter_context(tempfile.TemporaryDirectory(dir=root, prefix=".prof-shell-")))
            build = subprocess.run(["bash", "tools/prof/build.sh", cmd[0], str(shell_dir.relative_to(root))], cwd=root,
                                   env=dict(os.environ, PATH=os.environ.get("PATH") or os.defpath), capture_output=True, text=True)
            if build.returncode:
                raise Refused(f"profiler shell build failed: {build.stderr.strip()}")
            cmd.extend(["--prof-shell", str(shell_dir.relative_to(root) / "prof-shell")])
        proc = run_stage()
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    doc = json.loads(proc.stdout)
    if profiler:
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        image = _read_regular_nofollow(target / "toolchain/libexec/hirsel/prof", max_bytes=64 << 20)
        if record.get("prof_digest") != sha256_bytes(image):
            raise Refused("staged profiler does not match record.json")
    if tasks_shell is not None:
        digest = sha256_bytes(tasks_shell)
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        if (record.get("tasks_shell_digest") != digest
                or sha256_bytes(_read_regular_nofollow(target / "toolchain/tasks-shell", max_bytes=64 << 20)) != digest):
            raise Refused("staged Tasks shell does not match the requested shell and record.json")
        doc["tasks_shell_digest"] = digest
    if launcher_shell is not None:
        digest = sha256_bytes(launcher_shell)
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        if (record.get("launcher_shell_digest") != digest
                or sha256_bytes(_read_regular_nofollow(target / "toolchain/launcher-shell", max_bytes=64 << 20)) != digest):
            raise Refused("staged launcher shell does not match the requested shell and record.json")
    doc["hit"] = bool(doc.get("launcher_hit"))
    return doc


def build_tasks_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI with `cli`."""
    with tempfile.TemporaryDirectory(prefix="tasks-shell-") as work:
        proc = subprocess.run(["bash", str(root / "runtime/hirsel-direct-shells/build.sh"), work, str(cli)],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"Tasks shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "sim.shell", max_bytes=64 << 20)


def build_launcher_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 launcher shell from this checkout's runtime with `cli`."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".launcher-shell-") as work:
        rt_build = Path(work) / "rt-build"
        steps = (
            [str(cli), "build", "compiler/hirsel-runtime-build", "--frozen", "-o", str(rt_build.relative_to(root))],
            ["bash", "runtime/hirsel-launcher-shell/build.sh", str(rt_build), "linux-x86_64", work],
        )
        for step in steps:
            proc = subprocess.run(step, cwd=root, env=dict(os.environ, HIRSEL=str(cli)), capture_output=True, text=True)
            if proc.returncode:
                raise Refused(f"launcher shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "linux-x86_64", max_bytes=64 << 20)


# Every source a staged launcher, Tasks or profiler shell is linked from. A kit's shells are current
# only for the fingerprint of these trees.
SHELL_TREES = ("runtime", "compiler/hirsel-runtime-build", "compiler/hirsel-macho-input",
               "compiler/hirsel-source", "tools/prof")
SHELL_INPUTS = "shell.inputs.json"


def shell_inputs_fingerprint(root: Path = ROOT) -> str:
    """SHA-256 over the tracked and untracked files of SHELL_TREES, as the working tree holds them."""
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                             *SHELL_TREES], cwd=root, capture_output=True, check=True).stdout
    h = hashlib.sha256(b"hirsel.shell.inputs.v2\0")
    for rel in sorted(set(filter(None, listed.split(b"\0")))):
        path = root / os.fsdecode(rel)
        if path.is_symlink():
            data = b"link:" + os.fsencode(os.readlink(path))
        elif path.is_file():
            data = _read_regular_nofollow(path)
        else:
            continue
        _hash_field(h, rel)
        _hash_field(h, data)
    return h.hexdigest()


def _recorded_shell_inputs(dest: Path) -> dict | None:
    path = dest / SHELL_INPUTS
    if path.is_symlink() or not path.is_file():
        return None
    try:
        return json.loads(_read_regular_nofollow(path, max_bytes=4096))
    except ValueError:
        return None


def _shell_record(inputs: str, launcher_shell: bytes, tasks_shell: bytes) -> dict:
    return {"inputs": inputs, "launcher_shell_digest": sha256_bytes(launcher_shell),
            "tasks_shell_digest": sha256_bytes(tasks_shell)}


def stage_shell_kit(dest: Path, *, root: Path = ROOT, tasks_shell: bytes | None, launcher_shell: bytes | None,
                    seed: Path | None = None) -> dict:
    """Stage `dest` with the given shells when `dest` records them as linked from this checkout's shell sources.

    Seeds and cached kits carry the shells of the sources they were built from. Any other shell, or a
    Tasks shell this checkout's ABI refuses, is relinked with the staged CLI and recorded beside the kit."""
    inputs = shell_inputs_fingerprint(root)
    if (tasks_shell is not None and launcher_shell is not None
            and _recorded_shell_inputs(dest) == _shell_record(inputs, launcher_shell, tasks_shell)):
        try:
            return stage_hirsel(dest, root=root, refresh_units=False, tasks_shell=tasks_shell,
                                launcher_shell=launcher_shell, seed=seed)
        except Refused as exc:
            if "invalid --tasks-shell: standalone.read_shell refused" not in str(exc):
                raise
    (dest / SHELL_INPUTS).unlink(missing_ok=True)
    (dest / "toolchain/tasks-shell").unlink(missing_ok=True)
    stage_hirsel(dest, root=root, refresh_units=False, seed=seed)
    cli = dest / "hirsel"
    # Only the Linux x86-64 launcher links here; other hosts keep the seed's.
    linux_x86 = sys.platform == "linux" and platform.machine() == "x86_64"
    launcher = build_launcher_shell(cli, root) if linux_x86 else None
    tasks = build_tasks_shell(cli, root)
    doc = stage_hirsel(dest, root=root, refresh_units=False, tasks_shell=tasks, launcher_shell=launcher, seed=cli)
    staged = _read_regular_nofollow(dest / "toolchain/launcher-shell", max_bytes=64 << 20)
    atomic_write_bytes(dest / SHELL_INPUTS, canonical_json(_shell_record(inputs, staged, tasks)), mode=0o400)
    return doc


def ensure_staged_hirsel(dest: Path | None = None, *, root: Path = ROOT, refresh_units: bool = True) -> Path:
    target = staged_hirsel_dir(root) if dest is None else dest
    stage_hirsel(target, root=root, refresh_units=refresh_units)
    return target / "hirsel"


def gen_units(root: Path = ROOT, *, write: bool = True) -> dict:
    """Generate and verify checkout Hirsel units via native `hirsel self-host gen-units`."""
    seed = find_hirsel_seed(root)
    cmd = [str(seed), "self-host", "gen-units"]
    if write:
        cmd.append("--write")
    proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(proc.stderr.strip() or f"hirsel self-host gen-units failed ({proc.returncode})")
    return json.loads(proc.stdout)


def stage_config_export(
    root: Path = ROOT,
    *,
    out_rel: str = "target/hirsel-config-export",
    sources_only: bool = False,
) -> dict:
    """Stage zero-import hirsel-config-export, schema-generator, and schema-sources.json via native `hirsel self-host`."""
    seed = find_hirsel_seed(root)
    cmd = [str(seed), "self-host", "stage-config-export", "--out", out_rel]
    if sources_only:
        cmd.append("--sources-only")
    proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(proc.stderr.strip() or f"hirsel self-host stage-config-export failed ({proc.returncode})")
    doc = json.loads(proc.stdout)
    resolved = Path(root).resolve()
    result = dict(doc)
    result["dir"] = str(resolved / doc["out"])
    result["sources"] = str(resolved / doc["sources"])
    if not sources_only:
        result["exporter"] = str(resolved / doc["exporter"])
        result["generator"] = str(resolved / doc["generator"])
        result["pin"] = {
            "inputs": doc["inputs_sha256"],
            "key": doc["key"],
            "sha256": doc["exporter_sha256"],
            "generator": doc["generator_sha256"],
            "sources": doc["sources_sha256"],
        }
    return result


def emit_config_projections(exporter: Path | str, request: dict[str, str]) -> dict[str, dict]:
    """Run staged zero-import hirsel-config-export over a {root/sha: hex_bytes} request map."""
    cmd = [str(exporter)] if isinstance(exporter, (str, os.PathLike)) else list(exporter)
    records = {}
    for key, contents in request.items():
        expected, _ = key.split("/", 1)
        proc = subprocess.run([*cmd, expected, "/dev/stdin"], input=bytes.fromhex(contents), capture_output=True, env={})
        records[key] = {
            "status": proc.returncode,
            "stdout": proc.stdout.decode(),
            "stderr": proc.stderr.decode(),
        }
    return records


def project_config_corpus(exporter: Path | str, output: Path, *, root: Path = ROOT) -> tuple[str, int]:
    """Emit canonical repository *.hcfg projections using the staged zero-import exporter."""
    from tools.lib import hcfg

    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", "*.hcfg"],
                            cwd=root, capture_output=True, check=True).stdout
    files = [file.read_bytes() for rel in sorted(set(filter(None, listed.split(b"\0"))))
             if (file := Path(root) / os.fsdecode(rel)).is_file() and not file.is_symlink()]
    request = {hcfg.projection_key("--auto", data): data.hex() for data in files}
    records = emit_config_projections(exporter, request)
    raw = (json.dumps(records, sort_keys=True, allow_nan=False) + "\n").encode()
    atomic_write_bytes(Path(output), raw, mode=0o444)
    return sha256_bytes(raw), len(records)


def _native_tasks_shell(root: Path, dest: Path) -> bytes | None:
    if sys.platform != "linux" or platform.machine() != "x86_64":
        return None
    # An explicitly supplied Linux x86-64 Sim shell wins over the cached kit's.
    if shell := os.environ.get("HIRSEL_TARGET_SHELL_X86_64"):
        return _read_regular_nofollow((root / shell).resolve(strict=True), max_bytes=64 << 20)
    record = dest / "record.json"
    if not record.is_file():
        return None
    digest = json.loads(_read_regular_nofollow(record)).get("tasks_shell_digest")
    if digest is None:
        return None
    recorded = _recorded_shell_inputs(dest)
    if recorded is None or recorded.get("inputs") != shell_inputs_fingerprint(root) or recorded.get("tasks_shell_digest") != digest:
        raise Refused(f"the Tasks shell in {dest} was not linked from this checkout's shell sources; "
                      "restage it with `tools/compiler-cycle native`")
    data = _read_regular_nofollow(dest / "toolchain/tasks-shell", max_bytes=64 << 20)
    if sha256_bytes(data) != digest:
        raise Refused("cached Tasks shell does not match record.json")
    return data


class NativeBuildCache:
    """Thin client delegating format-3 `.hpack` sealing & verification to standalone `hirsel self-host`."""

    def __init__(self, root: Path, hirsel: Path, *, repo: Path = ROOT) -> None:
        self.root = root
        self._hirsel = hirsel
        self._repo = repo

    def close(self) -> None:
        return None

    def __enter__(self) -> NativeBuildCache:
        return self

    def __exit__(self, *_exc: object) -> None:
        self.close()

    @classmethod
    def open(
        cls,
        root: Path | None = None,
        *,
        create: bool = True,
        repo: Path = ROOT,
    ) -> NativeBuildCache:
        target = root if root is not None else cache_root() / "native-build-cache"
        if not target.is_absolute():
            raise Refused(f"cache root must be absolute: {target}")
        if target.is_symlink():
            raise Refused(f"symlinked cache root: {target}")
        key_path = target.parent / f"{target.name}.key"
        if key_path.is_symlink():
            raise Refused(f"symlinked cache key: {key_path}")
        hirsel = find_hirsel_seed(repo)
        if create:
            target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
            proc = subprocess.run(
                [str(hirsel), "self-host", "cache-init", "--cache", target.name, "--key-file", key_path.name],
                cwd=target.parent,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                raise Refused(proc.stderr.strip() or f"hirsel self-host cache-init failed ({proc.returncode})")
        else:
            if not target.is_dir() or not (target / "FORMAT").is_file() or not key_path.is_file():
                raise Refused(f"missing cache root or key: {target}")
        return cls(target, hirsel, repo=repo)

    def lookup(self, scope: bytes, key: bytes) -> tuple[bytes, Path] | None:
        if len(scope) != 32 or len(key) != 32:
            raise Refused("scope and key must be 32 bytes")
        fd, tmp_name = tempfile.mkstemp(prefix=".hirsel-get-", dir=self.root.parent)
        os.close(fd)
        tmp_path = Path(tmp_name)
        try:
            proc = subprocess.run(
                [
                    str(self._hirsel),
                    "self-host",
                    "cache-get",
                    "--cache",
                    self.root.name,
                    "--key-file",
                    f"{self.root.name}.key",
                    "--scope",
                    scope.hex(),
                    "--key",
                    key.hex(),
                    "--out",
                    tmp_path.name,
                ],
                cwd=self.root.parent,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                raise Refused(proc.stderr.strip() or f"hirsel self-host cache-get failed ({proc.returncode})")
            doc = json.loads(proc.stdout)
            if not doc.get("hit"):
                return None
            return _read_regular_nofollow(tmp_path), self.root.parent / doc["pack"]
        finally:
            tmp_path.unlink(missing_ok=True)

    def store(self, scope: bytes, key: bytes, data: bytes, *, producer: dict | None = None) -> Path:
        del producer
        if len(scope) != 32 or len(key) != 32:
            raise Refused("scope and key must be 32 bytes")
        if not data:
            raise Refused("cannot cache empty artifact")
        fd, tmp_name = tempfile.mkstemp(prefix=".hirsel-put-", dir=self.root.parent)
        tmp_path = Path(tmp_name)
        try:
            with os.fdopen(fd, "wb") as stream:
                stream.write(data)
            proc = subprocess.run(
                [
                    str(self._hirsel),
                    "self-host",
                    "cache-put",
                    "--cache",
                    self.root.name,
                    "--key-file",
                    f"{self.root.name}.key",
                    "--scope",
                    scope.hex(),
                    "--key",
                    key.hex(),
                    "--in",
                    tmp_path.name,
                ],
                cwd=self.root.parent,
                capture_output=True,
                text=True,
            )
            if proc.returncode != 0:
                raise Refused(proc.stderr.strip() or f"hirsel self-host cache-put failed ({proc.returncode})")
            doc = json.loads(proc.stdout)
            return self.root.parent / doc["pack"]
        finally:
            tmp_path.unlink(missing_ok=True)

    @staticmethod
    def _resolve_units(spec: ComponentSpec) -> list[tuple[str, bytes]]:
        if not spec.units:
            raise Refused(f"component {spec.name} has no units")
        resolved: list[tuple[str, bytes]] = []
        for mod, src in spec.units:
            if not mod:
                raise Refused(f"component {spec.name} has empty module name")
            resolved.append((mod, _read_regular_nofollow(src) if isinstance(src, Path) else src))
        return resolved

    def derive_key(
        self,
        producer: dict,
        spec: ComponentSpec,
        resolved_units: list[tuple[str, bytes]],
    ) -> tuple[bytes, bytes]:
        from .development import PIN

        pin_bytes = bytes.fromhex(PIN)
        prod_bytes = bytes.fromhex(producer["record"]["producer_sha256"])
        desc_bytes = bytes.fromhex(producer["kit"][1])
        shell_bytes = producer["kit"][0]
        target_bytes = spec.target.encode("utf-8")
        name_bytes = spec.name.encode("utf-8")
        if not shell_bytes or not target_bytes or not name_bytes or not resolved_units:
            raise Refused(f"invalid component key inputs for {spec.name}")

        scope_h = hashlib.sha256(b"hirsel.component-scope.v1\0" + pin_bytes)
        _hash_field(scope_h, target_bytes)

        key_h = hashlib.sha256(b"hirsel.component-artifact.v1\0" + pin_bytes + prod_bytes + desc_bytes)
        _hash_field(key_h, shell_bytes)
        _hash_field(key_h, target_bytes)
        _hash_field(key_h, name_bytes)
        key_h.update(struct.pack("<Q", len(spec.flags)))
        for flag in spec.flags:
            _hash_field(key_h, flag.encode("utf-8"))
        key_h.update(struct.pack("<Q", len(resolved_units)))
        for mod, data in resolved_units:
            _hash_field(key_h, mod.encode("utf-8"))
            _hash_field(key_h, data)
        sorted_deps = tuple(sorted(spec.deps))
        key_h.update(struct.pack("<Q", len(sorted_deps)))
        prev_dep: bytes | None = None
        for dep_name, dep_hex in sorted_deps:
            dep_name_b = dep_name.encode("utf-8")
            if not dep_name_b or len(dep_hex) != 64:
                raise Refused(f"invalid dependency digest for {dep_name}")
            if prev_dep is not None and dep_name_b <= prev_dep:
                raise Refused(f"duplicate dependency name: {dep_name}")
            prev_dep = dep_name_b
            _hash_field(key_h, dep_name_b)
            key_h.update(bytes.fromhex(dep_hex))
        return scope_h.digest(), key_h.digest()

    def build_component(
        self,
        spec: ComponentSpec,
        *,
        materialize: Path | None = None,
        mode: int = 0o555,
        producer: dict | None = None,
        builder: Builder | None = None,
    ) -> BuildResult:
        from .development import open_development
        from .session import fresh_layout

        started = time.monotonic_ns()
        resolved = self._resolve_units(spec)
        with tempfile.TemporaryDirectory(prefix="hirsel-build-") as tmp:
            work = Path(tmp)
            loaded = producer if producer is not None else open_development(work)
            scope, key = self.derive_key(loaded, spec, resolved)
            found = self.lookup(scope, key)
            if found is not None:
                data, pack_path = found
                if resolved != self._resolve_units(spec):
                    raise Refused(f"{spec.name} sources changed during lookup")
                hit = True
            else:
                if builder is not None:
                    data = builder(loaded, resolved, work)
                else:
                    dest = work / "artifact"
                    res = fresh_layout(
                        loaded["path"],
                        loaded["kit"],
                        resolved,
                        dest,
                        expected_sha256=loaded["record"]["producer_sha256"],
                        flags=spec.flags,
                    )
                    if res["rc"]:
                        raise Refused(f"{spec.name} layout failed ({res['rc']}): {res['stderr']}")
                    data = dest.read_bytes()
                    if sha256_bytes(data) != res["candidate_sha256"]:
                        raise Refused(f"{spec.name} bytes changed after layout")
                if resolved != self._resolve_units(spec):
                    raise Refused(f"{spec.name} sources changed during build")
                pack_path = self.store(scope, key, data, producer=loaded)
                hit = False
        if materialize is not None:
            if materialize.is_symlink():
                raise Refused(f"refusing to materialize over symlink: {materialize}")
            atomic_write_bytes(materialize, data, mode=mode)
        elapsed_ms = round((time.monotonic_ns() - started) / 1_000_000.0, 3)
        return BuildResult(
            name=spec.name,
            scope=scope.hex(),
            key=key.hex(),
            digest=sha256_bytes(data),
            data=data,
            hit=hit,
            pack_path=pack_path,
            elapsed_ms=elapsed_ms,
        )


def _verified_download(path: Path, digest: str, size: int) -> bool:
    return (
        not path.is_symlink()
        and path.is_file()
        and path.stat().st_size == size
        and sha256_file(path) == digest
    )


def ensure_pinned_asset(asset: dict, downloads_cache: Path, downloads_dir: Path | None = None) -> Path:
    digest, size = asset["sha256"], int(asset["size"])
    target = downloads_cache / digest
    if _verified_download(target, digest, size):
        return target
    downloads_cache.mkdir(mode=0o700, parents=True, exist_ok=True)
    guard = os.open(downloads_cache, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        if _verified_download(target, digest, size):
            return target
        if downloads_dir is not None:
            for cand in (downloads_dir / digest, downloads_dir / asset["name"]):
                if _verified_download(cand, digest, size):
                    fd, tmp = tempfile.mkstemp(prefix=f".{digest}.", dir=downloads_cache)
                    os.close(fd)
                    tmp_path = Path(tmp)
                    try:
                        shutil.copyfile(cand, tmp_path)
                        if not _verified_download(tmp_path, digest, size):
                            raise Refused(f"download mirror file changed during copy: {cand}")
                        tmp_path.chmod(0o444)
                        os.replace(tmp_path, target)
                    finally:
                        tmp_path.unlink(missing_ok=True)
                    return target
        fd, tmp = tempfile.mkstemp(prefix=f".{digest}.", dir=downloads_cache)
        os.close(fd)
        tmp_path = Path(tmp)
        try:
            fetch_verified(asset["url"], tmp_path, sha256=digest, size=size, label=asset["name"])
            tmp_path.chmod(0o444)
            os.replace(tmp_path, target)
        finally:
            tmp_path.unlink(missing_ok=True)
        return target
    finally:
        os.close(guard)


def _parse_llvm_lock(root: Path) -> dict[str, list[str]]:
    records: dict[str, list[str]] = {}
    for line in (root / "tools/native-toolchain/llvm-23.lock").read_text(encoding="utf-8").splitlines():
        s = line.strip()
        if not s or s.startswith("#"):
            continue
        parts = s.split()
        records[parts[0]] = parts[1:]
    return records


def _empty_shell_assets(root: Path, target: str) -> list[dict]:
    deb_arch = {"x86_64-unknown-linux-gnu": "amd64", "aarch64-unknown-linux-gnu": "arm64"}.get(target)
    if deb_arch is None:
        raise Refused(f"unsupported empty-shell target: {target}")
    recs = _parse_llvm_lock(root)
    pool = recs["asset_pool"][0]
    assets = []
    for key in ("bootstrap_llvm", "static_lld"):
        digest, size, name = recs[key]
        assets.append({"name": name, "url": f"{pool}/{name}", "sha256": digest, "size": int(size)})
    link_kit = json.loads((root / "tools/native-toolchain/native.lock.json").read_text(encoding="utf-8"))["link_kit"]
    for key in (f"glibc:{deb_arch}", f"glibc-dev:{deb_arch}", f"linux-headers:{deb_arch}", "abilists", "compiler-rt"):
        row = link_kit[key]
        assets.append({
            "name": row["url"].rsplit("/", 1)[-1],
            "url": row["url"],
            "sha256": row["sha256"],
            "size": int(row["size"]),
        })
    return assets


def _empty_shell_key(root: Path, target: str) -> str:
    startup = {
        "x86_64-unknown-linux-gnu": "tools/target-shell/x86_64-unknown-linux-gnu.s",
        "aarch64-unknown-linux-gnu": "tools/target-shell/aarch64-unknown-linux-gnu.s",
    }.get(target)
    if startup is None:
        raise Refused(f"unsupported empty-shell target: {target}")
    tracked = (
        "tools/native-toolchain/llvm-23.lock",
        "tools/native-toolchain/native.lock.json",
        "tools/native-toolchain/linux/glibc.symbols",
        "tools/target-shell/empty.ld",
        startup,
    )
    payload = {
        "schema": 2,
        "target": target,
        "inputs": {rel: sha256_file(root / rel) for rel in tracked},
    }
    return sha256_bytes(canonical_json(payload))


def _verify_cached_empty_shell(entry: Path, build_key: str, target: str) -> dict | None:
    if entry.is_symlink() or not entry.is_dir():
        return None
    shell_p, map_p, rec_p = entry / "hirsel-target-shell", entry / "link.map", entry / "receipt.json"
    for p in (shell_p, map_p, rec_p):
        if p.is_symlink() or not p.is_file() or (stat.S_IMODE(p.stat().st_mode) & 0o222):
            return None
    try:
        rec = json.loads(rec_p.read_text(encoding="utf-8"))
        if rec.get("build_key") != build_key or rec.get("target") != target:
            return None
        if sha256_file(shell_p) != rec.get("image_sha256"):
            return None
        if sha256_file(map_p) != rec.get("link_map_sha256"):
            return None
        return rec
    except (OSError, ValueError, KeyError, TypeError):
        return None


def ensure_empty_shell(
    *,
    target: str = LINUX_X86_TRIPLE,
    downloads_dir: Path | None = None,
    output: Path | None = None,
    force: bool = False,
    root: Path = ROOT,
    hirsel: Path | None = None,
) -> dict:
    """Build or verify cached Linux zero-import startup shell via native `hirsel self-host empty-shell`."""
    if sys.platform != "linux" or platform.machine() != "x86_64":
        raise Refused("native empty shell builder requires Linux x86-64")
    build_key = _empty_shell_key(root, target)
    shells_root = cache_root() / "empty-shell"
    downloads_cache = cache_root() / "native-kit" / "downloads"
    shells_root.mkdir(mode=0o700, parents=True, exist_ok=True)
    entry = shells_root / build_key

    guard = os.open(shells_root, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        cached_rec = None if force else _verify_cached_empty_shell(entry, build_key, target)
        if cached_rec is not None:
            receipt = cached_rec
            cached = True
        else:
            for asset in _empty_shell_assets(root, target):
                ensure_pinned_asset(asset, downloads_cache, downloads_dir)
            cli = ensure_staged_hirsel(root=root) if hirsel is None else Path(hirsel)
            with tempfile.TemporaryDirectory(prefix=".stage-", dir=shells_root) as stage_tmp:
                stage = Path(stage_tmp) / "entry"
                stage.mkdir(mode=0o700)
                proc = subprocess.run(
                    [
                        str(cli),
                        "self-host",
                        "empty-shell",
                        "--target",
                        target,
                        "--downloads",
                        str(downloads_cache),
                        "--out",
                        str(stage),
                        "--repo",
                        str(root),
                        "--json",
                    ],
                    capture_output=True,
                    text=True,
                )
                if proc.returncode != 0:
                    raise Refused(proc.stderr.strip() or f"hirsel self-host empty-shell failed ({proc.returncode})")
                info = json.loads(proc.stdout)
                receipt = {"build_key": build_key, **info}
                receipt_bytes = (json.dumps(receipt, indent=2, sort_keys=True) + "\n").encode("utf-8")
                atomic_write_bytes(stage / "receipt.json", receipt_bytes, mode=0o444)
                if entry.exists() or entry.is_symlink():
                    old = Path(stage_tmp) / "old"
                    entry.rename(old)
                    shutil.rmtree(old, ignore_errors=True)
                stage.rename(entry)
            if _verify_cached_empty_shell(entry, build_key, target) is None:
                raise Refused("published empty-shell entry failed post-write verification")
            cached = False
    finally:
        os.close(guard)

    shell_path = entry / "hirsel-target-shell"
    map_path = entry / "link.map"
    if output is not None:
        output.mkdir(parents=True, exist_ok=True)
        atomic_write_bytes(output / "hirsel-target-shell", shell_path.read_bytes(), mode=0o444)
        atomic_write_bytes(output / "link.map", map_path.read_bytes(), mode=0o444)
        atomic_write_bytes(output / "receipt.json", (entry / "receipt.json").read_bytes(), mode=0o444)
        shell_path = output / "hirsel-target-shell"
        map_path = output / "link.map"

    return {"shell": shell_path, "map": map_path, "receipt": receipt, "cached": cached}
