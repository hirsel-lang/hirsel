#!/usr/bin/env python3
"""Run Hirsel black-box command laws and panic-trace symbolization checks against the CLI."""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import socket
import struct
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "core/tools"))
from scratch_xdg import scratch_xdg  # noqa: E402



def resolve_input(raw: str) -> str:
    p = Path(raw)
    return str((p if p.is_absolute() else ROOT / p).resolve())


def write(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.chmod(0o600)
    path.write_text(text)


def write_bytes(path: Path, data: bytes) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        path.chmod(0o600)
    path.write_bytes(data)


def frame_strs(*items: str) -> bytes:
    return b"".join(struct.pack("<Q", len(b)) + b for b in (s.encode("utf-8") for s in items))


def run_checked(cmd, *, cwd=None, env=None, stdin=None) -> str:
    res = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, text=True, capture_output=True)
    if res.returncode != 0:
        raise AssertionError(f"{cmd} exited {res.returncode}\n{res.stdout}{res.stderr}")
    return res.stdout


def run_checked_bytes(cmd, *, cwd=None, env=None, stdin=None) -> None:
    res = subprocess.run(cmd, cwd=cwd, env=env, input=stdin, capture_output=True)
    if res.returncode != 0:
        out = res.stdout.decode("utf-8", errors="replace")
        err = res.stderr.decode("utf-8", errors="replace")
        raise AssertionError(f"{cmd} exited {res.returncode}\n{out}{err}")


def package_entry_rel(root_dir: str, digest: str) -> str:
    hex_digest = digest.removeprefix("sha256:")
    return f"{root_dir}/{hex_digest[:2]}/{hex_digest[2:]}"


class Host:
    def __init__(self, root: Path, compiler: str, libraries: str, base_env: dict[str, str]):
        self.root = root
        self.compiler = compiler
        self.libraries = libraries
        self.base_env = base_env
        (root / "packages").mkdir(parents=True, exist_ok=True)

    def path(self, rel: str) -> Path:
        return self.root / rel

    def request_args(self, args: list[str], store: str = "packages") -> list[str]:
        out = list(args) + ["--package-store", str(self.path(store))]
        if args[0] == "build":
            out += ["--code-store", "code-store"]
        if args[0] in ("run", "test", "build"):
            var = "HIRSEL_CORE_RT_RECORD_ARCHIVE" if ("--laws" in args or "--debug" in args) else "HIRSEL_CORE_RT_ARCHIVE"
            if var in self.base_env:
                out += ["--runtime", resolve_input(self.base_env[var])]
            elif not (Path(self.compiler).parent / "toolchain/shell").is_file():
                raise SystemExit(f"command_laws: missing {var} or installed Direct shell")
            twin_var = var.replace("HIRSEL_CORE_RT_", "HIRSEL_CORE_RT_CONTAINED_", 1)
            if twin_var in self.base_env:
                out += ["--contained-runtime", resolve_input(self.base_env[twin_var])]
        return out

    def env(self, extra: dict[str, str] | None = None, *, remove_ld: bool = False) -> dict[str, str]:
        e = self.base_env | scratch_xdg(self.path("cache"), self.path("state"))
        if remove_ld:
            e.pop("LD_LIBRARY_PATH", None)
        if extra:
            e |= extra
        return e

    def run(self, *args: str, store: str = "packages", extra_env: dict[str, str] | None = None):
        cmd = [self.compiler, *self.request_args(list(args), store)]
        return subprocess.run(cmd, cwd=self.root, env=self.env(extra_env), text=True, capture_output=True)

    def pass_(self, *args: str, store: str = "packages", extra_env: dict[str, str] | None = None) -> str:
        res = self.run(*args, store=store, extra_env=extra_env)
        if res.returncode != 0:
            raise AssertionError(f"{args} exited {res.returncode}\n{res.stdout}{res.stderr}")
        return res.stdout


def library_tree(host: Host, packages: list[str]) -> Path:
    libs = host.path("work")
    libs.mkdir()
    core_dir = Path(host.libraries)
    # Direct opens captured files beneath the supplied root without following links.
    for name in ("core", "std", "vendor"):
        shutil.copytree(core_dir / name, libs / name, copy_function=shutil.copyfile)
    shutil.copytree(libs / "vendor", host.path("packages"), dirs_exist_ok=True)
    for pkg in packages:
        dst = libs / "programs" / pkg
        shutil.copytree(core_dir / "programs" / pkg, dst, copy_function=shutil.copyfile)
        for root_dir, dirs, _ in os.walk(dst):
            os.chmod(root_dir, 0o700)
            for d in dirs:
                os.chmod(os.path.join(root_dir, d), 0o700)
    write(libs / "programs/hirsel.hcfg", f"pkg_v1.Workspace(members: {json.dumps(packages)})\n")
    return libs


def run_models(law, make_host) -> None:
    raw_fixture = (ROOT / "core/std/tests/model.hirsel").read_text()
    for kind, extra in (("handler", []), ("conformance", ["-j", "1"]), ("exploration", ["-j", "1"])):
        host = make_host(f"model-{kind}")
        write(host.path("app/hirsel.hcfg"), law("model-manifest"))
        write(host.path("app/main.hirsel"), law("model-source", kind, stdin=raw_fixture))
        host.pass_("lock", "app")
        out = host.pass_("test", "--all", "app", "--laws", *extra)
        law("model-check", kind, stdin=out)
        print(f"model_{kind}: PASS", flush=True)


def run_refusal_corpus(law, law_bytes, make_host) -> None:
    host = make_host("refusal-corpus")
    libs = str(library_tree(host, ["claim_rule", "store", "runner"]))
    root = "work/programs/runner"
    host.pass_("lock", "work/programs")
    cases = [tuple(line.split("\t")) for line in law("refusal-list").splitlines() if line]
    res = host.run("test", "--all", root, "--libraries", libs, "--filter", "no test has this name")
    law_bytes("refusal-check-filter", stdin=frame_strs(str(res.returncode), res.stderr))
    res = host.run("test", "--all", root, "--libraries", libs, "--failed", "--json")
    law_bytes("refusal-check-report", "true", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    originals = [(p, (host.path(root) / p).read_text()) for p, _, _ in cases]
    for mode in ("wrong-rule", "wrong-line"):
        for (p, rule, at), (_, orig) in zip(cases, originals):
            mutated = law("refusal-mutate", mode, rule, at, stdin=orig)
            write(host.path(root) / p, mutated)
        res = host.run("test", "--all", root, "--libraries", libs, "--failed", "--json")
        law_bytes("refusal-check-report", "false", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    print("refusal_cases_keep_their_corpus_rules: PASS", flush=True)


def run_libraries(law, law_bytes, make_host) -> None:
    host = make_host("libraries-source")
    libs = str(library_tree(host, ["claim_rule", "store"]))
    layout = host.path("work/programs/store/store-api-layout.hirsel")
    write(layout, law("lib-mutate-layout", stdin=layout.read_text()))
    write(host.path("app/hirsel.hcfg"), law("lib-app-manifest"))
    write(host.path("app/main.hirsel"), law("lib-app-main"))
    write(host.path("app/laws.hirsel"), law("lib-app-laws"))
    host.pass_("lock", "app")
    res = host.run("test", "--all", "app", "--libraries", libs)
    law_bytes("lib-check-mutant", stdin=frame_strs(str(res.returncode), res.stdout, res.stderr))
    manifest = host.path("work/programs/store/hirsel.hcfg")
    write(manifest, law("lib-mutate-manifest", stdin=manifest.read_text()))
    res = host.run("test", "--all", "app", "--libraries", libs)
    law_bytes("lib-check-mismatch", stdin=frame_strs(libs, str(res.returncode), res.stdout, res.stderr))
    print("libraries_supply_a_toolchain_dependency_from_source: PASS", flush=True)


def run_report_killed(law, make_host) -> None:
    host = make_host("report-killed")
    write(host.path("app/hirsel.hcfg"), law("report-manifest"))
    write(host.path("app/main.hirsel"), law("report-kill-main"))
    host.pass_("lock", "app")
    report = host.path("tests.jsonl")
    report.write_text("")
    cmd = [host.compiler, *host.request_args(["test", "--all", "app", "--laws", "--json", "-j", "1"], "packages")]
    proc = subprocess.Popen(
        cmd,
        cwd=host.root,
        env=host.env({"HIRSEL_LAW_REPORT": str(report)}),
        stdout=subprocess.DEVNULL,
        start_new_session=True,
    )
    deadline = time.monotonic() + 45.0
    started = False
    try:
        while time.monotonic() < deadline and proc.poll() is None:
            raw = report.read_text()
            body_begins = sum(
                1 for line in raw.splitlines(True)
                if line.endswith("\n") and json.loads(line).get("begin") == "body"
            )
            if body_begins == 2:
                started = True
                break
            time.sleep(0.01)
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGKILL)
        rc = proc.wait(timeout=15)
    finally:
        if proc.poll() is None:
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait(timeout=15)
    raw = report.read_text()
    if not started:
        raise AssertionError(f"second body never started (rc={rc})\n{raw}")
    if rc != -signal.SIGKILL:
        raise AssertionError(f"expected SIGKILL ({-signal.SIGKILL}), got {rc}\n{raw}")
    complete = "".join(line for line in raw.splitlines(True) if line.endswith("\n"))
    law("report-check-killed", stdin=complete)
    print("law_report_keeps_completed_phases_when_the_package_is_killed: PASS", flush=True)


def run_report_cached(law, make_host) -> None:
    host = make_host("report-cached")
    if "HIRSEL_LINK_KIT" in host.base_env:
        prefix = host.path("toolchain")
        run_checked([
            host.compiler, "core-product", "--install", str(prefix),
            "--runtime", resolve_input(host.base_env["HIRSEL_CORE_RT_ARCHIVE"]),
            "--link-kit", resolve_input(host.base_env["HIRSEL_LINK_KIT"]),
        ], cwd=host.root, env=host.env())
        installed = str(prefix / "hirsel")
    elif (Path(host.compiler).parent / "toolchain/shell").is_file():
        installed = host.compiler
    else:
        raise SystemExit("command_laws: missing HIRSEL_LINK_KIT or installed Direct shell")
    write(host.path("app/hirsel.hcfg"), law("report-manifest"))
    write(host.path("app/main.hirsel"), law("report-cache-ok"))
    host.pass_("lock", "app")
    base_args = ["test", "--all", "app", "--laws", "--json", "--test-cache", "passes"]
    warm_cmd = [installed, *host.request_args([*base_args, "--exact", "local/app@1/main/first"], "packages")]
    warm = subprocess.run(warm_cmd, cwd=host.root, env=host.env(remove_ld=True), text=True, capture_output=True)
    if warm.returncode != 0:
        raise AssertionError(f"warm exited {warm.returncode}\n{warm.stdout}{warm.stderr}")
    law("report-check-warm", stdin=warm.stdout)

    def run_progress(extra: list[str], want_code: int) -> str:
        progress = host.path("progress.jsonl")
        progress.write_text("")
        cmd = [installed, *host.request_args([*base_args, *extra], "packages")]
        res = subprocess.run(
            cmd, cwd=host.root,
            env=host.env({"HIRSEL_LAW_REPORT": str(progress)}, remove_ld=True),
            text=True, capture_output=True,
        )
        if res.returncode != want_code:
            raise AssertionError(f"{extra} exited {res.returncode}, want {want_code}\n{res.stdout}{res.stderr}")
        if res.stdout:
            raise AssertionError(f"{extra} unexpected stdout: {res.stdout}")
        return progress.read_text()

    law("report-check-j2", stdin=run_progress(["-j", "2"], 0))
    write(host.path("app/main.hirsel"), law("report-cache-fail"))
    law("report-check-fail-fast", stdin=run_progress(["-j", "1", "--fail-fast"], 1))
    print("law_report_distinguishes_cached_workers_and_fail_fast: PASS", flush=True)


def http_get(port: int, path: str, accept_encoding: str | None = None) -> tuple[int, dict[str, str], bytes]:
    req = f"GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n"
    if accept_encoding is not None:
        req += f"Accept-Encoding: {accept_encoding}\r\n"
    req += "\r\n"
    with socket.create_connection(("127.0.0.1", port), timeout=15) as sock:
        sock.sendall(req.encode("ascii"))
        chunks = []
        while True:
            chunk = sock.recv(65536)
            if not chunk:
                break
            chunks.append(chunk)
    raw = b"".join(chunks)
    split = raw.index(b"\r\n\r\n")
    head = raw[:split].decode("utf-8")
    body = raw[split + 4:]
    lines = head.split("\r\n")
    status = int(lines[0].split()[1])
    headers: dict[str, str] = {}
    for line in lines[1:]:
        if ":" in line:
            k, v = line.split(":", 1)
            headers[k.strip().lower()] = v.strip()
    return status, headers, body


def run_http_assets(law, make_host) -> None:
    host = make_host("http-assets")
    assets_root = law("assets-root").strip()
    vendor_src = Path(host.libraries) / package_entry_rel("vendor", assets_root)
    write_bytes(host.path(package_entry_rel("packages", assets_root)), vendor_src.read_bytes())
    files = ("index.html", "entry.js", "left.js", "right.js", "leaf.js", "lib/pkg.js", "cycle_a.js", "cycle_b.js", "lazy.js")
    for case_name, mount_arg in (("root", "/"), ("mounted", "/vm/assets/r1")):
        prefix = "" if mount_arg == "/" else mount_arg
        src = host.path(f"src_{case_name}")
        out = host.path(f"out_{case_name}")
        for name in files:
            write(src / name, law("assets-file", name, prefix))
        write_bytes(src / "icon.png", b"\x89PNG\r\n\x1a\n\x00\x00\x00\x00")
        run_checked([sys.executable, "core/tools/http_assets.py", str(src), str(out), "--mount", mount_arg, "--gzip"], cwd=ROOT)
        html = (out / "index.html").read_text()
        emitted_urls = [u for u in law("assets-check-html", case_name, stdin=html).splitlines() if u]
        app_dir = f"app_{case_name}"
        write(host.path(f"{app_dir}/hirsel.hcfg"), law("assets-app-manifest"))
        write(host.path(f"{app_dir}/main.hirsel"), law("assets-app-main", case_name))
        host.pass_("lock", app_dir)
        exe = host.path(f"server_{case_name}")
        host.pass_(
            "build", app_dir, "--output", exe.name, "--dir", out.name,
            "--grant", "Tasks", "--grant", "Clock", "--grant", "Stderr", "--grant", "Stdout",
            "--grant", "Net=Listen 127.0.0.1/32 0-65535",
        )
        child = subprocess.Popen([str(exe)], cwd=host.root, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            assert child.stdout is not None
            ready = child.stdout.readline()
            if not ready:
                _, errors = child.communicate(timeout=10)
                raise AssertionError(f"{exe.name} exited {child.returncode} before announcing a port: {errors!r}")
            port = int(ready)
            html_url = f"{prefix}/index.html"
            st, hdrs, body = http_get(port, html_url)
            assert st == 200 and hdrs.get("cache-control") == "no-cache" and body == html.encode("utf-8"), (case_name, st, hdrs)
            st, hdrs, gz_body = http_get(port, html_url, "gzip")
            assert st == 200 and hdrs.get("content-encoding") == "gzip" and gz_body == (out / "index.html.gz").read_bytes()
            for url in emitted_urls:
                st, hdrs, body = http_get(port, url)
                assert st == 200, (case_name, url, st)
                assert hdrs.get("cache-control") == "public, max-age=31536000, immutable", (case_name, url, hdrs)
                assert hdrs.get("content-type") == "text/javascript", (case_name, url, hdrs)
                assert body, (case_name, url)
                st_gz, hdrs_gz, _ = http_get(port, url, "gzip")
                assert st_gz == 200 and hdrs_gz.get("content-encoding") == "gzip", (case_name, url, st_gz, hdrs_gz)
            st, hdrs, _ = http_get(port, f"{prefix}/icon.png", "gzip")
            assert st == 200 and "content-encoding" not in hdrs
            st, _, _ = http_get(port, f"{prefix}/leaf-00000000.js")
            assert st == 404
            if mount_arg != "/":
                for line in law("assets-negatives").splitlines():
                    if not line:
                        continue
                    path, want_s = line.split("\t")
                    want = int(want_s)
                    st, _, body = http_get(port, path)
                    assert st == want, (path, st, want)
                    if want == 404:
                        assert body == b"", (path, body)
        finally:
            child.kill()
            child.wait(timeout=10)
    print("http_assets_module_graph_agrees_with_from_dir: PASS", flush=True)


def detach_and_close_stdin() -> None:
    os.setsid()
    os.close(0)


def run_registry(law_bytes, compiler: str, work: Path, base_env: dict[str, str], law) -> None:
    cwd = work / "registry"
    cwd.mkdir()
    for line in law("registry-cases").splitlines():
        if not line:
            continue
        want_exit, words_s = line.split("\t", 1)
        words = words_s.split()
        args = ["registry", *words, "--json"]
        res = subprocess.run(
            [compiler, *args],
            cwd=cwd,
            env=base_env,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            preexec_fn=detach_and_close_stdin,
        )
        prefix = " ".join(args[:-2])
        law_bytes("registry-check", stdin=frame_strs(want_exit, prefix, words[0], str(res.returncode), res.stdout, res.stderr))
    print("registry_admin_completes_without_stdin_or_a_terminal: PASS", flush=True)


def tape_request(compiler: str, args: list[str], cwd: Path, base_env: dict[str, str]) -> tuple[int, str, str]:
    env = dict(base_env)
    for key in ("HIRSEL_PROF_HELPER", "HIRSEL_PROF_IMAGE_HELPER"):
        if key in env:
            resolved = Path(resolve_input(env[key]))
            if key == "HIRSEL_PROF_IMAGE_HELPER" and resolved.is_dir():
                resolved = resolved / "prof-image"
            env[key] = str(resolved)
    res = subprocess.run(
        [compiler, *args], cwd=cwd, env=env, capture_output=True, text=True, errors="replace",
    )
    return res.returncode, res.stdout, res.stderr


def run_panic_trace(law, law_bytes, compiler: str, work: Path, base_env: dict[str, str]) -> None:
    base_env = dict(base_env)
    for name in ("ordinary", "fixture", "no-id", "long-id"):
        stem = "panic_" + name.replace("-", "_")
        key = "HIRSEL_" + stem.upper()
        if key in base_env:
            continue
        images = list((ROOT / "buck-out/v2/art/root").glob(f"*/__panic-{name}-bin__/{stem}_bin"))
        if len(images) != 1 or not images[0].is_file() or not os.access(images[0], os.X_OK):
            raise SystemExit(f"command_laws: set {key} to the //:panic-{name} executable")
        base_env[key] = str(images[0])
    cwd = work / "panic"
    cwd.mkdir()

    def capture(key: str) -> tuple[str, str]:
        fixture = resolve_input(base_env[key])
        env = dict(base_env)
        env["RUST_BACKTRACE"] = "full"
        res = subprocess.run([fixture], cwd=cwd, env=env, capture_output=True)
        if res.returncode == 0:
            raise AssertionError(f"{key} exited 0")
        (cwd / "panic.txt").write_bytes(res.stderr)
        return fixture, res.stderr.decode("utf-8")

    def symbolize(log: str, image: str) -> tuple[int, str, str]:
        return tape_request(compiler, ["prof", "symbolize", log, image], cwd, base_env)

    for key in ("HIRSEL_PANIC_ORDINARY", "HIRSEL_PANIC_FIXTURE"):
        fixture, _ = capture(key)
        code, out, err = symbolize("panic.txt", fixture)
        law_bytes("panic-check-matching", stdin=frame_strs(str(code), out, err))
    fixture, _ = capture("HIRSEL_PANIC_FIXTURE")
    # The Direct CLI need not carry a GNU build ID. Compare two identified images.
    code, _, err = symbolize("panic.txt", resolve_input(base_env["HIRSEL_PANIC_ORDINARY"]))
    law_bytes("panic-check-refusal", "mismatch", stdin=frame_strs(str(code), err))

    for key in ("HIRSEL_PANIC_NO_ID", "HIRSEL_PANIC_LONG_ID"):
        image, trace = capture(key)
        law("panic-check-unidentified", stdin=trace)
        code, _, err = symbolize("panic.txt", fixture)
        law_bytes("panic-check-refusal", "missing-id-or-bias", stdin=frame_strs(str(code), err))
        if key == "HIRSEL_PANIC_NO_ID":
            code, _, err = symbolize("panic.txt", image)
            law_bytes("panic-check-refusal", "no-build-id", stdin=frame_strs(str(code), err))

    fixture, valid_trace = capture("HIRSEL_PANIC_FIXTURE")
    other = work / "panic-other"
    other.mkdir()
    abs_log = other / "nested-panic.txt"
    abs_log.write_text(valid_trace)
    code, out, err = symbolize(str(abs_log), fixture)
    law_bytes("panic-check-abs-log", stdin=frame_strs(str(code), out, err))

    bad_bias_log = other / "bad-bias.txt"
    bad_bias_log.write_text(law("panic-corrupt-bias", stdin=valid_trace))
    code, _, err = symbolize(str(bad_bias_log), fixture)
    law_bytes("panic-check-refusal", "bad-bias", stdin=frame_strs(str(code), err))

    oversized = other / "oversized.txt"
    oversized.write_bytes(b"x" * 65_537)
    code, _, err = symbolize(str(oversized), fixture)
    law_bytes("panic-check-refusal", "oversized", stdin=frame_strs(str(code), err))
    print("panic_return_pc_resolves_the_inlined_call_site: PASS", flush=True)


def main() -> int:
    all_cases = ["models", "refusals", "libraries", "report_killed", "report_cached", "http_assets", "registry", "panic_trace"]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, required=True)
    parser.add_argument("--tool", type=Path, default=os.environ.get("HIRSEL_COMMAND_LAWS_TOOL"))
    parser.add_argument("--case", action="append", choices=all_cases)
    args = parser.parse_args()
    if args.tool is None:
        parser.error("missing --tool or HIRSEL_COMMAND_LAWS_TOOL")
    tool_path = Path(resolve_input(str(args.tool)))
    if not tool_path.is_file() or not os.access(tool_path, os.X_OK):
        raise SystemExit(f"command_laws: missing or non-executable tool {tool_path}")
    tool = str(tool_path)
    compiler = str(args.compiler.resolve())
    base_env = dict(os.environ)
    libraries = str((ROOT / "core").resolve())
    selected = args.case or all_cases

    with tempfile.TemporaryDirectory(prefix="hirsel-command-laws-") as tmp:
        work = Path(tmp)

        def law(*law_args: str, stdin: str | None = None) -> str:
            return run_checked([tool, *law_args], env={}, stdin=stdin)

        def law_bytes(*law_args: str, stdin: bytes | None = None) -> None:
            run_checked_bytes([tool, *law_args], env={}, stdin=stdin)

        def make_host(name: str) -> Host:
            return Host(work / name, compiler, libraries, base_env)

        if "models" in selected:
            run_models(law, make_host)
        if "refusals" in selected:
            run_refusal_corpus(law, law_bytes, make_host)
        if "libraries" in selected:
            run_libraries(law, law_bytes, make_host)
        if "report_killed" in selected:
            run_report_killed(law, make_host)
        if "report_cached" in selected:
            run_report_cached(law, make_host)
        if "http_assets" in selected:
            run_http_assets(law, make_host)
        if "registry" in selected:
            run_registry(law_bytes, compiler, work, base_env, law)
        if "panic_trace" in selected:
            run_panic_trace(law, law_bytes, compiler, work, base_env)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
