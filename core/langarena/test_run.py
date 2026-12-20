import argparse
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import run


REAL_RUN = subprocess.run
CONTROL = Path(os.environ["HIRSEL_LANGARENA"]) / "rust"
MATCHED = Path(os.environ["HIRSEL_LANGARENA_MATCHED"])


def fixture_version(command, **kwargs):
    exporter = os.environ.get('HIRSEL_CONFIG_EXPORTER')
    if exporter and command[0] == Path(exporter).resolve():
        return REAL_RUN(command, stdout=subprocess.PIPE, check=True, **kwargs).stdout
    return 'fixture'


class DirectTests(unittest.TestCase):
    def test_correctness_keeps_every_row_and_builds_each_local_port_once(self):
        config = run.ROOT / 'core/langarena/rust/test.js'
        tasks = [row['name'] for row in json.loads(config.read_bytes())]
        with patch.object(run, 'direct_build', return_value=(Path('program'), None)) as build, patch.object(
                run, 'direct_case', return_value=None) as execute, patch('sys.stdout', new_callable=io.StringIO) as out:
            self.assertEqual(run.correctness(['--compiler', 'hirsel']), 1)
        rows = [json.loads(line) for line in out.getvalue().splitlines()]
        self.assertCountEqual([row['task'] for row in rows], tasks)
        self.assertEqual({row['task'] for row in rows if row['status'] == 'blocked'}, run.MOVED)
        ports = {p.stem for p in (run.ROOT / 'core/langarena').glob('*.hirsel')} - {'helper', 'harness'}
        self.assertCountEqual([call.args[2] for call in build.call_args_list], ports)
        self.assertEqual(execute.call_count, len(tasks) - len(run.MOVED))

    def test_direct_requires_exact_stdout_silent_stderr_and_success(self):
        task = 'Fixture::Run'
        good = b'Fixture::Run checksum=7 expected=7 status=OK\n'
        for code, out, err in [(0, good, b''), (1, good, b''), (0, good, b'error'), (0, good[:-1], b'')]:
            with self.subTest(code=code, out=out, err=err), patch.object(
                    run.subprocess, 'run', return_value=subprocess.CompletedProcess([], code, out, err)):
                failure = run.direct_case(Path('program'), b'[]', task, 7)
                self.assertEqual(failure is None, (code, out, err) == (0, good, b''))


class BuildDenominatorTests(unittest.TestCase):
    def test_imported_fresh_row_cannot_prime_the_live_build_store(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tools = {'compiler_build_profile': 'release'}
            sample = {'status': 'ok', 'instructions': 100, 'seconds': 1, 'max_rss_kib': 1}
            counts = dict(hirsel=100, matched=50, idiomatic=500)
            rows = [dict(scenario=scenario, source_lines=counts,
                         samples=dict(hirsel=sample, matched=sample), ratios={})
                    for scenario in ['check-fresh', 'build-fresh']]
            resume = root / 'previous.json'
            resume.write_text(json.dumps(dict(module='base64', backend='llvm', toolchain=tools,
                                              source_lines=counts, rows=rows)))
            args = argparse.Namespace(rust_control=CONTROL, out=root / 'new', backend='llvm', module='base64', suite=False,
                                      matched_source=MATCHED / 'base64.rs',
                                      matched_author='langs-numeric-920', compiler=root / 'compiler',
                                      runtime=root / 'runtime', resume=resume, diagnostic=False, toolchain=tools,
                                      limit=64 << 20)
            commands = []

            def measure(command, directory):
                commands.append(command)
                directory.mkdir()
                (directory / 'stdout').write_text('{"result":{"accepted":true}}')
                return dict(sample, directory=directory)

            with patch.object(run.subprocess, 'check_output', side_effect=fixture_version), patch.object(
                    run._measure, 'sample', side_effect=measure), patch.object(run, 'wait_load'), patch('builtins.print'):
                result = run.build_samples(args)
            self.assertEqual([Path(command[0]).name for command in commands], ['rustc', 'rustc'])
            self.assertEqual(result, 1)
            rows = json.loads((args.out / 'build-report.json').read_text())['rows']
            self.assertEqual([row['samples']['hirsel']['status'] for row in rows],
                             ['ok', 'ok', 'blocked', 'blocked'])

    def test_reused_body_edit_counts_inserted_line_without_sampling(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            tools = {'compiler_build_profile': 'release', 'runtime_archive_profile': 'shipping-release-fat-lto'}
            previous = {'module': 'base64', 'backend': 'llvm', 'toolchain': tools,
                        'source_lines': {'hirsel': 100, 'idiomatic': 5317, 'matched': 164}, 'rows': []}
            for scenario in ['check-fresh', 'build-fresh', 'build-reuse', 'build-edit']:
                previous['rows'].append({'scenario': scenario, 'source_lines': dict(previous['source_lines']),
                                        'samples': {side: {'status': 'ok', 'instructions': 1000, 'seconds': 1, 'max_rss_kib': 1}
                                                    for side in ['hirsel', 'matched']}, 'ratios': {}})
            resume = root / 'previous.json'
            resume.write_text(json.dumps(previous))
            args = argparse.Namespace(rust_control=CONTROL, out=root / 'new', backend='llvm', module='base64', suite=False,
                                      matched_source=MATCHED / 'base64.rs',
                                      matched_author='langs-numeric-920', compiler=root / 'unused', runtime=root / 'unused',
                                      resume=resume, diagnostic=False, toolchain=tools, limit=64 << 20)
            with patch.object(run.subprocess, 'check_output', side_effect=fixture_version), patch.object(
                    run._measure, 'sample', side_effect=AssertionError('completed sample repeated')):
                self.assertEqual(run.build_samples(args), 0)
            result = json.loads((args.out / 'build-report.json').read_text())
            edit = result['rows'][-1]
            self.assertEqual(edit['source_lines']['matched'], result['source_lines']['matched'] + 1)
            self.assertEqual(edit['samples']['matched']['instructions'], 1000)
            self.assertEqual(edit['samples']['matched']['k_instructions_per_source_line'],
                             1000 / edit['source_lines']['matched'] / 1000)


class ReviewTests(unittest.TestCase):
    def test_authorized_third_lane_review_and_no_self_review(self):
        with tempfile.TemporaryDirectory() as tmp:
            source = Path(tmp) / 'json.rs'
            source.write_text('// Reviewed-by: core-regions-pools-922 scope Json3\n')
            self.assertTrue(run.reviewed(source, 'langs-text-921'))
            self.assertFalse(run.reviewed(source, 'core-regions-pools-922'))
            source.write_text('// Reviewed-by: unassigned-lane\n')
            self.assertFalse(run.reviewed(source, 'langs-text-921'))


class MatchedControlTests(unittest.TestCase):
    def test_altered_or_missing_sibling_is_refused_before_output(self):
        for case in ['altered', 'missing']:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                for name in ['base64.rs', 'support.rs']:
                    shutil.copyfile(MATCHED / name, root / name)
                sibling = root / 'support.rs'
                if case == 'missing':
                    sibling.unlink()
                else:
                    data = sibling.read_bytes()
                    sibling.write_bytes(data[:-1] + bytes([data[-1] ^ 1]))
                argv = ['run.py', '--rust-control', str(CONTROL), '--compiler', str(root / 'compiler'),
                        '--runtime', str(root / 'runtime'), '--module', 'base64', '--task', 'Base64::Encode',
                        '--backend', 'llvm', '--idiomatic', str(root / 'rust'), '--matched-source', str(root / 'base64.rs'),
                        '--out', str(root / 'out')]
                with patch.object(sys, 'argv', argv), patch.object(run, 'vendor_check'), patch(
                        'sys.stderr', new_callable=io.StringIO) as stderr, self.assertRaises(SystemExit) as refusal:
                    run.main()
                self.assertEqual(refusal.exception.code, 2)
                self.assertIn(str(sibling), stderr.getvalue())
                self.assertFalse((root / 'out').exists())


class ProfileResumeTests(unittest.TestCase):
    def test_resume_runs_only_sides_whose_inputs_changed(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            config = root / 'config.json'
            config.write_text('[{"name":"Fixture::Run","checksum":7,"iterations":1}]')
            idiomatic = root / 'rust'
            matched = root / 'matched'
            source = MATCHED / 'base64.rs'
            idiomatic.write_bytes(b'first Rust binary')
            matched.write_bytes(b'matched binary')
            tools = {'runtime_archive_sha256': 'first'}
            calls = []

            def measure(command, directory, task, expected, **kwargs):
                calls.append((directory.name, command[-1]))
                if directory.name == 'matched-run':
                    count = int(command[-1]) * 30
                elif directory.name == 'idiomatic-run':
                    count = 120 if idiomatic.read_bytes().startswith(b'first') else 60
                else:
                    count = 240
                return dict(status='ok', instructions=count, seconds=1, max_rss_kib=1)

            def invoke(name, argument, resume=None):
                argv = ['run.py', '--rust-control', str(CONTROL), '--compiler', str(root / 'compiler'), '--runtime', str(root / 'runtime'),
                        '--module', 'base64', '--task', 'Fixture::Run', '--backend', 'llvm',
                        '--idiomatic', str(idiomatic), '--matched', str(matched), '--matched-source', str(source),
                        '--config', str(config), '--out', str(root / name), '--matched-args', argument]
                if resume:
                    argv += ['--resume', str(resume)]
                with patch.object(sys, 'argv', argv):
                    self.assertEqual(run.main(), 0)
                return root / name / 'report.json'

            with patch.object(run, 'vendor_check'), patch.object(
                    run, 'toolchain_identity', side_effect=lambda *args: dict(tools)), patch.object(
                    run.subprocess, 'check_output', side_effect=fixture_version), patch.object(
                    run.subprocess, 'run', return_value=SimpleNamespace(returncode=0, stdout=b'', stderr=b'')), patch.object(
                    run, 'observe', side_effect=measure), patch.object(
                    run.os, 'sched_getaffinity', return_value={16}), patch.object(
                    run.os, 'sched_setaffinity'), patch.object(run, 'wait_load'), patch('builtins.print'):
                first = invoke('first', '2')
                calls.clear()
                tools['runtime_archive_sha256'] = 'second'
                second = invoke('second', '2', first)
                self.assertEqual(calls, [('hirsel-run', 'Fixture::Run')])
                calls.clear()
                idiomatic.write_bytes(b'replacement Rust binary')
                updated = invoke('updated', '4', second)
                self.assertEqual(calls, [('idiomatic-run', 'Fixture::Run'), ('matched-run', '4')])
            ratios = json.loads(updated.read_text())['ratios']
            self.assertEqual(ratios['idiomatic']['instructions'], 4)
            self.assertEqual(ratios['matched']['instructions'], 2)

    def test_profile_below_threshold_preserves_primary_samples_even_on_build_failure(self):
        for build_exit in [0, 1]:
            with self.subTest(build_exit=build_exit), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                tools = {'compiler_build_profile': 'release',
                         'runtime_archive_profile': 'shipping-release-fat-lto'}
                config = {'name': 'Fixture::Run', 'checksum': 7, 'iterations': 1}
                (root / 'config.json').write_text(json.dumps([config]))
                sample = {'status': 'ok', 'instructions': 100, 'seconds': 1, 'max_rss_kib': 1}
                (root / 'rust').write_bytes(b'idiomatic binary')
                (root / 'matched').write_bytes(b'matched binary')
                argv = ['run.py', '--rust-control', str(CONTROL), '--compiler', str(root / 'compiler'), '--runtime', str(root / 'runtime'),
                        '--module', 'base64', '--task', 'Fixture::Run', '--backend', 'llvm',
                        '--idiomatic', str(root / 'rust'), '--matched', str(root / 'matched'),
                        '--matched-source', str(MATCHED / 'base64.rs'), '--config', str(root / 'config.json')]
                calls = []

                def execute(command, **kwargs):
                    calls.append(command)
                    if 'build' in command:
                        output = Path(command[command.index('-o') + 1])
                        status = build_exit if output.parent.name == 'new' else 0
                        if status == 0:
                            output.write_bytes(b'profile fixture')
                        return SimpleNamespace(returncode=status, stdout=b'', stderr=b'')
                    return SimpleNamespace(returncode=0)

                with patch.object(run, 'vendor_check'), patch.object(
                        run, 'toolchain_identity', return_value=tools), patch.object(
                        run.subprocess, 'check_output', side_effect=fixture_version), patch.object(
                        run.subprocess, 'run', side_effect=execute), patch.object(run, 'observe',
                        side_effect=[dict(sample) for _ in range(3)]) as observe, patch.object(
                        run.os, 'sched_getaffinity', return_value={16}), patch.object(
                        run.os, 'sched_setaffinity'), patch.object(run, 'wait_load'), patch('builtins.print'):
                    previous = root / 'previous/report.json'
                    with patch.object(sys, 'argv', argv + ['--out', str(previous.parent)]):
                        self.assertEqual(run.main(), 0)
                    calls.clear()
                    with patch.object(sys, 'argv', argv + ['--resume', str(previous), '--out', str(root / 'new'), '--profile-always']):
                        self.assertEqual(run.main(), build_exit)
                self.assertEqual(observe.call_count, 3)
                result = json.loads((root / 'new/report.json').read_text())
                self.assertEqual(result['samples'], json.loads(previous.read_text())['samples'])
                self.assertTrue(all(row['instructions'] == 1 for row in result['ratios'].values()))
                self.assertFalse((root / 'new/hirsel-run').exists())
                self.assertEqual(sum('record' in command for command in calls), int(build_exit == 0))


if __name__ == '__main__':
    unittest.main()
