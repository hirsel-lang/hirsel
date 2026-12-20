#!/usr/bin/env python3
"""Run contract laws supported by the selected native engines."""
import argparse
import dataclasses
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest

from case_progress import Case
from std_contracts import direct_grants, direct_suites, direct_tests, masked_source

ROOT = Path(__file__).resolve().parents[2]


def parse_shard(spec):
    index, _, total = spec.partition('/')
    if not (index.isdigit() and total.isdigit() and 1 <= int(index) <= int(total)):
        raise argparse.ArgumentTypeError(f'expected I/N with 1 <= I <= N, got {spec!r}')
    return int(index), int(total)


def shard_laws(contracts, index, total):
    return contracts[index - 1::total]


def select_laws(contracts, shard, *, full=False):
    native = [case for case in contracts if not case.evaluator_only]
    if full:
        required = {
            'http_connection_request:http_stream_allowance_message',
            'http_connection_request:http_disk_file_budget',
            'http_writer:http_file_changed_mid_send',
            'net:udp_gro_first_truncates',
            'net:socket_served_by_receiving_unit',
            'noalloc:noalloc_admits_nothing',
        }
        missing = required - {case.name for case in native if case.expected == 'true'}
        if missing:
            raise AssertionError(f'missing native laws expecting true: {sorted(missing)}')
    index, total = shard
    return shard_laws(native, index, total), index == 1


def client_names(root, compiler):
    from contract_exec import library_sources

    names = set()
    for row in library_sources(root / 'core/std', False, compiler=compiler):
        module, *nested = row['modules']
        if nested:
            names.add((module, nested[0]))
            continue
        source = masked_source(Path(row['file']).read_text())
        names.update((module, name) for name in re.findall(r'^pub (?:\w+ )*(?:fn|type|const) (\w+)', source, re.M))
        for definition in re.findall(r'^pub type [^\n=]+=(.*(?:\n[ \t]+.*)*)', source, re.M):
            if '|' not in definition and '(' not in definition:
                continue
            names.update((module, name) for name in re.findall(r'(?:^|\|)\s*([A-Z]\w*)', definition))
    return names


def qualify_client(source, names):
    text = masked_source(source)
    parts, start = [], 0
    for match in re.finditer(r'(?<![\w.])([a-z]\w*)\s*\.\s*(\w+)', text):
        if match.groups() in names and not text[:match.start()].rstrip().endswith('.'):
            parts.extend((source[start:match.start()], 'std.'))
            start = match.start()
    return ''.join(parts) + source[start:]


class DirectCase(Case):
    def __init__(self, case):
        super().__init__(case.file.stem, 'direct')
        self.approvals = list(dict.fromkeys(grant.partition('(')[0] for grant in direct_grants(case)))

    def run(self, command, **options):
        if command[1] == 'test':
            command = [*command, *(word for grant in self.approvals for word in ('--grant', grant))]
        return super().run(command, **options)


def direct_results(root, compiler, work, contracts, timeout, profile, wrappers):
    groups = {}
    for case in contracts:
        if case.evaluator_only:
            yield case, None, {}, f'evaluator required: {case.evaluator_only}'
            continue
        # Public core laws are ordinary clients of the same installed libraries.
        client = dataclasses.replace(case, package='std') if case.package == 'core' and not case.test_of else case
        try:
            direct_grants(client)
        except ValueError as error:
            yield case, None, {}, str(error)
            continue
        groups.setdefault(case.file, []).append((client, case))

    names = client_names(root, compiler) if groups else set()
    for index, (file, pairs) in enumerate(groups.items()):
        directory = work / str(index)
        directory.mkdir()
        original = dict(pairs)
        for package, entries in direct_suites(root, compiler, directory, [client for client, _ in pairs], wrappers):
            # The source adapter leaves variant constructors and line-wrapped paths unqualified.
            if pairs[0][1].package == 'std':
                unit = package / file.name
                source = unit.read_text()
                qualified = qualify_client(source, names)
                if qualified != source:
                    unit.write_text(qualified)
            with DirectCase(next(iter(entries.values()))) as progress:
                try:
                    results = direct_tests(compiler, package, entries, timeout, progress, profile)
                except ValueError as error:
                    for case in entries.values():
                        yield original[case], None, {}, str(error)
                    continue
            for entry, client in entries.items():
                yield original[client], entry, results[entry], None


def ffi_laws(args, root, backend):
    grant = 'Foreign=hirsel.ai/ffi_laws@1/laws/Laws'
    with tempfile.TemporaryDirectory(prefix='hirsel-ffi-laws-') as store:
        fixture = Path(store) / 'core/programs/ffi_laws'
        shutil.copytree(root / 'core/programs/ffi_laws', fixture)
        native = ['--backend', backend, '--grant', grant]
        compiler = str(args.compiler.resolve())
        command = [compiler, 'test', '.', '--all', *native, '--grant', 'Tasks',
                   '--test-timeout', '20', '--test-cache', 'test-cache', '--json']
        env = os.environ.copy()
        env.pop('LD_LIBRARY_PATH', None)
        locked = subprocess.run([compiler, 'lock', '.'], cwd=fixture, env=env, capture_output=True, text=True)
        if locked.returncode:
            raise AssertionError(locked.stdout + locked.stderr)

        def request(extra):
            output = subprocess.run(command + extra, cwd=fixture, env=env,
                                    capture_output=True, text=True, check=False)
            if output.returncode:
                raise AssertionError(output.stdout + output.stderr)
            return json.loads(output.stdout)['result']['tests']

        cold = request([])
        warm = request(['--filter', 'fl6_'])
        for rows, control in ((cold, 'executed'), (warm, 'cached')):
            sources = {row['definition'].rsplit('/', 1)[-1]: row['source'] for row in rows}
            if sources.get('fl6_parameterless_control') != control:
                raise AssertionError(sources)
            if any(sources.get(name) != 'executed' for name in
                   ('fl6_reaches_without_calling', 'fl6_reaches_in_finalizer')):
                raise AssertionError(sources)
        queue = next(row for row in cold if row['definition'].endswith('/fl18_full_helper_pool'))
        stderr = queue['stderr']
        if stderr.splitlines() != ['freed 2', 'freed 1']:
            raise AssertionError(queue)
        output = subprocess.run(
            [compiler, 'run', '.', *native, '-o', 'release'],
            cwd=fixture, env=env, capture_output=True, text=True, check=False,
        )
        if output.returncode or output.stderr.splitlines()[-3:] != ['freed 3', 'freed 2', 'freed 1']:
            raise AssertionError(output.stdout + output.stderr)
        return len(cold) + len(warm) + 1


def main():
    from std_native import discover, reviewed_cases, run

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--evaluator', type=Path)
    parser.add_argument('--node', type=Path, required=True)
    parser.add_argument('--schedule-runtime', type=Path)
    parser.add_argument('--runtime', type=Path, default=os.environ.get('HIRSEL_CORE_RT_ARCHIVE'))
    parser.add_argument('--record-runtime', type=Path, default=os.environ.get('HIRSEL_CORE_RT_RECORD_ARCHIVE'))
    parser.add_argument('--cc', type=Path, default=(Path(os.environ['LLVM_SYS_231_PREFIX']) / 'bin/clang')
                        if 'LLVM_SYS_231_PREFIX' in os.environ else None)
    parser.add_argument('--backend', action='append', choices=['direct'])
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--filter', action='append', default=[])
    parser.add_argument('--shard', type=parse_shard, default=(1, 1),
                        help='run shard I/N of native-runnable laws; shard 1 also runs FFI')
    parser.add_argument('--test-threads', type=int, choices=[1], default=1)
    args = parser.parse_args()
    os.environ['HIRSEL_BIN'] = str(args.compiler.resolve())
    engines = args.backend or ['direct']

    class Laws(unittest.TestCase):
        def test_every_native_runnable_law(self):
            root = args.root.resolve()
            contracts, include_ffi = select_laws(discover(root, args.filter), args.shard, full=not args.filter)
            self.assertTrue(contracts, 'zero native-runnable laws selected')
            owners = json.loads(Path(__file__).with_name('std_native_owners.json').read_text())
            rows = run(root, args.compiler.resolve(), args.runtime.resolve() if args.runtime else None, contracts, engines, None, owners,
                       args.cc.resolve() if args.cc else None,
                       evaluator=args.evaluator.resolve() if args.evaluator else None, node=args.node.resolve(),
                       schedule_runtime=args.schedule_runtime.resolve() if args.schedule_runtime else None,
                       record_runtime=args.record_runtime.resolve() if args.record_runtime else None)
            ffi = 0
            if include_ffi:
                for engine in engines:
                    with self.subTest(engine=engine, suite='ffi_laws'):
                        ffi += ffi_laws(args, root, engine)
            findings = [f"{row['engine']} {row['file']}:{row['line']} {row['test']}: {row['cause']}"
                        for row in rows if row['applicable'] and not row['passed']]
            # tools/sweep counts this line: one body per law and engine.
            print(f"native laws: {ffi + sum(row['applicable'] and row['passed'] for row in rows)} passed, "
                  f"{len(findings)} failed", flush=True)
            if findings:
                self.fail(f'{len(findings)} native laws failed, first failure: {findings[0]}')
            self.assertCountEqual(
                [(row['engine'], row['file'], row['test']) for row in rows if row['applicable'] and row['ran']],
                [(engine, str(case.file.relative_to(root)), case.name)
                 for case in reviewed_cases(root, contracts) for engine in engines],
                'executed native laws differ from the selected shard')

    result = unittest.TextTestRunner(verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Laws))
    return int(not result.wasSuccessful())


if __name__ == '__main__':
    raise SystemExit(main())
