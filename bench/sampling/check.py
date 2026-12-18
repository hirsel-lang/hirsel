"""Exercise the actual standalone probes, without collecting timing data."""
from contextlib import contextmanager, ExitStack
import os
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import launch


@contextmanager
def listener():
    code = """
import socket, sys
with socket.socket() as sock:
    sock.bind(('127.0.0.1', 0))
    sock.listen()
    print(sock.getsockname()[1], flush=True)
    sys.stdin.read()
"""
    with subprocess.Popen(['taskset', '-c', '16', sys.executable, '-c', code],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as server:
        try:
            yield server, int(server.stdout.readline())
        finally:
            server.stdin.close()
            server.wait()


class Samples(unittest.TestCase):
    def test_wire_and_missing_binding(self):
        for mode in ('run', 'echo'):
            launch.wire([wire], mode=mode)
        for mode in ('converge', 'codec', 'memory-subscribed', 'memory-unsubscribed'):
            with self.assertRaises(ValueError):
                launch.wire([wire], mode=mode)
        for program in (wire, floor):
            r = subprocess.run([program], capture_output=True,
                               env=os.environ | {'FLOOR_METERS': '1 2'})
            self.assertEqual((r.returncode, r.stdout), (71, b''))

    def test_channels(self):
        with listener() as (server, port):
            launch.floor([floor], server=server, port=port, arm='R-epoll')
            with self.assertRaises(subprocess.CalledProcessError) as wrong:
                launch.floor([wire], server=server, port=port, arm='R-epoll')
            self.assertEqual(wrong.exception.returncode, 71)
            with self.assertRaises(ValueError), patch.object(launch, 'meters', return_value=(1, 2)):
                launch.floor([floor], server=server, port=port, arm='R-epoll')
            with listener() as (_, other):
                with self.assertRaisesRegex(ValueError, 'listener does not belong'):
                    launch.floor([floor], server=server, port=other, arm='R-epoll')
        with self.assertRaisesRegex(ValueError, 'missing live echo child'):
            launch.floor([floor], server=server, port=port, arm='R-epoll')

    def test_short_counter_and_wrong_identity(self):
        with listener() as (server, _):
            for pid, status in ((server.pid, 74), (os.getpid(), 71)):
                actions = [(os.POSIX_SPAWN_OPEN, launch.STAT + i, f'/proc/{server.pid}/stat',
                            os.O_RDONLY, 0) for i in range(3)]
                actions.append((os.POSIX_SPAWN_OPEN, launch.ORDER + 1, '/dev/null', os.O_RDONLY, 0))
                with ExitStack() as stack, self.assertRaises(subprocess.CalledProcessError) as error:
                    launch._launch(stack, [floor], actions,
                                   [(launch.CHILD, pid)] * 2 + [(launch.CYCLES, pid)], None)
                self.assertEqual(error.exception.returncode, status)


if __name__ == '__main__':
    wire, floor = map(Path, sys.argv[1:])
    unittest.main(argv=[sys.argv[0]], verbosity=2)
