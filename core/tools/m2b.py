#!/usr/bin/env python3
"""Run library corpus cases on the evaluator and Direct package CLI."""
import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import re
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile

from case_progress import Case, run_case
from m1 import first_stop, package_build, stage_packages
from std_native import library_sources

ROOT = Path(__file__).resolve().parents[2]
ENGINES = ('direct', 'direct-release')


def inputs(root, manifest, workload, *, bundled=False, compiler=None):
    core = {'name': 'core', 'version': '1'}
    entry = next(e for e in manifest['entries'] if e['workload'] == workload)
    packages = []
    # A fixture that extends core must retain the actual core source units.
    libraries = ('core', 'std') if not bundled or 'core' in entry.get('use', {}) else ()
    for name in libraries:
        packages.append({'package': core if name == 'core' else {'name': 'std', 'version': '1'},
                         'dependencies': [] if name == 'core' else [core],
                         'sources': library_sources(root / 'core' / name, True, compiler=compiler)})
    by_name = {p.get('id', p['package']['name']): p for p in manifest['packages']}
    use = entry.get('use', {})
    pending, reached = [entry['package']['name']], []
    while pending:
        name = pending.pop()
        name = use.get(name, name)
        if name in reached or name not in by_name:
            continue
        reached.append(name)
        pending.extend(d['name'] for d in by_name[name]['dependencies'])
    for name in sorted(reached):
        package = json.loads(json.dumps(by_name[name]))
        package.pop('id', None)
        for source in package['sources']:
            source['file'] = str((root / source['file']).resolve())
        existing = next((p for p in packages if p['package'] == package['package']), None)
        if existing is None:
            packages.append(package)
        else:
            existing['sources'].extend(package['sources'])
    return entry, {'core': core, 'packages': packages}


PROBE = 'm2bprobe'


def probe_source(main_source, package, names):
    signature = re.search(r'pub fn main\(([^)]*)\)', main_source).group(1)
    params = [tuple(x.strip() for x in p.split(':')) for p in signature.split(',')]
    by_type = {t: n for n, t in params}
    lines = ['fn available() -> u64 {',
             '    let mut probe: Bytes = list.new()',
             '    let huge: u64 = 18446744073709551615',
             '    match list.try_reserve(mut probe, huge) {',
             '        Ok(_) => 0,', '        Error(c) => c.available,', '    }', '}', '',
             'fn report_text(v: u64, before: u64, after: u64) -> String {',
             '    let mut s = string.new()']
    for part, sep in (('v', ' '), ('before', ' '), ('after', '\\n')):
        lines += [f'    string.push(mut s, "\\({part})")', f'    string.push(mut s, "{sep}")']
    lines += ['    s', '}', '',
              'fn report(out: Stdout, v: u64, before: u64, after: u64) -> Result[(), Exit] waits {',
              '    let Ok(Ok(s)) = isolate(scoped fn() -> String { report_text(v, before, after) }) else {',
              '        return Error(Exit(status: 3))', '    }',
              '    match stdout.write(out, s) {', '        Ok(()) => Ok(()),', '        Error(_) => Error(Exit(status: 2)),',
              '    }', '}', '', f'pub fn main({signature}) -> Result[(), Exit] waits {{',
              f'    let Some(name) = args.get({by_type["Args"]}, 0) else {{', '        return Error(Exit(status: 2))', '    }']
    for name in names:
        found = re.search(rf'pub fn case_{name}\(([^)]*)\)', main_source)
        if not found:
            continue
        passed = ', '.join(by_type[p.split(':')[1].strip()] for p in found.group(1).split(',') if p.strip())
        lines += [f'    if name == "{name}" {{', '        let before = available()',
                  f'        let v = {package}.main.case_{name}({passed})', '        let after = available()',
                  f'        return report({by_type["Stdout"]}, v, before, after)', '    }']
    lines += [f'    {package}.main.main({", ".join(n for n, _ in params)})', '}', '']
    return '\n'.join(lines)


def evaluate(evaluator, manifest_file, entry, case):
    path = f"{entry['package']['name']}@{entry['package']['version']}/{entry['module']}/case_{case['name']}"
    run = run_case(f'{entry["workload"]}/{case["name"]}', 'evaluator',
                   [str(evaluator), str(manifest_file), path], capture_output=True)
    try:
        report = json.loads(run.stdout)
    except ValueError:
        return f'evaluator exit {run.returncode}: {run.stderr.decode(errors="replace")[-400:]}'
    if 'error' in report:
        return f"evaluator refused: {report['error'][:400]}"
    outcome = report['outcome']
    if outcome['kind'] != 'returned':
        return f'evaluator {outcome["kind"]}: {json.dumps(outcome)[:400]}'
    if outcome['values'] != [case['value']]:
        return f"returned {outcome['values']}, expected [{case['value']}]"
    if report['used'] != case['used']:
        return f"used {report['used']} bytes after return, expected {case['used']}"
    return None


def build(compiler, manifest_file, entry, engine, scratch):
    workspace = scratch / engine
    workspace.mkdir(exist_ok=True)
    grants = entry.get('grants', [])
    authority = ['Stdout', 'Args', *grants]
    if entry.get('dir'):
        authority.append('Dir')
    stage_packages(workspace, json.loads(manifest_file.read_text()),
                   {entry['package']['name']: authority, 'm2b': ['Dir', 'Clock']})
    binary = workspace / 'program'
    # MEM-17 allows clone hooks only in core. A local package cannot replace
    # those units, so request the explicit source manifest for this fixture.
    if 'core' in entry.get('use', {}):
        target = ['--inputs', str(manifest_file), '--entry', f'{PROBE}@1/main/main']
    else:
        target = [PROBE, '--entry', f'local/{PROBE}@1/main/main']
    command = [str(compiler), 'build', *target, '--backend', 'direct',
               '--grant', 'Stdout', '--json', '-o', binary.name]
    for grant in grants:
        command.extend(['--grant', grant])
    if entry.get('dir'):
        command.extend(['--dir', '.'])
    if engine == 'direct-release':
        command.extend(['--release', '--set', 'build.root_limit=67108864'])
    result, product, stop = package_build(entry['workload'], engine, workspace, command)
    if stop:
        return None, stop
    (scratch / f'build-{engine}.json').write_bytes(result.stdout)
    if result.returncode or not product.get('native') or not binary.is_file():
        return None, first_stop(product, entry)
    return binary, None


def mixed_store(args, entry, selected, scratch, cases, with_probe):
    spec = entry['mixed']
    work = scratch / 'mixed'
    shutil.rmtree(work, ignore_errors=True)
    shared, fresh = work / 'shared', work / 'fresh'
    for d in (work, shared, fresh):
        d.mkdir()
    edited = None
    for package in selected['packages']:
        if package['package']['name'] in spec['copy']:
            for source in package['sources']:
                copy = work / Path(source['file']).name
                shutil.copyfile(source['file'], copy)
                if Path(source['file']) == (args.root / spec['file']).resolve():
                    edited = copy
                source['file'] = str(copy)
    if edited is None:
        return [f"mixed: {spec['file']} is not a source of {spec['copy']}"], None
    manifest_file = with_probe(selected, work)
    failures = []
    binary, stop = build(args.compiler, manifest_file, entry, 'direct', shared)
    if stop:
        return [], f'mixed first build: {stop}'
    text = edited.read_text()
    if spec['from'] not in text:
        return [f"mixed: the edit's text is not in {spec['file']}"], None
    edited.write_text(text.replace(spec['from'], spec['to'], 1))
    binary, stop = build(args.compiler, manifest_file, entry, 'direct', shared)
    if stop:
        return [], f'mixed second build: {stop}'
    second = json.loads((shared / 'build-direct.json').read_text())['result']
    counts = (second.get('rechecked'), second['native'].get('compiled'))
    if counts != (spec['rechecked'], spec['compiled']):
        failures.append(f"mixed second build rechecked {counts[0]} and compiled {counts[1]}, "
                        f"expected {spec['rechecked']} and {spec['compiled']}")
    oracle, stop = build(args.compiler, manifest_file, entry, 'direct', fresh)
    if stop:
        return failures, f'mixed fresh build: {stop}'
    if binary.read_bytes() != oracle.read_bytes():
        failures.append("mixed: the same-store executable is not the fresh store's")
    for case in cases:
        if 'direct' not in case.get('red', {}):
            failure = native(binary, case)
            if failure:
                failures.append(f"mixed {case['name']}: {failure}")
    return failures, None


def empty(spool):
    if spool is not None:
        shutil.rmtree(spool, ignore_errors=True)
        spool.mkdir()


def native(binary, case, spool=None, engine='direct'):
    empty(spool)
    try:
        run = run_case(case['name'], engine, [str(binary), case['name']], cwd=spool,
                       capture_output=True, timeout=60)
    except subprocess.TimeoutExpired as error:
        return str(error)
    words = run.stdout.decode(errors='replace').split()
    if run.returncode or run.stderr or len(words) != 3 or not all(w.isdigit() for w in words):
        return f"exit {run.returncode}, stdout {run.stdout!r}, stderr {run.stderr[-300:]!r}; expected {case['value']} and used"
    value, used = int(words[0]), int(words[1]) - int(words[2])
    if value != case['value']:
        return f"returned {value}, expected {case['value']}"
    if used != case['used']:
        return f"used {used} bytes after return, expected {case['used']}"
    return None


def pair(server, client, case, spool, engine):
    empty(spool)
    with Case(case['name'], engine) as progress, ThreadPoolExecutor(max_workers=2) as readers:
        serving = subprocess.Popen([str(server), *case.get('server_args', ['serve'])],
                                   cwd=spool, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        stdout, stderr = bytearray(), bytearray()
        out_done = readers.submit(progress.collect, serving.stdout, stdout.extend)
        err_done = readers.submit(progress.collect, serving.stderr, stderr.extend)
        try:
            run = progress.run([str(client), *case.get('client_args', [case['name']])],
                               cwd=spool, capture_output=True, timeout=60)
            serving.wait(timeout=60)
        except subprocess.TimeoutExpired as error:
            serving.kill()
            serving.wait()
            return str(error)
        out_done.result()
        err_done.result()
        out, err = bytes(stdout), bytes(stderr)
    want, served = f"{case['value']}\n".encode(), f"{case['server_value']}\n".encode()
    if run.returncode or run.stdout != want or run.stderr:
        return f'client exit {run.returncode}, stdout {run.stdout!r}, stderr {run.stderr[-300:]!r}; expected {want!r}'
    if serving.returncode or out != served or err:
        return f'server exit {serving.returncode}, stdout {out!r}, stderr {err[-300:]!r}; expected {served!r}'
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--compiler', type=Path)
    parser.add_argument('--evaluator', type=Path)
    parser.add_argument('--engine', choices=('evaluator', *ENGINES), action='append')
    parser.add_argument('--only', nargs='+')
    parser.add_argument('--host', action='store_true', help='run the workloads that need a real directory')
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--test-threads', type=int, choices=[1], default=1)
    args = parser.parse_args()
    engines = args.engine or list(ENGINES)
    if 'evaluator' in engines and not args.evaluator:
        parser.error('--evaluator is required for the evaluator engine')
    if set(engines) - {'evaluator'} and not args.compiler:
        parser.error('--compiler is required for native engines')
    if args.compiler:
        args.compiler = args.compiler.resolve()
    manifest = json.loads((args.root / 'core/programs/m2b/manifest.json').read_text())
    workloads = [e['workload'] for e in manifest['entries']
                 if (not args.only or e['workload'] in args.only) and not e.get('role')
                 and bool(e.get('dir') or e.get('pair')) == args.host]
    if not workloads:
        parser.error('manifest selection contains no runnable workloads')
    unexpected, passed, reds, blocked = [], 0, 0, 0
    with tempfile.TemporaryDirectory(prefix='hirsel-m2b-') as temp:
        spools = {engine: Path(temp) / f'spool-{engine}' for engine in engines}
        for spool in spools.values():
            spool.mkdir()
        prepared, built = {}, {}

        def prepare(workload):
            if workload not in prepared:
                scratch = Path(temp) / workload
                scratch.mkdir()
                entry, selected = inputs(args.root, manifest, workload, bundled='evaluator' not in engines,
                                         compiler=args.compiler)
                main_file = next(Path(s['file']) for p in selected['packages']
                                 if p['package'] == entry['package'] for s in p['sources']
                                 if entry['module'] in s['modules'])
                case_file = args.root / 'core/corpus/m2b' / workload / 'cases.json'
                names = [c['name'] for c in json.loads(case_file.read_text())] if case_file.exists() else []
                probe_text = probe_source(main_file.read_text(), entry['package']['name'], names)

                def with_probe(selected, scratch):
                    probe = scratch / 'probe.hirsel'
                    probe.write_text(probe_text)
                    deps = [{'name': 'core', 'version': '1'}, {'name': 'std', 'version': '1'}, entry['package']]
                    selected['packages'].append({'package': {'name': PROBE, 'version': '1'}, 'dependencies': deps,
                                                 'sources': [{'file': str(probe), 'modules': ['main'], 'signatures': False}]})
                    manifest_file = scratch / 'inputs.json'
                    manifest_file.write_text(json.dumps(selected))
                    return manifest_file
                manifest_file = with_probe(json.loads(json.dumps(selected)), scratch)
                prepared[workload] = scratch, entry, manifest_file, selected, with_probe
            return prepared[workload][:3]

        def binary_for(workload, engine):
            if (workload, engine) not in built:
                scratch, entry, manifest_file = prepare(workload)
                built[workload, engine] = build(args.compiler, manifest_file, entry, engine, scratch)
                _, stop = built[workload, engine]
                if stop:
                    print(f'BLOCKED {workload} {engine}: {stop}', flush=True)
            return built[workload, engine]

        for workload in workloads:
            scratch, entry, manifest_file = prepare(workload)
            cases = json.loads((args.root / 'core/corpus/m2b' / workload / 'cases.json').read_text())
            if not cases:
                raise ValueError(f'no cases for {workload}')
            if entry.get('mixed') and 'direct' in engines:
                _, _, _, selected, with_probe = prepared[workload]
                failures, stop = mixed_store(args, entry, json.loads(json.dumps(selected)), scratch, cases, with_probe)
                unexpected.extend(f'{workload} direct {f}' for f in failures)
                if stop:
                    blocked += 1
                    print(f'BLOCKED {workload}/mixed-store direct: {stop}')
                elif not failures:
                    passed += 1
                    print(f'pass {workload}/mixed-store direct')
            for engine in engines:
                if entry.get('pair') and engine == 'evaluator':
                    continue
                spool = spools[engine] if entry.get('dir') or entry.get('pair') else None
                binary, stop = (None, None) if engine == 'evaluator' or entry.get('pair') else binary_for(workload, engine)
                for case in cases:
                    if entry.get('pair'):
                        (server, stop), (client, stop_client) = (binary_for(case['server'], engine),
                                                                 binary_for(case['client'], engine))
                        stop = '; '.join(reason for reason in (stop, stop_client) if reason)
                    if stop:
                        failure = stop
                    elif engine == 'evaluator':
                        failure = evaluate(args.evaluator, manifest_file, entry, case)
                    elif entry.get('pair'):
                        failure = pair(server, client, case, spool, engine)
                    else:
                        failure = native(binary, case, spool, engine)
                    red = case.get('red', {}).get(engine)
                    label = f'{workload}/{case["name"]} {engine}'
                    if stop and not red:
                        blocked += 1
                        print(f'BLOCKED {label}: {stop}')
                        continue
                    if isinstance(red, dict) and stop:
                        unexpected.append(f"{label}: red row expects {red['gives']}: {stop}")
                        continue
                    if isinstance(red, dict):
                        gives = dict(case, value=red['gives'], used=red.get('used', case['used']))
                        wrong = (evaluate(args.evaluator, manifest_file, entry, gives) if engine == 'evaluator'
                                 else pair(server, client, gives, spool, engine) if entry.get('pair')
                                 else native(binary, gives, spool, engine))
                        failure = None if wrong else f"gives {red['gives']} as the gap says"
                        if wrong:
                            unexpected.append(f"{label}: red row expects {red['gives']}: {wrong}")
                            continue
                        red = red['cause']
                    if red and failure:
                        reds += 1
                        print(f'red (expected: {red}) {label}: {failure}')
                    elif red:
                        unexpected.append(f'{label} now agrees: remove {engine} from its red row')
                    elif failure:
                        unexpected.append(f'{label}: {failure}')
                    else:
                        passed += 1
                        print(f'pass {label}')
    for line in unexpected:
        print(f'FAIL {line}')
    print(f'm2b: {passed} passed, {reds} expected red, {len(unexpected)} failed, {blocked} blocked')
    return 1 if unexpected or blocked or not passed else 0


if __name__ == '__main__':
    sys.exit(main())
