#!/usr/bin/env python3
"""Run the AWFY and LangArena samples. Keep raw observations outside the repo."""
import argparse
from contextlib import contextmanager
import fcntl
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

from arena import MOVED, group, root_mib
from build import ROOT, fixture, sha256
from bench_cpus import add_cpu_sets, sibling_cpus, smt_activity, validate_cpu_sets


STRIP_FLAGS = ("--strip-all", "-R", ".comment")
SIDES = ("hirsel", "rust", "goose")
MATMUL_WORKERS = {"Matmul::T4": 4, "Matmul::T8": 8, "Matmul::T16": 16}
SUITES = {"awfy": "AWFY original", "pool": "AWFY pool/index", "arena": "LangArena", "compile": "Compile"}
EXPECTED = {
    "AWFY original": (
        "DeltaBlue", "Richards", "Json", "CD", "Havlak", "Bounce", "List", "Mandelbrot",
        "NBody", "Permute", "Queens", "Sieve", "Storage", "Towers",
    ),
    "AWFY pool/index": ("JsonPool", "StoragePool", "DeltaBlue", "Richards", "CD", "Havlak", "List", "Towers"),
    "LangArena": tuple(
        f"{group}::{row}"
        for group, names in {
            "Binarytrees": "Obj Arena",
            "Brainfuck": "Array Recursion",
            "Matmul": "Single T4 T8 T16",
            "Base64": "Encode Decode",
            "Json": "Generate ParseDom ParseMapping",
            "Etc": "Sieve TextRaytracer NeuralNet CacheSimulation GameOfLife Words",
            "Template": "Parse",
            "Sort": "Quick Merge Self",
            "Graph": "BFS DFS AStar",
            "Hash": "SHA256 CRC32",
            "Calculator": "Ast Interpreter",
            "Maze": "Generator BFS AStar",
            "CLBG": "Fannkuchredux Mandelbrot Nbody Spectralnorm",
            "Compress": "BWTEncode BWTDecode HuffEncode HuffDecode ArithEncode ArithDecode LZWEncode LZWDecode",
            "Distance": "Jaro NGram",
        }.items()
        for row in names.split()
    ),
    "Compile": ("LangArena cold", "LangArena edit"),
    "Size": ("AWFY original-14 harness",),
    "Checkbox": ("converge, 64 clients", "memory-subscribed, 64 clients", "memory-unsubscribed, 64 clients"),
}
LOCK = Path("/tmp/hirsel-langarena-measure.lock")
HELLO = rb"Hello, world!\n"
CORE_MEASURE = importlib.util.spec_from_file_location("core_measure", ROOT / "core/tools/measure.py")
core_measure = importlib.util.module_from_spec(CORE_MEASURE)
CORE_MEASURE.loader.exec_module(core_measure)



def strip_image(source, target, *, timeout=None, strip="strip"):
    subprocess.run([strip, *STRIP_FLAGS, "-o", target, source], check=True, timeout=timeout)

def row_label(name):
    return f"{name} (single CPU)" if name in MATMUL_WORKERS else name


def matmul_notes(name):
    if width := MATMUL_WORKERS.get(name):
        return (f"Hirsel submits {width} row blocks to one worker for the process run. "
                f"Rust creates and drops a {width}-worker Rayon pool each iteration. "
                f"Goose starts {width} workers at construction and joins them at checksum time. "
                "All workers share the measurement CPU.")


@contextmanager
def measurement_slot():
    with LOCK.open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def probe(pattern, command):
    # The capped launcher and this measurement process start before the timer.
    # Use spawn directly so Python's child pre-exec setup is outside the sample.
    marker = re.compile(pattern.encode())
    read_fd, write_fd = os.pipe()
    try:
        actions = [(os.POSIX_SPAWN_DUP2, write_fd, 1),
                   (os.POSIX_SPAWN_CLOSE, read_fd),
                   (os.POSIX_SPAWN_CLOSE, write_fd)]
        start = time.monotonic_ns()
        pid = os.posix_spawn(command[0], command, os.environ, file_actions=actions)
    finally:
        os.close(write_fd)
    observed = None
    with os.fdopen(read_fd, "rb") as stream:
        for line in stream:
            received = time.monotonic_ns()
            if observed is None and marker.fullmatch(line):
                observed = received - start
            sys.stderr.buffer.write(line)
    _, status = os.waitpid(pid, 0)
    exit_code = os.waitstatus_to_exitcode(status)
    if observed is None or exit_code:
        print(f"missing validated output, exit {exit_code}", file=sys.stderr)
        return 1
    print(observed)
    return 0


def stripped_image(binary, *, strip="strip"):
    with tempfile.TemporaryDirectory() as temp:
        output = Path(temp) / "stripped"
        strip_image(binary, output, strip=strip)
        return {"bytes": output.stat().st_size, "image_sha256": sha256(output),
                "binary_sha256": sha256(binary)}


def stripped_size(binary):
    return stripped_image(binary)["bytes"]


def startup(command, marker, log):
    with log.open("wb") as error:
        result = subprocess.run([ROOT / "tools/capped", sys.executable, __file__,
                                 "_probe", marker.decode(), *command],
                                stdout=subprocess.PIPE, stderr=error)
    return int(result.stdout) if result.returncode == 0 else None


def matches_output(result, marker):
    return result["returncode"] == 0 and any(
        re.fullmatch(marker, line) for line in result["stdout"].splitlines())


def matches_runtime_marker(output, marker, exact_output=False):
    lines = [output] if exact_output else output.splitlines(keepends=True)
    return any(re.fullmatch(marker, line) for line in lines)


def runtime(command, marker, directory, exact_output=False):
    result = core_measure.sample(command, directory)
    output = (directory / "stdout").read_bytes()
    if result["status"] == "ok" and not matches_runtime_marker(output, marker, exact_output):
        result["status"] = "wrong-output"
    return result


def arena_rows(root, config):
    for row in json.loads(config.read_text()):
        name = row["name"]
        if name in MOVED:
            continue
        prefix = re.escape(name).encode()
        native = root / f"{group(name)}-{root_mib(name)}"
        marker = prefix + f" checksum={row['checksum']} expected={row['checksum']} status=OK".encode()
        yield name, {
            "hirsel": ([native, config.name, name], marker + rb"\n"),
            **{side: ([root / side, config, name], prefix + rb": OK in [0-9.]+s\n")
               for side in ("rust", "goose")},
        }


def rows(root, arena, upstream):
    if arena:
        yield from arena_rows(root, root / "one-iteration.json")
        return
    yield "Hello", {side: ([root / f"{side}-hello"], HELLO) for side in SIDES}
    config = (upstream / "rebench.conf").read_text().split("# VMs have a name")[0]
    # Use the reference value on every iteration. The ports consume these
    # inputs in order at runtime and can also run a nonuniform sequence.
    inputs = {"Bounce": "50,50", "List": "15,15", "Permute": "6,6",
              "Queens": "88888888", "Richards": "10000,10000", "Sieve": "5000,5000",
              "Storage": "7,7", "Towers": "13,13"}
    for name, inner in re.findall(r"^            - (\w+):\n                extra_args: (\d+)$", config, re.M):
        workload_input = fixture(upstream) if name == "Json" else inputs.get(name)
        args = [workload_input] if workload_input is not None else []
        yield name, {
            side: ([root / f"{side}-harness", name, "1", inner, *args],
                   name.encode() + rb": iterations=1 runtime: \d+us\n" if side == "rust" else rb"verified\n")
            for side in SIDES
        }


def pool_rows(root, upstream):
    checksums = {"Json": 156, "Storage": 5461}
    for name, commands in rows(root, False, upstream):
        if name not in checksums:
            continue
        marker = f"verified checksum={checksums[name]}\n".encode()
        for side in ("hirsel", "goose"):
            _, _, *args = commands[side][0]
            commands[side] = ([root / f"{side}-pools", name + "Pool", *args], marker)
        _, _, *args = commands["rust"][0]
        row = name + "Pool"
        commands["rust"] = ([root / "rust-pool_index", row, *args],
                            row.encode() + rb": iterations=1 runtime: \d+us\n")
        yield name, commands


def matched_pool_rows(root, upstream):
    yield from ((name + "Pool", commands) for name, commands in pool_rows(root, upstream))
    for name, commands in rows(root, False, upstream):
        if name in {"CD", "DeltaBlue", "Havlak", "List", "Richards", "Towers"}:
            yield name, {
                side: ([root / f"{side}-pool_index", *command[1:]], marker)
                for side, (command, marker) in commands.items()
            }


# No port has an answer for these sizes. Each input has a known answer other
# than the pinned one: 1 step gives at most 200 bounces, pi(100) = 25, depth 6
# has 1365 nodes and 12 disks take 4095 moves.
UNSUPPORTED_SIZE = {"Mandelbrot": "499", "NBody": "2", "CD": "11", "Havlak": "2"}
WRONG_ANSWER_INPUT = {"Bounce": "1", "Permute": "5", "Sieve": "100", "Storage": "6", "Towers": "12"}
ANSWER_REFUSAL = {"hirsel": None, "goose": rb"benchmark verification failed|failed checksum=\d+",
                  "rust": rb"Benchmark failed with incorrect result"}


def upstream_test_sizes(upstream):
    config = (upstream / "test.conf").read_text().split("    test-somns:")[0]
    sizes = {name: tuple(re.findall(r"\d+", value)) for name, value in re.findall(
        r"^            - (\w+):\n                (?:extra_args|input_sizes): (.+)$", config, re.M)}
    if sorted(sizes) != sorted(EXPECTED["AWFY original"]) or not all(sizes.values()):
        raise ValueError("upstream test.conf must size each original AWFY workload")
    return sizes


def answer_cases(directory, upstream):
    """Every AWFY workload row an image in `directory` serves, original and pool/index."""
    return [*((name, commands) for name, commands in rows(directory, False, upstream) if name != "Hello"),
            *matched_pool_rows(directory, upstream)]


def case_images(cases, sides=SIDES):
    """The built workload images that `cases` would time on `sides`."""
    return {commands[side][0][0] for name, commands in cases if name != "Hello" for side in sides
            if commands[side][0][0].is_file()}


def answer_controls(directory, upstream, images):
    """Admit `images` to timing only after each verifies every upstream test size and refuses wrong answers.

    Every caller that times AWFY images runs this on the exact files it will time, before its first sample.
    `images` names built images in `directory`, or maps each to the executable that stands in for it.
    """
    if not images:
        return {}
    sizes = upstream_test_sizes(upstream)
    pairs = images.items() if isinstance(images, dict) else ((image, image) for image in images)
    wanted = {Path(image).resolve(): Path(executable).resolve() for image, executable in pairs}
    controls = {}
    for name, commands in answer_cases(directory, upstream):
        for side, ((binary, row, _, _, *args), marker) in commands.items():
            if binary.resolve() not in wanted:
                continue
            workload = name.removesuffix("Pool")
            _, runs = controls.setdefault(wanted[binary.resolve()], (side, {}))
            runs.update({(row, size, *args): (True, marker) for size in sizes[workload]})
            if workload in UNSUPPORTED_SIZE:
                runs[(row, UNSUPPORTED_SIZE[workload], *args)] = (False, marker)
            if workload in WRONG_ANSWER_INPUT:
                runs[(row, "1", WRONG_ANSWER_INPUT[workload])] = (False, marker)
    failures = [f"{image}: not an AWFY workload image in {directory}"
                for image, executable in sorted(wanted.items()) if executable not in controls]
    failures += [f"{binary.name}: no wrong-answer control" for binary, (_, runs) in controls.items()
                 if all(accept for accept, _ in runs.values())]
    env = {**os.environ, "HIRSEL_MEMORY_LIMIT": "2G", "HIRSEL_JOBS": "1"}
    for binary, (side, runs) in controls.items():
        refusal = ANSWER_REFUSAL[side]
        for (row, inner, *args), (accept, marker) in runs.items():
            run = subprocess.run([ROOT / "tools/capped", binary, row, "1", inner, *args],
                                 cwd=directory, env=env, capture_output=True)
            verified = any(re.fullmatch(marker, line) for line in run.stdout.splitlines(keepends=True))
            if accept:
                passed = run.returncode == 0 and verified
            else:
                passed = (run.returncode == 1 and not verified
                          and (refusal is None or re.search(refusal, run.stdout + run.stderr) is not None))
            if not passed:
                shown = " ".join([row, inner, *(arg if len(arg) < 20 else arg[:16] + "..." for arg in args)])
                failures.append(f"{binary.name} {shown}: expected {'a verified answer' if accept else 'an answer refusal'},"
                                f" got exit {run.returncode}")
    if failures:
        raise ValueError("AWFY answer controls failed:\n" + "\n".join(failures))
    return {binary.name: len(runs) for binary, (_, runs) in controls.items()}


def control_located(upstream, located):
    """Run `answer_controls` on (directory, image) pairs, once per directory."""
    grouped = {}
    for directory, image in located:
        grouped.setdefault(Path(directory), set()).add(image)
    for directory, images in grouped.items():
        answer_controls(directory, upstream, images)


def runtime_cases(suite, directory, upstream):
    if suite == "pool":
        yield from matched_pool_rows(directory, upstream)
    else:
        yield from ((name, commands) for name, commands in rows(directory, suite == "arena", upstream)
                    if name != "Hello")


def size_board(build, upstream, *, strip="strip"):
    """Verify the original AWFY inputs and compare each fresh harness once."""
    originals = [(name, commands) for name, commands in rows(build, False, upstream) if name != "Hello"]
    if len(originals) != 14 or len({name for name, _ in originals}) != 14:
        raise ValueError("the size board requires the 14 original AWFY workloads")
    env = {**os.environ, "HIRSEL_MEMORY_LIMIT": "2G", "HIRSEL_JOBS": "1"}
    for name, commands in originals:
        for side, (command, marker) in commands.items():
            run = subprocess.run([ROOT / "tools/capped", *command], cwd=build,
                                 env=env, capture_output=True)
            if run.returncode:
                stderr = run.stderr.decode(errors="replace").strip()
                raise ValueError(f"{side} {name} exited {run.returncode}: {stderr[-2000:]}")
            if not any(re.fullmatch(marker, line) for line in run.stdout.splitlines(keepends=True)):
                raise ValueError(f"{side} did not verify {name}")
    return verified_sizes(build, [name for name, _ in originals], strip=strip)


def verified_sizes(build, names, *, strip="strip"):
    images = {side: stripped_image(build / f"{side}-harness", strip=strip) for side in SIDES}
    sizes = {side: image["bytes"] for side, image in images.items()}
    strip_version = subprocess.check_output([strip, "--version"], text=True).splitlines()[0]
    return {"verified_workloads": names, "stripped_bytes": sizes, "images": images,
            "strip_version": strip_version, "strip_flags": list(STRIP_FLAGS),
            "hirsel_over_rust": sizes["hirsel"] / sizes["rust"],
            "hirsel_over_goose": sizes["hirsel"] / sizes["goose"]}


def write_results(out, results):
    target = out / "samples.json"
    temporary = target.with_suffix(".tmp")
    temporary.write_text(json.dumps(results, indent=2) + "\n")
    temporary.replace(target)


def main():
    if len(sys.argv) > 1 and sys.argv[1] == "_probe":
        return probe(sys.argv[2], sys.argv[3:])
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("build", type=Path)
    parser.add_argument("out", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--arena", action="store_true")
    mode.add_argument("--pool", action="store_true", help="sample only the matched Json and Storage pools")
    mode.add_argument("--size-board", action="store_true",
                      help="verify fresh original-14 harnesses and compare their stripped sizes once")
    parser.add_argument("--sides", nargs="+", choices=SIDES, default=SIDES,
                        help="reuse unchanged comparison samples when measuring another toolchain")
    parser.add_argument("--upstream", type=Path)
    parser.add_argument("--only", nargs="+")
    add_cpu_sets(parser)
    args = parser.parse_args()
    validate_cpu_sets(parser, args)
    siblings = sibling_cpus(args.measure_cpus[:1])
    os.sched_setaffinity(0, args.build_cpus)
    if not args.arena and args.upstream is None:
        parser.error("--upstream is required for the AWFY workload sizes")
    out = args.out.resolve()
    if out.is_relative_to(ROOT):
        parser.error("use an evidence directory outside the repo")
    if args.size_board and (args.only or set(args.sides) != set(SIDES)):
        parser.error("the size board requires all original workloads on all three sides")
    cases = None if args.size_board else selected_cases(parser, args)
    if cases and not args.arena:
        try:
            answer_controls(args.build.resolve(), args.upstream.resolve(), case_images(cases.items(), args.sides))
        except (OSError, ValueError) as error:
            parser.exit(1, f"{error}\n")
    with measurement_slot():
        os.sched_setaffinity(0, {args.measure_cpus[0]})
        out.mkdir(parents=True, exist_ok=False)
        return collect(args, out, siblings, cases)


def selected_cases(parser, args):
    build = args.build.resolve()
    upstream = args.upstream.resolve() if args.upstream else None
    cases = dict(pool_rows(build, upstream) if args.pool else rows(build, args.arena, upstream))
    if args.only and set(args.only) - cases.keys():
        parser.error("unknown benchmark selection")
    return {name: commands for name, commands in cases.items() if not args.only or name in args.only}


def collect(args, out, siblings, cases):
    if args.size_board:
        with smt_activity(siblings, "AWFY original size checks") as busy:
            result = size_board(args.build.resolve(), args.upstream.resolve())
        result["smt_busy_percent"] = busy
        write_results(out, result)
        print(json.dumps(result, indent=2))
        return 0
    os.environ.update(HIRSEL_MEMORY_LIMIT="2G", HIRSEL_JOBS="1")
    os.chdir(args.build.resolve())
    sizes = {}
    results = {}
    for name, commands in cases.items():
        result = results.setdefault(name, {})
        for side in args.sides:
            command, marker = commands[side]
            binary = command[0]
            if not binary.is_file():
                result[side] = {"status": "missing-binary"}
                continue
            if binary not in sizes:
                sizes[binary] = stripped_size(binary)
            stem = f"{name.replace('::', '-')}-{side}"
            invocation = list(map(str, command))
            observed = result[side] = {"stripped_bytes": sizes[binary], "status": "ok"}
            if not args.arena and name != "Hello":
                with smt_activity(siblings, f"{name}/{side}") as busy:
                    observed.update(runtime(invocation, marker, out / stem,
                                            exact_output=args.pool and side != "rust"))
                observed["smt_busy_percent"] = busy
            if not args.pool:
                with smt_activity(siblings, f"{name}/{side} startup") as busy:
                    observed["startup_ns"] = startup(invocation, marker, out / f"{stem}-startup.log")
                observed["startup_smt_busy_percent"] = busy
                if observed["startup_ns"] is None and observed["status"] == "ok":
                    observed["status"] = "wrong-startup-output"
            print(name, side, observed["status"], flush=True)
            write_results(out, results)
    return 0 if results and all(s["status"] == "ok" for row in results.values() for s in row.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())
