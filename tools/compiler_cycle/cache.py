"""Native seed discovery, checkout staging and shell provenance."""

from __future__ import annotations

from contextlib import ExitStack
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

from .errors import Refused
from tools.lib.atomic import atomic_write_bytes, canonical_json
from tools.lib.hashutil import sha256_bytes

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
        if _has_self_host_seed(cand):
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
    tools = work.relative_to(root) / "runtime-tools"
    build = subprocess.run(["make", "-sf", "runtime/tests/Makefile", f"OUT={tools}"], cwd=root,
                           env=dict(os.environ, HIRSEL=str(cli)), capture_output=True, text=True)
    if build.returncode:
        raise Refused(f"runtime driver build failed: {build.stderr.strip()}")
    return [str(tools / "host"), str(tools / "driver")]


def stage_hirsel(target: Path, *, root: Path, seed: Path, tasks_shell: bytes | None = None,
                 launcher_shell: bytes | None = None, exec_runtime: tuple[bytes, bytes] | None = None,
                 place_client: bytes | None = None, prof_shell: bytes | None = None,
                 serving_helpers: Path | None = None) -> None:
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
        if place_client is not None:
            cmd.extend(["--place-client", local(place_client)])
        if prof_shell is not None:
            cmd.extend(["--prof-shell", local(prof_shell)])
        if serving_helpers is not None:
            cmd.extend(["--serving-helpers", str(serving_helpers.resolve().relative_to(root.resolve()))])
        proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    if prof_shell is not None:
        record = json.loads(_read_regular_nofollow(target / "record.json"))
        image = _read_regular_nofollow(target / "toolchain/libexec/hirsel/prof", max_bytes=64 << 20)
        if record.get("prof_digest") != sha256_bytes(image) or _profiler_shell(image) != prof_shell:
            raise Refused("staged profiler does not match the requested shell and record.json")
    if serving_helpers is not None:
        pinned = json.loads(_read_regular_nofollow(target / "record.json")).get("serving_digests", {})
        if not set(HOST_IMAGES) <= pinned.keys() or any(
                sha256_bytes(_read_regular_nofollow(base / name, max_bytes=256 << 20)) != digest
                for name, digest in pinned.items()
                for base in (serving_helpers, target / "toolchain/libexec/hirsel")):
            raise Refused("staged serving helpers do not match the supplied images and record.json")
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
    if place_client is not None and sha256_bytes(_read_regular_nofollow(
            target / "toolchain/libexec/hirsel/place-client", max_bytes=256 << 20)) != sha256_bytes(place_client):
        raise Refused("staged Place client does not match the requested image")
    # The driver pins the Exec shell and helper; the files must be the ones supplied.
    if exec_runtime is not None and _staged_exec_runtime(target) != exec_runtime:
        raise Refused("staged Exec shell and helper do not match the requested runtime")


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


def _drop_exec_runtime(kit: Path) -> None:
    (kit / "toolchain/exec-shell").unlink(missing_ok=True)
    for helper in (kit / "toolchain/runtime/linux-x86_64").glob("*/hirsel-exec-helper"):
        shutil.rmtree(helper.parent)


def build_tasks_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI with `cli`."""
    with tempfile.TemporaryDirectory(dir=root, prefix=".tasks-shell-") as work:
        runtime = _runtime_driver(root, cli, Path(work))
        proc = subprocess.run([*runtime, "direct", "runtime", str(Path(work) / "runtime-tools/rt-build"),
                               work, str(cli)], cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"Tasks shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "sim.shell", max_bytes=64 << 20)


def build_direct_shells(cli: Path, root: Path = ROOT) -> tuple[bytes, tuple[bytes, bytes]]:
    """Link the Linux x86-64 Sim shell for this checkout's Tasks ABI and its Exec shell and helper with `cli`.

    The helper links against this checkout's Linux x86-64 runtime archive, as the kit builder installs it."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".direct-shells-") as work:
        out = Path(work)
        env = dict(os.environ, HIRSEL=str(cli))

        def step(what: str, argv: list[str], *, cwd: Path = root, stdout=subprocess.PIPE) -> bytes:
            proc = subprocess.run(argv, cwd=cwd, env=env, stdout=stdout, stderr=subprocess.PIPE)
            if proc.returncode:
                raise Refused(f"{what} failed: {proc.stderr.decode(errors='replace').strip()}")
            return proc.stdout or b""

        runtime = _runtime_driver(root, cli, out)
        step("Tasks shell build", [*runtime, "direct", "runtime", str(out / "runtime-tools/rt-build"),
                                   work, str(cli)])
        tasks = _read_regular_nofollow(out / "sim.shell", max_bytes=64 << 20)
        exec_shell = _read_regular_nofollow(out / "exec.shell", max_bytes=64 << 20)
        listed = step("runtime input listing", [*runtime, "inputs", "runtime", "linux-x86_64", "ordinary"])
        with open(out / "libhirsel_rt_linux_x86_64.a", "wb") as archive:
            step("runtime archive build", [str(out / "rt-build"), "--runtime-build", "--target=linux-x86_64",
                                           "--emit=archive", *listed.decode().splitlines()],
                 cwd=root / "runtime", stdout=archive)
        step("Exec helper build", [*runtime, "exec-helper", "runtime", str(out / "rt-build"), work,
                                   str(out / "helpers"), ""])
        helper = _read_regular_nofollow(out / "helpers/linux-x86_64/hirsel-exec-helper", max_bytes=64 << 20)
        return tasks, (exec_shell, helper)


def _tree_fields(h: hashlib._Hash, base: Path) -> None:
    for path in sorted(p for p in base.rglob("*") if p.is_file() or p.is_symlink()):
        _hash_field(h, os.fsencode(path.relative_to(base)))
        _hash_field(h, b"link:" + os.fsencode(os.readlink(path)) if path.is_symlink() else _read_regular_nofollow(path))


def build_place_client(cli: Path, root: Path = ROOT, *, arm64_shell: Path | None = None) -> tuple[bytes, bool]:
    """The Linux Place client that `hirsel call` and `hirsel mcp` launch, built with `cli`, and whether it
    came from the user cache. It runs on x86-64, or on ARM64 when linked with `arm64_shell`.

    It holds no Dir. The launcher replaces its 21 placeholder Net rows and its credential Env per run.
    The cache key covers `cli`, the build arguments and every file of the generated, locked workspace."""
    rows = ";".join(["Connect 192.0.2.1/32 1-1"] * 21)
    grants = ["Stdin", "Stdout", "Stderr", "Clock", "Random", "Tasks", f"Net={rows}", "Env=HIRSEL_PLACE_CREDENTIAL"]
    build = ["build", "place-client", "--frozen", "--entry", "local/place_client@1/main/main",
             "--set", "build.root_limit=536870912", *(w for g in grants for w in ("--grant", g))]
    runtime = [] if arm64_shell is None else ["--target", ARM64_LINUX, "--runtime", str(arm64_shell)]
    store = str(root / "core/vendor")

    def run(cwd: Path, argv: list[str]) -> None:
        proc = subprocess.run(argv, cwd=cwd, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"Place client build failed: {proc.stderr.strip()}")

    with tempfile.TemporaryDirectory(prefix="place-client-") as work:
        base = Path(work)
        ws = base / "ws"
        shutil.copytree(root / "tools/distribution/stage", base / "stage")
        ws.mkdir()
        run(base, [str(cli), "build", "stage", "--frozen", "--dir", str(root), "--dir", str(ws),
                   "--grant", "Stdout", "--grant", "Stderr", "-o", "project"])
        run(base, [str(base / "project"), "place-client"])
        run(ws, [str(cli), "lock", ".", "--package-store", store, "--offline"])
        h = hashlib.sha256(b"hirsel.place-client.v1\0")
        _hash_field(h, bytes.fromhex(sha256_bytes(_read_regular_nofollow(cli))))
        _hash_field(h, "\0".join(build).encode())
        if arm64_shell is not None:
            _hash_field(h, _read_regular_nofollow(arm64_shell, max_bytes=64 << 20))
        _tree_fields(h, ws)
        cached = cache_root() / "place-client" / h.hexdigest()
        if cached.is_file() and not cached.is_symlink():
            data = _read_regular_nofollow(cached, max_bytes=256 << 20)
            if data[:4] == b"\x7fELF":
                return data, True
        run(ws, [str(cli), *build, *runtime, "--package-store", store, "-o", "place-client.elf"])
        data = _read_regular_nofollow(ws / "place-client.elf", max_bytes=256 << 20)
        cached.parent.mkdir(parents=True, exist_ok=True)
        atomic_write_bytes(cached, data, mode=0o400)
        return data, False


def build_host_images(cli: Path, out: Path, root: Path = ROOT) -> Path:
    """Build the Linux x86-64 HOST_IMAGES that `hirsel host` and `hirsel store` start with the kit of `cli` below `out`.

    Return their directory. The user cache keeps them by `cli`, their names, their sources and the peers they may reach."""
    h = hashlib.sha256(b"hirsel.host.images.v1\0")
    _hash_field(h, bytes.fromhex(sha256_bytes(_read_regular_nofollow(cli))))
    _hash_field(h, " ".join(HOST_IMAGES).encode())
    _hash_field(h, _tree_fingerprint(root, HOST_IMAGE_TREES).encode())
    _hash_field(h, os.environ.get("HIRSEL_EDGE_UDP_PEERS", "").encode())
    cached = cache_root() / "host-images" / h.hexdigest()
    if cached.is_dir() and not cached.is_symlink():
        images = cached
    else:
        _runtime_driver(root, cli, out)
        proc = subprocess.run(["bash", "tools/self-hosting/build_helpers.sh", str(cli.parent),
                               str(out / "runtime-tools"), "", str(out / "helpers"), *HOST_IMAGES],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"host image build failed: {proc.stderr.strip()}")
        images = out / "helpers/linux-x86_64/libexec/hirsel"
        cached.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cached.parent, prefix=".new-") as work:
            fresh = Path(shutil.copytree(images, Path(work) / "images"))
            try:
                fresh.rename(cached)
            except OSError:
                if not cached.is_dir():
                    raise
    # Native staging requires a checkout-relative directory.
    return Path(shutil.copytree(images, out / "images"))


def build_prof_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 profiler launcher from this checkout's tools/prof with `cli`."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".prof-shell-") as work:
        runtime = _runtime_driver(root, cli, Path(work))
        proc = subprocess.run([*runtime, "--prof", "runtime", str(Path(work) / "runtime-tools/rt-build"),
                               "shell", work], cwd=root, env=dict(os.environ, HIRSEL=str(cli)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"profiler shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "prof-shell", max_bytes=64 << 20)


def _profiler_shell(image: bytes) -> bytes | None:
    """The launcher shell of a staged profiler: the image ends with its checked package and that length."""
    if len(image) < 8:
        return None
    (n,) = struct.unpack("<Q", image[-8:])
    if n > len(image) - 8:
        return None
    return image[:len(image) - 8 - n]


def build_launcher_shell(cli: Path, root: Path = ROOT) -> bytes:
    """Link the Linux x86-64 launcher shell from this checkout's runtime with `cli`."""
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".launcher-shell-") as work:
        runtime = _runtime_driver(root, cli, Path(work))
        proc = subprocess.run([*runtime, "launcher", "runtime", str(Path(work) / "runtime-tools/rt-build"),
                               "linux-x86_64", work], cwd=root, env=dict(os.environ, HIRSEL=str(cli)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"launcher shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "linux-x86_64", max_bytes=64 << 20)


# Every source a staged launcher, Tasks, Exec or profiler shell and the Exec helper are linked from,
# and the core packages those sources import.
# A kit's shells are current only for the fingerprint of these trees.
SHELL_TREES = ("runtime", "compiler/hirsel-runtime-build", "compiler/hirsel-macho-input",
               "compiler/hirsel-source", "tools/prof", "core")
SHELL_INPUTS = "shell.inputs.json"

# The serving helpers a staged kit pins, and every source they are built from. A release pins them all.
HOST_IMAGES = ("host-run", "platform_main", "store_desk")
HOST_IMAGE_TREES = ("runtime", "core", "compiler/hirsel-runtime-build", "tools/toolchain-dist",
                    "tools/self-hosting/build_helpers.sh")


def shell_inputs_fingerprint(root: Path = ROOT) -> str:
    return _tree_fingerprint(root, SHELL_TREES)


def _tree_fingerprint(root: Path, trees: tuple[str, ...]) -> str:
    """SHA-256 over the tracked and untracked files of `trees`, as the working tree holds them."""
    listed = subprocess.run(["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard", "--",
                             *trees], cwd=root, capture_output=True, check=True).stdout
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


def _shell_record(inputs: str, launcher_shell: bytes, tasks_shell: bytes,
                  exec_runtime: tuple[bytes, bytes] | None, prof_shell: bytes | None) -> dict:
    record = {"inputs": inputs, "launcher_shell_digest": sha256_bytes(launcher_shell),
              "tasks_shell_digest": sha256_bytes(tasks_shell)}
    if exec_runtime is not None:
        record["exec_shell_digest"] = sha256_bytes(exec_runtime[0])
        record["exec_helper_digest"] = sha256_bytes(exec_runtime[1])
    if prof_shell is not None:
        record["prof_shell_digest"] = sha256_bytes(prof_shell)
    return record


def _linked_shells(dest: Path, inputs: str) -> tuple[bytes, bytes, tuple[bytes, bytes] | None, bytes] | None:
    """The launcher, Tasks, Exec and profiler shells `dest` holds when it records them as linked from `inputs`."""
    recorded = _recorded_shell_inputs(dest)
    if recorded is None or recorded.get("inputs") != inputs:
        return None
    try:
        launcher = _read_regular_nofollow(dest / "toolchain/launcher-shell", max_bytes=64 << 20)
        tasks = _read_regular_nofollow(dest / "toolchain/tasks-shell", max_bytes=64 << 20)
        exec_runtime = _staged_exec_runtime(dest)
        prof = _profiler_shell(_read_regular_nofollow(dest / "toolchain/libexec/hirsel/prof", max_bytes=64 << 20))
    except Refused:
        return None
    if prof is None or _shell_record(inputs, launcher, tasks, exec_runtime, prof) != recorded:
        return None
    return launcher, tasks, exec_runtime, prof


def stage_shell_kit(dest: Path, *, root: Path = ROOT, seed: Path) -> None:
    """Stage `dest` with `seed`, then restage it with this checkout's shells through the staged CLI.

    On Linux x86-64 the launcher, Tasks and Exec shells and the Exec helper are linked with the staged CLI
    and recorded beside the kit, which reuses them while its record matches this checkout's shell sources.
    The CLI staged with those shells then builds the Place client and HOST_IMAGES, and a last restage pins them.
    The profiler shell is linked there too, and every restage stages and pins the profiler with it.
    Other hosts link the Tasks shell and keep the seed's launcher."""
    inputs = shell_inputs_fingerprint(root)
    linux_x86 = sys.platform == "linux" and platform.machine() == "x86_64"
    # Read before staging: a stage without --exec-shell removes the staged Exec shell.
    # A fresh `dest` reuses the installed seed kit's shells when that kit recorded the same sources.
    linked = (_linked_shells(dest, inputs) or _linked_shells(seed.parent, inputs)) if linux_x86 else None
    _stage_from_seed(dest, root=root, seed=seed)
    cli = dest / "hirsel"
    shells = None
    if linked is not None:
        launcher, tasks, exec_runtime, prof = linked
        try:
            stage_hirsel(dest, root=root, tasks_shell=tasks, launcher_shell=launcher,
                         exec_runtime=exec_runtime, prof_shell=prof, seed=cli)
            atomic_write_bytes(dest / SHELL_INPUTS, canonical_json(_shell_record(inputs, *linked)), mode=0o400)
            shells = linked
        except Refused as exc:
            if "invalid --tasks-shell: standalone.read_shell refused" not in str(exc):
                raise
    if shells is None:
        (dest / SHELL_INPUTS).unlink(missing_ok=True)
        (dest / "toolchain/tasks-shell").unlink(missing_ok=True)
        _drop_exec_runtime(dest)
        if linux_x86:
            launcher = build_launcher_shell(cli, root)
            tasks, exec_runtime = build_direct_shells(cli, root)
            prof = build_prof_shell(cli, root)
        else:
            launcher, exec_runtime, prof = None, None, None
            tasks = build_tasks_shell(cli, root)
        stage_hirsel(dest, root=root, tasks_shell=tasks, launcher_shell=launcher, exec_runtime=exec_runtime,
                     prof_shell=prof, seed=cli)
        staged = _read_regular_nofollow(dest / "toolchain/launcher-shell", max_bytes=64 << 20)
        atomic_write_bytes(dest / SHELL_INPUTS,
                           canonical_json(_shell_record(inputs, staged, tasks, exec_runtime, prof)), mode=0o400)
        shells = (launcher, tasks, exec_runtime, prof)
    if linux_x86:
        # Reused from the user cache while the CLI and their sources are unchanged.
        launcher, tasks, exec_runtime, prof = shells
        (root / "target").mkdir(exist_ok=True)
        with tempfile.TemporaryDirectory(dir=root / "target", prefix=".host-images-") as work:
            stage_hirsel(dest, root=root, tasks_shell=tasks, launcher_shell=launcher, exec_runtime=exec_runtime,
                         prof_shell=prof, place_client=build_place_client(cli, root)[0],
                         serving_helpers=build_host_images(cli, Path(work), root), seed=cli)


def pin_serving_helpers(kit: Path, helpers: Path, out: Path, *, root: Path = ROOT) -> Path:
    """Restage the Linux x86-64 `kit` with its own CLI and shells into `out`, whose CLI pins the serving `helpers`.

    The helpers are built with the kit's compiler, so they can only be pinned by a second stage."""
    toolchain = kit / "toolchain"
    exec_runtime = _staged_exec_runtime(kit)
    prof = _profiler_shell(_read_regular_nofollow(toolchain / "libexec/hirsel/prof", max_bytes=64 << 20))
    if exec_runtime is None or prof is None:
        raise Refused(f"{kit} lacks its Exec or profiler shell")
    stage_hirsel(out, root=root, seed=kit / "hirsel",
                 tasks_shell=_read_regular_nofollow(toolchain / "tasks-shell", max_bytes=64 << 20),
                 launcher_shell=_read_regular_nofollow(toolchain / "launcher-shell", max_bytes=64 << 20),
                 exec_runtime=exec_runtime, prof_shell=prof,
                 place_client=_read_regular_nofollow(toolchain / "libexec/hirsel/place-client", max_bytes=256 << 20),
                 serving_helpers=helpers)
    return out / "hirsel"


def _arm64_program_shell(kit: Path, path: Path) -> None:
    proc = subprocess.run([str(kit / "rt-build"), "--runtime-link", "--target=linux-arm64", "--emit=shell"],
                          capture_output=True)
    if proc.returncode:
        raise Refused(f"ARM64 program shell build failed: {proc.stderr.decode(errors='replace').strip()}")
    path.write_bytes(proc.stdout)


def _arm64_object(kit: Path, program: Path, launcher_shell: Path, out: Path, extra: list[str], root: Path) -> None:
    """Emit one launcher object. Native staging takes checkout-relative paths."""
    proc = subprocess.run([
        str(kit / "hirsel"), "self-host", "stage", "--no-refresh-units", "--out", _within(out, root),
        "--emit-launcher-object", ARM64_LINUX, "--program-shell", *_pinned(program, root),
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
        _arm64_object(kit, program, kit / "shells/linux-arm64", out, ["--distribution", name], root)
    # The link script names its input and output after the CLI.
    (out / f"{name}.o").rename(out / "hirsel.o")
    subprocess.run(["bash", str(root / "tools/self-hosting/link-prepared-arm64.sh"), "linux-arm64",
                    str(out), str(kit / "rt-build"), str(kit)], cwd=root, check=True)
    return (out / "hirsel").rename(out / name)


def stage_arm64(kit: Path, helpers: Path, shells: Path, launcher_shell: Path, out: Path, *,
                root: Path = ROOT) -> Path:
    """Stage the Linux ARM64 toolchain and `hirsel.o` into `out` with the x86-64 `kit`.

    `helpers` is the build_helpers.sh output and `shells` the ARM64 Direct shells. The CLI pins both."""
    built = helpers / "linux-arm64"
    with tempfile.TemporaryDirectory(dir=root, prefix=".arm64-") as work:
        program, client = Path(work) / "program-shell", Path(work) / "place-client"
        _arm64_program_shell(kit, program)
        client.write_bytes(build_place_client(kit / "hirsel", root, arm64_shell=shells / "sim.shell")[0])
        _arm64_object(kit, program, launcher_shell, out, [
            "--tasks-shell", _within(shells / "sim.shell", root),
            "--exec-shell", _within(shells / "exec.shell", root), _within(built / "hirsel-exec-helper", root),
            "--prof-image", _within(built / "libexec/hirsel/prof", root), "--place-client", _within(client, root),
            "--serving-helpers", _within(built / "libexec/hirsel", root)], root)
    return out / "hirsel.o"


def stage_config_export() -> Path:
    seed = find_hirsel_seed()
    proc = subprocess.run([seed, "self-host", "stage-config-export", "--out", "target/hirsel-config-export"],
                          cwd=ROOT, capture_output=True, text=True)
    if proc.returncode:
        raise Refused(proc.stderr.strip() or f"hirsel self-host stage-config-export failed ({proc.returncode})")
    return ROOT / json.loads(proc.stdout)["exporter"]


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


def _stage_from_seed(dest: Path, *, root: Path, seed: Path) -> None:
    if (root / "compiler/hirsel-git").is_dir() and not (seed.parent / "core-packages/git_core-1.hpkg").is_file():
        # The pre-Git seeds cannot load the launcher's new package. Build the
        # reader from HEAD, which is available even in a depth-one checkout.
        _stage_with_reader(dest, root=root, seed=seed, revision="HEAD")
        return
    try:
        stage_hirsel(dest, root=root, seed=seed)
    except Refused:
        # A seed holds the dependency pins of its own revision, so it refuses a checkout whose
        # pins moved. Its revision built with this checkout's pin table takes the new ones.
        recorded = seed.parent / "revision"
        if not recorded.is_file():
            raise
        revision = recorded.read_text().strip()
        head = subprocess.run(["git", "rev-parse", "HEAD"], cwd=root, capture_output=True, text=True)
        if head.returncode or head.stdout.strip() == revision:
            raise
        _stage_with_reader(dest, root=root, seed=seed, revision=revision)


def _stage_with_reader(dest: Path, *, root: Path, seed: Path, revision: str) -> None:
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix="reader-") as work:
        reader = Path(work) / "kit"
        proc = subprocess.run(["bash", "tools/self-hosting/bootstrap_zero_rust.sh", "--reader",
                               str(seed.resolve()), revision, str(reader.resolve())],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"bootstrap reader failed ({proc.returncode}): {proc.stderr.strip()}")
        stage_hirsel(dest, root=root, seed=reader / "hirsel")
