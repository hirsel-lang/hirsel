"""End-to-end candidate CLI check for the six Direct `dev-control` commands.

Stages `libexec/hirsel/dev-control` into an authentic S5 managed generation
via `tools/toolchain-dist/toolchain_programs.py` (`stage_direct_helper`, with
`HIRSEL_CACHE_DIR` pointing at a nonexistent path), then drives the real
candidate `hirsel` CLI through:
- generation inventory tamper and missing-helper refusals (before execution);
- all six commands (`dev link hold in|out|both`, `dev link open`, `dev link cut`,
  `dev stop`, `dev checkpoint NAME`, `dev restore NAME`) with explicit, default,
  and symlinked directories, JSON and text output;
- full refusal set (missing session, bad control inputs, invalid/file directories,
  group/world/symlink/file `.hirsel-dev`, wrong `(dev, ino)` socket, bounded reply,
  checkpoint refusal codes);
- real live `hirsel dev --link` process control (`dev link hold/open/cut`,
  `dev checkpoint` server refusal, and `dev stop`).

Usage:
    TMPDIR=/dev/shm/hirsel-9896 python3 -B tools/tests/dev_control_candidate.py --hirsel PATH
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))
sys.path.insert(0, str(ROOT / "tools/toolchain-dist"))

import cli_dev_control_laws as laws
from tools.compiler_cycle import session as producer
from tools.compiler_cycle.cache import NativeBuildCache, ensure_empty_shell
import toolchain_programs


def _write_json(path: Path, value: object, mode: int = 0o600) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, mode)
    with os.fdopen(fd, "wb") as handle:
        handle.write(json.dumps(value, separators=(",", ":")).encode("utf-8"))


def _compiler_version(hirsel: Path) -> str:
    out = subprocess.check_output([str(hirsel), "--version"], text=True).strip()
    parts = out.split()
    if len(parts) < 2 or parts[0] != "hirsel":
        raise SystemExit(f"unexpected --version output: {out!r}")
    return parts[1]


def stage_managed_generation(
    work: Path,
    hirsel_src: Path,
    driver_path: Path,
    driver_sha: str,
    shell_path: Path,
    shell_sha: str,
    descriptor: str,
) -> tuple[Path, Path, Path, Path, bytes]:
    target = "x86_64-unknown-linux-gnu"
    version = _compiler_version(hirsel_src)
    tag = f"v{version}"
    install_id = "12" * 16
    archive_digest = "ab" * 32
    owned = work / "standalone"
    state = owned / ".install"
    generation = owned / "toolchains" / tag / target / archive_digest
    for d in (
        owned,
        owned / "toolchains",
        owned / "toolchains" / tag,
        owned / "toolchains" / tag / target,
        generation,
        state,
        state / "inventories",
    ):
        d.mkdir(mode=0o700, exist_ok=True)
        d.chmod(0o700)

    installed = generation / "hirsel"
    shutil.copyfile(hirsel_src, installed)
    installed.chmod(0o700)
    hirsel_sha = hashlib.sha256(installed.read_bytes()).hexdigest()

    _write_json(
        generation / "hirsel-core-toolchain.json",
        {
            "version": 12,
            "platform": {},
            "prepared": {},
            "products": {},
            "runtimes": [],
            "exec_helpers": {},
            "links": {},
            "source_targets": [
                {"triple": "x86_64-unknown-linux-gnu", "os": "Linux", "arch": "X86_64", "layout": "form-le64-v1"},
                {"triple": "aarch64-unknown-linux-gnu", "os": "Linux", "arch": "Aarch64", "layout": "form-le64-v1"},
                {"triple": "aarch64-apple-darwin", "os": "Macos", "arch": "Aarch64", "layout": "form-le64-v1"},
                {"triple": "aarch64-apple-ios", "os": "Ios", "arch": "Aarch64", "layout": "form-le64-v1"},
                {"triple": "aarch64-apple-ios-sim", "os": "Ios", "arch": "Aarch64", "layout": "form-le64-v1"},
                {"triple": "wasm32-unknown-unknown", "os": "Freestanding", "arch": "Wasm32", "layout": "form-wasm32-v1"},
            ],
        },
        mode=0o644,
    )
    _write_json(state / "owner.json", {"v": 2, "install_id": install_id})
    key = hashlib.sha256(tag.encode("utf-8")).hexdigest()
    gen_path = state / f"generation-{key}.json"
    inv_path = state / "inventories" / f"{archive_digest}.json"
    _write_json(
        gen_path,
        {
            "tag": tag,
            "archive": archive_digest,
            "record": "32" * 32,
            "inventory": "34" * 32,
            "compiler_leases": True,
        },
    )
    lease = state / f"lease-{archive_digest}"
    fd = os.open(lease, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o400)
    os.close(fd)
    _write_json(
        generation / "hirsel-build.json",
        {"version": version, "commit": "1" * 40, "hirsel_sha256": hirsel_sha},
    )
    _write_json(
        generation / "install-receipt.json",
        {
            "v": 1,
            "product": "hirsel",
            "install_id": install_id,
            "method": "standalone",
            "installed_by": "install.sh",
            "version": version,
            "target": target,
            "archive_sha256": archive_digest,
            "prefix": str(owned),
            "path": {"policy": "no-modify", "status": "skipped"},
        },
    )

    helper_path = generation / "libexec/hirsel/dev-control"
    prev_cache = os.environ.get("HIRSEL_CACHE_DIR")
    os.environ["HIRSEL_CACHE_DIR"] = "/nonexistent-9896-candidate-no-cache"
    try:
        record = toolchain_programs.stage_direct_helper(
            "dev-control",
            target,
            ROOT,
            helper_path,
            driver=driver_path,
            driver_sha256=driver_sha,
            shell=shell_path,
            shell_sha256=shell_sha,
            descriptor=descriptor,
            inventory=inv_path,
            generation=gen_path,
        )
    finally:
        if prev_cache is None:
            os.environ.pop("HIRSEL_CACHE_DIR", None)
        else:
            os.environ["HIRSEL_CACHE_DIR"] = prev_cache

    print("staged dev-control", record["sha256"], record["bytes"], flush=True)
    return installed, helper_path, inv_path, gen_path, helper_path.read_bytes()


def run_cli(
    hirsel: Path,
    args: list[str],
    *,
    cwd: Path,
    xdg_runtime: Path,
) -> subprocess.CompletedProcess:
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(xdg_runtime.parent),
        "XDG_RUNTIME_DIR": str(xdg_runtime),
        "LC_ALL": "C",
    }
    return subprocess.run(
        [str(hirsel), *args],
        cwd=cwd,
        env=env,
        input=b"",
        capture_output=True,
        timeout=20,
    )


def check_stop_interruption(
    hirsel: Path,
    runtime_dir: Path,
    xdg_runtime: Path,
    leaf: str,
    project: Path,
    canonical: Path,
) -> None:
    sock_path = runtime_dir / leaf
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "XDG_RUNTIME_DIR": str(xdg_runtime),
        "HOME": str(xdg_runtime),
        "HIRSEL_CACHE_DIR": "/nonexistent-9896-candidate-no-cache",
    }

    for label, json_mode, send_pg in (
        ("direct-sigint-json", True, False),
        ("pg-sigint-json", True, True),
        ("direct-sigint-text", False, False),
    ):
        with laws.UnixServer(sock_path, lambda _req, _idx: b'{"session":"s-stuck","stopping":true}') as srv:
            argv = [str(hirsel), "dev", "stop", str(project)]
            if json_mode:
                argv.append("--json")
            proc = subprocess.Popen(
                argv,
                cwd=str(project.parent),
                env=env,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                start_new_session=True,
            )
            pgid = proc.pid
            deadline = time.monotonic() + 5.0
            while srv.count() < 3 and time.monotonic() < deadline:
                if proc.poll() is not None:
                    break
                time.sleep(0.02)
            assert srv.count() >= 3 and proc.poll() is None, (
                f"{label}: expected live stop polling before SIGINT (count={srv.count()}, rc={proc.poll()})"
            )
            if send_pg:
                os.killpg(pgid, signal.SIGINT)
            else:
                proc.send_signal(signal.SIGINT)
            out, err = proc.communicate(timeout=5)
            completed = subprocess.CompletedProcess(argv, proc.returncode, out, err)
            if json_mode:
                parsed = laws.assert_envelope_err(completed, "dev stop", 75, "interrupted", "blocked")
                assert "observer detached" in parsed["error"]["message"], parsed
                assert parsed.get("target") == {"kind": "dev", "directory": canonical.decode()}, parsed
            else:
                assert completed.returncode == 75, completed
                assert b"dev stop Blocked (effect none, exit 75)\n" in completed.stdout, completed
                assert b"hirsel: interrupted: observer detached\n" in completed.stderr, completed
            # Confirm no orphan helper stays alive in the process group or keeps polling.
            count_after = srv.count()
            time.sleep(0.35)
            assert srv.count() == count_after, (
                f"{label}: orphan helper continued polling after SIGINT ({count_after} -> {srv.count()})"
            )
            try:
                os.killpg(pgid, 0)
            except ProcessLookupError:
                pass
            else:
                os.killpg(pgid, signal.SIGKILL)
                raise AssertionError(f"{label}: orphan process survived in pgid {pgid}")
    print("[ok] dev stop SIGINT interruption (direct + pg, JSON + text) -> exit 75 blocked/interrupted, zero orphan", flush=True)


def check_live_dev_session(hirsel: Path, work: Path, xdg_runtime: Path) -> None:
    app = work / "live-app"
    app.mkdir(mode=0o700)
    (app / "hirsel.hcfg").write_text(
        'pkg_v1.Package(name: "local/live_app", version: "1.0.0", min_hirsel: "0.4.4", '
        'charge: ChargeV1, sources: [("main.hirsel", "main")], dependencies: [])\n',
        encoding="utf-8",
    )
    (app / "main.hirsel").write_text("broken syntax {\n", encoding="utf-8")

    st = app.stat()
    canonical = os.fsencode(app.resolve())
    sock_path = xdg_runtime / "hirsel" / laws.expected_socket_name(canonical, st.st_dev, st.st_ino)
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(work),
        "XDG_RUNTIME_DIR": str(xdg_runtime),
        "LC_ALL": "C",
    }
    dev_proc = subprocess.Popen(
        [str(hirsel), "dev", "--link", str(app)],
        cwd=work,
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        deadline = time.monotonic() + 15.0
        while time.monotonic() < deadline:
            if sock_path.exists():
                break
            if dev_proc.poll() is not None:
                out, err = dev_proc.communicate(timeout=5)
                raise SystemExit(f"hirsel dev exited early ({dev_proc.returncode}): {out!r} {err!r}")
            time.sleep(0.05)
        if not sock_path.exists():
            raise SystemExit(f"timed out waiting for live dev socket {sock_path}")

        for args, cmd in (
            (["dev", "link", "hold", "in", str(app), "--json"], "dev link hold"),
            (["dev", "link", "hold", "out", str(app), "--json"], "dev link hold"),
            (["dev", "link", "hold", "both", str(app), "--json"], "dev link hold"),
            (["dev", "link", "open", str(app), "--json"], "dev link open"),
            (["dev", "link", "cut", str(app), "--json"], "dev link cut"),
        ):
            res = run_cli(hirsel, args, cwd=work, xdg_runtime=xdg_runtime)
            laws.assert_envelope_ok(res, cmd, "Link")

        # Default directory (cwd == app)
        res_default = run_cli(hirsel, ["dev", "link", "open", "--json"], cwd=app, xdg_runtime=xdg_runtime)
        env_default = laws.assert_envelope_ok(res_default, "dev link open", "Link")
        assert env_default["target"]["directory"] == os.fsdecode(canonical), env_default

        # Real server checkpoint refusal (NotServing on broken app) & restore refusal (UnknownCheckpoint)
        res_ckpt = run_cli(hirsel, ["dev", "checkpoint", "snap1", str(app), "--json"], cwd=work, xdg_runtime=xdg_runtime)
        laws.assert_envelope_err(res_ckpt, "dev checkpoint", 75, "not_serving", "blocked")
        res_rst = run_cli(hirsel, ["dev", "restore", "missing", str(app), "--json"], cwd=work, xdg_runtime=xdg_runtime)
        laws.assert_envelope_err(res_rst, "dev restore", 1, "unknown_checkpoint", "negative")

        # Real dev stop shuts down the live hirsel dev session cleanly
        res_stop = run_cli(hirsel, ["dev", "stop", str(app), "--json"], cwd=work, xdg_runtime=xdg_runtime)
        laws.assert_envelope_ok(res_stop, "dev stop", "Stopped")
        dev_proc.wait(timeout=15)
        assert dev_proc.returncode == 0, f"hirsel dev exited {dev_proc.returncode} after dev stop"
    finally:
        if dev_proc.poll() is None:
            dev_proc.kill()
            dev_proc.wait(timeout=5)
    print("[ok] real live `hirsel dev --link` session: link hold/open/cut, checkpoint/restore refusals, dev stop", flush=True)


def check_six_cli_commands(
    hirsel: Path,
    runtime_dir: Path,
    xdg_runtime: Path,
    leaf: str,
    *,
    explicit_dir: Path | None,
    cwd: Path,
    label: str,
) -> None:
    sock_path = runtime_dir / leaf

    def run(words: list[str], *, json_mode: bool = True) -> subprocess.CompletedProcess:
        argv = [*words]
        if explicit_dir is not None:
            argv.append(str(explicit_dir))
        if json_mode:
            argv.append("--json")
        return run_cli(hirsel, argv, cwd=cwd, xdg_runtime=xdg_runtime)

    def link_handler(req: bytes, _idx: int) -> bytes:
        return json.dumps({"address": "127.0.0.1:41234", "state": req.decode()}).encode()

    with laws.UnixServer(sock_path, link_handler) as srv:
        for direction in ("in", "out", "both"):
            res = run(["dev", "link", "hold", direction])
            env = laws.assert_envelope_ok(res, "dev link hold", "Link")
            assert env["result"]["state"] == f"link hold {direction}", env
        laws.assert_envelope_ok(run(["dev", "link", "open"]), "dev link open", "Link")
        laws.assert_envelope_ok(run(["dev", "link", "cut"]), "dev link cut", "Link")
        res_txt = run(["dev", "link", "open"], json_mode=False)
        assert res_txt.returncode == 0 and res_txt.stderr == b"", res_txt
        assert res_txt.stdout.startswith(b"dev link open Link (effect committed, exit 0)\n"), res_txt.stdout
        assert srv.requests() == [
            (b"link hold in", True),
            (b"link hold out", True),
            (b"link hold both", True),
            (b"link open", True),
            (b"link cut", True),
            (b"link open", True),
        ], srv.requests()

    # Bad direction -> exit 2 (field=direction)
    laws.assert_envelope_err(run(["dev", "link", "hold", "side"]), "dev link hold", 2, "invalid_input", "invalid", field="direction")

    # Missing --link -> exit 75
    for payload in (b'{"address":null}', b'{}'):
        with laws.UnixServer(sock_path, lambda _req, _idx, p=payload: p):
            laws.assert_envelope_err(run(["dev", "link", "open"]), "dev link open", 75, "unavailable", "blocked")

    # dev stop polling loop
    stop_replies = [
        b'{"session":"s-42","stopping":true}',
        b'{"session":"s-42","stopping":true}',
        b'{"session":"s-43","stopping":false}',
    ]
    with laws.UnixServer(sock_path, lambda _req, idx: stop_replies[min(idx, len(stop_replies) - 1)]) as srv:
        env = laws.assert_envelope_ok(run(["dev", "stop"]), "dev stop", "Stopped")
        assert env["result"]["session"] == "s-42", env
        assert [r for r, eof in srv.requests() if eof] == [b"stop", b"status", b"status"], srv.requests()

    # dev checkpoint & restore
    def ckpt_handler(req: bytes, _idx: int) -> bytes:
        verb, name = req.decode().split(" ", 1)
        return json.dumps({"name": name, "verb": verb, "copied": "reflink", "ms": 1.25}).encode()

    with laws.UnixServer(sock_path, ckpt_handler) as srv:
        env_c = laws.assert_envelope_ok(run(["dev", "checkpoint", "snap1"]), "dev checkpoint", "Checkpointed")
        assert env_c["result"]["name"] == "snap1", env_c
        env_r = laws.assert_envelope_ok(run(["dev", "restore", "snap1"]), "dev restore", "Restored")
        assert env_r["result"]["name"] == "snap1", env_r
        res_txt = run(["dev", "restore", "snap1"], json_mode=False)
        assert res_txt.returncode == 0 and b"dev restore Restored (effect committed, exit 0)" in res_txt.stdout
        assert srv.requests() == [
            (b"checkpoint snap1", True),
            (b"restore snap1", True),
            (b"restore snap1", True),
        ], srv.requests()

    # Checkpoint refusal codes
    for wire_code, exit_code, env_code, exit_class in (
        ("UnknownCheckpoint", 1, "unknown_checkpoint", "negative"),
        ("InvalidName", 1, "invalid_name", "negative"),
        ("NoStore", 1, "no_store", "negative"),
        ("Busy", 75, "busy", "blocked"),
        ("Stopping", 75, "stopping", "blocked"),
        ("Pending", 75, "pending", "blocked"),
        ("NotServing", 75, "not_serving", "blocked"),
        ("Shared", 1, "failed", "negative"),
    ):
        payload = json.dumps({"refused": wire_code, "detail": f"detail {wire_code}"}).encode()
        with laws.UnixServer(sock_path, lambda _req, _idx, p=payload: p):
            laws.assert_envelope_err(run(["dev", "checkpoint", "snap1"]), "dev checkpoint", exit_code, env_code, exit_class)

    # Missing session
    laws.assert_envelope_err(run(["dev", "link", "open"]), "dev link open", 75, "unavailable", "blocked")
    print(f"[ok] {label}: all 6 commands + refusals (json & text)", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--hirsel", type=Path, required=True, help="path to built candidate hirsel binary")
    args = parser.parse_args()
    hirsel_src = args.hirsel.resolve(strict=True)

    shell_info = ensure_empty_shell(target="x86_64-unknown-linux-gnu")
    shell_path: Path = shell_info["shell"]
    receipt = shell_info["receipt"]
    shell_sha = receipt["image_sha256"]
    descriptor = receipt["descriptor_digest"]

    with tempfile.TemporaryDirectory(prefix="hirsel-dev-ctl-cand-") as tmp:
        work = Path(tmp).resolve()
        driver_path = work / "direct-driver"
        with NativeBuildCache.open() as cache:
            built_driver = producer.cached_driver(cache, ROOT / "compiler", driver_path)
        driver_sha = built_driver.digest

        hirsel, helper_path, _inv, _gen, helper_bytes = stage_managed_generation(
            work, hirsel_src, driver_path, driver_sha, shell_path, shell_sha, descriptor
        )

        xdg_runtime = work / "xdg-run"
        xdg_runtime.mkdir(mode=0o700)
        runtime_dir = xdg_runtime / "hirsel"
        runtime_dir.mkdir(mode=0o700)

        project = work / "project"
        project.mkdir(mode=0o700)
        alias = work / "project-alias"
        alias.symlink_to(project, target_is_directory=True)
        state = project / ".hirsel-dev"
        state.mkdir(mode=0o700)

        st = project.stat()
        canonical = os.fsencode(project.resolve())
        leaf = laws.expected_socket_name(canonical, st.st_dev, st.st_ino)
        sock_path = runtime_dir / leaf

        # 1. Tamper and missing helper refusals (S5 generation inventory) before execution
        with laws.UnixServer(sock_path, lambda _req, _idx: b'{"address":"127.0.0.1:11"}') as srv:
            helper_path.chmod(0o700)
            helper_path.write_bytes(helper_bytes + b"tamper")
            helper_path.chmod(0o555)
            res_tamper = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            env_tamper = laws.assert_envelope_err(res_tamper, "dev link open", 75, "unavailable", "blocked")
            assert "differs from its generation inventory" in env_tamper["error"]["message"], env_tamper

            helper_path.unlink()
            res_missing = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            env_missing = laws.assert_envelope_err(res_missing, "dev link open", 75, "unavailable", "blocked")
            assert "is missing from its generation" in env_missing["error"]["message"], env_missing
            assert srv.count() == 0, "tampered or missing helper must never run"

            helper_path.write_bytes(helper_bytes)
            helper_path.chmod(0o555)
        print("[ok] S5 generation inventory tamper & missing-helper refusals", flush=True)

        # 2. All 6 commands (default dir, explicit dir, symlink dir, JSON & text)
        check_six_cli_commands(hirsel, runtime_dir, xdg_runtime, leaf, explicit_dir=None, cwd=project, label="candidate-default-dir")
        check_six_cli_commands(hirsel, runtime_dir, xdg_runtime, leaf, explicit_dir=project, cwd=work, label="candidate-explicit-dir")
        check_six_cli_commands(hirsel, runtime_dir, xdg_runtime, leaf, explicit_dir=alias, cwd=work, label="candidate-alias-dir")

        # 3. Bad control inputs: missing operands, missing directory, regular-file directory
        for missing_args, cmd in (
            (["dev", "link", "hold", "--json"], "dev link hold"),
            (["dev", "checkpoint", "--json"], "dev checkpoint"),
            (["dev", "restore", "--json"], "dev restore"),
        ):
            res_miss = run_cli(hirsel, missing_args, cwd=project, xdg_runtime=xdg_runtime)
            laws.assert_envelope_err(res_miss, cmd, 2, "invalid_input", "invalid")
        res_nodir = run_cli(hirsel, ["dev", "link", "open", str(work / "missing-dir"), "--json"], cwd=work, xdg_runtime=xdg_runtime)
        laws.assert_envelope_err(res_nodir, "dev link open", 2, "invalid_input", "invalid", field="directory")
        regular_file = work / "not-a-dir"
        regular_file.write_bytes(b"plain")
        res_filedir = run_cli(hirsel, ["dev", "stop", str(regular_file), "--json"], cwd=work, xdg_runtime=xdg_runtime)
        laws.assert_envelope_err(res_filedir, "dev stop", 2, "invalid_input", "invalid", field="directory")
        print("[ok] bad control inputs (missing operands, missing/file directory) refused with exit 2", flush=True)

        # 4. Wrong peer UID (/run/dbus/system_bus_socket, uid 0 != caller euid)
        dbus = Path("/run/dbus/system_bus_socket")
        if dbus.is_socket():
            sock_path.symlink_to(dbus)
            try:
                res_uid = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
                laws.assert_envelope_err(res_uid, "dev link open", 1, "denied", "negative")
            finally:
                sock_path.unlink(missing_ok=True)
            print("[ok] wrong peer UID (/run/dbus/system_bus_socket) refused with exit 1 (denied)", flush=True)

        # 4. Owner-only `.hirsel-dev` mode/symlink/regular-file, bounded reply, wrong (dev, ino)
        with laws.UnixServer(sock_path, lambda _req, _idx: b'{"address":"127.0.0.1:11"}') as srv:
            for bad_mode in (0o750, 0o755, 0o701, 0o777):
                state.chmod(bad_mode)
                res = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
                laws.assert_envelope_err(res, "dev link open", 1, "denied", "negative")
            state.chmod(0o700)
            state.rmdir()
            state.symlink_to(runtime_dir, target_is_directory=True)
            res = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            assert res.returncode == 1, res
            state.unlink()
            state.write_bytes(b"file")
            res = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            assert res.returncode == 1, res
            state.unlink()
            assert srv.count() == 0, "refused .hirsel-dev must never dial"
            state.mkdir(mode=0o700)

        with laws.UnixServer(sock_path, lambda _req, _idx: b"{" + b"x" * laws.MESSAGE_BYTES):
            res = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            laws.assert_envelope_err(res, "dev link open", 1, "frame_too_large", "negative")

        wrong_leaf = laws.expected_socket_name(canonical, st.st_dev, st.st_ino + 1)
        with laws.UnixServer(runtime_dir / wrong_leaf, lambda _req, _idx: b'{"address":"127.0.0.1:11"}') as wrong_srv:
            res = run_cli(hirsel, ["dev", "link", "open", str(project), "--json"], cwd=work, xdg_runtime=xdg_runtime)
            laws.assert_envelope_err(res, "dev link open", 75, "unavailable", "blocked")
            assert wrong_srv.count() == 0
        print("[ok] .hirsel-dev owner/mode/kind, bounded reply, wrong (dev, ino) refusals via candidate CLI", flush=True)

        # 5. Synthetic live-session SIGINT interruption of `dev stop` (no orphan)
        check_stop_interruption(hirsel, runtime_dir, xdg_runtime, leaf, project, canonical)

        # 6. Real live `hirsel dev --link` session
        check_live_dev_session(hirsel, work, xdg_runtime)

    print("ALL CANDIDATE CLI DEV-CONTROL CHECKS PASSED", flush=True)


if __name__ == "__main__":
    main()
