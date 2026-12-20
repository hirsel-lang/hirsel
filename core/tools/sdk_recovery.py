#!/usr/bin/env python3
"""Run disk-backed SDK recovery laws over loopback."""

import argparse
import http.client
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]


def render_dev_reload_app():
    """Render the `board` dev reload `app.hirsel` as an App with `app.local` and `app.sdk`."""
    return (
        'pub fn compose() -> app.App {\n'
        '    let board = app.place("board", "board")\n'
        '\n'
        '    app.new("board", [\n'
        '        app.local(board),\n'
        '        app.sdk(board, "ts", "sdk/board"),\n'
        '    ])\n'
        '}\n'
    )


def check_streamed_place(port):
    connection = http.client.HTTPConnection('127.0.0.1', int(port))
    try:
        connection.request('GET', '/hirsel/status')
        reply = connection.getresponse()
        assert reply.status == 200, reply.status
        status = json.load(reply)
        assert (status['phase'], status['n_place']) == ('ready', 1048576), status
    finally:
        connection.close()
    print('dev_streamed: PASS', flush=True)


def dev_reload(compiler, node, tests, browser=None, platform_host=None, *, startup_only=False):
    sys.path.insert(0, str(ROOT / 'tools/tests'))
    from wire_process import stop_process

    with tempfile.TemporaryDirectory(prefix='hirsel-bindings-reload-') as tmp:
        work = Path(tmp)
        place = work / 'board'
        place.mkdir()
        (work / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["board"])\n')
        (work / 'app.hirsel').write_text(render_dev_reload_app())
        (place / 'hirsel.hcfg').write_text('''pkg_v1.Package(
    name: "local/board",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main"), ("ingress_fixture.hirsel", "ingress_fixture")],
    dependencies: [
        ("std", Toolchain(package: "std", major: 1, authority: [])),
        ("store", Toolchain(package: "store", major: 1, authority: [])),
        ("runner", Toolchain(package: "runner", major: 1, authority: [])),
    ],
    program: Some(Program(
        exports: Some([("replay", Export(role: Replay, function: "replay"))]),
        grants: Some([
            Dir("data"), Clock, Random, Tasks, Process, Stderr, Telemetry,
            Net(Listen(cidr: "127.0.0.1/32", first_port: 0, last_port: 65535)),
        ]),
    )),
)
''')
        source = place / 'main.hirsel'
        shutil.copyfile(tests / 'client_reload_place.hirsel', source)
        shutil.copyfile(tests.parent / 'fixtures/ingress.hirsel', place / 'ingress_fixture.hirsel')
        command = [compiler, 'dev', '.', '--member', 'board', '--backend', 'direct',
                   '--set', 'place.n_place=1048576', '--json']
        if startup_only:
            subprocess.run([compiler, 'check', place], cwd=work, check=True)
            command.append('--fresh')
        if platform_host is not None:
            command.extend(['--platform-host', platform_host.resolve()])
        command.extend(['--', '--origin', '{origin}'])
        dev = subprocess.Popen(command, cwd=work, stdout=subprocess.PIPE, text=True)
        try:
            for line in dev.stdout:
                print(line, end='', flush=True)
                data = json.loads(line).get('payload', {})
                if data.get('state') in ('Failed', 'SdkFailed', 'RestartFailed'):
                    raise AssertionError(data)
                if data.get('service') == 'public':
                    port = data['address'].rsplit(':', 1)[1]
                    break
            else:
                raise AssertionError(f'dev exited before listening: {dev.wait()}')
            if startup_only:
                return check_streamed_place(port)
            script = 'client_browser_reload.mjs' if browser else 'client_reload.mjs'
            subprocess.run([node, tests / script, port, work / 'sdk/board', source, *(browser or ())],
                           cwd=work, check=True)
        finally:
            stop_process(dev)
            print(dev.stdout.read(), end='')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--node', type=Path, required=True)
    parser.add_argument('--backend', choices=['direct'], default='direct')
    parser.add_argument('--exact', help='run one named client recovery law')
    parser.add_argument('--case', choices=['dev_streamed', 'dev_reload', 'chromium_reload'],
                        help='run a hosted startup or reload law with an installed --compiler')
    parser.add_argument('--platform-host', type=Path, help='platform host for a test installation without an embedded host')
    parser.add_argument('--playwright', type=Path, help='path to the Playwright node package for chromium_reload')
    parser.add_argument('--chrome', type=Path,
                        default=Path.home() / '.local/share/hirsel-browser/current/chrome')
    args = parser.parse_args()
    compiler = args.compiler.resolve()
    tests = ROOT / 'core/programs/runner/tests'
    if args.case:
        browser = None
        if args.case == 'chromium_reload':
            if not args.playwright or not (args.playwright / 'package.json').is_file():
                parser.error('chromium_reload requires --playwright pointing to the Playwright node package')
            if not args.chrome.is_file():
                parser.error('chromium_reload requires the Chrome for Testing binary')
            browser = (args.playwright.resolve(), args.chrome.absolute())
        dev_reload(compiler, args.node.resolve(), tests, browser, args.platform_host,
                   startup_only=args.case == 'dev_streamed')
        return
    with tempfile.TemporaryDirectory(prefix='hirsel-bindings-recovery-') as tmp:
        work = Path(tmp)
        programs = ROOT / 'core/programs'
        for name in ('runner', 'store', 'claim_rule'):
            shutil.copytree(programs / name, work / name, ignore=shutil.ignore_patterns('corpus'))
        shutil.copytree(ROOT / 'core/vendor', work / 'vendor')
        (work / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["runner", "store", "claim_rule"])\n')
        manifest = work / 'runner/hirsel.hcfg'
        header, sources, body = manifest.read_text().partition('    sources: [')
        body, tests_field, _ = body.partition('    tests: Some(Tests(')
        if not sources or not tests_field:
            raise ValueError('missing Runner production or test source inventory')
        manifest.write_text(header + '''    program: Some(Program(
        module: Some("runner"), function: Some("recovery_main"),
        exports: Some([("replay", Export(role: Replay, module: Some("runner"), function: "recovery_replay"))]),
    )),
    sources: [
        ("tests/client_recovery_place.hirsel", "runner"),
        ("fixtures/ingress.hirsel", "ingress_fixture"),''' + body + ')\n')
        subprocess.run([compiler, 'lock', '--offline', '--package-store', 'vendor'], cwd=work, check=True)
        executable = work / 'place'
        command = [compiler, 'build', 'runner', '--frozen', '--backend', args.backend,
                   '--package-store', 'vendor', '--set', 'build.root_limit=268435456',
                   '--dir', work, '-o', 'place']
        for capability in ('Clock', 'Random', 'Tasks', 'Stdin', 'Stdout', 'Telemetry',
                           'Net=Listen 127.0.0.0/8 0-65535'):
            command.extend(['--grant', capability])
        subprocess.run(command, cwd=work, check=True)
        sdk = work / 'sdk'
        subprocess.run([compiler, 'sdk', 'ts', 'place', '--set', 'place.n_place=1048576', '--output', 'sdk'],
                       cwd=work, check=True)
        partner = tests / 'client.mjs'
        program = f'import {{recoveryLaws}} from {json.dumps(partner.as_uri())}; await recoveryLaws(...process.argv.slice(1));'
        invocation = [args.node.resolve(), '--input-type=module', '--eval', program, compiler, executable, sdk]
        if args.exact is not None:
            invocation.append(args.exact)
        subprocess.run(invocation, cwd=work, check=True)


if __name__ == '__main__':
    main()
