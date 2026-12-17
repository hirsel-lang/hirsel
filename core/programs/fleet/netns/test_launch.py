"""Check the launch contract without starting a process or network namespace."""
import hashlib
from io import BytesIO
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

import observers
import two_hub
import wake_holder


class LaunchTest(unittest.TestCase):
    def setUp(self):
        root = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.records = []
        self.ctx = SimpleNamespace(
            run=root / 'run',
            hosts={'hub-a': dict(address='10.77.0.1', port='p0'), 'hub-b': dict(address='10.77.0.2', port='p1')},
            record=lambda phase, source, **fields: self.records.append((phase, source, fields)),
        )
        for hub in self.ctx.hosts:
            (self.ctx.run / hub / 'state').mkdir(parents=True)
        self.holder = self.ctx.run / 'hub-a/state/groups/holder'
        self.holder.mkdir(parents=True)
        self.kit, self.client = root / 'kit', root / 'native client'
        inventory = b''
        for name in ('hirsel', 'libexec/hirsel/store_desk'):
            path = self.kit / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(name.encode())
            path.chmod(0o700)
            inventory += f'{hashlib.sha256(path.read_bytes()).hexdigest()}  {name}\n'.encode()
        (root / 'kit.sha256').write_bytes(inventory)
        (root / 'receipt.json').write_text(json.dumps(dict(inventory_sha256=hashlib.sha256(inventory).hexdigest())))
        self.client.touch(mode=0o700)
        self.manifest = root / 'launch.json'
        self.inputs = dict(kit=str(self.kit), client=str(self.client), group='group:holder@1', collection='effects')
        self.inputs['routes'] = dict(primary=dict(hub='hub-b', name='withdraw.test'),
                                     sibling=dict(hub='hub-a', name='survive.test'))
        self.manifest.write_text(json.dumps(self.inputs))
        (self.ctx.run / 'client').mkdir()
        (self.ctx.run / 'client/roots.pem').write_bytes(b'test roots')
        self.client.with_suffix('.json').write_text(json.dumps(dict(
            kit=hashlib.sha256((self.kit.parent / 'kit.sha256').read_bytes()).hexdigest(),
            sha256=hashlib.sha256(b'').hexdigest())))

    def stage_receipt(self):
        self.reader = self.client.with_name('fleet-receipt')
        self.reader.write_bytes(b'reader')
        self.reader.chmod(0o700)
        self.inventory = hashlib.sha256((self.kit.parent / 'kit.sha256').read_bytes()).hexdigest()
        self.reader.with_suffix('.json').write_text(json.dumps(dict(
            kit=self.inventory, sha256=hashlib.sha256(b'reader').hexdigest())))
        self.inputs['origin_receipt'] = dict(catalog='a' * 16 + 'b' * 16, request='c' * 32, digest='d' * 64)
        self.manifest.write_text(json.dumps(self.inputs))
        self.ctx._holder_identity = ('e' * 64, 'f' * 32)
        self.ctx.exec = Mock(return_value=SimpleNamespace(returncode=0, stdout='1' * 64 + '\n'))

    def test_receipt_uses_launch_pin_and_woken_release_only_at_collect(self):
        self.stage_receipt()
        observers.hub_argv(self.ctx, 'hub-a')
        self.manifest.unlink()
        for phase in two_hub.PHASES[:-1]:
            self.assertEqual(observers.compiler(self.ctx, phase), [])
        self.ctx.exec.assert_not_called()
        with patch.object(observers, 'OBSERVERS', [(observers.COMPILER, observers.compiler)]):
            two_hub.observe(self.ctx, 'collect')
        self.ctx.exec.assert_called_once_with('hub-a', [self.reader, 'a' * 16, 'b' * 16, 'c' * 32,
                                                       'd' * 64, 'withdraw.test', 'e' * 64], 15)
        self.assertEqual(self.records, [('collect', 'compiler', dict(
            observation='receipt_identity', kind='identity', outcome=None, attempt=None, grant=None,
            host='hub-a', detail=dict(receipt='1' * 64, kit=self.inventory)))])

    def test_missing_receipt_is_open_and_refusal_is_an_error(self):
        observers.hub_argv(self.ctx, 'hub-a')
        self.assertEqual(observers.compiler(self.ctx, 'collect')[0]['kind'], 'open')
        self.stage_receipt()
        del self.ctx._runtime_launch
        observers.hub_argv(self.ctx, 'hub-a')
        self.ctx.exec.return_value.stdout = 'absent\n'
        self.assertEqual(observers.compiler(self.ctx, 'collect')[0]['kind'], 'open')
        for code, output in [(1, 'absent\n'), (0, ''), (0, 'g' * 64 + '\n'), (0, '1' * 64 + '\nextra')]:
            self.ctx.exec.return_value = SimpleNamespace(returncode=code, stdout=output)
            with self.assertRaisesRegex(RuntimeError, 'receipt'):
                observers.compiler(self.ctx, 'collect')

    def test_receipt_rejects_malformed_pin_and_changed_reader(self):
        self.stage_receipt()
        for key in ('catalog', 'request', 'digest', 'receipt'):
            bad = dict(self.inputs['origin_receipt'], **{key: 'A' * 64})
            self.manifest.write_text(json.dumps(dict(self.inputs, origin_receipt=bad)))
            with self.assertRaisesRegex(ValueError, 'receipt'):
                observers.hub_argv(self.ctx, 'hub-a')
        self.manifest.write_text(json.dumps(self.inputs))
        observers.hub_argv(self.ctx, 'hub-a')
        self.reader.write_bytes(b'swapped')
        with self.assertRaisesRegex(ValueError, 'receipt'):
            observers.compiler(self.ctx, 'collect')
        self.ctx.exec.assert_not_called()

    def test_native_client_routes_and_build(self):
        self.assertEqual(observers.client_argv(self.ctx), [
            self.client, '10.77.0.2:8443', 'withdraw.test', '10.77.0.1:8443', 'survive.test'])
        self.client.write_bytes(b'changed')
        del self.ctx._runtime_launch
        with self.assertRaisesRegex(ValueError, 'native client'):
            observers.client_argv(self.ctx)

    def test_wrong_sdk_kit_or_duplicate_route_refused(self):
        build = self.client.with_suffix('.json')
        initial = build.read_text()
        build.write_text(json.dumps(dict(json.loads(initial), kit='1' * 64)))
        with self.assertRaisesRegex(ValueError, 'native client'):
            observers.hub_argv(self.ctx, 'hub-a')
        build.write_text(initial)
        self.inputs['routes']['sibling'] = self.inputs['routes']['primary']
        self.manifest.write_text(json.dumps(self.inputs))
        with self.assertRaisesRegex(ValueError, 'distinct routes'):
            observers.client_argv(self.ctx)

    def test_missing_client_inputs_keep_launch_open(self):
        (self.ctx.run / 'client/roots.pem').unlink()
        self.assertIsNone(observers.client_argv(self.ctx))
        self.assertIsNone(observers.hub_argv(self.ctx, 'hub-a'))

    def test_client_phase_requires_exact_barrier(self):
        self.ctx.log = lambda host: self.ctx.run / host / 'output.log'
        for data in [b'client-ready sibling\n', b'client-ready work', b'']:
            proc = SimpleNamespace(stdin=BytesIO(), stdout=BytesIO(data))
            self.ctx.procs = {'client': proc}
            with self.assertRaisesRegex(RuntimeError, 'client'):
                two_hub.client_phase(self.ctx, 'work')
            self.assertEqual(proc.stdin.getvalue(), b'work\n')

    def test_isolated_launch_and_restart(self):
        first = observers.hub_argv(self.ctx, 'hub-a')
        for hub, addr in [('hub-a', '10.77.0.1'), ('hub-b', '10.77.0.2')]:
            argv = observers.hub_argv(self.ctx, hub)
            state = self.ctx.run / hub / 'state'
            self.assertEqual(argv[:2], [sys.executable, '-I'])
            self.assertTrue(argv[2].is_file())
            self.assertEqual(argv[2].name, 'socket_activation.py')
            self.assertEqual(argv[3:9], [addr, '8080', '8443', self.kit / 'hirsel', 'dev', 'launcher'])
            for flag, value in [('--state', state), ('--control', state / 'launcher.sock'),
                                ('--operator-listen', state / 'operator.sock')]:
                self.assertEqual(argv[argv.index(flag) + 1], value)
            self.assertIn(f'host.fleet.listen={addr}:7443', argv)
        self.manifest.unlink()
        self.assertEqual(observers.client_argv(self.ctx), [
            self.client, '10.77.0.2:8443', 'withdraw.test', '10.77.0.1:8443', 'survive.test'])
        self.assertEqual(observers.hub_argv(self.ctx, 'hub-a'), first)
        self.assertEqual(self.ctx.holder_store, dict(kit=self.kit, state=self.ctx.run / 'hub-a/state',
                                                    group='group:holder@1', collection='effects'))
        self.assertEqual(self.records, [])

    def test_unstaged_holder_keeps_client_stopped(self):
        self.holder.rmdir()
        self.assertIsNone(observers.hub_argv(self.ctx, 'hub-a'))
        self.assertIsNone(observers.client_argv(self.ctx))
        self.assertFalse(hasattr(self.ctx, 'holder_store'))

    def test_wrong_incarnation_or_effect_collection_refused(self):
        for changed in [dict(group='group:holder@2'), dict(group='group:other@1'), dict(collection='decisions')]:
            with self.subTest(changed=changed):
                self.manifest.write_text(json.dumps(dict(self.inputs, **changed)))
                with self.assertRaisesRegex(ValueError, 'pinned holder'):
                    observers.hub_argv(self.ctx, 'hub-a')

    def test_holder_wakes_before_client_and_on_restart(self):
        events = []
        self.ctx.procs = {'hub-a': object()}
        self.ctx.log = lambda host: self.ctx.run / host / 'output.log'
        phases = ['session', 'work', 'sibling', 'reconnect_before', 'reconnect_after']
        work = b'client-attempt {"operation":"work","attempt":"work-1","work":"blue"}\n'
        data = b''.join((work if phase == 'work' else b'') + f'client-ready {phase}\n'.encode() for phase in phases)
        proc = SimpleNamespace(stdin=Mock(), stdout=BytesIO(data), wait=lambda: 0)

        def spawn(host, argv, *, phased=False):
            events.append(host)
            self.assertEqual(phased, host == 'client')
            if phased:
                self.ctx.procs[host] = proc

        def observe(ctx, phase):
            if phase in phases:
                self.assertEqual(proc.stdin.write.call_args.args[0], f'{phase}\n'.encode())
                self.assertEqual(work in ctx.log('client').read_bytes(), phase != 'session')
                events.append(phase)

        self.ctx.spawn = spawn

        def execute(host, argv, timeout):
            self.assertEqual(host, 'hub-a')
            self.assertGreater(timeout, 0)
            if argv[0] == sys.executable:
                self.assertEqual(argv[1], '-I')
                self.assertTrue(Path(argv[2]).is_file())
                events.append('wake')
                return SimpleNamespace(returncode=0, stdout='a' * 64 + '\n')
            self.assertEqual(argv, [self.kit / 'hirsel', 'store', 'inspect', 'group:holder@1',
                                    '--state', self.ctx.run / 'hub-a/state'])
            events.append('inspect')
            return SimpleNamespace(returncode=0, stdout='store ' + 'b' * 32 + ' head 1\n')

        self.ctx.exec = execute
        with patch.object(two_hub, 'observe', observe), patch.object(two_hub, 'stop', return_value=0):
            self.ctx.counters = lambda phase: None
            two_hub.session(self.ctx)
        self.assertEqual(events, ['hub-a', 'hub-b', 'wake', 'inspect', 'client', 'session', 'work', 'sibling',
                                  'reconnect_before', 'hub-a', 'wake', 'inspect', 'reconnect_after'])
        self.assertEqual(self.ctx.log('client').read_bytes(), data)

    def test_wake_requires_recovered_holder_entry(self):
        def reply(value):
            body = json.dumps(value).encode()
            conn = Mock()
            conn.makefile.return_value = BytesIO(
                b'HTTP/1.1 200 OK\r\nContent-Length: %d\r\n\r\n' % len(body) + body)
            return conn

        entry = dict(kind='transact', recovery='recovered',
                     identity=list(b'\x03local%2Fholder@1/main/apply_work(take Work)'))
        for changed in [{}, dict(recovery='unrecovered'), dict(kind='query'),
                        dict(identity=list(b'\x03local%2Fother@1/main/apply_work(take Work)'))]:
            status = reply(dict(phase='ready', release='a' * 64))
            manifest = reply(dict(entries=[dict(entry, **changed)]))
            with self.subTest(changed=changed), patch('socket.create_connection', side_effect=[status, manifest]) as connect:
                if changed:
                    with self.assertRaisesRegex(RuntimeError, 'unexpected holder'):
                        wake_holder.wake()
                else:
                    self.assertEqual(wake_holder.wake(), 'a' * 64)
                self.assertEqual([call.args[0] for call in connect.call_args_list], [('127.0.0.1', 8081)] * 2)
                self.assertIn(b'GET /hirsel/status ', status.sendall.call_args.args[0])
                self.assertIn(b'GET /hirsel/manifest.json ', manifest.sendall.call_args.args[0])

    def test_wake_failure_blocks_client_and_replacement_identity_is_refused(self):
        self.ctx.spawn = Mock()
        good = SimpleNamespace(returncode=0, stdout='a' * 64 + '\n')
        failure = SimpleNamespace(returncode=1, stdout='')
        desk = SimpleNamespace(returncode=0, stdout='store ' + 'b' * 32 + ' head 1\n')
        for results in [[failure], [good, failure]]:
            self.ctx.exec = Mock(side_effect=results)
            with self.assertRaisesRegex(RuntimeError, 'holder'):
                two_hub.session(self.ctx)
            self.assertNotIn('client', [c.args[0] for c in self.ctx.spawn.call_args_list])
        self.ctx.exec = Mock(side_effect=[good, desk, good, SimpleNamespace(
            returncode=0, stdout='store ' + 'c' * 32 + ' head 1\n'),
            SimpleNamespace(returncode=0, stdout='d' * 64 + '\n'), desk])
        observers.wake_holder(self.ctx)
        for _ in range(2):
            with self.assertRaisesRegex(RuntimeError, 'changed across restart'):
                observers.wake_holder(self.ctx)

    def test_incomplete_fixture_is_open_for_every_process(self):
        (self.ctx.run / 'hub-b/state').rmdir()
        self.assertIsNone(observers.hub_argv(self.ctx, 'hub-a'))
        self.assertIsNone(observers.hub_argv(self.ctx, 'hub-b'))
        self.assertIsNone(observers.client_argv(self.ctx))
        self.assertFalse(hasattr(self.ctx, 'holder_store'))
        self.assertEqual({r['observation'] for _, _, r in self.records},
                         {'packet_path', 'effects', 'live_withdrawal', 'delayed_delivery_after_withdrawal',
                          'surviving_sibling', 'reconnect_refused', 'pre_withdrawal_once', 'receipt_identity'})
        for phase, source, r in self.records:
            self.assertEqual((phase, source, r['kind'], r['outcome']), ('launch', 'runtime-9850', 'open', 'open'))

    def test_unpinned_group_refused_before_launch(self):
        self.manifest.write_text(json.dumps(dict(self.inputs, group='group:holder')))
        with self.assertRaisesRegex(ValueError, 'pinned holder'):
            observers.hub_argv(self.ctx, 'hub-a')

    def test_changed_kit_refused_before_launch(self):
        (self.kit / 'hirsel').write_bytes(b'changed')
        with self.assertRaisesRegex(ValueError, 'sealed kit'):
            observers.client_argv(self.ctx)


if __name__ == '__main__':
    unittest.main(verbosity=2)
