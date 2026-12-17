#!/usr/bin/env python3
"""One native client and two independent Hub launchers in four Linux network namespaces.

two_hub.py run OUT [--timeout S] [--memory 2G]
two_hub.py selftest OUT

`run` drives the receipt's section 6 and P3 session through the owner hooks
in observers.py and writes OUT/records.jsonl and OUT/summary.json. It reports
OPEN for every observation whose owner hook is still a stub. `selftest`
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
import time

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import observers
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

    def spawn(self, host, argv):
        output = open(self.log(host), 'a')
        proc = subprocess.Popen(unprivileged(self.hosts[host]['ns'], argv, self.timeout, self.memory),
                                cwd=self.run / host, stdin=subprocess.DEVNULL, stdout=output,
                                stderr=subprocess.STDOUT)
        output.close()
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
    stubs = {o for hook in (observers.hub_argv, observers.client_argv, *(h for _, h in observers.OBSERVERS))
             if getattr(hook, 'stub', None) for o in hook.stub['observations']}
    by = {o: [r for r in records if r['observation'] == o] for o in OBSERVATIONS}
    result = {}

    def verdict(o, ok, why):
        result[o] = dict(status='OPEN' if o in stubs else ('PASS' if ok else 'FAIL'),
                         why='owner hook not supplied' if o in stubs else why)

    decisions = {r['attempt']: r for r in records if r['kind'] == 'decision' and r['attempt']}
    deliveries = [r for r in records if r['kind'] == 'delivery']
    withdrawn = [r for r in by['live_withdrawal'] if r['detail'].get('confirmed') and r['detail'].get('session_open')]
    point = withdrawn[0]['seq'] if withdrawn else None
    grant = withdrawn[0]['grant'] if withdrawn else None
    early = {a for a, d in decisions.items() if d['outcome'] == 'accepted' and point is not None and d['seq'] < point}
    counters = [r for r in by['packet_path'] if r['kind'] == 'counter']
    routed = [r for r in by['packet_path'] if r['source'] == observers.NETWORK]
    carried = {r['detail']['port'] for r in counters if r['detail']['tx_packets'] or r['detail']['rx_packets']}
    declared = {p for r in routed for p in r['detail'].get('route', {}).get('ports', [])}
    verdict('packet_path', routed and carried and carried <= declared,
            f'ports carrying traffic {sorted(carried)}, route ports {sorted(declared)}')
    verdict('effects', any(r['kind'] == 'delivery' for r in by['effects']), 'holder effect delivered')
    verdict('live_withdrawal', bool(withdrawn), 'withdrawal confirmed while the session was open')
    late = [r['seq'] for r in deliveries if r['grant'] == grant and point is not None and r['seq'] > point
            and r['attempt'] not in early]
    refused_then = [r['seq'] for r in deliveries if decisions.get(r['attempt'], {}).get('outcome') in ('refused', 'no_effect')]
    verdict('delayed_delivery_after_withdrawal', point is not None and not late and not refused_then,
            f'late deliveries {late}, deliveries after refusal {refused_then}')
    verdict('surviving_sibling', any(r['kind'] == 'delivery' and r['grant'] != grant and point is not None
                                     and r['seq'] > point for r in by['surviving_sibling']),
            'sibling grant delivered after the withdrawal')
    reconnects = [r for r in by['reconnect_refused'] if r['kind'] == 'decision']
    verdict('reconnect_refused', {False, True} <= {r['detail'].get('after_restart') for r in reconnects
                                                   if r['outcome'] == 'refused'}
            and not any(r['outcome'] == 'accepted' for r in reconnects), 'refused before and after restart')
    counts = {a: sum(1 for r in deliveries if r['attempt'] == a) for a in early}
    verdict('pre_withdrawal_once', bool(counts) and set(counts.values()) == {1}, f'deliveries per attempt {counts}')
    identities = {(r['detail'].get('receipt'), r['detail'].get('kit')) for r in by['receipt_identity']}
    sources = {r['source'] for r in by['receipt_identity']}
    verdict('receipt_identity', len(identities) == 1 and {observers.SR, observers.COMPILER} <= sources,
            f'identities {sorted(map(str, identities))}')
    return result


def session(fixture):
    hub = {h: observers.hub_argv(fixture, h) for h in ('hub-a', 'hub-b')}
    client = observers.client_argv(fixture)
    for phase in PHASES:
        if phase == 'launch' and all(hub.values()) and client:
            for h, argv in hub.items():
                fixture.spawn(h, argv)
            fixture.spawn('client', client)
        if phase == 'restart' and hub['hub-a']:
            fixture.record(phase, 'harness', observation=None, kind='process', outcome='stopped', attempt=None,
                           grant=None, host='hub-a', detail=dict(exit=stop(fixture.procs['hub-a'])))
            fixture.spawn('hub-a', hub['hub-a'])
        observe(fixture, phase)
    fixture.counters('collect')


def probe(fixture):
    """No-Hirsel traffic: each hub echoes one UDP datagram from the client."""
    echo = ('import socket,sys;s=socket.socket(type=socket.SOCK_DGRAM);s.bind((sys.argv[1],7339));'
            'd,a=s.recvfrom(64);s.sendto(d,a)')
    for h in ('hub-a', 'hub-b'):
        fixture.spawn(h, [sys.executable, '-I', '-c', echo, fixture.hosts[h]['address']])
    send = ('import socket,sys,time\ns=socket.socket(type=socket.SOCK_DGRAM);s.settimeout(0.2)\n'
            'for a in sys.argv[1:]:\n for _ in range(50):\n  try:\n   s.sendto(b"x",(a,7339));s.recvfrom(64);break\n'
            '  except OSError:\n   time.sleep(0.1)\n else:\n  sys.exit(a)')
    done = fixture.exec('client', [sys.executable, '-I', '-c', send, fixture.hosts['hub-a']['address'],
                                   fixture.hosts['hub-b']['address']], 10)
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


def selftest(args):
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
    s.add_argument('--case', choices=['all', 'success', 'signal'], default='all')
    args = parser.parse_args()
    args.out = args.out.resolve()
    if 'HIRSEL_CAPPED_SLOT' not in os.environ:
        env = dict(os.environ, HIRSEL_MEMORY_LIMIT=os.environ.get('HIRSEL_MEMORY_LIMIT', '8G'))
        os.execve(sys.executable, [sys.executable, str(ROOT / 'tools/capped'), sys.executable, *sys.argv], env)
    preflight()
    on_signals()
    sys.exit(run(args) if args.mode == 'run' else selftest(args))


if __name__ == '__main__':
    main()
