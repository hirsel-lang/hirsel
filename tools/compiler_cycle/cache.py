"""Native seed discovery, checkout staging and shell provenance."""

from __future__ import annotations

from collections import deque
from collections.abc import Iterable, Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import errno
import fcntl
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import time

from .errors import Refused
from tools.lib.atomic import atomic_write_bytes, canonical_json
from tools.lib.hashutil import sha256_bytes
from tools.lib.hdata import product

ROOT = Path(__file__).resolve().parents[2]
SELF_HOST_STAGE_CMD = "hirsel self-host stage --out target/self-host-stage"
ARM64_LINUX = "aarch64-unknown-linux-gnu"
os.environ["LC_ALL"] = "C"


_STREAM_CHUNK = 1 << 20
_FICLONE = 0x40049409
_RACY_STAT_NS = 50_000_000
_STAT_CACHE_LIMIT = 65536
_FILE_DIGEST_CACHE: dict[tuple[str, int, int, int, int, int], bytes] = {}
_TOOL_VERSION_CACHE: dict[tuple[str, int, int], bytes] = {}
_PROGRAM_REFS_CACHE: dict[tuple[str, int, int, int, int, int], frozenset[bytes]] = {}
_PROGRAM_REF_RE = re.compile(rb"core/programs/[A-Za-z0-9_./-]+")


def _read_regular_nofollow(path: Path, *, max_bytes: int | None = None) -> bytes:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"cannot open {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if not stat.S_ISREG(st.st_mode):
            raise Refused(f"expected a regular file: {path}")
        if max_bytes is not None and st.st_size > max_bytes:
            raise Refused(f"file exceeds limit ({st.st_size} > {max_bytes}): {path}")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            data = stream.read() if max_bytes is None else stream.read(max_bytes + 1)
        if max_bytes is not None and len(data) > max_bytes:
            raise Refused(f"file grew past limit while reading: {path}")
        return data
    finally:
        os.close(fd)


_DEFAULT_READ_REGULAR_NOFOLLOW = _read_regular_nofollow


def _stat_cache_key(path: Path, st: os.stat_result) -> tuple[str, int, int, int, int, int] | None:
    if time.time_ns() - max(st.st_mtime_ns, st.st_ctime_ns) <= _RACY_STAT_NS:
        return None
    return (str(path), st.st_dev, st.st_ino, st.st_mtime_ns, st.st_ctime_ns, st.st_size)


def _file_sha256_digest(path: Path, st: os.stat_result | None = None, *,
                        follow_symlinks: bool = False) -> bytes:
    """SHA-256 digest of regular file `path`, streaming in chunks and memoized by stat when non-racy."""
    if _read_regular_nofollow is not _DEFAULT_READ_REGULAR_NOFOLLOW:
        data = path.read_bytes() if follow_symlinks else _read_regular_nofollow(path)
        return hashlib.sha256(data).digest()
    flags = os.O_RDONLY | os.O_CLOEXEC | (0 if follow_symlinks else os.O_NOFOLLOW)
    if st is not None and stat.S_ISREG(st.st_mode):
        cache_key = _stat_cache_key(path, st)
        if cache_key is not None and (cached := _FILE_DIGEST_CACHE.get(cache_key)) is not None:
            return cached
    try:
        fd = os.open(path, flags)
    except OSError as exc:
        raise Refused(f"cannot open {path}: {exc}") from exc
    try:
        fst = os.fstat(fd)
        if not stat.S_ISREG(fst.st_mode):
            raise Refused(f"expected a regular file: {path}")
        cache_key = _stat_cache_key(path, fst)
        if cache_key is not None and (cached := _FILE_DIGEST_CACHE.get(cache_key)) is not None:
            return cached
        h = hashlib.sha256()
        while chunk := os.read(fd, _STREAM_CHUNK):
            h.update(chunk)
        digest = h.digest()
        if cache_key is not None:
            if len(_FILE_DIGEST_CACHE) >= _STAT_CACHE_LIMIT:
                _FILE_DIGEST_CACHE.clear()
            _FILE_DIGEST_CACHE[cache_key] = digest
        return digest
    finally:
        os.close(fd)


def _copy_and_hash_regular_nofollow(src: Path, dst: Path, *, max_bytes: int | None = None,
                                    mode: int = 0o600) -> str:
    """Copy regular file `src` to `dst` using reflink or streaming chunks, returning its SHA-256 hex digest."""
    try:
        sfd = os.open(src, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"cannot open {src}: {exc}") from exc
    try:
        st = os.fstat(sfd)
        if not stat.S_ISREG(st.st_mode):
            raise Refused(f"expected a regular file: {src}")
        if max_bytes is not None and st.st_size > max_bytes:
            raise Refused(f"file exceeds limit ({st.st_size} > {max_bytes}): {src}")
        dfd = os.open(dst, os.O_RDWR | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW | os.O_CLOEXEC, mode)
        try:
            cloned = False
            if sys.platform == "linux":
                try:
                    fcntl.ioctl(dfd, _FICLONE, sfd)
                    cloned = True
                except OSError:
                    pass
            h = hashlib.sha256()
            total = 0
            read_fd = dfd if cloned else sfd
            if cloned:
                os.lseek(dfd, 0, os.SEEK_SET)
            while chunk := os.read(read_fd, _STREAM_CHUNK):
                total += len(chunk)
                if max_bytes is not None and total > max_bytes:
                    raise Refused(f"file grew past limit while reading: {src}")
                h.update(chunk)
                if not cloned:
                    view = memoryview(chunk)
                    while view:
                        written = os.write(dfd, view)
                        view = view[written:]
            os.fchmod(dfd, mode)
            return h.hexdigest()
        except BaseException:
            try:
                os.unlink(dst)
            except OSError:
                pass
            raise
        finally:
            os.close(dfd)
    finally:
        os.close(sfd)


def _link_or_copy_file(src: Path, dst: Path) -> None:
    """Hard-link `src` to `dst` when on the same filesystem, else copy via reflink or streaming."""
    try:
        os.link(src, dst)
        return
    except OSError:
        pass
    shutil.copyfile(src, dst)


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


# How many finished entries of each kind the local store keeps, the least recently used going first.
LOCAL_ENTRIES = {"linked-shells": 64, "core-kits": 12}
# One stored tree: each path with its mode and its bytes, or None for a directory.
Tree = dict[str, tuple[int, bytes | None]]


def _local_store(kind: str) -> Path | None:
    """The directory of finished `kind` entries in the user cache, or None when it is off or cannot be written."""
    if os.environ.get("HIRSEL_LOCAL_CACHE") == "0":
        return None
    try:
        store = cache_root() / "compiler-cycle-local" / kind
        store.mkdir(mode=0o700, parents=True, exist_ok=True)
    except (OSError, Refused):
        return None
    return store if os.access(store, os.W_OK | os.X_OK) else None


def _discard(entry: Path) -> None:
    """Remove a stored entry so that no reader sees part of it."""
    gone = entry.with_name(f".gone-{entry.name}-{os.getpid()}-{time.monotonic_ns()}")
    try:
        entry.rename(gone)
    except OSError:
        return
    shutil.rmtree(gone, ignore_errors=True)


def _keep(kind: str, key: str, source: Tree | Path) -> None:
    """Store `source` (an in-memory `Tree` or a directory `Path`) under `key` in one rename.

    A store that fails costs only a later miss."""
    store = _local_store(kind)
    if store is None:
        return
    try:
        with tempfile.TemporaryDirectory(dir=store, prefix=".new-") as held:
            new = Path(held) / key
            new.mkdir()
            rows = []
            if isinstance(source, Path):
                for each in sorted(source.rglob("*")):
                    st = each.lstat()
                    rel = str(each.relative_to(source))
                    mode = stat.S_IMODE(st.st_mode)
                    if stat.S_ISDIR(st.st_mode):
                        rows.append([rel, mode, None])
                    else:
                        tmp_blob = new / f".blob-{len(rows)}"
                        digest = _copy_and_hash_regular_nofollow(each, tmp_blob, mode=0o600)
                        blob = new / digest
                        if blob.exists():
                            tmp_blob.unlink()
                        else:
                            tmp_blob.replace(blob)
                        rows.append([rel, mode, digest])
            else:
                for name, (mode, data) in sorted(source.items()):
                    digest = None if data is None else sha256_bytes(data)
                    rows.append([name, mode, digest])
                    if data is not None:
                        blob = new / digest
                        if not blob.exists():
                            blob.write_bytes(data)
            listed = canonical_json(rows)
            (new / "entry.json").write_bytes(sha256_bytes(listed).encode() + b"\n" + listed)
            if os.environ.get("HIRSEL_FRESH") == "1":
                _discard(store / key)
            try:
                new.rename(store / key)
            except OSError as exc:
                # Another run stored this key first.
                if exc.errno not in (errno.ENOTEMPTY, errno.EEXIST):
                    raise
        entries = []
        for entry in store.iterdir():
            try:
                entries.append((entry.stat().st_mtime, entry))
            except FileNotFoundError:
                continue
        entries.sort(reverse=True)
        for _, entry in [row for row in entries if not row[1].name.startswith(".")][LOCAL_ENTRIES[kind]:]:
            _discard(entry)
        for used, entry in entries:
            # A run that was killed left these.
            if entry.name.startswith(".") and time.time() - used > 86400:
                shutil.rmtree(entry, ignore_errors=True)
    except (OSError, Refused) as exc:
        print(f"compiler-cycle: {kind} entry not kept: {exc}", file=sys.stderr)


def _recall(kind: str, key: str) -> Tree | None:
    """The tree stored under `key`, or None when there is no whole one. HIRSEL_FRESH=1 finds none."""
    store = _local_store(kind)
    if store is None or os.environ.get("HIRSEL_FRESH") == "1" or not (store / key).is_dir():
        return None
    entry = store / key
    try:
        digest, _, listed = _read_regular_nofollow(entry / "entry.json").partition(b"\n")
        if sha256_bytes(listed).encode() != digest:
            raise ValueError("its list is damaged")
        tree: Tree = {}
        for name, mode, sha256 in json.loads(listed):
            data = None if sha256 is None else _read_regular_nofollow(entry / sha256)
            if data is not None and sha256_bytes(data) != sha256:
                raise ValueError(f"{name} is damaged")
            tree[name] = (mode, data)
        os.utime(entry)
        return tree
    except (OSError, Refused, ValueError) as exc:
        print(f"compiler-cycle: {kind} entry {key} ignored: {exc}", file=sys.stderr)
        _discard(entry)
        return None


def _recall_to_dir(kind: str, key: str, dest: Path) -> dict[str, str] | None:
    """Stream-restore the verified entry stored under `key` into new directory `dest`.

    Returns `{rel_path: verified_sha256}` on hit, or None on miss/damage. Uses copies or reflinks
    (never hard links), so a CLI executable always has `st_nlink == 1`."""
    store = _local_store(kind)
    if store is None or os.environ.get("HIRSEL_FRESH") == "1" or not (store / key).is_dir():
        return None
    entry = store / key
    try:
        digest, _, listed = _read_regular_nofollow(entry / "entry.json").partition(b"\n")
        if sha256_bytes(listed).encode() != digest:
            raise ValueError("its list is damaged")
        rows = json.loads(listed)
        dest.mkdir(mode=0o700)
        dirs: list[tuple[Path, int]] = []
        verified: dict[str, str] = {}
        for name, mode, expected_sha256 in rows:
            rel = Path(name)
            if rel.is_absolute() or ".." in rel.parts:
                raise ValueError(f"invalid entry path {name!r}")
            path = dest / rel
            if expected_sha256 is None:
                path.mkdir(mode=0o700, parents=True, exist_ok=True)
                dirs.append((path, mode))
            else:
                path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                got = _copy_and_hash_regular_nofollow(entry / expected_sha256, path, mode=mode)
                if got != expected_sha256:
                    raise ValueError(f"{name} is damaged")
                verified[name] = got
        for dir_path, mode in sorted(dirs, key=lambda item: len(item[0].parts), reverse=True):
            dir_path.chmod(mode)
        os.utime(entry)
        return verified
    except (OSError, Refused, ValueError) as exc:
        shutil.rmtree(dest, ignore_errors=True)
        print(f"compiler-cycle: {kind} entry {key} ignored: {exc}", file=sys.stderr)
        _discard(entry)
        return None


OFFLINE = "HIRSEL_OFFLINE is set"


def _offline() -> bool:
    """Whether a CLI started here would refuse every request to the remote cache."""
    return os.environ.get("HIRSEL_OFFLINE") == "1"


# HIRSEL_* settings that choose where, when or how fast a build runs. Every other one is part of a key.
NEUTRAL_ENV = re.compile(r"HIRSEL|HIRSEL_(BIN|CACHE_DIR|OFFLINE|REMOTE|FRESH|LOCAL_CACHE|JOBS|MAX_JOBS|CYCLE_JOBS|"
                         r"MEMORY_LIMIT|NO_RESIDENT|MAX_RESIDENTS|RESIDENT_\w+)")
# What gcc reads beside its arguments.
CC_ENV = ("CPATH", "C_INCLUDE_PATH", "LIBRARY_PATH", "COMPILER_PATH", "GCC_EXEC_PREFIX", "LD_RUN_PATH", "SOURCE_DATE_EPOCH")


def _settings() -> list[str]:
    return [f"{name}={value}" for name, value in sorted(os.environ.items())
            if name in CC_ENV or name.startswith("HIRSEL") and not NEUTRAL_ENV.fullmatch(name)]


def _reads_local() -> bool:
    """Whether a kit found by its path may stand for one staged here. It does not say which settings made it."""
    return not _settings() and os.environ.get("HIRSEL_FRESH") != "1" and os.environ.get("HIRSEL_LOCAL_CACHE") != "0"


def _tool_version(tool: str) -> bytes:
    path = shutil.which(tool)
    if path is None:
        return b"none"
    cache_key: tuple[str, int, int] | None = None
    try:
        st = os.stat(path)
        cache_key = (path, st.st_mtime_ns, st.st_size)
        if (cached := _TOOL_VERSION_CACHE.get(cache_key)) is not None:
            return cached
    except OSError:
        pass
    out = path.encode() + b"\0" + subprocess.run([path, "--version"], capture_output=True).stdout
    if cache_key is not None:
        _TOOL_VERSION_CACHE[cache_key] = out
    return out


def _key(kind: str, *fields: bytes) -> str:
    """A key of `fields`, this machine's target, the settings a build can read and the C tools that link."""
    h = hashlib.sha256(f"hirsel.{kind}.v1\0".encode())
    tools = [_tool_version(tool) for tool in ("gcc", "ld")]
    for field in (_host_target().encode(), canonical_json(_settings()), *tools, *fields):
        _hash_field(h, field)
    return h.hexdigest()


def _digests_hash(entries: Iterable[tuple[bytes, bytes]]) -> bytes:
    h = hashlib.sha256()
    for name, digest in entries:
        _hash_field(h, name)
        _hash_field(h, digest)
    return h.digest()


def staged_hirsel_dir(root: Path = ROOT) -> Path:
    return root / "target/self-host-stage"


def staged_hirsel(root: Path = ROOT) -> Path:
    return staged_hirsel_dir(root) / "hirsel"


def _self_host_seed(path: Path, *, allow_directory: bool = False) -> Path | None:
    """Pin the selected kit before checking its executable and adjacent toolchain."""
    try:
        binary = path.resolve(strict=True)
        if allow_directory and binary.is_dir():
            binary = (binary / "hirsel").resolve(strict=True)
    except (OSError, RuntimeError):
        return None
    if binary.is_file() and os.access(binary, os.X_OK) and (binary.parent / "toolchain/launcher-shell").is_file():
        return binary
    return None


def native_cli_dir(root: Path = ROOT) -> Path:
    return root / "target/hirsel-native"


def find_hirsel_seed(root: Path = ROOT) -> Path:
    env_bin = os.environ.get("HIRSEL_BIN")
    if env_bin:
        cand = _self_host_seed(Path(env_bin))
        if cand is None:
            raise Refused(f"HIRSEL_BIN names {Path(env_bin).absolute()}, "
                          "which is not an executable hirsel with its toolchain/ beside it")
        return cand
    env_kit = os.environ.get("HIRSEL_COMPILER_KIT")
    if env_kit:
        cand = _self_host_seed(Path(env_kit) / "hirsel")
        if cand is None:
            raise Refused(
                f"HIRSEL_COMPILER_KIT names {env_kit}, which does not contain an executable hirsel with its toolchain/ beside it"
            )
        return cand
    # The checkout's own native CLI runs this source's `self-host` verbs; an older seed may stage fewer tools.
    for path in (native_cli_dir(root) / "hirsel", staged_hirsel(root=root)):
        if cand := _self_host_seed(path):
            return cand
    shared = cache_root()
    if cand := _self_host_seed(shared / "live/hirsel"):
        return cand
    on_path = shutil.which("hirsel")
    if on_path and (cand := _self_host_seed(Path(on_path))) and not cand.is_relative_to(shared.resolve()):
        return cand
    raise Refused(
        f"no standalone self-hosting hirsel seed found at {shared}/live/hirsel or outside the cache on PATH "
        "(set HIRSEL_BIN or HIRSEL_COMPILER_KIT)"
    )


def _runtime_driver(root: Path, cli: Path, work: Path) -> list[str]:
    # Runtime package builds must be outside the checkout workspace. Hirsel rejects
    # temporary packages inside root/hirsel.hdata when they are not workspace members.
    work = work.resolve()
    tools = work / "runtime-tools"
    build = subprocess.run(["make", "-sf", "runtime/tests/Makefile", f"OUT={tools}"], cwd=root,
                           env=dict(os.environ, HIRSEL=str(cli), TMPDIR=str(work)), capture_output=True, text=True)
    if build.returncode:
        raise Refused(f"runtime driver build failed: {build.stderr.strip()}")
    return [str(tools / "host"), str(tools / "driver")]


class _SeedBuildFailed(Refused):
    """The seed couldn't read the compiler sources or build C1."""


def _log_phase(phase: str, state: str, *, wall_s: float | None = None, detail: str = "") -> None:
    ts = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    parts = [f"compiler-cycle: [{ts}] phase={phase} state={state}"]
    if wall_s is not None:
        parts.append(f"wall_s={wall_s:.1f}")
    if detail:
        parts.append(detail)
    print(" ".join(parts), file=sys.stderr, flush=True)


def _receipt_detail(receipt: object) -> str:
    if not isinstance(receipt, dict):
        return ""
    parts: list[str] = []
    if stage_mode := receipt.get("stage_mode"):
        parts.append(f"mode={stage_mode}")
    if fixpoint := receipt.get("driver_fixpoint"):
        parts.append(f"fixpoint={fixpoint}")
    for key, label in (("c1_ms", "c1_s"), ("c2_ms", "c2_s"), ("c3_ms", "c3_s")):
        raw = receipt.get(key)
        if raw is not None:
            try:
                parts.append(f"{label}={float(raw) / 1000.0:.1f}")
            except (TypeError, ValueError):
                pass
    if "launcher_hit" in receipt:
        parts.append(f"launcher_hit={str(bool(receipt['launcher_hit'])).lower()}")
    return " ".join(parts)


def stage_hirsel(target: Path, *, root: Path, seed: Path, tasks_shell: bytes | None = None,
                 launcher_shell: bytes | None = None, exec_runtime: tuple[bytes, bytes] | None = None,
                 recording_shell: bytes | None = None, memory_shell: bytes | None = None,
                 observing_shell: bytes | None = None, windows_session: bytes | None = None,
                 remote_client: bytes | None = None, compiler_kit: bool = False,
                 skip_fixpoint: bool = False) -> dict:
    if compiler_kit and any(x is not None for x in (recording_shell, memory_shell, observing_shell,
                                                    windows_session, remote_client)):
        raise Refused("--compiler-kit does not accept variant shells, Windows session or remote client")
    out_rel = str(target.resolve().relative_to(root.resolve()))
    cmd = [str(seed), "self-host", "stage"]
    if compiler_kit:
        cmd.append("--compiler-kit")
    elif skip_fixpoint:
        cmd.append("--skip-fixpoint")
    cmd.extend(["--out", out_rel, "--no-refresh-units"])
    with ExitStack() as staging:
        def local(data: bytes) -> str:
            # Native staging requires a checkout-relative regular file.
            work = staging.enter_context(tempfile.TemporaryDirectory(dir=root, prefix=".shell-"))
            path = Path(work) / "shell"
            path.write_bytes(data)
            return str(path.relative_to(root))

        if tasks_shell is not None:
            cmd.extend(["--tasks-shell", local(tasks_shell)])
        if launcher_shell is not None:
            cmd.extend(["--launcher-shell", local(launcher_shell), sha256_bytes(launcher_shell)])
        if exec_runtime is not None:
            cmd.extend(["--exec-shell", local(exec_runtime[0]), local(exec_runtime[1])])
        if memory_shell is not None:
            cmd.extend(["--memory-shell", local(memory_shell)])
        if observing_shell is not None:
            cmd.extend(["--observing-shell", local(observing_shell)])
        if windows_session is not None:
            cmd.extend(["--windows-session", local(windows_session)])
        if recording_shell is not None:
            cmd.extend(["--recording-shell", local(recording_shell), sha256_bytes(recording_shell)])
        if remote_client is not None:
            cmd.extend(["--remote-client", local(remote_client)])
        proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
        if (proc.returncode != 0 and skip_fixpoint and not compiler_kit
                and "--skip-fixpoint" in proc.stderr):
            proc = subprocess.run([arg for arg in cmd if arg != "--skip-fixpoint"],
                                  cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        detail = proc.stderr.strip()
        message = f"hirsel self-host stage failed ({proc.returncode}): {detail}"
        # The seed checks the captured decoder in-process even after building C1.
        # C2 and C3 failures already come from the checkout compiler.
        why = detail.removeprefix("hirsel self-host: ").lower()
        if (proc.returncode in (1, 2)
                and re.match(r"c[01]\b.*\bfailed\b|failed to parse compiler/|std@1 decoder capture:", why)
                and not re.search(r"reference check refused|undecodable instruction|timed out|out of memory", why)):
            raise _SeedBuildFailed(message)
        raise Refused(message)
    try:
        receipt = json.loads(proc.stdout)
    except (TypeError, ValueError) as exc:
        raise Refused(f"hirsel self-host stage returned invalid JSON: {exc}") from exc
    if compiler_kit and (target / "record.json").is_file():
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        if record.get("stage_mode") != "compiler-kit":
            raise Refused("staged compiler-kit record.json does not report stage_mode=compiler-kit")
    if memory_shell is not None and _variant_shell(target, "memory") != memory_shell:
        raise Refused("staged memory-shell digest mismatch")
    if observing_shell is not None and _variant_shell(target, "observing") != observing_shell:
        raise Refused("staged observing-shell digest mismatch")
    if windows_session is not None and _held_windows_session(target).get("windows_session") != windows_session:
        raise Refused("staged Windows session digest mismatch")
    if recording_shell is not None and _variant_shell(target, "recording") != recording_shell:
        raise Refused("staged recording-shell digest mismatch")
    if tasks_shell is not None:
        digest = sha256_bytes(tasks_shell)
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        if (record.get("tasks_shell_digest") != digest
                or sha256_bytes(_read_regular_nofollow(target / "toolchain/tasks-shell", max_bytes=64 << 20)) != digest):
            raise Refused("staged Tasks shell does not match the requested shell and record.json")
    if launcher_shell is not None:
        digest = sha256_bytes(launcher_shell)
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        if (record.get("launcher_shell_digest") != digest
                or sha256_bytes(_read_regular_nofollow(target / "toolchain/launcher-shell", max_bytes=64 << 20)) != digest):
            raise Refused("staged launcher shell does not match the requested shell and record.json")
    if exec_runtime is not None:
        # An earlier stage here may have left another helper, in a directory named by its digest.
        for held in (target / "toolchain/runtime/linux-x86_64").iterdir():
            if held.name != sha256_bytes(exec_runtime[1]):
                shutil.rmtree(held)
    # The driver pins the Exec shell and helper; the files must be the ones supplied.
    if exec_runtime is not None and _staged_exec_runtime(target) != exec_runtime:
        raise Refused("staged Exec shell and helper do not match the requested runtime")
    return receipt


def _staged_exec_runtime(kit: Path) -> tuple[bytes, bytes] | None:
    """The Exec shell and helper staged in `kit`, or None when it stages no Exec runtime."""
    shell_path = kit / "toolchain/exec-shell"
    helpers = sorted((kit / "toolchain/runtime/linux-x86_64").glob("*/hirsel-exec-helper"))
    if not shell_path.exists() and not helpers:
        return None
    if not shell_path.is_file() or len(helpers) != 1:
        raise Refused(f"{kit} stages an incomplete Exec runtime")
    helper = _read_regular_nofollow(helpers[0], max_bytes=64 << 20)
    # The stage names the helper's directory by its digest.
    if helpers[0].parent.name != sha256_bytes(helper):
        raise Refused(f"{helpers[0]} does not match its digest directory")
    return _read_regular_nofollow(shell_path, max_bytes=64 << 20), helper


def _linker_step(what: str, argv: list[str], *, cli: Path, work: Path, cwd: Path, stdout=subprocess.PIPE) -> bytes:
    proc = subprocess.run(argv, cwd=cwd, env=dict(os.environ, HIRSEL=str(cli), TMPDIR=str(work)), stdout=stdout,
                          stderr=subprocess.PIPE)
    if proc.returncode:
        raise Refused(f"{what} failed: {proc.stderr.decode(errors='replace').strip()}")
    return proc.stdout or b""


@contextmanager
def _linker_work(root: Path, name: str) -> Iterator[Path]:
    """A new directory outside the checkout workspace for linking `name`."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.resolve().parent, prefix=f".{name}-") as work:
        yield Path(work).resolve()


def _rt_build(runtime: list[str]) -> str:
    return str(Path(runtime[1]).with_name("rt-build"))


def build_tasks_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI with `cli`."""
    with _linker_work(root, "tasks-shell") as work:
        return _direct_shell(cli, root, _runtime_driver(root, cli, work), work, "Tasks")


def _direct_shell(cli: Path, root: Path, runtime: list[str], work: Path, name: str, *options: str) -> bytes:
    _linker_step(f"{name} shell build", [*runtime, "direct", "runtime", _rt_build(runtime), str(work), str(cli),
                                         *options], cli=cli, work=work, cwd=root)
    return _read_regular_nofollow(work / "sim.shell", max_bytes=64 << 20)


def build_direct_shells(cli: Path, root: Path, runtime: list[str]) -> tuple[bytes, tuple[bytes, bytes]]:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI and its Exec shell and helper with `cli`.

    The helper links against this checkout's Linux x86-64 runtime archive, as the kit builder installs it."""
    with _linker_work(root, "direct-shells") as work:
        tasks = _direct_shell(cli, root, runtime, work, "Tasks")
        exec_shell = _read_regular_nofollow(work / "exec.shell", max_bytes=64 << 20)
        listed = _linker_step("runtime input listing", [*runtime, "inputs", "runtime", "linux-x86_64", "ordinary"],
                              cli=cli, work=work, cwd=root)
        with open(work / "libhirsel_rt_linux_x86_64.a", "wb") as archive:
            _linker_step("runtime archive build", [_rt_build(runtime), "--runtime-build", "--target=linux-x86_64",
                                                   "--emit=archive", *listed.decode().splitlines()],
                         cli=cli, work=work, cwd=root / "runtime", stdout=archive)
        _linker_step("Exec helper build", [*runtime, "exec-helper", "runtime", _rt_build(runtime), str(work),
                                           str(work / "helpers"), ""], cli=cli, work=work, cwd=root)
        return tasks, (exec_shell, _read_regular_nofollow(work / "helpers/linux-x86_64/hirsel-exec-helper",
                                                          max_bytes=64 << 20))


def build_variant_shell(cli: Path, root: Path, runtime: list[str], variant: str) -> bytes:
    with _linker_work(root, f"{variant}-shell") as work:
        return _direct_shell(cli, root, runtime, work, variant, "x86_64", f"--{variant}")


def build_windows_session(cli: Path, root: Path, runtime: list[str]) -> bytes:
    """Compile the code behind the System bindings of Windows programs. A build places it in the program."""
    shells = "runtime/hirsel-direct-shells"
    with _linker_work(root, "windows-session") as work:
        return _linker_step("Windows session build", [
            _rt_build(runtime), "--runtime-build", "--target=linux-x86_64", "--emit=obj",
            f"{shells}/windows/system_owner.hirsel", f"{shells}/windows/audio_owner.hirsel",
            f"{shells}/windows/foreign_handles.hirsel", f"{shells}/windows/com_owner.hirsel",
            f"{shells}/windows/com_state.hirsel",
            f"{shells}/windows/window_owner.hirsel", f"{shells}/windows/call_owner.hirsel",
            f"{shells}/kernel/base/system_packets.hirsel",
            f"{shells}/kernel/base/system_pcm.hirsel"], cli=cli, work=work, cwd=root)


def build_launcher_shell(cli: Path, root: Path, runtime: list[str]) -> bytes:
    """Link the Linux x86-64 launcher shell from this checkout's runtime with `cli`."""
    with _linker_work(root, "launcher-shell") as work:
        _linker_step("launcher shell build", [*runtime, "launcher", "runtime", _rt_build(runtime), "linux-x86_64",
                                              str(work)], cli=cli, work=work, cwd=root)
        return _read_regular_nofollow(work / "linux-x86_64", max_bytes=64 << 20)


def _compiler_digest(cli: Path) -> str:
    version = subprocess.run([str(cli), "--version"], capture_output=True, text=True).stdout
    for line in version.splitlines():
        if line.startswith("compiler ") and len(line) == 73:
            return line.removeprefix("compiler ")
    raise Refused(f"{cli} names no compiler")


def _variant_shell(kit: Path, variant: str) -> bytes:
    data = _read_regular_nofollow(kit / f"toolchain/{variant}-shell", max_bytes=64 << 20)
    record = json.loads(_read_regular_nofollow(kit / "record.json"))
    if record.get(f"{variant}_shell_digest") != sha256_bytes(data):
        raise Refused(f"{kit} {variant}-shell digest mismatch")
    return data


def _held_windows_session(kit: Path) -> Shells:
    """The code behind the System bindings of Windows programs that `kit` holds. An older kit has none."""
    path = kit / "toolchain/targets/x86_64-pc-windows-msvc/system/session.o"
    if not path.exists():
        return {}
    data = _read_regular_nofollow(path, max_bytes=16 << 20)
    record = kit / "record.json"
    # A seed has no record. Its archive was checked whole against the pin in seed.py.
    if (record.exists()
            and json.loads(_read_regular_nofollow(record)).get("windows_session_digest") != sha256_bytes(data)):
        raise Refused(f"{kit} Windows session digest mismatch")
    return {"windows_session": data}


def _tree_file_digests(root: Path, trees: tuple[str, ...]) -> Iterator[tuple[bytes, bytes]]:
    """The tracked and untracked files of `trees` in path order, as `(rel_bytes, sha256_digest)` pairs."""
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                             *trees], cwd=root, capture_output=True, check=True).stdout
    for rel in sorted(set(filter(None, listed.split(b"\0")))):
        path = root / os.fsdecode(rel)
        try:
            st = path.lstat()
        except OSError:
            continue
        if stat.S_ISLNK(st.st_mode):
            yield rel, hashlib.sha256(b"link:" + os.fsencode(os.readlink(path))).digest()
        elif stat.S_ISREG(st.st_mode):
            yield rel, _file_sha256_digest(path, st)


# The keyword arguments of `stage_hirsel` that carry a kit's core shells.
Shells = dict[str, bytes | tuple[bytes, bytes]]
CORE_SHELL_KEYS = frozenset(("launcher_shell", "tasks_shell", "exec_runtime"))


def _held_core_shells(kit: Path) -> Shells | None:
    """The minimal compiler-kit shells (launcher, tasks, exec) that `kit` holds, or None."""
    def shell(name: str) -> bytes:
        return _read_regular_nofollow(kit / f"toolchain/{name}-shell", max_bytes=64 << 20)

    try:
        exec_runtime = _staged_exec_runtime(kit)
        if exec_runtime is None:
            return None
        return {"launcher_shell": shell("launcher"), "tasks_shell": shell("tasks"), "exec_runtime": exec_runtime}
    except Refused:
        return None


def _held_shells(kit: Path) -> Shells | None:
    """The full set of shells `kit` holds, or None when it lacks one."""
    def shell(name: str) -> bytes:
        return _read_regular_nofollow(kit / f"toolchain/{name}-shell", max_bytes=64 << 20)

    core = _held_core_shells(kit)
    if core is None:
        return None
    try:
        return {**core, "recording_shell": shell("recording"), "memory_shell": shell("memory"),
                "observing_shell": shell("observing"), **_held_windows_session(kit)}
    except Refused:
        return None


def _links_every_shell() -> bool:
    return sys.platform == "linux" and platform.machine() == "x86_64"


def _host_target() -> str:
    """This machine, as the runtime and `build_programs` name it."""
    machine = platform.machine().lower()
    return f"{sys.platform}-{'arm64' if machine == 'aarch64' else machine}"


def _cycle_jobs() -> int:
    """Choose the bounded outer pool used by compiler-cycle subprocesses."""
    raw = os.environ.get("HIRSEL_CYCLE_JOBS")
    try:
        requested = int(raw) if raw is not None else 0
    except ValueError:
        requested = 0
    if requested <= 0:
        requested = min(16, max(4, (os.cpu_count() or 1) // 2))
    nested = os.environ.get("HIRSEL_MAX_JOBS")
    try:
        nested_limit = int(nested) if nested is not None else 0
    except ValueError:
        nested_limit = 0
    if nested_limit > 0:
        requested = min(requested, nested_limit)
    return max(1, requested)


# Every tree of the checkout that linking a shell reads, with the workspace files above the packages it builds.
SHELL_TREES = ("compiler", "core/vendor", "hirsel.hdata", "hirsel.lock", "runtime", "tools/compiler_cycle",
               "tools/lib/atomic.py", "tools/lib/hashutil.py", "tools/self-hosting")


def _cli_file_digests(cli: Path) -> Iterator[tuple[bytes, bytes]]:
    """`cli` and what it builds with, as `(rel_bytes, sha256_digest)` pairs.

    It starts the language server and the kit's programs only on request."""
    kit = cli.parent
    yield b"hirsel", _file_sha256_digest(cli)
    for part in ("toolchain", "core-packages"):
        base = kit / part
        if not base.is_dir():
            continue
        found: list[Path] = []
        for dirpath, dirnames, filenames in os.walk(base):
            cur = Path(dirpath)
            if part == "toolchain" and cur == base:
                dirnames[:] = [d for d in dirnames if d not in ("libexec", "lsp")]
            for fname in filenames:
                if part == "toolchain" and cur == base and fname in ("libexec", "lsp"):
                    continue
                found.append(cur / fname)
        found.sort()
        for path in found:
            try:
                st = path.stat()
            except OSError:
                continue
            if stat.S_ISREG(st.st_mode):
                yield os.fsencode(path.relative_to(kit)), _file_sha256_digest(path, st, follow_symlinks=True)


def link_shells(cli: Path, root: Path = ROOT, *, compiler_kit: bool = False) -> Shells:
    """The shells of this checkout, linked with `cli` side by side by one build of the linker's driver.

    `cli` compiles the linker that makes them, so a fault in its compiler can reach their bytes. Hosts other than
    Linux x86-64 link the Tasks shell and keep the launcher of their seed. With `compiler_kit=True`, only the
    minimal compiler-kit shells (launcher, tasks, exec) are linked. The local store keeps the shells under a
    key of mode, `cli`, its toolchain and SHELL_TREES."""
    if not _links_every_shell():
        return {"tasks_shell": build_tasks_shell(cli, root)}

    tag = "linked-compiler-shells" if compiler_kit else "linked-shells"

    def key() -> str:
        return _key(tag, _digests_hash(_cli_file_digests(cli)), _digests_hash(_tree_file_digests(root, SHELL_TREES)))

    asked = key()
    if (held := _recall("linked-shells", asked)) is not None:
        kept = {name: data for name, (_, data) in held.items()}
        exec_runtime = kept.pop("exec"), kept.pop("exec_helper")
        return {**kept, "exec_runtime": exec_runtime}
    shells = _link_core_shells(cli, root) if compiler_kit else _link_every_shell(cli, root)
    # An edit during the link could have reached only some of the shells.
    if key() == asked:
        files = {name: data for name, data in shells.items() if name != "exec_runtime"}
        files["exec"], files["exec_helper"] = shells["exec_runtime"]
        _keep("linked-shells", asked, {name: (0o400, data) for name, data in files.items()})
    return shells


def _link_core_shells(cli: Path, root: Path) -> Shells:
    """Link only the minimal compiler-kit shells (launcher, tasks, exec) with `cli`."""
    with _linker_work(root, "shell-driver") as work, ThreadPoolExecutor(max(2, _cycle_jobs())) as pool:
        runtime = _runtime_driver(root, cli, work)
        launcher = pool.submit(build_launcher_shell, cli, root, runtime)
        direct = pool.submit(build_direct_shells, cli, root, runtime)
        tasks, exec_runtime = direct.result()
        return {"launcher_shell": launcher.result(), "tasks_shell": tasks, "exec_runtime": exec_runtime}


def _link_variant_shells(cli: Path, root: Path) -> Shells:
    """Link only the full-kit variant shells and Windows session with `cli`."""
    with _linker_work(root, "variant-shell-driver") as work, ThreadPoolExecutor(max(4, _cycle_jobs())) as pool:
        runtime = _runtime_driver(root, cli, work)
        recording, memory, observing = (pool.submit(build_variant_shell, cli, root, runtime, variant)
                                        for variant in ("recording", "memory", "profile"))
        session = pool.submit(build_windows_session, cli, root, runtime)
        return {"recording_shell": recording.result(), "memory_shell": memory.result(),
                "observing_shell": observing.result(), "windows_session": session.result()}


def link_variant_shells(cli: Path, root: Path = ROOT) -> Shells:
    """Link and cache only the variant shells missing from a minimal compiler-kit."""
    if not _links_every_shell():
        return {}

    def key() -> str:
        return _key("linked-variant-shells", _digests_hash(_cli_file_digests(cli)),
                    _digests_hash(_tree_file_digests(root, SHELL_TREES)))

    asked = key()
    if (held := _recall("linked-shells", asked)) is not None:
        return {name: data for name, (_, data) in held.items()}
    shells = _link_variant_shells(cli, root)
    if key() == asked:
        _keep("linked-shells", asked, {name: (0o400, data) for name, data in shells.items()})
    return shells


def _link_every_shell(cli: Path, root: Path) -> Shells:
    with _linker_work(root, "shell-driver") as work, ThreadPoolExecutor(max(6, _cycle_jobs())) as pool:
        runtime = _runtime_driver(root, cli, work)
        launcher = pool.submit(build_launcher_shell, cli, root, runtime)
        direct = pool.submit(build_direct_shells, cli, root, runtime)
        recording, memory, observing = (pool.submit(build_variant_shell, cli, root, runtime, variant)
                                        for variant in ("recording", "memory", "profile"))
        session = pool.submit(build_windows_session, cli, root, runtime)
        tasks, exec_runtime = direct.result()
        return {"launcher_shell": launcher.result(), "tasks_shell": tasks, "recording_shell": recording.result(),
                "memory_shell": memory.result(), "observing_shell": observing.result(), "exec_runtime": exec_runtime,
                "windows_session": session.result()}


def _link_shells_with_seed(seed: Path, root: Path, *, compiler_kit: bool = False) -> Shells:
    """The shells of this checkout, linked with a `seed` that may be older than the checkout's std.

    The seed checks the driver against its own std.app.Fact. The driver does not use the App archive codec, whose
    record layout belongs to the checkout's std, so a scratch copy leaves that module out."""
    if not _links_every_shell():
        return link_shells(seed, root, compiler_kit=True) if compiler_kit else link_shells(seed, root)
    with _linker_work(root, "seed-shells") as work:
        tree = work / "tree"
        for name in ("compiler", "core", "runtime", "tools", "docs", "skills"):
            shutil.copytree(root / name, tree / name, symlinks=True)
        manifest = tree / "compiler/hirsel-source/hirsel.hdata"
        rows = manifest.read_text().splitlines(keepends=True)
        manifest.write_text("".join(row for row in rows if '("app_archive.hirsel", "app_archive"),' not in row))
        return _link_core_shells(seed, tree) if compiler_kit else _link_every_shell(seed, tree)


def _unlisted_inputs(root: Path) -> list[str]:
    """What the checkout's lists of command sources and packages name outside KIT_TREES."""
    here = "tools/self-hosting"
    sources = re.findall(r'\("([^"]+\.hirsel)", "[\w.]+"\)', (root / here / "launcher.hdata").read_text())
    packages = re.findall(r'"(\w+)"', (root / "core/programs/toolchain-packages.hdata").read_text())
    named = [os.path.normpath(f"{here}/{each}") for each in sources] + [f"core/programs/{each}" for each in packages]
    return [each for each in named if not any(f"{each}/".startswith(f"{tree}/") for tree in KIT_TREES)]


def _driver_digest_of_record(kit: Path) -> str | None:
    record_path = kit / "record.json"
    if not record_path.is_file():
        return None
    try:
        return json.loads(_read_regular_nofollow(record_path)).get("driver_digest")
    except (Refused, ValueError):
        return None


def stage_shell_kit(dest: Path, *, root: Path = ROOT, seed: Path, reuse: Path | None = None,
                    remote_client: bytes | None = None, compiler_kit: bool = False) -> None:
    """Stage `dest` with `seed`, then verify/rebind with its linked shells.

    With `compiler_kit=True`, stage only the minimal compiler kit (C1->C2, launcher/tasks/exec shells, std,
    core-packages): no variant shells, Windows session, remote client, or C3 fixpoint. When the seed supports
    `--compiler-kit` and shells changed, rebind in-place with `seed` so C2 and the cached launcher object hit.
    When the seed predates `--compiler-kit`, bootstrap once and restage cleanly with the new CLI in `--compiler-kit`
    mode. With `compiler_kit=False`, stage the full kit (C2==C3 fixpoint + all shells and helpers)."""
    if compiler_kit and remote_client is not None:
        raise Refused("--compiler-kit cannot be combined with --remote-client")
    if unlisted := _unlisted_inputs(root):
        raise Refused(f"kit-inputs.json lacks what the kit is staged from: {', '.join(unlisted)}")
    # runtime/tests/Makefile needs them, but only once the compiler is built.
    if missing := [tool for tool in ("make", "cc") if shutil.which(tool) is None]:
        raise Refused(f"staging a kit needs {' and '.join(missing)} on PATH")
    remote = {} if remote_client is None else {"remote_client": remote_client}
    mode_kw = {"compiler_kit": True} if compiler_kit else {}
    cli = dest / "hirsel"
    guess = None
    if _links_every_shell():
        if compiler_kit:
            guess = next(filter(None, (_held_core_shells(kit) for kit in (seed.parent, reuse, dest) if kit)), None)
        else:
            guess = next(filter(None, (_held_shells(kit) for kit in (seed.parent, reuse, dest) if kit)), None)
            if guess is None:
                # Seeding a full kit from a minimal compiler-kit still gives launcher/tasks/exec shells so the
                # first-stage CLI can link the full shell set without falling back to a bare stage.
                guess = next(filter(None, (_held_core_shells(kit) for kit in (seed.parent, reuse, dest) if kit)), None)

    def link(for_cli: Path) -> Shells:
        return link_shells(for_cli, root, compiler_kit=True) if compiler_kit else link_shells(for_cli, root)

    def stage_pins(for_seed: Path, shells: Shells) -> Shells:
        known = _pins_known_to(for_seed, shells)
        return {k: v for k, v in known.items() if k in CORE_SHELL_KEYS} if compiler_kit else known

    if guess is not None:
        try:
            t_phase = time.monotonic()
            _log_phase("seed_stage", "start")
            try:
                seed_receipt = _stage_from_seed(dest, root=root, seed=seed, **mode_kw,
                                                **stage_pins(seed, guess), **remote)
            except BaseException:
                _log_phase("seed_stage", "failed", wall_s=time.monotonic() - t_phase)
                raise
            _log_phase("seed_stage", "done", wall_s=time.monotonic() - t_phase, detail=_receipt_detail(seed_receipt))
            t_phase = time.monotonic()
            _log_phase("shells", "start")
            try:
                shells = link(cli)
            except BaseException:
                _log_phase("shells", "failed", wall_s=time.monotonic() - t_phase)
                raise
            _log_phase("shells", "done", wall_s=time.monotonic() - t_phase)
        except Refused as exc:
            # The seed refuses these shells, or it takes them and the CLI it stages refuses its own, or that CLI's
            # programs fail on them because a request has a new meaning under the same ABI. A checkout that
            # cannot link its shells at all fails again below.
            if not any(why in str(exc) for why in ("invalid --tasks-shell: standalone.read_shell refused",
                                                   "invalid Tasks shell", "Tasks shell build failed")):
                raise
            # These shells do not fit. Link this checkout's shells with `seed` (which has its own working
            # Tasks shell for the linker's driver), then stage them with this checkout's CLI (which accepts the
            # new shell ABI even when `seed` does not).
            have_cli = cli.is_file()
            t_phase = time.monotonic()
            _log_phase("shells_seed", "start")
            try:
                guess = _link_shells_with_seed(seed, root, **mode_kw)
            except BaseException:
                _log_phase("shells_seed", "failed", wall_s=time.monotonic() - t_phase)
                raise
            _log_phase("shells_seed", "done", wall_s=time.monotonic() - t_phase)
            t_phase = time.monotonic()
            _log_phase("seed_stage", "start", detail="mode=seed_shells")
            try:
                if not have_cli:
                    shutil.rmtree(dest, ignore_errors=True)
                    _stage_from_seed(dest, root=root, seed=seed, **mode_kw)
                seed_receipt = stage_hirsel(dest, root=root, seed=cli, **mode_kw, **guess, **remote)
            except BaseException:
                _log_phase("seed_stage", "failed", wall_s=time.monotonic() - t_phase, detail="mode=seed_shells")
                raise
            _log_phase("seed_stage", "done", wall_s=time.monotonic() - t_phase, detail=_receipt_detail(seed_receipt))
            t_phase = time.monotonic()
            _log_phase("shells", "start")
            try:
                shells = link(cli)
            except BaseException:
                _log_phase("shells", "failed", wall_s=time.monotonic() - t_phase)
                raise
            _log_phase("shells", "done", wall_s=time.monotonic() - t_phase)
    else:
        shutil.rmtree(dest, ignore_errors=True)
        t_phase = time.monotonic()
        _log_phase("seed_stage", "start", detail="mode=bare")
        try:
            seed_receipt = _stage_from_seed(dest, root=root, seed=seed, **mode_kw)
        except BaseException:
            _log_phase("seed_stage", "failed", wall_s=time.monotonic() - t_phase, detail="mode=bare")
            raise
        _log_phase("seed_stage", "done", wall_s=time.monotonic() - t_phase, detail=_receipt_detail(seed_receipt))
        t_phase = time.monotonic()
        _log_phase("shells", "start")
        try:
            shells = link(cli)
        except BaseException:
            _log_phase("shells", "failed", wall_s=time.monotonic() - t_phase)
            raise
        _log_phase("shells", "done", wall_s=time.monotonic() - t_phase)

    if compiler_kit:
        seed_mode = seed_receipt.get("stage_mode") if isinstance(seed_receipt, dict) else None
        seed_refused = bool(isinstance(seed_receipt, dict) and seed_receipt.get("_seed_refused"))
        needs_clean_stage = seed_mode != "compiler-kit"
        if needs_clean_stage:
            # Bootstrap transition from a pre---compiler-kit seed: restage into a clean directory with the
            # freshly built CLI so no full-kit helpers or variant shells linger in the minimal compiler-kit.
            seed_driver = _driver_digest_of_record(dest)
            t_phase = time.monotonic()
            _log_phase("rebind_stage", "start", detail="mode=bootstrap_clean")
            with tempfile.TemporaryDirectory(dir=dest.parent, prefix=".ck-clean-") as raw_clean:
                clean_dest = Path(raw_clean) / "kit"
                try:
                    rebind_receipt = stage_hirsel(clean_dest, root=root, seed=cli, compiler_kit=True, **shells)
                except BaseException:
                    _log_phase("rebind_stage", "failed", wall_s=time.monotonic() - t_phase,
                               detail="mode=bootstrap_clean")
                    raise
                _log_phase("rebind_stage", "done", wall_s=time.monotonic() - t_phase,
                           detail=_receipt_detail(rebind_receipt))
                shutil.rmtree(dest)
                clean_dest.rename(dest)
            if _driver_digest_of_record(dest) != seed_driver:
                t_phase = time.monotonic()
                _log_phase("shells_verify", "start")
                try:
                    verified_shells = link(cli)
                except BaseException:
                    _log_phase("shells_verify", "failed", wall_s=time.monotonic() - t_phase)
                    raise
                _log_phase("shells_verify", "done", wall_s=time.monotonic() - t_phase)
                if verified_shells != shells:
                    raise Refused("the staged compiler does not link the shells it was staged with")
        elif shells != guess:
            # Reuse `seed` when it ran seed_stage directly so hirsel-compiler-c2 and private-launcher-object
            # both hit (~2s pin rebind via bind_launcher_elf).
            seed_driver = _driver_digest_of_record(dest)
            rebind_seed = cli if seed_refused else seed
            t_phase = time.monotonic()
            _log_phase("rebind_stage", "start")
            try:
                rebind_receipt = stage_hirsel(dest, root=root, seed=rebind_seed, compiler_kit=True, **shells)
            except Refused as exc:
                if rebind_seed == cli or not any(
                    why in str(exc) for why in ("invalid --tasks-shell: standalone.read_shell refused",
                                                "invalid Tasks shell")
                ):
                    _log_phase("rebind_stage", "failed", wall_s=time.monotonic() - t_phase)
                    raise
                try:
                    rebind_receipt = stage_hirsel(dest, root=root, seed=cli, compiler_kit=True, **shells)
                except BaseException:
                    _log_phase("rebind_stage", "failed", wall_s=time.monotonic() - t_phase)
                    raise
            except BaseException:
                _log_phase("rebind_stage", "failed", wall_s=time.monotonic() - t_phase)
                raise
            _log_phase("rebind_stage", "done", wall_s=time.monotonic() - t_phase,
                       detail=_receipt_detail(rebind_receipt))
            if _driver_digest_of_record(dest) != seed_driver:
                t_phase = time.monotonic()
                _log_phase("shells_verify", "start")
                try:
                    verified_shells = link(cli)
                except BaseException:
                    _log_phase("shells_verify", "failed", wall_s=time.monotonic() - t_phase)
                    raise
                _log_phase("shells_verify", "done", wall_s=time.monotonic() - t_phase)
                if verified_shells != shells:
                    raise Refused("the staged compiler does not link the shells it was staged with")
        return

    first = sha256_bytes(cli.read_bytes())
    t_phase = time.monotonic()
    _log_phase("fixpoint_stage", "start")
    try:
        fixpoint_receipt = stage_hirsel(dest, root=root, seed=cli, **shells, **remote)
    except BaseException:
        _log_phase("fixpoint_stage", "failed", wall_s=time.monotonic() - t_phase)
        raise
    _log_phase("fixpoint_stage", "done", wall_s=time.monotonic() - t_phase, detail=_receipt_detail(fixpoint_receipt))
    if (shells != guess or sha256_bytes(cli.read_bytes()) != first):
        t_phase = time.monotonic()
        _log_phase("shells_verify", "start")
        try:
            verified_shells = link(cli)
        except BaseException:
            _log_phase("shells_verify", "failed", wall_s=time.monotonic() - t_phase)
            raise
        _log_phase("shells_verify", "done", wall_s=time.monotonic() - t_phase)
        if verified_shells != shells:
            raise Refused("the staged compiler does not link the shells it was staged with")
    programs_dir = dest / KIT_PROGRAMS
    if programs_dir.is_dir():
        for held in programs_dir.iterdir():
            # An older seed also stages programs that a kit now gets on request.
            if held.name not in STAGE_PROGRAMS:
                held.unlink()


def _pins_known_to(seed: Path, shells: Shells) -> Shells:
    """Those of `shells` that the `self-host stage` of `seed` can take. An older one lacks the variants."""
    record = seed.parent / "record.json"
    pins = json.loads(_read_regular_nofollow(record)) if record.is_file() else {}
    known = {"launcher_shell", "tasks_shell", "exec_runtime"}
    if "observing_shell_digest" in pins:
        known |= {"recording_shell", "memory_shell", "observing_shell"}
    if "windows_session_digest" in pins:
        known.add("windows_session")
    return {name: data for name, data in shells.items() if name in known}


# What the programs of a kit are built from beside KIT_TREES.
PROGRAM_TREES = ("tools/hirsel-precompile", "tools/pack-host", "tools/prof", "tools/serving-units",
                 "tools/toolchain-dist")
# Every tree a kit without programs is built from, and the tools that stage it. Each program has its own key.
# The list beside a tree names its parts that a kit must hold unchanged to judge a checkout (tools/hirsel-ci).
KIT_TREES = tuple(json.loads(Path(__file__).with_name("kit-inputs.json").read_text()))


def kit_key(compiler: str, root: Path = ROOT, remote_client: bytes | None = None, *,
            compiler_kit: bool = False) -> str | None:
    """Names the kit a seed's `compiler` stages from the committed KIT_TREES, or None when the checkout edits them."""
    def git(*argv: str) -> bytes:
        return subprocess.run(["git", *argv, "--", *KIT_TREES], cwd=root, capture_output=True, check=True).stdout

    if dirty := git("status", "--porcelain"):
        lines = [os.fsdecode(line) for line in dirty.splitlines()]
        sample = ", ".join(lines[:8]) + (f" (+{len(lines) - 8} more)" if len(lines) > 8 else "")
        print(f"compiler-cycle: dirty KIT_TREES ({len(lines)} entries): {sample}", file=sys.stderr, flush=True)
        return None
    h = hashlib.sha256(b"hirsel.compiler-kit.v1\0" if compiler_kit else b"hirsel.kit.v3\0")
    client = b"" if compiler_kit else (remote_client or b"")
    for field in (compiler.encode(), git("ls-tree", "-z", "HEAD"), sha256_bytes(client).encode()):
        _hash_field(h, field)
    return h.hexdigest()


# The digest of every KIT_TREES file a kit was staged from, after one line that binds them to its record.json.
KIT_INPUTS = "inputs.sha256"


def _kit_inputs(root: Path) -> bytes:
    rows = []
    for rel, digest in _tree_file_digests(root, KIT_TREES):
        if b"\n" in rel:
            raise Refused(f"a kit input path holds a newline: {os.fsdecode(rel)!r}")
        rows.append(digest.hex().encode() + b"  " + rel + b"\n")
    return b"".join(rows)


def _input_list(kit: Path, inputs: bytes) -> bytes:
    return sha256_bytes(_read_regular_nofollow(kit / "record.json")).encode() + b"  record.json\n" + inputs


def _is_kit(path: Path) -> bool:
    return (path / "record.json").is_file() and (path / "hirsel").is_file()


def _fetch_kit(kit: Path, key: str, *, root: Path, seed: Path, compiler: str, archive: Path,
               compiler_kit: bool = False) -> str | None:
    """Unpack the published kit of `key` into the new directory `kit`, or say why there is none."""
    got = subprocess.run([str(seed), "self-host", "kit-fetch", key, compiler, _within(archive, root)],
                         cwd=root, capture_output=True, text=True)
    if got.returncode:
        return got.stderr.strip() or f"kit-fetch exited {got.returncode}"
    kit.mkdir(mode=0o700)
    with tarfile.open(archive) as packed:
        packed.extractall(kit, filter="tar")
    archive.unlink()
    record = json.loads(_read_regular_nofollow(kit / "record.json"))
    want_mode = "compiler-kit" if compiler_kit else "full"
    if record.get("stage_mode", "full") != want_mode:
        raise Refused(f"the published kit {key} has stage_mode={record.get('stage_mode', 'full')}, not {want_mode}")
    if _links_every_shell():
        if compiler_kit:
            if _held_core_shells(kit) is None:
                raise Refused(f"the published compiler-kit {key} lacks a core shell")
        else:
            _variant_shell(kit, "recording")
            _variant_shell(kit, "memory")
            _variant_shell(kit, "observing")
    recorded = record["driver_digest"]
    if _compiler_digest(kit / "hirsel") != recorded:
        raise Refused(f"the published kit {key} does not match its record.json")
    return None


def _publish_kit(kit: Path, key: str, *, root: Path, compiler: str, archive: Path) -> str | None:
    """Upload `kit` under `key` for a user with a signing key, or say why it was not."""
    with tarfile.open(archive, "w") as packed:
        for path in sorted(kit.iterdir()):
            packed.add(path, path.name)
    sent = subprocess.run([str(kit / "hirsel"), "self-host", "kit-publish", key, compiler,
                           _within(archive, root)], cwd=root, capture_output=True, text=True)
    archive.unlink()
    return sent.stderr.strip() or None if sent.returncode else None


def _recall_kit(key: str, kit: Path, inputs: bytes, *, compiler_kit: bool = False) -> bool:
    """Restore the kit stored under `key` to the new directory `kit` if it is whole and was staged from `inputs`."""
    verified = _recall_to_dir("core-kits", key, kit)
    if verified is None:
        return False
    if _unlike(kit, inputs, compiler_kit=compiler_kit, verified_digests=verified) is None:
        return True
    shutil.rmtree(kit)
    return False


def _verified_shell_digests(verified: dict[str, str], record: dict, *, compiler_kit: bool) -> dict[str, str] | None:
    """Check shell presence and helper digest from already-verified `_recall_to_dir` digests."""
    if "toolchain/exec-shell" not in verified:
        return None
    helpers = [path for path in verified
               if path.startswith("toolchain/runtime/linux-x86_64/") and path.endswith("/hirsel-exec-helper")
               and path.count("/") == 4]
    if len(helpers) != 1 or helpers[0].split("/")[3] != verified[helpers[0]]:
        return None
    required = ("launcher", "tasks") if compiler_kit else ("launcher", "tasks", "recording", "memory", "observing")
    digests: dict[str, str] = {}
    for name in required:
        digest = verified.get(f"toolchain/{name}-shell")
        if digest is None:
            return None
        digests[f"{name}_shell"] = digest
    if not compiler_kit:
        win = verified.get("toolchain/targets/x86_64-pc-windows-msvc/system/session.o")
        if win is not None:
            if record.get("windows_session_digest") != win:
                return None
            digests["windows_session"] = win
    return digests


def _unlike(kit: Path, inputs: bytes, *, compiler_kit: bool = False,
            verified_digests: dict[str, str] | None = None) -> str | None:
    """Why `kit` is not a whole kit staged from `inputs`, or None when it is one."""
    listed = _read_regular_nofollow(kit / KIT_INPUTS)
    expected_listed = (verified_digests["record.json"].encode() + b"  record.json\n" + inputs
                       if verified_digests is not None and "record.json" in verified_digests
                       else _input_list(kit, inputs))
    if listed != expected_listed:
        rows = [dict(reversed(row.split(b"  ", 1)) for row in text.splitlines())
                for text in (listed.partition(b"\n")[2], inputs)]
        changed = sorted(name for name in rows[0].keys() | rows[1].keys() if rows[0].get(name) != rows[1].get(name))
        if not changed:
            return f"its {KIT_INPUTS} does not name its record.json"
        more = f" and {len(changed) - 1} more" if len(changed) > 1 else ""
        return f"it was staged from another {os.fsdecode(changed[0])}{more}"
    record = json.loads(_read_regular_nofollow(kit / "record.json"))
    want_mode = "compiler-kit" if compiler_kit else "full"
    stage_mode = record.get("stage_mode", "full")
    if stage_mode != want_mode:
        return f"it is a {stage_mode} kit, not {want_mode}"
    hirsel_digest = (verified_digests["hirsel"] if verified_digests is not None and "hirsel" in verified_digests
                     else _file_sha256_digest(kit / "hirsel").hex())
    pins = {"digest": hirsel_digest}
    if verified_digests is not None:
        shell_digests = _verified_shell_digests(verified_digests, record, compiler_kit=compiler_kit)
        if shell_digests is not None:
            pins |= {f"{name}_digest": digest for name, digest in shell_digests.items()}
        elif _links_every_shell():
            return "it lacks a shell"
    else:
        shells = _held_core_shells(kit) if compiler_kit else _held_shells(kit)
        if shells is not None:
            pins |= {f"{name}_digest": sha256_bytes(data) for name, data in shells.items() if isinstance(data, bytes)}
        elif _links_every_shell():
            return "it lacks a shell"
    damaged = sorted(name for name, pin in pins.items() if record.get(name) != pin)
    return f"its record.json has another {damaged[0]}" if damaged else None


def _chmod_dirs_writable(root: Path) -> None:
    for dirpath, _, _ in os.walk(root):
        path = Path(dirpath)
        mode = stat.S_IMODE(path.lstat().st_mode)
        if not (mode & stat.S_IWUSR):
            path.chmod(mode | stat.S_IWUSR)


def _reuse_core(held: Path, kit: Path, inputs: bytes, remote: bytes | None, work: Path, *,
                compiler_kit: bool = False) -> str | None:
    """Put what the finished kit `held` was before it got its commit, programs and docs in the new directory `kit`,
    or say why it is no kit of `inputs`, mode and the client `remote`."""
    try:
        if (why := _unlike(held, inputs, compiler_kit=compiler_kit)) is not None:
            return why
        client = held / KIT_PROGRAMS / "remote-client"
        if (_read_regular_nofollow(client, max_bytes=16 << 20) if client.exists() else None) != remote:
            return "it was staged with another remote client"
    except (OSError, Refused, ValueError) as exc:
        return str(exc)
    docs, programs = held / KIT_DOCS, held / KIT_PROGRAMS

    def added(at: str, names: list[str]) -> set[str]:
        here = Path(at)
        return {name for name in names if here / name in (docs, held / "revision")
                or here == programs and name not in STAGE_PROGRAMS}

    shutil.copytree(held, kit, ignore=added)
    _chmod_dirs_writable(kit)
    _restamp(kit, release_images(work, held / "hirsel"), "clear")
    atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
    return None


def _is_compiler_kit(kit: Path) -> bool:
    try:
        record = json.loads(_read_regular_nofollow(kit / "record.json"))
    except (OSError, Refused, ValueError):
        return False
    return isinstance(record, dict) and record.get("stage_mode") == "compiler-kit"


def _upgrade_compiler_kit(held: Path, kit: Path, inputs: bytes, remote: bytes | None, *,
                          root: Path) -> str | None:
    """Build a full kit at `kit` on top of the verified compiler-kit `held` without repeating C3 or core shells."""
    try:
        if (why := _unlike(held, inputs, compiler_kit=True)) is not None:
            return why
        record = json.loads(_read_regular_nofollow(held / "record.json"))
        if record.get("stage_mode", "full") != "compiler-kit":
            return f"expected compiler-kit, got {record.get('stage_mode', 'full')}"
        expected_driver = record.get("driver_digest")
        if not expected_driver or _compiler_digest(held / "hirsel") != expected_driver:
            return "its compiler digest does not match record.json"
        core_shells: Shells = {}
        if _links_every_shell():
            found = _held_core_shells(held)
            if found is None:
                return "it lacks a core shell"
            core_shells = found
    except (OSError, Refused, ValueError) as exc:
        return str(exc)

    cli = held / "hirsel"
    t_var = time.monotonic()
    _log_phase("variant_shells", "start")
    try:
        variant_shells = link_variant_shells(cli, root)
    except BaseException:
        _log_phase("variant_shells", "failed", wall_s=time.monotonic() - t_var)
        raise
    _log_phase("variant_shells", "done", wall_s=time.monotonic() - t_var)

    all_shells: Shells = {**core_shells, **variant_shells}
    remote_kw = {} if remote is None else {"remote_client": remote}
    t_stage = time.monotonic()
    _log_phase("upgrade_stage", "start")
    try:
        receipt = stage_hirsel(kit, root=root, seed=cli, skip_fixpoint=True, **all_shells, **remote_kw)
    except BaseException:
        _log_phase("upgrade_stage", "failed", wall_s=time.monotonic() - t_stage)
        raise
    _log_phase("upgrade_stage", "done", wall_s=time.monotonic() - t_stage, detail=_receipt_detail(receipt))

    if _compiler_digest(kit / "hirsel") != expected_driver:
        raise Refused("upgraded full kit compiler digest differs from reused compiler-kit")
    programs_dir = kit / KIT_PROGRAMS
    if programs_dir.is_dir():
        for each in programs_dir.iterdir():
            if each.name not in STAGE_PROGRAMS:
                each.unlink()
    return None


def _input_rows(text: bytes) -> dict[str, bytes]:
    return {os.fsdecode(row[66:]): row[:64] for row in text.splitlines() if len(row) > 66}


def _compiler_linked_packages(root: Path) -> set[str]:
    linked = {"source", "hcompiler", "unicode_text", "workspace_analysis"}
    pkg_re = re.compile(r'\bpackage:\s*"([a-z0-9_]+)"')
    queue: list[str] = []
    for manifest in sorted((root / "compiler").glob("*/hirsel.hdata")):
        for name in pkg_re.findall(manifest.read_text()):
            if name not in linked:
                linked.add(name)
                queue.append(name)
    for name in list(linked):
        if name not in queue:
            queue.append(name)
    idx = 0
    while idx < len(queue):
        manifest = root / "core/programs" / queue[idx] / "hirsel.hdata"
        idx += 1
        if not manifest.is_file():
            continue
        for dep in pkg_re.findall(manifest.read_text()):
            if dep not in linked:
                linked.add(dep)
                queue.append(dep)
    return linked


def _file_program_refs(path: Path, st: os.stat_result) -> frozenset[bytes]:
    cache_key = _stat_cache_key(path, st)
    if cache_key is not None and (cached := _PROGRAM_REFS_CACHE.get(cache_key)) is not None:
        return cached
    try:
        raw = path.read_bytes()
    except OSError:
        return frozenset()
    refs = frozenset(_PROGRAM_REF_RE.findall(raw)) if b"core/programs/" in raw else frozenset()
    if cache_key is not None:
        if len(_PROGRAM_REFS_CACHE) >= _STAT_CACHE_LIMIT:
            _PROGRAM_REFS_CACHE.clear()
        _PROGRAM_REFS_CACHE[cache_key] = refs
    return refs


def _package_only_changes(live: Path, inputs: bytes, root: Path) -> list[str] | None:
    """Return changed paths if `live` and `root` differ only in non-compiler core/programs packages, else None."""
    try:
        listed = _read_regular_nofollow(live / KIT_INPUTS)
    except (OSError, Refused):
        return None
    before = _input_rows(listed.partition(b"\n")[2])
    after = _input_rows(inputs)
    changed = sorted(p for p in before.keys() | after.keys() if before.get(p) != after.get(p))
    if not changed:
        return None
    changed_pkgs: set[str] = set()
    for path in changed:
        if path == "core/programs/toolchain-packages.hdata" or path.endswith("/hirsel.lock"):
            return None
        if not path.startswith("core/programs/"):
            return None
        changed_pkgs.add(path.removeprefix("core/programs/").split("/", 1)[0])
    if changed_pkgs & _compiler_linked_packages(root):
        return None
    changed_bytes = {p.encode() for p in changed}
    for tree in KIT_TREES:
        if tree.startswith("core/programs/"):
            continue
        base = root / tree
        try:
            bst = base.lstat()
        except OSError:
            continue
        if stat.S_ISREG(bst.st_mode):
            if _file_program_refs(base, bst) & changed_bytes:
                return None
            continue
        if not stat.S_ISDIR(bst.st_mode):
            continue
        for dirpath, _, filenames in os.walk(base):
            cur = Path(dirpath)
            for fname in filenames:
                path = cur / fname
                try:
                    st = path.lstat()
                except OSError:
                    continue
                if stat.S_ISREG(st.st_mode) and (_file_program_refs(path, st) & changed_bytes):
                    return None
    return changed


def _derive_core_packages(live: Path, kit: Path, inputs: bytes, remote: bytes | None, work: Path, *,
                          root: Path, compiler_kit: bool) -> int | None:
    """Repack only changed non-compiler packages from `live` into `kit`, or return None if not applicable."""
    changed = _package_only_changes(live, inputs, root)
    if not changed:
        return None
    wanted = _read_regular_nofollow(live / KIT_INPUTS).partition(b"\n")[2]
    if _reuse_core(live, kit, wanted, remote, work, compiler_kit=compiler_kit) is not None:
        return None
    t_derive = time.monotonic()
    _log_phase("derive_core", "start")
    try:
        packages = re.findall(r'^\s+"(\w+)",$', (root / "core/programs/toolchain-packages.hdata").read_text(), re.M)
        seed_cli = live / "hirsel"
        archives = kit / "core-packages"
        derive_work = work / "derive"
        derive_work.mkdir()

        def described(name: str) -> dict:
            at = derive_work / f"{name}.manifest"
            at.mkdir()
            shutil.copy(root / f"core/programs/{name}/hirsel.hdata", at)
            reply = subprocess.run([seed_cli, "config", "export", "./hirsel.hdata", "--json"],
                                   cwd=at, check=True, capture_output=True)
            return json.loads(reply.stdout)["result"]["value"]

        with ThreadPoolExecutor(min(8, max(1, len(packages)))) as pool:
            manifests = dict(zip(packages, pool.map(described, packages)))
        pkg_set = set(packages)
        needs = {name: {row[0] for row in manifests[name]["dependencies"]} & pkg_set for name in packages}
        dependents: dict[str, list[str]] = {name: [] for name in packages}
        for name, deps in needs.items():
            for dep in deps:
                dependents[dep].append(name)
        changed_pkgs = {path.removeprefix("core/programs/").split("/", 1)[0] for path in changed}
        dirty = changed_pkgs & pkg_set
        queue = deque(dirty)
        while queue:
            cur = queue.popleft()
            for dep in dependents[cur]:
                if dep not in dirty:
                    dirty.add(dep)
                    queue.append(dep)

        from concurrent.futures import Future
        packed: dict[str, Future] = {name: Future() for name in dirty}
        vendor_root = (root / "core/vendor").resolve()

        def pack_one(name: str) -> None:
            for need in needs[name] & dirty:
                packed[need].result()
            at, manifest = derive_work / name, manifests[name]
            at.mkdir()
            shutil.copy(root / f"core/programs/{name}/hirsel.hdata", at)
            for source, *_ in manifest["sources"]:
                (at / source).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(root / f"core/programs/{name}/{source}", at / source)
            if any(isinstance(row[1], dict) and row[1].get("case") == "Open" for row in manifest["dependencies"]):
                shutil.copytree(root / f"core/programs/{name}/fixtures/example_client", at / "closed-example")
            os.symlink(vendor_root, at / "vendor")
            for archive in archives.glob("*.hpkg"):
                if archive.name != f"{name}-1.hpkg":
                    _link_or_copy_file(archive, at / archive.name)
            run = subprocess.run([seed_cli, "self-host", "pack-toolchain", name],
                                 cwd=at, capture_output=True, text=True)
            if run.returncode:
                raise Refused(f"{name} did not pack: {run.stderr[-2000:]}")
            new = archives / f"{name}-1.hpkg.new"
            shutil.copyfile(at / f"{name}-1.hpkg", new)
            new.chmod(0o400)
            new.replace(archives / f"{name}-1.hpkg")

        if dirty:
            with ThreadPoolExecutor(min(_cycle_jobs(), len(dirty))) as pool:
                def settle(name: str) -> None:
                    try:
                        packed[name].set_result(pack_one(name))
                    except BaseException as exc:
                        packed[name].set_exception(exc)

                for name in dirty:
                    pool.submit(settle, name)
            for fut in packed.values():
                fut.result()

        check_compiler_library(kit, root=root)
        atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
    except BaseException:
        shutil.rmtree(kit, ignore_errors=True)
        _log_phase("derive_core", "failed", wall_s=time.monotonic() - t_derive)
        return None
    _log_phase("derive_core", "done", wall_s=time.monotonic() - t_derive, detail=f"packages={len(dirty)}")
    return len(dirty)


def _resolve_seed(seed: Path | None, root: Path) -> Path:
    if seed is None:
        return find_hirsel_seed(root)
    cand = _self_host_seed(seed, allow_directory=True)
    if cand is None:
        raise Refused(f"--seed names {seed}, which is not an executable hirsel with its toolchain/ beside it")
    return cand


def fetch_core(out: Path, *, compiler_kit: bool = False, remote_client: Path | None = None,
               root: Path = ROOT, seed: Path | None = None) -> Path:
    """Fetch a verified unstamped core kit from the Depot to `out`, or refuse on miss/offline."""
    if compiler_kit and remote_client is not None:
        raise Refused("--compiler-kit cannot be combined with --remote-client")
    seed_cli = _resolve_seed(seed, root)
    remote = None if remote_client is None else _read_regular_nofollow(remote_client, max_bytes=16 << 20)
    compiler = _compiler_digest(seed_cli)
    key = kit_key(compiler, root, remote, compiler_kit=compiler_kit)
    if key is None:
        raise Refused("cannot fetch Depot core for dirty KIT_TREES")
    if _offline():
        raise Refused(OFFLINE)
    inputs = _kit_inputs(root)
    out.parent.mkdir(parents=True, exist_ok=True)
    inside = out.resolve().is_relative_to(root.resolve())
    stage_parent = out.parent if inside else root / "target"
    stage_parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=stage_parent, prefix=".fetch-core-") as held:
        work = Path(held)
        kit, archive = work / "kit", work / "archive"
        why = _fetch_kit(kit, key, root=root, seed=seed_cli, compiler=compiler, archive=archive,
                         compiler_kit=compiler_kit)
        if why is not None:
            raise Refused(f"Depot miss for {key}: {why}")
        if (diff := _unlike(kit, inputs, compiler_kit=compiler_kit)) is not None:
            raise Refused(f"Depot core {key} does not match checkout: {diff}")
        _install_kit(kit, out)
    return out


def publish_core(kit: Path, *, compiler_kit: bool = False, remote_client: Path | None = None,
                 root: Path = ROOT, seed: Path | None = None) -> str:
    """Publish verified core `kit` to the Depot under the checkout + seed key."""
    if compiler_kit and remote_client is not None:
        raise Refused("--compiler-kit cannot be combined with --remote-client")
    if _offline():
        raise Refused(OFFLINE)
    seed_cli = _resolve_seed(seed, root)
    remote = None if remote_client is None else _read_regular_nofollow(remote_client, max_bytes=16 << 20)
    compiler = _compiler_digest(seed_cli)
    key = kit_key(compiler, root, remote, compiler_kit=compiler_kit)
    if key is None:
        raise Refused("cannot publish Depot core for dirty KIT_TREES")
    inputs = _kit_inputs(root)
    if (diff := _unlike(kit, inputs, compiler_kit=compiler_kit)) is not None:
        raise Refused(f"{kit} does not match checkout: {diff}")
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".pub-core-") as held:
        unsent = _publish_kit(kit, key, root=root, compiler=compiler, archive=Path(held) / "archive")
    if unsent is not None:
        raise Refused(f"Depot publish failed: {unsent}")
    return key


def check_compiler_library(kit: Path, *, root: Path = ROOT) -> None:
    """Refuse a staged kit whose own compiler cannot check the compiler library packed in it."""
    proc = subprocess.run([str(kit / "hirsel"), "self-host", "check-compiler-library", _within(kit, root)],
                          cwd=root, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"the kit's compiler library does not check: {proc.stderr.strip()}")


def _install_kit(kit: Path, out: Path) -> None:
    """Replace `out` atomically with `kit`, copying across filesystems when needed."""
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".kit-") as held:
        dest = Path(held)
        staged = dest / "kit"
        try:
            kit.rename(staged)
        except OSError as exc:
            if exc.errno != errno.EXDEV:
                raise
            shutil.copytree(kit, staged)
        if out.exists():
            out.rename(dest / "replaced")
        staged.rename(out)


def release_images(work: Path, compiler: Path | None = None) -> Path:
    """Build the release image tool in `work` with `compiler`, or with HIRSEL_BIN or `hirsel` on PATH."""
    compiler = compiler or os.environ.get("HIRSEL_BIN") or shutil.which("hirsel")
    if not compiler:
        raise SystemExit("Set HIRSEL_BIN to the host Hirsel compiler")
    work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work) as raw:
        scratch = Path(raw)
        shutil.copytree(ROOT / "tools/toolchain-dist/images", scratch / "images")
        subprocess.run([Path(compiler).resolve(), "build", "images", "--frozen",
                        "--grant", "Stdout", "--grant", "Stderr", "--grant", "ReadOnlyDir=.",
                        "-o", "release-images"], cwd=scratch, stdout=sys.stderr, check=True)
        (scratch / "release-images").replace(work / "release-images")
    return work / "release-images"


def stamp(images: Path, image: Path, *words: str) -> None:
    """Replace `image` by what the release image tool makes of it for `words`, such as `stamp TAG COMMIT`."""
    if image.is_symlink() or not image.is_file():
        raise ValueError(f"expected a regular image at {image}")
    # Keep hard-linked inputs untouched.
    with tempfile.TemporaryDirectory(prefix=".release-version-", dir=image.parent) as raw:
        # The tool reads the image it is to stamp as ./hirsel.
        shutil.copyfile(image, Path(raw) / "hirsel")
        copy = Path(raw) / "stamped"
        with copy.open("xb") as output:
            subprocess.run([images, *words], cwd=raw, stdout=output, check=True)
        shutil.copystat(image, copy)
        copy.replace(image)


def _restamp(kit: Path, images: Path, *words: str, programs: dict | None = None) -> None:
    """Stamp the CLI of `kit`, and name the new image and its `programs` in record.json."""
    image, path = kit / "hirsel", kit / "record.json"
    stamp(images, image, *words)
    record = json.loads(_read_regular_nofollow(path))
    record["digest"] = sha256_bytes(image.read_bytes())
    record.pop("programs", None)
    if programs is not None:
        record["programs"] = programs
    atomic_write_bytes(path, json.dumps(record, separators=(",", ":")).encode(), mode=0o400)


# The programs beside the CLI in a kit, which it starts from there by name.
KIT_PROGRAMS = "toolchain/libexec/hirsel"
# Those that every stage builds with the CLI. All others are added on request.
STAGE_PROGRAMS = frozenset(("dev-control", "hirsel-check-library", "hirsel-check-library.toolchain",
                            "hirsel-evaluate-guest", "hirsel-read-source", "place-starter", "remote-client",
                            "secret-tool"))
# Stage helpers present in every seed and compiler kit across Linux and Darwin.
REQUIRED_STAGE_PROGRAMS = frozenset(("dev-control", "place-starter", "secret-tool"))
PROGRAM_LIST = "programs.json"


def _program_cpus() -> int:
    available = len(os.sched_getaffinity(0)) if hasattr(os, "sched_getaffinity") else os.cpu_count() or 1
    for setting in ("HIRSEL_JOBS", "HIRSEL_MAX_JOBS", "HIRSEL_CYCLE_JOBS"):
        raw = os.environ.get(setting, "")
        if re.fullmatch(r"[0-9]{1,6}", raw) and int(raw):
            available = min(available, int(raw))
    return available


def _program_builder(cli: Path, top: Path, root: Path, scratch: Path) -> Path:
    """Build tools/toolchain-dist/programs with `cli`, allowed to read `root`, write `top` and start commands."""
    shutil.copytree(root / "tools/toolchain-dist/programs", scratch / "programs")
    manifest = scratch / "programs/hirsel.hdata"
    entry = 'Program(module: Some("main")'
    grants = (f"[HostExec, Tasks, Cores({_program_cpus()}), ReadOnlyDir({json.dumps(str(root))}), "
              f"DirView(path: {json.dumps(str(top))}, "
              "read_only: false, rights: [CreateExecutable]), Stdout, Stderr]")
    text = manifest.read_text()
    if text.count(entry) != 1:
        raise Refused(f"expected one {entry} in the programs manifest")
    manifest.write_text(text.replace(entry, f"{entry}, grants: Some({grants})"))
    argv = [cli, "build", "programs", "--frozen", "--grant", "Exec=host",
            "--set", "build.root_limit=2684354560", "-o", "builder"]
    proc = subprocess.run(argv, cwd=scratch, capture_output=True, text=True)
    # `cli` is the previous kit. One older than 953bb3881d8 builds only the grants it is told to approve.
    if proc.returncode and (asked := re.search(r"--approve (sha256:[0-9a-f]{64})", proc.stderr)):
        proc = subprocess.run([*argv, "--approve", asked[1]], cwd=scratch, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"cannot build the program builder: {proc.stderr.strip()}")
    return scratch / "builder"


def target_programs(product_data: dict, target: str) -> list[str]:
    """The authoritative CLI programs for `target` (kit target or host triple) from product.hdata."""
    if target in ("darwin-arm64", "aarch64-apple-darwin"):
        os_key = "darwin"
    elif target in ("linux-x86_64", "linux-arm64", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu"):
        os_key = "linux"
    else:
        raise Refused(f"unknown program target {target}")
    return list(product_data["programs"][os_key])


def _each_program(cli: Path, names: tuple[str, ...], target: str, root: Path) -> list[str]:
    """`names` with `dev` and `seed`/`release` expanded from product.hdata, each program once."""
    each = []
    loaded = None
    for name in names:
        if name in ("dev", "seed", "release"):
            if loaded is None:
                loaded = product(root / "tools/toolchain-dist/product.hdata", cli)
            served = target_programs(loaded, target)
            each += [n for n in loaded["programs"]["dev"] if n in served] if name == "dev" else served
        else:
            each.append(name)
    return list(dict.fromkeys(each))


def _reuse_programs(top: Path, kits: Iterable[Path], rows: dict) -> set[str]:
    """Put the images that `kits` hold under the exact keys of `rows` in the program cache, and name them.

    They were not built here, so they join the fetched ones, which a release or seed is refused."""
    found = set()
    images_dir = top / "cache/images"
    images_dir.mkdir(parents=True, exist_ok=True)
    for kit in kits:
        try:
            prior = json.loads(_read_regular_nofollow(kit / "record.json")).get("programs", {})
            for name, row in rows.items():
                old = prior.get(name)
                if name in found or old is None or any(old[field] != row[field] for field in ("key", "compiler", "shells")):
                    continue
                expected = old["sha256"]
                tmp = images_dir / f".reuse-{os.getpid()}-{time.monotonic_ns()}"
                digest = _copy_and_hash_regular_nofollow(kit / KIT_PROGRAMS / name, tmp, max_bytes=256 << 20,
                                                         mode=0o600)
                if digest != expected:
                    tmp.unlink(missing_ok=True)
                    continue
                tmp.replace(images_dir / digest)
                atomic_write_bytes(top / "cache/fetched" / row["key"], digest.encode(), mode=0o600)
                found.add(name)
        except (OSError, Refused, ValueError, KeyError, TypeError, AttributeError):
            continue
    return found


def _keep_fetched(top: Path, key: str, image: bytes, *, digest: str | None = None) -> None:
    if digest is None:
        digest = sha256_bytes(image)
    atomic_write_bytes(top / "cache/images" / digest, image, mode=0o600)
    atomic_write_bytes(top / "cache/fetched" / key, digest.encode(), mode=0o600)


# The program cache keeps this many bytes of images, and all of those used in the last day.
PROGRAM_CACHE_BYTES = 8 << 30


@contextmanager
def _program_cache(top: Path) -> Iterator[None]:
    """Hold the program cache of `top` for one run, then drop its least recently used images when no other run holds it."""
    with open(top / "cache.lock", "a") as lock:
        fcntl.flock(lock, fcntl.LOCK_SH)
        yield
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            return
        images = sorted(((path.stat(), path) for path in (top / "cache/images").iterdir()),
                        key=lambda row: row[0].st_mtime, reverse=True)
        held, dropped = 0, set()
        for st, path in images:
            held += st.st_size
            if held > PROGRAM_CACHE_BYTES and time.time() - st.st_mtime > 86400:
                path.unlink()
                dropped.add(path.name)
        if dropped:
            for kind in ("programs", "fetched"):
                for path in (top / "cache" / kind).iterdir():
                    if path.read_text() in dropped:
                        path.unlink()


def build_programs(kit: Path, target: str, out: Path, *names: str, root: Path = ROOT,
                   shared: bool = False, reuse: Iterable[Path] = ()) -> Path:
    """Build programs `names` for `target` with this machine's `kit` into the new directory `out`, beside a PROGRAM_LIST.

    The name `dev` stands for all that serving a Place with `hirsel dev` and calling it starts.

    The user cache keeps each under a key of everything it is built from. A `shared` call also takes images from the
    kits `reuse` and the remote cache, and sends the latter those it built from a commit. Releases and seeds carry only programs built for them."""
    if target != _host_target() and not _links_every_shell():
        raise Refused(f"programs for {target} are built on Linux x86-64")
    if out.exists():
        raise Refused(f"{out} already exists")
    out.mkdir(parents=True)
    top = cache_root() / "programs"
    top.mkdir(parents=True, exist_ok=True)
    builds = cache_root() / "program-builds"
    builds.mkdir(exist_ok=True)
    with _program_cache(top), tempfile.TemporaryDirectory(dir=top, prefix="run-") as held:
        run = Path(held)
        # A CLI refuses to start a program file that has a second hard link, so these are copies.
        shutil.copytree(kit, run / "kit", symlinks=True)
        cli = run / "kit/hirsel"
        names = _each_program(cli, names, target, root)
        (run / "scratch").mkdir()
        builder = _program_builder(cli, top, root, run / "scratch")

        def ask(mode: str, requested: list[str]) -> dict:
            proc = subprocess.run([builder, "kept", top, run.name, builds, target,
                                   os.environ.get("HIRSEL_EDGE_UDP_PEERS", ""),
                                   os.environ.get("HIRSEL_FLEET_UDP_PEERS", ""), mode, *requested],
                                  cwd=run, capture_output=True, text=True)
            if proc.returncode:
                raise Refused(f"cannot build the programs {', '.join(requested)}: {proc.stderr.strip()}")
            rows = {}
            lines = proc.stdout.splitlines()
            for line in lines:
                name, key, digest, compiler, how, shells = line.split(" ")
                rows[name] = {"key": key, "sha256": digest, "compiler": compiler,
                              "shells": dict(pair.split("=") for pair in filter(None, shells.split(","))),
                              "source": how}
            if list(rows) != requested or len(lines) != len(requested):
                raise Refused(f"the program builder answered for {', '.join(rows)}")
            return rows

        missed = {}
        if shared and _offline():
            driver = _driver_digest_of_record(kit)
            reuse = [held for held in reuse if _driver_digest_of_record(held) == driver]
        if shared and (reuse or not _offline()):
            rows = ask("keys", names)
            missing = [name for name, row in rows.items() if row["source"] == "absent"]
            missed = {name: rows[name] for name in missing}
            for name in _reuse_programs(top, reuse, missed):
                del missed[name]
            if missed and not _offline():
                with ThreadPoolExecutor(_cycle_jobs()) as pool:
                    for name, found in zip(missed, pool.map(lambda name: _fetch_program(
                            cli, top, name, missed[name], root), missed)):
                        missed[name]["source"] = "fetched" if found else "absent"
            if missing:
                rows.update(ask("shared", missing))
        else:
            rows = ask("shared" if shared else "build", names)
        for name, row in rows.items():
            if not re.fullmatch("[0-9a-f]{64}", row["sha256"]):
                raise Refused(f"invalid program digest for {name}")
            cached = top / "cache/images" / row["sha256"]
            tmp = out / f".{name}-{os.getpid()}-{time.monotonic_ns()}"
            digest = _copy_and_hash_regular_nofollow(cached, tmp, max_bytes=256 << 20, mode=0o500)
            if digest != row["sha256"]:
                tmp.unlink(missing_ok=True)
                raise Refused(f"the program builder's {name} does not match its digest")
            tmp.replace(out / name)
            os.utime(cached, follow_symlinks=False)
            if row["source"] == "kept":
                row["source"] = "built"
        unsent = [name for name, row in missed.items() if row["source"] == "absent"]
        commit = _clean_commit(root) if unsent and not _offline() else None
        if commit is not None:
            with ThreadPoolExecutor(_cycle_jobs()) as pool:
                refused = set(pool.map(
                    lambda name: _publish_program(cli, out / name, name, rows[name], commit, root), unsent)) - {None}
            if refused:
                print(f"compiler-cycle: programs not published: {'; '.join(sorted(refused))}", file=sys.stderr)
        atomic_write_bytes(out / PROGRAM_LIST, canonical_json(rows), mode=0o400)
        return out


def _clean_commit(root: Path) -> str | None:
    """The commit checked out at `root`, or None when any file there differs from it."""
    def git(*argv: str) -> str:
        return subprocess.run(["git", *argv], cwd=root, capture_output=True, text=True, check=True).stdout

    return None if git("status", "--porcelain") else git("rev-parse", "HEAD").strip()


@contextmanager
def _program_archive(root: Path):
    """A path for an archive in the checkout, where `kit-fetch` and `kit-publish` read and write."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".program-") as work:
        yield Path(work) / "archive"


# The remote cache keeps a program as a kit archive under the program's key, signed like a kit.
def _fetch_program(cli: Path, top: Path, name: str, row: dict, root: Path) -> bool:
    with _program_archive(root) as archive:
        got = subprocess.run([cli, "self-host", "kit-fetch", row["key"], row["compiler"], _within(archive, root)],
                             cwd=root, capture_output=True, text=True)
        if got.returncode:
            return False
        with tarfile.open(archive) as packed:
            members = {member.name: member for member in packed if member.isreg()}
            if set(members) != {"program.json", "image"}:
                raise Refused(f"the published {name} is not a program")
            stated = json.loads(packed.extractfile(members["program.json"]).read())
            image = packed.extractfile(members["image"]).read()
    digest = sha256_bytes(image)
    if stated != {"name": name, "key": row["key"], "sha256": digest, "compiler": row["compiler"],
                  "shells": row["shells"], "commit": stated.get("commit")}:
        raise Refused(f"the published {name} does not match its key {row['key']}")
    _keep_fetched(top, row["key"], image, digest=digest)
    return True


def _publish_program(cli: Path, image: Path, name: str, row: dict, commit: str, root: Path) -> str | None:
    """Upload the program `image` under its key for a user with a signing key, or say why it was not."""
    stated = {"name": name, **{field: row[field] for field in ("key", "sha256", "compiler", "shells")}, "commit": commit}
    with _program_archive(root) as archive:
        with tarfile.open(archive, "w") as packed:
            for member, data in (("program.json", canonical_json(stated)), ("image", image.read_bytes())):
                entry = tarfile.TarInfo(member)
                entry.size = len(data)
                packed.addfile(entry, io.BytesIO(data))
        sent = subprocess.run([cli, "self-host", "kit-publish", row["key"], row["compiler"], _within(archive, root)],
                              cwd=root, capture_output=True, text=True)
    return sent.stderr.strip() or None if sent.returncode else None


def check_programs(images: Path, kit: Path, expected: Iterable[str], *, require_stage: Iterable[str] = ()) -> None:
    """Refuse `kit` unless its finished CLI is stamped with exactly the programs `expected`, it holds those
    executable bytes, and every required stage helper in `require_stage` is present and executable."""
    expected_set = set(expected)
    held_dir = kit / KIT_PROGRAMS
    if held_dir.is_symlink() or not held_dir.is_dir():
        raise Refused(f"{kit}: missing {KIT_PROGRAMS} directory")
    proc = subprocess.run([images.resolve(), "programs"], cwd=kit, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"cannot read the programs of {kit / 'hirsel'}: {proc.stderr.strip()}")
    stamped = {name: digest for digest, name in (line.split("  ") for line in proc.stdout.splitlines())}
    held = {path.name for path in held_dir.iterdir()} - STAGE_PROGRAMS
    for where, names in (("its hirsel is stamped with", set(stamped)), (f"{KIT_PROGRAMS} holds", held)):
        if names != expected_set:
            missing = sorted(expected_set - names)
            extra = sorted(names - expected_set)
            parts = []
            if missing:
                parts.append(f"missing {', '.join(missing)}")
            if extra:
                parts.append(f"unexpected {', '.join(extra)}")
            raise Refused(f"{kit}: {where} {', '.join(sorted(names)) or 'no programs'}, "
                          f"not {', '.join(sorted(expected_set)) or 'none'} ({'; '.join(parts)})")
    for name, digest in sorted(stamped.items()):
        path = held_dir / name
        data = _read_regular_nofollow(path)
        if not (os.lstat(path).st_mode & 0o100):
            raise Refused(f"{kit}: {KIT_PROGRAMS}/{name} is not executable")
        if sha256_bytes(data) != digest:
            raise Refused(f"{kit}: {name} is not the program its hirsel is stamped with")
    for name in sorted(set(require_stage)):
        path = held_dir / name
        _read_regular_nofollow(path)
        if not (os.lstat(path).st_mode & 0o100):
            raise Refused(f"{kit}: required stage helper {KIT_PROGRAMS}/{name} is not executable")


def add_programs(kit: Path, programs: Path, *, images: Path | None = None, fetched: bool = False) -> Path:
    """Install the programs that `build_programs` left in `programs` into `kit`, whose CLI then starts only those bytes.

    The CLI takes one table of programs, so a kit gets all of its programs at once. Only `stage_kit` takes programs
    `fetched` from the remote cache. A release or seed is refused one."""
    rows = json.loads(_read_regular_nofollow(programs / PROGRAM_LIST))
    if not fetched and (remote := [name for name, row in rows.items() if row["source"] != "built"]):
        raise Refused(f"{', '.join(remote)} came from the remote cache; build it here with `tools/compiler-cycle programs`")
    # A CLI of any target holds the digest that its `--version` prints. A cross-built kit has no record.json.
    cli = _read_regular_nofollow(kit / "hirsel")
    checked = set()
    for name, row in rows.items():
        compiler = row["compiler"]
        if compiler not in checked:
            if bytes.fromhex(compiler) not in cli:
                raise Refused(f"{name} was built by another compiler than the one in {kit}")
            checked.add(compiler)
    held = kit / KIT_PROGRAMS
    held.mkdir(parents=True, exist_ok=True)
    words = ["stamp-programs"]
    for name, row in rows.items():
        image = _read_regular_nofollow(programs / name)
        if sha256_bytes(image) != row["sha256"]:
            raise Refused(f"{programs / name} does not match {PROGRAM_LIST}")
        if (held / name).exists():
            raise Refused(f"{kit} already has a {name}")
        atomic_write_bytes(held / name, image, mode=0o500)
        words += [name, row["sha256"]]
    with tempfile.TemporaryDirectory(dir=kit.parent, prefix=".images-") as work:
        tool = images or release_images(Path(work))
        if (kit / "record.json").exists():
            _restamp(kit, tool, *words, programs=rows)
        else:
            stamp(tool, kit / "hirsel", *words)
        check_programs(tool, kit, rows)
    return kit


# `hirsel docs` reads this sidecar beside a compiler that no release stamped.
KIT_DOCS = "share/hirsel/docs"


def _write_docs(kit: Path, root: Path, commit: str) -> None:
    """Write the offline docs of `root` into `kit`. They name its CLI by digest, so this follows the last stamp."""
    proc = subprocess.run([str(kit / "hirsel"), "toolchain-docs", _within(kit, root), "--source-root", ".",
                           "--tag", "v0.0.0-dev", "--commit", commit], cwd=root, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"cannot write the kit's docs ({proc.returncode}): {proc.stderr.strip()}")


def stage_kit(out: Path, *programs: str, remote_client: Path | None = None, reuse_core_kit: Path | None = None,
              compiler_kit: bool = False, root: Path = ROOT, seed: Path | None = None) -> Path:
    """Put this checkout's kit at `out`: the one published for its commit and seed, else staged here and published.

    The local store keeps what was staged under a key of mode, the seed, KIT_TREES and the remote client, committed or
    not. A kit at `out` or beside the seed that was staged from the same KIT_TREES and mode gives its compiler, shells
    and helpers. With `reuse_core_kit` that kit must give them, and nothing is staged. With `compiler_kit=True`, stage
    only the minimal compiler kit (no C3 fixpoint, variant shells, remote client or programs). Then add `programs`,
    each of which has a key of its own. `out` may hold an earlier kit, which it replaces. A checkout that edits
    KIT_TREES only stages."""
    if compiler_kit and (remote_client is not None or programs):
        raise Refused("--compiler-kit cannot be combined with --remote-client or extra programs")
    start = time.monotonic()
    seed = _resolve_seed(seed, root)
    if out.exists() and not _is_kit(out):
        raise Refused(f"{out} exists and is not a kit")
    remote = None if remote_client is None else _read_regular_nofollow(remote_client, max_bytes=16 << 20)
    compiler = _compiler_digest(seed)
    key = kit_key(compiler, root, remote, compiler_kit=compiler_kit)
    inputs = _kit_inputs(root)
    commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, capture_output=True, text=True, check=True).stdout.strip()
    out.parent.mkdir(parents=True, exist_ok=True)
    inside = out.resolve().is_relative_to(root.resolve())
    stage_parent = out.parent if inside else root / "target"
    stage_parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=stage_parent, prefix=".kit-") as held:
        work = Path(held)
        kit, archive = work / "kit", work / "archive"
        held_kits = [each for each in (reuse_core_kit, seed.parent, out) if each and _is_kit(each)]
        local_tag = "compiler-core-kit" if compiler_kit else "core-kit"
        local = _key(local_tag, _digests_hash(_cli_file_digests(seed)), inputs, remote or b"")
        t_cache = time.monotonic()
        upgraded = False
        derived = False
        if reuse_core_kit is not None:
            if not compiler_kit and _is_compiler_kit(reuse_core_kit):
                up_why = _upgrade_compiler_kit(reuse_core_kit, kit, inputs, remote, root=root)
                if up_why is not None:
                    _log_phase("cache_check", "failed", wall_s=time.monotonic() - t_cache, detail="result=upgrade_failed")
                    raise Refused(f"cannot upgrade compiler-kit {reuse_core_kit}: {up_why}")
                kept = f"upgraded from {reuse_core_kit}"
                upgraded = True
            else:
                why = _reuse_core(reuse_core_kit, kit, inputs, remote, work, compiler_kit=compiler_kit)
                if why is not None:
                    _log_phase("cache_check", "failed", wall_s=time.monotonic() - t_cache, detail="result=reuse_failed")
                    raise Refused(f"cannot reuse the core of {reuse_core_kit}: {why}")
                kept = f"reused from {reuse_core_kit}"
        elif _recall_kit(local, kit, inputs, compiler_kit=compiler_kit):
            kept = "kept"
        else:
            kept = next((f"reused from {each}" for each in held_kits if _reads_local()
                         and _reuse_core(each, kit, inputs, remote, work, compiler_kit=compiler_kit) is None), None)
        missed = (None if kept else "the checkout edits its sources" if key is None else OFFLINE if _offline()
                  else _fetch_kit(kit, key, root=root, seed=seed, compiler=compiler, archive=archive,
                                  compiler_kit=compiler_kit))
        if missed is not None and _reads_local():
            for cand in held_kits:
                repacked = _derive_core_packages(cand, kit, inputs, remote, work, root=root, compiler_kit=compiler_kit)
                if repacked is not None:
                    kept = f"derived from {cand} ({repacked} packages)"
                    derived = True
                    missed = None
                    break
        cache_result = ("upgraded" if upgraded else "derived" if derived else "reused" if kept
                        else ("fetched" if missed is None else "miss"))
        _log_phase("cache_check", "done", wall_s=time.monotonic() - t_cache, detail=f"result={cache_result}")
        unsent = None
        if missed is not None or upgraded or derived:
            if missed is not None:
                if compiler_kit:
                    stage_shell_kit(kit, root=root, seed=seed, reuse=out, compiler_kit=True)
                else:
                    stage_shell_kit(kit, root=root, seed=seed, reuse=out, remote_client=remote)
            if not derived:
                t_verify = time.monotonic()
                _log_phase("verify_library", "start")
                try:
                    check_compiler_library(kit, root=root)
                except BaseException:
                    _log_phase("verify_library", "failed", wall_s=time.monotonic() - t_verify)
                    raise
                _log_phase("verify_library", "done", wall_s=time.monotonic() - t_verify)
            if _kit_inputs(root) != inputs:
                raise Refused("the kit's sources changed while it was staged")
            t_pack = time.monotonic()
            atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
            _keep("core-kits", local, kit)
            published = False
            if key is not None and not _offline():
                unsent = _publish_kit(kit, key, root=root, compiler=compiler, archive=archive)
                published = unsent is None
            _log_phase("pack", "done", wall_s=time.monotonic() - t_pack,
                       detail="published=yes" if published else "published=no")
        elif (kit / KIT_INPUTS).exists() and _read_regular_nofollow(kit / KIT_INPUTS) != _input_list(kit, inputs):
            raise Refused(f"the published kit {key} was not staged from this checkout's sources")
        images = release_images(work, kit / "hirsel") if programs or key is not None else None
        if key is not None:
            # A published kit serves every commit with its key, so only the copy here names this one.
            t_stamp = time.monotonic()
            _restamp(kit, images, "stamp-commit", commit)
            atomic_write_bytes(kit / "revision", f"{commit}\n".encode(), mode=0o400)
            _log_phase("stamp", "done", wall_s=time.monotonic() - t_stamp)
        if programs:
            t_prog = time.monotonic()
            prog_detail = f"programs={','.join(programs)}"
            _log_phase("programs", "start", detail=prog_detail)
            try:
                built = build_programs(kit, _host_target(), work / "programs", *programs, root=root,
                                       shared=True, reuse=held_kits)
                add_programs(kit, built, images=images, fetched=True)
            except BaseException:
                _log_phase("programs", "failed", wall_s=time.monotonic() - t_prog, detail=prog_detail)
                raise
            _log_phase("programs", "done", wall_s=time.monotonic() - t_prog, detail=prog_detail)
        t_install = time.monotonic()
        _write_docs(kit, root, commit if key is not None else "0" * 40)
        if (kit / KIT_INPUTS).exists():
            # Its first line binds it to record.json, which now names the stamped CLI.
            atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
        if inside:
            if out.exists():
                out.rename(work / "replaced")
            kit.rename(out)
        else:
            _install_kit(kit, out)
        _log_phase("install", "done", wall_s=time.monotonic() - t_install)
    how = kept or "fetched" if missed is None else f"staged ({missed})"
    print(f"compiler-cycle: kit {key or 'uncommitted'} {how} in {time.monotonic() - start:.1f} s"
          + (f"; not published: {unsent}" if unsent else ""), file=sys.stderr, flush=True)
    return out


def _arm64_program_shell(kit: Path, path: Path) -> None:
    proc = subprocess.run([str(kit / "rt-build"), "--runtime-link", "--target=linux-arm64", "--emit=shell"],
                          capture_output=True)
    if proc.returncode:
        raise Refused(f"ARM64 program shell build failed: {proc.stderr.decode(errors='replace').strip()}")
    path.write_bytes(proc.stdout)


def _arm64_program(kit: Path, program: Path, launcher_shell: Path, out: Path, extra: list[str], root: Path) -> None:
    """Stage one ARM64 program. The stage takes checkout-relative paths."""
    proc = subprocess.run([
        str(kit / "hirsel"), "self-host", "stage", "--no-refresh-units", "--out", _within(out, root),
        "--target", ARM64_LINUX, "--program-shell", *_pinned(program, root),
        "--launcher-shell", *_pinned(launcher_shell, root), *extra], cwd=root, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")


def _within(path: Path, root: Path) -> str:
    return str(path.resolve().relative_to(root.resolve()))


def _pinned(path: Path, root: Path) -> list[str]:
    return [_within(path, root), sha256_bytes(_read_regular_nofollow(path, max_bytes=64 << 20))]


def stage_release_kit(out: Path, *, root: Path = ROOT, seed: Path | None = None) -> None:
    """Rebind an exact, verified full compiler and its shells with no private helpers.

    Copying a publisher's full kit would ship its remote client. Only reuse
    the fixpoint when every source and shell pin matches the current tree.
    """
    seed = _resolve_seed(seed, root)
    held = seed.parent
    shells = None
    if _is_kit(held) and (held / KIT_INPUTS).is_file():
        if _unlike(held, _kit_inputs(root)) is None:
            shells = _held_shells(held)
    if shells:
        receipt = stage_hirsel(out, root=root, seed=seed, skip_fixpoint=True, **shells)
        if _compiler_digest(out / "hirsel") != _compiler_digest(seed):
            raise Refused("release compiler differs from the verified full kit")
        print(f"release: reused verified compiler and shells, {_receipt_detail(receipt)}", flush=True)
    else:
        stage_shell_kit(out, root=root, seed=seed)
    if (out / KIT_PROGRAMS / "remote-client").exists():
        raise Refused("release stage contains a remote client")


def stage_distribution(kit: Path, name: str, out: Path, *, arm64: bool, root: Path = ROOT) -> Path:
    """Build distribution program `name` with the x86-64 `kit` into the new directory `out`."""
    if not arm64:
        proc = subprocess.run([str(kit / "hirsel"), "self-host", "stage", "--no-refresh-units",
                               "--distribution", name, "--out", _within(out, root)],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"cannot build {name} ({proc.returncode}): {proc.stderr.strip()}")
        return out / name
    with tempfile.TemporaryDirectory(dir=root, prefix=".arm64-") as work:
        program = Path(work) / "program-shell"
        _arm64_program_shell(kit, program)
        _arm64_program(kit, program, kit / "shells/linux-arm64", out, ["--distribution", name], root)
    return out / name


def stage_arm64(kit: Path, shells: Path, launcher_shell: Path, out: Path, *, root: Path = ROOT) -> Path:
    """Stage the Linux ARM64 toolchain and `hirsel` into `out` with the x86-64 `kit`.

    `shells` holds the ARM64 Direct shells. The CLI pins them and the Exec helper, which this builds."""
    with tempfile.TemporaryDirectory(dir=root, prefix=".arm64-") as work:
        program = Path(work) / "program-shell"
        _arm64_program_shell(kit, program)
        helper = build_programs(kit, "linux-arm64", Path(work) / "helper", "hirsel-exec-helper", root=root)
        _arm64_program(kit, program, launcher_shell, out, [
            "--tasks-shell", _within(shells / "sim.shell", root),
            "--exec-shell", _within(shells / "exec.shell", root), _within(helper / "hirsel-exec-helper", root)], root)
    return out / "hirsel"


def stage_config_export() -> Path:
    seed = find_hirsel_seed()
    proc = subprocess.run([seed, "self-host", "stage-config-export", "--out", "target/hirsel-config-export"],
                          cwd=ROOT, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(proc.stderr.strip() or f"hirsel self-host stage-config-export failed ({proc.returncode})")
    return ROOT / json.loads(proc.stdout)["exporter"]


def _stage_from_seed(dest: Path, *, root: Path, seed: Path, compiler_kit: bool = False, **pins) -> dict:
    stage_kw = {"compiler_kit": True} if compiler_kit else {}
    try:
        return stage_hirsel(dest, root=root, seed=seed, **stage_kw, **pins)
    except Refused as err:
        if compiler_kit and re.search(r"unknown option [`'\"]?--compiler-kit[`'\"]?", str(err)):
            print(
                "compiler-cycle: seed predates --compiler-kit; staging bootstrap kit first",
                file=sys.stderr,
                flush=True,
            )
            return stage_hirsel(dest, root=root, seed=seed, **pins)
        # A seed can read the store but still carry earlier toolchain pins.
        published = (seed.parent / "revision").is_file()
        refusal = "invalid --" if published else "(unknown option |invalid --)"
        if pins and re.search(f"hirsel self-host: {refusal}", str(err)):
            print(
                f"compiler-cycle: direct stage with pins refused ({err}); "
                "retrying bare kit before applying pins",
                file=sys.stderr,
                flush=True,
            )
            # It may not take every pin. The bare kit it stages does.
            stage_hirsel(dest, root=root, seed=seed, **stage_kw)
            receipt = stage_hirsel(dest, root=root, seed=dest / "hirsel", **stage_kw, **pins)
            return {**receipt, "_seed_refused": True}
        if not published or not isinstance(err, _SeedBuildFailed):
            raise
        first_error = str(err)
    print(
        f"compiler-cycle: switching to bootstrap_zero_rust.sh --reader after direct stage refused ({first_error})",
        file=sys.stderr,
        flush=True,
    )
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix="reader-") as work:
        reader = Path(work) / "kit"
        t_reader = time.monotonic()
        _log_phase("reader_bootstrap", "start")
        proc = subprocess.run(["bash", "tools/self-hosting/bootstrap_zero_rust.sh", "--reader",
                               str(seed.resolve()), str(reader.resolve())],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            _log_phase("reader_bootstrap", "failed", wall_s=time.monotonic() - t_reader, detail=f"rc={proc.returncode}")
            detail = proc.stderr.strip() or proc.stdout.strip()
            prefix = f"direct stage refused ({first_error}); "
            raise Refused(f"{prefix}bootstrap reader failed ({proc.returncode}): {detail}")
        _log_phase("reader_bootstrap", "done", wall_s=time.monotonic() - t_reader)
        print(
            "compiler-cycle: bootstrap_zero_rust.sh --reader succeeded; staging kit from reader",
            file=sys.stderr,
            flush=True,
        )
        t_stage = time.monotonic()
        _log_phase("reader_stage", "start")
        try:
            receipt = stage_hirsel(dest, root=root, seed=reader / "hirsel", **stage_kw, **pins)
        except BaseException:
            _log_phase("reader_stage", "failed", wall_s=time.monotonic() - t_stage)
            raise
        _log_phase("reader_stage", "done", wall_s=time.monotonic() - t_stage, detail=_receipt_detail(receipt))
        if isinstance(receipt, dict):
            receipt = {**receipt, "_seed_refused": True}
        return receipt
