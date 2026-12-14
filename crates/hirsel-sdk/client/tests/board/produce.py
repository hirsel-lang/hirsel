#!/usr/bin/env python3
"""Serve `board.hirsel` with a kit's `hirsel`, run the board laws against it and write `BOARD_OBSERVED`.

With --limits alone, run just the served receive-limit test. The loopback and synthetic controls
run separately under Node without BOARD_PLACE.
Everything lives in one temporary directory; the dev session is stopped and its process group checked gone
before the directory is removed.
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

BOARD = Path(__file__).resolve().parent
CLIENT = BOARD.parents[1]
LISTEN = re.compile(r'hirsel dev listen service=public address=(\S+) place=board')
KEY = '''const {generateKeyPairSync} = require('node:crypto');
const jwk = generateKeyPairSync('ed25519').privateKey.export({format: 'jwk'});
process.stdout.write(JSON.stringify(jwk));'''


def preflight(hirsel, platform, node, modules):
    helpers = hirsel.parent / 'libexec/hirsel'
    names = ('pack_host', 'supervisor', 'local_bucket', 'fleet_control', 'fleet_janitor')
    required = [hirsel, platform, *(helpers / name for name in names)]
    missing = [str(path) for path in required if not path.is_file() or not os.access(path, os.X_OK)]
    if not shutil.which(node):
        missing.append(node)
    if missing:
        raise SystemExit('Missing or non-executable board helpers: ' + ', '.join(missing))
    tsc = modules / 'typescript/bin/tsc'
    if not tsc.is_file():
        raise SystemExit(f'Missing board TypeScript compiler: {tsc}')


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
    p.add_argument('--node-modules', required=True, type=Path, help='a node_modules holding typescript and @types/node')
    p.add_argument('--libraries', type=Path, help='source library root for a kit without packaged libraries')
    p.add_argument('--sdk', type=Path, help='reuse the sdk directory emitted by hirsel sdk ts for this board')
    p.add_argument('--observed', type=Path, help='run board.test.ts and write BOARD_OBSERVED JSONL records')
    p.add_argument('--traces', type=Path, help='separate JSONL for tally delivery examples')
    p.add_argument('--limits', type=Path, help='served receive-limit counters (only this test without --observed)')
    p.add_argument('--playwright', type=Path, help='Playwright module entry point for the Chromium offline check')
    p.add_argument('--node', default='node')
    a = p.parse_args()
    hirsel = a.hirsel.resolve()
    platform = a.platform_host.resolve() if a.platform_host else hirsel.parent / 'libexec/hirsel/platform_main'
    if os.environ.get('BOARD_MODE', 'served') != 'served':
        p.error('produce.py requires BOARD_MODE=served')
    if not a.observed and (not a.limits or a.traces or a.playwright):
        p.error('supply --observed for the board suite or --limits alone for receive limits')
    preflight(hirsel, platform, a.node, a.node_modules)
    observed = a.observed.resolve() if a.observed else None
    extra = [x.resolve() for x in (a.traces, a.limits) if x]
    if observed in extra or len(set(extra)) < len(extra):
        p.error('--observed, --traces and --limits require distinct files')
    with tempfile.TemporaryDirectory(prefix='local-board-') as tmp, socket.socket() as page:
        work = Path(tmp)
        package = work / 'board'
        package.mkdir()
        shutil.copy(BOARD / 'board.hirsel', package / 'main.hirsel')
        shutil.copy(BOARD / 'board.hcfg', package / 'hirsel.hcfg')
        jwks = issuer(a.node, package)
        libraries = ('--libraries', a.libraries.resolve()) if a.libraries else ()
        root = stage(hirsel, package, work, a.node_modules.resolve(), a.sdk, libraries)
        subprocess.run([a.node, root / 'node_modules/typescript/bin/tsc', '-p', 'tests/board/tsconfig.json'],
                       cwd=root, check=True, timeout=300)
        origin = None
        if a.playwright:
            page.bind(('127.0.0.1', 0))
            origin = f'http://127.0.0.1:{page.getsockname()[1]}'
        dev, url = serve(hirsel, platform, package, jwks, work / 'dev.log', origin, libraries)
        try:
            if observed:
                subprocess.run([hirsel, 'dev', 'checkpoint', 'empty', package], stdout=subprocess.DEVNULL, check=True,
                               timeout=120)
            state = work / 'installs'
            state.mkdir()
            place = {'hirsel': str(hirsel), 'board': str(package), 'url': url, 'sdk': str(root / 'generated'),
                     'state': str(state), 'singleUse': not observed}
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
            suite = 'board.test.ts' if observed else 'receive-limit.ts'
            laws = subprocess.run([a.node, '--test', '--test-concurrency=1', f'tests/board/{suite}'], cwd=root,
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
