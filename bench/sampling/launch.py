"""Private x86-64 Linux generator launch. The controller owns the server until wait."""
from contextlib import ExitStack
import fcntl
import os
from pathlib import Path
import platform
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'units/floor'))
from run import ARMS, listening, meters

CHILD, CYCLES, INSTRUCTIONS, SELF = range(1, 5)
ORDER = 60
STAT = 63


def _platform():
    if platform.system() != 'Linux' or platform.machine() != 'x86_64':
        raise RuntimeError('the floor perf ABI requires Linux x86-64')


def _launch(stack, argv, actions, tickets, env, cwd=None, capture_stdout=False):
    reader, writer = os.pipe()
    stack.callback(os.close, reader)
    with os.fdopen(writer, 'wb') as stream:
        for operation, pid in tickets:
            stream.write(struct.pack('=4I', 0x48530100, operation, pid, os.getpid()))
    copy = fcntl.fcntl(reader, fcntl.F_DUPFD_CLOEXEC, 80)
    stack.callback(os.close, copy)
    actions = [*actions, (os.POSIX_SPAWN_DUP2, copy, ORDER)]
    out_reader = None
    out_writer = None
    if capture_stdout:
        out_reader, out_w = os.pipe()
        stack.callback(os.close, out_reader)
        out_writer = fcntl.fcntl(out_w, fcntl.F_DUPFD_CLOEXEC, 80)
        os.close(out_w)
        actions.append((os.POSIX_SPAWN_DUP2, out_writer, 1))
    machine = dict(os.environ if env is None else env)
    machine.pop('FLOOR_METERS', None)
    # Only the standard streams and this launch's mapped descriptors survive exec.
    with os.scandir('/proc/self/fd') as files:
        inherited = [int(f.name) for f in files if int(f.name) > 2 and os.get_inheritable(int(f.name))]
    close = [(os.POSIX_SPAWN_CLOSE, fd) for fd in inherited]
    saved = os.getcwd() if cwd is not None else None
    try:
        if cwd is not None:
            os.chdir(cwd)
        try:
            proc = os.posix_spawnp(argv[0], argv, machine, file_actions=close + actions)
        finally:
            if out_writer is not None:
                os.close(out_writer)
    finally:
        if saved is not None:
            os.chdir(saved)
    out = None
    if out_reader is not None:
        chunks = []
        while chunk := os.read(out_reader, 65536):
            chunks.append(chunk)
        out = b''.join(chunks)
    _, status = os.waitpid(proc, 0)
    code = os.waitstatus_to_exitcode(status)
    if code:
        raise subprocess.CalledProcessError(code, argv, output=out)
    return out


def wire(argv, *, mode, env=None, cwd=None, capture_stdout=False):
    _platform()
    if mode not in ('run', 'echo'):
        raise ValueError('only wire run and echo measure process CPU')
    with ExitStack() as stack:
        actions = [(os.POSIX_SPAWN_OPEN, STAT + i, '/proc/self/stat', os.O_RDONLY, 0)
                   for i in range(2)]
        return _launch(stack, argv, actions, [(SELF, 0)] * 2, env,
                       cwd=cwd, capture_stdout=capture_stdout)


def floor(argv, *, server, port, arm, env=None, cwd=None, capture_stdout=False):
    _platform()
    if not isinstance(server, subprocess.Popen) or server.poll() is not None:
        raise ValueError('missing live echo child')
    if os.waitid(os.P_PID, server.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT) is not None:
        raise ValueError('echo exited')
    hirsel = arm.startswith('H-')
    if arm not in ARMS:
        raise ValueError('unknown owner')
    owner = listening(server, port, hirsel)
    root = Path(f'/proc/{server.pid}')
    listeners = {f'socket:[{row[9]}]' for row in map(str.split, Path('/proc/net/tcp').read_text().splitlines()[1:])
                 if row[1].endswith(f':{port:04X}') and row[3] == '0A'}
    if not any(os.readlink(f) in listeners for f in (root / 'fd').iterdir()):
        raise ValueError('listener does not belong to echo child')
    if os.sched_getaffinity(owner) != {16}:
        raise ValueError('unpinned owner')
    with ExitStack() as stack:
        actions = []
        cycles, instructions = meters(stack, owner)
        if cycles == instructions:
            raise ValueError('duplicate counter')
        for i, fd in enumerate((cycles, instructions)):
            if os.readlink(f'/proc/self/fd/{fd}') != 'anon_inode:[perf_event]':
                raise ValueError('invalid owner counter')
            os.set_inheritable(fd, False)
            copy = fcntl.fcntl(fd, fcntl.F_DUPFD_CLOEXEC, 80)
            stack.callback(os.close, copy)
            actions.append((os.POSIX_SPAWN_DUP2, copy, ORDER + 1 + i))
        tickets = []
        for i, op in enumerate((CHILD, CHILD, CYCLES, INSTRUCTIONS, CHILD, CHILD, CYCLES, INSTRUCTIONS)):
            task = server.pid if op == CHILD else owner
            path = root / 'stat' if op == CHILD else root / 'task' / str(task) / 'stat'
            actions.append((os.POSIX_SPAWN_OPEN, STAT + i, str(path), os.O_RDONLY, 0))
            tickets.append((op, task))
        return _launch(stack, ['taskset', '-c', '17', *argv], actions, tickets, env,
                       cwd=cwd, capture_stdout=capture_stdout)


def units(argv, *, env=None):
    """Run a standalone generator with the pre-user-code UDP_CLOCK_EPOCH handoff."""
    _platform()
    machine = dict(os.environ if env is None else env)
    machine['HIRSEL_UDP_MEASURE_CLOCK'] = '1'
    with subprocess.Popen(argv, env=machine, stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
        line = proc.stderr.readline()
        if not line.startswith(b'UDP_CLOCK_EPOCH ') or not line.endswith(b'\n'):
            proc.kill()
            proc.wait()
            raise RuntimeError(f'missing UDP_CLOCK_EPOCH line: {line!r}')
        epoch_bytes = line[len(b'UDP_CLOCK_EPOCH '):-1]
        if not epoch_bytes.isdigit():
            proc.kill()
            proc.wait()
            raise RuntimeError(f'invalid UDP_CLOCK_EPOCH line: {line!r}')
        epoch = int(epoch_bytes)
        proc.stdin.write(epoch_bytes + b'\n')
        proc.stdin.close()
        proc.stdin = None
        out, err = proc.communicate()
        if proc.returncode:
            raise subprocess.CalledProcessError(proc.returncode, argv, output=out, stderr=err)
        return epoch, out, err
