#!/usr/bin/env python3
"""Headless perf-board and wire-law helper for the checkbox fixture.

The canonical standalone One Million Checkboxes showcase lives at
https://github.com/hirsel-lang/checkboxes. Benchmark runners (`bench/awfy/`,
`bench/multicore/`, `bench/perf-canary/`) and `core/tools/sdk_events.py` load
the build, SDK generation, and launch helpers from this file."""
import argparse
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
from tempfile import TemporaryDirectory
import time

PROGRAM = Path(__file__).resolve().parent
ROOT = PROGRAM.parents[2]
ENTRY = "hirsel.ai/checkbox@1/main"
N_PLACE = "1048576"

sys.path.insert(0, str(ROOT / "tools/tests"))
from library_root import library_root
from wire_process import stop_process

PROGRAMS = ROOT / "core/programs"

WIRE = {
    "bit_pixels", "toggle_smoke", "toggle_no_rerun", "owner_limit_503",
    "pending_limit_503", "bearer_binding",
}
SERVER_EDITS = {
    "bit_order_msb": ("main", "1u8 << int.narrow(bit & 7u32)", "128u8 >> int.narrow(bit & 7u32)"),
    "unchecked_u32_arg": ("rules", "if i < 1000000 {", "if true {"),
    "range_in_board": ("main", '    Ok(Allow(runner.table_answer("chunks", h.chunks, Unbounded, Unbounded)?))',
                      "    let mut rows = result.unwrap(store.range(_tx, h.chunks, Unbounded, Unbounded))\n"
                      "    while let Some(_) = result.unwrap(store.next_in(_tx, mut rows)) {}\n"
                      '    Ok(Allow(runner.table_answer("chunks", h.chunks, Unbounded, Unbounded)?))'),
    "old_owner_limit": ("main", "max_sessions: runner.WIRE_OWNER_LIMIT,",
                        "max_sessions: 1024u64,"),
}

def build(compiler, work, libraries=ROOT / "core", *, prefix=(), flags=(), env=None, stdout=None,
          entry="main", source_core=True, store=None):
    """Build the checkbox fixture into `work` and create its `data` and `web` grant dirs."""
    for name in ("data", "web/dist"):
        (work / name).mkdir(parents=True, exist_ok=True)
    executable = work / "checkbox"
    store_dir = Path(store) if store is not None else work / "compiler-store"
    source_flags = ("--source-core",) if source_core else ()
    subprocess.run([
        *prefix, compiler, "build", libraries / "programs/checkbox", "--libraries", libraries, *flags,
        *source_flags, "--store", store_dir, "--entry", ENTRY + "/" + entry,
        "-o", executable,
    ], check=True, cwd=ROOT, env=env, stdout=stdout)
    return executable

def generate(compiler, executable, work, *, prefix=(), env=None):
    """Write the generated TypeScript SDK under `work/web/dist/sdk/board` and return that directory."""
    sdk = work / "web/dist/sdk/board"
    subprocess.run([
        *prefix, compiler, "sdk", "ts", executable, "--output", sdk, "--set", f"place.n_place={N_PLACE}",
    ], check=True, cwd=ROOT, env=env)
    return sdk

def prepare_web(compiler, executable, work):
    """Generate the SDK and write a minimal same-origin document for headless SDK checks."""
    sdk = generate(compiler, executable, work)
    (work / "web/dist/index.html").write_text("<!doctype html><title>checkbox fixture</title>\n", encoding="utf-8")
    return sdk

def write_wants(sdk, output, *, prefix=(), env=None):
    """Write the generated toggle and board entry keys as the Hello the wire benchmarks read.

    Its demand is the SDK client's Hello with nothing queued: no calls, bytes or head bytes. It offers the SDK
    client's default record limit, 8 MiB of hard bytes less its 1 KiB reserve."""
    subprocess.run([*prefix, "node", "--input-type=module", "-e", """
import {writeFile} from 'node:fs/promises';
import {pathToFileURL} from 'node:url';
const base = pathToFileURL(process.argv[1] + '/');
const {Frame} = await import(pathToFileURL(process.argv[3]));
const {want, kind} = await import(new URL('entries.js', base));
const wants = want.filter((_, i) => kind[i] !== 'compute');
const demand = {calls: 0, byte_count: 0n, head_bytes: 0};
await writeFile(process.argv[2], Frame.encode({tag: 'Hello', values: [wants, demand, {tag: 'None'}, 8387584]}));
""", sdk, output, ROOT / "tools/sdk-bindings/client/protocol/frame.js"], check=True, cwd=ROOT, env=env)

def command(executable, listen, args):
    """Start this in the build's work directory."""
    return [executable, "--listen", listen, "--origin", f"http://{listen}", *args]

def wait_for_listener(server, listen):
    host, port = listen.rsplit(":", 1)
    while True:
        status = server.poll()
        if status is not None:
            raise RuntimeError(f"server exited before listen (status {status})")
        try:
            with socket.create_connection((host, int(port))):
                return
        except ConnectionRefusedError:
            time.sleep(0.05)

MUTANT_CASES = {
    "bit_order_msb": "bit_pixels",
    "unchecked_u32_arg": "toggle_smoke",
    "range_in_board": "toggle_no_rerun",
    "old_owner_limit": "owner_limit_503",
}

def replace(text, before, after):
    assert text.count(before) == 1, before
    return text.replace(before, after)

def scratch_libraries(work, case, mutant):
    """The checkout's core, or a scratch library root carrying the case's and mutant's edits."""
    paths = {
        "main": "checkbox/main.hirsel",
        "rules": "checkbox_rules/rules.hirsel",
        "runner": "runner/runner.hirsel",
        "runner_subscriptions": "runner/runner-subscriptions.hirsel",
    }
    changed = {}
    if case == "toggle_no_rerun":
        # Empty key cannot collide with a data-tree key.
        text = replace((PROGRAMS / paths["runner_subscriptions"]).read_text(),
                       "    match view registered.run {", "    let answer = match view registered.run {")
        changed["runner_subscriptions"] = replace(
            text, "            old,\n        ),\n    }\n}\n\nfn projection_error(",
            "            old,\n        ),\n    }\n"
            "    if let Imaged(_) = answer {\n"
            "        log.append(rows, Row(slot: 0u16, key: list.new(), value: None))\n"
            "    }\n"
            "    take answer\n}\n\nfn projection_error(")
    if mutant in SERVER_EDITS:
        module, before, after = SERVER_EDITS[mutant]
        changed[module] = replace(changed.get(module, (PROGRAMS / paths[module]).read_text()), before, after)
    if not changed:
        return ROOT / "core"
    return library_root(work / "libraries", ("claim_rule", "store", "runner", "checkbox", "checkbox_rules", "wasm_numbers"),
                        {paths[module]: text for module, text in changed.items()})

def variant_key(case, mutant):
    if mutant is not None:
        return f"{case}:{mutant}"
    return "toggle_no_rerun" if case == "toggle_no_rerun" else "base"


def prepare_prebuilt(compiler, out_dir, case, mutant=None, *, flags=(), source_core=True, store=None):
    """Build the checkbox executable and TS SDK into `out_dir` for later bounded wire-law runs."""
    out_dir = Path(out_dir).resolve()
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True)
    with TemporaryDirectory(prefix="checkbox-lib-") as lib_tmp:
        libraries = scratch_libraries(Path(lib_tmp), case, mutant)
        executable = build(compiler, out_dir, libraries, flags=flags, source_core=source_core, store=store)
    prepare_web(compiler, executable, out_dir)
    (out_dir / "meta.json").write_text(json.dumps({"variant": variant_key(case, mutant)}) + "\n", encoding="utf-8")
    return out_dir


def run_case(executable, web_dir, work, case, *, node="node", capture=False, timeout=None):
    """Run one wire law against `executable` with private `work/data` and `work/web`."""
    (work / "data").mkdir(parents=True, exist_ok=True)
    work_web = work / "web"
    if web_dir.resolve() != work_web.resolve():
        shutil.copytree(web_dir, work_web)
    sdk = work_web / "dist/sdk/board"
    with socket.socket() as reservation:
        reservation.bind(("127.0.0.1", 0))
        port = reservation.getsockname()[1]
    listen = f"127.0.0.1:{port}"
    origin = f"http://{listen}/"
    law = ["wire-laws.mjs", case, origin, sdk]
    with subprocess.Popen(command(executable, listen, []), cwd=work) as server:
        try:
            wait_for_listener(server, listen)
            ran = subprocess.run([node, PROGRAM / law[0], *map(str, law[1:])], cwd=ROOT,
                                 stdout=subprocess.PIPE if capture else None,
                                 stderr=subprocess.STDOUT if capture else None, text=True,
                                 timeout=timeout)
            return (ran.returncode, ran.stdout) if capture else ran.returncode
        finally:
            if not stop_process(server, grace=30):
                print(f"checkbox server ignored SIGTERM for 30 s after {case}; killed", file=sys.stderr, flush=True)


def run_prebuilt(prebuilt, work, case, mutant=None, *, node="node", capture=False, timeout=None):
    prebuilt = Path(prebuilt).resolve()
    meta_path = prebuilt / "meta.json"
    executable = prebuilt / "checkbox"
    web_dir = prebuilt / "web"
    if not meta_path.is_file() or not executable.is_file() or not (web_dir / "dist/sdk/board").is_dir():
        raise SystemExit(f"Incomplete prebuilt checkbox directory: {prebuilt}")
    meta = json.loads(meta_path.read_text(encoding="utf-8"))
    expected = variant_key(case, mutant)
    if meta.get("variant") != expected:
        raise SystemExit(f"Prebuilt checkbox variant mismatch: have {meta.get('variant')!r}, need {expected!r}")
    return run_case(executable, web_dir, work, case, node=node, capture=capture, timeout=timeout)


def qualify(compiler, work, case, mutant, flags=(), capture=False, timeout=None, *,
            source_core=True, store=None, node="node"):
    """The wire law's exit status against a fresh server, or (status, output) when `capture`.

    A law still running after `timeout` seconds is killed and raises subprocess.TimeoutExpired."""
    executable = build(compiler, work, scratch_libraries(work, case, mutant), flags=flags,
                       source_core=source_core, store=store)
    prepare_web(compiler, executable, work)
    return run_case(executable, work / "web", work, case, node=node, capture=capture, timeout=timeout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list-wire", action="version", version=" ".join(sorted(WIRE)))
    parser.add_argument("--timeout", type=int, help="bound the Node law in seconds, excluding the build")
    parser.add_argument("--hirsel", type=Path)
    parser.add_argument("--scratch", type=Path)
    parser.add_argument("--store", type=Path)
    parser.add_argument("--no-source-core", action="store_true")
    parser.add_argument("--build-only", type=Path)
    parser.add_argument("--prebuilt", type=Path)
    parser.add_argument("--node", default="node")
    parser.add_argument("--mutant", choices=sorted(MUTANT_CASES))
    parser.add_argument("cases", nargs="+", choices=sorted(WIRE))
    args = parser.parse_args()
    if args.build_only and args.prebuilt:
        parser.error("--build-only and --prebuilt are mutually exclusive")
    if args.mutant and (len(args.cases) != 1 or args.cases[0] != MUTANT_CASES[args.mutant]):
        parser.error(f"{args.mutant} requires {MUTANT_CASES[args.mutant]}")
    if not args.prebuilt and not args.hirsel:
        parser.error("--hirsel is required unless --prebuilt is supplied")
    store = args.store.resolve() if args.store else None
    if args.build_only:
        if len(args.cases) != 1:
            parser.error("--build-only takes a single representative case")
        if store is None and os.environ.get("HIRSEL_CACHE_DIR"):
            store = Path(os.environ["HIRSEL_CACHE_DIR"]).resolve()
        prepare_prebuilt(args.hirsel.resolve(), args.build_only, args.cases[0], args.mutant,
                         source_core=not args.no_source_core, store=store)
        return 0
    for case in args.cases:
        with TemporaryDirectory(prefix=f"checkbox-{case}-", dir=args.scratch) as directory:
            if args.prebuilt:
                rc = run_prebuilt(args.prebuilt, Path(directory), case, args.mutant, node=args.node, timeout=args.timeout)
            else:
                rc = qualify(args.hirsel.resolve(), Path(directory), case, args.mutant,
                             source_core=not args.no_source_core, store=store, node=args.node, timeout=args.timeout)
        if rc:
            return rc
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
