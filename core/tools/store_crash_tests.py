#!/usr/bin/env python3
"""Build and run compiled Store clean and damaged crash cuts."""
import argparse
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import tempfile
from fault_fixture import checked, fixture_compiler, qualify_fixture_image, run_fixture

SCENARIOS = ('checkpoint', 'gap', 'oversize', 'schema', 'refusal', 'genesis', 'branches', 'migrate', 'install', 'read-only', 'index-build', 'catch-up',
             'publication-retain', 'publication-release')
CRASH_LIMIT = 64 * 1024 * 1024
DECODE_COMPONENT = 'libhirsel_data_decode_component.a'
JOURNAL_SCENARIOS = ('journal', 'journal-group', 'journal-rotate', 'journal-place-split',
                     'journal-place-idle', 'journal-fork', 'journal-tail')
SECTOR_KINDS = {'first-append': 'Partial', 'later-append': 'Partial', 'straddle': 'Old'}
SECTOR_SEEDS = range(5)
NIGHTLY_SEEDS = 4


def run_cuts(executable, engine, env=None, scenarios=SCENARIOS):
    rows = []
    for scenario in scenarios:
        count, _ = count_cuts(executable, scenario, engine, env)
        cuts = range(count + 1)
        for cut in cuts:
            checked([str(executable), scenario, str(cut)], env, engine=engine, fixture=True)
        rows.append(dict(scenario=scenario, mutations=count, cuts=len(cuts), passed=True))
        print(f'{engine} crash {scenario}: cuts 0–{count} passed', flush=True)
    return rows


LATE_SCENARIOS = ('late-group', 'late-group-failed', 'late-follow', 'late-follow-failed', 'late-cut', 'late-genesis')
NO_CUT = 2**64 - 1


def late_writes(executable, engine, env, scenarios=LATE_SCENARIOS):
    rows = []
    for scenario in scenarios:
        result = checked([str(executable), scenario, 'count'], env, engine=engine, fixture=True)
        match = re.fullmatch(r'points ([0-9]+)\n', result.stdout)
        if match is None or int(match[1]) < 2:
            raise RuntimeError(f'{scenario}: no schedule points: {result.stdout!r}')
        points = int(match[1])
        schedules = 0
        for readable in range(1, points + 1):
            expected = len({readable + 1, points + 1}) * (points - readable + 3)
            ran = checked([str(executable), scenario, f'sweep:{readable}:{points}'], env, engine=engine, fixture=True)
            count = re.fullmatch(r'schedules ([0-9]+)\n', ran.stdout)
            if count is None or int(count[1]) != expected:
                raise RuntimeError(f'{scenario} sweep:{readable}:{points}: expected {expected} schedules, got {ran.stdout!r}')
            schedules += expected
        rows.append(dict(scenario=scenario, points=points, schedules=schedules, passed=True))
        print(f'{engine} {scenario}: {schedules} schedules over {points} points passed', flush=True)
    return rows


def count_cuts(executable, scenario, engine, env):
    result = checked([str(executable), scenario, 'count'], env, engine=engine, fixture=True)
    match = re.fullmatch(r'cuts ([0-9]+)\n', result.stdout)
    if match is None or int(match[1]) == 0:
        raise RuntimeError(f'{scenario}: no mutation count: {result.stdout!r}')
    return int(match[1]), result.stderr


def entry_grants(manifest, entry, directory):
    from store_tests import split_entry

    name, version, modules, function = split_entry(entry)
    packages = json.loads(manifest.read_text())['packages']
    declaration = re.compile(rf'(?m)^\s*pub fn {re.escape(function)}\s*\(([^)]*)\)')
    texts = ((manifest.parent / source['file']).read_text() for package in packages
             if package['package'] == {'name': name, 'version': version}
             for source in package['sources'] if source['modules'] == modules)
    signature = next(filter(None, map(declaration.search, texts)), None)
    if signature is None:
        raise ValueError(f'crash entry declaration missing: {entry}')
    grants = []
    for parameter in signature[1].split(','):
        if not parameter.strip():
            continue
        _, capability = parameter.split(':', 1)
        capability = capability.strip()
        if capability == 'Dir':
            grants.extend(['--dir', str(directory)])
        elif capability == 'Net':
            grants.extend(['--grant', 'Net=Listen 127.0.0.0/8 0-65535;Connect 127.0.0.0/8 0-65535'])
        elif capability != 'Args':
            grants.extend(['--grant', capability])
    return grants


def build_crash(root, compiler, runtime, cc, manifest, work, engine, entry, environment, adapter,
                limit=CRASH_LIMIT, *, output=None):
    build = work / (engine + '-crash' + ('' if limit == CRASH_LIMIT else f'-{limit}'))
    build.mkdir()
    prefix = Path(os.environ.get('LLVM_SYS_231_PREFIX', root / 'tools/buck2/toolchains/llvm-files')).resolve()
    cc = (cc or (prefix / 'bin/hirsel-clang')).resolve()
    support = build / 'fixture.o'
    headers = root / 'crates/hirsel-core-rt/include'
    checked([str(cc), '-c', '-fPIC', '-ffunction-sections', '-fdata-sections', '-I', str(headers),
             str(root / 'core/tools' / adapter), '-o', str(support)], environment,
            engine=engine, case=f'{entry}:provider', fixture=False)
    (build / 'runtime.a').symlink_to(runtime.resolve())
    # The compiler links the sealed data decode component it finds beside the
    # runtime archive, so law.a keeps the runtime's companion.
    component = runtime.resolve().with_name(DECODE_COMPONENT)
    if not component.is_file():
        raise RuntimeError(f'{runtime}: no {DECODE_COMPONENT} beside the crash runtime')
    (build / DECODE_COMPONENT).symlink_to(component)
    link_env = dict(os.environ if environment is None else environment)
    link_env['LD_LIBRARY_PATH'] = f"{prefix / 'lib'}:{link_env.get('LD_LIBRARY_PATH', '')}"
    subprocess.run([prefix / 'bin/llvm-ar', '-M'], cwd=build, env=link_env, text=True, check=True,
                   input='CREATE law.a\nADDLIB runtime.a\nADDMOD fixture.o\nSAVE\nEND\n')
    executable = build / 'store' if output is None else output.resolve()
    package = ['--inputs', str(manifest), '--entry', entry]
    if entry.startswith('hirsel.ai/store_crash@1/runner_crash/'):
        from store_tests import place_fixture

        package = place_fixture(build / 'fixture', json.loads(manifest.read_text()), entry)
    command = [str(compiler.resolve()), 'build', *package, '--source-core', '--source-std',
               '--backend',
               'llvm' if engine == 'llvm-release' else engine, '--runtime', str(build / 'law.a'),
               '--cc', str(cc), '--store', str(build / 'objects'), '--set', f'build.root_limit={limit}',
               *entry_grants(manifest, entry, build), '-o', str(executable), '--json']
    if engine == 'llvm-release' or (engine == 'llvm' and adapter == 'runner_crash.c'):
        command.append('--release')
    result = checked(command, environment, engine=engine, case=f'{entry}:build', fixture=False)
    report = json.loads(result.stdout)['result'] or {}
    if not report.get('accepted') or not report.get('native', {}).get('linked'):
        raise RuntimeError(result.stdout)
    return executable


def run_crashes(root, compiler, runtime, cc, manifest, work, engine,
                entry="store@1/store/disk_crash_main", scenarios=SCENARIOS, environment=None, adapter="store_crash.c",
                count_only=(), sectors=(), limit=CRASH_LIMIT):
    executable = build_crash(root, compiler, runtime, cc, manifest, work, engine, entry, environment, adapter,
                             limit)
    return replay_crashes(executable, engine, dict(os.environ) if environment is None else environment, scenarios,
                          count_only=count_only, sectors=sectors)


def replay_crashes(executable, engine, env, scenarios, *, count_only=(), sectors=()):
    rows = run_cuts(executable, engine, env, scenarios)
    for scenario in count_only:
        checked([str(executable), scenario, 'count'], env, engine=engine, fixture=True)
        rows.append(dict(scenario=scenario, passed=True))
    if sectors:
        if sector_images(executable, sectors, engine, env):
            raise RuntimeError(f'{engine}: sector images broke the commit law or were vacuous')
        rows.append(dict(scenario='sector-images', passed=True))
    return rows


def run_damage(executable, scenario, cuts, seeds, env):
    failed = 0
    for seed in seeds:
        for cut in cuts:
            command = [str(executable), scenario, str(cut), '0', str(seed)]
            try:
                ran = run_fixture(command, env=env, capture_output=True, text=True, timeout=300)
            except subprocess.TimeoutExpired:
                print(f'{shlex.join(command)} timed out', flush=True)
                failed += 1
                continue
            if ran.returncode:
                print(f'{shlex.join(command)} exited {ran.returncode}\n{ran.stdout}{ran.stderr}', flush=True)
                failed += 1
    total = len(cuts) * len(seeds)
    print(f'{scenario}: {total - failed}/{total} damaged cuts passed, seeds {seeds[0]}–{seeds[-1]}', flush=True)
    return failed


def sector_images(executable, scenarios, engine, env):
    failed = 0
    seen = {kind: set() for kind in SECTOR_KINDS}
    for scenario in scenarios:
        _, trace = count_cuts(executable, scenario, engine, dict(env, HIRSEL_W2_TRACE_CUTS='1'))
        cuts = [(int(cut), kind) for cut, kind in re.findall(r'^w2-cut ([0-9]+) ([a-z-]+) ', trace, re.M)
                if kind in SECTOR_KINDS]
        for seed in SECTOR_SEEDS:
            for cut, kind in cuts:
                command = [str(executable), scenario, str(cut), '0', str(seed)]
                ran = run_fixture(command, env=env, capture_output=True, text=True, timeout=300)
                if ran.returncode:
                    print(f'{shlex.join(command)} exited {ran.returncode}\n{ran.stdout}{ran.stderr}', flush=True)
                    failed += 1
                seen[kind].update(re.findall(r'^w2-image ([A-Za-z]+)$', ran.stderr, re.M))
        print(f'{engine} {scenario}: {len(cuts) * len(SECTOR_SEEDS)} sector cuts', flush=True)
    for kind, wanted in SECTOR_KINDS.items():
        if wanted not in seen[kind]:
            print(f'{engine} {kind}: no {wanted} image in {sorted(seen[kind])}', flush=True)
            failed += 1
    return failed


SECTOR_SUBSET = 1 << 62
TAIL_MAX_SECTORS = 12


def tail_subsets(executable, scenario, engine, env):
    _, trace = count_cuts(executable, scenario, engine, dict(env, HIRSEL_W2_TRACE_CUTS='1'))
    writes = [(int(cut), int(first)) for cut, _, first in
              re.findall(r'^w2-append ([0-9]+) (\S+) ([0-9]+)$', trace, re.M) if int(first) % 4096]
    failed = 0
    wide = {'fresh': 0, 'acked': 0}
    runs = 0
    for cut, first in writes:
        probe = run_fixture([str(executable), scenario, str(cut), '0', '0'], env=env, capture_output=True,
                               text=True, timeout=300)
        counts = re.findall(r'^w2-candidates ([0-9]+)$', probe.stderr, re.M)
        if probe.returncode or len(counts) != 1 or not 1 <= int(counts[0]) <= TAIL_MAX_SECTORS:
            print(f'{scenario} cut {cut}: candidate sectors {counts} (exit {probe.returncode})\n{probe.stderr}',
                  flush=True)
            failed += 1
            continue
        sectors = int(counts[0])
        if sectors >= 3:
            wide['fresh' if first == 72 else 'acked'] += 1
        for mask in range(1 << sectors):
            command = [str(executable), scenario, str(cut), '0', str(SECTOR_SUBSET | mask)]
            ran = run_fixture(command, env=env, capture_output=True, text=True, timeout=300)
            runs += 1
            if ran.returncode:
                print(f'{shlex.join(command)} exited {ran.returncode}\n{ran.stdout}{ran.stderr}', flush=True)
                failed += 1
    print(f'{engine} {scenario}: {runs} tail-block subsets over {len(writes)} group writes, wide {wide}',
          flush=True)
    if not all(wide.values()):
        print(f'{engine} {scenario}: no wide group over a fresh and an acked tail block {wide}', flush=True)
        failed += 1
    return failed


def compile_damage(args, work, kind, engine):
    from store_tests import crash_inputs

    root = Path(__file__).resolve().parents[2]
    work.mkdir()
    manifest = work / 'inputs.json'
    manifest.write_text(json.dumps(crash_inputs(root)))
    return build_crash(root, args.compiler, args.runtime, None, manifest, work, engine,
                       f'store@1/store/{kind}_crash_main', None, 'store_crash.c')


def prepare_sweep(args):
    bundle = args.bundle.resolve()
    bundle.mkdir()
    with tempfile.TemporaryDirectory(prefix='w2-build-') as scratch:
        for kind in ('disk', 'journal'):
            executable = compile_damage(args, Path(scratch) / kind, kind, 'llvm-release')
            shutil.copy2(executable, bundle / kind)
    for name in ('store_crash_tests.py', 'fault_fixture.py', 'case_progress.py'):
        shutil.copy2(Path(__file__).with_name(name), bundle / name)


def sweep(bundle, first_seed):
    env = dict(os.environ)
    seeds = range(first_seed, first_seed + NIGHTLY_SEEDS)
    failed = 0
    for kind, scenarios in (('disk', SCENARIOS), ('journal', JOURNAL_SCENARIOS)):
        executable = bundle / kind
        for scenario in scenarios:
            try:
                count, _ = count_cuts(executable, scenario, 'llvm-release', env)
            except RuntimeError as error:
                print(error, flush=True)
                failed += 1
                continue
            failed += run_damage(executable, scenario, range(count + 1), seeds, env)
    return failed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    build = commands.add_parser('prepare')
    build.add_argument('--compiler', type=Path, required=True)
    build.add_argument('--runtime', type=Path, required=True)
    build.add_argument('--bundle', type=Path, required=True)
    campaign = commands.add_parser('sweep')
    campaign.add_argument('first_seed', type=int)
    args = parser.parse_args()
    if args.command == 'prepare':
        prepare_sweep(args)
        return 0
    if not 0 <= args.first_seed <= 2**64 - NIGHTLY_SEEDS:
        parser.error('the seed range must fit in u64')
    return int(sweep(Path(__file__).resolve().parent, args.first_seed) != 0)


if __name__ == '__main__':
    raise SystemExit(main())
