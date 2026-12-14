#!/usr/bin/env python3
"""Run the @test laws of compiler/ workspace members with the dev compiler.

    compiler_laws.py COMPILER MEMBER...

Each member's laws run from source (core/ as the libraries, HIRSEL_CORE_RT_ARCHIVE
as the runtime) in a private store and cache. The gate fails unless every @test
its test sources declare was executed and passed.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'core/tools'))
from scratch_xdg import scratch_xdg  # noqa: E402
from tools.lib import hcfg  # noqa: E402

ROOT = Path(__file__).resolve().parents[2]
WORKSPACE = ROOT / 'compiler'


def declared(compiler, member):
    """The definitions of the @test laws in the member's test sources."""
    manifest = hcfg.read(WORKSPACE / member / 'hirsel.hcfg', 'pkg_v1.Package', compiler)
    identity = f"{manifest['name']}@{manifest['version'].split('.')[0]}"
    tests = hcfg.option(manifest['tests'])
    names = set()
    for file, module in tests['sources'] if tests else []:
        text = (WORKSPACE / member / file).read_text()
        names.update(f'{identity}/{module}/{name}' for name in re.findall(r'^@test\s+fn\s+(\w+)', text, re.M))
    return names


def run(compiler, runtime, member, scratch):
    expected = declared(compiler, member)
    if not expected:
        return [f'{member}: its test sources declare no @test']
    command = [compiler, 'test', str(WORKSPACE / member), '--runtime', runtime,
               '--libraries', str(ROOT / 'core'), '--store', str(scratch / 'store'),
               '--test-cache', str(scratch / 'test-cache'), '--test-timeout', '300', '--json']
    env = os.environ | scratch_xdg(scratch / 'cache', scratch / 'state')
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, text=True)
    try:
        rows = json.loads(result.stdout)['result']['tests']
    except (ValueError, KeyError, TypeError):
        return [f'{member}: exit {result.returncode} without a test report']
    problems = [f"{member}: {row['definition']} {row['source']} passed={row.get('passed')}"
                for row in rows if row['source'] != 'executed' or row.get('passed') is not True]
    missing = expected - {row['definition'] for row in rows}
    problems += [f'{member}: {name} did not run' for name in sorted(missing)]
    print(f'{member}: {sum(row["source"] == "executed" and row.get("passed") is True for row in rows)} laws passed')
    if result.returncode and not problems:
        problems.append(f'{member}: exit {result.returncode}')
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('compiler', type=Path)
    parser.add_argument('members', nargs='+')
    args = parser.parse_args()
    runtime = str(Path(os.environ['HIRSEL_CORE_RT_ARCHIVE']).resolve())
    problems = []
    with tempfile.TemporaryDirectory(prefix='compiler-laws-') as scratch:
        for member in args.members:
            problems += run(str(args.compiler.resolve()), runtime, member, Path(scratch) / member)
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main())
