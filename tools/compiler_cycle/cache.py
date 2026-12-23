"""Native seed discovery, checkout staging and shell provenance."""

from __future__ import annotations

from collections.abc import Iterator
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
import errno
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
import tarfile
import tempfile
import time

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
    tools = work.relative_to(root) / "runtime-tools"
    build = subprocess.run(["make", "-sf", "runtime/tests/Makefile", f"OUT={tools}"], cwd=root,
                           env=dict(os.environ, HIRSEL=str(cli)), capture_output=True, text=True)
    if build.returncode:
        raise Refused(f"runtime driver build failed: {build.stderr.strip()}")
    return [str(tools / "host"), str(tools / "driver")]


def stage_hirsel(target: Path, *, root: Path, seed: Path, tasks_shell: bytes | None = None,
                 launcher_shell: bytes | None = None, exec_runtime: tuple[bytes, bytes] | None = None,
                 place_client: bytes | None = None, prof_shell: bytes | None = None,
                 recording_shell: bytes | None = None, memory_shell: bytes | None = None,
                 observing_shell: bytes | None = None,
                 serving_helpers: Path | None = None, remote_client: bytes | None = None) -> None:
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
        if memory_shell is not None:
            cmd.extend(["--memory-shell", local(memory_shell)])
        if observing_shell is not None:
            cmd.extend(["--observing-shell", local(observing_shell)])
        if recording_shell is not None:
            cmd.extend(["--recording-shell", local(recording_shell), sha256_bytes(recording_shell)])
        if serving_helpers is not None:
            cmd.extend(["--serving-helpers", str(serving_helpers.resolve().relative_to(root.resolve()))])
        if remote_client is not None:
            cmd.extend(["--remote-client", local(remote_client)])
        proc = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
    if proc.returncode != 0:
        raise Refused(f"hirsel self-host stage failed ({proc.returncode}): {proc.stderr.strip()}")
    if memory_shell is not None and _variant_shell(target, "memory") != memory_shell:
        raise Refused("staged memory-shell digest mismatch")
    if observing_shell is not None and _variant_shell(target, "observing") != observing_shell:
        raise Refused("staged observing-shell digest mismatch")
    if recording_shell is not None and _variant_shell(target, "recording") != recording_shell:
        raise Refused("staged recording-shell digest mismatch")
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


def _compiler_digest(cli: Path) -> str:
    version = subprocess.run([str(cli), "--version"], capture_output=True, text=True).stdout
    for line in version.splitlines():
        if line.startswith("compiler ") and len(line) == 73:
            return line.removeprefix("compiler ")
    raise Refused(f"{cli} names no compiler")


def _image_key(kind: bytes, compiler: str, launcher: bytes, tasks: bytes, root: Path,
               trees: tuple[str, ...], *extra: bytes) -> str:
    """Names an image built by `compiler`, linked with these shells, from `trees`.

    `hirsel build` keys its own artifacts by the same pins, so a CLI edit alone keeps an image."""
    h = hashlib.sha256(kind + b"\0")
    for field in (compiler.encode(), sha256_bytes(launcher).encode(), sha256_bytes(tasks).encode(),
                  _tree_fingerprint(root, trees).encode(), *extra):
        _hash_field(h, field)
    return h.hexdigest()


def _kit_image_key(kind: bytes, cli: Path, root: Path, trees: tuple[str, ...], *extra: bytes) -> str:
    launcher, tasks = (_read_regular_nofollow(cli.parent / "toolchain" / name, max_bytes=64 << 20)
                       for name in ("launcher-shell", "tasks-shell"))
    return _image_key(kind, _compiler_digest(cli), launcher, tasks, root, trees, *extra)


PLACE_CLIENT = b"hirsel.place-client.v2"
PLACE_CLIENT_TREES = ("core", "compiler/hirsel-source", "compiler/hirsel-unicode-text", "compiler/hirsel-guest-eval",
                      "compiler/hirsel-cli-args", "tools/self-hosting/place-client", "tools/distribution/stage")
# The client holds no Dir. The launcher replaces its 21 placeholder Net rows and its credential Env per run.
PLACE_CLIENT_GRANTS = ("Stdin", "Stdout", "Stderr", "Clock", "Random", "Tasks",
                       "Net=" + ";".join(["Connect 192.0.2.1/32 1-1"] * 21), "Env=HIRSEL_PLACE_CREDENTIAL")
PLACE_CLIENT_BUILD = ("build", "place-client", "--locked", "--entry", "local/place_client@1/main/main",
                      "--set", "build.root_limit=536870912",
                      *(w for g in PLACE_CLIENT_GRANTS for w in ("--grant", g)))


def _place_client_extra(arm64_shell: Path | None = None) -> list[bytes]:
    shell = [] if arm64_shell is None else [_read_regular_nofollow(arm64_shell, max_bytes=64 << 20)]
    return ["\0".join(PLACE_CLIENT_BUILD).encode(), *shell]


def _cached_place_client(key: str) -> bytes | None:
    cached = cache_root() / "place-client" / key
    if not cached.is_file() or cached.is_symlink():
        return None
    data = _read_regular_nofollow(cached, max_bytes=256 << 20)
    return data if data[:4] == b"\x7fELF" else None


def build_place_client(cli: Path, root: Path = ROOT, *, arm64_shell: Path | None = None) -> bytes:
    """The Linux Place client that `hirsel call` and `hirsel mcp` launch, built with `cli` or from the user cache.

    It runs on x86-64, or on ARM64 when linked with `arm64_shell`."""
    key = _kit_image_key(PLACE_CLIENT, cli, root, PLACE_CLIENT_TREES, *_place_client_extra(arm64_shell))
    if (data := _cached_place_client(key)) is not None:
        return data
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
        run(ws, [str(cli), *PLACE_CLIENT_BUILD, *runtime, "--package-store", store, "-o", "place-client.elf"])
        data = _read_regular_nofollow(ws / "place-client.elf", max_bytes=256 << 20)
    cached = cache_root() / "place-client" / key
    cached.parent.mkdir(parents=True, exist_ok=True)
    atomic_write_bytes(cached, data, mode=0o400)
    return data


def _host_images_extra() -> list[bytes]:
    return [" ".join(HOST_IMAGES).encode(), os.environ.get("HIRSEL_EDGE_UDP_PEERS", "").encode()]


def build_host_images(cli: Path, out: Path, root: Path = ROOT) -> Path:
    """The Linux x86-64 HOST_IMAGES that `hirsel dev`, `host`, `store` and `test` start, built below `out`
    with the kit of `cli` or from the user cache. Return their directory."""
    key = _kit_image_key(HOST_IMAGE_KIND, cli, root, HOST_IMAGE_TREES, *_host_images_extra())
    cached = cache_root() / "host-images" / key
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


def build_variant_shell(cli: Path, root: Path, variant: str) -> bytes:
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=f".{variant}-shell-") as work:
        runtime = _runtime_driver(root, cli, Path(work))
        proc = subprocess.run([*runtime, "direct", "runtime", str(Path(work) / "runtime-tools/rt-build"),
                               work, str(cli), "x86_64", f"--{variant}"], cwd=root,
                              env=dict(os.environ, HIRSEL=str(cli)), capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"{variant} shell build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "sim.shell", max_bytes=64 << 20)


def _variant_shell(kit: Path, variant: str) -> bytes:
    data = _read_regular_nofollow(kit / f"toolchain/{variant}-shell", max_bytes=64 << 20)
    record = json.loads(_read_regular_nofollow(kit / "record.json"))
    if record.get(f"{variant}_shell_digest") != sha256_bytes(data):
        raise Refused(f"{kit} {variant}-shell digest mismatch")
    return data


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


def build_confine_launcher(cli: Path, root: Path = ROOT) -> bytes:
    """Link the optional Linux x86-64 launcher that isolates one Exec helper with `cli`."""
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".confine-launcher-") as work:
        runtime = _runtime_driver(root, cli, Path(work))
        proc = subprocess.run([*runtime, "confine-launcher", "runtime", str(Path(work) / "runtime-tools/rt-build"),
                               work, ""], cwd=root, env=dict(os.environ, HIRSEL=str(cli)),
                              capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"isolating launcher build failed: {proc.stderr.strip()}")
        return _read_regular_nofollow(Path(work) / "linux-x86_64/hirsel-confine", max_bytes=64 << 20)


# Every source a staged launcher, Tasks, Exec, recording, memory, observing or profiler shell and the Exec helper
# are linked from, and the core packages those sources import.
# A kit's shells are current only for the fingerprint of these trees and the compiler that built their linker.
SHELL_TREES = ("runtime", "compiler/hirsel-runtime-build", "compiler/hirsel-macho-input",
               "compiler/hirsel-source", "tools/prof", "core")
SHELL_INPUTS = "shell.inputs.json"

# The serving helpers a staged kit pins, and every source they are built from. A release pins them all.
HOST_IMAGE_KIND = b"hirsel.host.images.v2"
HOST_IMAGES = ("host-run", "pack-worker", "pack-check", "assembly-worker", "packed-place", "platform_main", "fleet_ask", "store_desk", "places_harness",
               "code_publish")
HOST_IMAGE_TREES = ("runtime", "core", "compiler/hirsel-runtime-build", "tools/toolchain-dist",
                    "compiler/hirsel-compiler", "compiler/hirsel-packed-place", "compiler/hirsel-guest-eval",
                    "compiler/hirsel-unicode-text",
                    "tools/self-hosting/build_helpers.sh", "tools/pack-host", "compiler/hirsel-code-admission",
                    "compiler/hirsel-read-source", "compiler/hirsel-source", "compiler/hirsel-native-archive")


def shell_inputs_fingerprint(root: Path = ROOT) -> str:
    return _tree_fingerprint(root, SHELL_TREES)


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


def _tree_fingerprint(root: Path, trees: tuple[str, ...]) -> str:
    h = hashlib.sha256(b"hirsel.shell.inputs.v2\0")
    for rel, data in _tree_files(root, trees):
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


def _shell_record(inputs: str, compiler: str, launcher_shell: bytes, tasks_shell: bytes,
                  exec_runtime: tuple[bytes, bytes] | None, prof_shell: bytes | None,
                  recording_shell: bytes | None = None, memory_shell: bytes | None = None,
                  observing_shell: bytes | None = None) -> dict:
    record = {"inputs": inputs, "compiler": compiler, "launcher_shell_digest": sha256_bytes(launcher_shell),
              "tasks_shell_digest": sha256_bytes(tasks_shell)}
    if exec_runtime is not None:
        record["exec_shell_digest"] = sha256_bytes(exec_runtime[0])
        record["exec_helper_digest"] = sha256_bytes(exec_runtime[1])
    if prof_shell is not None:
        record["prof_shell_digest"] = sha256_bytes(prof_shell)
    if recording_shell is not None:
        record["recording_shell_digest"] = sha256_bytes(recording_shell)
    if memory_shell is not None:
        record["memory_shell_digest"] = sha256_bytes(memory_shell)
    if observing_shell is not None:
        record["observing_shell_digest"] = sha256_bytes(observing_shell)
    return record


Shells = tuple[bytes, bytes, tuple[bytes, bytes] | None, bytes, bytes, bytes, bytes]


def _linked_shells(dest: Path, inputs: str, compiler: str) -> Shells | None:
    """The launcher, Tasks, Exec, recording, memory, observing and profiler shells `dest` records as linked from `inputs` with `compiler`."""
    recorded = _recorded_shell_inputs(dest)
    if recorded is None or recorded.get("inputs") != inputs or recorded.get("compiler") != compiler:
        return None
    try:
        launcher = _read_regular_nofollow(dest / "toolchain/launcher-shell", max_bytes=64 << 20)
        tasks = _read_regular_nofollow(dest / "toolchain/tasks-shell", max_bytes=64 << 20)
        exec_runtime = _staged_exec_runtime(dest)
        recording = _variant_shell(dest, "recording")
        memory = _variant_shell(dest, "memory")
        observing = _variant_shell(dest, "observing")
        prof = _profiler_shell(_read_regular_nofollow(dest / "toolchain/libexec/hirsel/prof", max_bytes=64 << 20))
    except Refused:
        return None
    shells = launcher, tasks, exec_runtime, prof, recording, memory, observing
    if prof is None or _shell_record(inputs, compiler, *shells) != recorded:
        return None
    return shells


def link_shells(cli: Path, root: Path = ROOT) -> Shells:
    """The launcher, Tasks, Exec, recording, memory, observing and profiler shells of this checkout, linked with `cli` side by side.

    `cli` compiles the linker that makes them, so a fault in its compiler can reach their bytes."""
    with ThreadPoolExecutor(4) as pool:
        launcher, direct, prof = (pool.submit(build, cli, root) for build in (
            build_launcher_shell, build_direct_shells, build_prof_shell))
        recording = pool.submit(build_variant_shell, cli, root, "recording")
        memory = pool.submit(build_variant_shell, cli, root, "memory")
        observing = pool.submit(build_variant_shell, cli, root, "profile")
        return (launcher.result(), *direct.result(), prof.result(), recording.result(), memory.result(),
                observing.result())


def _checkout_compiler(seed: Path, root: Path) -> str | None:
    """The digest of the compiler `seed` makes of this checkout, or None when it cannot make it."""
    boot = subprocess.run([str(seed), "self-host", "bootstrap-driver"], cwd=root, capture_output=True, text=True)
    return None if boot.returncode else json.loads(boot.stdout)["digest"]


def _cached_images(compiler: str, root: Path, shells: Shells, work: Path) -> dict:
    """The Place client and HOST_IMAGES the user cache holds for `compiler` and `shells`, or nothing."""
    pins = (compiler, *shells[:2], root)
    client = _cached_place_client(_image_key(PLACE_CLIENT, *pins, PLACE_CLIENT_TREES, *_place_client_extra()))
    images = cache_root() / "host-images" / _image_key(HOST_IMAGE_KIND, *pins, HOST_IMAGE_TREES, *_host_images_extra())
    if client is None or not images.is_dir() or images.is_symlink():
        return {}
    return {"place_client": client, "serving_helpers": Path(shutil.copytree(images, work / "cached"))}


def stage_shell_kit(dest: Path, *, root: Path = ROOT, seed: Path, reuse: Path | None = None,
                    remote_client: bytes | None = None) -> None:
    """Stage `dest` with `seed`, then restage it through its own CLI, so its bytes depend on this checkout alone.

    On Linux x86-64 the first stage already carries this checkout's shells when the `seed`, `dest` or `reuse`
    kit records them as linked from these sources with this checkout's compiler. When the user cache holds the
    Place client and HOST_IMAGES of this compiler it carries them too, and the restage finds every component
    cached. Otherwise the staged CLI builds them before the restage pins them. It also links any missing shells:
    the seed's compiler may have a fault that this checkout's does not.
    Other hosts link the Tasks shell and keep the seed's launcher."""
    inputs = shell_inputs_fingerprint(root)
    cli = dest / "hirsel"
    if sys.platform != "linux" or platform.machine() != "x86_64":
        _stage_from_seed(dest, root=root, seed=seed)
        (dest / SHELL_INPUTS).unlink(missing_ok=True)
        tasks = build_tasks_shell(cli, root)
        stage_hirsel(dest, root=root, tasks_shell=tasks, seed=cli)
        launcher = _read_regular_nofollow(dest / "toolchain/launcher-shell", max_bytes=64 << 20)
        record = _shell_record(inputs, _compiler_digest(cli), launcher, tasks, None, None)
        atomic_write_bytes(dest / SHELL_INPUTS, canonical_json(record), mode=0o400)
        return

    def pins(shells: Shells) -> dict:
        launcher, tasks, exec_runtime, prof, *_ = shells
        return {"launcher_shell": launcher, "tasks_shell": tasks, "exec_runtime": exec_runtime,
                "prof_shell": prof, "remote_client": remote_client}

    # Read before staging: a stage without --exec-shell removes the staged Exec shell.
    compiler = _checkout_compiler(seed, root)
    shells = None if compiler is None else next(
        filter(None, (_linked_shells(kit, inputs, compiler) for kit in (dest, seed.parent, reuse) if kit)), None)
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix=".host-images-") as held:
        work = Path(held)
        if shells is not None:
            try:
                _stage_from_seed(dest, root=root, seed=seed, **pins(shells),
                                 **_cached_images(compiler, root, shells, work))
            except Refused as exc:
                if "invalid --tasks-shell: standalone.read_shell refused" not in str(exc):
                    raise
                shells = None
        if shells is None:
            (dest / SHELL_INPUTS).unlink(missing_ok=True)
            (dest / "toolchain/tasks-shell").unlink(missing_ok=True)
            _drop_exec_runtime(dest)
            _stage_from_seed(dest, root=root, seed=seed)
            shells = link_shells(cli, root)
            # The seed has the rest of this stage cached. The new CLI would do it all before the images can start.
            try:
                _stage_from_seed(dest, root=root, seed=seed, **pins(shells))
            except Refused:
                stage_hirsel(dest, root=root, seed=cli, **pins(shells))
        with ThreadPoolExecutor(3) as pool:
            client = pool.submit(build_place_client, cli, root)
            images = pool.submit(build_host_images, cli, work, root)
            confine = pool.submit(build_confine_launcher, cli, root)
            built = {"place_client": client.result(), "serving_helpers": images.result()}
        stage_hirsel(dest, root=root, seed=cli, recording_shell=shells[4], memory_shell=shells[5],
                     observing_shell=shells[6], **pins(shells), **built)
        atomic_write_bytes(dest / "toolchain/libexec/hirsel/hirsel-confine", confine.result(), mode=0o500)
    record = _shell_record(inputs, _compiler_digest(cli), *shells)
    atomic_write_bytes(dest / SHELL_INPUTS, canonical_json(record), mode=0o400)


# Every tree a staged kit is built from, and the tools that stage it.
KIT_TREES = ("compiler", "config/schema", "core", "docs", "proofs/checked-ir", "proofs/gate/check", "runtime",
             "tools/compiler-cycle", "tools/compiler_cycle", "tools/distribution", "tools/lib/atomic.py",
             "tools/lib/hashutil.py", "tools/native-toolchain", "tools/prof", "tools/sdk-bindings", "tools/sdk-compute",
             "tools/sdk-dist", "tools/self-hosting", "tools/pack-host", "tools/toolchain-dist")


def kit_key(compiler: str, root: Path = ROOT, remote_client: bytes | None = None) -> str | None:
    """Names the kit a seed's `compiler` stages from the committed KIT_TREES, or None when the checkout edits them."""
    def git(*argv: str) -> bytes:
        return subprocess.run(["git", *argv, "--", *KIT_TREES], cwd=root, capture_output=True, check=True).stdout

    if git("status", "--porcelain"):
        return None
    h = hashlib.sha256(b"hirsel.kit.v2\0")
    for field in (compiler.encode(), git("ls-tree", "-z", "HEAD"), sha256_bytes(remote_client or b"").encode(),
                  os.environ.get("HIRSEL_EDGE_UDP_PEERS", "").encode()):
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
    if sys.platform == "linux" and platform.machine() == "x86_64":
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


def stamp(images: Path, image: Path, tag: str | None, commit: str | None = None, *, darwin: bool) -> None:
    """Write the release `tag`, the source `commit` or both into the version slot of `image`."""
    if image.is_symlink() or not image.is_file():
        raise ValueError(f"expected a regular image at {image}")
    words = ["stamp-commit"] if tag is None else ["stamp", tag]
    # Keep hard-linked inputs untouched, even if signing fails.
    with tempfile.TemporaryDirectory(prefix=".release-version-", dir=image.parent) as raw:
        # The stamping tool reads the image it is to stamp as ./hirsel.
        shutil.copyfile(image, Path(raw) / "hirsel")
        copy = Path(raw) / "stamped"
        with copy.open("xb") as output:
            subprocess.run([images, *words, *([commit] if commit else [])], cwd=raw, stdout=output, check=True)
        shutil.copystat(image, copy)
        if darwin:
            subprocess.run(["/usr/bin/codesign", "--force", "--sign", "-", "--timestamp=none",
                            "--identifier", image.name, copy], check=True)
            subprocess.run(["/usr/bin/codesign", "--verify", "--strict", copy], check=True)
        copy.replace(image)


def _name_commit(kit: Path, commit: str, work: Path) -> None:
    """Record the source commit of `kit` in its compiler, its `revision` file and the digest in record.json."""
    image, record = kit / "hirsel", kit / "record.json"
    before = sha256_bytes(image.read_bytes())
    stamp(release_images(work, image), image, None, commit, darwin=sys.platform == "darwin")
    named = _read_regular_nofollow(record).replace(before.encode(), sha256_bytes(image.read_bytes()).encode())
    atomic_write_bytes(record, named, mode=0o400)
    atomic_write_bytes(kit / "revision", f"{commit}\n".encode(), mode=0o400)


def stage_kit(out: Path, *, remote_client: Path | None = None, root: Path = ROOT, seed: Path | None = None) -> Path:
    """Put this checkout's kit at `out`: the one published for its commit and seed, else staged here and published.

    `out` may hold an earlier kit, which it replaces. A checkout that edits KIT_TREES only stages."""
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
        if key is not None:
            # A published kit serves every commit with its key, so only the copy here names this one.
            _name_commit(kit, commit, work)
            if (kit / KIT_INPUTS).exists():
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
                 exec_runtime=exec_runtime, prof_shell=prof, recording_shell=_variant_shell(kit, "recording"),
                 memory_shell=_variant_shell(kit, "memory"),
                 observing_shell=_variant_shell(kit, "observing"),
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
        client.write_bytes(build_place_client(kit / "hirsel", root, arm64_shell=shells / "sim.shell"))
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


def _stage_from_seed(dest: Path, *, root: Path, seed: Path, **pins) -> None:
    project = (seed.parent / "core-packages/git_core-1.hpkg").is_file()
    if not project:
        try:
            stage_hirsel(dest, root=root, seed=seed, **pins)
            return
        except Refused:
            # A seed can read the store but still carry earlier toolchain pins.
            if not (seed.parent / "revision").is_file():
                if not pins:
                    raise
                # It may not take every pin. The bare kit it stages does.
                stage_hirsel(dest, root=root, seed=seed)
                stage_hirsel(dest, root=root, seed=dest / "hirsel", **pins)
                return
    (root / "target").mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=root / "target", prefix="reader-") as work:
        reader = Path(work) / "kit"
        proc = subprocess.run(["bash", "tools/self-hosting/bootstrap_zero_rust.sh", "--reader",
                               str(seed.resolve()), str(reader.resolve()), *(["--project"] if project else [])],
                              cwd=root, capture_output=True, text=True)
        if proc.returncode:
            raise Refused(f"bootstrap reader failed ({proc.returncode}): {proc.stderr.strip()}")
        # A reader from an older seed carries a launcher without the newest slot, and this checkout's beside it.
        newest = reader / "launcher-shell"
        if newest.is_file():
            pins.setdefault("launcher_shell", _read_regular_nofollow(newest, max_bytes=64 << 20))
        stage_hirsel(dest, root=root, seed=reader / "hirsel", **pins)
