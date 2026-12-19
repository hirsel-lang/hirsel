"""Use the same per-user cache root as hirsel_config_schema::CacheRoot."""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tempfile
import time

from .errors import Refused
from tools.lib.atomic import atomic_write_bytes
from tools.lib.hashutil import sha256_bytes

ROOT = Path(__file__).resolve().parents[2]
UNAVAILABLE = 69
SELF_HOST_STAGE_CMD = "hirsel self-host stage --cache target/hirsel-cache --out target/self-host-stage"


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


def find_hirsel_seed(root: Path = ROOT) -> Path:
    env_bin = os.environ.get("HIRSEL_BIN")
    if env_bin:
        cand = Path(env_bin)
        if _has_self_host_seed(cand):
            return cand
    for cand in (staged_hirsel(root=root), cache_root() / "self-host/hirsel"):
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


def stage_hirsel(
    dest: Path | None = None,
    *,
    root: Path = ROOT,
    cache_rel: str = "target/hirsel-cache",
    refresh_units: bool = True,
) -> dict:
    """Stage standalone `hirsel` and its sibling `toolchain/` via native `hirsel self-host stage`."""
    target = staged_hirsel_dir(root) if dest is None else dest
    try:
        out_rel = str(target.resolve().relative_to(root.resolve()))
    except ValueError as exc:
        raise Refused(f"staging destination {target} must lie inside checkout {root}") from exc
    seed = find_hirsel_seed(root)
    cmd = [str(seed), "self-host", "stage", "--cache", cache_rel, "--out", out_rel]
    if not refresh_units:
        cmd.append("--no-refresh-units")
    proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    doc = json.loads(proc.stdout)
    doc["hit"] = bool(doc.get("launcher_hit"))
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


def diag_inputs_fingerprint(root: Path = ROOT) -> str:
    """Deterministic SHA-256 of docs/spec/*.md and core/front/cases/**/*.hirsel."""
    h = hashlib.sha256(b"hirsel.core-diag.inputs.v1\0")
    spec_root = root / "docs/spec"
    for name in sorted(p.name for p in spec_root.iterdir() if p.is_file() and p.name.endswith(".md")):
        h.update(b"\0spec:" + name.encode("utf-8") + b"\0" + (spec_root / name).read_bytes())
    cases_root = root / "core/front/cases"
    for rel in sorted(p.relative_to(cases_root).as_posix() for p in cases_root.rglob("*.hirsel") if p.is_file()):
        h.update(b"\0case:" + rel.encode("utf-8") + b"\0" + (cases_root / rel).read_bytes())
    return h.hexdigest()


def stage_diag_catalogue(root: Path = ROOT) -> Path | None:
    """Ensure tools/buck2/toolchains/core-diag-catalogue.dat is valid, staging via `hirsel self-host gen-units`."""
    dest = root / "tools/buck2/toolchains/core-diag-catalogue.dat"
    if dest.is_symlink():
        raise Refused(f"symlinked diagnostic catalogue: {dest}")
    full_repo = (root / "docs/spec/language.md").is_file() and (root / "docs/index.md").is_file() and (root / "core/std/hirsel.hcfg").is_file()
    if full_repo:
        try:
            gen_units(root, write=True)
            if dest.is_file():
                return dest
        except Refused:
            pass
    if not dest.exists():
        return None
    if not dest.is_file():
        raise Refused(f"expected a regular diagnostic catalogue file: {dest}")
    raw = dest.read_bytes()
    lines = raw.split(b"\n", 2)
    if len(lines) < 3 or lines[0] != b"hirsel-diag-v1" or not lines[1].startswith(b"inputs "):
        raise Refused(f"malformed diagnostic catalogue: {dest}")
    inputs_hex = lines[1][7:].decode("ascii", errors="replace")
    if len(inputs_hex) != 64 or not all(c in "0123456789abcdef" for c in inputs_hex):
        raise Refused(f"malformed diagnostic catalogue inputs digest: {dest}")
    if inputs_hex != diag_inputs_fingerprint(root):
        raise Refused(f"stale diagnostic catalogue: {dest}")
    return dest


def fma_object(digest: str) -> Path:
    if len(digest) != 64 or not all(c in "0123456789abcdef" for c in digest):
        raise Refused("invalid baseline FMA pin")
    path = cache_root() / "baseline-fma" / digest / "baseline-fma.o"
    if path.parent.is_symlink() or path.parent.parent.is_symlink():
        raise Refused("symlinked baseline FMA cache directory")
    return path


def read_fma(digest: str) -> bytes:
    path = fma_object(digest)
    if path.is_symlink() or not path.is_file() or path.stat().st_mode & 0o222:
        raise Refused(f"missing, writable or symlinked baseline FMA input: {path}")
    data = path.read_bytes()
    if sha256_bytes(data) != digest:
        raise Refused("baseline FMA object differs from the verified pin")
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
        from .producer import fresh_layout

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
