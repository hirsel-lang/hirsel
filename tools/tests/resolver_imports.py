#!/usr/bin/env python3
"""The private lookup object may only acquire and release the system list."""
import os
from pathlib import Path
import subprocess


def check(platform, prefix):
    archive = os.environ['RESOLVER_' + platform]
    nm = Path(os.environ['LLVM_SYS_231_PREFIX']) / 'bin/llvm-nm'
    rows = subprocess.check_output(
        [nm, '--extern-only', '--print-file-name', '--format=posix', archive], text=True)
    actual = sorted(line.split(']: ', 1)[1].rsplit(' ', 3)[:2] for line in rows.splitlines())
    expected = sorted([prefix + stem + name, kind] for stem, kind in [('', 'U'), ('hs_', 'T')]
                      for name in ('freeaddrinfo', 'getaddrinfo'))
    if actual != expected:
        raise SystemExit(f'{platform}: expected {expected}, found {actual}')
    print(f'{platform} resolver imports and definitions checked')


for target in ('X86_64', 'AARCH64'):
    check(target, '')
for target in ('DARWIN', 'IOS', 'IOS_SIM'):
    check(target, '_')
