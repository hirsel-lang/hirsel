#!/usr/bin/env python3
"""Packaging refusal law: a release toolchain package whose configured dependencies include a
`hirsel_fault_laws` artifact fails analysis, naming the configured component.

The refusal cases exist under `-c hirsel.fault_packaging_test=true` (tools/buck2/toolchain_dist.bzl):
one packages the law compiler, one a law runtime archive beside the production compiler. Each must
be refused for its own input. The production base analyses under the same configuration, so a
refusal is never the flag's doing. Analysis only: nothing is built.
"""

import argparse
from pathlib import Path
import subprocess

ROOT = Path(__file__).resolve().parents[2]
BUCK2 = ROOT / '.buck2/bin/buck2'
CONFIG = ['-c', 'hirsel.fault_packaging_test=true']
REFUSAL = 'release package includes hirsel_fault_laws'
CASES = {
    '//:hirsel-toolchain-fault-refusal-cli': 'hirsel-cli-bin',
    '//:hirsel-toolchain-fault-refusal-runtime': 'hirsel-rt-host',
}


def analyse(target):
    return subprocess.run([str(BUCK2), 'audit', 'providers', *CONFIG, target],
                          cwd=ROOT, capture_output=True, text=True)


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
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
