#!/usr/bin/env python3
"""Build the wire protocol fixtures from the current checkout's core and std.

The fixtures are the workspace member core/programs/wire; `hirsel build` resolves
its manifest, so this script names only entries, limits and grants.
"""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--runtime', type=Path)
    parser.add_argument('--fault-install', type=Path,
                        help='private installation for admission outcome faults')
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--backend', choices=['direct'], required=True)
    parser.add_argument('--release', action='store_true')
    parser.add_argument('--cc', type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--admission-only', action='store_const', dest='fixture', const='admission')
    mode.add_argument('--migration-only', action='store_const', dest='fixture', const='migration')
    parser.add_argument('--libraries', type=Path, default=ROOT / 'core',
                        help='library root whose programs/wire is built (default: the checkout)')
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    name = args.fixture or 'main'
    entry = 'echo' if name == 'main' else name
    limit = 268435456 if name == 'main' else 1610612736
    libraries = args.libraries.resolve()
    stem = f'{name}-{args.backend}'
    fault = args.fault_install and name == 'admission'
    compiler = args.fault_install / 'hirsel' if fault else args.compiler
    command = [str(compiler.resolve()), 'build', 'programs/wire',
               '--libraries', str(libraries), '--source-core', '--package-store', str(libraries / 'vendor'),
               '--entry', f'hirsel.ai/wire@1/{entry}/main', '--backend', args.backend,
               '--set', f'build.root_limit={limit}', '--grant', 'Clock', '--grant', 'Tasks',
               '--grant', 'Net=Listen 127.0.0.1/32 0-65535', '--json']
    if not fault:
        if args.runtime:
            command.extend(['--runtime', str(args.runtime.resolve())])
        if args.cc:
            command.extend(['--cc', str(args.cc.resolve())])
    if name != 'migration':
        command.extend(['--grant', 'Stdout'])
    if name != 'main':
        command.extend(['--grant', 'Random', '--grant', 'Telemetry'])
    if name == 'migration':
        (output / 'migration-store').mkdir(exist_ok=True)
        command.extend(['--grant', 'Process', '--grant', 'Stderr', '--dir', str(output / 'migration-store')])
    if args.release:
        command.append('--release')
    # Direct emits beneath its working directory. Publish only a verified executable.
    with TemporaryDirectory(prefix='wire-build-', dir=libraries) as scratch:
        artifact = Path(scratch) / stem
        command.extend(['-o', str(artifact.relative_to(libraries))])
        result = subprocess.run(command, cwd=libraries, capture_output=True, text=True)
        (output / (stem + '.json')).write_text(result.stdout)
        (output / (stem + '.stderr')).write_text(result.stderr)
        # A request-record hit reports linked: false; its executable is still at -o.
        try:
            envelope = json.loads(result.stdout)
            report = envelope['result']
            built = (report.get('accepted') is True and envelope.get('error') is None
                     and (libraries / report['native']['executable']) == artifact)
        except (ValueError, AttributeError, KeyError, TypeError):
            built = False
        if result.returncode or not built or not artifact.is_file():
            print(result.stdout + result.stderr)
            return 1
        shutil.copy2(artifact, output / stem)
    print(output / stem, flush=True)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
