#!/usr/bin/env python3
"""Build and run whole-program native fixtures through the CLI on a declared backend and target.

Each fixture in core/front/runtime, and each case in core/front/cases/body that opts in, declares its
build and its observable result in `// program:` lines:

    // program: run                      opt in (cases/body only need this line when no other applies)
    // program: limit 380                build.root_limit (default 1 MiB)
    // program: instances 64             build.native.instance_limit (default: the CLI's)
    // program: grant Stdout Tasks       exact grants
    // program: dir                      grant an empty Dir that must stay empty
    // program: dir-input "hello"        grant a Dir holding `input` with these bytes, unchanged after
    // program: argv ["a", ""]           process arguments
    // program: exit 101                 expected exit status (default 0)
    // program: stdout "out"             exact stdout (default empty); likewise stderr
    // program: stderr-prefix "Bounds"   stderr diagnostic prefix in place of exact stderr
    // program: stdout-lines {"a": 2}    stdout is exactly these whole lines, in any order
    // program: close stdout             run with stdout (or stderr) a closed peer
    // program: stdout-read "x"          read these bytes from a stream stdout, then close it
    // program: repeat PAYLOAD "x" 4     substitute the token by the byte string repeated N times
    // program: repeat-each CALLS "f({i})\n" 3   ... by the string once for each i in 0..N, {i} replaced by i
    // program: prepend core/front/cases/body/x.hirsel   put that file's text before this fixture's
    // program: std                      the program also depends on the std package
    // program: std-test path mod/path   add a repo-relative test module to std (implies std)
    // program: entry pkg@1/mod/fn       build this entry instead of app@1/main/main
    // program: net-rule <rule>          add one Net grant rule (joined into --grant Net=...)
    // program: grant-refuse arg "msg"   assert --grant <arg> is refused with msg before building
    // program: no-grant-refuse "msg"    assert building without grants is refused with msg
    // program: relink-net 3 <rules>     rebuild into the same store with new Net rules, assert relink & exit
    // program: core add                 core/front/runtime/core/<name>/<module>.hirsel are new core modules
    // program: core replace [dir]       ... or is the whole core package (optional shared dir name)
    // program: private-store            use a per-case --store instead of sharing work/store
    // program: run-no-grant 103 "err"   on host, hirsel run without grants must exit N with err prefix
    // program: step <json>              run an ordered build/check/fs/run step in the case scratch dir
    // program: steps-only               skip the default build/run; drive the case purely via steps
    // program: core-append map path     append a repo-relative file to a copy of core.<module>
    // program: run-lines                synthesize main from // expect: run and // native: run lines
    // program: refuse                   expect build refusal matching the file's // expect: refuse rules
    // program: also-release direct        on that backend also build and run the release profile
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import socket
import stat
import subprocess
import sys
import tempfile
import threading

from case_progress import Case

ROOT = Path(__file__).resolve().parents[2]
BACKENDS = ('direct',)


def spec(path):
    found = dict(limit=1_048_576, instances=None, grants=[], dir=False, dir_input=None, argv=[], exit=0,
                 stdout=b'', stderr=b'', stderr_prefix=None, stdout_lines=None, close=None,
                 stdout_read=None, repeat=[], prepend=[], std=False, std_test=[], entry='app@1/main/main',
                 net_rules=[], grant_refuse=[], no_grant_refuse=None, relink_net=[],
                 core=None, core_dir=None, core_append=[], private_store=False,
                 run_no_grant=None, steps=[], steps_only=False,
                 run_lines=False, refuse=False, also_release=None)
    declared = False
    for line, text in enumerate(path.read_text().splitlines(), 1):
        match = re.fullmatch(r'// program: ([a-z-]+)(?: (.*))?', text)
        if not match:
            continue
        declared = True
        key, value = match.groups()
        where = f'{path}:{line}'
        if key in ('run', 'run-lines', 'refuse') and value is None:
            if key == 'run-lines':
                found['run_lines'] = True
            elif key == 'refuse':
                found['refuse'] = True
            continue
        if value is None:
            if key in ('dir', 'std', 'private-store', 'steps-only'):
                found[key.replace('-', '_')] = True
                continue
            raise ValueError(f'{where}: {key} needs a value')
        if key in ('limit', 'instances', 'exit'):
            found[key] = int(value)
        elif key == 'grant':
            found['grants'] += value.split()
        elif key in ('dir-input', 'stdout', 'stderr', 'stderr-prefix', 'stdout-read'):
            found[key.replace('-', '_')] = json.loads(value).encode()
        elif key == 'argv':
            found['argv'] = json.loads(value)
        elif key == 'stdout-lines':
            found['stdout_lines'] = {k.encode(): n for k, n in json.loads(value).items()}
        elif key == 'close' and value in ('stdout', 'stderr'):
            found['close'] = value
        elif key == 'repeat':
            token, unit, count = re.fullmatch(r'([A-Z_]+) ("[^"]*") (\d+)', value).groups()
            found['repeat'].append((token, json.loads(unit) * int(count)))
        elif key == 'repeat-each':
            token, unit, count = re.fullmatch(r'([A-Z_]+) ("[^"]*") (\d+)', value).groups()
            unit = json.loads(unit)
            found['repeat'].append((token, ''.join(unit.replace('{i}', str(i)) for i in range(int(count)))))
        elif key == 'prepend':
            found['prepend'].append(value)
        elif key == 'std-test':
            rel, mod = value.split(' ', 1)
            found['std'] = True
            found['std_test'].append((rel, mod.split('/')))
        elif key == 'entry':
            found['entry'] = value
        elif key == 'net-rule':
            found['net_rules'].append(value)
        elif key == 'grant-refuse':
            grant_arg, expected = re.fullmatch(r'(\S+) ("[^"]*")', value).groups()
            found['grant_refuse'].append((grant_arg, json.loads(expected)))
        elif key == 'no-grant-refuse':
            found['no_grant_refuse'] = json.loads(value)
        elif key == 'relink-net':
            code, rules = value.split(' ', 1)
            found['relink_net'].append((int(code), rules))
        elif key == 'run-no-grant':
            code, expected = re.fullmatch(r'(\d+) ("[^"]*")', value).groups()
            found['run_no_grant'] = (int(code), json.loads(expected).encode())
        elif key == 'step':
            found['steps'].append(json.loads(value))
        elif key == 'core' and value.split(' ', 1)[0] in ('add', 'replace'):
            parts = value.split(' ', 1)
            found['core'] = parts[0]
            if len(parts) == 2:
                found['core_dir'] = parts[1]
        elif key == 'core-append':
            module, rel = value.split(' ', 1)
            found['core_append'].append((module, rel))
        elif key == 'also-release' and value in BACKENDS:
            found['also_release'] = value
        else:
            raise ValueError(f'{where}: unknown program line {text!r}')
    return found if declared else None


def fixtures(root):
    runtime = {p.stem: p for p in (root / 'core/front/runtime').glob('*.hirsel')}
    found = {}
    for name, path in sorted(runtime.items()):
        if (declared := spec(path)) is None:
            raise ValueError(f'{path}: every runtime fixture declares // program: lines')
        found[name] = (path, declared)
    for folder, prefix in (
        ('core/front/cases', 'cases/'),
        ('core/front/cases/body', 'body/'),
        ('core/front/fixtures', 'fixtures/'),
    ):
        base = root / folder
        for path in sorted(base.rglob('*.hirsel') if folder.endswith('fixtures') else base.glob('*.hirsel')):
            if (declared := spec(path)) is not None:
                found[prefix + path.relative_to(base).with_suffix('').as_posix()] = (path, declared)
    return found


def wrap_run_lines(source):
    checks, arms, failures = [], [], []
    runs = []
    for line in source.splitlines():
        if line.startswith('// expect: run '):
            runs.append(line.removeprefix('// expect: run '))
        elif line.startswith('// native: run '):
            runs.append(line.removeprefix('// native: run '))
    for i, line in enumerate(runs):
        call, want = line.split(' = ', 1)
        name = call.split('(', 1)[0]
        if re.search(rf'\bfn {re.escape(name)}\(\w*: Tasks\)', source):
            call = f'{name}(tasks)'
        want = want.split(' trace ', 1)[0].split(' used ', 1)[0]
        if want.startswith('fail '):
            cause = want.removeprefix('fail ').split(',', 1)[0]
            arms.append(f'    {len(failures) + 1} => {{ let _ = {call}; Ok(()) }},\n')
            failures.append((call, cause))
        else:
            checks.append(f'      if {call} != {want} {{ return Error(Exit(status: {i + 1})) }}\n')
    tasks = ': Tasks)' in source
    params, waits = (', tasks: Tasks', ' waits') if tasks else ('', '')
    wrapped = (
        f'{source}\npub fn main(a: Args{params}) -> Result[(), Exit]{waits} {{\n'
        f'  match args.len(a) {{\n    0 => {{\n{"".join(checks)}      Ok(())\n    }},\n'
        f'{"".join(arms)}    _ => Error(Exit(status: 255)),\n  }}\n}}\n'
    )
    return wrapped, tasks, failures


def core_sources(root, name, declared, scratch):
    sources = [{'file': str(p.resolve()), 'modules': [p.stem], 'signatures': True}
               for p in sorted((root / 'core/core').glob('*.hirsel'))]
    for module, rel in declared['core_append']:
        for entry in sources:
            if entry['modules'] == [module]:
                merged = scratch / f'core-{module}.hirsel'
                merged.write_text(Path(entry['file']).read_text() + (root / rel).read_text())
                entry['file'] = str(merged)
                break
        else:
            raise ValueError(f'{name}: core has no module {module} to append')
    if declared['core'] is None:
        return sources
    core_name = declared['core_dir'] or name
    extra = sorted((root / 'core/front/runtime/core' / core_name).glob('*.hirsel'))
    if not extra:
        raise ValueError(f'{name}: core {declared["core"]} needs core/front/runtime/core/{core_name}/*.hirsel')
    if declared['core'] == 'replace':
        return [{'file': str(p.resolve()), 'modules': [p.stem], 'signatures': True} for p in extra]
    for part in extra:
        # Core modules that open work cursors are pinned to their reviewed text, so fixtures add modules
        # beside them and never edit one.
        if any(s['modules'] == [part.stem] for s in sources):
            raise ValueError(f'{name}: core already has a module {part.stem}')
        sources.append({'file': str(part.resolve()), 'modules': [part.stem], 'signatures': True})
    return sources


def run_program(run_command, scratch, declared, progress):
    stdout, stderr = subprocess.PIPE, subprocess.PIPE
    peer = writer = reading = None
    failure = []
    if declared['close']:
        reader, writer = os.pipe()
        os.close(reader)
    elif declared['stdout_read'] is not None:
        peer, child = socket.socketpair()
        writer = os.dup(child.fileno())
        child.close()

        def drain():
            try:
                want = declared['stdout_read']
                got = peer.recv(len(want), socket.MSG_WAITALL)
                if got != want:
                    failure.append(f'stream stdout read {got!r} != {want!r}')
            finally:
                peer.close()
        reading = threading.Thread(target=drain)
        reading.start()
    if writer is not None:
        if declared['close'] == 'stderr':
            stderr = writer
        else:
            stdout = writer
    try:
        result = progress.run(run_command, cwd=scratch, stdout=stdout, stderr=stderr)
    finally:
        if writer is not None:
            os.close(writer)
        if reading is not None:
            reading.join()
    if failure:
        raise AssertionError(failure[0])
    return result


def check(result, declared):
    out, err = result.stdout or b'', result.stderr or b''
    assert result.returncode == declared['exit'], f'exit {result.returncode}, stderr={err!r}'
    if declared['stdout_lines'] is not None:
        lines = out.split(b'\n')
        assert lines[-1:] == [b''], f'stdout {out[-16:]!r} does not end a line'
        counts = {}
        for line in lines[:-1]:
            counts[line] = counts.get(line, 0) + 1
        assert counts == declared['stdout_lines'], f'stdout lines {dict(list(counts.items())[:4])}'
    else:
        assert out == declared['stdout'], f'stdout {out!r} != {declared["stdout"]!r}'
    if declared['stderr_prefix'] is not None:
        assert err.startswith(declared['stderr_prefix']), repr(err)
    else:
        assert err == declared['stderr'], f'stderr {err!r} != {declared["stderr"]!r}'


def package_fixture(root, scratch, source, declared, compiler):
    build_cwd = scratch
    dependencies = []
    if declared['std']:
        dependencies.append('("std", Toolchain(package: "std", major: 1, authority: []))')
    members = []
    for line in source.splitlines():
        if line.startswith('// fixture: package '):
            alias, rel = line.removeprefix('// fixture: package ').split(' ', 1)
            dep = root / 'core' / rel
            sys.path.insert(0, str(ROOT))
            from tools.lib.hcfg import read
            spec = read(dep / 'hirsel.hcfg', 'pkg_v1.Package', compiler)
            members.append(alias)
            shutil.copytree(dep, scratch / alias)
            dependencies.append(
                f'("{alias}", Path(package: "{spec["name"]}", major: 1, '
                f'path: "../{alias}", authority: []))')
    if members:
        (scratch / 'hirsel.hcfg').write_text(
            f'pkg_v1.Workspace(members: {json.dumps(["app", *members])})\n')
        build_cwd = scratch / 'app'
        build_cwd.mkdir()
    (build_cwd / 'hirsel.hcfg').write_text(
        'pkg_v1.Package(name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", '
        'charge: ChargeV1, sources: [("main.hirsel", "main")], '
        f'dependencies: [{", ".join(dependencies)}])\n')
    if dependencies:
        locked = subprocess.run([compiler, 'lock', '.'], cwd=scratch, capture_output=True, text=True)
        if locked.returncode:
            raise ValueError(f'lock: {locked.stdout}{locked.stderr}')
    return build_cwd


def build_reply(result):
    try:
        return json.loads(result.stdout)
    except ValueError:
        raise ValueError(f'build exit {result.returncode} without JSON: {result.stdout!r} {result.stderr!r}') from None


def build_stop(reply):
    reachable = (reply.get('result') or {}).get('reachable') or {}
    return reachable.get('first_stops') or reply.get('diagnostics') or reply.get('error')


def run(compiler, runtime, root, cc=None, target=None, emulator=None, sysroot=None, only=None, report=None,
        backend='direct', optimize=True):
    available = fixtures(root)
    names = [name for name in available if only is None or name in only]
    if not names or only and set(only) - set(names):
        raise ValueError('unknown or empty runtime selection')
    rows = []
    with tempfile.TemporaryDirectory(prefix='hirsel-front-native-') as temporary:
        work = Path(temporary)
        for name in names:
            path, declared = available[name]
            profiles = [optimize]
            if declared['also_release'] == backend and not optimize:
                profiles.append(True)
            for release in profiles:
                case = name + (' release' if release and not optimize else '')
                scratch = work / case.replace('/', '-').replace(' ', '-')
                scratch.mkdir()
                grant = scratch / 'grant'
                grant.mkdir()
                if declared['dir_input'] is not None:
                    (grant / 'input').write_bytes(declared['dir_input'])
                row = dict(case=case, target=target, built=False, ran=False, passed=False, failure=None)
                try:
                    source = ''.join((root / part).read_text() for part in declared['prepend']) + path.read_text()
                    for token, text in declared['repeat']:
                        source = ''.join(line if line.startswith('// program:') else line.replace(token, text)
                                         for line in source.splitlines(keepends=True))
                    run_failures = []
                    run_tasks = False
                    if declared['run_lines']:
                        source, run_tasks, run_failures = wrap_run_lines(source)
                    elif declared['refuse']:
                        source += '\npub fn main() -> Result[(), Exit] { Ok(()) }\n'
                    program = scratch / 'main.hirsel'
                    binary = scratch / 'program'
                    store_dir = scratch / 'store' if declared['private_store'] else work / 'store'
                    standalone = (declared['entry'] == 'app@1/main/main'
                                  and not any(declared[k] for k in ('core', 'core_append', 'std_test', 'private_store')))
                    build_cwd = scratch if standalone else root
                    if standalone:
                        build_cwd = package_fixture(root, scratch, source, declared, compiler)
                        program = build_cwd / 'main.hirsel'
                        binary = build_cwd / 'program'
                        program.write_text(source)
                        base_command = [str(compiler), 'build', '.', '--entry', 'local/app@1/main/main',
                                        '--backend', backend, '--set', f'build.root_limit={declared["limit"]}', '--json']
                    else:
                        program.write_text(source)
                        core = {'name': 'core', 'version': '1'}
                        packages = [{'package': core, 'dependencies': [],
                                     'sources': core_sources(root, name, declared, scratch)}]
                        for line in source.splitlines():
                            if line.startswith('// fixture: package '):
                                pkg_name, pkg_rel = line.removeprefix('// fixture: package ').split(' ', 1)
                                pkg_dir = root / 'core' / pkg_rel
                                pkg_sources = [{'file': str(f.resolve()), 'modules': [f.stem], 'signatures': False}
                                               for f in sorted(pkg_dir.glob('*.hirsel'))]
                                packages.append({'package': {'name': pkg_name, 'version': '1'},
                                                 'dependencies': [core], 'sources': pkg_sources})
                        if declared['std']:
                            sys.path.insert(0, str(ROOT))
                            from tools.lib.hcfg import library_sources
                            std = {'name': 'std', 'version': '1'}
                            std_sources = library_sources(root / 'core/std', False, compiler=compiler)
                            for rel, mods in declared['std_test']:
                                std_sources.append({'file': str((root / rel).resolve()), 'modules': mods,
                                                    'signatures': False})
                            packages.append({'package': std, 'dependencies': [core], 'sources': std_sources})
                        inputs = scratch / 'inputs.json'
                        if declared['entry'].startswith('app@1/'):
                            all_packages = packages + [
                                {'package': {'name': 'app', 'version': '1'}, 'dependencies': [p['package'] for p in packages],
                                 'sources': [{'file': str(program), 'modules': ['main'], 'signatures': False}]}]
                        else:
                            all_packages = packages
                        inputs.write_text(json.dumps({'core': core, 'packages': all_packages}))
                        base_command = [str(compiler), 'build', '--source-core', '--inputs', str(inputs),
                                        '--entry', declared['entry'], '--backend', backend,
                                        '--store', str(store_dir),
                                        '--set', f'build.root_limit={declared["limit"]}', '--json']
                    if declared['instances'] is not None:
                        base_command += ['--set', f'build.native.instance_limit={declared["instances"]}']
                    if release:
                        base_command.append('--release')
                    if target:
                        base_command += ['--target', target]
                    if cc:
                        base_command += ['--cc', str(cc)]
                    grants = list(declared['grants'])
                    if run_tasks and 'Tasks' not in grants:
                        grants.append('Tasks')
                    default_dirs = [str(grant)] if (declared['dir'] or declared['dir_input'] is not None) else []

                    def build_cmd(cmd_grants, cmd_net_rules, out_path, cmd_dirs=None, force_release=False):
                        cmd = list(base_command)
                        if force_release and '--release' not in cmd:
                            cmd.append('--release')
                        for d in (default_dirs if cmd_dirs is None else cmd_dirs):
                            cmd += ['--dir', str(d)]
                        for capability in cmd_grants:
                            cmd += ['--grant', capability]
                        if cmd_net_rules:
                            cmd += ['--grant', 'Net=' + ';'.join(cmd_net_rules)]
                        cmd += ['-o', str(out_path.relative_to(build_cwd) if standalone else out_path)]
                        return cmd

                    def run_cli_cmd(cmd_grants, cmd_net_rules, cmd_dirs):
                        cmd = [str(compiler), 'run', *(arg for arg in base_command[2:] if arg != '--json')]
                        for d in cmd_dirs:
                            cmd += ['--dir', str(d)]
                        for capability in cmd_grants:
                            cmd += ['--grant', capability]
                        if cmd_net_rules:
                            cmd += ['--grant', 'Net=' + ';'.join(cmd_net_rules)]
                        return cmd

                    command = build_cmd(grants, declared['net_rules'], binary)
                    with Case(case, backend) as progress:
                        if declared['run_no_grant'] is not None and not emulator:
                            no_code, no_err = declared['run_no_grant']
                            no_res = progress.run(run_cli_cmd([], [], []), cwd=build_cwd, capture_output=True)
                            want_err = no_err + f'hirsel: main did not start, exit status {no_code}\n'.encode()
                            if no_res.returncode != no_code or no_res.stdout or no_res.stderr != want_err:
                                raise AssertionError(
                                    f'run-no-grant: exit {no_res.returncode}, out={no_res.stdout!r}, err={no_res.stderr!r}')
                        for bad_grant, want_msg in declared['grant_refuse']:
                            refused_bin = scratch / 'refused-grant'
                            bad = progress.run(build_cmd([bad_grant], [], refused_bin), cwd=build_cwd, capture_output=True)
                            combined = (bad.stdout + bad.stderr).decode(errors='replace')
                            if bad.returncode == 0 or refused_bin.exists():
                                raise ValueError(f'--grant {bad_grant} unexpectedly succeeded')
                            if want_msg not in combined:
                                raise ValueError(f'--grant {bad_grant} output {combined!r} missing {want_msg!r}')
                        if declared['no_grant_refuse'] is not None:
                            refused_bin = scratch / 'refused-no-grant'
                            no_built = progress.run(build_cmd([], [], refused_bin), cwd=build_cwd, capture_output=True)
                            no_reply = build_reply(no_built)
                            no_err = (no_reply.get('error') or {}).get('message', '')
                            if no_built.returncode == 0 or refused_bin.exists():
                                raise ValueError('no-grant build unexpectedly succeeded')
                            if declared['no_grant_refuse'] not in no_err:
                                raise ValueError(
                                    f'no-grant error {no_err!r} missing {declared["no_grant_refuse"]!r}')
                        if not declared['steps_only']:
                            built = progress.run(command, cwd=build_cwd, capture_output=True)
                            reply = build_reply(built)
                            product = reply['result'] or {}
                        else:
                            built = None
                            reply = {}
                            product = {}
                            row['built'] = True
                            result = None
                        if declared['refuse']:
                            want_rules = [line.removeprefix('// expect: refuse ').split(' ')[0]
                                          for line in path.read_text().splitlines()
                                          if line.startswith('// expect: refuse ')]
                            if not want_rules:
                                raise ValueError('refuse fixture needs at least one // expect: refuse line')
                            if built.returncode == 0 or product.get('accepted') or product.get('native') or binary.exists():
                                raise ValueError('expected build refusal, but build succeeded')
                            got_rules = [d.get('rule') for d in reply.get('diagnostics') or [] if d.get('kind') == 'refusal']
                            if got_rules != want_rules:
                                raise ValueError(f'refusal rules {got_rules!r} != {want_rules!r}: {reply.get("diagnostics")}')
                            incomplete = [d for d in reply.get('diagnostics') or [] if d.get('kind') != 'refusal']
                            if incomplete or (reply.get('error') or {}).get('code') != 'build_refused':
                                raise ValueError(f'unexpected refusal outcome: {incomplete!r} {reply.get("error")!r}')
                        else:
                            if not declared['steps_only']:
                                if built.returncode or not product.get('accepted') or not product.get('native'):
                                    raise ValueError(f'build exit {built.returncode}: {build_stop(reply)}; '
                                                     f'{built.stderr.decode(errors="replace")}')
                                if declared['relink_net'] and not product['native'].get('linked'):
                                    raise ValueError('primary build before relink-net did not link')
                                if declared['relink_net']:
                                    prev_identity = product['native']['identity']
                                row['built'] = True
                                run_command = (([str(emulator), '-L', str(sysroot)] if emulator else [])
                                               + [str(binary), *declared['argv']])
                                result = run_program(run_command, scratch, declared, progress)
                                for k, (call, cause) in enumerate(run_failures):
                                    fail_cmd = (([str(emulator), '-L', str(sysroot)] if emulator else [])
                                                + [str(binary), *(['x'] * (k + 1))])
                                    fail_res = progress.run(fail_cmd, cwd=scratch, capture_output=True)
                                    if fail_res.returncode != 101 or fail_res.stdout:
                                        raise AssertionError(f'{call}: exit {fail_res.returncode}, out={fail_res.stdout!r}, err={fail_res.stderr!r}')
                                    if '@' in cause:
                                        kind, site = cause.split('@', 1)
                                        if '.hirsel:' not in site:
                                            path_name = program.relative_to(scratch) if standalone else 'app@1/main.hirsel'
                                            site = f'{path_name}:{site}'
                                        elif standalone:
                                            site = site.replace('@1/', '/', 1)
                                        want_err = f'{kind} at {site}\n'.encode()
                                        if fail_res.stderr != want_err:
                                            raise AssertionError(f'{call}: stderr {fail_res.stderr!r} != {want_err!r}')
                                    elif not fail_res.stderr.startswith(cause.encode()):
                                        raise AssertionError(f'{call}: stderr {fail_res.stderr!r} does not start with {cause!r}')
                                for relink_exit, relink_rules in declared['relink_net']:
                                    re_built = progress.run(build_cmd(grants, [relink_rules], binary), cwd=build_cwd, capture_output=True)
                                    re_reply = build_reply(re_built)
                                    re_product = re_reply['result'] or {}
                                    if re_built.returncode or not re_product.get('accepted') or not re_product.get('native'):
                                        raise ValueError(f'relink-net build exit {re_built.returncode}: {build_stop(re_reply)}')
                                    if not re_product['native'].get('linked'):
                                        raise ValueError('the executable key did not relink on changed Net rules')
                                    if re_product['native']['identity'] == prev_identity:
                                        raise ValueError('the executable identity did not change on changed Net rules')
                                    prev_identity = re_product['native']['identity']
                                    re_cmd = (([str(emulator), '-L', str(sysroot)] if emulator else [])
                                              + [str(binary), *declared['argv']])
                                    re_res = progress.run(re_cmd, cwd=scratch, capture_output=True)
                                    if re_res.returncode != relink_exit or re_res.stdout or re_res.stderr:
                                        raise AssertionError(
                                            f'relink-net run: exit {re_res.returncode}, out={re_res.stdout!r}, err={re_res.stderr!r}')
                            for step in declared['steps']:
                                if 'only_backend' in step and step['only_backend'] != backend:
                                    continue
                                if step.get('only_host') and emulator:
                                    continue
                                op = step['op']
                                if op == 'mkdir':
                                    (scratch / step['name']).mkdir(parents=True, exist_ok=True)
                                elif op == 'write':
                                    p = scratch / step['name']
                                    p.parent.mkdir(parents=True, exist_ok=True)
                                    p.write_text(step['text'])
                                elif op == 'copy-exe':
                                    dst = scratch / step['name']
                                    dst.parent.mkdir(parents=True, exist_ok=True)
                                    dst.write_bytes(binary.read_bytes())
                                    dst.chmod(0o755)
                                elif op == 'rename':
                                    (scratch / step['src']).rename(scratch / step['dst'])
                                elif op == 'symlink':
                                    (scratch / step['link']).symlink_to(scratch / step['target'])
                                elif op == 'remove':
                                    (scratch / step['name']).unlink()
                                elif op == 'corrupt-exe':
                                    binary.write_bytes(b'damaged executable')
                                elif op == 'remove-exe':
                                    binary.unlink()
                                elif op == 'assert-empty-dir':
                                    d = scratch / step['name']
                                    assert not list(d.iterdir()), f'{d} is not empty: {list(d.iterdir())}'
                                elif op == 'assert-file':
                                    p = scratch / step['name']
                                    got = p.read_bytes()
                                    want = step['bytes'].encode()
                                    assert got == want, f'assert-file {p}: {got!r} != {want!r}'
                                elif op == 'assert-mode':
                                    p = scratch / step['name']
                                    got = stat.S_IMODE(p.stat().st_mode)
                                    want = int(step['mode'], 8)
                                    assert got == want, f'assert-mode {p}: {oct(got)} != {oct(want)}'
                                elif op == 'assert-absent':
                                    p = scratch / step['name']
                                    assert not p.exists() and not p.is_symlink(), f'assert-absent {p}: exists'
                                elif op == 'run-exe':
                                    exe = scratch / step['exe'] if 'exe' in step else binary
                                    argv = [bytes.fromhex(h) for h in step['argv_hex']] if 'argv_hex' in step else step.get('argv', [])
                                    cmd = (([str(emulator), '-L', str(sysroot)] if emulator else []) + [str(exe), *argv])
                                    env = {} if step.get('env_clear') else os.environ.copy()
                                    for k in step.get('env_remove', []):
                                        env.pop(k, None)
                                    for k, v in step.get('env', {}).items():
                                        env[k] = v.replace('{SCRATCH}', str(scratch))
                                    cwd = scratch if 'cwd' not in step else ('/' if step['cwd'] == '/' else scratch / step['cwd'])
                                    res = progress.run(cmd, cwd=cwd, env=env, capture_output=True)
                                    assert res.returncode == step['exit'], f'step run-exe: exit {res.returncode}, err={res.stderr!r}'
                                    want_out = step.get('stdout', '').encode()
                                    assert res.stdout == want_out, f'step run-exe: stdout {res.stdout!r} != {want_out!r}'
                                    if 'stderr' in step:
                                        want_e = step['stderr'].replace('{SCRATCH}', str(scratch)).encode()
                                        assert res.stderr == want_e, f'step run-exe: stderr {res.stderr!r} != {want_e!r}'
                                    elif 'stderr_prefix' in step:
                                        want_p = step['stderr_prefix'].encode()
                                        assert res.stderr.startswith(want_p), f'step run-exe: stderr {res.stderr!r}'
                                    elif 'stderr_contains' in step:
                                        want_c = step['stderr_contains'].encode()
                                        assert want_c in res.stderr, f'step run-exe: stderr {res.stderr!r} missing {want_c!r}'
                                    elif not step.get('stderr_any'):
                                        assert res.stderr == b'', f'step run-exe: stderr {res.stderr!r}'
                                elif op == 'run-unix-framed':
                                    if emulator:
                                        continue
                                    spec_data = json.loads((root / step['transcript']).read_text()) if 'transcript' in step else step
                                    server, child = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
                                    peer_err = []

                                    def serve():
                                        try:
                                            server.settimeout(10.0)
                                            for idx, turn in enumerate(spec_data['turns']):
                                                want = bytes.fromhex(turn['expect'])
                                                hdr = bytearray()
                                                while len(hdr) < 8:
                                                    chunk = server.recv(8 - len(hdr))
                                                    if not chunk:
                                                        raise AssertionError(f'frame {idx}: EOF waiting for length')
                                                    hdr.extend(chunk)
                                                n = int.from_bytes(hdr, 'little')
                                                body = bytearray()
                                                while len(body) < n:
                                                    chunk = server.recv(n - len(body))
                                                    if not chunk:
                                                        raise AssertionError(f'frame {idx}: EOF ({len(body)}/{n})')
                                                    body.extend(chunk)
                                                if bytes(body) != want:
                                                    raise AssertionError(f'frame {idx}: got {body.hex()} != {want.hex()}')
                                                if turn.get('reply') is not None:
                                                    rep = bytes.fromhex(turn['reply'])
                                                    server.sendall(len(rep).to_bytes(8, 'little') + rep)
                                                else:
                                                    server.shutdown(socket.SHUT_WR)
                                            extra = server.recv(1)
                                            if extra:
                                                raise AssertionError(f'unexpected trailing byte: {extra.hex()}')
                                        except Exception as exc:
                                            peer_err.append(exc)
                                        finally:
                                            server.close()

                                    worker = threading.Thread(target=serve, daemon=True)
                                    worker.start()
                                    try:
                                        cmd = [str(binary), *step.get('argv', [])]
                                        env = dict(step.get('env', {})) if step.get('env_clear') else os.environ.copy()
                                        env.update(step.get('env', {}))
                                        res = progress.run(cmd, cwd=scratch, env=env, stdin=child, capture_output=True)
                                    finally:
                                        child.close()
                                        worker.join(timeout=15.0)
                                    if peer_err:
                                        raise peer_err[0]
                                    assert res.returncode == step.get('exit', 0), (
                                        f'run-unix-framed: exit {res.returncode}, err={res.stderr!r}')
                                elif op == 'run-refuse':
                                    if emulator:
                                        continue
                                    if 'source' in step:
                                        program.write_text(step['source'])
                                    s_dirs = [str(scratch / d) for d in step.get('dirs', [])] + list(step.get('raw_dirs', []))
                                    env = os.environ.copy()
                                    for k, v in step.get('env', {}).items():
                                        env[k] = v.replace('{SCRATCH}', str(scratch))
                                    res = progress.run(run_cli_cmd(step.get('grants', []), step.get('net_rules', []), s_dirs),
                                                       cwd=build_cwd, env=env, capture_output=True)
                                    want_code = step['exit']
                                    want_e = step['stderr'].encode() + f'hirsel: main did not start, exit status {want_code}\n'.encode()
                                    assert res.returncode == want_code and not res.stdout and res.stderr == want_e, (
                                        f'step run-refuse: exit {res.returncode}, out={res.stdout!r}, err={res.stderr!r}')
                                elif op == 'build-refuse':
                                    out_p = scratch / step.get('out', 'refused-program')
                                    s_dirs = [str(scratch / d) for d in step.get('dirs', [])] + list(step.get('raw_dirs', []))
                                    b_res = progress.run(build_cmd(step.get('grants', []), step.get('net_rules', []), out_p, s_dirs),
                                                         cwd=build_cwd, capture_output=True)
                                    combined = (b_res.stdout + b_res.stderr).decode(errors='replace')
                                    assert b_res.returncode == step['exit'], f'build-refuse exit {b_res.returncode}: {combined!r}'
                                    assert not out_p.exists(), f'build-refuse created {out_p}'
                                    assert step['error_contains'] in combined, (
                                        f'build-refuse output {combined!r} missing {step["error_contains"]!r}')
                                elif op == 'build':
                                    if 'source' in step:
                                        program.write_text(step['source'])
                                    out_p = scratch / step['out'] if 'out' in step else binary
                                    s_dirs = [str(scratch / d) for d in step.get('dirs', [])] + list(step.get('raw_dirs', []))
                                    is_rel = release or (step.get('release_on') == backend)
                                    b_res = progress.run(build_cmd(step.get('grants', []), step.get('net_rules', []), out_p, s_dirs, is_rel),
                                                         cwd=build_cwd, capture_output=True)
                                    b_reply = build_reply(b_res)
                                    b_prod = b_reply['result'] or {}
                                    if b_res.returncode or not b_prod.get('accepted') or not b_prod.get('native'):
                                        raise ValueError(f'step build exit {b_res.returncode}: {build_stop(b_reply)}')
                                    nat = b_prod['native']
                                    if 'rechecked' in step:
                                        assert b_prod['rechecked'] == step['rechecked'], f'rechecked {b_prod["rechecked"]} != {step["rechecked"]}'
                                    if 'compiled' in step:
                                        assert nat['compiled'] == step['compiled'], f'compiled {nat["compiled"]} != {step["compiled"]}'
                                    if 'compiled_dev' in step and not is_rel:
                                        assert nat['compiled'] == step['compiled_dev'], f'compiled {nat["compiled"]} != {step["compiled_dev"]}'
                                    if 'compiled_rel_gt' in step and is_rel:
                                        assert nat['compiled'] > step['compiled_rel_gt'], f'compiled {nat["compiled"]} not > {step["compiled_rel_gt"]}'
                                    if 'linked' in step:
                                        assert nat['linked'] == step['linked'], f'linked {nat["linked"]} != {step["linked"]}'
                                    if 'exit' in step:
                                        rcmd = (([str(emulator), '-L', str(sysroot)] if emulator else []) + [str(out_p)])
                                        rres = progress.run(rcmd, cwd=scratch, capture_output=True)
                                        assert rres.returncode == step['exit'], f'step build run: exit {rres.returncode}, err={rres.stderr!r}'
                                        assert not rres.stdout, f'step build run: stdout {rres.stdout!r}'
                                        if 'stderr_prefix' in step:
                                            assert rres.stderr.startswith(step['stderr_prefix'].encode()), f'stderr {rres.stderr!r}'
                                        else:
                                            assert not rres.stderr, f'step build run: stderr {rres.stderr!r}'
                                else:
                                    raise ValueError(f'unknown step op {op!r}')
                    row['ran'] = True
                    if not declared['refuse'] and not declared['steps_only']:
                        check(result, declared)
                        if declared['dir_input'] is not None:
                            assert (grant / 'input').read_bytes() == declared['dir_input'], 'granted input changed'
                        else:
                            assert not list(grant.iterdir()), 'granted directory has unexpected contents'
                    row['passed'] = True
                except (OSError, ValueError, AssertionError, KeyError, subprocess.CalledProcessError) as error:
                    row['failure'] = str(error)
                rows.append(row)
                print(f'{case}: ' + ('PASS' if row['passed'] else 'FAIL ' + row['failure']), flush=True)
                if report:
                    report.write_text(json.dumps(rows, indent=2) + '\n')
    return rows


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--root', type=Path, default=ROOT)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, default=os.environ.get('HIRSEL_CORE_RT_ARCHIVE'))
    parser.add_argument('--cc', type=Path)
    parser.add_argument('--backend', choices=BACKENDS, default='direct')
    parser.add_argument('--dev', action='store_true')
    parser.add_argument('--target')
    parser.add_argument('--emulator', type=Path)
    parser.add_argument('--sysroot', type=Path)
    parser.add_argument('--only', nargs='+')
    parser.add_argument('--report', type=Path)
    args = parser.parse_args()
    if bool(args.emulator) != bool(args.sysroot):
        parser.error('--emulator and --sysroot must be supplied together')
    rows = run(args.compiler.resolve(), args.runtime, args.root.resolve(),
               args.cc.resolve() if args.cc else None, args.target,
               args.emulator.resolve() if args.emulator else None,
               args.sysroot.resolve() if args.sysroot else None, args.only, None, args.backend, not args.dev)
    if args.report:
        args.report.write_text(json.dumps(rows, indent=2) + '\n')
    print(f'{sum(r["ran"] for r in rows)} ran; {sum(r["passed"] for r in rows)}/{len(rows)} passed')
    return int(not all(r['passed'] for r in rows))


if __name__ == '__main__':
    raise SystemExit(main())
