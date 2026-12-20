#!/usr/bin/env python3
"""Filtered gates follow live case identities through cost and width ownership."""
from pathlib import Path
from io import StringIO
import json
from contextlib import contextmanager
from types import SimpleNamespace
import runpy
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]


class FakePopen:
    """Test double at the real Popen launch boundary of tools/test-filter."""

    def __init__(self, returncode=0, output=''):
        self.returncode = returncode
        self.output = output
        self.calls = []

    def __call__(self, command, **kwargs):
        self.calls.append((command, kwargs))
        out = StringIO(self.output) if kwargs.get('stdout') is not None else None
        return SimpleNamespace(
            pid=1,
            stdout=out,
            stderr=None,
            returncode=self.returncode,
            wait=lambda timeout=None: self.returncode,
            poll=lambda: self.returncode,
        )


class FilterOwners(unittest.TestCase):
    def setUp(self):
        self.tool = runpy.run_path(str(ROOT / 'tools/test-filter'))
        self.scratch = tempfile.TemporaryDirectory()
        self.addCleanup(self.scratch.cleanup)
        self.root = Path(self.scratch.name)
        (self.root / 'tools/buck2').mkdir(parents=True)
        self.graph = {'root//:suite-shard-1': dict(test_binary='suite')}
        self.globals = self.tool['plan'].__globals__
        self.patcher = patch.dict(self.globals, ROOT=self.root)
        self.patcher.start()
        self.addCleanup(self.patcher.stop)


    def test_host_required_body_has_one_host_owner_even_under_a_positive_filter(self):
        host = 'root//:suite-openat2.outer.host'
        self.assertEqual(self.tool['family'](host), 'suite')
        self.graph[host] = dict(test_binary='suite', labels=['requires-openat2'],
                                extra_env={'HIRSEL_TEST_DEDICATED_CASE': 'x'})
        with patch.dict(self.globals, listing=lambda _b, _g, _c, args: set() if '--ignored' in args else {'x'}):
            targets, cases = self.tool['plan'](['suite'], [], ['x'], self.graph)
        self.assertEqual(targets, {host: ['x']})
        self.assertEqual(cases, {'suite': {'x'}})
        homes = self.tool['owners'](self.graph, {'suite': {'x', 'z'}}, {})
        self.assertEqual(homes[('suite', 'x')], host)
        self.assertNotEqual(homes[('suite', 'z')], host)



    def test_exact_filters_keep_full_inventory_shard_owners(self):
        names = {"alpha", "beta", "delta", "epsilon", "gamma", "host"}
        host = 'root//:suite-openat2.outer.host'
        for i in range(4):
            self.graph[f'root//:suite-shard-{i + 1}'] = dict(
                test_binary='suite',
                extra_env=dict(HIRSEL_TEST_SHARD_COUNT='4', HIRSEL_TEST_SHARD_INDEX=str(i),
                               HIRSEL_TEST_HOST_CASES='host'))
        self.graph[host] = dict(test_binary='suite', labels=['requires-openat2'],
                                extra_env={'HIRSEL_TEST_DEDICATED_CASE': 'host'})
        ignored = {"beta", "gamma"}

        def listing(_binary, _graph, _config, args):
            selected = {args[0]} if '--exact' in args else names
            return selected & ignored if '--ignored' in args else selected

        expected = {"alpha": 1, "beta": 2, "delta": 3, "epsilon": 4, "gamma": 1}
        with patch.dict(self.globals, listing=listing):
            for name in sorted(names):
                with self.subTest(name=name):
                    filters = [name, '--exact', *(['--ignored'] if name in ignored else [])]
                    targets, cases = self.tool['plan'](['suite'], [], filters, self.graph)
                    owner = host if name == 'host' else f'root//:suite-shard-{expected[name]}'
                    self.assertEqual(targets, {owner: [name]})
                    self.assertEqual(cases, {'suite': {name}})

    def test_discovery_reads_a_closed_inventory_without_a_duplicate_list_flag(self):
        for inventory in (False, True):
            graph = {'root//:suite': {'test_binary': 'suite', 'executor': 'RE'}}
            if inventory:
                graph['root//:suite-inventory'] = {'test_binary': '', 'executor': 'RE'}
            closed = []
            @contextmanager
            def recorded(_):
                yield self.root / 'events.pb.zst'
                closed.append(True)
            def reports(_):
                self.assertEqual(closed, [True])
                return {'suite': {'details': 'z: test\n'}}
            events = self.globals['event_logs']
            launcher = FakePopen(returncode=0)
            with self.subTest(inventory=inventory), patch.object(events, 'recorded', recorded), \
                    patch.object(events, 'test_results', reports), \
                    patch.object(self.globals['subprocess'], 'Popen', launcher):
                self.assertEqual(self.tool['listing']('suite', graph, [], ['z']), {'z'})
                command = launcher.calls[0][0]
                self.assertIn('//:suite-inventory' if inventory else '//:suite', command)
                self.assertEqual(command.count('--test-arg=--list'), 0 if inventory else 1)

    def test_discovery_preserves_literal_filters_and_paired_values(self):
        arguments = ['--exact', '--skip', 'skip value', '--logfile', 'unused log',
                     '--format=json', '--', '--format=literal']
        self.assertEqual(self.tool['listing_arguments'](arguments),
                         ['--format=terse', '--color=never', '--exact', '--skip', 'skip value',
                          '--', '--format=literal'])

    def test_scoped_suite_intersects_caller_selection_and_keeps_dedicated_owners(self):
        shard, host = 'root//:suite-shard-1', 'root//:suite-openat2.outer.host'
        self.graph[shard]['extra_env'] = {'HIRSEL_TEST_SUITE_ARG_COUNT': '4'}
        self.graph[host] = dict(test_binary='suite', labels=['requires-openat2'],
                                extra_env={'HIRSEL_TEST_DEDICATED_CASE': 'host'})

        def listing(_binary, _graph, _config, _args, *, target=None):
            return {'native'} if target == shard else {'native', 'excluded', 'unrelated', 'host'}

        with patch.dict(self.globals, listing=listing):
            targets, cases = self.tool['plan'](['suite'], [], ['--include-ignored'], self.graph)
        self.assertEqual(cases, {'suite': {'native', 'host'}})
        self.assertEqual(targets, {shard: ['native'], host: ['host']})

    def test_executor_is_reported_before_discovery_and_each_owner_runs(self):
        prof, pool = 'local-suite-unittest', 'hirsel-core-ir-unittest'
        local = 'local (local-execution)'
        events = self.globals['event_logs']
        for binaries, options, expected in (
            ([prof], [], [local]),
            ([pool], [], ['RE']),
            ([pool, prof], [], ['RE', local]),
            ([pool], ['-c', 'hirsel.tests=host'], ['local']),
        ):
            graph = {'root//:' + name: dict(test_binary=name, pool=name != prof and not options,
                                           labels=['local-execution'] if name == prof else [])
                     for name in binaries}
            launches = []
            stderr = StringIO()

            @contextmanager
            def recorded(_):
                yield self.root / 'events.pb.zst'

            def run(command, *, event_log, capture_output=False):
                launches.append((command, stderr.getvalue()))
                return SimpleNamespace(returncode=0)

            def reports(_, *, all_results=False):
                if not all_results:
                    return {'listing': dict(details='case: test\n')}
                return [(name, dict(status=events.PASS, provenance=dict(execution='fresh', command_succeeded=True)))
                        for name in binaries]

            config = {'hirsel.tests': 'host' if options else 'pool'}
            with self.subTest(binaries=binaries, options=options), patch.dict(
                self.globals, graph_for=lambda *_: graph, _run_buck=run,
            ), patch.object(self.globals['subprocess'], 'check_output', return_value=json.dumps(config)), \
                    patch.object(events, 'recorded', recorded), patch.object(events, 'test_results', reports), \
                    patch('sys.stderr', stderr), patch('sys.stdout', StringIO()):
                self.assertEqual(self.tool['main']([*options, *binaries, '--', 'case', '--exact', '--include-ignored']), 0)
                self.assertEqual(len(launches), len(binaries) + 1)
                for index, (name, executor) in enumerate(zip(binaries, expected)):
                    command, discovery = launches[index]
                    self.assertIn('//:' + name, command)
                    self.assertIn(f'discovery //:{name} executor {executor}', discovery)
                    self.assertIn('root//:' + name, launches[-1][0])
                    self.assertIn(f'owner root//:{name} executor {executor}', launches[-1][1])
                self.assertIn('configured default RE', launches[0][1])
                if options:
                    self.assertIn('per-invocation override', launches[0][1])

    def test_filtered_execution_uses_the_launcher_verdict(self):
        target, name = 'suite-shard-1', 'outer::case'

        @contextmanager
        def recorded(_):
            yield self.root / 'events.pb.zst'

        events = self.globals['event_logs']
        for status, details, code in (
            (events.PASS, f'test {name} ... body output\nok\n', 0),
            (events.FAIL, f'test {name} ... ok\n', 2),
        ):
            launcher = FakePopen(returncode=0)
            with self.subTest(status=status), patch.dict(
                self.globals, plan=lambda *_: ({'root//:' + target: [name]}, {'suite': {name}}),
                graph_for=lambda *_: self.graph, print_execution_route=lambda _: 'RE',
            ), patch.object(events, 'recorded', recorded), patch.object(
                events, 'test_results', return_value=[(target, dict(
                    status=status, details=details, provenance=dict(execution='fresh', command_succeeded=True)))],
            ), patch.object(self.globals['subprocess'], 'Popen', launcher):
                argv = ['suite', '--', name, '--exact', '--nocapture']
                if code:
                    with self.assertRaisesRegex(ValueError, 'missing verified pass'):
                        self.tool['main'](argv)
                else:
                    self.assertEqual(self.tool['main'](argv), 0)
                self.assertIn(f'HIRSEL_TEST_FILTER_CASES=root//:{target} {name}', launcher.calls[0][0])

    def test_batches_continue_only_after_plain_test_failures(self):
        events = self.globals['event_logs']
        targets = {f'root//:{name}': ['case'] for name in 'abcde'}
        passed = dict(status=events.PASS, provenance=dict(execution='fresh', command_succeeded=True))
        failed = dict(status=events.FAIL, provenance=dict(signed_exit_code=101))
        interrupted = dict(status=events.FAIL, provenance=dict(signed_exit_code=125))

        for status, results, expected, batches in (
            (0, [('c', passed), ('d', passed)], 32, 3),
            (3, [], 3, 2),
            (137, [], 137, 2),
            (32, [('c', failed), ('d', interrupted)], 32, 2),
            (32, [('c', failed), ('d', dict(status=events.INFRA_FAILURE))], 32, 2),
            (32, [('c', failed)], 32, 2),
            (32, [('c', passed), ('d', passed)], 32, 2),
        ):
            reports = [[('a', failed), ('b', passed)], results, [('e', passed)]]
            launches = []

            @contextmanager
            def recorded(_):
                yield len(launches)

            def run(command, *, event_log):
                launches.append(command)
                return SimpleNamespace(returncode=(32, status, 0)[event_log])

            with self.subTest(status=status, results=results), patch.dict(
                self.globals, plan=lambda *_: (targets, {}), graph_for=lambda *_: {t: {} for t in targets},
                print_execution_route=lambda _: 'RE', _run_buck=run,
            ), patch.object(events, 'recorded', recorded), patch.object(
                events, 'test_results', side_effect=lambda log, *, all_results: reports[log],
            ), patch('sys.stdout', new_callable=StringIO):
                self.assertEqual(self.tool['main'](['suite', '--', 'case']), expected)
                self.assertEqual(len(launches), batches)

    def test_selector_matching_no_body_fails_the_run_and_its_listing(self):
        # Docstring contract: "The run ... requires a body." libtest filters are
        # substrings, so 'a|b' matches nothing; neither form may report success.
        for options in ([], ['--list']):
            launcher = FakePopen(returncode=0)
            with self.subTest(options=options), patch.dict(
                self.globals, graph_for=lambda *_: self.graph, print_execution_route=lambda _: None,
                listing=lambda *_a, **_k: set(),
            ), patch.object(self.globals['subprocess'], 'Popen', launcher), \
                    patch('sys.stdout', new_callable=StringIO):
                with self.assertRaisesRegex(ValueError, r"'a\|b'.*no runnable test bodies.*suite-shard-1"):
                    self.tool['main']([*options, 'suite', '--', 'a|b'])
                self.assertEqual(launcher.calls, [])

    def test_scenario_listing_uses_canonical_selectors(self):
        target = 'root//:scenario-gate'
        names = ['ordered_move', 'pkg@1/leaf/seeded_case']
        graph = {target: dict(labels=['gate'])}
        with patch.dict(self.globals, graph_for=lambda *_: graph, print_execution_route=lambda _: None,
                        SCENARIOS={'scenario-gate': dict.fromkeys(names, ())}), \
                patch('sys.stdout', new_callable=StringIO) as output:
            self.assertEqual(self.tool['main'](['--list', 'scenario-gate', '--']), 0)
            self.assertEqual(json.loads(output.getvalue())['cases'], {'scenario-gate': names})

    def test_dev_subscription_requires_exactly_one_scenario_receipt(self):
        target, case = 'core-wire-dev-subscription', 'cli_dev_restores_subscription'
        graph = {'root//:' + target: dict(labels=['gate'])}
        events = self.globals['event_logs']
        marker = 'HIRSEL_SCENARIO ' + json.dumps(dict(case=case, verdict='pass', checkpoint='assertions complete'))

        @contextmanager
        def recorded(_):
            yield self.root / 'events.pb.zst'

        def reports(_log, *, all_results, invocation):
            invocation.update(git_revision='a' * 40, has_local_changes=False)
            return [(target, dict(status=events.PASS, details=details,
                                  provenance=dict(execution='fresh', command_succeeded=True)))]

        for details, code in (('', 2), (marker, 0), (marker + '\n' + marker, 2)):
            launcher = FakePopen(returncode=0)
            with self.subTest(details=details), patch.dict(
                self.globals, graph_for=lambda *_: graph, print_execution_route=lambda _: None,
            ), patch.object(events, 'recorded', recorded), patch.object(events, 'test_results', reports), \
                    patch.object(self.globals['subprocess'], 'Popen', launcher), \
                    patch('sys.stdout', new_callable=StringIO):
                self.assertEqual(self.tool['main']([target, '--', case, '--exact']), code)
                self.assertIn('--test-arg=' + case, launcher.calls[0][0])

    def test_scenario_replay_requires_matching_fresh_evidence_with_warm_builds(self):
        case, target = 'pkg@1/leaf/seeded_case', 'scenario-gate'
        label = 'root//:' + target
        graph = {label: dict(labels=['gate'])}
        events = self.globals['event_logs']

        @contextmanager
        def recorded(_):
            yield self.root / 'events.pb.zst'

        for result_case, execution, status, code in (
            (case, 'fresh', events.PASS, 0), (case, 'cached', events.PASS, 2),
            ('other_case', 'fresh', events.PASS, 2), (case, 'fresh', events.SKIP, 2),
            (None, 'fresh', events.PASS, 2),
        ):
            marker = dict(case=result_case, verdict='pass', checkpoint='assertions complete', seed=41)
            row = dict(status=status, details='HIRSEL_SCENARIO ' + json.dumps(marker),
                       provenance=dict(execution=execution, command_succeeded=True))

            def reports(_log, *, all_results, invocation):
                self.assertTrue(all_results)
                invocation.update(git_revision='a' * 40, has_local_changes=False)
                return [(target, row)] if result_case else []

            launcher = FakePopen(returncode=0)
            with self.subTest(case=result_case, execution=execution, status=status), patch.dict(
                self.globals, graph_for=lambda *_: graph, print_execution_route=lambda _: None,
                SCENARIOS={target: {case: ('seeded',)}},
            ), patch.object(events, 'recorded', recorded), patch.object(events, 'test_results', reports), \
                    patch.object(self.globals['subprocess'], 'Popen', launcher), \
                    patch('sys.stdout', new_callable=StringIO) as output:
                self.assertEqual(self.tool['main'](['--seed', '41', target, '--', case, '--exact']), code)
                command = launcher.calls[0][0]
                self.assertIn('--test-arg=' + case, command)
                self.assertIn('--test-arg=41', command)
                receipt = json.loads(output.getvalue().splitlines()[-1])
                self.assertEqual(receipt['sha'], 'a' * 40)
                self.assertNotIn('--no-remote-cache', command)
                self.assertEqual(receipt['execution'], execution if result_case else 'unknown')
                self.assertEqual(receipt['replay'], ' '.join(
                    ['tools/test-filter', f'--seed 41 //:{target} -- {case} --exact']))
                self.assertEqual(receipt['verdict'], 'pass' if code == 0 else 'incomplete')



if __name__ == '__main__':
    unittest.main()
