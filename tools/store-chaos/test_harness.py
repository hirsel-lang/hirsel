#!/usr/bin/env python3
"""Offline unit/self-checks for the Phase 6 chaos harness (zero external infra)."""
import base64
from dataclasses import asdict
import gzip
from http.server import BaseHTTPRequestHandler, HTTPServer
import http.client
import json
import os
from pathlib import Path
import ssl
import struct
import subprocess
import sys
import tempfile
import threading
import unittest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import fault_disk as disk
from history import History, digest
from linux_guest import torn_tail
import linux
from log_writes import DISCARD, FLUSH, FUA, MARK, cases, entries, recovery_cases, replay
from recover import verify_copy
from relay import running


class HistoryOracleTests(unittest.TestCase):
    def test_exact_history_and_uncertain_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = History(Path(tmp) / 'h.ndjson', base=1)
            h.invoke(1)
            h.returned(1, 'ACK 2 1 0 0\n')
            h.invoke(2)
            h.returned(2, 'ACK 3 2 0 0\n')
            h.invoke(3)
            h.returned(3, '')  # timeout / uncertain
            # Model after ops 1, 2, 3:
            # op 1: a=1, b=4 -> read [0, 0], write data[1]=1, data[4]=2
            # op 2: a=2, b=5 -> read [0, 0], write data[2]=2, data[5]=3
            # op 3: a=3, b=6 -> read [0, 0], write data[3]=3, data[6]=4
            dump_with_3 = '\n'.join([
                'TX 2 1 0 0',
                'TX 3 2 0 0',
                'TX 4 3 0 0',
                'KEY 1 1', 'KEY 2 2', 'KEY 3 3', 'KEY 4 2', 'KEY 5 3', 'KEY 6 4',
                'HEAD 4',
            ])
            res = h.verify(dump_with_3)
            self.assertEqual(res['acked'], 2)
            self.assertEqual(res['recovered'], 3)
            self.assertEqual(res['acked_loss'], 0)
            self.assertEqual(res['digest'], digest({1: 1, 2: 2, 3: 3, 4: 2, 5: 3, 6: 4}))

            dump_without_3 = '\n'.join([
                'TX 2 1 0 0',
                'TX 3 2 0 0',
                'KEY 1 1', 'KEY 2 2', 'KEY 4 2', 'KEY 5 3',
                'HEAD 3',
            ])
            res2 = h.verify(dump_without_3)
            self.assertEqual(res2['acked'], 2)
            self.assertEqual(res2['recovered'], 2)

    def test_observation_binds_order_absence_and_invocation_boundary_per_branch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            h = History(root / 'history', 1)
            h.invoke(1)
            h.returned(1, 'ACK 2 1 0 0')
            for op in (2, 3):
                h.invoke(op)
                h.returned(op, '')
            one = 'TX 2 1 0 0\nKEY 1 1\nKEY 4 2\n'
            two = 'TX 3 2 0 0\nKEY 2 2\nKEY 5 3\n'
            three = 'TX 4 3 0 0\nKEY 3 3\nKEY 6 4\n'
            before = one + 'HEAD 2'
            after = one + two + three + 'HEAD 4'
            swapped = one + 'TX 3 3 0 0\nTX 4 2 0 0\nKEY 3 3\nKEY 6 4\nKEY 2 2\nKEY 5 3\nHEAD 4'
            short, long = h.branch(root / 'short'), h.branch(root / 'long')
            short.observe(before)
            long.observe(after)
            self.assertEqual(h.verify(swapped), long.verify(after))
            with self.assertRaisesRegex(ValueError, 'prefix changed'):
                long.observe(swapped)
            with self.assertRaisesRegex(ValueError, 'prefix changed'):
                long.verify(before)
            with self.assertRaisesRegex(ValueError, 'absent transaction reappeared'):
                short.observe(after)
            short.observe(before)
            short.invoke(8)
            short.returned(8, 'ACK 3 8 1 2')
            extension = 'TX 2 1 0 0\nTX 3 8 1 2\nKEY 1 10\nKEY 4 10\n'
            short.observe(extension + 'HEAD 3')
            with self.assertRaisesRegex(ValueError, 'absent transaction reappeared'):
                short.verify(extension + three + 'HEAD 4')
            with self.assertRaisesRegex(ValueError, 'lost durable acknowledgement'):
                short.verify(before)
            with self.assertRaisesRegex(ValueError, 'phantom'):
                long.verify(extension + 'HEAD 3')

    def test_continuation_checks_acknowledged_version_and_reads(self):
        for ack in ('ACK 4 8 1 2', 'ACK 3 8 0 0'):
            with self.subTest(ack=ack), tempfile.TemporaryDirectory() as tmp:
                h = History(Path(tmp) / 'ledger', 1)
                h.invoke(1)
                h.returned(1, 'ACK 2 1 0 0')
                h.observe('TX 2 1 0 0\nKEY 1 1\nKEY 4 2\nHEAD 2')
                h.invoke(8)
                h.returned(8, ack)
                with self.assertRaisesRegex(ValueError, 'returned version or reads differ'):
                    h.observe('TX 2 1 0 0\nTX 3 8 1 2\nKEY 1 10\nKEY 4 10\nHEAD 3')

    def test_rejects_lost_ack_wrong_read_and_digest_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            h = History(Path(tmp) / 'h.ndjson', base=1)
            h.invoke(1)
            h.returned(1, 'ACK 2 1 0 0\n')
            h.invoke(2)
            h.returned(2, 'ACK 3 2 0 0\n')

            with self.assertRaisesRegex(ValueError, 'lost durable acknowledgement'):
                h.verify('TX 2 1 0 0\nKEY 1 1\nKEY 4 2\nHEAD 2\n')
            with self.assertRaisesRegex(ValueError, 'read differs'):
                h.verify('TX 2 1 9 0\nTX 3 2 0 0\nKEY 1 1\nKEY 2 2\nKEY 4 2\nKEY 5 3\nHEAD 3\n')
            with self.assertRaisesRegex(ValueError, 'final state differs'):
                h.verify('TX 2 1 0 0\nTX 3 2 0 0\nKEY 1 99\nKEY 2 2\nKEY 4 2\nKEY 5 3\nHEAD 3\n')

            h2 = History(Path(tmp) / 'h2.ndjson', base=1)
            h2.invoke(1)
            h2.returned(1, 'ACK 2 1 0 0\n')
            h2.invoke(2)
            h2.returned(2, '')  # timed out after op 1 acked
            with self.assertRaisesRegex(ValueError, 'real-time order inverted'):
                h2.verify('TX 2 2 0 0\nTX 3 1 0 0\nKEY 1 1\nKEY 2 2\nKEY 4 2\nKEY 5 3\nHEAD 3\n')


class LogWritesTests(unittest.TestCase):
    def _build_log(self, path, sector_size, records):
        with path.open('wb') as f:
            sb = struct.pack('<QQQI', 0x6a736677736872, 1, len(records), sector_size)
            f.write(sb.ljust(sector_size, b'\0'))
            for block, flags, payload, label in records:
                if flags & MARK:
                    raw_label = label.encode()
                    hdr = struct.pack('<4Q', 0, 0, MARK, len(raw_label)) + raw_label
                    f.write(hdr.ljust(sector_size, b'\0'))
                else:
                    sectors = len(payload) // sector_size if payload else 0
                    hdr = struct.pack('<4Q', block, sectors, flags, 0)
                    f.write(hdr.ljust(sector_size, b'\0'))
                    if payload and not (flags & DISCARD):
                        f.write(payload)

    def test_parse_cases_and_replay(self):
        sz = 512
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            log_path = root / 'writes'
            base = root / 'base'
            base.write_bytes(bytes(sz * 8))
            recs = [
                (0, 0, b'A' * sz, ''),
                (0, MARK, b'', 'ack-floor'),
                (1, 0, b'B' * sz + b'C' * sz, ''),
                (3, 0, b'D' * sz, ''),
                (0, FLUSH | FUA, b'', ''),
                (0, MARK, b'', 'end-window'),
            ]
            self._build_log(log_path, sz, recs)
            parsed_sz, parsed = entries(log_path)
            self.assertEqual(parsed_sz, sz)
            self.assertEqual(len(parsed), len(recs))
            found = list(cases(parsed))
            variants = [c['variant'] for c in found]
            self.assertEqual(variants, ['barrier', 'omit-sector', 'later-sector-first'])

            img = root / 'img-barrier'
            img.write_bytes(base.read_bytes())
            replay(img, log_path, parsed_sz, parsed, found[0])
            data = img.read_bytes()
            self.assertEqual(data[0:sz], b'A' * sz)
            self.assertEqual(data[sz:2 * sz], b'B' * sz)
            self.assertEqual(data[2 * sz:3 * sz], b'C' * sz)
            self.assertEqual(data[3 * sz:4 * sz], b'D' * sz)

            img2 = root / 'img-later'
            img2.write_bytes(base.read_bytes())
            replay(img2, log_path, parsed_sz, parsed, found[2])
            data2 = img2.read_bytes()
            self.assertEqual(data2[0:sz], b'A' * sz)
            self.assertEqual(data2[sz:3 * sz], bytes(2 * sz))
            self.assertEqual(data2[3 * sz:4 * sz], b'D' * sz)


    def test_recovery_replay_excludes_later_writes_and_unmount(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / 'log'
            def mark(name):
                return (0, MARK, b'', name)
            def write(data):
                return (0, FUA, data * 512, '')
            self._build_log(path, 512, [
                write(b'S'), mark('open-start'), write(b'A'), write(b'B'), mark('open-ready'), mark('open-reply'),
                write(b'C'), mark('continued'), write(b'D'), mark('end-window'), write(b'E'),
            ])
            size, records = entries(path)
            seen = []
            for cut in recovery_cases(records):
                image = Path(tmp) / 'replay'
                image.write_bytes(bytes(size))
                replay(image, path, size, records, cut)
                seen.append((cut['phase'], image.read_bytes()[:1]))
            self.assertEqual(seen, [('during', b'A'), ('during', b'B'), ('replied', b'B'), ('continued', b'C')])
            with self.assertRaisesRegex(ValueError, 'no writes or barriers'):
                list(recovery_cases(records[:6] + records[7:]))
            with self.assertRaisesRegex(ValueError, 'open-reply marker'):
                list(recovery_cases(records[:5] + records[6:]))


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
            cert, key = root / 'pub.crt', root / 'priv.key'
            subprocess.run([
                'openssl', 'req', '-new', '-newkey', 'rsa:2048', '-x509', '-nodes', '-days', '1',
                '-subj', '/CN=localhost', '-addext', 'subjectAltName=DNS:localhost,IP:127.0.0.1',
                '-keyout', key, '-out', cert,
            ], check=True, capture_output=True)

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
    def test_torn_tail_preserves_the_ack_floor(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            seed = root / 'seed'
            seed.mkdir()
            prefix = bytes(160)
            frame = struct.pack('<HHIQ', 17, 1, 4, 0) + b'data'
            (root / 'j-2').write_bytes(prefix + frame + bytes(400))
            (seed / 'j-2').write_bytes(prefix + bytes(400))
            end = seed / 'j-2.end'
            end.write_bytes(bytes(88) + struct.pack('<Q', 160))
            torn_tail(root, seed, (2, 160), (2, 180))
            self.assertEqual((seed / 'j-2').read_bytes(), prefix + frame[:-1])
            end.write_bytes(bytes(88) + struct.pack('<Q', 180))
            with self.assertRaisesRegex(ValueError, 'does not extend the acknowledged prefix'):
                torn_tail(root, seed, (2, 160), (2, 180))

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
            return asdict(disk.Event(op, role, disk.AFTER, 0, 0, 1, 1, 1, 1, 5, 0, 0, 0, 0, name))

        def capture(split):
            directory = completion(disk.DIR_SYNC, disk.ROOT, '.')
            events = [directory, completion(disk.DATA_SYNC, disk.JOURNAL, 'j-2')]
            if split:
                events.append(completion(disk.WRITE, disk.MANIFEST, 'MANIFEST.tmp'))
                if fault != 'omit sync':
                    events.append(completion(disk.DATA_SYNC, disk.MANIFEST, 'MANIFEST.tmp'))
                events.extend([completion(disk.RENAME, disk.SLOT, 'MANIFEST.a'), directory])
            events.extend([completion(disk.WRITE, disk.JOURNAL, 'j-3'), directory])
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
            guest = root / 'stub_guest.py'
            guest.write_text(guest_code)
            receipts = root / 'receipts'
            env = os.environ | {
                'HIRSEL_CHAOS_RECEIPTS': str(receipts),
                'HIRSEL_CHAOS_DRIVER': '/bin/true',
                'HIRSEL_CHAOS_FILESYSTEMS': filesystems,
                'HIRSEL_CHAOS_FAULTS': faults,
            }
            proc = subprocess.run(
                [sys.executable, str(HERE / 'linux.py'), sys.executable, str(guest)],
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
