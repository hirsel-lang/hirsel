"""Owner hooks for the two-Hub namespace harness (two_hub.py).

Each owner replaces the body of their hook and deletes its @stub decorator.
A hook that still has @stub makes every observation that depends on it OPEN.
Each hook returns records with the fields observation, kind, outcome, attempt,
grant, host and detail; the harness adds seq, t_ns, phase and source.
two_hub.evaluate defines how decisions and deliveries are judged.

Stage launch.json next to run/ with absolute kit and client paths, the pinned
group:holder@1 and collection effects. Stage tools/tests/fixtures/fleet-holder
with deploy.listen=127.0.0.1:8081 in run/hub-a/state before launch. Both Hubs
reuse run/HOST/state. Stage the synthetic CA in run/client/roots.pem. The routes
object selects primary and sibling, each with a hub and TLS name. See
tools/tests/fixtures/fleet-client for the native executable and build record.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import sys

NETWORK, RUNTIME, SR, COMPILER = 'network-4777e', 'runtime-9850', 'sr-30947h', 'compiler'
HUBS = ('hub-a', 'hub-b')
HTTPS_PORT = 8443
ACTIVATE = Path(__file__).resolve().parents[4] / 'crates/hirsel-cli-launcher/src/launcher/fixtures/socket_activation.py'


def stub(source, observations):
    """Mark a hook as not yet supplied by its owner: the harness reports the observations OPEN."""
    def mark(hook):
        hook.stub = dict(source=source, observations=observations)
        return hook
    return mark


def _launch_inputs(ctx):
    """Resolve all three processes together so a partial fixture cannot restart an absent Hub."""
    from holder import kit_identity

    manifest = ctx.run.parent / 'launch.json'
    if not manifest.exists():
        return None
    inputs = json.loads(manifest.read_bytes())
    if not all(inputs.get(name) for name in ('kit', 'client', 'group', 'collection')):
        return None
    kit, client = Path(inputs['kit']), Path(inputs['client'])
    if not kit.is_absolute() or not client.is_absolute():
        raise ValueError('kit and native client paths must be absolute')
    if inputs['group'] != 'group:holder@1' or inputs['collection'] != 'effects':
        raise ValueError('expected a pinned holder group and effect collection')
    states = {hub: ctx.run / hub / 'state' for hub in HUBS}
    holder = states['hub-a'] / 'groups/holder'
    if not holder.is_dir() or not all(state.is_dir() for state in states.values()):
        return None
    if any(path.resolve() != path for path in (*states.values(), holder)):
        raise ValueError('Hub state must be private to its run directory')
    for path in (kit / 'hirsel', client):
        if not path.is_file() or not os.access(path, os.X_OK):
            raise ValueError(f'missing executable: {path}')
    inventory = kit_identity(kit)
    roots = ctx.run / 'client/roots.pem'
    build = client.with_suffix('.json')
    if not inputs.get('routes') or not roots.is_file() or not build.is_file():
        return None
    with client.open('rb') as binary:
        digest = hashlib.file_digest(binary, 'sha256').hexdigest()
    if json.loads(build.read_bytes()) != dict(kit=inventory, sha256=digest):
        raise ValueError('native client does not match the staged kit and executable')
    routes = []
    for role in ('primary', 'sibling'):
        route = inputs['routes'][role]
        hub, name = route['hub'], route['name']
        if hub not in HUBS or not re.fullmatch(r'[a-z0-9][a-z0-9.-]*', name):
            raise ValueError(f'invalid {role} route')
        routes.append((f"{ctx.hosts[hub]['address']}:{HTTPS_PORT}", name))
    if routes[0] == routes[1]:
        raise ValueError('primary and sibling must be distinct routes')
    ctx.holder_store = dict(kit=kit, state=states['hub-a'], group=inputs['group'], collection=inputs['collection'])
    return kit, [client, *routes[0], *routes[1]], states


def _launch(ctx):
    if not hasattr(ctx, '_runtime_launch'):
        ctx._runtime_launch = _launch_inputs(ctx)
        if ctx._runtime_launch is None:
            for name in ('packet_path', 'effects', 'live_withdrawal', 'delayed_delivery_after_withdrawal',
                         'surviving_sibling', 'reconnect_refused', 'pre_withdrawal_once', 'receipt_identity'):
                ctx.record('launch', RUNTIME, observation=name, kind='open', outcome='open',
                           attempt=None, grant=None, host=None, detail=dict(reason='missing launch inputs'))
    return ctx._runtime_launch


def hub_argv(ctx, hub):
    launch = _launch(ctx)
    if launch is None:
        return None
    kit, _, states = launch
    state, address = states[hub], ctx.hosts[hub]['address']
    return [sys.executable, '-I', ACTIVATE, address, '8080', str(HTTPS_PORT),
            kit / 'hirsel', 'dev', 'launcher', '--state', state,
            '--control', state / 'launcher.sock', '--operator-listen', state / 'operator.sock',
            '--set', f'host.fleet.listen={address}:7443', '--set', 'host.idle_ms=3600000']


def wake_holder(ctx):
    """Wait for the launched Place before client traffic or any post-restart observation."""
    binding = ctx.holder_store
    wake = ctx.exec('hub-a', [sys.executable, '-I', Path(__file__).with_name('wake_holder.py')], 45)
    if wake.returncode or not re.fullmatch(r'[0-9a-f]{64}', wake.stdout.strip()):
        raise RuntimeError(f'holder wake failed (exit {wake.returncode})')
    desk = ctx.exec('hub-a', [binding['kit'] / 'hirsel', 'store', 'inspect', binding['group'],
                              '--state', binding['state']], 10)
    match = re.match(r'store ([0-9a-f]{32}) head [0-9]+(?:\n|$)', desk.stdout)
    if desk.returncode or not match:
        raise RuntimeError(f'holder Store unavailable (exit {desk.returncode})')
    identity = wake.stdout.strip(), match[1]
    if getattr(ctx, '_holder_identity', identity) != identity:
        raise RuntimeError('holder release or Store changed across restart')
    ctx._holder_identity = identity


def client_argv(ctx):
    launch = _launch(ctx)
    if launch is None:
        return None
    _, argv, _ = launch
    return list(argv)


@stub(NETWORK, ['packet_path'])
def network(ctx, phase):
    """Route, switch and actual-send records (observation 'packet_path')."""
    return []


@stub(RUNTIME, ['live_withdrawal', 'delayed_delivery_after_withdrawal', 'surviving_sibling'])
def runtime(ctx, phase):
    """Grant records; in phase 'withdraw' withdraw the grant while the session is open and record it."""
    return []


def holder(ctx, phase):
    """Read terminal Hub answers and independently inspect committed holder effects."""
    from holder import observe
    return observe(ctx, phase)


@stub(COMPILER, ['receipt_identity'])
def compiler(ctx, phase):
    """Receipt identity of the kit the Hubs and client run (phase 'collect')."""
    return []


OBSERVERS = [(NETWORK, network), (RUNTIME, runtime), (SR, holder), (COMPILER, compiler)]
