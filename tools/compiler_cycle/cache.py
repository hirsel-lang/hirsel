"""Native seed discovery, checkout staging and shell provenance."""

from __future__ import annotations

from collections.abc import Iterable, Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, contextmanager
import errno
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


def staged_hirsel(root: Path = ROOT) -> Path:
    return staged_hirsel_dir(root) / "hirsel"


def _has_self_host_seed(binary: Path) -> bool:
    return (
        binary.is_file()
        and os.access(binary, os.X_OK)
        and (binary.parent / "toolchain/launcher-shell").is_file()
    )


def native_cli_dir(root: Path = ROOT) -> Path:
    return root / "target/hirsel-native"


def find_hirsel_seed(root: Path = ROOT) -> Path:
    env_bin = os.environ.get("HIRSEL_BIN")
    if env_bin:
        cand = Path(env_bin).absolute()
        if not _has_self_host_seed(cand):
            raise Refused(f"HIRSEL_BIN names {cand}, which is not an executable hirsel with its toolchain/ beside it")
        return cand
    # The checkout's own native CLI runs this source's `self-host` verbs; an older seed may stage fewer tools.
    for cand in (native_cli_dir(root) / "hirsel", staged_hirsel(root=root), cache_root() / "self-host/hirsel"):
        if _has_self_host_seed(cand):
            return cand
    on_path = shutil.which("hirsel")
    if on_path and _has_self_host_seed(Path(on_path).resolve()):
        return Path(on_path).resolve()
    raise Refused("no standalone self-hosting hirsel seed found (set HIRSEL_BIN or install ~/.cache/hirsel/self-host/hirsel)")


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


def stage_hirsel(target: Path, *, root: Path, seed: Path, tasks_shell: bytes | None = None,
                 launcher_shell: bytes | None = None, exec_runtime: tuple[bytes, bytes] | None = None,
                 recording_shell: bytes | None = None, memory_shell: bytes | None = None,
                 observing_shell: bytes | None = None, remote_client: bytes | None = None) -> dict:
    out_rel = str(target.resolve().relative_to(root.resolve()))
    cmd = [str(seed), "self-host", "stage", "--out", out_rel, "--no-refresh-units"]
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
        if recording_shell is not None:
            cmd.extend(["--recording-shell", local(recording_shell), sha256_bytes(recording_shell)])
        if remote_client is not None:
            cmd.extend(["--remote-client", local(remote_client)])
        proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    try:
        receipt = json.loads(proc.stdout)
    except (TypeError, ValueError) as exc:
        raise Refused(f"hirsel self-host stage returned invalid JSON: {exc}") from exc
    if memory_shell is not None and _variant_shell(target, "memory") != memory_shell:
        raise Refused("staged memory-shell digest mismatch")
    if observing_shell is not None and _variant_shell(target, "observing") != observing_shell:
        raise Refused("staged observing-shell digest mismatch")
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


def build_tasks_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI with `cli`."""
    with tempfile.TemporaryDirectory(dir=root.resolve().parent, prefix=".tasks-shell-") as work:
        work_path = Path(work).resolve()
        runtime = _runtime_driver(root, cli, work_path)
        proc = subprocess.run([*runtime, "direct", "runtime", str(work_path / "runtime-tools/rt-build"),
                               str(work_path), str(cli)], cwd=root,
                              env=dict(os.environ, HIRSEL=str(cli), TMPDIR=str(work_path)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"Tasks shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(work_path / "sim.shell", max_bytes=64 << 20)


def build_direct_shells(cli: Path, root: Path = ROOT) -> tuple[bytes, tuple[bytes, bytes]]:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI and its Exec shell and helper with `cli`.

    The helper links against this checkout's Linux x86-64 runtime archive, as the kit builder installs it."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.resolve().parent, prefix=".direct-shells-") as work:
        out = Path(work).resolve()
        env = dict(os.environ, HIRSEL=str(cli), TMPDIR=str(out))

        def step(what: str, argv: list[str], *, cwd: Path = root, stdout=subprocess.PIPE) -> bytes:
            proc = subprocess.run(argv, cwd=cwd, env=env, stdout=stdout, stderr=subprocess.PIPE)
            if proc.returncode:
                raise Refused(f"{what} failed: {proc.stderr.decode(errors='replace').strip()}")
            return proc.stdout or b""

        runtime = _runtime_driver(root, cli, out)
        step("Tasks shell build", [*runtime, "direct", "runtime", str(out / "runtime-tools/rt-build"),
                                   str(out), str(cli)])
        tasks = _read_regular_nofollow(out / "sim.shell", max_bytes=64 << 20)
        exec_shell = _read_regular_nofollow(out / "exec.shell", max_bytes=64 << 20)
        listed = step("runtime input listing", [*runtime, "inputs", "runtime", "linux-x86_64", "ordinary"])
        with open(out / "libhirsel_rt_linux_x86_64.a", "wb") as archive:
            step("runtime archive build", [str(out / "runtime-tools/rt-build"), "--runtime-build", "--target=linux-x86_64",
                                           "--emit=archive", *listed.decode().splitlines()],
                     cwd=root / "runtime", stdout=archive)
        step("Exec helper build", [*runtime, "exec-helper", "runtime", str(out / "runtime-tools/rt-build"), str(out),
                                   str(out / "helpers"), ""])
        helper = _read_regular_nofollow(out / "helpers/linux-x86_64/hirsel-exec-helper", max_bytes=64 << 20)
        return tasks, (exec_shell, helper)


def _compiler_digest(cli: Path) -> str:
    version = subprocess.run([str(cli), "--version"], capture_output=True, text=True).stdout
    for line in version.splitlines():
        if line.startswith("compiler ") and len(line) == 73:
            return line.removeprefix("compiler ")
    raise Refused(f"{cli} names no compiler")


def build_variant_shell(cli: Path, root: Path, variant: str) -> bytes:
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.resolve().parent, prefix=f".{variant}-shell-") as work:
        work_path = Path(work).resolve()
        runtime = _runtime_driver(root, cli, work_path)
        proc = subprocess.run([*runtime, "direct", "runtime", str(work_path / "runtime-tools/rt-build"),
                               str(work_path), str(cli), "x86_64", f"--{variant}"], cwd=root,
                              env=dict(os.environ, HIRSEL=str(cli), TMPDIR=str(work_path)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"{variant} shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(work_path / "sim.shell", max_bytes=64 << 20)


def _variant_shell(kit: Path, variant: str) -> bytes:
    data = _read_regular_nofollow(kit / f"toolchain/{variant}-shell", max_bytes=64 << 20)
    record = json.loads(_read_regular_nofollow(kit / "record.json"))
    if record.get(f"{variant}_shell_digest") != sha256_bytes(data):
        raise Refused(f"{kit} {variant}-shell digest mismatch")
    return data


def build_launcher_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 launcher shell from this checkout's runtime with `cli`."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root.resolve().parent, prefix=".launcher-shell-") as work:
        work_path = Path(work).resolve()
        runtime = _runtime_driver(root, cli, work_path)
        proc = subprocess.run([*runtime, "launcher", "runtime", str(work_path / "runtime-tools/rt-build"),
                               "linux-x86_64", str(work_path)], cwd=root,
                              env=dict(os.environ, HIRSEL=str(cli), TMPDIR=str(work_path)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"launcher shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(work_path / "linux-x86_64", max_bytes=64 << 20)


def _tree_files(root: Path, trees: tuple[str, ...]) -> Iterator[tuple[bytes, bytes]]:
    """The tracked and untracked files of `trees` in path order, as the working tree holds them."""
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                             *trees], cwd=root, capture_output=True, check=True).stdout
    for rel in sorted(set(filter(None, listed.split(b"\0")))):
        path = root / os.fsdecode(rel)
        if path.is_symlink():
            data = b"link:" + os.fsencode(os.readlink(path))
        elif path.is_file():
            data = _read_regular_nofollow(path)
        else:
            continue
        yield rel, data


# The keyword arguments of `stage_hirsel` that carry a kit's core shells.
Shells = dict[str, bytes | tuple[bytes, bytes]]


def _held_shells(kit: Path) -> Shells | None:
    """The core shells `kit` holds, or None when it lacks one."""
    def shell(name: str) -> bytes:
        return _read_regular_nofollow(kit / f"toolchain/{name}-shell", max_bytes=64 << 20)

    try:
        exec_runtime = _staged_exec_runtime(kit)
        if exec_runtime is None:
            return None
        return {"launcher_shell": shell("launcher"), "tasks_shell": shell("tasks"), "exec_runtime": exec_runtime,
                "recording_shell": shell("recording"), "memory_shell": shell("memory"),
                "observing_shell": shell("observing")}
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


def link_shells(cli: Path, root: Path = ROOT) -> Shells:
    """The core shells of this checkout, linked with `cli` side by side.

    `cli` compiles the linker that makes them, so a fault in its compiler can reach their bytes. Hosts other than
    Linux x86-64 link the Tasks shell and keep the launcher of their seed."""
    if not _links_every_shell():
        return {"tasks_shell": build_tasks_shell(cli, root)}
    with ThreadPoolExecutor(_cycle_jobs()) as pool:
        launcher = pool.submit(build_launcher_shell, cli, root)
        direct = pool.submit(build_direct_shells, cli, root)
        recording = pool.submit(build_variant_shell, cli, root, "recording")
        memory = pool.submit(build_variant_shell, cli, root, "memory")
        observing = pool.submit(build_variant_shell, cli, root, "profile")
        tasks, exec_runtime = direct.result()
        return {"launcher_shell": launcher.result(), "tasks_shell": tasks, "exec_runtime": exec_runtime,
                "recording_shell": recording.result(), "memory_shell": memory.result(),
                "observing_shell": observing.result()}


def stage_shell_kit(dest: Path, *, root: Path = ROOT, seed: Path, reuse: Path | None = None,
                    remote_client: bytes | None = None) -> None:
    """Stage `dest` with `seed`, then again with its own CLI, so its bytes depend on this checkout alone.

    The first stage takes the shells of the `reuse`, `dest` or `seed` kit as a guess, and its compiler links them
    all afresh. After a right guess the second stage finds everything built. After a wrong one it builds the CLI
    again, whose compiler must then link the same shells once more."""
    remote = {} if remote_client is None else {"remote_client": remote_client}
    cli = dest / "hirsel"
    guess = None
    first_receipt = None
    if _links_every_shell():
        guess = next(filter(None, (_held_shells(kit) for kit in (reuse, dest, seed.parent) if kit)), None)
    if guess is not None:
        try:
            first_receipt = _stage_from_seed(dest, root=root, seed=seed, **_pins_known_to(seed, guess), **remote)
        except Refused as exc:
            # Either the seed refuses these shells, or it takes them and the CLI it stages refuses its own.
            if not any(why in str(exc) for why in ("invalid --tasks-shell: standalone.read_shell refused",
                                                   "invalid Tasks shell")):
                raise
            # These shells have another ABI. A CLI staged without shells cannot build the linker's driver, which
            # needs a Tasks shell; the seed has its own.
            shutil.rmtree(dest, ignore_errors=True)
            guess = link_shells(seed, root)
            first_receipt = _stage_from_seed(dest, root=root, seed=seed, **_pins_known_to(seed, guess), **remote)
    else:
        shutil.rmtree(dest, ignore_errors=True)
        first_receipt = _stage_from_seed(dest, root=root, seed=seed)
    first = sha256_bytes(cli.read_bytes())
    if guess is not None and _stage_matches_fixed_point(dest, guess, first_receipt):
        shells = guess
    else:
        shells = link_shells(cli, root)
        stage_hirsel(dest, root=root, seed=cli, **shells, **remote)
        if (shells != guess or sha256_bytes(cli.read_bytes()) != first) and link_shells(cli, root) != shells:
            raise Refused("the staged compiler does not link the shells it was staged with")
    for held in (dest / KIT_PROGRAMS).iterdir():
        # An older seed also stages programs that a kit now gets on request.
        if held.name not in STAGE_PROGRAMS:
            held.unlink()


def _pins_known_to(seed: Path, shells: Shells) -> Shells:
    """Those of `shells` that the `self-host stage` of `seed` can take. An older one lacks the variants."""
    record = seed.parent / "record.json"
    if record.is_file() and "observing_shell_digest" in json.loads(_read_regular_nofollow(record)):
        return shells
    return {name: shells[name] for name in ("launcher_shell", "tasks_shell", "exec_runtime")}


def _stage_matches_fixed_point(kit: Path, shells: Shells, receipt: dict | None) -> bool:
    """Return whether the first stage already has the requested fixed-point bytes."""
    record_path = kit / "record.json"
    cli = kit / "hirsel"
    if not record_path.is_file() or not cli.is_file() or receipt is None:
        return False
    if receipt.get("driver_fixpoint") not in {"compared", "reused"}:
        return False
    try:
        record = json.loads(_read_regular_nofollow(record_path))
        cli_digest = sha256_bytes(_read_regular_nofollow(cli, max_bytes=64 << 20))
        if (receipt.get("driver_digest") != record.get("driver_digest")
                or record.get("digest") != cli_digest
                or record.get("driver_digest") != _compiler_digest(cli)):
            return False
        for name, data in shells.items():
            if name == "exec_runtime":
                if _staged_exec_runtime(kit) != data:
                    return False
                continue
            assert isinstance(data, bytes)
            leaf = name.removesuffix("_shell")
            path = kit / f"toolchain/{leaf}-shell"
            if _read_regular_nofollow(path, max_bytes=64 << 20) != data:
                return False
            if record.get(f"{leaf}_shell_digest") != sha256_bytes(data):
                return False
    except (OSError, Refused, ValueError, json.JSONDecodeError):
        return False
    return True


# What the programs of a kit are built from beside KIT_TREES.
PROGRAM_TREES = ("tools/hirsel-precompile", "tools/pack-host", "tools/prof", "tools/serving-units",
                 "tools/toolchain-dist")
# Every tree a kit without programs is built from, and the tools that stage it. Each program has its own key.
# The list beside a tree names its parts that a kit must hold unchanged to judge a checkout (tools/hirsel-ci).
KIT_TREES = tuple(json.loads(Path(__file__).with_name("kit-inputs.json").read_text()))


def kit_key(compiler: str, root: Path = ROOT, remote_client: bytes | None = None) -> str | None:
    """Names the kit a seed's `compiler` stages from the committed KIT_TREES, or None when the checkout edits them."""
    def git(*argv: str) -> bytes:
        return subprocess.run(["git", *argv, "--", *KIT_TREES], cwd=root, capture_output=True, check=True).stdout

    if git("status", "--porcelain"):
        return None
    h = hashlib.sha256(b"hirsel.kit.v3\0")
    for field in (compiler.encode(), git("ls-tree", "-z", "HEAD"), sha256_bytes(remote_client or b"").encode()):
        _hash_field(h, field)
    return h.hexdigest()


# The digest of every KIT_TREES file a kit was staged from, after one line that binds them to its record.json.
KIT_INPUTS = "inputs.sha256"


def _kit_inputs(root: Path) -> bytes:
    rows = []
    for rel, data in _tree_files(root, KIT_TREES):
        if b"\n" in rel:
            raise Refused(f"a kit input path holds a newline: {os.fsdecode(rel)!r}")
        rows.append(sha256_bytes(data).encode() + b"  " + rel + b"\n")
    return b"".join(rows)


def _input_list(kit: Path, inputs: bytes) -> bytes:
    return sha256_bytes(_read_regular_nofollow(kit / "record.json")).encode() + b"  record.json\n" + inputs


def _is_kit(path: Path) -> bool:
    return (path / "record.json").is_file() and (path / "hirsel").is_file()


def _fetch_kit(kit: Path, key: str, *, root: Path, seed: Path, compiler: str, archive: Path) -> str | None:
    """Unpack the published kit of `key` into the new directory `kit`, or say why there is none."""
    got = subprocess.run([str(seed), "self-host", "kit-fetch", key, compiler, _within(archive, root)],
                         cwd=root, capture_output=True, text=True)
    if got.returncode:
        return got.stderr.strip() or f"kit-fetch exited {got.returncode}"
    kit.mkdir(mode=0o700)
    with tarfile.open(archive) as packed:
        packed.extractall(kit, filter="tar")
    archive.unlink()
    if _links_every_shell():
        _variant_shell(kit, "recording")
        _variant_shell(kit, "memory")
        _variant_shell(kit, "observing")
    recorded = json.loads(_read_regular_nofollow(kit / "record.json"))["driver_digest"]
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
                        "--no-debug-bundle", "-o", "release-images"], cwd=scratch, stdout=sys.stderr, check=True)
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


def build_approved(argv: list, cwd: Path) -> subprocess.CompletedProcess:
    """Run the build `argv` of a program whose grants its caller wrote, and approve them if the CLI asks."""
    proc = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
    if proc.returncode and (asked := re.search(r"--approve (sha256:[0-9a-f]{64})", proc.stderr)):
        print(proc.stderr.strip(), file=sys.stderr)
        proc = subprocess.run([*argv, "--approve", asked[1]], cwd=cwd, capture_output=True, text=True)
    return proc


def _program_builder(cli: Path, top: Path, root: Path, scratch: Path) -> Path:
    """Build tools/toolchain-dist/programs with `cli`, allowed to read `root`, write `top` and start commands."""
    shutil.copytree(root / "tools/toolchain-dist/programs", scratch / "programs")
    manifest = scratch / "programs/hirsel.hdata"
    entry = 'Program(module: Some("main")'
    grants = (f"[HostExec, Tasks, ReadOnlyDir({json.dumps(str(root))}), DirView(path: {json.dumps(str(top))}, "
              "read_only: false, rights: [CreateExecutable]), Stdout, Stderr]")
    text = manifest.read_text()
    if text.count(entry) != 1:
        raise Refused(f"expected one {entry} in the programs manifest")
    manifest.write_text(text.replace(entry, f"{entry}, grants: Some({grants})"))
    proc = build_approved([cli, "build", "programs", "--frozen", "--grant", "Exec=host",
                           "--set", "build.root_limit=2147483648", "-o", "builder"], scratch)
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
            each += loaded["programs"]["dev"] if name == "dev" else target_programs(loaded, target)
        else:
            each.append(name)
    return list(dict.fromkeys(each))


def _reuse_program_cache(top: Path, reuse: Path | None, rows: dict) -> None:
    """Seed the warm program cache from an earlier kit when exact keys agree."""
    if reuse is None:
        return
    try:
        record = json.loads(_read_regular_nofollow(reuse / "record.json"))
        if _compiler_digest(reuse / "hirsel") != record.get("driver_digest"):
            return
        prior = record.get("programs", {})
        if not isinstance(prior, dict):
            return
        images = top / "cache/images"
        keys = top / "cache/programs"
        images.mkdir(parents=True, exist_ok=True)
        keys.mkdir(parents=True, exist_ok=True)
        for name, row in rows.items():
            old = prior.get(name)
            if not isinstance(old, dict) or any(old.get(field) != row.get(field)
                                               for field in ("key", "compiler", "shells")):
                continue
            image_path = reuse / KIT_PROGRAMS / name
            if not image_path.is_file():
                continue
            image = _read_regular_nofollow(image_path, max_bytes=256 << 20)
            if sha256_bytes(image) != old.get("sha256"):
                continue
            if not (isinstance(old.get("key"), str) and isinstance(old.get("sha256"), str)
                    and re.fullmatch(r"[0-9a-f]{64}", old["key"])
                    and re.fullmatch(r"[0-9a-f]{64}", old["sha256"])):
                continue
            atomic_write_bytes(images / old["sha256"], image, mode=0o600)
            atomic_write_bytes(keys / old["key"], old["sha256"].encode(), mode=0o600)
    except (OSError, Refused, ValueError, json.JSONDecodeError, TypeError):
        return


def build_programs(kit: Path, target: str, out: Path, *names: str, root: Path = ROOT,
                   shared: bool = False, reuse: Path | None = None) -> Path:
    """Build programs `names` for `target` with this machine's `kit` into the new directory `out`, beside a PROGRAM_LIST.

    The name `dev` stands for all that serving a Place with `hirsel dev` and calling it starts.

    The user cache keeps each under a key of everything it is built from. A `shared` call also takes images from the
    remote cache and sends it those it built from a commit. Releases and seeds carry only programs built for them."""
    if target != _host_target() and not _links_every_shell():
        raise Refused(f"programs for {target} are built on Linux x86-64")
    if out.exists():
        raise Refused(f"{out} already exists")
    out.mkdir(parents=True)
    top = cache_root() / "programs"
    top.mkdir(parents=True, exist_ok=True)
    builds = cache_root() / "program-builds"
    builds.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=top, prefix="run-") as held:
        run = Path(held)
        # A CLI refuses to start a program file that has a second hard link, so these are copies.
        shutil.copytree(kit, run / "kit", symlinks=True)
        cli = run / "kit/hirsel"
        names = _each_program(cli, names, target, root)
        (run / "scratch").mkdir()
        builder = _program_builder(cli, top, root, run / "scratch")

        def ask(mode: str) -> dict:
            proc = subprocess.run([builder, "kept", top, run.name, builds, target,
                                   os.environ.get("HIRSEL_EDGE_UDP_PEERS", ""),
                                   os.environ.get("HIRSEL_FLEET_UDP_PEERS", ""), mode, *names],
                                  cwd=run, capture_output=True, text=True)
            if proc.returncode:
                raise Refused(f"cannot build the programs {', '.join(names)}: {proc.stderr.strip()}")
            rows = {}
            for line in proc.stdout.splitlines():
                name, key, digest, compiler, how, shells = line.split(" ")
                rows[name] = {"key": key, "sha256": digest, "compiler": compiler,
                              "shells": dict(pair.split("=") for pair in filter(None, shells.split(","))),
                              "source": how}
            if list(rows) != list(names):
                raise Refused(f"the program builder answered for {', '.join(rows)}")
            return rows

        missed = {}
        if shared:
            missed = {name: row for name, row in ask("keys").items() if row["source"] == "absent"}
            _reuse_program_cache(top, reuse, missed)
            with ThreadPoolExecutor(_cycle_jobs()) as pool:
                for name, found in zip(missed, pool.map(lambda name: _fetch_program(
                        cli, top, name, missed[name], root), missed)):
                    missed[name]["source"] = "fetched" if found else "absent"
        rows = ask("shared" if shared else "build")
        for name, row in rows.items():
            image = _read_regular_nofollow(run / "images" / name)
            if sha256_bytes(image) != row["sha256"]:
                raise Refused(f"the program builder's {name} does not match its digest")
            atomic_write_bytes(out / name, image, mode=0o500)
            if row["source"] == "kept":
                row["source"] = "built"
        unsent = [name for name, row in missed.items() if row["source"] == "absent"]
        commit = _clean_commit(root) if unsent else None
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
    atomic_write_bytes(top / "cache/images" / digest, image, mode=0o600)
    atomic_write_bytes(top / "cache/fetched" / row["key"], digest.encode(), mode=0o600)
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
    for name, row in rows.items():
        if bytes.fromhex(row["compiler"]) not in cli:
            raise Refused(f"{name} was built by another compiler than the one in {kit}")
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


def stage_kit(out: Path, *programs: str, remote_client: Path | None = None, root: Path = ROOT,
              seed: Path | None = None) -> Path:
    """Put this checkout's kit at `out`: the one published for its commit and seed, else staged here and published.

    Then add `programs`, each of which has a key of its own. `out` may hold an earlier kit, which it replaces. A checkout
    that edits KIT_TREES only stages."""
    start = time.monotonic()
    seed = seed or find_hirsel_seed(root)
    if out.exists() and not _is_kit(out):
        raise Refused(f"{out} exists and is not a kit")
    remote = None if remote_client is None else _read_regular_nofollow(remote_client, max_bytes=16 << 20)
    compiler = _compiler_digest(seed)
    key = kit_key(compiler, root, remote)
    inputs = _kit_inputs(root)
    commit = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, capture_output=True, text=True, check=True).stdout.strip()
    out.parent.mkdir(parents=True, exist_ok=True)
    inside = out.resolve().is_relative_to(root.resolve())
    stage_parent = out.parent if inside else root / "target"
    stage_parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=stage_parent, prefix=".kit-") as held:
        work = Path(held)
        kit, archive = work / "kit", work / "archive"
        missed = "the checkout edits its sources" if key is None else _fetch_kit(
            kit, key, root=root, seed=seed, compiler=compiler, archive=archive)
        unsent = None
        if missed is not None:
            stage_shell_kit(kit, root=root, seed=seed, reuse=out, remote_client=remote)
            check_compiler_library(kit, root=root)
            if _kit_inputs(root) != inputs:
                raise Refused("the kit's sources changed while it was staged")
            atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
            if key is not None:
                unsent = _publish_kit(kit, key, root=root, compiler=compiler, archive=archive)
        elif (kit / KIT_INPUTS).exists() and _read_regular_nofollow(kit / KIT_INPUTS) != _input_list(kit, inputs):
            raise Refused(f"the published kit {key} was not staged from this checkout's sources")
        images = release_images(work, kit / "hirsel") if programs or key is not None else None
        if key is not None:
            # A published kit serves every commit with its key, so only the copy here names this one.
            _restamp(kit, images, "stamp-commit", commit)
            atomic_write_bytes(kit / "revision", f"{commit}\n".encode(), mode=0o400)
        if programs:
            built = build_programs(kit, _host_target(), work / "programs", *programs, root=root,
                                   shared=True, reuse=out if _is_kit(out) else None)
            add_programs(kit, built, images=images, fetched=True)
        if (kit / KIT_INPUTS).exists():
            # Its first line binds it to record.json, which now names the stamped CLI.
            atomic_write_bytes(kit / KIT_INPUTS, _input_list(kit, inputs), mode=0o400)
        if inside:
            if out.exists():
                out.rename(work / "replaced")
            kit.rename(out)
        else:
            _install_kit(kit, out)
    how = "fetched" if missed is None else f"staged ({missed})"
    print(f"compiler-cycle: kit {key or 'uncommitted'} {how} in {time.monotonic() - start:.1f} s"
          + (f"; not published: {unsent}" if unsent else ""), file=sys.stderr)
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


def _native_tasks_shell(root: Path, dest: Path) -> bytes | None:
    if not _links_every_shell():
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
    data = _read_regular_nofollow(dest / "toolchain/tasks-shell", max_bytes=64 << 20)
    if sha256_bytes(data) != digest:
        raise Refused("cached Tasks shell does not match record.json")
    if build_tasks_shell(dest / "hirsel", root) != data:
        raise Refused(f"the Tasks shell in {dest} was not linked from this checkout; "
                      "restage it with `tools/compiler-cycle native`")
    return data


def _stage_from_seed(dest: Path, *, root: Path, seed: Path, **pins) -> dict:
    project = (seed.parent / "core-packages/git_core-1.hpkg").is_file()
    if not project:
        try:
            return stage_hirsel(dest, root=root, seed=seed, **pins)
        except Refused:
            # A seed can read the store but still carry earlier toolchain pins.
            if not (seed.parent / "revision").is_file():
                if not pins:
                    raise
                # It may not take every pin. The bare kit it stages does.
                stage_hirsel(dest, root=root, seed=seed)
                return stage_hirsel(dest, root=root, seed=dest / "hirsel", **pins)
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix="reader-") as work:
        reader = Path(work) / "kit"
        proc = subprocess.run(["bash", "tools/self-hosting/bootstrap_zero_rust.sh", "--reader",
                               str(seed.resolve()), str(reader.resolve()), *(["--project"] if project else [])],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"bootstrap reader failed ({proc.returncode}): {proc.stderr.strip()}")
        return stage_hirsel(dest, root=root, seed=reader / "hirsel", **pins)
