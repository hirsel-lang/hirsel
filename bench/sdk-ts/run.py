"""Measure the shipped Node SDK against a scripted Wire peer. Run from a prepared checkout."""
import argparse
import json
import os
from pathlib import Path
from statistics import median
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'core/tools'))
import sdk_package

TARGETS = ['//:hirsel-cli-bin-hirsel', '//:core-driver-runtime-pic']


def emit(compiler, runtime, work):
    fixture = ROOT / sdk_package.CLIENT / 'tests/packed_consumer.hirsel'
    app, libraries = sdk_package.stage_place(ROOT, work, fixture)
    executable = work / 'place'
    subprocess.run([compiler, 'build', app, '--libraries', libraries, '--source-std', '--cc', ROOT / 'tools/buck2/toolchains/llvm-files/bin/clang',
                    '--runtime', runtime,
                    '--entry', 'local/sdk_test@1/packed_consumer/main', '--grant', 'Stdout', '--grant', 'Clock',
                    '--grant', 'Random', '--grant', 'Tasks', '--grant', 'Telemetry', '--store',
                    Path.home() / '.cache/hirsel/store', '-o', executable], check=True)
    subprocess.run([compiler, 'sdk', 'ts', executable, '-o', work / 'generated'], check=True)
    (work / 'payload.bin').write_bytes(subprocess.check_output([executable]))


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--profile-dir', type=Path, help='collect an additional Node CPU profile per workload')
    args = parser.parse_args()
    jobs = 2 if os.getloadavg()[0] > 24 else 4
    built = subprocess.check_output([ROOT / 'tools/capped', ROOT / '.buck2/bin/buck2', 'build', f'-j{jobs}',
                                     '--target-platforms', '//tools/buck2:release', '--show-json-output',
                                     *TARGETS], cwd=ROOT, text=True)
    outputs = json.loads(built)
    compiler, runtime = [ROOT / outputs['root' + t] for t in TARGETS]
    with tempfile.TemporaryDirectory(prefix='sdk-ts-') as tmp:
        consumer = Path(tmp)
        emit(compiler, runtime, consumer)
        for kind in ('compute', 'transact'):
            command = ['node', Path(__file__).with_name('loopback.mjs'), consumer, kind]
            rounds = []
            for _ in range(3):
                result = json.loads(subprocess.check_output(command, text=True))
                print(json.dumps(result), flush=True)
                rounds.append(result)
            print(json.dumps({'workload': kind, 'median': {key: median(r[key] for r in rounds)
                  for key in result if key.endswith(('_per_call', '_per_second'))}}), flush=True)
            if args.profile_dir:
                args.profile_dir.mkdir(parents=True, exist_ok=True)
                subprocess.run([command[0], '--cpu-prof', f'--cpu-prof-dir={args.profile_dir.resolve()}',
                                f'--cpu-prof-name={kind}.cpuprofile', *command[1:]], check=True)


if __name__ == '__main__':
    run()
