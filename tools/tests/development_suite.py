"""Local-only runner for Python laws that need the verified local development binding.

Run with --hirsel PATH or HIRSEL_BIN to use a staged native kit. The resolver
laws still require the local development binding. Darwin requires the pinned
downloads in native-kit/downloads. The fresh checkout law needs git.

tools/check_test_runners.py reads SUITE as the runner of these files. Each file
runs in its own process. The run fails closed on a missing development state, a
file with no test bodies, any skip, failure, error or unexpected success.
"""
import argparse
import importlib
import os
from pathlib import Path
import subprocess
import sys
import unittest

from _support.harness import hirsel_argument

ROOT = Path(__file__).resolve().parents[2]

SUITE = (
    "tools/self-hosting/resolver_nss_laws.py",
    "tools/self-hosting/resolver_row_laws.py",
    "tools/tests/fresh_worktree.py",
    "tools/tests/resolver_build_cache.py",
    "tools/tests/split_bytes_cache.py",
    "tools/tests/test_darwin_link_trust.py",
)


def run_one(relative):
    path = ROOT / relative
    sys.path.insert(0, str(ROOT))
    if path.parent.name == "tests":
        name = "tools.tests." + path.stem
    else:
        sys.path.insert(0, str(path.parent))
        name = path.stem
    tests = unittest.defaultTestLoader.loadTestsFromModule(importlib.import_module(name))
    result = unittest.TextTestRunner(verbosity=2).run(tests)
    problems = [f"{len(result.failures) + len(result.errors)} failed"] if result.failures or result.errors else []
    problems += [f"skipped {test.id()}: {reason}" for test, reason in result.skipped]
    problems += [f"unexpected success {test.id()}" for test in result.unexpectedSuccesses]
    problems += [f"expected failure {test.id()}" for test, _ in result.expectedFailures]
    if not result.testsRun:
        problems.append("no test bodies ran")
    for problem in problems:
        print(f"development-suite: {relative}: {problem}", file=sys.stderr)
    return 1 if problems else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    hirsel_argument(parser)
    parser.add_argument("--one", choices=SUITE)
    args = parser.parse_args()
    if args.compiler:
        os.environ["HIRSEL_BIN"] = os.environ["HIRSEL_STAGED_BIN"] = str(args.compiler.resolve())
    if args.one:
        return run_one(args.one)
    sys.path.insert(0, str(ROOT))
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused

    try:
        state = development.state_path()
    except Refused as error:
        print(f"development-suite: {error}", file=sys.stderr)
        return 1
    if state.is_symlink() or not state.is_dir():
        print(f"development-suite: missing development binding {state}; "
              "install it with python3 -B -m tools.compiler_cycle.development --inputs DIR", file=sys.stderr)
        return 1
    failed = []
    for relative in SUITE:
        print(f"development-suite: {relative}", file=sys.stderr, flush=True)
        if subprocess.run([sys.executable, "-B", __file__, "--one", relative], cwd=ROOT).returncode:
            failed.append(relative)
    print(f"development-suite: {len(SUITE) - len(failed)}/{len(SUITE)} files passed", file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
