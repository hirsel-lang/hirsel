#!/usr/bin/env python3
"""One native client and two independent Hub launchers in four Linux network namespaces.

two_hub.py run OUT [--timeout S] [--memory 2G]
two_hub.py selftest OUT
two_hub.py selftest OUT --case native --native-probe EXE

`run` drives the receipt's section 6 and P3 session through the owner hooks
in observers.py and writes OUT/records.jsonl and OUT/summary.json. It reports
OPEN for every observation whose owner hook is still a stub. The native
selftest uses synthetic Wire peers. The default selftest
builds the same namespaces with no Hirsel workload: once on the success path,
once killed by SIGTERM with processes live. It checks that the switch
counters see the traffic and that cleanup leaves no namespace, process or host
link behind. Both re-run themselves under tools/capped. Exit 0 PASS, 1 FAIL,
2 harness or cleanup failure, 3 OPEN.
"""
import argparse
from contextlib import ExitStack
import json
import os
from pathlib import Path
import secrets
import signal
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import observers
from holder import check_work
from run import (ROOT, Interrupted, host_links, namespaces, on_signals, own_descendants, port_counters,
                 preflight, residue, stop, unprivileged)

HOSTS = ['hub-a', 'hub-b', 'client']
PHASES = ['launch', 'session', 'work', 'withdraw', 'settle', 'sibling', 'reconnect_before', 'restart',
          'reconnect_after', 'collect']
OBSERVATIONS = ['packet_path', 'effects', 'live_withdrawal', 'delayed_delivery_after_withdrawal',
                'surviving_sibling', 'reconnect_refused', 'pre_withdrawal_once', 'receipt_identity']


class Fixture:
    """Namespaces, unprivileged processes and the record stream of one run."""

    def __init__(self, stack, out, timeout, memory, prefix, launched):
        self.stack, self.out, self.timeout, self.memory = stack, out, timeout, memory
        self.prefix, self.launched = prefix, launched
        self.start = time.monotonic_ns()
        self.procs, self.records = {}, []
        self.stream = stack.enter_context(open(out / 'records.jsonl', 'w'))
        placed = namespaces(stack, self.prefix, HOSTS)
        # Registered before any spawn, so it runs after every stop and before the namespaces go.
        stack.callback(self.occupants, [ns for ns, _, _ in placed.values()] + [prefix + '-sw'])
        self.hosts = {h: dict(ns=ns, address=a, port=p) for h, (ns, a, p) in placed.items()}
        self.run = out / 'run'
        for host in HOSTS:
            (self.run / host).mkdir(parents=True, exist_ok=True, mode=0o700)
        for host, place in self.hosts.items():
            routes = json.loads(subprocess.run(['sudo', '-n', 'ip', '-n', place['ns'], '-j', 'route', 'show'],
                                               capture_output=True, text=True, check=True).stdout)
            if any(r['dst'] == 'default' for r in routes):
                raise RuntimeError(f'{host} has a default route')
        self.before = port_counters(self.prefix)

    def occupants(self, names):
        for ns in names:
            pids = subprocess.run(['sudo', '-n', 'ip', 'netns', 'pids', ns], capture_output=True, text=True,
                                  check=True).stdout.split()
            self.launched.extend(int(pid) for pid in pids)

    def log(self, host):
        return self.run / host / 'output.log'

    def record(self, phase, source, **fields):
        entry = dict(seq=len(self.records), t_ns=time.monotonic_ns() - self.start, phase=phase, source=source,
                     **fields)
        self.records.append(entry)
        self.stream.write(json.dumps(entry) + '\n')
        self.stream.flush()
        return entry

    def spawn(self, host, argv, *, phased=False):
        with ExitStack() as launch:
            output = subprocess.PIPE if phased else launch.enter_context(open(self.log(host), 'a'))
            proc = subprocess.Popen(unprivileged(self.hosts[host]['ns'], argv, self.timeout, self.memory),
                                    cwd=self.run / host, stdin=subprocess.PIPE if phased else subprocess.DEVNULL,
                                    stdout=output, stderr=subprocess.STDOUT)
        self.launched.append(proc.pid)
        self.stack.callback(stop, proc)
        time.sleep(0.05)
        self.launched.extend(own_descendants(proc.pid))
        self.procs[host] = proc
        return proc

    def exec(self, host, argv, timeout):
        """One bounded unprivileged command in host's namespace."""
        return subprocess.run(unprivileged(self.hosts[host]['ns'], argv, timeout, self.memory),
                              cwd=self.run / host, capture_output=True, text=True)

    def counters(self, phase):
        after = port_counters(self.prefix)
        names = {place['port']: host for host, place in self.hosts.items()}
        for port, now in sorted(after.items()):
            delta = {k: now[k] - self.before[port][k] for k in now}
            self.record(phase, 'harness', observation='packet_path', kind='counter', outcome=None, attempt=None,
                        grant=None, host=names[port], detail=dict(port=port, **delta))


def observe(fixture, phase):
    for source, hook in observers.OBSERVERS:
        if getattr(hook, 'stub', None):
            fixture.record(phase, source, observation=None, kind='open', outcome='open', attempt=None,
                           grant=None, host=None, detail=dict(hook=hook.__name__))
            continue
        for entry in hook(fixture, phase) or []:
            fixture.record(phase, source, **entry)


def evaluate(records):
    """PASS, FAIL or OPEN per observation. A stub hook or a missing record is OPEN, never PASS."""
    missing = {o: set() for o in OBSERVATIONS}
    for hook in (observers.hub_argv, observers.client_argv, *(h for _, h in observers.OBSERVERS)):
        if getattr(hook, 'stub', None):
            for name in hook.stub['observations']:
                missing[name].add(hook.stub['source'])
    for r in records:
        if r['kind'] == 'open' and r['observation'] is not None:
            missing[r['observation']].add(r['source'])
    by = {o: [r for r in records if r['observation'] == o and r['kind'] != 'open'] for o in OBSERVATIONS}
    result = {}

    def verdict(o, ok, why, *, failed=False):
        if missing[o] and not failed:
            result[o] = dict(status='OPEN', why='missing evidence', sources=sorted(missing[o]))
        else:
            result[o] = dict(status='PASS' if ok and not failed else 'FAIL', why=why)

    answers = [r for r in records if r['kind'] == 'decision' and r['attempt']]
    refused = {r['attempt'] for r in answers if r['outcome'] in ('refused', 'no_effect')}
    deliveries = [r for r in records if r['kind'] == 'delivery']
    withdrawn = [r for r in by['live_withdrawal'] if r['detail'].get('confirmed') and r['detail'].get('session_open')]
    point = withdrawn[0]['seq'] if withdrawn else None
    grant = withdrawn[0]['grant'] if withdrawn else None
    early = {d['attempt'] for d in answers if d['outcome'] == 'accepted' and point is not None and d['seq'] < point}
    counters = [r for r in by['packet_path'] if r['kind'] == 'counter']
    routed = [r for r in by['packet_path'] if r['source'] == observers.NETWORK]
    carried = {r['detail']['port'] for r in counters if r['detail']['tx_packets'] or r['detail']['rx_packets']}
    declared = {p for r in routed for p in r['detail'].get('route', {}).get('ports', [])}
    verdict('packet_path', routed and carried and carried <= declared,
            f'ports carrying traffic {sorted(carried)}, route ports {sorted(declared)}',
            failed=bool(routed and carried - declared))
    disagreements, incomplete = check_work(records)
    missing['effects'].update(incomplete)
    verdict('effects', any(r['kind'] == 'delivery' for r in by['effects']),
            f'work disagreements {sorted(disagreements)}', failed=bool(disagreements))
    verdict('live_withdrawal', bool(withdrawn), 'withdrawal confirmed while the session was open',
            failed=any(r['detail'].get('confirmed') and not r['detail'].get('session_open')
                       for r in by['live_withdrawal']))
    late = [r['seq'] for r in deliveries if r['grant'] == grant and point is not None and r['seq'] > point
            and r['attempt'] not in early]
    refused_then = [r['seq'] for r in deliveries if r['attempt'] in refused]
    verdict('delayed_delivery_after_withdrawal', point is not None and not late and not refused_then,
            f'late deliveries {late}, deliveries after refusal {refused_then}', failed=bool(late or refused_then))
    siblings = [r for r in by['surviving_sibling'] if r['kind'] == 'delivery']
    verdict('surviving_sibling', any(point is not None and r['seq'] > point for r in siblings),
            'sibling grant delivered after the withdrawal',
            failed=any(r['grant'] == grant or r['detail'].get('sibling') != r['grant'] for r in siblings))
    reconnects = [r for r in by['reconnect_refused'] if r['kind'] == 'decision']
    verdict('reconnect_refused', {False, True} <= {r['detail'].get('after_restart') for r in reconnects
                                                   if r['outcome'] == 'refused'},
            'refused before and after restart', failed=any(r['outcome'] == 'accepted' for r in reconnects))
    counts = {a: sum(1 for r in deliveries if r['attempt'] == a) for a in early}
    verdict('pre_withdrawal_once', bool(counts) and set(counts.values()) == {1}, f'deliveries per attempt {counts}',
            failed=any(count > 1 for count in counts.values()))
    identities = {(r['detail'].get('receipt'), r['detail'].get('kit')) for r in by['receipt_identity']}
    sources = {r['source'] for r in by['receipt_identity']}
    invalid = any(not isinstance(field, str) or not field for pair in identities for field in pair)
    verdict('receipt_identity', len(identities) == 1 and {observers.SR, observers.COMPILER} <= sources,
            f'identities {sorted(map(str, identities))}', failed=invalid or len(identities) > 1)
    return result


def client_phase(fixture, phase):
    """Advance the bounded client before the Store snapshot. A barrier carries no evidence."""
    proc = fixture.procs['client']
    proc.stdin.write(f'{phase}\n'.encode())
    proc.stdin.flush()
    with fixture.log('client').open('ab', buffering=0) as log:
        for line in proc.stdout:
            log.write(line)
            if line.startswith(b'client-ready '):
                if line != f'client-ready {phase}\n'.encode():
                    raise RuntimeError(f'unexpected client barrier during {phase}')
                break
        else:
            raise RuntimeError(f'client exited before completing {phase}')
        if phase == 'reconnect_after':
            proc.stdin.close()
            for line in proc.stdout:
                log.write(line)
            if proc.wait():
                raise RuntimeError('client failed after reconnect')


def session(fixture):
    hub = {h: observers.hub_argv(fixture, h) for h in ('hub-a', 'hub-b')}
    client = observers.client_argv(fixture)
    for phase in PHASES:
        if phase == 'launch' and all(hub.values()) and client:
            for h, argv in hub.items():
                fixture.spawn(h, argv)
            observers.wake_holder(fixture)
            fixture.spawn('client', client, phased=True)
        if client and phase in ('session', 'work', 'sibling', 'reconnect_before', 'reconnect_after'):
            client_phase(fixture, phase)
        if phase == 'restart' and hub['hub-a']:
            fixture.record(phase, 'harness', observation=None, kind='process', outcome='stopped', attempt=None,
                           grant=None, host='hub-a', detail=dict(exit=stop(fixture.procs['hub-a'])))
            fixture.spawn('hub-a', hub['hub-a'])
            observers.wake_holder(fixture)
        observe(fixture, phase)
    fixture.counters('collect')


def probe(fixture):
    """No-Hirsel traffic: each hub echoes one UDP datagram from the client."""
    echo = ('import socket,sys;s=socket.socket(type=socket.SOCK_DGRAM);s.bind((sys.argv[1],7339));'
            'd,a=s.recvfrom(64);s.sendto(d,a)')
    for h in ('hub-a', 'hub-b'):
        fixture.spawn(h, [sys.executable, '-I', '-c', echo, fixture.hosts[h]['address']])
    send = ('import socket,sys,time\ns=socket.socket(type=socket.SOCK_DGRAM);s.settimeout(0.2)\n'
            's.bind((sys.argv[1],0))\n'
            'for a in sys.argv[2:]:\n for _ in range(50):\n  try:\n   s.sendto(b"x",(a,7339));s.recvfrom(64);break\n'
            '  except OSError:\n   time.sleep(0.1)\n else:\n  sys.exit(a)')
    addresses = [fixture.hosts[h]['address'] for h in ('client', 'hub-a', 'hub-b')]
    done = fixture.exec('client', [sys.executable, '-I', '-c', send, *addresses], 10)
    if done.returncode:
        raise RuntimeError(f'probe failed: {done.stderr}')
    for h in ('hub-a', 'hub-b'):
        fixture.procs[h].wait(10)
    own = Path('/proc/self/cgroup').read_text()
    sleeper = fixture.spawn('client', ['sleep', '60'])
    for pid in [sleeper.pid, *own_descendants(sleeper.pid)]:
        if Path(f'/proc/{pid}/cgroup').read_text() != own:
            raise RuntimeError(f'pid {pid} left the capped cgroup')
    fixture.counters('collect')
    carried = {r['detail']['port'] for r in fixture.records if r['kind'] == 'counter' and r['detail']['tx_packets']}
    if carried != {'p0', 'p1', 'p2'}:
        raise RuntimeError(f'switch counters saw {sorted(carried)}')
    with tempfile.TemporaryDirectory(dir=fixture.out) as tmp:
        check_network(fixture, Path(tmp) / 'client.log')


def check_network(fixture, log):
    """Synthetic issuer log only. Never add these records to the namespace receipt."""
    ctx = argparse.Namespace(hosts=fixture.hosts, prefix=fixture.prefix, log=lambda host: log)
    scope = dict(context=3, path_id=0, leg_id=1, grant_epoch=4, purpose=5, transfer_id=6,
                 session_id=7, path_gen=1, conn_gen=8, reservation_id=9)

    def emit(tag, **data):
        with log.open('a') as out:
            print('client-network', json.dumps(dict(context=3, conn_gen=8, event=tag, data=data)), file=out)

    observers.network(ctx, 'launch')
    log.write_text('client-ready session\nclient-answer {}\n')
    if observers.network(ctx, 'collect')[0]['kind'] != 'open':
        raise AssertionError('client barrier or answer supplied a packet path')
    emit('Bound', local=dict(ip='10.77.0.3', port=50000))
    emit('Connected', local=dict(ip='10.77.0.3', port=50000))
    emit('SendResult', intent=11, admission=None)
    emit('WriteAdmitted', id=1, intent=12, scope=scope, bytes=300, boot_time=9)
    before = observers.network(ctx, 'work')
    if len(before) != 4 or any(r['observation'] for r in before):
        raise AssertionError(before)
    emit('ShutdownBegun', session_id=7, conn_gen=8, pending_admitted=1)
    emit('LegWrite', scope=scope, admission=1, leg=dict(ip='10.77.0.2', port=7339),
         attempted=300, written=100, datagrams=1, outcome='Partial')
    emit('SendResult', intent=12, admission=1)
    shutdown, write, result = observers.network(ctx, 'settle')
    detail = write['detail']
    if (shutdown['detail']['event'] != 'ShutdownBegun' or result['detail']['event'] != 'SendResult'
            or write['observation'] != 'packet_path' or detail['switch'] != fixture.prefix + '-sw'
            or detail['route'] != {'from': 'client', 'to': 'hub-b', 'ports': ['p2', 'p1']}
            or detail['actual_send'] != dict(port='p2', datagrams=1) or observers.network(ctx, 'collect')):
        raise AssertionError((shutdown, write, result))
    emit('WriteAdmitted', id=2, intent=13, scope=scope, bytes=1, boot_time=9)
    try:
        observers.network(ctx, 'collect')
    except ValueError as error:
        if 'write admission' not in str(error):
            raise
    else:
        raise AssertionError('admitted after shutdown')
    observers.network(ctx, 'launch')
    emit('Bound', local=dict(ip='10.77.0.3', port=50000))
    emit('WriteAdmitted', id=1, intent=1, scope=scope, bytes=1200, boot_time=9)
    emit('LegWrite', scope=scope, admission=1, leg=dict(ip='10.77.0.1', port=7339),
         attempted=1200, written=1200, datagrams=1, outcome='Complete')
    emit('SendResult', intent=1, admission=1)
    emit('ShutdownBegun', session_id=7, conn_gen=8, pending_admitted=0)
    if observers.network(ctx, 'collect')[-1]['kind'] != 'open':
        raise AssertionError('unauthenticated handshake established a session')
    observers.network(ctx, 'launch')
    emit('Bound', local=dict(ip='10.77.0.3', port=50000))
    emit('Connected', local=dict(ip='10.77.0.3', port=50001))
    try:
        observers.network(ctx, 'session')
    except ValueError as error:
        if 'changed endpoint' not in str(error):
            raise
    else:
        raise AssertionError('the endpoint changed sockets')
    observers.network(ctx, 'launch')
    emit('Bound', local=dict(ip='0.0.0.0', port=50000))
    try:
        observers.network(ctx, 'session')
    except ValueError as error:
        if 'isolated route' not in str(error):
            raise
    else:
        raise AssertionError('wildcard bind supplied an endpoint')


def native_probe(fixture, executable):
    """Network control only. The two listeners are synthetic Wire peers, not launchers."""
    peers = {host: fixture.spawn(host, [executable, host], phased=True) for host in HOSTS}
    client = peers['client']
    observers.network(fixture, 'launch')
    counts = {}
    for host in ('hub-a', 'hub-b'):
        # Exchange only fresh public IDs, directly between private pipes.
        peer = peers[host]
        for src, dst in ((peer, client), (client, peer)):
            pin = src.stdout.read(32)
            if len(pin) != 32:
                raise RuntimeError(f'missing endpoint ID for {host}')
            dst.stdin.write(pin)
            dst.stdin.flush()
        with fixture.log('client').open('ab') as log:
            for line in client.stdout:
                log.write(line)
                if line == f'client-ready {host}\n'.encode():
                    break
            else:
                raise RuntimeError(f'client did not complete {host}')
        if peer.wait() or peer.stdout.read():
            raise RuntimeError(f'{host} failed its Wire exchange')
        counts[host] = 0
        for record in observers.network(fixture, host):
            fixture.record(host, observers.NETWORK, **record)
            if record['observation'] == 'packet_path':
                detail = record['detail']
                if detail['route']['to'] != host or detail['data']['leg']['port'] != 7339:
                    raise AssertionError(detail)
                counts[host] += detail['actual_send']['datagrams']
    if client.wait() or client.stdout.read():
        raise RuntimeError('client did not exit cleanly')
    for record in observers.network(fixture, 'collect'):
        fixture.record('collect', observers.NETWORK, **record)
    fixture.counters('collect')
    verdict = evaluate(fixture.records)['packet_path']
    carried = {r['host'] for r in fixture.records if r['kind'] == 'counter'
               and r['detail']['rx_packets'] and r['detail']['tx_packets']}
    if (verdict['status'] != 'PASS' or carried != set(HOSTS) or not all(counts.values())
            or len(fixture._issuers) != 2 or not all(i.sent and i.connected and i.closed
                                                    for i in fixture._issuers.values())):
        raise AssertionError((verdict, carried, counts))
    return dict(verdict, datagrams=counts)


def fixture_run(out, timeout, memory, body):
    """Build the fixture, run body, clean up and verify the cleanup. Returns (body result, residue)."""
    out.mkdir(parents=True, exist_ok=True)
    links = host_links()
    prefix, launched = f'h{os.getpid()}-{secrets.token_hex(2)}', []
    result = error = None
    try:
        with ExitStack() as stack:
            result = body(Fixture(stack, out, timeout, memory, prefix, launched))
    except (Exception, Interrupted) as failure:
        error = failure
    return result, error, prefix, residue(prefix, launched, links)


def run(args):
    def body(fixture):
        session(fixture)
        return evaluate(fixture.records)
    result, error, prefix, left = fixture_run(args.out, args.timeout, args.memory, body)
    clean = not any(left.values())
    observations = result or {}
    statuses = {o['status'] for o in observations.values()}
    verdict = ('ERROR' if error or not clean else 'FAIL' if 'FAIL' in statuses
               else 'OPEN' if 'OPEN' in statuses else 'PASS')
    summary = dict(prefix=prefix, verdict=verdict, error=repr(error) if error else None,
                   observations=observations, cleanup=left)
    (args.out / 'summary.json').write_text(json.dumps(summary, indent=1))
    print(json.dumps(summary))
    return {'PASS': 0, 'FAIL': 1, 'ERROR': 2, 'OPEN': 3}[verdict]


def check_open_receipt():
    records = [dict(observation='receipt_identity', source=source, kind='identity', outcome=None,
                    detail=dict(receipt='reviewed', kit='sealed')) for source in (observers.COMPILER, observers.SR)]
    records.append(dict(observation='receipt_identity', source=observers.SR, kind='open',
                        outcome='open', detail={}))
    result = evaluate(records)['receipt_identity']
    if result['status'] != 'OPEN' or observers.SR not in result['sources']:
        raise AssertionError(result)


def selftest(args):
    check_open_receipt()
    if args.case == 'native':
        path, error, prefix, left = fixture_run(
            args.out / 'native', 20, '512M', lambda fixture: native_probe(fixture, args.native_probe.resolve()))
        print(json.dumps(dict(case='native', prefix=prefix, packet_path=path,
                              error=repr(error) if error else None, residue=left)))
        return 0 if path and not error and not any(left.values()) else 2
    if args.case == 'success':
        _, error, prefix, left = fixture_run(args.out / 'success', 20, '256M', probe)
        print(json.dumps(dict(case='success', prefix=prefix, error=repr(error) if error else None, residue=left)))
        return 0 if prefix and not error and not any(left.values()) else 2
    if args.case == 'signal':
        def body(fixture):
            fixture.spawn('hub-a', ['sleep', '60'])
            fixture.spawn('client', ['sleep', '60'])
            print(json.dumps(dict(prefix=fixture.prefix)), flush=True)
            time.sleep(60)
        _, error, prefix, left = fixture_run(args.out / 'signal', 120, '256M', body)
        print(json.dumps(dict(case='signal', prefix=prefix, error=repr(error), residue=left)), flush=True)
        return 0 if isinstance(error, Interrupted) and not any(left.values()) else 2
    # Injected failure: a separate harness process is killed by SIGTERM with workloads live.
    child = subprocess.Popen([sys.executable, __file__, 'selftest', str(args.out), '--case', 'signal'],
                             stdout=subprocess.PIPE, text=True)
    first = json.loads(child.stdout.readline())
    os.kill(child.pid, signal.SIGTERM)
    lines = child.stdout.read().strip().splitlines()
    report = json.loads(lines[-1]) if lines else dict(prefix=None, error='harness died before cleanup')
    code = child.wait(60)
    leftover = [line.split()[0] for line in subprocess.run(['sudo', '-n', 'ip', 'netns', 'list'],
                                                           capture_output=True, text=True, check=True).stdout.splitlines()
                if line.startswith(first['prefix'] + '-')]
    ok = code == 0 and report['prefix'] == first['prefix'] and not leftover
    print(json.dumps(dict(report, case='injected-sigterm', exit=code, netns_after=leftover)))
    if not ok:
        return 2
    return selftest(argparse.Namespace(out=args.out, case='success'))


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    modes = parser.add_subparsers(dest='mode', required=True)
    r = modes.add_parser('run')
    r.add_argument('out', type=Path)
    r.add_argument('--timeout', type=int, default=300)
    r.add_argument('--memory', default='2G')
    s = modes.add_parser('selftest')
    s.add_argument('out', type=Path)
    s.add_argument('--case', choices=['all', 'success', 'signal', 'native'], default='all')
    s.add_argument('--native-probe', type=Path)
    args = parser.parse_args()
    if args.mode == 'selftest' and (args.case == 'native') != bool(args.native_probe):
        parser.error('--case native and --native-probe must be supplied together')
    args.out = args.out.resolve()
    if 'HIRSEL_CAPPED_SLOT' not in os.environ:
        env = dict(os.environ, HIRSEL_MEMORY_LIMIT=os.environ.get('HIRSEL_MEMORY_LIMIT', '8G'))
        os.execve(sys.executable, [sys.executable, str(ROOT / 'tools/capped'), sys.executable, *sys.argv], env)
    preflight()
    on_signals()
    sys.exit(run(args) if args.mode == 'run' else selftest(args))


if __name__ == '__main__':
    main()
