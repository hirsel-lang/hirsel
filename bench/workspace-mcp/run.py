"""Measure registered, credentialed MCP diagnostics on generated package bytes."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
import threading
import time

HERE = Path(__file__).resolve().parent
TOOLCHAIN = ', '.join(f'("{p}", Toolchain(package: "{p}", major: 1, authority: []))'
                      for p in ('std', 'runner', 'store'))


def number(n):
    return bytes([n]) if n < 128 else bytes([128 | (n & 127)]) + number(n >> 7)


def text(value):
    data = value.encode()
    return number(len(data)) + data


def package(i):
    # Canonical encoding 7, one module, default comptime envelope.
    name = f"fixture.test/pin{i}"
    bindings = (("runner", "std"), ("std", "store"), ("std",))[i % 3]
    source = ''.join(f'pub fn value{j}(x: u64) -> u64 {{ x + {i + j}u64 }}\n' for j in range(240))
    content = (bytes([7, 0, 6, 0]) + text(name) + bytes([1, 0, 0, 0]) + text("charge-v1")
               + b''.join(map(number, [1 << 24, 1 << 26, 4096, 1 << 25]))
               + number(len(bindings)) + b''.join(text(dep) + text(dep) + bytes([1, 0]) for dep in bindings)
               + number(1) + text('main.hirsel') + number(1) + text('main') + text(source)
               + bytes([0, 0]))
    domain = b'hirsel.library-root.v1'
    digest = hashlib.sha256(struct.pack('<Q', len(domain)) + domain
                            + struct.pack('<Q', len(content)) + content).hexdigest()
    return name, digest, content


def stage(root, test_error=False, pins=12):
    (root / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["service"])\n')
    (root / 'app.hirsel').write_text('''pub fn compose() -> app.App {
    let site = app.place("site", "service")
    app.new("bench", [
        app.host(site),
        app.limits(site, 536870912u64),
        app.place_assets(site, "files", "inputs"),
    ])
}
''')
    service = root / 'service'
    service.mkdir()
    shutil.copyfile(HERE / 'place.hirsel', service / 'main.hirsel')
    (service / 'hirsel.hcfg').write_text(f'''pkg_v1.Package(
        name: "local/service", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
        sources: [("main.hirsel", "main")], dependencies: [{TOOLCHAIN}],
        program: Some(Program(grants: Some([Dir("."), Clock, Random, Tasks, ReadOnlyDir("files"), Compiler]))),
        build: Some(Build(root_limit: Some(536870912))),
        place: Some(Place(n_place: Some(1048576))),
    )''')
    files = root / 'inputs'
    (files / 'packages').mkdir(parents=True)
    (files / 'pins').write_bytes(bytes(range(pins)))
    deps = [TOOLCHAIN]
    for i in range(pins):
        name, digest, content = package(i)
        (files / 'packages' / digest).write_bytes(content)
        (files / f'pin{i}').write_text(digest)
        deps.append(f'("pin{i}", Published(package: "{name}", major: 1, '
                    f'root: "sha256:{digest}", locator: Store, authority: []))')
    for member in ('control', 'first', 'second', 'third'):
        directory = files / member
        directory.mkdir()
        dependencies = TOOLCHAIN if member == 'control' else ', '.join(deps)
        (directory / 'hirsel.hcfg').write_text(f'''pkg_v1.Package(
            name: "local/{member}", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
            sources: [("main.hirsel", "main")], dependencies: [{dependencies}],
            tests: Some(Tests(sources: [("test.hirsel", "main")], root_limit: None, grants: [], runs: [])),
        )''')
        body = '1u64' if member == 'control' else ' + '.join(f'pin{i}.main.value0(1u64)' for i in range(pins))
        (directory / 'main.hirsel').write_text(f'pub fn sample() -> u64 {{ {body} }}\n')
        test = 'fn verify() -> u64 { sample() }\n'
        if test_error and member == 'first':
            test = 'fn broken() -> u64 { false }'
        (directory / 'test.hirsel').write_text(test)


def cpu_ns(pid):
    # Linux MAKE_PROCESS_CPUCLOCK(pid, CPUCLOCK_SCHED), including all threads.
    return time.clock_gettime_ns((~pid << 3) | 2)


def find_worker(proc):
    # Limit discovery to the launched dev process tree. Worker creation
    # can race the exit of a sibling task or an earlier helper.
    for children in (proc / 'task').glob('*/children'):
        try:
            pids = children.read_text().split()
        except (FileNotFoundError, ProcessLookupError):
            continue
        for pid in pids:
            child = Path('/proc') / pid
            try:
                if (child / 'comm').read_text().strip() == 'hirsel-worker':
                    return child
                found = find_worker(child)
                if found is not None:
                    return found
            except (FileNotFoundError, ProcessLookupError):
                continue
    return None


def monitor(dev, done, stats):
    worker = None
    while not done.is_set():
        try:
            if worker is None:
                worker = find_worker(Path(f'/proc/{dev}'))
            if worker is not None:
                for line in (worker / 'status').read_text().splitlines():
                    if line.startswith('VmHWM:'):
                        now = time.monotonic_ns()
                        stats.setdefault('first_ns', now)
                        stats['rss_kib'] = max(stats.get('rss_kib', 0), int(line.split()[1]))
                        stats['last_ns'] = now
                        break
        except (FileNotFoundError, ProcessLookupError):
            if stats:
                break
            worker = None
        done.wait(0.002)


def measure(cli, root, address, env, rounds, place, test_error, dev):
    pins = len((root / 'inputs' / 'pins').read_bytes())
    command = [cli, 'mcp', '--url', f'ws://{address}/hirsel', '--credential-env', 'BENCH_TOKEN',
               '--allow', 'main/diagnostics', '--set', 'cli.call_timeout_ms=10000']
    with subprocess.Popen(command, cwd=root, env=env | {'BENCH_TOKEN': b'workspace-bench'.hex()},
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE) as client:
        def send(method, params, seq=None):
            message = dict(jsonrpc='2.0', method=method, params=params)
            if seq is not None:
                message['id'] = seq
            client.stdin.write(json.dumps(message).encode() + b'\n')
            client.stdin.flush()
            if seq is not None:
                reply = json.loads(client.stdout.readline())
                assert reply.get('id') == seq and 'result' in reply, reply
                return reply['result']

        send('initialize', dict(protocolVersion='2025-06-18', capabilities={},
                                clientInfo=dict(name='bench', version='1')), 1)
        send('notifications/initialized', {})
        for seq, large in enumerate([False] + [True] * rounds, 2):
            stats = {}
            done = threading.Event()
            sampler = threading.Thread(target=monitor, args=(dev, done, stats))
            sampler.start()
            try:
                cpu = cpu_ns(client.pid)
                host = cpu_ns(place)
                wall = time.time_ns()
                start = time.monotonic_ns()
                result = send('tools/call', dict(name='main.diagnostics', arguments=dict(arg=large)), seq)
                end = time.monotonic_ns()
                cpu = cpu_ns(client.pid) - cpu
                host = cpu_ns(place) - host
            finally:
                done.set()
                sampler.join()
            fate = result['structuredContent']
            assert fate['tag'] == 'Returned', (fate, (end - start) / 1e6)
            sample = fate['value']
            members = sample['members']
            expected = {'first', 'second', 'third'} if large else {'control'}
            if large:
                expected.update('@' + (root / 'inputs' / f'pin{i}').read_text() for i in range(pins))
            assert len(members) == len(expected) and {m['directory'] for m in members} == expected
            for member in members:
                bad = test_error and member['directory'] == 'first'
                assert member['complete'] == (not bad), member
                errors = ['LANG-11 expected `u64`, found `bool`'] if bad else []
                assert member['messages'] == errors, member
            assert 'rss_kib' in stats, 'did not observe the workspace worker'
            assert stats['rss_kib'] < 512 * 1024, stats
            worker = (stats['last_ns'] - stats['first_ns']) / 1e6
            # The guest monotonic epoch is private. Align only the entry boundary
            # to wall time (1 ms resolution), keeping all durations monotonic.
            entry = start + int(sample['wall']) * 1_000_000 - wall
            marks = ('limited', 'acquired', 'opened', 'queried')
            times = [start, entry, *(entry + int(sample[k]) - int(sample['start']) for k in marks), end]
            assert times == sorted(times), times
            phases = dict(zip(('dispatch', 'limits', 'acquire', 'open', 'query', 'delivery'),
                              [(b - a) / 1e6 for a, b in zip(times, times[1:])]))
            digest = hashlib.sha256(json.dumps(members, sort_keys=True).encode()).hexdigest()
            print(json.dumps(dict(large=large, pins=pins if large else 0, start_ns=start, client_cpu_ms=cpu / 1e6,
                                  place_cpu_ms=host / 1e6, worker_sample_ms=worker,
                                  worker_peak_kib=stats['rss_kib'], total_ms=(end - start) / 1e6, phases_ms=phases,
                                  diagnostics_sha256=digest, revision=sample['revision'])), flush=True)
            assert end - start < 10_000_000_000
        client.stdin.close()
        assert client.wait(timeout=10) == 0


def run(prefix, root, rounds, test_error=False):
    cli = prefix / 'hirsel'
    env = os.environ | dict(XDG_CACHE_HOME=str(root / 'cache'), XDG_RUNTIME_DIR=str(root / 'run'),
                            XDG_DATA_HOME=str(root / 'data'))
    (root / 'run').mkdir(mode=0o700, exist_ok=True)
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))
        port = sock.getsockname()[1]
    command = [cli, 'dev', 'app.hirsel', '--json', '--backend', 'cranelift', '--no-reload',
               '--port', str(port), '--platform-host', prefix / 'libexec/hirsel/platform_main',
               '--set', 'host.registry.check.cpu_seconds=20', '--set', 'host.registry.check.wall_ms=20000',
               '--set', 'host.registry.check.memory_bytes=536870912']
    with subprocess.Popen(command, cwd=root, env=env, stdin=subprocess.DEVNULL,
                          stdout=subprocess.PIPE, text=True) as dev:
        try:
            for line in dev.stdout:
                event = json.loads(line)['payload']
                assert not event.get('error') and not event.get('cause') and event.get('state') != 'Failed', event
                if event.get('state') == 'Serving':
                    measure(cli, root, event['listen'], env, rounds, int(event['pid']), test_error, dev.pid)
                    break
            else:
                raise RuntimeError(f'dev exited early ({dev.wait()})')
        finally:
            if dev.poll() is None:
                subprocess.run([cli, 'dev', 'stop', root / 'service'], cwd=root, env=env,
                               stdout=subprocess.DEVNULL, check=True)
            dev.communicate()


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('the benchmark requires Python assertions')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('prefix', type=Path)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--pins', type=int, choices=(10, 12, 13), default=12)
    parser.add_argument('--test-error', action='store_true')
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error('--rounds must be positive')
    with tempfile.TemporaryDirectory() as work:
        stage(Path(work), args.test_error, args.pins)
        run(args.prefix.resolve(), Path(work), args.rounds, args.test_error)
