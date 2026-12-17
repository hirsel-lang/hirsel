"""Build the read-only operator observer beside the native fleet client."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess


def compile_reader(kit, out, runner=()):
    source = out / 'receipt'
    source.mkdir(mode=0o700)
    for name in ('hirsel.hcfg', 'main.hirsel'):
        shutil.copyfile(Path(__file__).with_name(name), source / name)
    reader = out / 'fleet-receipt'
    subprocess.run([*runner, kit / 'hirsel', 'build', source, '--backend', 'cranelift', '-o', reader],
                   cwd=out, check=True)
    return reader


def build(kit, out, runner):
    reader = compile_reader(kit, out, runner)
    with reader.open('rb') as binary:
        digest = hashlib.file_digest(binary, 'sha256').hexdigest()
    inventory = hashlib.sha256((kit.parent / 'kit.sha256').read_bytes()).hexdigest()
    reader.with_suffix('.json').write_text(json.dumps(dict(kit=inventory, sha256=digest)) + '\n')
    print(reader)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('kit', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--runner', type=Path)
    args = parser.parse_args()
    build(args.kit.resolve(), args.out.resolve(), [args.runner.resolve()] if args.runner else [])
