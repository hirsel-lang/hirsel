"""Local-only runner for Python laws that need the verified local development binding.

Run: python3 -B tools/tests/development_suite.py

These laws read the installed development binding from the host cache and the
pinned Darwin downloads under native-kit/downloads. Buck gates give each script
test a private XDG_CACHE_HOME, and hosted CI has no development input yet, so
neither can run them. Reuse this command once empty-cache CI inputs exist.

tools/check_test_runners.py reads SUITE as the runner of these files. Each file
runs in its own process. The run fails closed on a missing development state, a
file with no test bodies, any skip, failure, error or unexpected success.
"""
import importlib
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parents[2]

SUITE = (
    "tools/self-hosting/resolver_nss_laws.py",
    "tools/self-hosting/resolver_row_laws.py",
    "tools/tests/resolver_build_cache.py",
    "tools/tests/split_bytes_cache.py",
    "tools/tests/test_build_cache_trust.py",
    "tools/tests/test_darwin_link_trust.py",
    "tools/tests/test_dev_identity_cache.py",
    "tools/tests/test_native_build_cache.py",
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
    if sys.argv[1:2] == ["--one"] and len(sys.argv) == 3 and sys.argv[2] in SUITE:
        return run_one(sys.argv[2])
    if sys.argv[1:]:
        print(f"usage: {sys.argv[0]}", file=sys.stderr)
        return 2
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
              "build it with python3 tools/buck2/prepare.py", file=sys.stderr)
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
