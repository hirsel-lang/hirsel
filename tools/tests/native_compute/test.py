#!/usr/bin/env python3
"""Production consumer test for native Compute static libraries.

    python3 tools/tests/native_compute/test.py /path/to/installed/hirsel [--runner CMD] [--cc CC]

Builds a stateful and a stateless fixture with the installed CLI
(`hirsel build DIR --product compute --emit staticlib --target TRIPLE --output OUT`), compiles
the C host in this directory against each product's generated `hirsel_compute.h`, and links
both `libhirsel_compute.a` archives into one executable, in both link orders. The host drives
the raw HcApi table; every expected phase, status, cause, charge and result byte below is
written by hand from docs/spec/sdk.md (Compute call ABI v2, its transition table and machine
laws), docs/spec/budgets.md (MEM-24 charges and growth) and the SEM-10 codec. Nothing is
compared against the Wasm32 artifact.

`--runner` is a command prefix (split like a shell word list) for every CLI invocation, for
example a resource-capped scope. The host runs as its own process so a crash in the library
fails the test instead of passing as a guest failure.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent

# Status codes and phases (sdk.md, Compute call ABI v2) and the native engine fault.
OK, BAD_FRAME, GUEST_FAILURE, RUN_STOP, BAD_STATE, WIRE, END = 0, 1, 2, 3, 4, 5, 6
IDLE, STAGED, RETURNED, FAILED, RETIRED, HELD = 0, 1, 2, 3, 4, 5
# Detail kinds.
OVERFLOW, BOUNDS, DIVISION, CAPACITY, OUT_OF_TIME = 1, 2, 3, 7, 8
TRUNCATED, TRAILING, HOST_MEMORY = 16, 20, 32

WIRE_BYTES = 4096  # compute.wire_bytes of both fixtures
MEMORY_PAGES = 32
BIG = 1 << 20
STEPS = 1_000_000
MAX64 = (1 << 64) - 1

# Entries in the order of their qualified definition identities, with their roles, as the
# signatures in fixtures/*/ give them.
TALLY_ROLES = [
    ('emit', 'step'), ('hog', 'step'), ('mark', 'step'), ('open', 'open'), ('pop_div', 'step'),
    ('probe', 'view'), ('push', 'step'), ('restore', 'open'), ('scale', 'call'),
    ('snapshot', 'view'), ('sum', 'view'),
]
DIGEST_ROLES = [(name, 'call') for name in ('divide', 'echo', 'fill', 'fold', 'hog', 'ordered', 'needs_host')]


# SEM-10, by hand.
def u64(*xs):
    return b''.join(struct.pack('<Q', x) for x in xs)


def cells(*xs):
    return struct.pack('<I', len(xs)) + u64(*xs)


def blob(data):
    return struct.pack('<I', len(data)) + data


def ok(value=b''):
    return b'\0\0\0\0' + value


EMPTY = b'\1\0\0\0' + b'\0\0\0\0'  # Error(Empty)
DRAINED = b'\1\0\0\0' + b'\1\0\0\0'  # Error(Drained)


def fold(data):
    h = 7
    for b in data:
        h = (h * 31 + b) % 1000000007
    return h


def round8(n):
    return (n + 7) // 8 * 8


class HostDied(AssertionError):
    pass


class Host:
    """One host process; one request line, one answer line."""

    def __init__(self, exe, scratch):
        self.log = open(scratch / f'{exe.name}.stderr', 'w+')
        self.proc = subprocess.Popen([str(exe)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=self.log, text=True, bufsize=1)

    def ask(self, *words):
        request = ' '.join(str(w) for w in words)
        try:
            self.proc.stdin.write(request + '\n')
            self.proc.stdin.flush()
        except BrokenPipeError:
            pass
        answer = self.proc.stdout.readline()
        if not answer:
            self.proc.wait(timeout=30)
            self.log.seek(0)
            raise HostDied(f'host exited with {self.proc.returncode} on {request!r}\n{self.log.read()}')
        answer = answer.rstrip('\n')
        if answer.startswith('err'):
            raise AssertionError(f'host refused {request!r}: {answer}')
        return answer

    def finish(self):
        self.proc.stdin.close()
        code = self.proc.wait(timeout=60)
        self.log.seek(0)
        if code:
            raise HostDied(f'host exited with {code}\n{self.log.read()}')


class Inst:
    def __init__(self, host, product, ids):
        self.host, self.ids = host, ids
        answer = host.ask('new', product)
        if answer == 'null':
            raise AssertionError(f'create failed for {product}')
        self.slot = int(answer)

    def entry(self, name):
        return self.ids[name] if isinstance(name, str) else name

    def begin(self, name, length, bytes=BIG, steps=STEPS, key=(0, 0)):
        return int(self.host.ask('begin', self.slot, self.entry(name), length, bytes, steps, *key))

    def write(self, data):
        self.host.ask('write', self.slot, data.hex() or '-')

    def run(self):
        return int(self.host.ask('run', self.slot))

    def release(self):
        return int(self.host.ask('release', self.slot))

    def close(self):
        return int(self.host.ask('close', self.slot))

    def detail(self, index):
        return int(self.host.ask('detail', self.slot, index))

    def ctl(self):
        return [int(w) for w in self.host.ask('ctl', self.slot).split()]

    def held(self):
        words = self.ctl()
        return words[8] | words[9] << 32

    def result(self):
        answer = self.host.ask('result', self.slot)
        return b'' if answer == '-' else bytes.fromhex(answer)

    def copy(self, cap):
        answer = self.host.ask('copy', self.slot, cap)
        if answer.startswith('short '):
            return int(answer.split()[1])
        return b'' if answer == '-' else bytes.fromhex(answer)

    def details(self):
        *rows, end = self.host.ask('details', self.slot).split()
        causes = []
        for row in rows:
            kind, site, a, b, message = row.split(':')
            causes.append((int(kind), int(site), int(a), int(b),
                           b'' if message == '-' else bytes.fromhex(message)))
        return causes, int(end.split('=')[1])

    def mem(self):
        base, extent = self.host.ask('mem', self.slot).split()
        return int(base), int(extent)

    def destroy(self):
        self.host.ask('destroy', self.slot)

    def frame(self, name, data, bytes=BIG, steps=STEPS, key=(0, 0), release=True):
        """Stage, run and settle one invocation. Returns (status, result bytes or causes)."""
        status = self.begin(name, len(data), bytes, steps, key)
        assert status == OK, f'begin {name} answered {status}'
        self.write(data)
        status = self.run()
        if status == OK:
            value = self.result()
        elif status in (BAD_FRAME, GUEST_FAILURE, WIRE):
            causes, end = self.details()
            assert end == END, f'details of {name} ended with {end}'
            value = causes
        else:
            return status, None
        if release:
            assert self.release() == OK
        return status, value


def kinds(causes):
    return [c[0] for c in causes]


class Laws:
    """The consumer laws. A subclass names the host executable (one per link order)."""

    exe_name = None

    @classmethod
    def setUpClass(cls):
        cls.host = Host(BUILD.dir / cls.exe_name, BUILD.dir)
        cls.T = BUILD.ids['tally']
        cls.D = BUILD.ids['digest']

    @classmethod
    def tearDownClass(cls):
        cls.host.finish()

    def tally(self):
        return Inst(self.host, 'tally', self.T)

    def digest(self):
        return Inst(self.host, 'digest', self.D)

    def assertRest(self, inst, phase, held):
        self.assertEqual(inst.ctl(), [2, phase, 0, 0, 0, 0, 0, 0, held & 0xffffffff, held >> 32])

    def assertTerminal(self, inst, words):
        """Retired: every operation but control answers 4 and the record is unchanged."""
        self.assertEqual(inst.begin('scale' if inst.ids is self.T else 'divide', 16), BAD_STATE)
        self.assertEqual(inst.run(), BAD_STATE)
        self.assertEqual(inst.detail(0), BAD_STATE)
        self.assertEqual(inst.release(), BAD_STATE)
        self.assertEqual(inst.close(), BAD_STATE)
        self.assertEqual(inst.ctl(), words)

    # --- product identity ------------------------------------------------------------------

    def test_table_and_descriptor(self):
        for product in ('tally', 'digest'):
            abi, size_ok, memory_bytes, descriptor = self.host.ask('meta', product).split()
            self.assertEqual((int(abi), size_ok), (2, '1'))
            self.assertEqual(int(memory_bytes), MEMORY_PAGES * 65536)
            self.assertEqual(bytes.fromhex(descriptor), BUILD.descriptor[product])

    def test_target_arms_select_one_source(self):
        descriptor = json.loads(BUILD.descriptor['digest'])['descriptor']
        self.assertEqual(descriptor['target'], BUILD.target)
        self.assertEqual(descriptor['layout'], 'form-wasm32-v1')
        self.assertEqual(self.digest().frame('needs_host', b''), (OK, u64(11)))
        refused = BUILD.unsupported
        self.assertEqual(refused.returncode, 2, refused.stderr)
        self.assertIn('local/native_digest@1/targets/needs_freestanding', refused.stderr)
        self.assertIn('target.unsupported', refused.stderr)
        self.assertIn('needs freestanding', refused.stderr)
        self.assertNotIn('needs host', refused.stderr)

    # --- preflight and phase refusals ------------------------------------------------------

    def test_phase_refusals_leave_the_instance_unchanged(self):
        a = self.tally()
        self.assertRest(a, IDLE, 0)
        self.assertEqual([a.run(), a.release(), a.detail(0), a.close()], [BAD_STATE] * 4)
        self.assertEqual(a.begin('push', 8), BAD_STATE)  # step on idle
        self.assertEqual(a.begin('snapshot', 0), BAD_STATE)  # view on idle
        self.assertEqual(a.begin(len(self.T), 0), BAD_STATE)  # no such entry
        self.assertEqual(a.begin(0xffffffff, 0), BAD_STATE)
        self.assertEqual(a.begin('scale', WIRE_BYTES + 1), WIRE)  # oversized input, at rest
        self.assertEqual(a.begin('scale', 0xffffffff), WIRE)
        self.assertRest(a, IDLE, 0)
        # A staged frame of exactly the wire limit, released without running.
        self.assertEqual(a.begin('scale', WIRE_BYTES), OK)
        words = a.ctl()
        self.assertEqual(words[:2] + words[3:], [2, STAGED, WIRE_BYTES, 0, 0, 0, 0, 0, 0])
        self.assertEqual(a.release(), OK)
        self.assertRest(a, IDLE, 0)
        # Second begin while staged, close while staged, detail while returned, run twice.
        self.assertEqual(a.begin('scale', 16), OK)
        staged = a.ctl()
        self.assertEqual(a.begin('open', 8), BAD_STATE)
        self.assertEqual(a.close(), BAD_STATE)
        self.assertEqual(a.ctl(), staged)
        a.write(u64(6, 7))
        self.assertEqual(a.run(), OK)
        self.assertEqual(a.ctl()[1], RETURNED)
        self.assertEqual(a.result(), u64(42))
        self.assertEqual(a.run(), BAD_STATE)
        self.assertEqual(a.detail(0), BAD_STATE)
        self.assertEqual(a.result(), u64(42))
        self.assertEqual(a.release(), OK)
        self.assertRest(a, IDLE, 0)
        self.assertEqual(a.release(), BAD_STATE)
        a.destroy()

    def test_stateless_close_always_refuses(self):
        d = self.digest()
        self.assertEqual(d.close(), BAD_STATE)
        self.assertEqual(d.frame('divide', u64(84, 2)), (OK, u64(42)))
        self.assertEqual(d.close(), BAD_STATE)
        self.assertRest(d, IDLE, 0)
        d.destroy()

    # --- calls: results, causes, short and long input, charges, cleanup -------------------

    def test_call_results_and_ordered_causes(self):
        d = self.digest()
        text = b'native compute'
        self.assertEqual(d.frame('fold', blob(text)), (OK, u64(fold(text))))
        self.assertEqual(d.frame('fold', blob(b'')), (OK, u64(7)))
        self.assertEqual(d.frame('echo', blob(b'\x00\xff\x10')), (OK, blob(b'\x00\xff\x10')))
        status, causes = d.frame('divide', u64(42, 0))
        self.assertEqual((status, kinds(causes)), (GUEST_FAILURE, [DIVISION]))
        self.assertNotEqual(causes[0][1], 0)
        # Bounds first, then Division from the guard's drop during cleanup, then the end.
        self.assertEqual(d.begin('ordered', 16), OK)
        d.write(u64(2, 0))
        self.assertEqual(d.run(), GUEST_FAILURE)
        words = d.ctl()
        self.assertEqual((words[1], words[4], words[5], words[6]), (FAILED, 0, 0, BOUNDS))
        causes, end = d.details()
        self.assertEqual((kinds(causes), end), ([BOUNDS, DIVISION], END))
        self.assertNotIn(0, (causes[0][1], causes[1][1]))
        self.assertNotEqual(causes[0][1], causes[1][1])
        self.assertEqual(d.detail(0xffffffff), END)
        self.assertEqual(d.ctl()[4:6], [0, 0])  # the end clears the detail span
        self.assertEqual(d.release(), OK)
        self.assertRest(d, IDLE, 0)
        # Short and long frames: Truncated at the item that runs past the end, Trailing after.
        self.assertEqual(d.frame('divide', u64(1) + b'\0\0\0\0'), (BAD_FRAME, [(TRUNCATED, 0, 8, 0, b'')]))
        self.assertEqual(d.frame('divide', b''), (BAD_FRAME, [(TRUNCATED, 0, 0, 0, b'')]))
        self.assertEqual(d.frame('divide', u64(1, 1) + b'\0'), (BAD_FRAME, [(TRAILING, 0, 16, 0, b'')]))
        self.assertEqual(d.frame('fold', struct.pack('<I', 5) + b'abc'),
                         (BAD_FRAME, [(TRUNCATED, 0, 0, 0, b'')]))
        # Failures leave no trace on the next call.
        self.assertEqual(d.frame('divide', u64(84, 2)), (OK, u64(42)))
        self.assertRest(d, IDLE, 0)
        d.destroy()

    def test_call_charges_are_exact_and_reclaimed(self):
        d = self.digest()
        n = 2000
        data = blob(bytes(range(256)) * 7 + bytes(208))
        # MEM-24: the decoded payload (n rounded to 8) and the encoded result (n + 4 rounded).
        need = round8(n) + round8(n + 4)
        status, causes = d.frame('echo', data, bytes=need - 1)
        self.assertEqual((status, [(k, a, b) for k, _, a, b, _ in causes]),
                         (GUEST_FAILURE, [(CAPACITY, round8(n + 4), need - 1 - round8(n))]))
        # 1000 frames at the exact budget: a leaked transient block would exhaust the arena.
        for _ in range(1000):
            self.assertEqual(d.frame('echo', data, bytes=need), (OK, data))
        self.assertRest(d, IDLE, 0)
        d.destroy()

    def test_output_wire_limit_and_short_destination(self):
        d = self.digest()
        self.assertEqual(d.frame('fill', u64(WIRE_BYTES - 4)), (OK, blob(b'Z' * (WIRE_BYTES - 4))))
        self.assertEqual(d.begin('fill', 8), OK)
        d.write(u64(WIRE_BYTES - 3))
        self.assertEqual(d.run(), WIRE)  # an output refusal fails the call
        self.assertEqual(d.ctl()[1], FAILED)
        self.assertEqual(d.ctl()[4:6], [0, 0])
        self.assertEqual(d.release(), OK)
        self.assertRest(d, IDLE, 0)
        # A destination too short for a returned result: nothing copied, the span stays live.
        self.assertEqual(d.begin('fill', 8), OK)
        d.write(u64(100))
        self.assertEqual(d.run(), OK)
        self.assertEqual(d.copy(103), 104)
        self.assertEqual(d.copy(104), blob(b'Z' * 100))
        self.assertEqual(d.release(), OK)
        d.destroy()

    def test_capacity_refusal_versus_run_stop(self):
        d, other = self.digest(), self.digest()
        status, causes = d.frame('hog', u64(1 << 22))
        self.assertEqual((status, [(k, a, b) for k, _, a, b, _ in causes]),
                         (GUEST_FAILURE, [(CAPACITY, 8 << 22, BIG)]))
        self.assertRest(d, IDLE, 0)
        # Past the arena with no logical ceiling: a run stop retires without a release.
        self.assertEqual(d.frame('hog', u64(1 << 22), bytes=MAX64), (RUN_STOP, None))
        stopped = [2, RETIRED, 0, 0, 0, 0, HOST_MEMORY, 0, 0, 0]
        self.assertEqual(d.ctl(), stopped)
        self.assertTerminal(d, stopped)
        self.assertEqual(other.frame('divide', u64(9, 3)), (OK, u64(3)))
        d.destroy()
        other.destroy()

    # --- machine transitions ---------------------------------------------------------------

    def test_open_step_view_call_transitions(self):
        a, idle = self.tally(), self.tally()
        self.assertEqual(a.frame('restore', cells()), (OK, EMPTY))  # an open's returned Error
        self.assertRest(a, IDLE, 0)
        self.assertEqual(a.frame('restore', cells(1) + b'\0'),
                         (BAD_FRAME, [(TRAILING, 0, 12, 0, b'')]))
        self.assertRest(a, IDLE, 0)
        self.assertEqual(a.frame('open', u64(2), key=(1, 2)), (OK, b''))
        self.assertRest(a, HELD, 16)  # capacity 2 of u64
        self.assertEqual(a.begin('open', 8), BAD_STATE)
        self.assertEqual(a.begin('snapshot', 0, key=(1, 0)), BAD_STATE)  # held takes zero seeds
        self.assertEqual(a.begin('snapshot', 0, key=(0, 1)), BAD_STATE)
        self.assertEqual(a.begin('snapshot', 0, bytes=15), BAD_STATE)  # budget under held bytes
        self.assertRest(a, HELD, 16)
        self.assertEqual(a.frame('pop_div', u64(1)), (OK, DRAINED))
        self.assertEqual(a.frame('push', u64(10)), (OK, u64(1)))
        self.assertEqual(a.frame('push', u64(20)), (OK, u64(2)))
        self.assertRest(a, HELD, 16)
        # Growth to max(needed, 4, 2 x old).
        self.assertEqual(a.frame('push', u64(30)), (OK, u64(3)))
        self.assertRest(a, HELD, 32)
        self.assertEqual(a.frame('push', u64(40)), (OK, u64(4)))
        self.assertRest(a, HELD, 32)
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(10, 20, 30, 40)))
        self.assertEqual(a.frame('sum', cells(1, 2, 3)), (OK, u64(106)))
        # The budget is the ceiling with the state: the 8-byte result fits in 40, not in 39.
        self.assertEqual(a.frame('sum', cells(), bytes=40), (OK, u64(100)))
        status, causes = a.frame('sum', cells(), bytes=39)
        self.assertEqual((status, [(k, a_, b) for k, _, a_, b, _ in causes]),
                         (GUEST_FAILURE, [(CAPACITY, 8, 7)]))
        self.assertRest(a, HELD, 32)
        # A call on a held machine gives what it gives on an idle instance and keeps the state.
        self.assertEqual(a.frame('scale', u64(6, 7)), idle.frame('scale', u64(6, 7)))
        status, causes = a.frame('scale', u64(1 << 63, 2))
        self.assertEqual((status, kinds(causes)), (GUEST_FAILURE, [OVERFLOW]))
        self.assertEqual(idle.frame('scale', u64(1 << 63, 2))[1][0][:2], causes[0][:2])
        self.assertRest(a, HELD, 32)
        self.assertRest(idle, IDLE, 0)
        # A step that writes and returns an Error value keeps its write.
        self.assertEqual(a.frame('mark', u64(50)), (OK, DRAINED))
        self.assertRest(a, HELD, 64)
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(10, 20, 30, 40, 50)))
        self.assertEqual(a.frame('pop_div', u64(5)), (OK, ok(u64(10))))
        self.assertRest(a, HELD, 64)
        a.destroy()  # destroy from held
        idle.destroy()  # destroy from idle

    def test_failed_view_is_clean(self):
        a, twin = self.tally(), self.tally()
        self.assertEqual(a.frame('open', u64(4)), (OK, b''))
        for x in (7, 8, 9, 10):
            a.frame('push', u64(x))
        self.assertEqual(twin.frame('restore', cells(7, 8, 9, 10)), (OK, ok()))
        self.assertRest(a, HELD, 32)  # a capacity point: both hold capacity 4
        self.assertRest(twin, HELD, 32)

        def clean():
            self.assertRest(a, HELD, 32)
            self.assertEqual(a.frame('snapshot', b''), twin.frame('snapshot', b''))
            self.assertRest(a, HELD, 32)

        status, causes = a.frame('probe', u64(0))
        self.assertEqual((status, kinds(causes)), (GUEST_FAILURE, [BOUNDS, DIVISION]))
        clean()
        status, causes = a.frame('probe', u64(1), steps=5000)
        self.assertEqual((status, [(k, a_) for k, _, a_, _, _ in causes]), (GUEST_FAILURE, [(OUT_OF_TIME, 5000)]))
        clean()
        # 100000 cells ask 800000 bytes; 4096 less the state's 32 and the copy's 32 are left.
        status, causes = a.frame('probe', u64(2), bytes=4096)
        self.assertEqual((status, [(k, a_, b) for k, _, a_, b, _ in causes]),
                         (GUEST_FAILURE, [(CAPACITY, 800000, 4096 - 32 - 32)]))
        clean()
        self.assertEqual(a.frame('probe', u64(3) + b'\0'), (BAD_FRAME, [(TRAILING, 0, 8, 0, b'')]))
        clean()
        self.assertEqual(a.frame('probe', u64(WIRE_BYTES))[0], WIRE)
        clean()
        self.assertEqual(a.frame('probe', u64(3)), (OK, blob(b'%' * 7)))
        clean()
        a.destroy()
        twin.destroy()

    def test_failed_steps_retire(self):
        def held(*xs):
            m = self.tally()
            self.assertEqual(m.frame('open', u64(4)), (OK, b''))
            for x in xs:
                m.frame('push', u64(x))
            return m

        retired = [2, RETIRED, 0, 0, 0, 0, 0, 0, 0, 0]
        # A guest failure after the step wrote: causes stay readable until release.
        a = held(5, 6)
        self.assertEqual(a.begin('pop_div', 8), OK)
        a.write(u64(0))
        self.assertEqual(a.run(), GUEST_FAILURE)
        causes, end = a.details()
        self.assertEqual((kinds(causes), end), ([DIVISION], END))
        self.assertEqual(a.details()[0], causes)  # projections can be repeated before release
        self.assertEqual(a.release(), OK)
        self.assertTerminal(a, retired)
        # An output wire refusal after the step wrote.
        b = held(1)
        self.assertEqual(b.frame('emit', u64(WIRE_BYTES))[0], WIRE)
        self.assertTerminal(b, retired)
        # A bad frame on a step.
        c = held(1)
        self.assertEqual(c.frame('push', b'\0\0\0\0'), (BAD_FRAME, [(TRUNCATED, 0, 0, 0, b'')]))
        self.assertTerminal(c, retired)
        # A run stop on a held machine retires without release; its neighbour is untouched.
        d, e = held(1, 2), held(3)
        self.assertEqual(d.frame('hog', u64(1 << 22), bytes=MAX64), (RUN_STOP, None))
        self.assertTerminal(d, [2, RETIRED, 0, 0, 0, 0, HOST_MEMORY, 0, 0, 0])
        self.assertEqual(e.frame('snapshot', b''), (OK, cells(3)))
        self.assertEqual(e.frame('push', u64(4)), (OK, u64(2)))
        self.assertRest(e, HELD, 32)
        for m in (a, b, c, d, e):
            m.destroy()  # destroy from retired and held

    def test_no_duplicate_mutation(self):
        a = self.tally()
        self.assertEqual(a.frame('open', u64(4)), (OK, b''))
        self.assertEqual(a.begin('push', 8), OK)
        a.write(u64(10))
        self.assertEqual(a.run(), OK)
        self.assertEqual(a.copy(7), 8)  # short destination: resize, never re-run
        self.assertEqual(a.run(), BAD_STATE)
        self.assertEqual(a.copy(8), u64(1))
        self.assertEqual(a.release(), OK)
        self.assertEqual(a.frame('push', u64(20)), (OK, u64(2)))
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(10, 20)))
        a.destroy()

    def test_close_and_restart(self):
        a = self.tally()
        self.assertEqual(a.frame('open', u64(4)), (OK, b''))
        a.frame('push', u64(3))
        self.assertEqual(a.close(), OK)
        self.assertRest(a, IDLE, 0)
        self.assertEqual(a.close(), BAD_STATE)
        self.assertEqual(a.begin('snapshot', 0), BAD_STATE)
        self.assertEqual(a.frame('open', u64(1)), (OK, b''))
        self.assertRest(a, HELD, 8)
        self.assertEqual(a.frame('snapshot', b''), (OK, cells()))
        self.assertEqual(a.frame('push', u64(9)), (OK, u64(1)))
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(9)))
        a.destroy()
        # Repeated create, open and destroy in every resting phase.
        for i in range(100):
            m = self.tally()
            if i % 3:
                self.assertEqual(m.frame('open', u64(i)), (OK, b''))
                self.assertRest(m, HELD, 8 * i)
            if i % 3 == 2:
                self.assertEqual(m.close(), OK)
            m.destroy()

    def test_restore_replays(self):
        a = self.tally()
        self.assertEqual(a.frame('open', u64(2)), (OK, b''))
        for x in (1, 2, 3):
            a.frame('push', u64(x))
        status, image = a.frame('snapshot', b'')
        self.assertEqual((status, image), (OK, cells(1, 2, 3)))
        twin = self.tally()
        self.assertEqual(twin.frame('restore', image), (OK, ok()))
        self.assertRest(twin, HELD, 24)
        steps = [('push', u64(4), u64(4)), ('push', u64(5), u64(5)),
                 ('pop_div', u64(5), ok(u64(1))), ('mark', u64(6), DRAINED)]
        for name, data, expected in steps:
            self.assertEqual(a.frame(name, data), (OK, expected))
            self.assertEqual(twin.frame(name, data), (OK, expected))
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(1, 2, 3, 4, 6)))
        self.assertEqual(twin.frame('snapshot', b''), (OK, cells(1, 2, 3, 4, 6)))
        a.destroy()
        twin.destroy()

    # --- isolation --------------------------------------------------------------------------

    def test_instances_are_isolated(self):
        a, b, d = self.tally(), self.tally(), self.digest()
        spans = sorted(m.mem() for m in (a, b, d))
        for (base, extent), (next_base, _) in zip(spans, spans[1:]):
            self.assertLessEqual(base + extent, next_base)
        self.assertEqual(a.frame('open', u64(4)), (OK, b''))
        # a stays staged while b and the stateless product run whole invocations.
        self.assertEqual(a.begin('push', 8), OK)
        a.write(u64(111))
        self.assertEqual(b.frame('open', u64(4)), (OK, b''))
        self.assertEqual(b.frame('push', u64(222)), (OK, u64(1)))
        self.assertEqual(d.frame('fold', blob(b'abc')), (OK, u64(fold(b'abc'))))
        self.assertEqual(a.run(), OK)
        self.assertEqual(a.result(), u64(1))
        self.assertEqual(a.release(), OK)
        self.assertEqual(a.frame('snapshot', b''), (OK, cells(111)))
        self.assertEqual(b.frame('snapshot', b''), (OK, cells(222)))
        # Retire a; b and d keep working.
        self.assertEqual(a.frame('pop_div', u64(0))[0], GUEST_FAILURE)
        self.assertEqual(a.ctl()[1], RETIRED)
        self.assertEqual(b.frame('snapshot', b''), (OK, cells(222)))
        a.destroy()
        self.assertEqual(b.frame('push', u64(333)), (OK, u64(2)))
        self.assertEqual(d.frame('divide', u64(10, 5)), (OK, u64(2)))
        b.destroy()
        d.destroy()

    def test_concurrent_instances(self):
        threads, pushes = 8, 40
        answer = self.host.ask('parallel', 'tally', threads, pushes, self.T['open'],
                               self.T['push'], self.T['snapshot']).split()
        self.assertEqual([bytes.fromhex(h) for h in answer],
                         [cells(*(t * 1000 + j for j in range(pushes))) for t in range(threads)])


class LinkTallyFirst(Laws, unittest.TestCase):
    exe_name = 'host-tally-first'


class LinkDigestFirst(Laws, unittest.TestCase):
    exe_name = 'host-digest-first'


def install_compute_linker(kit, root):
    manifest = (kit / 'manifest.json').read_bytes()
    if hashlib.sha256(manifest).hexdigest() != (kit / 'digest').read_text().strip():
        raise ValueError('link kit digest mismatch')
    expected = json.loads(manifest)['installed_tools']['ld.lld']
    (root / 'bin').mkdir(exist_ok=True)
    linker = root / 'bin/ld.lld'
    shutil.copy2(kit / 'ld.lld', linker)
    with linker.open('rb') as binary:
        if hashlib.file_digest(binary, 'sha256').hexdigest() != expected:
            raise ValueError('link kit hash mismatch: ld.lld')


class Build:
    def __init__(self, args, scratch):
        self.dir = scratch
        if args.hirsel is None:
            root = scratch / 'toolchain'
            kit = Path(os.environ['HIRSEL_NATIVE_LINK_KIT']).resolve()
            apple = '-apple-' in args.target
            subprocess.run([Path(os.environ['HIRSEL_COMPUTE_COMPILER']).resolve(),
                            'core-product', '--install', root, '--target', args.target,
                            '--runtime', Path(os.environ['HIRSEL_NATIVE_RUNTIME']).resolve(),
                            *(['--link-kit', kit] if apple else [])],
                           env={**os.environ, 'HOME': str(scratch), 'TMPDIR': str(scratch)}, check=True)
            if not apple:
                install_compute_linker(kit, root)
            shutil.copytree(os.environ['HIRSEL_COMPUTE_KIT'], root / 'compute')
            args.hirsel = root
        hirsel = Path(args.hirsel).resolve()
        if hirsel.is_dir():
            hirsel = hirsel / 'bin/hirsel' if (hirsel / 'bin/hirsel').exists() else hirsel / 'hirsel'
        runner = shlex.split(args.runner) if args.runner else []
        env = {**os.environ, 'HOME': str(scratch / 'home'), 'XDG_CACHE_HOME': str(scratch / 'cache'),
               'TMPDIR': str(scratch), 'HIRSEL_JOBS': os.environ.get('HIRSEL_JOBS', '1')}
        (scratch / 'home').mkdir()
        self.descriptor, self.ids, self.symbol, out = {}, {}, {}, {}
        for product, roles in (('tally', TALLY_ROLES), ('digest', DIGEST_ROLES)):
            package = scratch / product
            shutil.copytree(HERE / 'fixtures' / product, package)
            out[product] = scratch / f'{product}-out'
            subprocess.run([*runner, str(hirsel), 'build', str(package), '--product', 'compute',
                            '--emit', 'staticlib', '--target', args.target,
                            '--output', str(out[product])], cwd=scratch, env=env, check=True)
            for name in ('libhirsel_compute.a', 'hirsel_compute.h', 'compute.json'):
                if not (out[product] / name).is_file():
                    raise AssertionError(f'{product}: the build wrote no {name}')
            self.descriptor[product] = (out[product] / 'compute.json').read_bytes()
            descriptor = json.loads(self.descriptor[product])['descriptor']
            entries = sorted(descriptor['entries'], key=lambda e: e['id'])
            got = [(e['path'][-1], e['role']) for e in entries]
            if [e['id'] for e in entries] != list(range(len(roles))) or got != roles:
                raise AssertionError(f'{product}: entries {got}, expected {roles}')
            if descriptor['memoryPages'] != MEMORY_PAGES or descriptor['wireBytes'] != WIRE_BYTES:
                raise AssertionError(f'{product}: profile {descriptor["memoryPages"]} pages, '
                                     f'{descriptor["wireBytes"]} wire bytes')
            self.ids[product] = {name: i for i, (name, _) in enumerate(roles)}
            header = (out[product] / 'hirsel_compute.h').read_text()
            found = re.findall(r'#\s*define\s+HC_PRODUCT\s+(hirsel_compute_v2_[0-9a-f]+)\b', header)
            if len(found) != 1:
                raise AssertionError(f'{product}: header names no single HC_PRODUCT symbol')
            self.symbol[product] = found[0]
        self.target = args.target
        self.unsupported = self.refused_arm(args, runner, hirsel, env)
        if self.symbol['tally'] == self.symbol['digest']:
            raise AssertionError('two products share the symbol ' + self.symbol['tally'])
        self.audit_archives(args, out)
        self.link(args, out)

    def refused_arm(self, args, runner, hirsel, env):
        """Build the digest source with only its freestanding arm exported; return the refusal."""
        package = self.dir / 'digest-freestanding'
        shutil.copytree(HERE / 'fixtures' / 'digest', package)
        config = package / 'hirsel.hdata'
        config.chmod(0o644)
        text = config.read_text()
        start, end = text.index('compute_exports: Some(['), text.index(']),', text.index('compute_exports'))
        config.write_text(text[:start] + 'compute_exports: Some(["targets.needs_freestanding"' + text[end:])
        return subprocess.run([*runner, str(hirsel), 'build', str(package), '--product', 'compute',
                               '--emit', 'staticlib', '--target', args.target,
                               '--output', str(self.dir / 'digest-freestanding-out')],
                              cwd=self.dir, env=env, capture_output=True, text=True)

    def audit_archives(self, args, out):
        """Separate archives must not define a common global, and neither may hold writable data."""
        defined = {}
        for product, directory in out.items():
            listing = subprocess.run([args.nm, '--defined-only', str(directory / 'libhirsel_compute.a')],
                                     capture_output=True, text=True, check=True).stdout
            rows = [line.split() for line in listing.splitlines() if len(line.split()) == 3]
            globals_ = {name for _, kind, name in rows if kind.isupper()}
            if self.symbol[product] not in globals_:
                raise AssertionError(f'{product}: archive does not define {self.symbol[product]}')
            # nm classifies a constant with function-pointer relocations as
            # data. Verify its section before accepting the loader's RELRO table.
            objdump = shutil.which('llvm-objdump') or 'objdump'
            table = subprocess.run([objdump, '-t', directory / 'libhirsel_compute.a'],
                                   capture_output=True, text=True, check=True).stdout
            relro = {line.split()[-1] for line in table.splitlines()
                     if any(field.startswith('.data.rel.ro') for field in line.split())}
            writable = sorted(f'{kind} {name}' for _, kind, name in rows
                              if kind in 'BbDdCGgSs' and not (kind == 'd' and name in relro))
            if writable:
                raise AssertionError(f'{product}: archive holds writable data: {writable}')
            defined[product] = globals_
        common = defined['tally'] & defined['digest']
        if common:
            raise AssertionError(f'both archives define {sorted(common)}')

    def link(self, args, out):
        cc = shlex.split(args.cc)
        flags = ['-std=c11', '-O1', '-g', '-Wall', '-Wextra', '-Werror', '-pthread']
        objects = {}
        for product in out:
            obj = self.dir / f'product-{product}.o'
            subprocess.run([*cc, *flags, '-I', str(out[product]), f'-DPRODUCT_FN=hc_test_{product}',
                            '-c', str(HERE / 'product.c'), '-o', str(obj)], check=True)
            objects[product] = obj
        host = self.dir / 'host.o'
        # The host takes the shared type definitions from one product's header.
        subprocess.run([*cc, *flags, '-I', str(out['tally']), '-c', str(HERE / 'host.c'),
                        '-o', str(host)], check=True)
        for name, order in (('host-tally-first', ('tally', 'digest')),
                            ('host-digest-first', ('digest', 'tally'))):
            subprocess.run([*cc, '-pthread', str(host), *(str(objects[p]) for p in order),
                            *(str(out[p] / 'libhirsel_compute.a') for p in order),
                            '-lm', '-o', str(self.dir / name)], check=True)


BUILD = None


def default_target():
    machine = platform.machine()
    arch = {'x86_64': 'x86_64', 'amd64': 'x86_64', 'aarch64': 'aarch64', 'arm64': 'aarch64'}.get(machine)
    if sys.platform != 'linux' or not arch:
        raise SystemExit(f'no default Linux target for {sys.platform} {machine}; pass --target')
    return f'{arch}-unknown-linux-gnu'


def main():
    global BUILD
    p = argparse.ArgumentParser(description=__doc__.split('\n\n')[0])
    p.add_argument('hirsel', nargs='?', help='installed hirsel executable or installation root')
    p.add_argument('--runner', default=os.environ.get('HIRSEL_TEST_RUNNER', ''),
                   help='command prefix for every hirsel invocation')
    p.add_argument('--target', default=None)
    p.add_argument('--cc', default=os.environ.get('CC') or shutil.which('clang') or 'cc')
    p.add_argument('--nm', default=os.environ.get('NM') or shutil.which('nm') or 'llvm-nm')
    p.add_argument('--keep', action='store_true', help='keep the scratch directory')
    args, rest = p.parse_known_args()
    args.target = args.target or os.environ.get('HIRSEL_NATIVE_TARGET') or default_target()
    scratch = Path(tempfile.mkdtemp(prefix='hirsel-native-compute-'))
    try:
        BUILD = Build(args, scratch)
        result = unittest.main(argv=[sys.argv[0], *rest], exit=False).result
        code = 0 if result.wasSuccessful() else 1
    finally:
        if args.keep:
            print(f'kept {scratch}', file=sys.stderr)
        else:
            shutil.rmtree(scratch, ignore_errors=True)
    sys.exit(code)


if __name__ == '__main__':
    main()
