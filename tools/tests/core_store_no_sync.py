#!/usr/bin/env python3
"""Cold and warm checks and an unchanged build issue no sync calls.

The driver's caches never sync. A torn or missing cache record or
pack row is a miss. Host admission syncs each received code object once,
followed by fsyncs of its kind directory and the code-store root. See "Durable
publication" in docs/spec/launch.md.

The syscall witness observes fsync, fdatasync, syncfs, sync and sync_file_range
in the compiler, the installed launcher and their descendants. This law uses
the readiness reactor and refuses a trace if asynchronous I/O was enabled.
"""

import argparse
import errno
import json
import os
import shlex
import signal
import socketserver
import stat
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from pathlib import Path
from concurrent.futures import Future
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools'))
sys.path.insert(0, str(ROOT / 'core/tools'))
from operator_fixture import deploy_fixture, pin_host, submit_fixture
from scratch_xdg import scratch_xdg
from loopback_peer import log_stray, owned_by

class SyncCall(NamedTuple):
    operation: str
    result: int
    kind: str
    identity: tuple[int, int]
    path: Path | None


def syncs(args, witness, log, **extra):
    """Run the traced process tree and require a complete kernel observation."""
    pidfile = log.with_suffix(".pid")
    pidfile.unlink(missing_ok=True)
    run = subprocess.run([witness, log, pidfile, *args], capture_output=True,
                         text=True, env=dict(os.environ, **extra), check=False)
    return run, read_syncs(log, run.stderr)


def read_syncs(log, diagnostic=""):
    records = log.read_bytes().split(b"\0") if log.exists() else []
    if records[-2:] != [b"complete", b""]:
        raise ValueError(f"incomplete Store sync trace {log}\n{diagnostic}")
    calls = []
    for record in records[:-2]:
        operation, result, kind, device, inode, path = record.split(b" ", 5)
        calls.append(SyncCall(operation.decode(), int(result), kind.decode(),
                              (int(device), int(inode)),
                              Path(os.fsdecode(path)) if path else None))
    return calls


def tree(root, allowed=()):
    """Snapshot entries without following symlinks or reading allowed outputs."""
    entries = {}
    for path in root.iterdir():
        if path in allowed:
            continue
        info = path.lstat()
        identity = (info.st_mode, info.st_ino)
        if stat.S_ISDIR(info.st_mode):
            entries[path] = identity
            entries.update(tree(path, allowed))
        else:
            content = (os.readlink(path) if stat.S_ISLNK(info.st_mode)
                       else path.read_bytes() if stat.S_ISREG(info.st_mode) else None)
            entries[path] = (*identity, info.st_mtime_ns, info.st_ctime_ns, content)
    return entries


def store_lock(root):
    """The identity lock of the store at `root`, part of that store: `<parent>/<name>.lock`, beside
    the root because `cache clean` renames the root (collect.rs `hold`)."""
    return root.with_name(root.name + ".lock")


def changed_paths(before, after):
    return {path for path in before.keys() | after.keys() if before.get(path) != after.get(path)}


class StoreNoSync(unittest.TestCase):
    def setUp(self):
        self.compiler = str(Path(os.environ["HIRSEL_SYNC_COMPILER"]).resolve())

    def test_cli_footprint(self):
        with tempfile.TemporaryDirectory(prefix="hirsel-footprint-") as scratch:
            root = Path(scratch).resolve()
            work = root / "work"
            source = work / "source"
            source.mkdir(parents=True)
            main = source / "main.hirsel"
            main.write_text("pub fn main() -> Result[(), Exit] {\n    Ok(())\n}\n")
            dirty = source / "needs_formatting.hirsel"
            dirty.write_text("fn helper( ) { }\n")
            (work / "outside.hirsel").write_text("fn outside( ) { }\n")
            (source / "notes.txt").write_text("keep this file\n")
            home, xdg, tmp = (root / name for name in ("home", "xdg", "tmp"))
            for directory in (home, xdg / "hirsel", tmp):
                directory.mkdir(parents=True)
            env = dict(os.environ, HOME=str(home), XDG_CACHE_HOME=str(xdg), TMPDIR=str(tmp))

            def cli(*args):
                return subprocess.run([self.compiler, *args], cwd=work, env=env,
                                      capture_output=True, text=True)

            with self.subTest(command="check"):
                store = work / "check-store"
                metrics = work / "metrics.json"
                cache = xdg / "hirsel/core-packages"
                stores = (store, xdg / "hirsel/store")
                allowed = (*stores, *map(store_lock, stores), metrics, cache)
                before = tree(root, allowed)
                checked = cli("check", source, "--libraries", ROOT / "core",
                              "--core-product", cache, "--store", store,
                              "--metrics", metrics)
                self.assertEqual(checked.returncode, 0, checked.stdout + checked.stderr)
                self.assertTrue(store.is_dir() and metrics.is_file())
                self.assertEqual(changed_paths(before, tree(root, allowed)), set())

            with self.subTest(command="fmt --check"):
                before = tree(root)
                checked = cli("fmt", "--check", source)
                self.assertEqual((checked.returncode, checked.stderr), (1, ""))
                self.assertEqual(changed_paths(before, tree(root)), set())

            with self.subTest(command="fmt"):
                before = tree(root)
                formatted = cli("fmt", source)
                self.assertEqual((formatted.returncode, formatted.stderr), (0, ""))
                reported = [Path(line) for line in formatted.stdout.splitlines()]
                self.assertEqual(reported, [dirty])
                self.assertEqual(changed_paths(before, tree(root)), set(reported))
                self.assertEqual(dirty.read_text(), "fn helper() {}\n")

    def test_recipe_and_replay_after_removing_inputs(self):
        cc = (Path(os.environ["LLVM_SYS_231_PREFIX"]) / "bin/clang").resolve()
        archive = (Path(os.environ["HIRSEL_CORE_RT_DEFAULT_ARCHIVES"]).resolve()
                   / "x86_64-unknown-linux-gnu/libhirsel_core_rt.a")
        recording = Path(os.environ["HIRSEL_CORE_RT_RECORD_ARCHIVE"]).resolve()
        with tempfile.TemporaryDirectory(prefix="hirsel-offline-") as scratch:
            root = Path(scratch).resolve()
            work = root / "work"
            work.mkdir()
            tools = root / "tools"
            tools.mkdir()
            recipe_linker = tools / "plain-clang"
            recipe_linker.write_text(f'#!/bin/sh\nexec {shlex.quote(str(cc))} "$@"\n')
            recipe_linker.chmod(0o755)
            env = dict(os.environ, XDG_CACHE_HOME=str(root / "cache"))

            def cli(*args, on_start=None):
                command = [self.compiler, *args]
                with subprocess.Popen(command, cwd=work, env=env, text=True,
                                      stdout=subprocess.PIPE, stderr=subprocess.PIPE) as process:
                    if on_start is not None:
                        on_start(process.pid)
                    out, err = process.communicate()
                    return subprocess.CompletedProcess(command, process.returncode, out, err)

            with self.subTest(command="build --recipe"):
                app = work / "published"
                app.mkdir()
                (app / "main.hirsel").write_text(
                    "pub fn main() -> Result[(), Exit] { Error(Exit(status: 7)) }\n"
                )
                code = root / "code"
                published = cli("build", app, "--emit", "recipe", "--libraries", ROOT / "core", "--backend", "cranelift",
                                "--store", root / "publish-store", "--code-store", code)
                self.assertEqual(published.returncode, 0, published.stdout + published.stderr)
                recipe = published.stdout.strip()
                self.assertRegex(recipe, r"\A[0-9a-f]{64}\Z")
                app.rename(root / "moved")
                binary = root / "recipe-program"
                built = cli("build", "--recipe", recipe, "--code-store", code, "--cc", recipe_linker,
                            "--runtime", archive, "--store", root / "build-store", "-o", binary)
                self.assertEqual(built.returncode, 0, built.stdout + built.stderr)
                ran = subprocess.run([binary], cwd=work, capture_output=True, text=True)
                self.assertEqual((ran.returncode, ran.stdout, ran.stderr), (7, "", ""))

            with self.subTest(command="replay"):
                self.assert_offline_replay(root, cc, recording, cli)

    def assert_offline_replay(self, root, cc, recording, cli):
        # The recording gets its exit status from the peer. The tape observer
        # counts calls to replay's refuse-all provider.
        received = []
        client = Future()

        class Peer(socketserver.BaseRequestHandler):
            def handle(self):
                self.request.sendall(b"\x2a")
                received.append(self.client_address)

        class Server(socketserver.TCPServer):
            def verify_request(self, request, address):
                pid = client.result()
                if pid is not None and owned_by(pid, request, descendants=True):
                    return True
                log_stray(address)
                return False

        observer = root / "provider.o"
        subprocess.run([cc, "-c", ROOT / "crates/hirsel-driver-tests/tests/native_laws/tape_tls_observe.c",
                        "-I", ROOT / "crates/hirsel-core-rt/include", "-o", observer], check=True)
        linker = root / "tools/recording-clang"
        linker.write_text(
            f"#!/bin/sh\nexec {shlex.quote(str(cc))} \"$@\" {shlex.quote(str(observer))} "
            "-Wl,--wrap=hirsel_core_os_replay,--wrap=hirsel_core_host_io\n"
        )
        linker.chmod(0o755)
        app = root / "client"
        app.mkdir()
        tape = root / "run.tape"
        common = [app, "--libraries", ROOT / "core", "--backend", "cranelift",
                  "--cc", linker, "--runtime", recording]
        with Server(("127.0.0.1", 0), Peer) as server:
            port = server.server_address[1]
            (app / "main.hirsel").write_text(f"""pub fn main(n: Net, out: Stdout) -> Result[(), Exit] waits {{
    let peer = Addr(ip: V4(127, 0, 0, 1), port: {port}u16)
    let socket = result.unwrap(host.connect(n, peer, Never))
    let (reader, _) = net.split(take socket)
    let mut read = take reader
    let mut response: Bytes = list.with_capacity(1)
    if result.unwrap(host.recv_bounded(mut read, mut response, 1, Never)) != 1 {{
        return Error(Exit(status: 1))
    }}
    let status = response[0]
    let text = result.unwrap(string.from_utf8(take response))
    result.unwrap(stdout.write(out, text))
    Error(Exit(status: status))
}}
""")
            serve = threading.Thread(target=server.serve_forever)
            serve.start()
            try:
                recorded = cli("run", *common, "--store", root / "record-store",
                               "-o", root / "record-program", "--record", tape,
                               "--grant", f"Net=Connect 127.0.0.1/32 {port}-{port}",
                               "--grant", "Stdout", on_start=client.set_result)
            finally:
                if not client.done():
                    client.set_result(None)
                server.shutdown()
                serve.join()
        # `hirsel run` reports and returns the guest status.
        self.assertEqual((recorded.returncode, recorded.stdout, recorded.stderr),
                         (42, "*", "*hirsel: main returned an error, exit status 42\n"))
        self.assertEqual(len(received), 1)
        sealed = tape.read_bytes()
        # Offline replay opens the tape through the host's confined OS Dir provider.
        replayed = cli("tape", "replay", *common, "--store", root / "replay-store",
                       "-o", root / "replay-program", "--tape", tape)
        # Sealed exits 0 and guarantees the recorded outcome. The observer
        # also sees the replayed output while the CLI suppresses live Stdout.
        self.assertEqual((replayed.returncode, replayed.stdout, replayed.stderr),
                         (0, "", "*inner calls: 0\n"))
        self.assertEqual(tape.read_bytes(), sealed)

    def assert_publication_syncs(self, calls, root, *, staging=None):
        objects = {}
        pending_directories = {}
        # A kind directory exists once an object of that kind is published. A
        # recipe inlines its 1-member non-recursive groups and may carry bodies
        # with their annexes in a pack (`release_recipe.rs`, packed closure v10),
        # so a small release has no loose group or annex.
        for kind in ("bodies", "annexes", "groups", "recipes"):
            directory = root / kind
            if not directory.exists():
                continue
            files = list(directory.iterdir())
            self.assertTrue(files, f"no objects published in {directory}")
            pending_directories[directory] = set()
            for path in files:
                self.assertRegex(path.name, r"\A[0-9a-f]{64}\Z")
                self.assertTrue(path.is_file() and not path.is_symlink(), path)
                info = path.stat()
                identity = (info.st_dev, info.st_ino)
                self.assertNotIn(identity, objects, f"aliased code object {path}")
                objects[identity] = path

        published = set(objects.values())
        self.assertTrue(published, f"no objects published in {root}")
        pending_root = set()
        for call in calls:
            self.assertEqual((call.operation, call.result), ("fsync", 0), call)
            self.assertTrue(call.path and call.path.is_absolute(), call)
            if call.kind == "f":
                # The writer syncs the inode before installing its hash name.
                self.assertIn(call.identity, objects, f"unexpected file sync {call}")
                path = objects.pop(call.identity)
                in_staging = staging is not None and call.path.is_relative_to(staging)
                self.assertTrue(call.path.parent == path.parent or in_staging, call)
                pending_directories[path.parent].add(path)
            elif call.kind == "d" and call.path == root:
                self.assertTrue(
                    pending_root,
                    f"root sync without a preceding kind directory sync: {call}",
                )
                pending_root.clear()
            else:
                self.assertEqual(call.kind, "d", call)
                self.assertIn(
                    call.path, pending_directories, f"unexpected directory sync {call}"
                )
                pending = pending_directories[call.path]
                self.assertTrue(
                    pending,
                    f"kind directory sync without a preceding object sync: {call}",
                )
                pending_root.update(pending)
                pending.clear()

        self.assertFalse(
            objects, f"missing object file syncs: {list(objects.values())}"
        )
        pending = set().union(*pending_directories.values())
        self.assertFalse(pending, f"missing kind directory syncs: {sorted(pending)}")
        self.assertFalse(
            pending_root, f"missing code-store root syncs: {sorted(pending_root)}"
        )
        return published

    def test_check_and_build(self):
        cc = Path(os.environ["LLVM_SYS_231_PREFIX"]) / "bin/clang"
        archive = (
            Path(os.environ["HIRSEL_CORE_RT_DEFAULT_ARCHIVES"]).resolve()
            / "x86_64-unknown-linux-gnu/libhirsel_core_rt.a"
        )
        with tempfile.TemporaryDirectory(
            prefix="hirsel-no-sync-",
            dir=os.environ.get("HIRSEL_OPERATOR_TEST_ROOT"),
        ) as scratch:
            scratch = Path(scratch).resolve()
            witness = scratch / "store-sync-trace"
            subprocess.run(
                [cc, "-std=c17", "-Wall", "-Wextra", "-Werror", "-O2", "-o", witness,
                 ROOT / "tools/tests/fixtures/store_sync_trace.c"], check=True,
            )
            probe = scratch / "probe file"
            probe.touch()
            info = probe.stat()
            expected = SyncCall("fsync", 0, "f", (info.st_dev, info.st_ino), probe)
            run, calls = syncs(
                [sys.executable, "-c", "import os, sys; os.fsync(os.open(sys.argv[1], os.O_RDONLY))", probe],
                witness, scratch / "probe.log",
            )
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(calls, [expected])

            second = scratch / "second inode"
            second.touch()
            info = second.stat()
            # The workload forks and execs a child that uses the Linux x86_64
            # syscall directly, reuses the same fd, then syncs the closed fd.
            raw = """
import ctypes, errno, os, sys
syscall = ctypes.CDLL(None, use_errno=True).syscall
first = os.open(sys.argv[1], os.O_RDONLY)
assert syscall(74, first) == 0
os.close(first)
second = os.open(sys.argv[2], os.O_RDONLY)
assert second == first
assert syscall(74, second) == 0
os.close(second)
assert syscall(74, second) == -1 and ctypes.get_errno() == errno.EBADF
"""
            run, calls = syncs(
                [sys.executable, "-c", "import subprocess, sys; subprocess.run(sys.argv[1:], check=True)",
                 sys.executable, "-c", raw, probe, second], witness, scratch / "raw.log",
            )
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(calls, [expected,
                                     SyncCall("fsync", 0, "f", (info.st_dev, info.st_ino), second),
                                     SyncCall("fsync", -errno.EBADF, "?", (0, 0), None)])

            # The user's store key exists already. Its creation is synced once,
            # on first use, outside every cache (docs/spec/cli.md); a cold check
            # is a cold cache, not a first use.
            user_state = scratch / "state"
            (user_state / "hirsel").mkdir(mode=0o700, parents=True)
            (user_state / "hirsel/store.key").write_bytes(os.urandom(32))
            user = scratch_xdg(scratch / "cache", user_state)

            source = scratch / "source"
            source.mkdir()
            (source / "main.hirsel").write_text(
                "pub fn main() -> Result[(), Exit] { Error(Exit(status:7)) }\n"
            )
            check = [self.compiler, "check", source, "--store", scratch / "check-store"]
            for request in ("cold", "warm"):
                run, calls = syncs(check, witness, scratch / "check.log", **user)
                self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
                self.assertEqual(calls, [], f"{request} check")

            store = scratch / "build-store"
            code = scratch / "published-code"
            binary = scratch / "program"
            build_inputs = [
                self.compiler,
                "build",
                source,
                "--entry",
                "local/app@1/main/main",
                "--backend",
                "cranelift",
                "--store",
                store,
            ]
            build = [
                *build_inputs,
                "--runtime",
                archive,
                "--cc",
                cc,
                "-o",
                binary,
                "--json",
            ]
            run, calls = syncs(build, witness, scratch / "build.log", **user)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(calls, [], "cold build")
            recipe = bytes(json.loads(run.stdout)["result"]["native"]["recipe"]).hex()

            run, calls = syncs(build, witness, scratch / "build.log", **user)
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(calls, [], "unchanged build")
            self.assertEqual(subprocess.run([binary], check=False).returncode, 7)

            published = subprocess.run(
                [*build_inputs, "--emit", "recipe", "--code-store", code],
                capture_output=True, text=True, check=False, env=dict(os.environ, **user),
            )
            self.assertEqual(published.returncode, 0, published.stdout + published.stderr)
            self.assertEqual(published.stdout.strip(), recipe)

            replayed = scratch / "recipe-program"
            run = subprocess.run(
                [self.compiler, "build", "--recipe", recipe, "--code-store", code,
                 "--cc", cc, "--runtime", archive, "--store", scratch / "recipe-store",
                 "-o", replayed],
                capture_output=True, text=True, check=False, env=dict(os.environ, **user),
            )
            self.assertEqual(run.returncode, 0, run.stdout + run.stderr)
            self.assertEqual(subprocess.run([replayed], check=False).returncode, 7)

            # The installed host takes the first release through registration.
            installed = Path(os.environ["HIRSEL_TOOLCHAIN_BUNDLE"]).resolve() / "hirsel"
            state = scratch / "host"
            host_code = state / "code"
            operator = state / "operator.sock"
            host_log = scratch / "host.log"
            host_pidfile = scratch / "host.pid"
            network = scratch / "network.hcfg"
            network.write_text("host_v1.Network(udp: Some(UdpSettings(backend: Some(Epoll))))\n")
            env = dict(os.environ, **user, HIRSEL_NETWORK_SETTINGS=str(network))
            spec = scratch / "deploy-package"
            pin = scratch / "host.toml"
            binding = deploy_fixture(spec, "app", "127.0.0.1:0")
            command = [installed, "deploy", "--recipe", recipe, *binding, "--context", pin,
                       "--code-store", code, "--json", "--wait"]
            with tempfile.TemporaryFile(mode="w+") as output, subprocess.Popen(
                [witness, host_log, host_pidfile, installed, "dev", "launcher",
                 "--control", state / "launcher.sock", "--operator-listen", operator,
                 "--state", state, "--set", "host.max_places=1"],
                stdout=output, stderr=output, env=env,
            ) as host:
                host_fd = None
                failure = None
                try:
                    deadline = time.monotonic() + 120
                    while (not operator.is_socket() and host.poll() is None
                           and time.monotonic() < deadline):
                        time.sleep(0.025)
                    self.assertTrue(operator.is_socket(), "host did not open its operator socket")
                    host_pid = int(host_pidfile.read_text())
                    candidate = os.pidfd_open(host_pid)
                    try:
                        proc = Path("/proc") / str(host_pid)
                        self.assertEqual((proc / "comm").read_text().strip(), "hirsel")
                        self.assertIn(f"TracerPid:\t{host.pid}", (proc / "status").read_text().splitlines())
                    except BaseException:
                        os.close(candidate)
                        raise
                    host_fd = candidate
                    pin_host(state, pin)
                    # The release commits, and its start fails with main's status.
                    output_row = submit_fixture(command, exit=1)
                    self.assertEqual(output_row["outcome"]["kind"], "Failed")
                    self.assertEqual(output_row["result"]["phase"], "installed")
                    self.assertEqual(output_row["result"]["report"]["pause"],
                                     {"state": "start failed", "detail": "exit status 7"})
                except Exception as error:
                    failure = error
                finally:
                    if host_fd is not None:
                        try:
                            signal.pidfd_send_signal(host_fd, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                        finally:
                            os.close(host_fd)
                    elif host.poll() is None:
                        # Startup failed before the launcher could be identified.
                        # The tracer's EXITKILL stops its owned tree on this path.
                        host.kill()
                returncode = host.wait()
                output.seek(0)
                diagnostic = output.read()
            if failure is not None:
                failure.add_note(f"Store sync trace exit {returncode}\n{diagnostic}")
                raise failure
            calls = read_syncs(host_log, diagnostic)
            self.assertEqual(returncode, 128 + signal.SIGKILL, diagnostic)
            # The launcher also persists its envelope, assembly records, images
            # and catalog. The tracer can see descriptors even when a helper
            # lacks /proc. Retain all calls on code-store paths and every unnamed
            # call on the code store's device.
            code_device = host_code.stat().st_dev
            publication = [
                call
                for call in calls
                if not (
                    call.operation in ("fsync", "fdatasync")
                    and call.result == 0
                    and (
                        not call.path.is_relative_to(host_code)
                        if call.path and call.path.is_absolute()
                        else call.identity[0] != code_device
                    )
                )
            ]
            received = self.assert_publication_syncs(
                publication, host_code, staging=host_code / "staging"
            )
            self.assertIn(
                Path("recipes") / recipe,
                {path.relative_to(host_code) for path in received},
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--test-threads", type=int, choices=[1], default=1)
    parser.add_argument("tests", nargs="*")
    args = parser.parse_args()
    unittest.main(argv=[__file__, *args.tests], verbosity=2)
