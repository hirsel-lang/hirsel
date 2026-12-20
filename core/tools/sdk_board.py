#!/usr/bin/env python3
"""Serve `board.hirsel` with a kit's `hirsel`, run the board laws against it and write `BOARD_OBSERVED`.

With --limits alone, run just the served receive-limit test. The loopback and synthetic controls
run separately under Node without BOARD_PLACE.
The dev session uses the shared compiler store. Its process group must exit before the temporary
board directory is removed.
"""
import argparse
import json
import os
import re
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

BOARD = Path(__file__).resolve().parents[2] / 'tools/sdk-bindings/client/tests/board'
CLIENT = BOARD.parents[1]
LISTEN = re.compile(r'hirsel dev listen service=public address=(\S+) place=board')
KEY = '''const {generateKeyPairSync} = require('node:crypto');
const jwk = generateKeyPairSync('ed25519').privateKey.export({format: 'jwk'});
process.stdout.write(JSON.stringify(jwk));'''


def preflight(hirsel, platform, node, modules=None):
    helpers = hirsel.parent / 'libexec/hirsel'
    names = ('pack_host', 'supervisor', 'local_bucket', 'fleet_control', 'fleet_janitor')
    required = [hirsel, platform, *(helpers / name for name in names)]
    missing = [str(path) for path in required if not path.is_file() or not os.access(path, os.X_OK)]
    if not shutil.which(node):
        missing.append(node)
    if missing:
        raise SystemExit('Missing or non-executable board helpers: ' + ', '.join(missing))
    if modules is not None:
        tsc = modules / 'typescript/bin/tsc'
        if not tsc.is_file():
            raise SystemExit(f'Missing board TypeScript compiler: {tsc}')


def prepare_board(hirsel, platform, node, dest, libraries=()):
    dest = dest.resolve()
    if dest.exists():
        shutil.rmtree(dest)
    package = dest / 'board'
    package.mkdir(parents=True)
    shutil.copy(BOARD / 'board.hirsel', package / 'main.hirsel')
    shutil.copy(BOARD / 'board.hcfg', package / 'hirsel.hcfg')
    subprocess.run([hirsel, 'sdk', 'ts', package, *libraries], cwd=dest, check=True)
    jwks = issuer(node, package)
    log = dest / 'prepare-dev.log'
    dev, _ = serve(hirsel, platform, package, jwks, log, None, libraries)
    shut(hirsel, package, dev)
    for stale in (package / '.dev-issuer.jwk', log):
        if stale.exists():
            stale.unlink()
    dev_dir = package / '.hirsel-dev'
    for name in ('gen', 'stores', 'scratch', 'addresses.json', 'state.json', 'trace.json', 'dev.lock'):
        target = dev_dir / name
        if target.is_dir():
            shutil.rmtree(target)
        elif target.exists():
            target.unlink()
    print(f'BOARD_PREPARED={dest}')


def restore_prepared(hirsel, prep, package):
    prep = prep.resolve()
    required = (prep / 'sdk/main', prep / 'sdk/client', prep / 'board/main.hirsel',
                prep / 'board/hirsel.hcfg', prep / 'board/.hirsel-dev')
    missing = [str(path) for path in required if not path.exists()]
    if missing:
        raise SystemExit('Incomplete prepared board directory: ' + ', '.join(missing))
    env = json.loads(subprocess.check_output([hirsel, 'env', '--json'], cwd=prep / 'board'))
    store = Path(env['result']['store'])
    if not (store / 'FORMAT').is_file():
        raise SystemExit(f'Missing prepared compiler store: {store}')
    shutil.copytree(prep / 'board', package)
    for private in (package / '.hirsel-dev', package / '.hirsel-dev/code'):
        if private.is_dir():
            private.chmod(0o700)
    return prep / 'sdk'


def issuer(node, package):
    jwk = json.loads(subprocess.check_output([node, '-e', KEY]))
    path = package / '.dev-issuer.jwk'
    path.write_text(json.dumps({'kty': 'OKP', 'crv': 'Ed25519', 'x': jwk['x'], 'd': jwk['d']}))
    path.chmod(0o600)
    return json.dumps({'keys': [{'kty': 'OKP', 'crv': 'Ed25519', 'kid': 'local', 'alg': 'EdDSA', 'x': jwk['x']}]})


def stage(hirsel, package, work, node_modules, sdk=None, libraries=()):
    root = work / 'stage'
    root.mkdir()
    if sdk is None:
        subprocess.run([hirsel, 'sdk', 'ts', package, *libraries], cwd=root, check=True, timeout=600)
        sdk = root / 'sdk'
    shutil.copytree(sdk / 'main', root / 'generated')
    # The runtime and its wire codec must agree even when the kit predates a frame.
    shutil.copytree(sdk / 'client', root / 'client')
    shutil.copytree(CLIENT / 'dist', root / 'client', dirs_exist_ok=True)
    shutil.copytree(CLIENT / 'protocol', root / 'client/protocol', dirs_exist_ok=True)
    shutil.copytree(BOARD, root / 'tests/board', ignore=shutil.ignore_patterns('*.hirsel', '*.hcfg', '*.py'))
    (root / 'package.json').write_text('{"private":true,"type":"module"}')
    (root / 'node_modules').symlink_to(node_modules)
    return root


def serve(hirsel, platform, package, jwks, log, origin=None, libraries=()):
    out = log.open('w')
    dev = subprocess.Popen([hirsel, 'dev', '.', '--fresh', '--no-reload', *libraries, '--platform-host', platform, '--', '--jwks',
                            jwks, *(['--origin', origin] if origin else [])], cwd=package, stdout=out,
                           stderr=subprocess.STDOUT, start_new_session=True)
    limit = time.monotonic() + 600
    while time.monotonic() < limit:
        output = log.read_text()
        found = LISTEN.search(output)
        if found:
            return dev, f'ws://{found.group(1)}/hirsel'
        if dev.poll() is not None:
            break
        if 'hirsel dev: start failed:' in output:
            break
        time.sleep(0.2)
    if dev.poll() is None:
        shut(hirsel, package, dev)
    raise SystemExit(f'DevNotListening\n{log.read_text()}')


def group_alive(pgid):
    try:
        os.killpg(pgid, 0)
        return True
    except ProcessLookupError:
        return False


def shut(hirsel, package, dev):
    subprocess.run([hirsel, 'dev', 'stop', package], stdout=subprocess.DEVNULL, timeout=120)
    try:
        dev.wait(timeout=30)
    except subprocess.TimeoutExpired:
        pass
    limit = time.monotonic() + 10
    while group_alive(dev.pid) and time.monotonic() < limit:
        time.sleep(0.2)
    if group_alive(dev.pid):
        os.killpg(dev.pid, signal.SIGKILL)
        time.sleep(0.5)
    if group_alive(dev.pid):
        raise SystemExit(f'StrayProcesses pgid={dev.pid}')


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--hirsel', required=True, type=Path, help="the kit's hirsel binary")
    p.add_argument('--platform-host', type=Path, help='override the installed libexec/hirsel/platform_main')
    p.add_argument('--node-modules', type=Path, help='a node_modules holding typescript and @types/node')
    p.add_argument('--libraries', type=Path, help='source library root for a kit without packaged libraries')
    p.add_argument('--sdk', type=Path, help='reuse the sdk directory emitted by hirsel sdk ts for this board')
    p.add_argument('--prepare', type=Path, help='stage the board and SDK in DIR and warm the shared compiler store')
    p.add_argument('--prepared', type=Path, help='reuse a directory produced by --prepare')
    p.add_argument('--observed', type=Path, help='run board.test.ts and write BOARD_OBSERVED JSONL records')
    p.add_argument('--traces', type=Path, help='separate JSONL for tally delivery examples')
    p.add_argument('--limits', type=Path, help='served receive-limit counters (only this test without --observed)')
    p.add_argument('--playwright', type=Path, help='Playwright module entry point for the Chromium offline check')
    p.add_argument('--node', default='node')
    a = p.parse_args()
    hirsel = a.hirsel.resolve()
    platform = a.platform_host.resolve() if a.platform_host else hirsel.parent / 'libexec/hirsel/platform_main'
    if a.prepare and a.prepared:
        p.error('--prepare and --prepared are mutually exclusive')
    if a.prepare:
        if a.observed or a.limits or a.traces or a.playwright or a.sdk:
            p.error('--prepare cannot be combined with test or --sdk options')
        preflight(hirsel, platform, a.node, a.node_modules)
        libraries = ('--libraries', a.libraries.resolve()) if a.libraries else ()
        prepare_board(hirsel, platform, a.node, a.prepare, libraries)
        return 0
    if not a.node_modules:
        p.error('--node-modules is required')
    if os.environ.get('BOARD_MODE', 'served') != 'served':
        p.error('sdk_board.py requires BOARD_MODE=served')
    if not a.observed and (not a.limits or a.traces or a.playwright):
        p.error('supply --observed for the board suite or --limits alone for receive limits')
    if a.prepared and a.sdk:
        p.error('--prepared already supplies the SDK; omit --sdk')
    preflight(hirsel, platform, a.node, a.node_modules)
    observed = a.observed.resolve() if a.observed else None
    extra = [x.resolve() for x in (a.traces, a.limits) if x]
    if observed in extra or len(set(extra)) < len(extra):
        p.error('--observed, --traces and --limits require distinct files')
    with tempfile.TemporaryDirectory(prefix='local-board-') as tmp, socket.socket() as page:
        work = Path(tmp)
        package = work / 'board'
        if a.prepared:
            sdk = restore_prepared(hirsel, a.prepared, package)
        else:
            package.mkdir()
            shutil.copy(BOARD / 'board.hirsel', package / 'main.hirsel')
            shutil.copy(BOARD / 'board.hcfg', package / 'hirsel.hcfg')
            sdk = a.sdk
        jwks = issuer(a.node, package)
        libraries = ('--libraries', a.libraries.resolve()) if a.libraries else ()
        root = stage(hirsel, package, work, a.node_modules.resolve(), sdk, libraries)
        subprocess.run([a.node, root / 'node_modules/typescript/bin/tsc', '-p', 'tests/board/tsconfig.json'],
                       cwd=root, check=True, timeout=300)
        origin = None
        if a.playwright:
            page.bind(('127.0.0.1', 0))
            origin = f'http://127.0.0.1:{page.getsockname()[1]}'
        dev, url = serve(hirsel, platform, package, jwks, work / 'dev.log', origin, libraries)
        try:
            subprocess.run([hirsel, 'dev', 'checkpoint', 'empty', package], stdout=subprocess.DEVNULL, check=True,
                           timeout=120)
            state = work / 'installs'
            state.mkdir()
            place = {'hirsel': str(hirsel), 'board': str(package), 'url': url, 'sdk': str(root / 'generated'),
                     'state': str(state)}
            env = {**os.environ, 'BOARD_MODE': 'served', 'BOARD_PLACE': json.dumps(place)}
            for key in ('BOARD_OBSERVED', 'BOARD_LIMITS', 'BOARD_TRACES'):
                env.pop(key, None)
            if observed:
                env['BOARD_OBSERVED'] = str(observed)
            if a.traces:
                env['BOARD_TRACES'] = str(a.traces.resolve())
            if a.limits:
                limits = work / 'limits.jsonl'
                env['BOARD_LIMITS'] = str(limits)
            suites = ['tests/board/board.test.ts'] if observed else ['tests/board/receive-limit.ts']
            if not observed and os.environ.get('BOARD_PRESSURE'):
                suites.append('tests/board/pressure.ts')
            laws = subprocess.run([a.node, '--test', '--test-concurrency=1', *suites], cwd=root,
                                  env=env, timeout=1800)
            if laws.returncode:
                return laws.returncode
            if a.limits:
                rows = [json.loads(line) for line in limits.read_text().splitlines()] if limits.is_file() else []
                if ({row['case'] for row in rows} != {'RL-B1', 'RL-B2', 'RL-B4'}
                        or not all(row['executed'] is True and row['source'] == 'hirsel.17' and row['subs'] for row in rows)):
                    raise SystemExit('Incomplete served hirsel.17 receive-limit run')
                shutil.copyfile(limits, a.limits)
                print(f'BOARD_LIMITS={a.limits} served={len(rows)}')
            if a.playwright:
                subprocess.run([a.node, 'tests/board/browser.mjs', a.playwright.resolve(), str(page.fileno())],
                               cwd=root, env=env, pass_fds=(page.fileno(),), check=True, timeout=180)
        finally:
            shut(hirsel, package, dev)
    if observed:
        records = observed.read_text().splitlines() if observed.exists() else []
        print(f'BOARD_OBSERVED={observed} records={len(records)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
