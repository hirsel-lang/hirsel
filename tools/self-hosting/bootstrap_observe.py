"""Observe the isolated compiler and all its descendants from outside their namespaces."""

import json
import os
import posixpath
from pathlib import Path
import re
import subprocess

from bootstrap import BWRAP, Refused, sha256


STRACE = '/usr/bin/strace'
TRACE = ('execve,execveat,open,creat,openat,openat2,%network,io_uring_setup,open_by_handle_at,'
         'unshare,setns,clone,clone3,fork,vfork')
OPEN = ('open', 'creat', 'openat', 'openat2')


def _namespace(status, rc):
    events = [json.loads(line) for line in status.read_text().splitlines()]
    if len(events) != 2 or events[1].get('exit-code') != rc:
        raise Refused('missing sandbox exit evidence')
    first = events[0]
    for key in ('mnt', 'pid', 'net', 'ipc', 'uts'):
        inode = first.get(key + '-namespace')
        if not isinstance(inode, int) or inode <= 0 or inode == os.stat('/proc/self/ns/' + key).st_ino:
            raise Refused(f'missing sandbox {key} isolation')
    return first


def _events(directory, child, rc):
    parent = False
    main = directory / f'trace.{child}'
    if not main.is_file():
        raise Refused('missing producer trace')
    others = sorted(set(directory.glob('trace.*')) - {main})
    for trace in [main, *others]:
        lines = trace.read_text().splitlines()
        if not lines or not lines[-1].startswith('+++ exited with '):
            raise Refused('incomplete execution trace')
        if trace == main:
            if lines[-1] != f'+++ exited with {rc} +++':
                raise Refused('producer exit disagrees with sandbox')
            start = next((i for i, line in enumerate(lines) if line.startswith('execve(')), None)
            if start is None:
                raise Refused('missing producer execution')
            lines = lines[start:]
        elif lines[0].startswith(f'execve("{BWRAP}",') and any(
                line.startswith('clone(') and line.endswith(f' = {child}') for line in lines):
            if parent:
                raise Refused('ambiguous sandbox trace')
            parent = True
            continue
        for line in lines[:-1]:
            if line.startswith('--- '):
                continue
            call, sep, rest = line.partition('(')
            if not sep or ') ' not in rest:
                raise Refused('unreadable execution trace')
            yield call, rest
    if not parent:
        raise Refused('missing sandbox launch trace')


def _audit(directory, child, rc, executable, binaries, files, roots):
    opened, execs = set(), []
    for call, rest in _events(directory, child, rc):
        if call in ('clone', 'clone3', 'fork', 'vfork'):
            if 'CLONE_UNTRACED' in rest:
                raise Refused('unobserved child')
            continue
        if call in ('execve', 'execveat'):
            match = re.match(r'"([^"\\]+)", ', rest)
            path = match[1] if match else None
            if (call != 'execve' or path not in binaries or not rest.endswith(' = 0')
                    or (not execs and path != executable) or (execs and path == executable)):
                raise Refused(f'undeclared tool or failed execution: {path}')
            execs.append(dict(path=path, sha256=binaries[path]))
            opened.add(path)
        elif call in OPEN:
            result = rest.rsplit(' = ', 1)[-1]
            if result.startswith('-1 '):
                match = re.search(r'"([^"\\]+)"[,)]', rest)
                path = match[1] if match else None
                if path and path.startswith('/'):
                    path = posixpath.normpath(path)
                elif path:
                    base = re.match(r'(?:AT_FDCWD|\d+)<(/[^<>]*)>, ', rest)
                    if base:
                        path = posixpath.normpath(posixpath.join(base[1], path))
                if result.startswith('-1 ENOENT ') and (
                        path in ('/etc/ld.so.cache', '/sys/kernel/mm/transparent_hugepage/enabled')
                        or (path and path.startswith('/lib/') and
                            any(path.endswith('/' + Path(f).name) for f in files))):
                    continue
            else:
                match = re.fullmatch(r'\d+<(/[^<>\\]*)>', result)
                path = match[1] if match else None
            if not path or '..' in Path(path).parts or (
                    path not in files and not any(Path(path).is_relative_to(root) for root in roots)):
                raise Refused(f'undeclared file: {path}')
            if not result.startswith('-1 '):
                opened.add(path)
        elif call in ('unshare', 'setns', 'io_uring_setup', 'open_by_handle_at'):
            raise Refused(f'forbidden syscall: {call}')
        else:
            raise Refused(f'network syscall: {call}')
    if not execs:
        raise Refused('missing producer execution')
    return dict(observed_execs=execs, observed_files=sorted(opened), network_hits=[], forbidden_hits=[])


def run(store, name, program, args, stdin, stdout, stderr, runtime, *, mounts=(), writable=(),
        env=None, proc=False, executable='/program', tools=None):
    """Run once. Runtime files and read-only trees are distinct from fresh writable directories."""
    directory = Path(store) / 'observation'
    directory.mkdir(mode=0o700)
    status = directory / 'status'
    program = Path(program)
    binaries = {executable: sha256(program)}
    bindings = [*runtime, *mounts]
    if executable == '/program':
        bindings.append((program, executable))
    roots, files = [], set()
    destinations = [Path('/proc'), Path('/dev')] if proc else []
    for source, dest in [*bindings, *writable]:
        if not Path(dest).is_absolute() or '..' in Path(dest).parts or dest == '/':
            raise Refused(f'invalid sandbox path: {dest}')
        if any(Path(dest).is_relative_to(d) or d.is_relative_to(dest) for d in destinations):
            raise Refused(f'overlapping mount: {dest}')
        destinations.append(Path(dest))
        if Path(source).is_dir():
            roots.append(dest)
        else:
            files.add(dest)
    for path, digest in (tools or {}).items():
        if path == executable and binaries[path] != digest:
            raise Refused(f'changed executable: {path}')
        binaries[path] = digest
    for path, digest in binaries.items():
        matches = [Path(source) / Path(path).relative_to(dest) for source, dest in bindings
                   if Path(path).is_relative_to(dest)]
        if ('..' in Path(path).parts or len(matches) != 1 or not matches[0].is_file()
                or matches[0].is_symlink() or sha256(matches[0]) != digest):
            raise Refused(f'undeclared tool or changed executable: {path}')
    with status.open('xb') as out:
        command = [STRACE, '-ff', '-y', '-s', '256', '-o', directory / 'trace', '-e', 'trace=' + TRACE,
                   BWRAP, '--unshare-all', '--as-pid-1', '--clearenv', '--new-session', '--die-with-parent',
                   '--json-status-fd', str(out.fileno()), '--chdir', '/']
        for src, dest in bindings:
            command.extend(['--ro-bind', src, dest])
        for src, dest in writable:
            command.extend(['--bind', src, dest])
        if proc:
            command.extend(['--proc', '/proc', '--dev', '/dev'])
            roots.extend(['/proc', '/dev'])
        for key, value in (env or {}).items():
            command.extend(['--setenv', key, value])
        rc = subprocess.run([*command, '--', executable, *args], env={}, stdin=stdin, stdout=stdout,
                            stderr=stderr, pass_fds=(out.fileno(),)).returncode
    isolated = _namespace(status, rc)
    facts = _audit(directory, isolated['child-pid'], rc, executable, binaries, files, roots)
    group = Path('/sys/fs/cgroup' + Path('/proc/self/cgroup').read_text().strip().removeprefix('0::'))
    peak = int((group / 'memory.peak').read_text())
    return dict(stage=name, ran=binaries[executable], rc=rc, peak_bytes=peak, isolated=True,
                namespaces=isolated, qualified=True, **facts)
