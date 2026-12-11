"""Stop only a direct endpoint child started by these wire qualification scripts."""
import errno
import fcntl
import os
from pathlib import Path
import queue
import secrets
import socket
import struct
import subprocess
import sys
import threading


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from loopback_peer import accept_from as accept_from, owned_by as owned_by


def in_docker_loopback(image, argv=None):
    """Run this script (with `argv`, default its own) and its fixture containers in a
    private loopback namespace. The child gets a reset environment."""
    anchor = subprocess.check_output([
        'docker', 'run', '-d', '--rm', '--network', 'none', '--entrypoint', 'sleep', image, 'infinity',
    ], text=True).strip()
    try:
        pid = subprocess.check_output(['docker', 'inspect', '-f', '{{.State.Pid}}', anchor], text=True).strip()
        return subprocess.run([
            'sudo', '-n', 'nsenter', f'--net=/proc/{pid}/ns/net', '--',
            'setpriv', '--reuid', str(os.getuid()), '--regid', str(os.getgid()), '--init-groups', '--reset-env',
            'env', f'HIRSEL_WIRE_DOCKER_NETWORK=container:{anchor}',
            sys.executable, *(sys.argv if argv is None else argv),
        ]).returncode
    finally:
        subprocess.run(['docker', 'stop', anchor], check=True, stdout=subprocess.DEVNULL)


def read_port(process, timeout=8):
    """The `listening <port>` line a wire fixture writes after host.listen(0)."""
    lines = queue.Queue()
    threading.Thread(target=lambda: lines.put(process.stdout.readline()), daemon=True).start()
    line = lines.get(timeout=timeout)
    assert line.startswith(b'listening '), (line, process.poll())
    port = int(line[len(b'listening '):])
    assert 0 < port < 65536, port
    return port


class WireController:
    def __init__(self, outcome):
        self.socket, peer = socket.socketpair()
        self.socket.settimeout(8)
        self.outcome = outcome
        operation = 12 if outcome else 11
        self.plan = struct.pack('<4sQBBH', b'HFL1', secrets.randbits(64) or 1, operation, operation, 1)
        with peer:
            self.fd = fcntl.fcntl(peer, fcntl.F_DUPFD_CLOEXEC, 32)
        self.socket.sendall(self.plan)

    def verify(self):
        with self.socket, self.socket.makefile('rb') as receipts:
            assert receipts.read(1) == b'\0', 'wire controller was not acknowledged'
            accepted = set()
            cuts = []
            while header := receipts.read(18):
                assert header == b'\x01\x05' + self.plan, header
                operation, connection, result, detail, written = struct.unpack('<BQiiI', receipts.read(21))
                if operation == 1:
                    effective = 8192 if sys.platform.startswith('linux') else 4096
                    assert connection == len(accepted) + 1 and (result, detail, written) == (0, effective, 0)
                    accepted.add(connection)
                else:
                    assert operation == 2 and connection in accepted
                    assert (result, detail, written) == (-1, errno.EPIPE, 0)
                    cuts.append(connection)
            assert accepted, 'no verified TCP accept'
            assert len(cuts) == int(self.outcome), cuts


def start_listening(path, *args, env=None, stderr=subprocess.PIPE, fault=None):
    command = [str(Path(path).resolve())]
    controller = WireController(outcome=fault == 'outcome') if fault else None
    if controller:
        command.append(f'--hirsel-fault-wire={controller.fd}')
    try:
        process = subprocess.Popen([*command, *map(str, args)], stdout=subprocess.PIPE,
                                   stderr=stderr, env=env, pass_fds=(controller.fd,) if controller else ())
    except BaseException:
        if controller:
            controller.socket.close()
        raise
    finally:
        if controller:
            os.close(controller.fd)
    process.wire_controller = controller
    try:
        return process, read_port(process)
    except BaseException:
        stop_process(process)
        raise


def stop_process(process, grace=None):
    controller = getattr(process, 'wire_controller', None)
    process.wire_controller = None
    try:
        return _stop_process(process, grace)
    finally:
        if controller:
            controller.verify()


def _stop_process(process, grace=None):
    """SIGTERM the child and wait; with `grace`, SIGKILL it if it is still running after
    `grace` seconds (a wedged server that ignores SIGTERM) and return False."""
    if process.poll() is not None:
        return True
    observed = subprocess.run(['ps', '-o', 'comm=', '-p', str(process.pid)], capture_output=True, text=True)
    if process.poll() is not None:
        return True
    expected = Path(process.args[0]).name[:15]
    assert observed.returncode == 0 and observed.stdout.strip() == expected, observed.stdout
    process.terminate()
    try:
        process.wait(timeout=grace)
    except subprocess.TimeoutExpired:
        process.kill()
        process.wait()
        return False
    return True
