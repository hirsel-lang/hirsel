#!/usr/bin/env python3
"""Run Hirsel package laws (codec, workspace, archives) against the CLI."""
import argparse
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "core/tools"))
from scratch_xdg import scratch_xdg  # noqa: E402

FIXTURE = ROOT / "tools/tests/fixtures/package-codec"
SEPARATOR = "\x1e"


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text)


def write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def frame_bytes(*blobs: bytes) -> bytes:
    return b"".join(struct.pack("<Q", len(b)) + b for b in blobs)


def frame_strs(*items: str) -> bytes:
    return frame_bytes(*(s.encode("utf-8") for s in items))


def package_entry_path(store: Path, root: str) -> Path:
    hex_digest = root.removeprefix("sha256:")
    return store / hex_digest[:2] / hex_digest[2:]


def run_checked(cmd, *, cwd=None, env=None, stdin=None) -> str:
    result = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, text=True, capture_output=True)
    if result.returncode != 0:
        raise AssertionError(f"{cmd} exited {result.returncode}\n{result.stdout}{result.stderr}")
    return result.stdout


def run_checked_bytes(cmd, *, cwd=None, env=None, stdin=None) -> bytes:
    result = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, capture_output=True)
    if result.returncode != 0:
        err = result.stderr.decode("utf-8", errors="replace")
        out = result.stdout.decode("utf-8", errors="replace")
        raise AssertionError(f"{cmd} exited {result.returncode}\n{out}{err}")
    return result.stdout


class CaseHost:
    """Minimal isolated host directory and CLI runner matching PackageLaw."""

    def __init__(self, root: Path, compiler: str, runtime: str, contained_flags: list[str],
                 libraries: str, base_env: dict[str, str]):
        self.root = root
        self.compiler = compiler
        self.runtime = runtime
        self.contained_flags = contained_flags
        self.libraries = libraries
        self.base_env = base_env
        (root / "packages").mkdir(parents=True, exist_ok=True)
        (root / "fixtures").mkdir(parents=True, exist_ok=True)

    def path(self, rel: str) -> Path:
        return self.root / rel

    def cli(self, *args: str, store: str = "packages", cwd: str = "",
            extra_env: dict[str, str] | None = None) -> subprocess.CompletedProcess:
        cmd = [self.compiler, *args, "--package-store", str(self.path(store))]
        sub = args[0]
        if sub in ("check", "test", "run", "build", "inspect"):
            if "--recipe" not in args and "--libraries" not in args:
                cmd += ["--libraries", self.libraries]
        if sub == "build":
            cmd += ["--code-store", str(self.path("code-store"))]
        if sub in ("run", "test", "build"):
            cmd += ["--runtime", self.runtime, *self.contained_flags]
        env = self.base_env | scratch_xdg(self.path("cache"), self.path("state"))
        if extra_env:
            env |= extra_env
        return subprocess.run(cmd, cwd=self.path(cwd), env=env, text=True, capture_output=True)

    def raw_cli(self, *args: str, cwd: str = "") -> subprocess.CompletedProcess:
        env = self.base_env | scratch_xdg(self.path("cache"), self.path("state"))
        return subprocess.run([self.compiler, *args], cwd=self.path(cwd), env=env, text=True, capture_output=True)

    def cli_pass(self, *args: str, store: str = "packages", cwd: str = "",
                 extra_env: dict[str, str] | None = None) -> str:
        res = self.cli(*args, store=store, cwd=cwd, extra_env=extra_env)
        if res.returncode != 0:
            raise AssertionError(f"{args} exited {res.returncode}\n{res.stdout}{res.stderr}")
        return res.stdout

    def cold(self, *args: str, jobs: str) -> subprocess.CompletedProcess:
        for name in ("code-store", "cache"):
            target = self.path(name)
            if target.exists():
                shutil.rmtree(target)
        return self.cli(*args, extra_env={"HIRSEL_JOBS": jobs})

    def assert_empty_store(self) -> None:
        entries = list(self.path("packages").iterdir())
        if entries:
            raise AssertionError(f"expected empty package store, found {entries}")


def run_codec_source(law, make_host) -> None:
    seeds = law("seeds").splitlines()
    if not seeds:
        raise AssertionError("law program emitted no seeds")
    for seed in seeds:
        host = make_host(f"codec-seed-{seed}")
        write(host.path("first/hirsel.hcfg"), law("manifest-first"))
        write(host.path("first/main.hirsel"), law("first", seed))
        first = host.cli_pass("run", "first", "--backend", "cranelift", "--grant", "Stdout")
        write(host.path("second/hirsel.hcfg"), law("manifest-second"))
        write(host.path("second/desk.hirsel"), law("desk"))
        write(host.path("second/main.hirsel"), law("second", stdin=first))
        second = host.cli_pass("run", "second", "--backend", "cranelift", "--grant", "Stdout")
        law("check-fingerprints", stdin=first + SEPARATOR + second)
        print(f"codec_source seed {seed}: PASS", flush=True)


def run_codec_projection(law, make_host) -> None:
    host = make_host("codec-projection")
    write(host.path("hirsel.hcfg"), law("manifest-workspace"))
    write(host.path("doc/hirsel.hcfg"), law("manifest-doc"))
    write(host.path("doc/doc.hirsel"), law("doc"))
    write(host.path("app/hirsel.hcfg"), law("manifest-app"))
    write(host.path("app/main.hirsel"), law("app"))
    host.cli_pass("run", "app", "--backend", "cranelift")
    write(host.path("app/main.hirsel"), law("app-bad"))
    bad = host.cli("check", "app")
    law("check-refusal", str(bad.returncode), stdin=bad.stderr)
    print("codec_projection: PASS", flush=True)


def setup_workspace_members(law, host: CaseHost, members: list[str]) -> None:
    write(host.path("ws/hirsel.hcfg"), law("ws-manifest", ",".join(members)))
    for idx, member in enumerate(members):
        write(host.path(f"ws/{member}/hirsel.hcfg"), law("ws-member-manifest", member))
        write(host.path(f"ws/{member}/main.hirsel"), law("ws-member-main", member, str(idx)))
    host.cli_pass("lock", "ws")


def run_workspace(law, law_bytes, make_host) -> None:
    os_name = "linux" if sys.platform.startswith("linux") else sys.platform

    # 1. workspace_members_build_the_bytes_each_builds_alone
    host = make_host("workspace-bytes")
    members = ["a", "b", "c"]
    setup_workspace_members(law, host, members)
    res = host.cold("build", "--workspace", "ws", jobs="4")
    if res.returncode != 0:
        raise AssertionError(f"workspace build failed: {res.returncode}\n{res.stdout}{res.stderr}")
    together = [host.path(f"ws/{m}/program").read_bytes() for m in members]
    for member, prev in zip(members, together):
        prog = host.path(f"ws/{member}/program")
        prog.unlink()
        alone_res = host.cold("build", f"ws/{member}", "-o", f"ws/{member}/program", jobs="1")
        if alone_res.returncode != 0:
            raise AssertionError(f"{member} build failed: {alone_res.returncode}\n{alone_res.stdout}{alone_res.stderr}")
        alone = prog.read_bytes()
        debug_entries = []
        if os_name == "linux":
            debug_dir = host.path(f"ws/{member}/.hirsel-debug")
            if not debug_dir.is_dir():
                raise AssertionError(f"{member}: missing .hirsel-debug directory")
            debug_entries = [p.name.encode("utf-8") for p in sorted(debug_dir.iterdir())]
        law_bytes("ws-check-image", member, os_name, stdin=frame_bytes(prev, alone, *debug_entries))
    print("workspace_members_build_the_bytes_each_builds_alone: PASS", flush=True)

    # 2. a_workspace_member_that_fails_check_fails_alone_and_the_rest_build
    host = make_host("workspace-fail")
    members = ["a", "bad", "c"]
    setup_workspace_members(law, host, members)
    ws_res = host.cold("build", "--workspace", "ws", jobs="4")
    items = [str(ws_res.returncode), ws_res.stdout, ws_res.stderr]
    for member in members:
        alone = host.cold("build", f"ws/{member}", "-o", f"ws/{member}/program", jobs="1")
        items.extend([str(alone.returncode), alone.stdout, alone.stderr])
    law_bytes("ws-check-fail", stdin=frame_strs(*items))
    print("a_workspace_member_that_fails_check_fails_alone_and_the_rest_build: PASS", flush=True)

    # 3. pack_checks_only_target_member_production_closure
    host = make_host("workspace-pack-closure")
    write(host.path("work/hirsel.hcfg"), law("ws-closure-file", "workspace"))
    for member in ("member_a", "member_b", "member_c", "member_d"):
        write(host.path(f"work/{member}/hirsel.hcfg"), law("ws-closure-file", f"{member}.hcfg"))
        write(host.path(f"work/{member}/{member}.hirsel"), law("ws-closure-file", f"{member}.hirsel"))
    host.cli_pass("lock", "work")
    if not host.path("work/hirsel.lock").is_file():
        raise AssertionError("work/hirsel.lock was not created")
    packed = host.cli_pass("pack", "work/member_a", "--locked", "--offline", "--output", "member_a.hpkg")
    prep = host.raw_cli("prepare-closure", "member_a.hpkg", "--output", "member_a.closure",
                        "--max-bytes", "65536", "--max-packages", "1")
    if prep.returncode != 0:
        raise AssertionError(f"prepare-closure failed: {prep.returncode}\n{prep.stdout}{prep.stderr}")
    inspected = host.cli_pass("inspect", "member_a.hpkg", "--interface", "--json")
    law_bytes(
        "ws-check-closure-ok",
        stdin=frame_bytes(
            packed.encode("utf-8"),
            inspected.encode("utf-8"),
            host.path("member_a.hpkg").read_bytes(),
            host.path("member_a.closure").read_bytes(),
        ),
    )
    for member in ("member_b", "member_c"):
        out_name = f"{member}.hpkg"
        res = host.cli("pack", f"work/{member}", "--locked", "--offline", "--output", out_name)
        law_bytes("ws-check-closure-refused", member, stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        if host.path(out_name).exists():
            raise AssertionError(f"{out_name} must not be written")
    print("pack_checks_only_target_member_production_closure: PASS", flush=True)


def run_archives(law, law_bytes, make_host) -> None:
    host = make_host("archives-l6")
    pkg_x, pkg_y, pkg_w = law("arch-file", "roots").splitlines()
    write(host.path("jx/hirsel.hcfg"), law("arch-file", "jx.hcfg"))
    write(host.path("jx/json.hirsel"), law("arch-file", "jx.hirsel"))
    write(host.path("jy/hirsel.hcfg"), law("arch-file", "jy.hcfg"))
    write(host.path("jy/json.hirsel"), law("arch-file", "jy.hirsel"))
    host.path("vendor").mkdir(parents=True, exist_ok=True)
    law("arch-check-pack", "jx", stdin=host.cli_pass("pack", "jx", "--output", "vendor/jx.hpkg", store="fixtures"))
    law("arch-check-pack", "jy", stdin=host.cli_pass("pack", "jy", "--output", "vendor/jy.hpkg", store="fixtures"))

    write(host.path("app/main.hirsel"), law("arch-file", "app.main"))
    write(host.path("app/hirsel.hcfg"), law("arch-file", "app.wrong.hcfg"))
    write_bytes(host.path("app/vendor/jy.hpkg"), host.path("vendor/jy.hpkg").read_bytes())
    res = host.cli("check", "app")
    law_bytes("arch-check-refusal", "wrong-pin", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    host.assert_empty_store()
    if host.path("app/hirsel.lock").exists():
        raise AssertionError("app/hirsel.lock must not exist after wrong-pin refusal")

    write(host.path("work/hirsel.hcfg"), law("arch-file", "work.hcfg"))
    write_bytes(host.path("work/vendor/jx.hpkg"), host.path("vendor/jx.hpkg").read_bytes())
    write(host.path("work/wrap/hirsel.hcfg"), law("arch-file", "wrap.hcfg"))
    write(host.path("work/wrap/wrap.hirsel"), law("arch-file", "wrap.hirsel"))
    law("arch-check-pack", "wrap",
        stdin=host.cli_pass("pack", "work/wrap", "--output", "app/vendor/wrap.hpkg", store="fixtures"))

    w = package_entry_path(host.path("fixtures"), pkg_w).read_bytes()
    x = package_entry_path(host.path("fixtures"), pkg_x).read_bytes()
    y = package_entry_path(host.path("fixtures"), pkg_y).read_bytes()
    correct = host.path("app/vendor/wrap.hpkg").read_bytes()
    write(host.path("app/hirsel.hcfg"), law("arch-file", "app.wrap.hcfg"))

    bundle_w = law_bytes("arch-bundle", "w", stdin=frame_bytes(w))
    bundle_wy = law_bytes("arch-bundle", "wy", stdin=frame_bytes(w, y))
    bundle_wxy = law_bytes("arch-bundle", "wxy", stdin=frame_bytes(w, x, y))
    bundle_wrong_kind = law_bytes("arch-bundle", "wrong-kind", stdin=frame_bytes(w, x))

    for payload, kind in ((bundle_wy, "missing-x"), (bundle_wxy, "extra-y")):
        write_bytes(host.path("app/vendor/wrap.hpkg"), payload)
        res = host.cli("check", "app")
        law_bytes("arch-check-refusal", kind, stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
        host.assert_empty_store()

    write_bytes(package_entry_path(host.path("packages"), pkg_x), x)
    write_bytes(host.path("app/vendor/wrap.hpkg"), bundle_w)
    res = host.cli("check", "app")
    law_bytes("arch-check-refusal", "missing-x", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    if len(list(host.path("packages").iterdir())) != 1:
        raise AssertionError("packages store count changed after refusal")
    if host.path("app/hirsel.lock").exists():
        raise AssertionError("app/hirsel.lock must not exist after missing-x refusal")

    for payload, kind in (
        (bundle_w, "contains-lacks"),
        (bundle_wxy, "contains-unbinds"),
        (bundle_wrong_kind, "contains-kind2"),
    ):
        write_bytes(host.path("app/vendor/wrap.hpkg"), payload)
        pack_res = host.cli("pack", "app", "--output", "bad.hpkg")
        law_bytes("arch-check-refusal", kind, stdin=frame_strs(str(pack_res.returncode), pack_res.stdout, pack_res.stderr))
        if host.path("bad.hpkg").exists():
            raise AssertionError("bad.hpkg must not exist after pack refusal")
        check_res = host.cli("check", "app")
        law_bytes("arch-check-refusal", kind, stdin=frame_strs(str(check_res.returncode), check_res.stdout, check_res.stderr))
        if host.path("app/hirsel.lock").exists():
            raise AssertionError("app/hirsel.lock must not exist after check refusal")

    raw = law_bytes("arch-bundle", "wx-ne", stdin=frame_bytes(w, x, correct))
    write_bytes(host.path("app/vendor/wrap.hpkg"), raw)
    host.cli_pass("check", "app")
    if len(list(host.path("packages").iterdir())) != 2:
        raise AssertionError("expected 2 entries in packages store")
    pkg_x_path = package_entry_path(host.path("packages"), pkg_x)
    pkg_x_path.unlink()
    host.cli_pass("check", "app")
    law_bytes("arch-check-bytes-eq", stdin=frame_bytes(pkg_x_path.read_bytes(), x))
    print("package_l6_archive_closure_and_atomic_refusal: PASS", flush=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--runtime", type=Path, default=os.environ.get("HIRSEL_CORE_RT_ARCHIVE"))
    parser.add_argument("--case", action="append", choices=["codec_source", "codec_projection", "workspace", "archives"])
    args = parser.parse_args()
    if args.runtime is None:
        parser.error("missing --runtime or HIRSEL_CORE_RT_ARCHIVE")
    compiler = str(args.compiler.resolve())
    runtime = str((args.runtime if args.runtime.is_absolute() else ROOT / args.runtime).resolve())
    contained = os.environ.get("HIRSEL_CORE_RT_CONTAINED_ARCHIVE")
    contained_flags = ["--contained-runtime", str((Path(contained) if Path(contained).is_absolute() else ROOT / contained).resolve())] if contained else []
    libraries = str((ROOT / "core").resolve())
    selected = args.case or ["codec_source", "codec_projection", "workspace", "archives"]

    with tempfile.TemporaryDirectory(prefix="hirsel-package-codec-") as tmp:
        work = Path(tmp)
        build_env = os.environ | scratch_xdg(work / "tool-cache", work / "tool-state")
        (work / "tool-packages").mkdir()
        tool = str(work / "package-codec")
        law_src = work / "law"
        shutil.copytree(FIXTURE, law_src)
        run_checked([
            compiler, "build", str(law_src), "--backend", "cranelift",
            "--package-store", str(work / "tool-packages"),
            "--code-store", str(work / "tool-code-store"),
            "--libraries", libraries, "--runtime", runtime, *contained_flags,
            "-o", tool,
        ], cwd=ROOT, env=build_env)

        def law(*law_args: str, stdin: str | None = None) -> str:
            return run_checked([tool, *law_args], env=build_env, stdin=stdin)

        def law_bytes(*law_args: str, stdin: bytes | None = None) -> bytes:
            return run_checked_bytes([tool, *law_args], env=build_env, stdin=stdin)

        def make_host(name: str) -> CaseHost:
            return CaseHost(work / name, compiler, runtime, contained_flags, libraries, dict(os.environ))

        if "codec_source" in selected:
            run_codec_source(law, make_host)
        if "codec_projection" in selected:
            run_codec_projection(law, make_host)
        if "workspace" in selected:
            run_workspace(law, law_bytes, make_host)
        if "archives" in selected:
            run_archives(law, law_bytes, make_host)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
