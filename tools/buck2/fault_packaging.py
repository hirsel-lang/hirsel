#!/usr/bin/env python3
"""Packaging refusal law: a release toolchain package whose configured dependencies include a
`hirsel_fault_laws` artifact fails analysis, naming the configured component.

The refusal cases exist under `-c hirsel.fault_packaging_test=true` (tools/buck2/toolchain_dist.bzl):
they package the law compiler, a law runtime, and a runtime with a bundled provider. Each must
be refused for its own input. The production base analyses under the same configuration,
and its shipped runtime archive has no private hook references or definitions.
"""

import argparse
import json
import os
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
BUCK2 = ROOT / '.buck2/bin/buck2'
CONFIG = ['-c', 'hirsel.fault_packaging_test=true']
REFUSAL = 'release package includes hirsel_fault_laws'
HOOKS = ('hirsel_fault_law_', 'hirsel_test_platform', 'hirsel_core_test_hold')
RELEASE = '//:desktop-runtime-archives[x86_64]'
LAW = '//:core-std-host-runtime[x86_64]'
LLVM = '//tools/buck2/native-toolchain:llvm'
CASES = {
    '//:hirsel-toolchain-fault-refusal-cli': 'hirsel-fault-laws',
    '//:hirsel-toolchain-fault-refusal-runtime': 'hirsel-rt-host',
    '//:hirsel-toolchain-fault-refusal-fixture': 'hirsel-rt-host',
}


def analyse(target):
    return subprocess.run([str(BUCK2), 'audit', 'providers', *CONFIG, target],
                          cwd=ROOT, capture_output=True, text=True)


def check_archive_symbols():
    output = subprocess.check_output(
        [str(BUCK2), 'build', '--show-full-json-output', RELEASE, LAW, LLVM],
        cwd=ROOT, text=True)
    paths = {target.removeprefix('root'): Path(path) for target, path in json.loads(output).items()}
    llvm = paths[LLVM]
    environment = os.environ | {'LD_LIBRARY_PATH': str(llvm / 'lib')}

    def hooks(archive, *options):
        symbols = subprocess.check_output(
            [llvm / 'bin/llvm-nm', '--quiet', *options, paths[archive]],
            cwd=ROOT, env=environment, text=True)
        return {line.split()[-1] for line in symbols.splitlines()
                if line.strip() and any(hook in line for hook in HOOKS)}

    if leaked := hooks(RELEASE):
        raise SystemExit(f'fault-packaging: {RELEASE} contains private fault symbols: {sorted(leaked)}')
    if 'hirsel_fault_law_fixture_start' not in hooks(LAW, '--defined-only'):
        raise SystemExit(f'fault-packaging: {LAW} lacks its fixture startup definition')


def main():
    argparse.ArgumentParser(description=__doc__).parse_args()
    control = analyse('//:hirsel-toolchain-base')
    if control.returncode:
        raise SystemExit(f'fault-packaging: the production package no longer analyses:\n{control.stderr}')
    for target, artifact in CASES.items():
        refused = analyse(target)
        named = [line for line in refused.stderr.splitlines() if REFUSAL in line]
        if not refused.returncode or not any(artifact in line for line in named):
            raise SystemExit(f'fault-packaging: {target} was not refused for its {artifact} input:\n{refused.stderr}')
    check_archive_symbols()
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
