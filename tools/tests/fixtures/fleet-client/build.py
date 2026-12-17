"""Build the holder and its native client in a fresh directory using one supplied kit."""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess


def build(kit, out, runner):
    def hirsel(*args):
        subprocess.run([*runner, kit / 'hirsel', *args], cwd=out, check=True)

    def package(source, dest):
        dest.mkdir()
        for path in [source / 'hirsel.hcfg', *source.glob('*.hirsel')]:
            shutil.copyfile(path, dest / path.name)

    fixture = Path(__file__).resolve().parent
    out.mkdir(mode=0o700)
    package(fixture.with_name('fleet-holder'), out / 'holder')
    hirsel('build', out / 'holder', '--backend', 'cranelift', '--entry', 'local/holder@1/main/main',
           '--dir', 'live', '--grant', 'Clock', '--grant', 'Random', '--grant', 'Tasks', '-o', out / 'place')
    workspace = out / 'workspace'
    workspace.mkdir()
    hirsel('sdk', 'hirsel', out / 'place', '-o', workspace / 'place_sdk')
    package(fixture, workspace / 'client')
    (workspace / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["place_sdk", "client"])\n')
    client = out / 'fleet-client'
    hirsel('build', workspace / 'client', '--backend', 'cranelift', '-o', client)
    # Detect accidental restaging. Compiler checks the independent receipt.
    with client.open('rb') as binary:
        digest = hashlib.file_digest(binary, 'sha256').hexdigest()
    inventory = hashlib.sha256((kit.parent / 'kit.sha256').read_bytes()).hexdigest()
    client.with_suffix('.json').write_text(json.dumps(dict(kit=inventory, sha256=digest)) + '\n')
    print(client)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('kit', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--runner', type=Path, help='prefix each CLI invocation with this executable')
    args = parser.parse_args()
    build(args.kit.resolve(), args.out.resolve(), [args.runner.resolve()] if args.runner else [])
