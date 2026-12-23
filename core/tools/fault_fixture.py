"""Launch fault-injected Hirsel fixture executables over a plan socketpair."""
import os
import socket
import struct
import subprocess


def run_fixture(command, *, launch=subprocess.run, test=None, **options):
    executable, *operands = command
    operands = [os.fsencode(operand) for operand in operands]
    if len(operands) > 4 or any(not 1 <= len(operand) < 128 or b'\0' in operand for operand in operands):
        raise ValueError(f'invalid fault fixture operands: {operands!r}')
    plan = struct.pack('<4sQBBH', b'HFL1', int.from_bytes(os.urandom(8), 'little') or 1, 14, 15, 1)
    payload = bytes([len(operands)]) + b''.join(bytes([len(operand)]) + operand for operand in operands)
    controller, subject = socket.socketpair()
    with controller, subject:
        controller.sendall(plan + payload)
        controller.shutdown(socket.SHUT_WR)
        fd = subject.fileno()
        if test is None:
            argv = [str(executable), f'--hirsel-fault-fixture={fd}']
        else:
            if test[0] != 'test':
                raise ValueError(f'not a test command: {test!r}')
            uncached = [flag for flag in ('--rerun', '--no-cache-write') if flag not in test]
            argv = [str(executable), f'--hirsel-fault-test={fd}', *test, *uncached]
        result = launch(argv, pass_fds=(fd,), **options)
        subject.close()
        with controller.makefile('rb') as receipts:
            if receipts.read(21) != b'\x00\x01\x07' + plan:
                raise RuntimeError(f'{command!r}: fault fixture did not acknowledge its launch plan'
                                   f' (exit {result.returncode}): {result.stdout!r} {result.stderr!r}')
        return result
