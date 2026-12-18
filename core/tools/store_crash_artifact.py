#!/usr/bin/env python3
"""Build a Store crash executable."""

import argparse
import json
import os
from pathlib import Path
import tempfile

from store_crash_tests import CRASH_LIMIT, build_crash


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--backend', required=True, choices=('cranelift', 'llvm', 'llvm-release'))
    parser.add_argument('--output', required=True, type=Path)
    parser.add_argument('--compiler', required=True, type=Path)
    parser.add_argument('--runtime', required=True, type=Path)
    parser.add_argument('--entry', required=True)
    parser.add_argument('--corpus', choices=('disk', 'journal'), required=True)
    parser.add_argument('--limit', type=int, default=CRASH_LIMIT)
    args = parser.parse_args()

    from store_tests import crash_inputs, inputs

    root = Path(__file__).resolve().parents[2]
    with tempfile.TemporaryDirectory(dir=os.environ['BUCK_SCRATCH_PATH']) as tmp:
        work = Path(tmp).resolve()
        manifest = work / 'inputs.json'
        corpus = crash_inputs(root) if args.corpus == 'journal' else inputs(root, tests=True)
        manifest.write_text(json.dumps(corpus))
        env = dict(os.environ, XDG_DATA_HOME=str(work / 'data'), XDG_CACHE_HOME=str(work / 'cache'))
        build_crash(root, args.compiler, args.runtime, None, manifest, work,
                    args.backend, args.entry, env, 'store_crash.c', args.limit, output=args.output)


if __name__ == '__main__':
    main()
