#!/usr/bin/env python3
import contextlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
from std_native import Contract, discover, first_stop, observation, owner, wrapper, test_module, manifest, entry_observation, evaluator_observation, test_observation, run


def std_inventory(root, sources='[]'):
    directory = root / 'core/std'
    directory.mkdir(parents=True, exist_ok=True)
    (directory / 'hirsel.hcfg').write_text(
        'pkg_v1.Package(name: "std", version: "1.0.0", charge: ChargeV1, '
        f'sources: {sources}, dependencies: [])')


def guest_stream(output, definition, stream, data):
    path = output / (definition + '.' + stream)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)


def cli_result(command, payload, status=0, *, refusal=None, argv=()):
    output = dict(v=2, command=command, contract='execute', exit=status, result=payload,
                  error={'message': refusal} if refusal else None, diagnostics=[{'message': refusal}] if refusal else [])
    return subprocess.CompletedProcess(argv, status, json.dumps(output).encode(), b'')


def runner_result(command, test):
    output = Path(command[command.index('--test-outputs') + 1])
    reported = {'source': 'executed', **test}
    guest_stream(output, reported['definition'], 'stdout', reported['stdout'].encode())
    guest_stream(output, reported['definition'], 'stderr', reported.pop('stderr').encode())
    return cli_result('test', dict(tests=[reported]), int(not test['passed']), argv=command,
                      refusal=None if test['passed'] else '1 failed, 0 timed out')


def backend(command):
    return command[command.index('--backend') + 1]


class Walker(unittest.TestCase):
    def test_direct_directory_laws_get_separate_granted_fixtures(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            path = root / 'containment.hirsel'
            path.write_text('fn first(d: Dir) -> bool { true }\n'
                            'fn second(d: Dir, t: Tasks) -> bool { true }\n'
                            'fn third(d: Dir) -> bool { true }\n')
            cases = [Contract(path, 1, 'first(dir)', 'true', False),
                     Contract(path, 2, 'second(dir, tasks)', 'true', False),
                     Contract(path, 3, 'third(dir)', 'true', False, dir_fixture='symlink link a')]
            hosts = set()

            def invoke(progress, command, *, cwd, capture_output):
                if command[1] == 'lock':
                    return subprocess.CompletedProcess(command, 0)
                self.assertEqual(command.count('--exact'), 1)
                entry = command[command.index('--exact') + 1]
                grants = [command[i + 1] for i, word in enumerate(command) if word == '--grant']
                self.assertEqual(grants, ['Dir', 'Tasks'] if entry.endswith('/second_law') else ['Dir'])
                self.assertIn('grants: [Dir("host")', (cwd / 'hirsel.hcfg').read_text())
                host = cwd / 'host'
                self.assertNotIn(host, hosts)
                hosts.add(host)
                if entry.endswith('/third_law'):
                    self.assertEqual(os.readlink(host / 'link'), 'a')
                else:
                    self.assertEqual((host / 'link').read_text(), 'secret')
                    self.assertEqual((host / 'sub/inside.txt').read_text(), 'inside')
                row = dict(definition=entry, passed=True, source='executed', status=0,
                           stdout='', stderr='', engine='direct')
                return cli_result('test', dict(passed=True, tests=[row]))

            with patch('contract_exec.library_sources', return_value=[]), patch('std_native.Case.run', invoke):
                rows = run(root, root / 'hirsel', None, cases, ['direct'], None, [])
            self.assertEqual(len(hosts), 3)
            self.assertTrue(all(row['passed'] for row in rows))

    def test_direct_batches_by_grant_without_runtime_and_requires_fresh_bodies(self):
        import std_native

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (tests / 'relay.hirsel').write_text(
                '// expect: run simulated(network) = true\nfn simulated(n: Net, c: Clock, t: Tasks) -> bool waits { true }\n'
                '// expect: run clocked(tasks) = true\nfn clocked(t: Tasks) -> bool waits { true }\n'
                '// test-net: Connect 127.0.0.0/8 1-65535\n// test-net: Listen 127.0.0.0/8 1-65535\n'
                '// expect: run live(network) = true\nfn live(n: Net, c: Clock, t: Tasks) -> bool waits { true }\n')
            argv = ['std_native.py', '--root', str(root), '--compiler', str(root / 'hirsel'),
                    '--backend', 'direct', '--filter', 'relay']
            reports = []

            def invoke(progress, command, *, cwd, capture_output):
                if command[1] == 'lock':
                    return subprocess.CompletedProcess(command, 0)
                self.assertEqual(command[1:6], ['test', '.', '--all', '--backend', 'direct'])
                self.assertIn('--rerun', command)
                self.assertEqual(command[command.index('--test-timeout') + 1], '30')
                self.assertFalse(set(command) & {'--runtime', '--inputs', '--source-core', '--test-outputs'})
                entries = [command[i + 1] for i, word in enumerate(command) if word == '--exact']
                manifest = (cwd / 'hirsel.hcfg').read_text()
                source = (cwd / 'relay.hirsel').read_text()
                live = any(name.endswith('/live_law') for name in entries)
                grants = [command[i + 1] for i, word in enumerate(command) if word == '--grant']
                self.assertEqual(grants, ['Net', 'Clock', 'Tasks'] if live else ['Tasks'])
                self.assertEqual('Net(Connect(' in manifest, live)
                self.assertEqual('Net(Listen(' in manifest, live)
                self.assertEqual('provide.net(' in source, not live)
                self.assertIn('root_limit: Some(67108864)', manifest)
                rows = [dict(definition=name, passed=True, source='executed', status=0,
                             stdout='', stderr='', engine='direct') for name in reversed(entries)]
                if fault == 'missing':
                    rows.pop()
                elif fault == 'duplicate':
                    rows.append(rows[0])
                elif fault == 'cached':
                    rows[0]['source'] = 'cached'
                elif fault == 'timeout':
                    rows[0].update(timed_out=True, passed=False)
                elif fault == 'failed':
                    rows[0].update(status=1, passed=False)
                reports.append(rows)
                passed = all(row['passed'] for row in rows)
                return cli_result('test', dict(passed=passed, tests=rows), int(not passed))

            with patch.dict(os.environ, {}, clear=True), patch.object(sys, 'argv', argv), \
                    patch('contract_exec.library_sources', return_value=[]), patch.object(std_native.Case, 'run', invoke):
                fault = None
                self.assertEqual(std_native.main(), 0)
                self.assertEqual([len(rows) for rows in reports], [2, 1])
                for fault in ('cached', 'timeout', 'failed'):
                    with self.subTest(fault=fault):
                        self.assertEqual(std_native.main(), 1)
                for fault in ('missing', 'duplicate'):
                    with self.subTest(fault=fault), contextlib.redirect_stdout(io.StringIO()) as log:
                        self.assertEqual(std_native.main(), 1)
                        self.assertIn('selection mismatch', log.getvalue())
                with patch.object(sys, 'argv', [*argv[:-3], 'llvm', '--filter', 'relay']):
                    with self.assertRaises(SystemExit):
                        std_native.main()

    def test_direct_refusal_does_not_hide_other_files_or_change_core_identity(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cases = []
            for package, module in [('core', 'first'), ('std', 'second'), ('std', 'third')]:
                path = root / 'core' / package / 'tests' / (module + '.hirsel')
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text('fn sample() -> bool { true }')
                cases.append(Contract(path, 1, 'sample()', 'true', False, package=package))
            cases.append(Contract(path, 2, 'private()', 'true', False, test_of='third'))

            def invoke(progress, command, *, cwd, capture_output):
                if command[1] == 'lock':
                    return subprocess.CompletedProcess(command, 0)
                entry = command[command.index('--exact') + 1]
                if '/second/' in entry:
                    return cli_result('test', None, 1, refusal='cannot lower sample')
                row = dict(definition=entry, passed=True, source='executed', status=0,
                           stdout='', stderr='', engine='direct')
                return cli_result('test', dict(passed=True, tests=[row]))

            with patch('contract_exec.library_sources', return_value=[]), patch('std_native.Case.run', invoke):
                rows = run(root, root / 'hirsel', None, cases, ['direct'], root / 'rows.json', [])
            self.assertEqual(json.loads((root / 'rows.json').read_text()), rows)
            self.assertCountEqual([row['test'] for row in rows], [case.name for case in cases])
            indexed = {row['test']: row for row in rows}
            self.assertTrue(indexed['core.first:sample']['passed'])
            self.assertTrue(indexed['third:sample']['passed'])
            self.assertEqual(indexed['second:sample']['cause'], 'cannot lower sample')
            for name in ['second:sample', 'third:private']:
                self.assertTrue(indexed[name]['applicable'])
                self.assertFalse(indexed[name]['ran'])
                self.assertFalse(indexed[name]['passed'])

    def test_direct_qualifies_exports_without_mutating_core_calls_or_literals(self):
        from gate_native_laws import client_names, qualify_client
        from std_contracts import direct_std_names

        with tempfile.TemporaryDirectory() as tmp:
            net = Path(tmp) / 'net.hirsel'
            net.write_text('pub fn send_all() {}\npub type Status: key =\n    Up\n    | Down\n')
            sources = {'law': 'net.send_all() net.split() std.net.send_all() "net.send_all()" // net.send_all()\n'}
            with patch('contract_exec.library_sources', return_value=[dict(file=net, modules=['net'])]):
                direct_std_names(Path(tmp), None, sources)
                names = client_names(Path(tmp), None)
            self.assertEqual(sources['law'],
                             'std.net.send_all() net.split() std.net.send_all() "net.send_all()" // net.send_all()\n')
            self.assertEqual(qualify_client(sources['law'], names), sources['law'])
            self.assertEqual(qualify_client('net\n    .send_all(net.Up) std.net.Down "net.Down" // net.Up', names),
                             'std.net\n    .send_all(std.net.Up) std.net.Down "net.Down" // net.Up')

    def test_exec_policy_terminal_digest_vectors(self):
        from std_native import exec_fixture_digest

        image = b'/bin/t', bytes(32), b't', b'/tmp'
        for terminal, expected in [
            (False, '54e1fbb01157e2aa3d580e83067906ad7592c15f3ec03b5581e2abfdca3b5df9'),
            (True, 'a40cfd4171e14c91fe0871da083cb3dac2e66ce7f49f6ac23d05def88628932e'),
        ]:
            profiles = [(b'b', *image, terminal), (b'a', *image, False)]
            self.assertEqual(exec_fixture_digest(profiles), expected)

    def test_typescript_partner_runs_without_a_flag_and_missing_node_fails(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'codec.hirsel').write_text('// expect: run ts_codec_vectors() = true\nfn ts_codec_vectors()->bool { true }')
            cases = discover(root, ['codec:ts_codec_vectors'])
            def missing_node(argv, **kwargs):
                self.assertEqual(argv[0], 'node')
                raise FileNotFoundError('node')
            with patch('std_native.Case.run', side_effect=missing_node), contextlib.redirect_stdout(io.StringIO()):
                with self.assertRaises(FileNotFoundError):
                    run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [])
            failure = subprocess.CompletedProcess(['node'], 1, '', 'codec assertion failed')
            with patch('std_native.Case.run', return_value=failure), contextlib.redirect_stdout(io.StringIO()):
                rows = run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [])
            self.assertEqual(len(rows), 1)
            self.assertFalse(rows[0]['passed'])
            self.assertIn('codec assertion failed', rows[0]['cause'])
            empty = subprocess.CompletedProcess(['node'], 0, '{"cases":0}', '')
            with patch('std_native.Case.run', return_value=empty), contextlib.redirect_stdout(io.StringIO()):
                with self.assertRaisesRegex(ValueError, 'zero cases'):
                    run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [])

    def test_task_law_gets_grant_and_runs_on_three_engines(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'task_law.hirsel').write_text(
                '// expect: run reader(tasks) = true\n'
                'fn reader(tasks:Tasks)->bool waits { true }')
            cases = discover(root, ['task_law'])
            self.assertIn('native_tasks:Tasks', wrapper(cases[0]))
            self.assertIn('reader(native_tasks)', wrapper(cases[0]))
            calls = []
            build_revision = [7]
            def compiler(argv, **kwargs):
                calls.append(argv)
                if argv[0] == str(root / 'evaluator'):
                    self.assertEqual(argv[-1], 'std@1/tests/task_law/native_contract')
                    observed = dict(outcome=dict(kind='returned', values=[1]),
                                    stdout=[], stderr=[], used=0, revision=[7])
                    return subprocess.CompletedProcess(argv, 0, json.dumps(observed).encode(), b'')
                self.assertIn(['--grant', 'Tasks'], [argv[i:i+2] for i in range(len(argv)-1)])
                if argv[1] == 'build':
                    return subprocess.CompletedProcess(argv, 0, json.dumps(dict(result=dict(native=dict(revision=build_revision)))).encode(), b'')
                test = dict(definition='std@1/tests/task_law/native_contract', passed=True,
                            status=0, stdout='', stderr='', engine=backend(argv))
                return runner_result(argv, test)
            class Resident:
                def __init__(self, binary):
                    self.binary = binary
                def __enter__(self):
                    return self
                def evaluate(self, inputs, entry, **options):
                    return compiler([str(self.binary), str(inputs), entry])
                def __exit__(self, *exc):
                    pass
            with (patch('std_native.Evaluator', Resident),
                  patch('std_native.Case.run', side_effect=compiler),
                  patch('std_native.os.getloadavg', return_value=(64, 64, 64)),
                  patch('std_native.time.sleep', side_effect=AssertionError('test waited for host load')),
                  contextlib.redirect_stdout(io.StringIO())):
                rows = run(root, root / 'compiler', root / 'runtime', cases,
                           ['evaluator', 'direct'], None, [], evaluator=root / 'evaluator', compare_revisions=True)
            self.assertEqual(len(calls), 3)
            self.assertEqual([backend(command) for command in calls[1:]], ['direct', 'direct'])
            self.assertTrue(all(r['applicable'] and not r['native_only'] for r in rows))
            self.assertTrue(all(r['ran'] and r['passed'] for r in rows))
            self.assertTrue(rows[0]['revision_matches'])
            build_revision = [8]
            with patch('std_native.Evaluator', Resident), patch('std_native.Case.run', side_effect=compiler), contextlib.redirect_stdout(io.StringIO()):
                mismatch = run(root, root / 'compiler', root / 'runtime', cases,
                               ['evaluator'], None, [], evaluator=root / 'evaluator', compare_revisions=True)
            self.assertFalse(mismatch[0]['passed'])
            self.assertFalse(mismatch[0]['revision_matches'])
            self.assertIn('entry revisions differ', mismatch[0]['cause'])

    def test_selection_never_turns_an_empty_filter_green(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (tests / 'file.hirsel').write_text('// expect: run f(dir) = 7\nfn f(d:Dir)->u64 waits { 7 }')
            cases = discover(root, ['file:f'])
            self.assertEqual(len(cases), 1)
            self.assertIn('native_dir:Dir', wrapper(cases[0]))
            self.assertIn('f(native_dir) == 7', wrapper(cases[0]))
            self.assertIn(' waits', wrapper(cases[0]))
            with self.assertRaisesRegex(ValueError, 'no expect: run'):
                discover(root, ['missing'])

    def test_native_selection_requires_named_laws_before_sharding(self):
        from gate_native_laws import ROOT, select_laws
        cases = discover(ROOT, [])
        select_laws(cases, (1, 2), full=True)
        with self.assertRaisesRegex(AssertionError, 'net:udp_gro_first_truncates'):
            select_laws([c for c in cases if c.file.stem != 'net'], (1, 2), full=True)

    def test_driver_test_outcomes_preserve_oracles_and_reject_partial_discovery(self):
        case = Contract(Path('law.hirsel'), 1, 'law()', 'true', False)
        entry = 'std@1/tests/law/native_contract'
        test = dict(definition=entry, passed=True, status=0, stdout='', stderr='', engine='direct', source='executed')
        with tempfile.TemporaryDirectory() as temp:
            output = Path(temp)
            def result(tests, status=0):
                for row in tests:
                    for stream in ('stdout', 'stderr'):
                        guest_stream(output, row['definition'], stream, row[stream].encode())
                return cli_result('test', dict(tests=tests), status)
            def observe(contract, tests, status=0):
                return test_observation(contract, result(tests, status), entry, output, engine='direct')

            self.assertEqual(observe(case, [test]), (True, None))
            misplaced = subprocess.CompletedProcess([], 0, json.dumps({
                'v': 2, 'command': 'test', 'exit': 0, 'result': None, 'error': None, 'tests': [test],
            }).encode(), b'')
            self.assertFalse(test_observation(case, misplaced, entry, output, engine='direct')[0])
            for tests in [[], [test, test], [dict(test, definition='wrong')],
                          [dict(test, source='cached')], [dict(test, not_run=True)]]:
                self.assertFalse(observe(case, tests)[0])
            self.assertIsNotNone(observe(case, [test], 1)[1])
            self.assertFalse(observe(case, [dict(test, failure=dict(kind='stopped', detail='link failed'))])[0])
            self.assertIsNotNone(observe(case, [dict(test, timed_out=True)])[1])
            fail = Contract(case.file, 1, 'law()', 'fail Bounds', False)
            failed = dict(test, passed=False, status=101, stderr='Bounds at 3\n')
            self.assertEqual(observe(fail, [failed], 1), (True, None))
            self.assertIsNotNone(observe(case, [failed], 1)[1])
            self.assertIsNotNone(observe(fail, [dict(failed, status=None)], 1)[1])

            fail = Contract(case.file, 1, 'law()', 'fail Bounds', False, stderr='é'.encode())
            annotated = dict(failed, stderr='éBounds at 3\n')
            self.assertEqual(observe(fail, [annotated], 1), (True, None))
            for stderr in ['Bounds at 3\n', 'ééBounds at 3\n', 'xBounds at 3\n', 'éOverflow at 3\n']:
                self.assertIsNotNone(observe(fail, [dict(failed, stderr=stderr)], 1)[1])

    def test_replay_requires_a_successful_playback(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'law.hirsel').write_text(
                '// expect: run positive() = true\nfn positive()->bool {true}\n'
                '// expect: run negative() = fail Bounds\nfn negative()->u64 {1}')
            cases = discover(root, [])
            commands = []

            def compiler(command, **kwargs):
                commands.append(command)
                adapted = Path(command[command.index('--inputs') + 1]).parent / 'law.hirsel'
                failed = 'let _ = negative()' in adapted.read_text()
                test = dict(definition='std@1/tests/law/native_contract', passed=not failed,
                            status=101 if failed else 0, stdout='', stderr='Bounds at 3\n' if failed else '',
                            engine=backend(command))
                return runner_result(command, test)

            with patch('std_native.Case.run', side_effect=compiler), contextlib.redirect_stdout(io.StringIO()):
                ordinary = run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [])
                replay = run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [], replay=True)

            self.assertTrue(all(row['passed'] for row in ordinary))
            self.assertEqual(len(commands), 4)
            self.assertTrue(all('--replay' in command for command in commands[2:]))
            self.assertEqual([(row['passed'], row.get('replay')) for row in replay],
                             [(True, 'Sealed'), (False, None)])

    def test_native_walker_uses_driver_tests_for_every_law_on_each_engine(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'law.hirsel').write_text('// expect: run one() = true\nfn one()->bool {true}\n// expect: run two() = fail Bounds\nfn two()->u64 {1}')
            commands = []
            reported_engine = 'direct'

            def compiler(command, **kwargs):
                commands.append(command)
                self.assertEqual(command[1], 'test')
                self.assertNotIn('--entry', command)
                self.assertNotIn('--filter', command)
                self.assertEqual(command[command.index('--test-timeout') + 1], '30')
                self.assertEqual(command.count('--rerun'), 1)
                adapted = Path(command[command.index('--inputs') + 1]).parent / 'law.hirsel'
                failed = 'let _ = two()' in adapted.read_text()
                test = dict(definition='std@1/tests/law/native_contract', passed=not failed,
                            status=101 if failed else 0, stdout='', stderr='Bounds at 3\n' if failed else '')
                self.assertEqual(backend(command), 'direct')
                self.assertIn('--release', command)
                if reported_engine is not None:
                    test['engine'] = reported_engine
                return runner_result(command, test)
            cases = discover(root, [])
            with patch('std_native.Case.run', side_effect=compiler), contextlib.redirect_stdout(io.StringIO()):
                rows = run(root, root / 'compiler', root / 'runtime', cases, ['direct'], None, [])
            self.assertEqual([backend(command) for command in commands], ['direct', 'direct'])
            self.assertEqual(len(rows), len(cases))
            self.assertTrue(all(r['ran'] and r['passed'] for r in rows))
            for reported_engine in ('unexpected', None):
                with patch('std_native.Case.run', side_effect=compiler), contextlib.redirect_stdout(io.StringIO()):
                    [row] = run(root, root / 'compiler', root / 'runtime', cases[:1], ['direct'], None, [])
                self.assertFalse(row['ran'])
                self.assertFalse(row['passed'])
                self.assertIn(f'expected direct execution, reported {reported_engine!r}', row['cause'])

    def test_run_envelope_distinguishes_guest_failure_from_refusal(self):
        case = Contract(Path('law.hirsel'), 1, 'law()', 'fail Bounds', False)
        output = (b'', b'Bounds at 3\n')
        payload = dict(build={'native': {'revision': [7]}}, guest={'exit': 101, 'signal': None})
        expected_failure = cli_result('run', payload, 101, refusal='guest exited with code 101')
        self.assertEqual(entry_observation(case, expected_failure, output), (True, None))
        failed_to_build = cli_result('run', None, 1, refusal='link failed')
        self.assertEqual(entry_observation(case, failed_to_build, output), (False, 'link failed'))
        mismatched = cli_result('run', payload, 1)
        self.assertIn('reported guest exit 101', entry_observation(case, mismatched, output)[1])
        legacy = subprocess.CompletedProcess([], 101, json.dumps(payload).encode(), b'')
        wrong_command = cli_result('test', payload, 101)
        for report in [legacy, wrong_command]:
            self.assertIn('expected a v2 run envelope', entry_observation(case, report, output)[1])
        wrong_exit = subprocess.CompletedProcess([], 1, expected_failure.stdout, b'')
        self.assertIn('its envelope reported 101', entry_observation(case, wrong_exit, output)[1])
        malformed = cli_result('run', dict(payload, guest={'exit': 101}), 101)
        self.assertIn('invalid guest outcome', entry_observation(case, malformed, output)[1])

    def test_expected_failure_is_not_an_arbitrary_process_crash(self):
        case = Contract(Path('test.hirsel'), 1, 'f()', 'fail Bounds', False)
        for status, stderr in [(0, b''), (101, b'Overflow at 3\n'), (-11, b'')]:
            self.assertIsNotNone(observation(case, subprocess.CompletedProcess([], status, b'', stderr)))
        self.assertIsNone(observation(case, subprocess.CompletedProcess([], 101, b'', b'Bounds at 3\n')))
        failure = Contract(case.file, 1, 'f()', 'fail Fail', False)
        self.assertIsNone(observation(failure, subprocess.CompletedProcess([], 101, b'', b'Fail("message") at 3\n')))
        case = Contract(case.file, 1, 'f()', '7', False)
        self.assertIsNotNone(observation(case, subprocess.CompletedProcess([], 1, b'', b'')))
        self.assertIsNotNone(observation(case, subprocess.CompletedProcess([], 0, b'wrong', b'')))

    def test_scripted_partial_write_annotation_and_output_are_exact(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (tests / 'io.hirsel').write_text('// host: first_write 1\n// expect: stdout "éx"\n// expect: run f(out) = true\nfn f(o:Stdout)->bool waits {true}')
            case = discover(root, ['io'])[0]
            self.assertEqual(case.first_write, 1)
            self.assertEqual(case.stdout, 'éx'.encode())
            self.assertIn('native_out:Stdout', wrapper(case))
            entry = 'std@1/tests/io/native_contract'
            output = root / 'outputs'
            command = ['--test-outputs', str(output)]
            report = dict(definition=entry, passed=True, status=0, stdout='éx', stderr='', engine='direct')
            child = runner_result(command, report)
            self.assertEqual(test_observation(case, child, entry, output, engine='direct'), (True, None))
            for raw, diff in [(b'\xc3\xc3\xa9x', 'byte 1 (zero-based): got c3, expected a9'),
                              (b'\xc3', 'byte 1 (zero-based): got EOF, expected a9'),
                              (b'\xffx', 'byte 0 (zero-based): got ff, expected c3'),
                              (b'\xfex', 'byte 0 (zero-based): got fe, expected c3'),
                              ('éx!'.encode(), 'byte 3 (zero-based): got 21, expected EOF')]:
                guest_stream(output, entry, 'stdout', raw)
                ran, cause = test_observation(case, child, entry, output, engine='direct')
                self.assertTrue(ran)
                self.assertIn(f'{case.file}:{case.line} direct: stdout {diff}', cause)
                eval_report = json.dumps(dict(outcome=dict(kind='returned', values=[1]),
                                              stdout=list(raw), stderr=[], used=0)).encode()
                ran, cause = evaluator_observation(case, subprocess.CompletedProcess([], 0, eval_report, b''))
                self.assertTrue(ran)
                self.assertIn(f'{case.file}:{case.line} evaluator: stdout {diff}', cause)

    def test_marked_module_is_test_only_and_rejects_collision(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            library = root / 'core/std'
            tests = library / 'tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root, '[("pool-extra.hirsel", "pool"), ("pool.hirsel", "pool")]')
            sibling = library / 'pool-extra.hirsel'
            sibling.write_text('fn sibling()->u64 {8}')
            (library / 'pool.hirsel').write_text('const SECRET:u64=7\nfn original()->u64 {SECRET}')
            source = '// test-of: std.pool\n// test-reason: private state cannot be reached publicly\n// expect: run probe() = 7\nfn probe()->u64 {SECRET}'
            file = tests / 'private.hirsel'
            file.write_text(source)
            case = discover(root, ['private'])[0]
            self.assertEqual(case.test_of, 'pool')
            built = manifest(root, case, Path('/tmp/combined.hirsel'))
            sources = built['packages'][1]['sources']
            self.assertEqual(sources, [
                dict(file=str(sibling.absolute()), package_path='pool-extra.hirsel',
                     modules=['pool'], signatures=False),
                dict(file='/tmp/combined.hirsel', package_path='pool.hirsel',
                     modules=['pool'], signatures=False),
            ])
            with self.assertRaisesRegex(ValueError, 'collision'):
                test_module(root, file, source.replace('probe', 'sibling'))
            with self.assertRaisesRegex(ValueError, 'collision'):
                test_module(root, file, source.replace('probe', 'original'))
            with self.assertRaisesRegex(ValueError, 'test-reason'):
                test_module(root, file, source.replace('// test-reason:', '// note:'))
            with self.assertRaisesRegex(ValueError, 'only private'):
                test_module(root, file, source + '\npub fn exported() {}')
            ordinary = Contract(file, 1, 'probe()', '7', False)
            self.assertEqual(manifest(root, ordinary, Path('/tmp/test.hirsel'))['packages'][1]['sources'][-1]['modules'], ['tests', 'private'])

    def test_core_marked_and_public_contracts_use_core_without_publishing_tests(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            library = root / 'core/core'
            tests = library / 'tests'
            tests.mkdir(parents=True)
            std_inventory(root)
            (library / 'slots.hirsel').write_text('fn hidden()->u64 {7}')
            marked = tests / 'slots_internal.hirsel'
            marked.write_text('// test-of: core.slots\n// test-reason: only private slots can express this law\n// expect: run law() = 7\nfn law()->u64 {hidden()}')
            case = discover(root, ['core.slots_internal'])[0]
            built = manifest(root, case, Path('/tmp/spliced.hirsel'))
            self.assertEqual(built['packages'][0]['sources'], [dict(file='/tmp/spliced.hirsel', modules=['slots'], signatures=True)])
            self.assertEqual(built['packages'][1]['sources'], [])
            ordinary = tests / 'slots_public.hirsel'
            ordinary.write_text('// expect: run public_law() = 7\nfn public_law()->u64 {7}')
            case = discover(root, ['core.slots_public'])[0]
            built = manifest(root, case, Path('/tmp/public.hirsel'))
            self.assertEqual(built['packages'][0]['sources'][-1], dict(file='/tmp/public.hirsel', modules=['tests', 'slots_public'], signatures=False))
            with self.assertRaisesRegex(ValueError, 'collision'):
                test_module(root, marked, marked.read_text().replace('law', 'hidden'))
            with self.assertRaisesRegex(ValueError, 'must have bodies'):
                test_module(root, marked, marked.read_text() + '\nfn external()->u64')
            with self.assertRaisesRegex(ValueError, 'own library package'):
                test_module(root, marked, marked.read_text().replace('core.slots', 'std.slots'))

    def test_evaluator_fault_is_exact_and_native_is_explicitly_inapplicable(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/core/tests'
            tests.mkdir(parents=True)
            std_inventory(root)
            file = tests / 'misuse.hirsel'
            file.write_text('// test-backend: evaluator\n// test-reason: native slot operations deliberately have no misuse guards\n// expect: run bad() = fault "take of the empty slot at +0"\nfn bad()->u64 {7}')
            cases = discover(root, ['core.misuse'])
            evaluator = root / 'eval'
            evaluator.write_text('#!/usr/bin/env python3\nimport sys\nfor line in sys.stdin:\n print(\'{"outcome":{"kind":"fault","message":"take of the empty slot at +0"}}\', flush=True)\n')
            evaluator.chmod(0o755)
            output = root / 'rows.json'
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                rows = run(root, root / 'must-not-build', root / 'unused-runtime', cases,
                           ['direct'], output, [], evaluator=evaluator)
            self.assertEqual([(r['engine'], r['ran'], r['passed']) for r in rows],
                             [('evaluator', True, True), ('direct', False, None)])
            self.assertEqual(sum(r['applicable'] and not r['passed'] for r in rows), 0)
            self.assertIn('0 ran, 0 passed, 0 not run, 1 not applicable', printed.getvalue())
            self.assertEqual(json.loads(output.read_text()), rows)
            for result in [subprocess.CompletedProcess([], 101, b'', b'take of the empty slot at +0'),
                           subprocess.CompletedProcess([], 0, b'{"outcome":{"kind":"fault","message":"wrong"}}', b'')]:
                self.assertIsNotNone(evaluator_observation(cases[0], result)[1])
            with self.assertRaisesRegex(ValueError, 'require --evaluator'):
                run(root, root / 'unused', root / 'unused', cases, ['direct'], None, [])
            with self.assertRaisesRegex(ValueError, 'fault oracle requires'):
                file.write_text(file.read_text().replace('// test-backend: evaluator\n', ''))
                discover(root, ['core.misuse'])

    def test_unavailable_reachable_body_names_its_first_cause_and_owner(self):
        product = {'reachable': {'first_stops': [{'primary': {'module': 'std@1/x', 'span': {'start': 2, 'end': 4}}, 'rule': 'GAP', 'construct': 'Dest values are not built'}]}}
        cause = first_stop(product)
        self.assertIn('std@1/x:2..4', cause)
        self.assertEqual(owner(cause, [{'row': 'M2', 'message': 'Dest values are not built', 'owner': '895'}]), 'M2 core-check-895')
        self.assertEqual(first_stop({'stopped': 'link: missing symbol'}), 'link: missing symbol')

    def test_cli_rejects_native_only_selector_on_evaluator(self):
        with tempfile.TemporaryDirectory() as temp:
            report = Path(temp) / 'report.json'
            selector = 'io:stderr_bytes_prefix'
            result = subprocess.run([sys.executable, str(Path(__file__).with_name('std_native.py')),
                                     '--backend', 'evaluator', '--evaluator', sys.executable,
                                     '--filter', selector, '--report', str(report)], capture_output=True, text=True)
            self.assertNotEqual(result.returncode, 0, result.stdout)
            self.assertIn(f'no test bodies ran for filter {selector!r}', result.stdout + result.stderr)
            rows = json.loads(report.read_text())
            self.assertEqual([(r['test'], r['ran'], r['applicable']) for r in rows],
                             [(selector, False, False)])

    def test_ordinary_evaluator_laws_and_native_only_accounting(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'plain.hirsel').write_text('// expect: run good() = true\nfn good()->bool {true}\n// expect: run host(out) = true\nfn host(out:Stdout)->bool {true}')
            evaluator = root / 'eval'
            evaluator.write_text('#!/usr/bin/env python3\nimport sys\nfor line in sys.stdin:\n print(\'{"outcome":{"kind":"returned","values":[1]},"used":0}\', flush=True)\n')
            evaluator.chmod(0o755)
            cases = discover(root, [])
            with contextlib.redirect_stdout(io.StringIO()) as printed:
                rows = run(root, None, None, cases, ['evaluator'], None, [], evaluator=evaluator)
            self.assertEqual([(r['ran'], r['passed'], r['native_only']) for r in rows],
                             [(True, True, False), (False, None, True)])
            self.assertIn('2 selected, 1 ran, 1 passed', printed.getvalue())
            self.assertIn('1 native-only', printed.getvalue())
            self.assertEqual(len(manifest(root, cases[0], root / 'adapted')['packages']), 2)
            self.assertIn('@test\npub fn native_contract', wrapper(cases[0]))
            self.assertIn('Result[(),()]', wrapper(cases[0]))
            self.assertNotIn('->u64', wrapper(cases[0]))

    def test_provisional_native_only_laws_reject_xpass_and_disagreement(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            evaluator = root / 'eval'
            for kind, allowed in (
                ('budget', {'kind': 'fault', 'message': 'evaluator instruction budget exhausted'}),
                ('until R8b', {'kind': 'stopped', 'name': 'UnitSocket'}),
            ):
                (tests / 'probe.hirsel').write_text(
                    f'// test-native-only: {kind}: pending evaluator support\n'
                    '// expect: run law() = true\nfn law()->bool {true}\n')
                case, = discover(root, ['probe:law'])
                for response, finding in (
                    (allowed, None),
                    ({'kind': 'returned', 'values': [1]}, 'XPASS'),
                    ({'kind': 'returned', 'values': [0]}, 'engine disagreement'),
                ):
                    with self.subTest(kind=kind, response=response):
                        answer = json.dumps({'outcome': response, 'used': 0})
                        evaluator.write_text(f'#!{sys.executable}\nimport sys\n'
                                             f'for line in sys.stdin:\n print({answer!r}, flush=True)\n')
                        evaluator.chmod(0o755)
                        with contextlib.redirect_stdout(io.StringIO()):
                            row, = run(root, None, None, [case], ['evaluator'], None, [], evaluator=evaluator,
                                       probe_native_only=True)
                        self.assertTrue(row['ran'])
                        self.assertTrue(row['native_only'])
                        if finding is None:
                            self.assertFalse(row['applicable'])
                            self.assertIsNone(row['passed'])
                        else:
                            self.assertTrue(row['applicable'])
                            self.assertFalse(row['passed'])
                            self.assertIn(finding, row['cause'])

    def test_evaluator_disagreement_is_a_finding_not_an_inapplicable_law(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            tests = root / 'core/std/tests'
            tests.mkdir(parents=True)
            (root / 'core/core').mkdir()
            std_inventory(root)
            (tests / 'bad.hirsel').write_text('// expect: run law() = 7\nfn law()->u64 {7}')
            evaluator = root / 'eval'
            for message, expected_owner in [('write to lent place', 'core-form-883'),
                                            ('external functions do not run here', 'core-ops-914')]:
                report = json.dumps(dict(outcome=dict(kind='fault', message=message)))
                evaluator.write_text('#!/usr/bin/env python3\nimport sys\nfor line in sys.stdin:\n print(' + repr(report) + ', flush=True)\n')
                evaluator.chmod(0o755)
                with contextlib.redirect_stdout(io.StringIO()):
                    rows = run(root, None, None, discover(root, []), ['evaluator'], None, [], evaluator=evaluator)
                self.assertTrue(rows[0]['ran'])
                self.assertTrue(rows[0]['applicable'])
                self.assertFalse(rows[0]['passed'])
                self.assertEqual(rows[0]['owner'], expected_owner)


if __name__ == '__main__':
    unittest.main()
