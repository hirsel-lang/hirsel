"""Single Hirsel native build cache for checked components (no Buck or Cargo).

Uses the pinned development producer (`tools.compiler_cycle.development`) and the
Hirsel-native format-3 `.hpack` codec (`tools/compiler_cycle/hirsel-build-cache/`).
The trusted host controller holds the 256-bit HMAC-SHA256 master key outside the
writable cache tree and derives a scope-bound subkey; zero key bytes ever cross
into the isolated Hirsel helper (`cache_tool.hirsel`).
"""

from __future__ import annotations

from collections.abc import Callable
from contextlib import contextmanager
from dataclasses import dataclass
import fcntl
import hashlib
import hmac
import os
from pathlib import Path
import stat
import struct
import subprocess
import tempfile
import time

from .cache import cache_root
from .development import PIN, open_development
from .errors import Refused
from .producer import fresh_layout
from .session import isolated_command
from tools.lib.atomic import atomic_write_bytes, sync_dir
from tools.lib.hashutil import sha256_bytes, sha256_file

ROOT = Path(__file__).resolve().parents[2]
DEFAULT_CAPACITY = 21474836480
MAX_PACK_BYTES = 67108864
FORMAT_PREFIX = b"hirsel store 3\ncapacity "
FORMAT_BOUND = 65
MIN_PACK_BYTES = 24 + 88 + 72

_TOOL_SOURCES = (
    ("std.sha256", "core/std/sha256.hirsel"),
    ("std.check", "core/std/check.hirsel"),
    ("pack", "tools/compiler_cycle/hirsel-build-cache/pack.hirsel"),
    ("main", "tools/compiler_cycle/hirsel-build-cache/cache_tool.hirsel"),
)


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


def _check_private_dir(path: Path) -> None:
    try:
        fd = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC)
    except OSError as exc:
        raise Refused(f"cannot open directory {path}: {exc}") from exc
    try:
        st = os.fstat(fd)
        if not stat.S_ISDIR(st.st_mode):
            raise Refused(f"expected directory: {path}")
        if st.st_uid != os.geteuid():
            raise Refused(f"cache directory owned by wrong uid: {path}")
        if stat.S_IMODE(st.st_mode) != 0o700:
            raise Refused(f"cache directory must be mode 0700: {path}")
    finally:
        os.close(fd)


def _parse_format_v3(raw: bytes) -> int:
    if len(raw) > FORMAT_BOUND or not raw.startswith(FORMAT_PREFIX) or not raw.endswith(b"\n"):
        raise Refused("unsupported or malformed cache FORMAT (expected format 3)")
    digits = raw[len(FORMAT_PREFIX) : -1]
    if not digits or (len(digits) > 1 and digits[0] == ord("0")) or not digits.isdigit():
        raise Refused("invalid capacity in cache FORMAT")
    value = int(digits.decode("ascii"))
    if value > (1 << 64) - 1:
        raise Refused("capacity overflow in cache FORMAT")
    return value


def _load_or_create_key(key_path: Path, *, create: bool) -> bytes:
    if key_path.is_symlink():
        raise Refused(f"symlinked cache key: {key_path}")
    try:
        raw = _read_regular_nofollow(key_path, max_bytes=32, single_link=True)
    except Refused:
        if not create or key_path.exists() or key_path.is_symlink():
            raise
        key_path.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        generated = os.urandom(32)
        try:
            fd = os.open(key_path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
        except FileExistsError:
            raw = _read_regular_nofollow(key_path, max_bytes=32, single_link=True)
        else:
            try:
                os.fchmod(fd, 0o600)
                with os.fdopen(fd, "wb", closefd=False) as stream:
                    stream.write(generated)
                    stream.flush()
                    os.fsync(stream.fileno())
            finally:
                os.close(fd)
            sync_dir(key_path.parent)
            raw = generated
    if len(raw) != 32:
        raise Refused(f"cache key must be exactly 32 bytes: {key_path}")
    return raw


def _pack_u64(value: int) -> bytes:
    return struct.pack("<Q", value)


def _pack_bytes(data: bytes) -> bytes:
    return _pack_u64(len(data)) + data


def _read_tool_sources(repo: Path) -> list[tuple[str, bytes]]:
    return [(mod, _read_regular_nofollow(repo / rel)) for mod, rel in _TOOL_SOURCES]


def _tool_manifest_digest(producer: dict, units: list[tuple[str, bytes]]) -> str:
    h = hashlib.sha256()
    h.update(b"hirsel.cache-tool.v1\0")
    h.update(PIN.encode("ascii"))
    h.update(producer["record"]["producer_sha256"].encode("ascii"))
    h.update(producer["kit"][1].encode("ascii"))
    h.update(_pack_bytes(producer["kit"][0]))
    for mod, data in units:
        h.update(_pack_bytes(mod.encode("utf-8")))
        h.update(hashlib.sha256(data).digest())
    return h.hexdigest()


def ensure_cache_tool(producer: dict | None = None, *, repo: Path = ROOT) -> tuple[Path, str]:
    """Return the verified path and SHA-256 of the compiled Hirsel cache_tool binary."""
    with tempfile.TemporaryDirectory(prefix="hirsel-cache-tool-") as tmp:
        work = Path(tmp)
        loaded = producer if producer is not None else open_development(work)
        units = _read_tool_sources(repo)
        manifest = _tool_manifest_digest(loaded, units)
        tool_dir = cache_root() / "native-build-cache-tool" / manifest
        tool_path = tool_dir / "cache-tool"
        sha_path = tool_dir / "cache-tool.sha256"
        if tool_path.is_file() and not tool_path.is_symlink() and sha_path.is_file() and not sha_path.is_symlink():
            expected = sha_path.read_text(encoding="ascii").strip()
            if len(expected) == 64 and sha256_file(tool_path) == expected:
                return tool_path, expected
        dest = work / "cache-tool"
        res = fresh_layout(
            loaded["path"],
            loaded["kit"],
            units,
            dest,
            expected_sha256=loaded["record"]["producer_sha256"],
        )
        if res["rc"]:
            raise Refused(f"cache_tool layout failed ({res['rc']}): {res['stderr']}")
        if units != _read_tool_sources(repo):
            raise Refused("cache_tool sources changed during layout")
        image = dest.read_bytes()
        digest = res["candidate_sha256"]
        if sha256_bytes(image) != digest:
            raise Refused("cache_tool bytes changed after layout")
        tool_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
        atomic_write_bytes(tool_path, image, mode=0o555)
        atomic_write_bytes(sha_path, (digest + "\n").encode("ascii"), mode=0o444)
        return tool_path, digest


def _is_hex32_pack(name: str) -> bool:
    if len(name) != 38 or not name.endswith(".hpack"):
        return False
    stem = name[:-6]
    return all(c in "0123456789abcdefABCDEF" for c in stem)


def _subkey(master: bytes, scope: bytes) -> bytes:
    return hmac.digest(master, b"hirsel.build-cache.subkey.v1\0" + scope, "sha256")


def _extract_root_and_tag(pack_bytes: bytes) -> tuple[bytes, bytes]:
    size = len(pack_bytes)
    if size < MIN_PACK_BYTES or pack_bytes[:8] != b"HIRSELPK" or pack_bytes[-8:] != b"HPACKEND":
        raise Refused("malformed format-3 pack framing")
    tail = size - 72
    auth = tail - 88
    root = pack_bytes[tail + 24 : tail + 56]
    tag = pack_bytes[auth + 56 : auth + 88]
    return root, tag


class NativeBuildCache:
    """Controller-authenticated format-3 `.hpack` build cache for checked components."""

    def __init__(
        self,
        root: Path,
        master_key: bytes,
        capacity: int,
        lock_path: Path,
        *,
        repo: Path = ROOT,
    ) -> None:
        self.root = root
        self._master_key = master_key
        self.capacity = capacity
        self._lock_path = lock_path
        self._repo = repo
        self._tool: tuple[Path, str] | None = None

    @classmethod
    def open(
        cls,
        root: Path | None = None,
        *,
        key_path: Path | None = None,
        secret: bytes | None = None,
        create: bool = True,
        capacity: int = DEFAULT_CAPACITY,
        repo: Path = ROOT,
    ) -> NativeBuildCache:
        target = root if root is not None else cache_root() / "native-build-cache"
        if not target.is_absolute():
            raise Refused(f"cache root must be absolute: {target}")
        if secret is not None and len(secret) != 32:
            raise Refused("in-memory cache secret must be exactly 32 bytes")
        if target.parent.exists():
            pass
        elif create:
            target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        else:
            raise Refused(f"missing cache parent directory: {target.parent}")
        lock_path = target.parent / f"{target.name}.lock"
        if lock_path.is_symlink():
            raise Refused(f"symlinked cache lock: {lock_path}")
        kpath = key_path if key_path is not None else target.parent / f"{target.name}.key"
        master = secret if secret is not None else _load_or_create_key(kpath, create=create)

        lfd = os.open(lock_path, os.O_CREAT | os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC, 0o600)
        try:
            fcntl.flock(lfd, fcntl.LOCK_EX if create else fcntl.LOCK_SH)
            if not target.exists() and not target.is_symlink():
                if not create:
                    raise Refused(f"missing cache root: {target}")
                target.mkdir(mode=0o700)
            _check_private_dir(target)
            fmt_path = target / "FORMAT"
            if fmt_path.exists() or fmt_path.is_symlink():
                fmt_raw = _read_regular_nofollow(fmt_path, max_bytes=FORMAT_BOUND, single_link=True)
                actual_cap = _parse_format_v3(fmt_raw)
            else:
                if not create:
                    raise Refused(f"missing cache FORMAT: {fmt_path}")
                if any(target.iterdir()):
                    raise Refused(f"refusing to claim non-empty unformatted directory: {target}")
                fmt_bytes = f"hirsel store 3\ncapacity {capacity}\n".encode("ascii")
                atomic_write_bytes(fmt_path, fmt_bytes, mode=0o444)
                actual_cap = capacity
            for sub in (target / "tmp", target / "packs", target / "packs" / "g0"):
                if not sub.exists() and not sub.is_symlink():
                    if create:
                        sub.mkdir(mode=0o700)
                    else:
                        raise Refused(f"missing cache subdirectory: {sub}")
                _check_private_dir(sub)
        finally:
            os.close(lfd)
        return cls(target, master, actual_cap, lock_path, repo=repo)

    @contextmanager
    def _lock(self, *, exclusive: bool):
        fd = os.open(self._lock_path, os.O_RDWR | os.O_NOFOLLOW | os.O_CLOEXEC)
        try:
            fcntl.flock(fd, fcntl.LOCK_EX if exclusive else fcntl.LOCK_SH)
            yield
        finally:
            os.close(fd)

    def _run_tool(self, payload: bytes, *, producer: dict | None = None) -> bytes:
        if self._tool is None:
            self._tool = ensure_cache_tool(producer, repo=self._repo)
        tool_path, expected_sha = self._tool
        if not tool_path.is_file() or tool_path.is_symlink() or sha256_file(tool_path) != expected_sha:
            raise Refused("cache_tool changed or vanished before execution")
        proc = subprocess.run(isolated_command(tool_path), input=payload, capture_output=True, env={})
        if proc.returncode != 0 or proc.stderr:
            raise Refused(f"cache_tool refused input (rc={proc.returncode})")
        return proc.stdout

    def derive_key(
        self,
        producer: dict,
        spec: ComponentSpec,
        resolved_units: list[tuple[str, bytes]],
    ) -> tuple[bytes, bytes]:
        """Compute (scope[32], key[32]) inside the isolated Hirsel cache_tool."""
        pin_bytes = bytes.fromhex(PIN)
        prod_bytes = bytes.fromhex(producer["record"]["producer_sha256"])
        desc_bytes = bytes.fromhex(producer["kit"][1])
        shell_bytes = producer["kit"][0]
        sorted_deps = tuple(sorted(spec.deps))
        parts = [
            b"K",
            pin_bytes,
            prod_bytes,
            desc_bytes,
            _pack_bytes(shell_bytes),
            _pack_bytes(spec.target.encode("utf-8")),
            _pack_bytes(spec.name.encode("utf-8")),
            _pack_u64(len(spec.flags)),
        ]
        for flag in spec.flags:
            parts.append(_pack_bytes(flag.encode("utf-8")))
        parts.append(_pack_u64(len(resolved_units)))
        for mod, data in resolved_units:
            parts.append(_pack_bytes(mod.encode("utf-8")))
            parts.append(_pack_bytes(data))
        parts.append(_pack_u64(len(sorted_deps)))
        for dep_name, dep_hex in sorted_deps:
            if len(dep_hex) != 64:
                raise Refused(f"invalid dependency digest for {dep_name}")
            parts.append(_pack_bytes(dep_name.encode("utf-8")))
            parts.append(bytes.fromhex(dep_hex))
        out = self._run_tool(b"".join(parts), producer=producer)
        if len(out) != 64:
            raise Refused("unexpected key reply length from cache_tool")
        return out[:32], out[32:]

    def _read_verified_pack(self, pack_path: Path, scope: bytes, key: bytes) -> bytes:
        raw = _read_regular_nofollow(pack_path, max_bytes=MAX_PACK_BYTES, single_link=True)
        root, tag = _extract_root_and_tag(raw)
        expected_tag = hmac.digest(_subkey(self._master_key, scope), root, "sha256")
        if not hmac.compare_digest(expected_tag, tag):
            raise Refused(f"MAC verification failed for {pack_path.name}")
        req = b"O" + scope + key + root + tag + _pack_u64(MAX_PACK_BYTES) + raw
        return self._run_tool(req)

    def lookup(self, scope: bytes, key: bytes) -> tuple[bytes, Path] | None:
        if len(scope) != 32 or len(key) != 32:
            raise Refused("scope and key must be 32 bytes")
        gen = self.root / "packs" / "g0"
        preferred = gen / f"{key.hex()[:32]}.hpack"
        with self._lock(exclusive=False):
            _check_private_dir(self.root)
            _check_private_dir(gen)
            if preferred.exists() or preferred.is_symlink():
                return self._read_verified_pack(preferred, scope, key), preferred
            for entry in sorted(gen.iterdir(), key=lambda p: p.name, reverse=True):
                if not _is_hex32_pack(entry.name):
                    continue
                if entry == preferred:
                    continue
                raw = _read_regular_nofollow(entry, max_bytes=MAX_PACK_BYTES, single_link=True)
                root, tag = _extract_root_and_tag(raw)
                expected_tag = hmac.digest(_subkey(self._master_key, scope), root, "sha256")
                if not hmac.compare_digest(expected_tag, tag):
                    continue
                try:
                    body = self._run_tool(b"O" + scope + key + root + tag + _pack_u64(MAX_PACK_BYTES) + raw)
                except Refused:
                    continue
                return body, entry
        return None

    def store(self, scope: bytes, key: bytes, data: bytes, *, producer: dict | None = None) -> Path:
        if len(scope) != 32 or len(key) != 32:
            raise Refused("scope and key must be 32 bytes")
        if not data:
            raise Refused("cannot cache empty artifact")
        stage_req = b"S" + scope + key + _pack_u64(MAX_PACK_BYTES) + _pack_bytes(data)
        staged_out = self._run_tool(stage_req, producer=producer)
        if len(staged_out) < 32 + MIN_PACK_BYTES:
            raise Refused("invalid staged pack from cache_tool")
        root = staged_out[:32]
        unsealed = staged_out[32:]
        tag = hmac.digest(_subkey(self._master_key, scope), root, "sha256")
        sealed = self._run_tool(b"T" + root + tag + _pack_u64(MAX_PACK_BYTES) + unsealed, producer=producer)
        gen = self.root / "packs" / "g0"
        tmp_dir = self.root / "tmp"
        with self._lock(exclusive=True):
            _check_private_dir(self.root)
            _check_private_dir(gen)
            _check_private_dir(tmp_dir)
            fd, tmp_name = tempfile.mkstemp(prefix=".stage-", dir=tmp_dir)
            tmp_path = Path(tmp_name)
            try:
                os.fchmod(fd, 0o444)
                with os.fdopen(fd, "wb", closefd=False) as stream:
                    stream.write(sealed)
                    stream.flush()
                    os.fsync(stream.fileno())
                dest = gen / f"{key.hex()[:32]}.hpack"
                try:
                    os.link(tmp_path, dest)
                except FileExistsError:
                    # Never overwrite: either the existing pack is already identical or pick a fresh name.
                    try:
                        existing = self._read_verified_pack(dest, scope, key)
                    except Refused:
                        dest = gen / f"{os.urandom(16).hex()}.hpack"
                        os.link(tmp_path, dest)
                    else:
                        if existing != data:
                            raise Refused(f"conflicting cached artifact for {key.hex()}")
                        return dest
                sync_dir(gen)
                return dest
            finally:
                os.close(fd)
                tmp_path.unlink(missing_ok=True)

    @staticmethod
    def _resolve_units(spec: ComponentSpec) -> list[tuple[str, bytes]]:
        if not spec.units:
            raise Refused(f"component {spec.name} has no units")
        resolved: list[tuple[str, bytes]] = []
        for mod, src in spec.units:
            if not mod:
                raise Refused(f"component {spec.name} has empty module name")
            if isinstance(src, Path):
                resolved.append((mod, _read_regular_nofollow(src)))
            else:
                resolved.append((mod, src))
        return resolved

    def build_component(
        self,
        spec: ComponentSpec,
        *,
        materialize: Path | None = None,
        mode: int = 0o555,
        producer: dict | None = None,
        builder: Builder | None = None,
    ) -> BuildResult:
        started = time.monotonic_ns()
        resolved = self._resolve_units(spec)
        with tempfile.TemporaryDirectory(prefix="hirsel-build-") as tmp:
            work = Path(tmp)
            loaded = producer if producer is not None else open_development(work)
            scope, key = self.derive_key(loaded, spec, resolved)
            found = self.lookup(scope, key)
            if found is not None:
                data, pack_path = found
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

    def build_graph(
        self,
        specs: list[ComponentSpec],
        *,
        producer: dict | None = None,
        builder: Builder | None = None,
    ) -> dict[str, BuildResult]:
        """Build components in topological dependency order, propagating dependency digests."""
        by_name: dict[str, ComponentSpec] = {}
        for spec in specs:
            if spec.name in by_name:
                raise Refused(f"duplicate component in build graph: {spec.name}")
            by_name[spec.name] = spec
        results: dict[str, BuildResult] = {}
        visiting: set[str] = set()

        def visit(name: str) -> BuildResult:
            if name in results:
                return results[name]
            if name in visiting:
                raise Refused(f"cycle in build graph at {name}")
            if name not in by_name:
                raise Refused(f"missing dependency {name} in build graph")
            visiting.add(name)
            spec = by_name[name]
            resolved_deps: list[tuple[str, str]] = []
            for dep_name, explicit in spec.deps:
                if dep_name in by_name:
                    dep_res = visit(dep_name)
                    if explicit and explicit != dep_res.digest:
                        raise Refused(f"dependency {dep_name} digest mismatch")
                    resolved_deps.append((dep_name, dep_res.digest))
                else:
                    resolved_deps.append((dep_name, explicit))
            bound = ComponentSpec(
                name=spec.name,
                units=spec.units,
                flags=spec.flags,
                deps=tuple(sorted(resolved_deps)),
                target=spec.target,
            )
            res = self.build_component(bound, producer=producer, builder=builder)
            visiting.remove(name)
            results[name] = res
            return res

        for spec in specs:
            visit(spec.name)
        return results
