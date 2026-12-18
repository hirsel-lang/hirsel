"""One isolated kit workload per flow. All timings are wall milliseconds."""
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time

HERE = Path(__file__).resolve().parent
GOLDEN = HERE.parent / "tests"
sys.path.insert(0, str(GOLDEN))
try:
    from deploy_e2e_golden_path import stop_process, wait_dev_listening, wait_ready
finally:
    sys.path.pop(0)


def digest(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


def file_hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def kit_hash(compiler):
    manifest = compiler.parent / "hirsel-build.json"
    binary = file_hash(compiler)
    return digest([binary, file_hash(manifest)]) if manifest.is_file() else binary


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def now():
    return time.perf_counter_ns() / 1_000_000


def environment(root):
    return dict(PATH=os.environ.get("PATH", os.defpath), HOME=str(root), TMPDIR=str(root),
                XDG_RUNTIME_DIR=str(root), HIRSEL_CACHE_DIR=str(root / "cache"),
                HIRSEL_JOBS="1", HIRSEL_NO_RESIDENT="1")


def node_executable():
    """HIRSEL_NODE, else a real node on PATH, else the node mise selects for this checkout.

    A mise shim is never returned: flows run Node under a private HOME, where the shim cannot read the
    user's mise configuration. systemd user units carry no mise activation, so mise resolves it here."""
    if "HIRSEL_NODE" in os.environ:
        node = os.environ["HIRSEL_NODE"].strip()
        require(node, "HIRSEL_NODE is set but empty")
        return os.path.abspath(node) if os.sep in node else node
    node = shutil.which("node")
    shim = node and Path(node).resolve()
    if shim and shim.name != "mise":
        return node
    mise = shim or shutil.which("mise")
    if mise:
        found = subprocess.run([mise, "which", "node"], cwd=HERE, stdin=subprocess.DEVNULL,
                               capture_output=True, text=True, timeout=30)
        if found.returncode == 0 and os.path.isabs(found.stdout.strip()):
            return found.stdout.strip()
    raise FileNotFoundError("node: set HIRSEL_NODE, put node on PATH or install it with mise")


def command(cwd, env, *args, expected=0, timeout=120):
    result = subprocess.run(args, cwd=cwd, env=env, stdin=subprocess.DEVNULL,
                            capture_output=True, text=True, timeout=timeout)
    if result.returncode != expected:
        detail = (result.stderr or result.stdout).strip()
        raise ValueError(f"{Path(args[0]).name} {args[1]} exited {result.returncode}: {detail[:600]}")
    return result.stdout


def edit(path, old, new):
    source = path.read_text()
    require(source.count(old) == 1, f"{path.name} expected one occurrence of {old!r}")
    temp = path.with_suffix(".tmp")
    temp.write_text(source.replace(old, new))
    temp.replace(path)


@contextmanager
def sandbox(fixture):
    with tempfile.TemporaryDirectory(prefix="hf-") as directory:
        root = Path(directory)
        app = shutil.copytree(fixture, root / "app")
        yield root, app, environment(root)


def install(options, fixture):
    if not options.archive:
        require((options.kit / "hirsel").resolve() == options.hirsel
                and (options.kit / "hirsel-core-toolchain.json").is_file(),
                "cold install needs a staged Hirsel kit matching --hirsel or --archive")
    for _ in range(options.runs):
        with sandbox(fixture) as (root, app, env):
            prefix = root / "kit"
            start = now()
            if options.archive:
                with tarfile.open(options.archive, "r:gz") as archive:
                    archive.extractall(prefix, filter="data")
            else:
                shutil.copytree(options.kit, prefix, symlinks=True)
            installed = now()
            compiler = prefix / "hirsel"
            if options.archive:
                require(kit_hash(compiler) == options.kit_sha256, "archive does not match --hirsel")
            run_start = now()
            output = command(app, env, compiler, "run", "--frozen")
            end = now()
            require(output == "Hello, Hirsel!\n", "unexpected starter output")
            install_ms = installed - start
            first_run_ms = end - run_start
            yield dict(install_ms=install_ms, first_run_ms=first_run_ms, total_ms=install_ms + first_run_ms)


class MissingSupplier(ValueError):
    hook = dict(
        owner="compiler",
        crate="hirsel-cli-launcher",
        path="crates/hirsel-cli-launcher/src/launcher/pack_host.rs",
        detail=("Missing generation authorization for local dev staging: wire the admitted "
                "startup supplier and resident issuer lifetime bridge into run_worker "
                "(AdmittedCache.dev) so the launcher authorizes candidate generations."),
    )


def live(options, fixture):
    compiler = options.hirsel
    with sandbox(fixture) as (root, app, env):
        log = root / "dev.log"
        main = app / "main.hirsel"
        current = "    if edit.id != 0u32 { return Error(Invalid) }"
        edit(main, "    let id = runner.with_rows", current + "\n    let id = runner.with_rows")
        edit(main, "        put_note(mut rows, tables, caller, edit)",
             "        let existing = store.fetch(rows, tables.notes, edit.id) ?=> |_| Store\n"
             "        if let Some(_) = existing { return Error(Invalid) }\n"
             "        put_note(mut rows, tables, caller, edit)")
        with log.open("wb") as stream:
            proc = subprocess.Popen([compiler, "dev", "--backend", "cranelift", "--store", root / "store",
                                     "--", "--origin", "{origin}"], cwd=app, env=env, stdin=subprocess.DEVNULL,
                                    stdout=stream, stderr=stream)
        try:
            address = wait_dev_listening(proc, log)
            wait_ready(address)
            token = command(app, env, compiler, "dev", "token").strip()
            client = dict(env, HIRSEL_STARTER_TOKEN=token.encode().hex())
            for i in range(1, options.runs + 1):
                broken = current.replace("edit.id", f"missing_value_{i}")
                repaired = current.replace(f"{i - 1}u32", f"{i}u32")
                start = now()
                edit(main, current, broken)
                failure = json.loads(command(app, env, compiler, "dev", "wait", "--json", expected=1))["result"]
                diagnostic = now()
                require(failure["state"] == "Failed" and failure["cause"]["kind"] == "CompilerDiagnostic",
                        "dev wait did not report the broken edit as a compiler diagnostic")
                edit(main, broken, repaired)
                activation = json.loads(command(app, env, compiler, "dev", "wait", "--json"))["result"]
                require(activation["state"] == "Activated", "dev wait did not activate the repair")
                reply = json.loads(command(app, client, compiler, "call", "--url", f"ws://{address}/hirsel",
                                           "--credential-env", "HIRSEL_STARTER_TOKEN", "--set",
                                           "cli.call_timeout_ms=15000", "--", "main/write_note",
                                           "--id", str(i), "--text", "space-path note"))
                end = now()
                require(reply["tag"] == "Returned" and reply["value"] == {"tag": "Ok", "value": i},
                        "write_note did not return the repaired generation's value")
                current = repaired
                yield dict(edit_diag_ms=diagnostic - start, live_reply_ms=end - diagnostic, total_ms=end - start)
        except (AssertionError, ValueError) as error:
            # Only include the failure line. The dev log can contain a sign-in URL.
            lines = log.read_text(errors="replace").splitlines()
            failure = next((line for line in reversed(lines) if "refused" in line or "failed" in line), "")
            if "stage refused" in failure and "no authorized supplier for this generation" in failure:
                raise MissingSupplier(failure) from error
            message = str(error).partition("\n")[0]
            raise ValueError(f"{message} {failure}".strip()) from error
        finally:
            stop_process(proc)


def build_test(compiler, app, env, hit):
    start = now()
    build = command(app, env, compiler, "build", "--frozen", "--json", "-o", "../program")
    tests = command(app, env, compiler, "test", "--frozen", "-j1", "--json")
    elapsed = now() - start
    native = json.loads(build)["result"]["native"]
    rows = json.loads(tests)["result"]["tests"]
    compiled = native["compiled"]
    require(type(compiled) is int and (compiled == 0 if hit else compiled > 0)
            and native["linked"] is (not hit),
            f"unexpected native cache evidence: compiled={native['compiled']}, linked={native['linked']}")
    source = "cached" if hit else "executed"
    require(len(rows) == 1 and rows[0]["definition"] == "local/app@1/tests/test_twice"
            and rows[0]["passed"] is True and rows[0]["source"] == source,
            f"expected one {source} passing test_twice")
    return elapsed


def cache(options, fixture):
    for _ in range(options.runs):
        with sandbox(fixture) as (_, app, env):
            cold = build_test(options.hirsel, app, env, False)
            main = app / "main.hirsel"
            main.write_bytes(main.read_bytes())
            warm = build_test(options.hirsel, app, env, True)
            edit(main, "Hello, Hirsel!", "Hello, cache!")
            edit(main, "n + n", "n + n + 1u64")
            edit(app / "tests.hirsel", "== 42", "== 43")
            changed = build_test(options.hirsel, app, env, False)
            yield dict(cold_ms=cold, warm_after_noop_ms=warm, warm_after_edit_ms=changed)


def wasm(options, fixture, node=None):
    yield from run_wasm(options.hirsel, fixture, node_executable() if node is None else node, str(options.runs))


def run_wasm(compiler, fixture, node, mode):
    with sandbox(fixture) as (root, app, env):
        module = root / "scalar.wasm"
        command(app, env, compiler, "build", "--target", "wasm32", "--entry",
                "app.example/scalar@1/scalar/identity", "-o", module)
        return json.loads(command(root, env, node, HERE / "wasm.mjs", module, mode))
