#!/usr/bin/env python3
"""Measure std.omap operation phases against Rust twins."""
import argparse
import fcntl
import json
import os
from pathlib import Path
import re
import select
import shutil
import signal
import subprocess
import sys
import tempfile
import time

from measurement_artifacts import RUNTIME, sha256
from std_native import ROOT, wait_load
from store_tests import native_fixture

PROGRAM = ROOT / 'bench/programs/omap'

HARDWARE_EVENTS = {'cycles:u': 'cycles', 'cache-misses:u': 'cache_misses', 'dTLB-load-misses:u': 'dtlb_load_misses'}
PHASE_EVENTS = ','.join(('instructions:u', *HARDWARE_EVENTS))


def hardware_counts(row):
    return {name: row['counts'][event] for event, name in HARDWARE_EVENTS.items()
            if row['counts'].get(event) is not None and row['active'].get(event) == 100}


EXPECTED = {'overwrite': 5000050000, 'insert': 100000, 'lookup': 5000050000, 'range': 5000000000, 'snapshots': 500500, 'bulk': 100000, 'unwrap': 100000, 'unique': 100000}


def check_kit_runtime(identity):
    archive = Path(identity['compiler']).parent / RUNTIME
    if sha256(archive) != identity['runtime_archive_sha256']:
        raise ValueError(f'{archive} differs from the pinned runtime')


def omap_package(compiler, work, source):
    package = dict(package=dict(name='local/omap_bench', version='1'),
                   dependencies=[dict(name='std', version='1')],
                   sources=[dict(file=str(PROGRAM / source), modules=['main'], signatures=False)])
    return native_fixture(compiler, work / 'fixture', dict(packages=[package]),
                          'local/omap_bench@1/main/main', [],
                          test_limit=None if source == 'main.hirsel' else 64 << 20)


def command(argv, log, env, *, cwd, admit=True):
    if admit:
        wait_load()
    with log.open('w') as output:
        result = subprocess.run([str(v) for v in argv], env=env, cwd=cwd,
                                stdout=output, stderr=subprocess.STDOUT)
    if result.returncode:
        raise RuntimeError(f'{log}: exit {result.returncode}\n{log.read_text()[-5000:]}')


def prepare_hirsel(compiler, runtime, directory, profile, env, *, grant, launcher):
    binary = directory / ('hirsel-' + profile)
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        package = omap_package(compiler, Path(tmp), 'main.hirsel')
        argv = [*launcher, compiler, 'build', package, '--backend', 'direct',
                '--grant', 'Stdout', '--grant', 'Clock', '--dir', grant,
                '--json', '-o', binary.name]
        if runtime:
            argv += ['--runtime', runtime]
        if profile == 'release':
            argv += ['--release', '--set', f'build.root_limit={64 << 20}']
        command(argv, binary.with_name(binary.name + '-build.log'), env, cwd=tmp, admit=bool(launcher))
        Path(tmp, binary.name).replace(binary)
    return binary


def refusal(compiler, directory, env):
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        package = omap_package(compiler, Path(tmp), 'resource_refused.hirsel')
        result = subprocess.run([compiler, 'check', package, '--json'], cwd=tmp,
                                env=env, capture_output=True, text=True)
    (directory / 'resource-refusal.json').write_text(result.stdout)
    (directory / 'resource-refusal.stderr').write_text(result.stderr)
    envelope = json.loads(result.stdout)
    rows = envelope.get('diagnostics', [])
    if result.returncode != 1 or not any(r.get('rule') == 'LANG-12' and 'shareable' in json.dumps(r) for r in rows):
        raise RuntimeError('resource bound did not refuse with LANG-12: ' + result.stdout[-4000:])
    print('omap resource bound: 1 refused as LANG-12', flush=True)


class PhaseTimeout(Exception):

    def __init__(self, phase, deadline_s, started):
        self.phase = phase
        self.deadline_s = deadline_s
        self.wall_s = time.monotonic() - started
        super().__init__(f'timeout {phase}: deadline {deadline_s:g}s exceeded after {self.wall_s:.3f}s')


def timeout_fields(error):
    return dict(refusal='timeout', phase=error.phase, deadline_s=error.deadline_s,
                timeout_wall_ns=int(error.wall_s * 1e9), censored=str(error))


def remaining(deadline_at, timeout_error):
    if deadline_at is None:
        return None
    left = deadline_at - time.monotonic()
    if left <= 0:
        raise timeout_error()
    return left


class OutputReader:

    def __init__(self, stream):
        self.fd = stream.fileno()
        os.set_blocking(self.fd, False)
        self.buffer = bytearray()
        self.eof = False

    def _fill(self, deadline_at, timeout_error):
        if self.eof:
            return
        wait = remaining(deadline_at, timeout_error)
        if not select.select([self.fd], [], [], wait)[0]:
            raise timeout_error()
        try:
            chunk = os.read(self.fd, 65536)
        except BlockingIOError:
            return
        if chunk:
            self.buffer.extend(chunk)
        else:
            self.eof = True

    def _line(self):
        end = self.buffer.find(b'\n')
        if end < 0:
            return None
        line = bytes(self.buffer[:end + 1])
        del self.buffer[:end + 1]
        return line.decode(errors='replace')

    def readline(self, deadline_at=None, timeout_error=None):
        while True:
            line = self._line()
            if line is not None:
                return line
            if self.eof:
                line = bytes(self.buffer)
                self.buffer.clear()
                return line.decode(errors='replace')
            self._fill(deadline_at, timeout_error)

    def read_rest(self, deadline_at=None, timeout_error=None):
        while not self.eof:
            self._fill(deadline_at, timeout_error)
        rest = bytes(self.buffer)
        self.buffer.clear()
        return rest.decode(errors='replace')


def wait_process(process, deadline_at=None, timeout_error=None):
    wait = remaining(deadline_at, timeout_error)
    try:
        return process.wait(timeout=wait)
    except subprocess.TimeoutExpired:
        raise timeout_error()


def descendant_pids(pid):
    children = {}
    for entry in Path('/proc').iterdir():
        if not entry.name.isdigit():
            continue
        try:
            stat = (entry / 'stat').read_text()
            parent = int(stat[stat.rindex(')') + 2:].split()[1])
        except (OSError, ValueError, IndexError):
            continue
        children.setdefault(parent, []).append(int(entry.name))
    found = []
    pending = list(children.get(pid, ()))
    while pending:
        child = pending.pop()
        found.append(child)
        pending.extend(children.get(child, ()))
    return found


def kill_process_group(process, killed_groups=None):
    groups = {process.pid}
    for pid in descendant_pids(process.pid):
        try:
            groups.add(os.getpgid(pid))
        except ProcessLookupError:
            pass
    for group in groups:
        try:
            os.killpg(group, signal.SIGKILL)
        except (ProcessLookupError, PermissionError):
            pass
    if killed_groups is not None:
        killed_groups.extend(sorted(groups))
    try:
        return process.wait(timeout=5)
    except subprocess.TimeoutExpired:
        return None


def counter_command(controls, action, deadline_at=None, timeout_error=None):
    control, ack = controls
    os.write(control, (action + '\n').encode())
    wait = 30 if deadline_at is None else remaining(deadline_at, timeout_error)
    if not select.select([ack], [], [], wait)[0]:
        if timeout_error is not None:
            raise timeout_error()
        raise RuntimeError('perf control did not acknowledge ' + action)
    if not os.read(ack, 4096).startswith(b'ack'):
        raise RuntimeError('perf control did not acknowledge ' + action)


def resident(pid):
    status = Path('/proc', str(pid), 'status').read_text()
    return {name: int(re.search('^' + name + r':\s+(\d+)', status, re.M)[1])
            for name in ['VmRSS', 'VmHWM']}


def measure(argv, directory, env, tag, expected, recording=False, host_directory=None,
            events="instructions:u", before_phase=None, unshielded=False, deadline_s=None, phase=None,
            *, canary=False):
    work = directory / tag
    work.mkdir()
    host = host_directory or directory / 'host'
    host.mkdir(exist_ok=True)
    use_perf = recording or events is not None
    paths = [host / 'gate']
    if use_perf:
        paths.extend([work / 'control', work / 'ack'])
    for path in paths:
        path.unlink(missing_ok=True)
        os.mkfifo(path)
    gate = os.open(host / 'gate', os.O_RDWR)
    controls = [os.open(path, os.O_RDWR | os.O_NONBLOCK) for path in paths[1:]]
    perf = work / ('perf.data' if recording else 'perf.csv' if canary else 'perf.tsv')
    if not canary:
        wait_load()
    ready = ''
    done = ''
    remainder = ''
    match = None
    start_resident = None
    peak = None
    code = None
    timed_out = None
    killed_groups = []
    with (work / 'stderr').open('w') as err:
        command_line = [] if canary else [ROOT / 'tools/capped']
        if not canary and not unshielded:
            command_line += ['taskset', '-c', '16']
        if use_perf:
            mode = (['record', '-e', 'instructions:u', '-c', '100000' if 'insert' in tag else '10000',
                     '--call-graph', 'fp'] if recording else ['stat', '-x', '\t', '-e', events])
            if canary:
                mode = ['stat', '--no-big-num', '--no-scale', '-x,', '-e', events]
            command_line += ['perf', *mode, '-D', '-1',
                             '--control=fifo:' + str(work / 'control') + ',' + str(work / 'ack'),
                             '-o', perf, '--']
        command_line += [sys.executable, Path(__file__).resolve(), '--exec-child', work / 'pid', *argv]
        if canary:
            (work / 'argv.json').write_text(json.dumps(list(map(str, command_line))) + '\n')
        started = time.monotonic()
        deadline_at = None if deadline_s is None else started + deadline_s
        phase_name = phase or tag

        def timeout_error():
            return PhaseTimeout(phase_name, deadline_s, started)

        process = subprocess.Popen(list(map(str, command_line)), env=env, stdout=subprocess.PIPE,
                                   stderr=err, cwd=host.resolve() if canary else None, start_new_session=True)
        reader = OutputReader(process.stdout)
        try:
            ready = reader.readline(deadline_at, timeout_error)
            if ready != 'READY\n':
                raise RuntimeError('target did not become ready: ' + ready + (work / 'stderr').read_text())
            pid = int((work / 'pid').read_text())
            if before_phase is not None:
                before_phase()
            if use_perf:
                # Setup may finish at the end of capped's 100 ms CPU quota period.
                # Both periods pass while the target is gated and counters are off.
                if not canary:
                    time.sleep(0.2)
                start_resident = resident(pid)
                Path('/proc', str(pid), 'clear_refs').write_text('5\n')
                counter_command(controls, 'enable', deadline_at, timeout_error)
            os.write(gate, b's')
            done = reader.readline(deadline_at, timeout_error)
            match = re.fullmatch(r'DONE (\d+) (\d+)\n', done)
            if match:
                if use_perf:
                    counter_command(controls, 'disable', deadline_at, timeout_error)
                    peak = resident(pid)
                os.write(gate, b'f')
            remainder = reader.read_rest(deadline_at, timeout_error)
            code = wait_process(process, deadline_at, timeout_error)
        except PhaseTimeout as error:
            timed_out = error
            killed_groups = []
            code = kill_process_group(process, killed_groups)
        except BaseException:
            kill_process_group(process)
            raise
    os.close(gate)
    for fd in controls:
        os.close(fd)
    (work / 'stdout').write_text(ready + done + remainder)
    raw = perf.read_text() if not recording and perf.exists() else ''
    counts = {}
    active = {}
    for line in raw.splitlines():
        cols = line.split(',' if canary else '\t')
        if len(cols) > 2 and cols[0].replace(',', '').isdigit():
            if canary and cols[2] in counts:
                counts[cols[2]] = None
                continue
            counts[cols[2]] = int(cols[0].replace(',', ''))
            if len(cols) > 4 and cols[4]:
                active[cols[2]] = float(cols[4])
    event = events if canary else 'instructions:u'
    instructions = counts.get(event)
    if canary and (not instructions or active.get(event) != 100 or set(counts) != {event}):
        instructions = None
    phase_verified = code == 0 and match is not None and (expected is None or int(match[1]) == expected)
    ok = phase_verified and (not use_perf or recording or instructions is not None)
    row = dict(tag=tag, exit=code, complete=ok, instructions=instructions, counts=counts,
               instruction_active_percent=active.get(event),
               active=active,
               done_result=int(match[1]) if match else None,
               wall_ns=int(match[2]) if match and use_perf else None,
               resident_before_kib=start_resident['VmRSS'] if start_resident else None,
               peak_rss_kib=peak['VmHWM'] if peak else None,
               censored=None if ok else (work / 'stderr').read_text()[-1000:])
    if timed_out is not None:
        row.update(timeout_fields(timed_out), process_groups=killed_groups)
    if recording and ok:
        result = subprocess.run(['perf', 'report', '--stdio', '--no-children', '-i', str(perf),
                                 '--sort', 'dso,symbol', '--call-graph', 'none', '--percent-limit', '0.5'], capture_output=True, text=True)
        (work / 'profile.txt').write_text(result.stdout + result.stderr)
    (work / 'row.json').write_text(json.dumps(row, indent=2) + '\n')
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, default=os.getenv('HIRSEL_BIN'), required=not os.getenv('HIRSEL_BIN'))
    parser.add_argument('--runtime', type=Path, help='matching Direct target shell')
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--twins', type=Path, help='prebuilt controls under rust-{dev,release}/omap')
    parser.add_argument('--binary-dir', type=Path, help='measure existing frozen executables without rebuilding')
    parser.add_argument('--only-implementation', action='append', choices=['hirsel', 'btree', 'im', 'im-unique', 'arc-rewrap', 'arc-unique'])
    parser.add_argument('--samples', type=int, choices=range(1, 6), default=1)
    parser.add_argument('--prepare', action='store_true')
    parser.add_argument('--measure', action='store_true')
    parser.add_argument('--check-refusal', action='store_true')
    parser.add_argument('--profile', action='store_true')
    parser.add_argument('--events', default='instructions:u', help='perf stat event list')
    parser.add_argument('--only-profile', choices=['dev', 'release'])
    parser.add_argument('--only-workload', action='append', choices=list(EXPECTED))
    args = parser.parse_args()
    directory = args.out.resolve()
    directory.mkdir(parents=True, exist_ok=True)
    env = os.environ | dict(HIRSEL_MEMORY_LIMIT='2G', HIRSEL_JOBS='1')
    compiler = args.compiler.resolve()
    runtime = args.runtime.resolve() if args.runtime else None
    controls = not args.only_implementation or set(args.only_implementation) != {'hirsel'}
    if args.prepare and controls and not args.twins:
        parser.error('supply --twins or select --only-implementation hirsel')
    if args.check_refusal:
        refusal(compiler, directory, env)
    if args.prepare:
        (directory / 'host').mkdir(exist_ok=True)
        for profile in ('dev', 'release'):
            if args.only_profile and args.only_profile != profile:
                continue
            if not args.only_implementation or 'hirsel' in args.only_implementation:
                prepare_hirsel(compiler, runtime, directory, profile, env,
                               grant=directory / 'host', launcher=[ROOT / 'tools/capped'])
            if controls:
                relative = Path('rust-' + profile) / 'omap'
                (directory / relative.parent).mkdir(exist_ok=True)
                shutil.copy2(args.twins / relative, directory / relative)
    if args.measure or args.profile:
        binaries = args.binary_dir.resolve() if args.binary_dir else directory
        rows = []
        with open('/tmp/core-llvm-905-measure.lock', 'a') as core_lock, open('/tmp/hirsel-langarena-measure.lock', 'a') as shared_lock:
            fcntl.flock(core_lock, fcntl.LOCK_EX)
            fcntl.flock(shared_lock, fcntl.LOCK_EX)
            for profile in ([args.only_profile] if args.only_profile else ['dev', 'release']):
                for workload, expected in EXPECTED.items():
                    if args.only_workload and workload not in args.only_workload:
                        continue
                    programs = [('hirsel', [binaries / ('hirsel-' + profile), workload]),
                                ('btree', [binaries / ('rust-' + profile) / 'omap', 'btree', workload, binaries / 'host/gate']),
                                ('im', [binaries / ('rust-' + profile) / 'omap', 'im', workload, binaries / 'host/gate'])]
                    if workload == 'unwrap':
                        programs = [programs[0], *[(name, [binaries / ('rust-' + profile) / 'omap', name, workload, binaries / 'host/gate']) for name in ['arc-rewrap', 'arc-unique']]]
                    if workload == 'insert':
                        programs.append(('im-unique', [binaries / ('rust-' + profile) / 'omap', 'im-unique', workload, binaries / 'host/gate']))
                    for implementation, argv in programs:
                        if args.only_implementation and implementation not in args.only_implementation:
                            continue
                        for sample in range(args.samples):
                            row = measure(argv, directory, env, ('profile-' if args.profile else '') + profile + '-' + workload + '-' + implementation + ('-' + str(sample) if args.samples > 1 else ''), expected, args.profile, binaries / 'host', args.events)
                            rows.append(row)
                            (directory / ('profile-rows.json' if args.profile else 'rows.json')).write_text(json.dumps(rows, indent=2) + '\n')
                            print(json.dumps(row), flush=True)
    return 0


if __name__ == '__main__':
    if sys.argv[1:2] == ['--exec-child']:
        Path(sys.argv[2]).write_text(str(os.getpid()))
        os.execv(sys.argv[3], sys.argv[3:])
    raise SystemExit(main())
