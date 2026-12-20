#!/usr/bin/env python3
"""Offline unit/self-checks for the Phase 6 chaos harness (zero external infra)."""
import base64
from contextlib import redirect_stderr
import gzip
import io
from http.server import BaseHTTPRequestHandler, HTTPServer
import http.client
import json
import os
from pathlib import Path
import plistlib
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import call, patch

HERE = Path(__file__).resolve().parent
sys.path[:0] = [str(HERE), str(HERE.parent / "tests")]

from _support.harness import identity

import linux
from recover import attach, create_image, detach, verify_copy
from relay import running


class ApfsImageCommands(unittest.TestCase):
    image = Path('/private/tmp/apfs-case/scratch.sparseimage')
    device = '/dev/disk7'
    info = call('hdiutil', 'info', '-plist')
    eject = call('hdiutil', 'detach', device, stderr=subprocess.PIPE)
    force = call('hdiutil', 'detach', '-force', device, stderr=subprocess.PIPE)

    def registry(self, **images):
        return plistlib.dumps({'images': [
            {'image-path': image, 'system-entities': [{'dev-entry': node} for node in nodes.split()]}
            for image, nodes in images.items()
        ]})

    def test_remount_uses_the_physical_store_even_when_a_synthesized_slice_appears_first(self):
        volume = self.image.parent / 'volume'
        mounted = plistlib.dumps(dict(FilesystemType='apfs', MountPoint=str(volume),
                                      DeviceNode='/dev/disk7s1',
                                      APFSPhysicalStores=[{'APFSPhysicalStore': 'disk6s2'}]))
        attached = plistlib.dumps({'system-entities': [
            {'dev-entry': '/dev/disk7s1', 'mount-point': str(volume)},
            {'dev-entry': '/dev/disk6s2'},
        ]})
        for nodes in ('/dev/disk7s1 /dev/disk6s2 /dev/disk6', '/dev/disk7s1 /dev/disk6s2'):
            with self.subTest(nodes=nodes):
                registry = self.registry(**{str(self.image): nodes})
                with patch('recover.command', side_effect=[self.registry(), attached, mounted, registry]) as command:
                    self.assertEqual(attach(self.image, volume), '/dev/disk6')
                self.assertEqual(command.call_args_list, [
                    self.info,
                    call('hdiutil', 'attach', '-nobrowse', '-mountpoint', volume, self.image),
                    call('diskutil', 'info', '-plist', volume),
                    self.info,
                ])

    def test_attach_refuses_a_mount_backed_by_an_unrelated_device(self):
        volume = self.image.parent / 'volume'
        mounted = plistlib.dumps(dict(FilesystemType='apfs', MountPoint=str(volume),
                                      APFSPhysicalStores=[{'APFSPhysicalStore': 'disk6s2'}]))
        registry = self.registry(**{str(self.image): '/dev/disk7', '/other.dmg': '/dev/disk6'})
        with (patch('recover.command', side_effect=[self.registry(), b'', mounted, registry]) as command,
              self.assertRaisesRegex(ValueError, 'no longer bound')):
            attach(self.image, volume)
        self.assertFalse(any(args[:2] == ('hdiutil', 'detach') for args, _ in command.call_args_list))

    def test_busy_create_releases_its_stale_attachment_and_formats_a_fresh_path(self):
        root = self.image.parent
        failed, fresh = root / 'scratch-0.sparseimage', root / 'scratch-1.sparseimage'
        busy = subprocess.CalledProcessError(1, ('hdiutil', 'create'),
                                             stderr=b'hdiutil: create failed - Resource busy\n')
        attached = {str(failed): self.device}
        calls = []

        def backend(*args, **kwargs):
            calls.append(args)
            if args == self.info.args:
                return self.registry(**attached)
            if args[:2] == ('hdiutil', 'create'):
                if args[-1] == failed:
                    raise busy
                return b''
            self.assertEqual(args, self.eject.args)
            attached.clear()
            return b''

        with (patch('recover.command', side_effect=backend), patch('recover.time.sleep'),
              patch('pathlib.Path.unlink') as unlink, redirect_stderr(io.StringIO())):
            self.assertEqual(create_image(root, 'scratch'), fresh)
        unlink.assert_called_once_with(missing_ok=True)
        self.assertEqual([args[-1] for args in calls if args[:2] == ('hdiutil', 'create')], [failed, fresh])
        self.assertIn(self.eject.args, calls)
        with (patch('recover.command', return_value=self.registry(**{str(self.image): self.device})) as command,
              self.assertRaisesRegex(ValueError, 'stale attachment')):
            attach(self.image, root / 'volume')
        self.assertEqual(command.call_args_list, [self.info])

    def test_busy_detach_retries_by_device_after_the_mountpoint_disappears(self):
        attached = self.registry(**{str(self.image): self.device})
        busy = subprocess.CalledProcessError(16, self.eject.args, stderr=b'hdiutil: detach failed - Resource busy')
        with (patch('recover.command', side_effect=[attached, busy, attached, attached, b'', self.registry()]) as command,
              patch('recover.time.sleep'), patch('recover.holders', return_value='') as holders,
              redirect_stderr(io.StringIO())):
            detach(self.image, self.device)
        holders.assert_called_once_with(self.image, self.device, 'detach')
        self.assertEqual(command.call_args_list, [self.info, self.eject, self.info, self.info, self.eject, self.info])

    def test_detach_never_retries_a_device_reused_by_another_image(self):
        attached = self.registry(**{str(self.image): self.device})
        replaced = self.registry(**{'/private/tmp/some-other-image.dmg': self.device})
        missing = b'hdiutil: detach failed - No such file or directory'
        busy = b'hdiutil: detach failed - Resource busy'
        for message in (busy, missing):
            with self.subTest(message=message):
                error = subprocess.CalledProcessError(1, self.eject.args, stderr=message)
                with (patch('recover.command', side_effect=[attached, error, replaced]) as command,
                      redirect_stderr(io.StringIO())):
                    detach(self.image, self.device)
                self.assertEqual(command.call_args_list, [self.info, self.eject, self.info])

    def test_detach_refuses_identity_mismatch_and_unconfirmed_ejection(self):
        attached = self.registry(**{str(self.image): self.device})
        rebound = self.registry(**{str(self.image): '/dev/disk9', '/another.dmg': self.device})
        with (patch('recover.command', return_value=rebound) as command,
              self.assertRaisesRegex(ValueError, 'no longer bound')):
            detach(self.image, self.device)
        self.assertEqual(command.call_args_list, [self.info])
        with (patch('recover.command', side_effect=[attached, b'', attached]) as command,
              self.assertRaisesRegex(ValueError, 'still attached')):
            detach(self.image, self.device)
        self.assertEqual(command.call_args_list, [self.info, self.eject, self.info])

    def test_detach_keeps_failing_if_the_image_remains_attached(self):
        attached = self.registry(**{str(self.image): self.device})
        for message, attempts in ((b'hdiutil: detach failed - Permission denied', 1),
                                  (b'hdiutil: detach failed - No such file or directory', 1),
                                  (b'hdiutil: detach failed - Resource busy', 5)):
            with self.subTest(message=message):
                failure = subprocess.CalledProcessError(16, self.eject.args, stderr=message)

                def backend(*args, **kwargs):
                    if args == self.info.args:
                        return attached
                    raise failure

                with (patch('recover.command', side_effect=backend) as command,
                      patch('recover.time.sleep') as sleep, redirect_stderr(io.StringIO()),
                      patch('recover.holders', return_value='lsof: mds 42 /dev/disk7'),
                      self.assertRaises(subprocess.CalledProcessError) as raised):
                    detach(self.image, self.device)
                self.assertIs(raised.exception, failure)
                # A busy red names the holder captured at its first busy attempt.
                self.assertEqual(getattr(failure, '__notes__', []),
                                 ['lsof: mds 42 /dev/disk7'] if attempts == 5 else [])
                ejects = command.call_args_list.count(self.eject) + command.call_args_list.count(self.force)
                self.assertEqual(ejects, attempts)
                self.assertEqual(command.call_args_list.count(self.force), int(attempts == 5))
                self.assertEqual(sleep.call_count, attempts - 1)


class RecoverTests(unittest.TestCase):
    def test_rejects_traversal_filenames(self):
        with tempfile.TemporaryDirectory() as tmp:
            packed = base64.b64encode(gzip.compress(b'x')).decode()
            for bad in ('../escape', 'sub/file', '.', '..'):
                with self.assertRaisesRegex(ValueError, 'invalid Store filename'):
                    verify_copy({bad: packed}, Path(tmp) / f'target-{abs(hash(bad))}', Path('/bin/true'))


class RelayTests(unittest.TestCase):
    def test_http_oneshot_and_tcp_faults(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            cert, key = root / "pub.crt", root / "priv.key"
            identity("cert", cert, key, "localhost", 1, "-", "-", "DNS:localhost", "IP:127.0.0.1")

            body = b'H' * 4096

            class Origin(BaseHTTPRequestHandler):
                def log_message(self, *args):
                    pass

                def do_GET(self):
                    self.send_response(200)
                    self.send_header('Content-Length', str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)

                def do_PUT(self):
                    _ = self.rfile.read(int(self.headers.get('Content-Length', 0)))
                    self.send_response(200)
                    self.send_header('Content-Length', '0')
                    self.end_headers()

            class QuietHTTPServer(HTTPServer):
                def handle_error(self, *args):
                    pass

            origin = QuietHTTPServer(('127.0.0.1', 0), Origin)
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.load_cert_chain(cert, key)
            origin.socket = ctx.wrap_socket(origin.socket, server_side=True)
            t = threading.Thread(target=origin.serve_forever, daemon=True)
            t.start()
            client_ctx = ssl.create_default_context(cafile=cert)
            try:
                with running(origin.server_address[1], str(cert), str(key), 'http', 'slowdown',
                             oneshot=True, match='put') as r:
                    c = http.client.HTTPSConnection('127.0.0.1', r.server_address[1], context=client_ctx)
                    c.request('PUT', '/obj', body=b'abc')
                    resp1 = c.getresponse()
                    raw1 = resp1.read()
                    c.close()
                    self.assertEqual(resp1.status, 503)
                    self.assertIn(b'SlowDown', raw1)
                    self.assertTrue(r.observed.wait(2))
                    self.assertEqual(r.outcome['code'], 'SlowDown')

                    c2 = http.client.HTTPSConnection('127.0.0.1', r.server_address[1], context=client_ctx)
                    c2.request('PUT', '/obj', body=b'abc')
                    resp2 = c2.getresponse()
                    resp2.read()
                    c2.close()
                    self.assertEqual(resp2.status, 200)

                with running(origin.server_address[1], str(cert), str(key), 'tcp', 'corrupt', oneshot=True) as r:
                    c = http.client.HTTPSConnection('127.0.0.1', r.server_address[1], context=client_ctx, timeout=2)
                    with self.assertRaises((ssl.SSLError, OSError, http.client.HTTPException)):
                        c.request('GET', '/obj')
                        c.getresponse().read()
                    c.close()
                    self.assertTrue(r.observed.wait(2))
                    self.assertEqual(r.outcome['action'], 'corrupt')
            finally:
                origin.shutdown()
                origin.server_close()
                t.join()


class RecoveryControllerTests(unittest.TestCase):
    def run_cell(self, root, fault=None):
        def manifest(generation):
            return bytes(16) + b'HIRSTORE' + bytes(4) + b'\x01' + bytes(27) + struct.pack('<QQ', generation, 0)

        def image(split, published=False):
            winner = manifest(3 if split else 2)
            files = {'MANIFEST.a': winner if published else manifest(2), 'MANIFEST.b': winner,
                     'j-2': bytes(160) + struct.pack('<HHIQ', 17, 1, 4, 0) + b'dat',
                     'j-2.end': bytes(88) + struct.pack('<Q', 160)}
            if published:
                files.update({'j-3': bytes(64) + struct.pack('<Q', 160), 'j-3.end': bytes(96)})
                if split and fault == 'omit mirror':
                    files['MANIFEST.a'] = manifest(2)
            return {k: base64.b64encode(gzip.compress(v)).decode() for k, v in files.items()}

        def completion(op, role, name):
            return dict(operation=op, role=role, phase=2, action=0, ring=0, invocation=1, sequence=1,
                        ordinal=1, device=1, inode=5, offset=0, offered=0, result=0, errno=0, name=name)

        def capture(split):
            WRITE, RENAME, DATA_SYNC, DIR_SYNC = 1, 3, 4, 5
            ROOT, JOURNAL, MANIFEST, SLOT = 1, 2, 4, 5
            directory = completion(DIR_SYNC, ROOT, '.')
            events = [directory, completion(DATA_SYNC, JOURNAL, 'j-2')]
            if split:
                events.append(completion(WRITE, MANIFEST, 'MANIFEST.tmp'))
                if fault != 'omit sync':
                    events.append(completion(DATA_SYNC, MANIFEST, 'MANIFEST.tmp'))
                events.extend([completion(RENAME, SLOT, 'MANIFEST.a'), directory])
            events.extend([completion(WRITE, JOURNAL, 'j-3'), directory])
            return dict(events=events, cases=[dict(phase='during', variant='barrier'),
                                             dict(phase='replied'), dict(phase='continued')])

        floor = 'TX 2 1 0 0\nTX 3 2 0 0\nKEY 1 1\nKEY 2 2\nKEY 4 2\nKEY 5 3\n'
        short = floor + 'HEAD 3'
        full = floor + 'TX 4 3 0 0\nKEY 3 3\nKEY 6 4\nHEAD 4'
        split = True
        phase = None

        def call(action, *args):
            nonlocal split, phase
            if action == 'setup':
                return dict(base=1)
            if action == 'tx':
                op = args[0]
                return {0: 'CUT', 1: 'ACK 2 1 0 0', 2: 'ACK 3 2 0 0', 3: ''}[op]
            if action == 'cold':
                return dict(cases=[dict(variant='barrier')])
            if action == 'seed':
                split = bool(args[0])
                return dict(image=image(split), native=args[0] or
                            dict(segment=2, valid_end=160, covered=160, frame_end=180))
            if action == 'recover':
                return full if split else short
            if action == 'continuation':
                self.assertEqual(args, (10, 17))
                if fault == 'timeout':
                    return ['ACK 4 10 0 0', '']
                return ['ACK 5 10 3 4', 'ACK 6 17 14 14'] if split else ['ACK 4 10 0 0', 'ACK 5 17 10 11']
            if action == 'finish_recovery':
                return capture(split)
            if action == 'image':
                phase = args[0].get('phase')
                return image(split, phase in ('replied', 'continued'))
            if action == 'dump':
                if phase == 'during':
                    return short if split else full
                if phase == 'continued':
                    if split:
                        return floor + 'TX 4 3 0 0\nTX 5 10 3 4\nTX 6 17 14 14\nKEY 3 31\nKEY 6 32\nHEAD 6'
                    return floor + 'TX 4 10 0 0\nTX 5 17 10 11\nKEY 3 28\nKEY 6 28\nHEAD 5'
                if phase == 'replied' and fault == 'resurrection':
                    return full
                return full if split else short
            self.assertIn(action, ('arm', 'observed', 'close'))
            return {}

        return linux.qualify(call, 'delalloc', 'log-writes', root, Path('/bin/true'))

    def test_only_completed_opens_bind_later_replays(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.assertEqual(self.run_cell(root), ('pass', ''))
            rows = [json.loads(s) for s in (root / 'linux.ndjson').read_text().splitlines()]
            self.assertEqual([(r['native']['phase'], r['acked'], r['recovered']) for r in rows[1:]], [
                ('during', 2, 3), ('replied', 2, 2), ('continued', 4, 4),
                ('during', 2, 2), ('replied', 2, 3), ('continued', 4, 5)])
            branch = root / rows[-1]['history']
            opens = [json.loads(s) for s in branch.read_text().splitlines() if json.loads(s)['event'] == 'open']
            self.assertEqual([(e['head'], e['ordered'], e['boundary']) for e in opens],
                             [(4, [1, 2, 3], 3), (6, [1, 2, 3, 10, 17], 5)])

    def test_rejects_repaired_on_reopen_and_skipped_sync_even_with_correct_dump(self):
        for fault, reason in [('omit mirror', 'durable manifest mirror missing before reopen'),
                              ('omit sync', 'missing recovery operation 4 on MANIFEST.tmp'),
                              ('timeout', 'missing continuation ACK 17'),
                              ('resurrection', 'absent transaction reappeared')]:
            with self.subTest(fault=fault), tempfile.TemporaryDirectory() as tmp:
                with self.assertRaisesRegex(ValueError, reason):
                    self.run_cell(Path(tmp), fault)


class LinuxControllerTests(unittest.TestCase):
    def _run_controller(self, guest_code, *, filesystems='delalloc', faults='flakey-drop'):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            receipts = root / 'receipts'
            env = os.environ | {
                'HIRSEL_CHAOS_RECEIPTS': str(receipts),
                'HIRSEL_CHAOS_DRIVER': '/bin/true',
                'HIRSEL_CHAOS_FILESYSTEMS': filesystems,
                'HIRSEL_CHAOS_FAULTS': faults,
            }
            proc = subprocess.run(
                [sys.executable, str(HERE / 'linux.py'), sys.executable, '-c', guest_code],
                env=env, capture_output=True, text=True,
            )
            ndjson = receipts / 'linux.ndjson'
            rows = [json.loads(line) for line in ndjson.read_text().splitlines()] if ndjson.is_file() else []
            return proc.returncode, proc.stderr, rows

    def test_all_incomplete_setup_rows_exit_nonzero(self):
        guest = '''
import json, sys
for line in sys.stdin:
    action, *args = json.loads(line)
    if action == 'setup':
        reply = {'ok': {'reason': f'unavailable dm-{args[1]}'}}
    else:
        reply = {'ok': {}}
    print(json.dumps(reply), flush=True)
'''
        code, stderr, rows = self._run_controller(guest, filesystems='delalloc xfs', faults='flakey-drop dust-pack')
        self.assertNotEqual(code, 0, stderr)
        self.assertEqual(len(rows), 4)
        self.assertTrue(all(row['status'] == 'incomplete' for row in rows))

    def test_mixed_pass_and_incomplete_witness_exits_nonzero(self):
        guest = '''
import json, sys
current_fault = None
for line in sys.stdin:
    action, *args = json.loads(line)
    if action == 'setup':
        current_fault = args[1]
        reply = {'ok': {'base': 1}}
    elif action == 'tx':
        op = args[0]
        reply = {'ok': f'ACK {op + 1} {op} 0 0\\n' if op in (1, 2) else 'CUT' if op == 0 else ''}
    elif action == 'arm':
        reply = {'ok': ['dropped'] if current_fault == 'flakey-drop' else []}
    elif action == 'cold':
        reply = {'ok': {'cases': []} if current_fault == 'log-writes' else {}}
    elif action == 'image':
        reply = {'ok': {}}
    elif action == 'dump':
        reply = {'ok': 'TX 2 1 0 0\\nTX 3 2 0 0\\nKEY 1 1\\nKEY 2 2\\nKEY 4 2\\nKEY 5 3\\nHEAD 3\\n'}
    elif action == 'witness':
        reply = {'ok': []}
    else:
        reply = {'ok': {}}
    print(json.dumps(reply), flush=True)
'''
        code, stderr, rows = self._run_controller(guest, filesystems='delalloc', faults='flakey-drop log-writes space-rename')
        self.assertNotEqual(code, 0, stderr)
        statuses = {row['scheduled']: row['status'] for row in rows}
        self.assertEqual(statuses, {'flakey-drop': 'pass', 'log-writes': 'incomplete', 'space-rename': 'incomplete'})

    def test_empty_selection_exits_nonzero(self):
        guest = 'import sys\nsys.stdin.read()\n'
        code, stderr, rows = self._run_controller(guest, filesystems='delalloc', faults='')
        self.assertNotEqual(code, 0, stderr)
        self.assertEqual(rows, [])

    def test_all_passing_rows_exit_zero(self):
        guest = '''
import json, sys
for line in sys.stdin:
    action, *args = json.loads(line)
    if action == 'setup':
        reply = {'ok': {'base': 1}}
    elif action == 'tx':
        op = args[0]
        reply = {'ok': f'ACK {op + 1} {op} 0 0\\n'}
    elif action == 'arm':
        reply = {'ok': ['drop-witness']}
    elif action == 'cold':
        reply = {'ok': {}}
    elif action == 'image':
        reply = {'ok': {}}
    elif action == 'dump':
        reply = {'ok': 'TX 2 1 0 0\\nTX 3 2 0 0\\nKEY 1 1\\nKEY 2 2\\nKEY 4 2\\nKEY 5 3\\nHEAD 3\\n'}
    else:
        reply = {'ok': {}}
    print(json.dumps(reply), flush=True)
'''
        code, stderr, rows = self._run_controller(guest, filesystems='delalloc', faults='flakey-drop')
        self.assertEqual(code, 0, stderr)
        self.assertEqual([row['status'] for row in rows], ['pass'])


if __name__ == '__main__':
    unittest.main()
