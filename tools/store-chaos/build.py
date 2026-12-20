"""Build the signed Bucket fixture and controller with a Store-capable driver."""
import argparse
import json
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT / 'core/tools'))
from store_tests import inputs

BUCKET_NET = (
    'Net=Resolve localhost;Resolve fly.storage.tigris.dev;'
    'Connect 127.0.0.1/32 1-65535;Connect ::1/128 1-65535;'
    'Connect 0.0.0.0/0 443-443;Connect ::/0 443-443;'
    'Tls localhost 1-65535 System;Tls fly.storage.tigris.dev 443-443 System'
)


def build_oracle(compiler, output, target=None):
    with tempfile.TemporaryDirectory(dir=ROOT) as temp:
        binary = Path(temp) / 'store-chaos'
        cmd = [compiler, 'build', 'tools/store-chaos', '--frozen', '--backend', 'direct',
               '--no-debug-bundle', '-o', binary.relative_to(ROOT)]
        if target:
            cmd.extend(['--target', target])
        subprocess.run(cmd, cwd=ROOT, check=True)
        shutil.move(binary, output / 'store-chaos')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('hirsel', type=Path)
    p.add_argument('output', type=Path)
    p.add_argument('--target')
    p.add_argument('--runtime', type=Path)
    p.add_argument('--cc')
    p.add_argument('--bucket', action='store_true', required=True)
    args = p.parse_args()
    build_oracle(args.hirsel, args.output.resolve().parent, args.target)
    corpus = inputs(ROOT)
    provider = ROOT / 'core/programs/local_bucket/provider_lincheck.hirsel'
    for source in (provider, HERE / 'bucket_fixture.hirsel'):
        corpus['packages'][-1]['sources'].append(dict(file=str(source), modules=['store'], signatures=False))
    grants = ('Clock', 'Random', 'Tasks', 'Stdout', 'Stdin',
              'Secret:root=env:AWS_SECRET_ACCESS_KEY kdf', BUCKET_NET)
    with tempfile.TemporaryDirectory() as tmp:
        manifest = Path(tmp) / 'inputs.json'
        manifest.write_text(json.dumps(corpus))
        cmd = [args.hirsel, 'build', '--inputs', manifest, '--entry', 'store@1/store/chaos_bucket_main',
               '--source-core', '--source-std', '--set', 'build.root_limit=1073741824',
               '--set', 'build.workers=2', '-o', args.output]
        for grant in grants:
            cmd.extend(['--grant', grant])
        if args.runtime:
            cmd.extend(['--runtime', args.runtime])
        if args.cc:
            cmd.extend(['--cc', args.cc])
        if args.target:
            cmd.extend(['--target', args.target])
        subprocess.run(cmd, cwd=ROOT, check=True)


if __name__ == '__main__':
    main()
