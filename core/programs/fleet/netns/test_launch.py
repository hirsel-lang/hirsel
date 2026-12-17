"""Check the launch contract without starting a process or network namespace."""
import hashlib
import json
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest

import observers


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
        self.inputs = dict(kit=str(self.kit), client=str(self.client), group='group:holder@3', collection='effects')
        self.manifest.write_text(json.dumps(self.inputs))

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
        self.assertEqual(observers.client_argv(self.ctx), [self.client, '10.77.0.1:8443', '10.77.0.2:8443'])
        self.assertEqual(observers.hub_argv(self.ctx, 'hub-a'), first)
        self.assertEqual(self.ctx.holder_store, dict(kit=self.kit, state=self.ctx.run / 'hub-a/state',
                                                    group='group:holder@3', collection='effects'))
        self.assertEqual(self.records, [])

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
