"""Launch fault-injected Hirsel fixture executables over a plan socketpair."""
import os
from pathlib import Path
import re
import shlex
import socket
import struct
import subprocess

from case_progress import run_case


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


def fixture_compiler(install, runtime, *, target=None):
    compiler = install / 'hirsel'
    if not compiler.is_file():
        source = Path(os.environ['HIRSEL_FAULT_TEST_COMPILER']).resolve()
        kit = Path(os.environ['HIRSEL_FAULT_LINK_KIT']).resolve()
        command = [source, 'core-product', '--install', install, '--runtime', Path(runtime).resolve(),
                   '--link-kit', kit]
        if target:
            command.extend(['--target', target])
        run_case('install private test compiler', 'native', command, check=True, stdout=subprocess.DEVNULL)
    return compiler


def qualify_fixture_image(output, *, count=1):
    images = [path for path in output.iterdir() if path.is_file() and os.access(path, os.X_OK)]
    if len(images) != count:
        raise RuntimeError(f'{output}: expected {count} law executable(s), found {images}')
    for image in images:
        with image.open('rb') as binary:
            header = binary.read(20)
        if header.startswith(b'\xcf\xfa\xed\xfe'):
            continue
        if not header.startswith(b'\x7fELF\x02\x01') or header[16:18] != b'\x03\0':
            raise RuntimeError(f'{image}: expected an ELF64 position-independent executable')
        facts = subprocess.check_output(['readelf', '--wide', '--program-headers', '--dynamic', image],
                                        text=True, env=os.environ | {'LC_ALL': 'C'})
        if re.search(r'\bINTERP\b|\((NEEDED|TEXTREL)\)', facts):
            raise RuntimeError(f'{image}: law executable is not a self-contained static PIE')


def checked(command, env=None, *, engine, case=None, fixture=False):
    label = case or ' '.join(command[1:])

    def launch(argv, **options):
        return run_case(label, engine, argv, **options)

    options = dict(capture_output=True, text=True, env=env)
    result = run_fixture(command, launch=launch, **options) if fixture else launch(command, **options)
    if result.returncode:
        raise RuntimeError(f'{shlex.join(map(str, command))} exited {result.returncode}\n{result.stdout}\n{result.stderr}')
    return result
