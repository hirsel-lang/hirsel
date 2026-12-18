"""Private checks. Run cold with config_export.py's inputs, then compare with --work and --reference."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

import config_export as export


ROOT = export.ROOT
HOST = export.HOST
DRIVER = export.DRIVER


def checked(path, expected):
    if export.bootstrap.sha256(path) != expected:
        raise ValueError(f'{path}: exporter differs from build receipt')
    return path


def cold(args):
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    source = work / 'source'
    for name in (*DRIVER, *export.inventory()):
        path = source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, path)

    def build(name, **changes):
        stage = work / name
        command = [sys.executable, '-B', source / DRIVER[0], '--work', stage]
        for key in ('receipt', 'receipt_sha256', 'seed', 'shell', 'runtime'):
            value = changes.get(key, getattr(args, key))
            command.extend(['--' + key.replace('_', '-'), value.resolve() if isinstance(value, Path) else value])
        return subprocess.run(command, cwd=source, capture_output=True, text=True,
                              env={'XDG_RUNTIME_DIR': os.environ['XDG_RUNTIME_DIR']})

    def refuse(name, reason, **changes):
        result = build(name, **changes)
        if result.returncode != 1 or reason not in result.stderr or result.stdout or (work / name).exists():
            raise ValueError(f'{name}: expected {reason!r}, got {result}')
        print(name, result.stderr.strip())

    missing = work / 'absent'
    refuse('missing-seed', str(missing), seed=missing)
    refuse('wrong-seed', 'seed differs', seed=args.shell)
    refuse('wrong-shell', 'shell differs', shell=args.seed)
    refuse('wrong-receipt', 'receipt differs', receipt_sha256='0' * 64)
    refuse('missing-runtime', str(missing), runtime=missing)
    for name, file in [('missing-schema', export.GRANTS), ('missing-unit', export.ENTRY[0])]:
        path = source / file
        path.rename(missing)
        refuse(name, str(path))
        missing.rename(path)

    records = []
    for name in ('first', 'repeat'):
        result = build(name)
        if result.returncode:
            raise ValueError(result.stderr)
        receipt = json.loads((work / name / 'receipt.json').read_bytes())
        records.append(receipt)
        print(name, receipt['key'], receipt['exporter']['produced'])
    first, repeat = records
    if first['key'] != repeat['key'] or first['identity'] != repeat['identity']:
        raise ValueError('input or structural plan changed on repeat')
    for stage in ('generator', 'exporter'):
        outputs = [checked(Path(r[stage]['output']), r[stage]['produced']) for r in records]
        if not export.bootstrap.identical(*outputs):
            raise ValueError(f'{stage} differs on repeat')

    if (work / 'first/binding.json').read_bytes() != (work / 'repeat/binding.json').read_bytes():
        raise ValueError('binding.json differs on repeat')

    artifact = first['exporter']
    altered = work / 'altered'
    shutil.copyfile(artifact['output'], altered)
    export.bootstrap._flip(altered)
    _, binding, _ = export.predecessor(args)
    runtime = binding.freeze(work / 'target')

    def project(name, binary, root, data):
        store, program, _ = export.bootstrap._store(work, name, binary, artifact['produced'])
        try:
            path = store / 'input'
            path.write_bytes(data)
            inputs = dict(stdin=str(path), sha256=export.sha(data), producer=runtime, args=[root, '/dev/stdin'])
            rc, _ = export.bootstrap._sandboxed(store, name, program, inputs, '2G', 300)
        finally:
            program.unlink()
        return dict(status=rc, stdout=(store / 'out').read_text(), stderr=(store / 'stderr').read_text())

    for path in (missing, altered):
        name = f'refuse-{path.name}'
        try:
            project(name, path, '--auto', b'pkg_v1.Workspace(members: [])')
        except (FileNotFoundError, export.bootstrap.Refused) as error:
            if str(path) not in str(error) or (work / name / 'out').exists():
                raise
            print('refused', error)
        else:
            raise ValueError(f'unverified exporter accepted: {path}')

    def stage_binding(build_dir, dest):
        for name in ['binding.json', *export.bootstrap.PROJECTION_FILES]:
            target = dest / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(build_dir / name, target)
        return dest / 'binding.json'

    portable = stage_binding(work / 'first', work / 'inputs/package-projection')
    repeat_portable = stage_binding(work / 'repeat', work / 'repeat-inputs/package-projection')
    binding_digest = export.bootstrap.sha256(portable)

    cold_inventory = work / 'host-inventory-v1.hcfg'
    shutil.copyfile(ROOT / HOST, cold_inventory)
    cold_inventory.chmod(0o444)
    poisoned_env = {
        'PATH': '/nonexistent',
        'HIRSEL_CONFIG_EXPORTER': '/nonexistent',
        'HIRSEL_CONFIG_PROJECTIONS': '/nonexistent',
    }

    def run_cli(*cli_args):
        return subprocess.run([sys.executable, '-B', source / DRIVER[0], *cli_args],
                              cwd=source, capture_output=True, text=True, env=poisoned_env)

    host_output = work / 'host-projection.json'
    repeat_host = work / 'host-projection-repeat.json'
    res = run_cli('host', '--binding', str(portable), '--binding-sha256', binding_digest,
                  '--inventory', str(cold_inventory), '--output', str(host_output))
    if res.returncode or res.stderr:
        raise ValueError(f'cold host projection failed: {res}')
    host_digest = res.stdout.strip()
    if host_digest != export.bootstrap.sha256(host_output):
        raise ValueError('printed host projection digest differs from file')

    res2 = run_cli('host', '--binding', str(repeat_portable), '--binding-sha256', binding_digest,
                   '--inventory', str(cold_inventory), '--output', str(repeat_host))
    if res2.returncode or host_output.read_bytes() != repeat_host.read_bytes():
        raise ValueError('host projection differs on repeat')

    verify = run_cli('verify-host', '--projection', str(host_output), '--projection-sha256', host_digest,
                     '--inventory', str(cold_inventory), '--binding', str(portable),
                     '--binding-sha256', binding_digest)
    if verify.returncode or verify.stdout.strip() != host_digest or verify.stderr:
        raise ValueError(f'cold host projection verification failed: {verify}')

    projected = export.kit.hcfg.projected(cold_inventory, export.HOST_ROOT, projections=host_output)
    floor, = dict(projected['value']['hosts'])[export.kit.TRIPLE]['fields']
    if floor['interpreter'] != export.kit.LOADER or floor['glibc'] != '2.28':
        raise ValueError('wrong projected host ABI')

    def refuse_host(name, reason, *cli_args):
        out = run_cli(*cli_args)
        if out.returncode != 1 or reason not in out.stderr or out.stdout:
            raise ValueError(f'{name}: expected {reason!r}, got {out}')
        print(name, out.stderr.strip())

    refuse_host('host-exists', 'File exists', 'host', '--binding', str(portable),
                '--binding-sha256', binding_digest, '--inventory', str(cold_inventory),
                '--output', str(host_output))
    refuse_host('host-missing-binding', 'missing bootstrap projection binding', 'host',
                '--binding', str(missing), '--binding-sha256', binding_digest,
                '--inventory', str(cold_inventory), '--output', str(work / 'out-mb.json'))
    refuse_host('host-wrong-binding', 'binding differs', 'host', '--binding', str(portable),
                '--binding-sha256', '0' * 64, '--inventory', str(cold_inventory),
                '--output', str(work / 'out-wb.json'))
    refuse_host('host-missing-inventory', 'missing or redirected host inventory', 'host',
                '--binding', str(portable), '--binding-sha256', binding_digest,
                '--inventory', str(missing), '--output', str(work / 'out-mi.json'))
    inv_link = work / 'inv-link.hcfg'
    inv_link.symlink_to(cold_inventory)
    refuse_host('host-symlink-inventory', 'missing or redirected host inventory', 'host',
                '--binding', str(portable), '--binding-sha256', binding_digest,
                '--inventory', str(inv_link), '--output', str(work / 'out-si.json'))
    bad_inv = work / 'bad-inventory.hcfg'
    bad_inv.write_bytes(cold_inventory.read_bytes().replace(b'hosts:', b'unrelated:', 1))
    refuse_host('host-invalid-inventory', 'host projection failed', 'host', '--binding', str(portable),
                '--binding-sha256', binding_digest, '--inventory', str(bad_inv),
                '--output', str(work / 'out-bi.json'))

    with tempfile.TemporaryDirectory(dir=work) as tmp:
        tamper = Path(tmp) / 'package-projection'
        t_binding = stage_binding(work / 'first', tamper)
        for name in export.bootstrap.PROJECTION_FILES:
            victim = tamper / name
            saved = victim.read_bytes()
            victim.unlink()
            refuse_host(f'host-missing-{name}', 'missing bootstrap projection input', 'host',
                        '--binding', str(t_binding), '--binding-sha256', binding_digest,
                        '--inventory', str(cold_inventory), '--output', str(Path(tmp) / 'o1'))
            victim.write_bytes(saved[:-1])
            refuse_host(f'host-changed-{name}', 'changed bootstrap projection input', 'host',
                        '--binding', str(t_binding), '--binding-sha256', binding_digest,
                        '--inventory', str(cold_inventory), '--output', str(Path(tmp) / 'o2'))
            victim.write_bytes(saved)

    proj_link = work / 'proj-link.json'
    proj_link.symlink_to(host_output)
    refuse_host('verify-missing', 'missing or redirected host projection', 'verify-host',
                '--projection', str(missing), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-relative', 'missing or redirected host projection', 'verify-host',
                '--projection', 'host-projection.json', '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-symlink', 'missing or redirected host projection', 'verify-host',
                '--projection', str(proj_link), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-wrong-digest', 'differs from pin', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', '0' * 64,
                '--inventory', str(cold_inventory))
    refuse_host('verify-changed-inventory', 'does not match', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', host_digest,
                '--inventory', str(bad_inv))
    refuse_host('verify-half-binding', 'missing package projection binding', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory), '--binding', str(portable))

    orig_records = json.loads(host_output.read_bytes())
    orig_key = next(iter(orig_records))
    for label, raw, reason, with_binding in [
        ('verify-noncanonical', host_output.read_bytes() + b' ', 'invalid host projection', False),
        ('verify-extra-key', (json.dumps({**orig_records, '--auto/x': orig_records[orig_key]},
                                         sort_keys=True) + '\n').encode(), 'does not match', False),
        ('verify-nonzero', (json.dumps({orig_key: {**orig_records[orig_key], 'status': 1}},
                                       sort_keys=True) + '\n').encode(), 'invalid host projection record', False),
        ('verify-forged', (json.dumps({orig_key: {
            **orig_records[orig_key],
            'stdout': orig_records[orig_key]['stdout'].replace('"2.28"', '"2.99"', 1),
        }}, sort_keys=True) + '\n').encode(), 'differs from verified exporter', True),
    ]:
        bad_proj = work / f'{label}.json'
        bad_proj.write_bytes(raw)
        extra = ['--binding', str(portable), '--binding-sha256', binding_digest] if with_binding else []
        refuse_host(label, reason, 'verify-host', '--projection', str(bad_proj),
                    '--projection-sha256', export.sha(raw), '--inventory', str(cold_inventory), *extra)

    output = work / 'config-projections.json'
    corpus_digest, corpus_count = export.project_corpus(portable, binding_digest, output, root=ROOT)
    corpus_records = json.loads(output.read_bytes())
    data = (ROOT / HOST).read_bytes()
    auto_key = export.kit.hcfg.projection_key('--auto', data)
    if orig_records[orig_key] != corpus_records[auto_key]:
        raise ValueError('host projection differs from corpus --auto record')
    print('host projection', host_digest)
    print(corpus_count, 'offline projections', corpus_digest)


def check_host_controls(source, work, portable, repeat_portable, binding_digest, files):
    missing = work / 'absent'
    cold_inventory = work / 'host-inventory-v1.hcfg'
    shutil.copyfile(ROOT / HOST, cold_inventory)
    cold_inventory.chmod(0o444)
    poisoned_env = {
        'PATH': '/nonexistent',
        'HIRSEL_CONFIG_EXPORTER': '/nonexistent',
        'HIRSEL_CONFIG_PROJECTIONS': '/nonexistent',
    }

    def run_cli(*cli_args):
        return subprocess.run([sys.executable, '-B', source / DRIVER[0], *cli_args],
                              cwd=source, capture_output=True, text=True, env=poisoned_env)

    host_output = work / 'host-projection.json'
    repeat_host = work / 'host-projection-repeat.json'
    res = run_cli('host', '--binding', str(portable), '--binding-sha256', binding_digest,
                  '--inventory', str(cold_inventory), '--output', str(host_output))
    if res.returncode or res.stderr:
        raise ValueError(f'cold host projection failed: {res}')
    host_digest = res.stdout.strip()
    if host_digest != export.bootstrap.sha256(host_output):
        raise ValueError('printed host projection digest differs from file')

    res2 = run_cli('host', '--binding', str(repeat_portable), '--binding-sha256', binding_digest,
                   '--inventory', str(cold_inventory), '--output', str(repeat_host))
    if res2.returncode or host_output.read_bytes() != repeat_host.read_bytes():
        raise ValueError('host projection differs on repeat')

    verify = run_cli('verify-host', '--projection', str(host_output), '--projection-sha256', host_digest,
                     '--inventory', str(cold_inventory), '--binding', str(portable),
                     '--binding-sha256', binding_digest)
    if verify.returncode or verify.stdout.strip() != host_digest or verify.stderr:
        raise ValueError(f'cold host projection verification failed: {verify}')

    floor = export.kit.host_abi(host_output, inventory=cold_inventory)
    if floor['interpreter'] != export.kit.LOADER or floor['glibc'] != '2.28':
        raise ValueError('wrong projected host ABI')

    def refuse_host(name, reason, *cli_args):
        out = run_cli(*cli_args)
        if out.returncode != 1 or reason not in out.stderr or out.stdout:
            raise ValueError(f'{name}: expected {reason!r}, got {out}')
        print(name, out.stderr.strip())

    refuse_host('host-exists', 'File exists', 'host', '--binding', str(portable),
                '--binding-sha256', binding_digest, '--inventory', str(cold_inventory),
                '--output', str(host_output))
    refuse_host('host-missing-binding', 'missing bootstrap projection binding', 'host',
                '--binding', str(missing), '--binding-sha256', binding_digest,
                '--inventory', str(cold_inventory), '--output', str(work / 'out-mb.json'))
    refuse_host('host-wrong-binding', 'binding differs', 'host', '--binding', str(portable),
                '--binding-sha256', '0' * 64, '--inventory', str(cold_inventory),
                '--output', str(work / 'out-wb.json'))
    refuse_host('host-missing-inventory', 'missing or redirected host inventory', 'host',
                '--binding', str(portable), '--binding-sha256', binding_digest,
                '--inventory', str(missing), '--output', str(work / 'out-mi.json'))
    inv_link = work / 'inv-link.hcfg'
    inv_link.symlink_to(cold_inventory)
    refuse_host('host-symlink-inventory', 'missing or redirected host inventory', 'host',
                '--binding', str(portable), '--binding-sha256', binding_digest,
                '--inventory', str(inv_link), '--output', str(work / 'out-si.json'))
    bad_inv = work / 'bad-inventory.hcfg'
    bad_inv.write_bytes(cold_inventory.read_bytes().replace(b'hosts:', b'unrelated:', 1))
    refuse_host('host-invalid-inventory', 'host projection failed', 'host', '--binding', str(portable),
                '--binding-sha256', binding_digest, '--inventory', str(bad_inv),
                '--output', str(work / 'out-bi.json'))

    with tempfile.TemporaryDirectory(dir=work) as tmp:
        tamper = Path(tmp) / 'package-projection'
        for name in ['binding.json', *files]:
            dest = tamper / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(portable.parent / name, dest)
        t_binding = tamper / 'binding.json'
        for name in files:
            victim = tamper / name
            saved = victim.read_bytes()
            victim.unlink()
            refuse_host(f'host-missing-{name}', 'missing bootstrap projection input', 'host',
                        '--binding', str(t_binding), '--binding-sha256', binding_digest,
                        '--inventory', str(cold_inventory), '--output', str(Path(tmp) / 'o1'))
            victim.write_bytes(saved[:-1])
            refuse_host(f'host-changed-{name}', 'changed bootstrap projection input', 'host',
                        '--binding', str(t_binding), '--binding-sha256', binding_digest,
                        '--inventory', str(cold_inventory), '--output', str(Path(tmp) / 'o2'))
            victim.write_bytes(saved)
        meta = json.loads(t_binding.read_bytes())
        if meta.get('version') == 2:
            wrong_abi = (json.dumps({**meta, 'abi': 'full'}, sort_keys=True) + '\n').encode()
            t_binding.write_bytes(wrong_abi)
            refuse_host('host-wrong-abi', 'invalid bootstrap projection binding', 'host',
                        '--binding', str(t_binding), '--binding-sha256', export.sha(wrong_abi),
                        '--inventory', str(cold_inventory), '--output', str(Path(tmp) / 'o3'))

    proj_link = work / 'proj-link.json'
    proj_link.symlink_to(host_output)
    refuse_host('verify-missing', 'missing or redirected host projection', 'verify-host',
                '--projection', str(missing), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-relative', 'missing or redirected host projection', 'verify-host',
                '--projection', 'host-projection.json', '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-symlink', 'missing or redirected host projection', 'verify-host',
                '--projection', str(proj_link), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory))
    refuse_host('verify-wrong-digest', 'differs from pin', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', '0' * 64,
                '--inventory', str(cold_inventory))
    refuse_host('verify-changed-inventory', 'does not match', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', host_digest,
                '--inventory', str(bad_inv))
    refuse_host('verify-half-binding', 'missing package projection binding', 'verify-host',
                '--projection', str(host_output), '--projection-sha256', host_digest,
                '--inventory', str(cold_inventory), '--binding', str(portable))

    orig_records = json.loads(host_output.read_bytes())
    orig_key = next(iter(orig_records))
    for label, raw, reason, with_binding in [
        ('verify-noncanonical', host_output.read_bytes() + b' ', 'invalid host projection', False),
        ('verify-extra-key', (json.dumps({**orig_records, '--auto/x': orig_records[orig_key]},
                                         sort_keys=True) + '\n').encode(), 'does not match', False),
        ('verify-nonzero', (json.dumps({orig_key: {**orig_records[orig_key], 'status': 1}},
                                       sort_keys=True) + '\n').encode(), 'invalid host projection record', False),
        ('verify-forged', (json.dumps({orig_key: {
            **orig_records[orig_key],
            'stdout': orig_records[orig_key]['stdout'].replace('"2.28"', '"2.99"', 1),
        }}, sort_keys=True) + '\n').encode(), 'differs from verified exporter', True),
    ]:
        bad_proj = work / f'{label}.json'
        bad_proj.write_bytes(raw)
        extra = ['--binding', str(portable), '--binding-sha256', binding_digest] if with_binding else []
        refuse_host(label, reason, 'verify-host', '--projection', str(bad_proj),
                    '--projection-sha256', export.sha(raw), '--inventory', str(cold_inventory), *extra)

    output = work / 'config-projections.json'
    corpus_digest, corpus_count = export.project_corpus(portable, binding_digest, output, root=ROOT)
    corpus_records = json.loads(output.read_bytes())
    data = (ROOT / HOST).read_bytes()
    auto_key = export.kit.hcfg.projection_key('--auto', data)
    if orig_records[orig_key] != corpus_records[auto_key]:
        raise ValueError('host projection differs from corpus --auto record')
    print('host projection', host_digest)
    print(corpus_count, 'offline projections', corpus_digest)
    return host_digest


def development(args):
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    source = work / 'source'
    for name in (*export.DEVELOPMENT_DRIVER, *export.inventory()):
        path = source / name
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / name, path)

    cache_env = {}
    for key in ('HIRSEL_CACHE_DIR', 'XDG_CACHE_HOME', 'HOME'):
        if key in os.environ:
            cache_env[key] = os.environ[key]

    def run_dev(*cli_args, env=None):
        return subprocess.run([sys.executable, '-B', source / DRIVER[0], 'development', *cli_args],
                              cwd=source, capture_output=True, text=True,
                              env=cache_env if env is None else env)

    def refuse(name, reason, *cli_args, env=None):
        res = run_dev(*cli_args, env=env)
        if res.returncode != 1 or reason not in res.stderr or res.stdout:
            raise ValueError(f'{name}: expected {reason!r}, got {res}')
        print(name, res.stderr.strip())

    refuse('missing-cache-env', 'absolute HIRSEL_CACHE_DIR', '--fingerprint', env={})
    empty_cache = work / 'empty-cache'
    empty_cache.mkdir()
    refuse('empty-cache', 'missing or symlinked development directory', '--fingerprint',
           env={'HIRSEL_CACHE_DIR': str(empty_cache)})

    missing = work / 'absent'
    for name, file in [('missing-schema', export.GRANTS), ('missing-unit', export.ENTRY[0])]:
        path = source / file
        path.rename(missing)
        refuse(name, str(path), '--work', str(work / name))
        if (work / name).exists():
            raise ValueError(f'{name}: work directory created on refusal')
        missing.rename(path)

    fp = run_dev('--fingerprint')
    if fp.returncode or fp.stderr:
        raise ValueError(f'fingerprint failed: {fp}')
    baseline_fp = fp.stdout.strip()
    print('fingerprint', baseline_fp)

    records = []
    for name in ('first', 'repeat'):
        res = run_dev('--work', str(work / name))
        if res.returncode or res.stderr:
            raise ValueError(f'{name}: {res}')
        receipt = json.loads((work / name / 'receipt.json').read_bytes())
        records.append(receipt)
        print(name, receipt['key'], receipt['exporter']['produced'])
    first, repeat = records
    if first['key'] != repeat['key'] or first['identity'] != repeat['identity']:
        raise ValueError('input or structural plan changed on repeat')
    for stage in ('generator', 'exporter'):
        outputs = [checked(Path(r[stage]['output']), r[stage]['produced']) for r in records]
        if not export.bootstrap.identical(*outputs):
            raise ValueError(f'{stage} differs on repeat')
        export.kit.check_abi(outputs[0].read_bytes(), 'empty', stage)
        try:
            export.kit.check_abi(outputs[0].read_bytes(), 'full', stage)
        except ValueError:
            pass
        else:
            raise ValueError(f'{stage}: zero-import binary accepted under full ABI')
    if (work / 'first/binding.json').read_bytes() != (work / 'repeat/binding.json').read_bytes():
        raise ValueError('binding.json differs on repeat')
    if (work / 'first/schema-sources.json').read_bytes() != (work / 'repeat/schema-sources.json').read_bytes():
        raise ValueError('schema-sources.json differs on repeat')
    if (work / 'first/schema-sources.json').read_bytes() != export.schema_sources_bytes(source):
        raise ValueError('schema-sources.json differs from inventory payload')

    files = ('exporter/out',)
    def stage_binding(build_dir, dest):
        for name in ('binding.json', *files):
            target = dest / name
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(build_dir / name, target)
        return dest / 'binding.json'

    portable = stage_binding(work / 'first', work / 'inputs/package-projection')
    repeat_portable = stage_binding(work / 'repeat', work / 'repeat-inputs/package-projection')
    binding_digest = export.bootstrap.sha256(portable)
    check_host_controls(source, work, portable, repeat_portable, binding_digest, files)
    shutil.copyfile(work / 'host-projection.json', work / 'inputs/host-projection.json')

    edited = source / export.ENTRY[1]
    original_src = edited.read_bytes()
    edited.write_bytes(original_src + b'\n// edit\n')
    try:
        edited_fp = run_dev('--fingerprint').stdout.strip()
        if edited_fp == baseline_fp:
            raise ValueError('fingerprint did not change on source edit')
        edited_res = run_dev('--work', str(work / 'edited'))
        if edited_res.returncode:
            raise ValueError(f'edited build failed: {edited_res}')
        edited_receipt = json.loads((work / 'edited/receipt.json').read_bytes())
        if edited_receipt['key'] == first['key']:
            raise ValueError('build key did not change on source edit')
        print('source-edit', edited_fp, edited_receipt['key'])
    finally:
        edited.write_bytes(original_src)
    restored_fp = run_dev('--fingerprint').stdout.strip()
    if restored_fp != baseline_fp:
        raise ValueError('fingerprint did not recover after restoring source')
    print('source-restored', restored_fp)

    # Exercise the canonical Hirsel development cache with .buck2 absent and HIRSEL_BUCK2_STORE=off.
    from tools.compiler_cycle import development as dev_cycle

    real_producer = dev_cycle.state_path()
    priv_cache = work / 'dev-cache'
    (priv_cache / 'development').mkdir(parents=True)
    shutil.copytree(real_producer, priv_cache / 'development' / dev_cycle.PIN)
    dev_env = {'HIRSEL_CACHE_DIR': str(priv_cache), 'HIRSEL_BUCK2_STORE': 'off', 'PATH': '/nonexistent'}
    if (source / '.buck2').exists():
        raise ValueError('unexpected .buck2 in isolated source checkout')

    cold_json = run_dev('--json', env=dev_env)
    if cold_json.returncode or cold_json.stderr:
        raise ValueError(f'canonical cache cold build failed: {cold_json}')
    cached = json.loads(cold_json.stdout)
    entry_dir = Path(cached['dir'])
    if entry_dir != priv_cache / 'development' / 'config-export' / baseline_fp:
        raise ValueError(f'unexpected cache entry path: {entry_dir}')
    if (cached['pin']['sha256'] != first['exporter']['produced']
            or cached['pin']['generator'] != first['generator']['produced']
            or cached['pin']['sources'] != first['sources_sha256']
            or cached['binding_sha256'] != binding_digest):
        raise ValueError('canonical cache artifacts differ from cold build')
    exp_ino = Path(cached['exporter']).stat().st_ino
    gen_ino = Path(cached['generator']).stat().st_ino
    src_ino = Path(cached['sources']).stat().st_ino

    warm_exp = run_dev(env=dev_env)
    warm_gen = run_dev('--generator', env=dev_env)
    warm_src = run_dev('--sources', env=dev_env)
    warm_bind = run_dev('--binding', env=dev_env)
    if (warm_exp.returncode or warm_exp.stdout.strip() != cached['exporter']
            or warm_gen.returncode or warm_gen.stdout.strip() != cached['generator']
            or warm_src.returncode or warm_src.stdout.strip() != cached['sources']
            or warm_bind.returncode or warm_bind.stdout.strip() != f"{cached['binding']} {binding_digest}"
            or Path(cached['exporter']).stat().st_ino != exp_ino
            or Path(cached['generator']).stat().st_ino != gen_ino
            or Path(cached['sources']).stat().st_ino != src_ino
            or (source / '.buck2').exists()):
        raise ValueError('warm canonical cache reuse failed')
    cached_proj = work / 'cached-projections.json'
    proj_res = run_dev('--projections', str(cached_proj), '--root', str(ROOT),
                       env={**dev_env, 'PATH': '/usr/bin:/bin'})
    if proj_res.returncode or proj_res.stdout.strip() != str(cached_proj):
        raise ValueError(f'development --projections failed: {proj_res}')
    if cached_proj.read_bytes() != (work / 'config-projections.json').read_bytes():
        raise ValueError('development --projections differs from offline corpus')
    print('canonical-cache-warm', entry_dir.name, cached['pin']['sha256'], cached['pin']['generator'])

    # Refusals for bad or substituted inputs in the canonical cache.
    for label, rel, mode, mutate, reason in [
        ('cache-writable-exporter', 'exporter/out', 0o555, lambda p: p.chmod(0o755), 'writable cached exporter'),
        ('cache-altered-exporter', 'exporter/out', 0o555, lambda p: (p.chmod(0o700), p.write_bytes(p.read_bytes()[:-1]), p.chmod(0o555)), 'cached exporter differs'),
        ('cache-altered-generator', 'generator/out', 0o555, lambda p: (p.chmod(0o700), p.write_bytes(p.read_bytes()[:-1]), p.chmod(0o555)), 'cached generator differs'),
        ('cache-altered-sources', 'schema-sources.json', 0o444, lambda p: (p.chmod(0o600), p.write_bytes(p.read_bytes() + b' '), p.chmod(0o444)), 'cached schema sources differ'),
        ('cache-altered-binding', 'binding.json', 0o444, lambda p: (p.chmod(0o600), p.write_bytes(p.read_bytes() + b' '), p.chmod(0o444)), 'binding differs from pin'),
        ('cache-altered-pin', 'pin.json', 0o444, lambda p: (p.chmod(0o600), p.write_bytes(b'{}\n'), p.chmod(0o444)), 'invalid cached exporter pin'),
        ('cache-altered-receipt', 'receipt.json', 0o444, lambda p: (p.chmod(0o600), p.write_bytes(b'{}\n'), p.chmod(0o444)), 'invalid cached exporter receipt'),
        ('cache-missing-generator', 'generator/out', 0o555, lambda p: p.unlink(), 'missing, symlinked, or writable cached generator'),
    ]:
        victim = entry_dir / rel
        saved = victim.read_bytes()
        try:
            mutate(victim)
            refuse(label, reason, '--json', env=dev_env)
        finally:
            if victim.exists() or victim.is_symlink():
                victim.chmod(0o700)
                victim.unlink()
            victim.write_bytes(saved)
            victim.chmod(mode)

    moved = work / 'saved-entry'
    entry_dir.rename(moved)
    try:
        entry_dir.symlink_to(moved)
        refuse('cache-symlink-entry', 'missing or symlinked cached exporter directory', '--json', env=dev_env)
    finally:
        entry_dir.unlink()
        moved.rename(entry_dir)

    prod_comp = priv_cache / 'development' / dev_cycle.PIN / 'producer' / 'compiler'
    saved_comp = prod_comp.read_bytes()
    try:
        prod_comp.chmod(0o700)
        prod_comp.write_bytes(saved_comp[:-1])
        prod_comp.chmod(0o500)
        refuse('cache-altered-producer', 'no longer matches', '--json', env=dev_env)
    finally:
        prod_comp.chmod(0o700)
        prod_comp.write_bytes(saved_comp)
        prod_comp.chmod(0o500)

    # Confirm recovery after restoring all tampered files.
    recovered = run_dev('--json', env=dev_env)
    if recovered.returncode or json.loads(recovered.stdout) != cached:
        raise ValueError(f'canonical cache did not recover after restore: {recovered}')
    print('canonical-cache-controls-passed')


def check_packages(work, reference):
    """Use one cold build's digest with only the other build's portable package files."""
    digest = export.bootstrap.sha256(work / 'first/binding.json')
    meta = json.loads((work / 'first/binding.json').read_bytes())
    files = list(meta['files'])
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        for name in ['binding.json', *files]:
            (base / name).parent.mkdir(exist_ok=True)
            shutil.copyfile(work / 'repeat' / name, base / name)

        def command(directory, pin=digest):
            return export._exporter_command(Path(directory), base / 'binding.json', pin)

        with tempfile.TemporaryDirectory() as directory:
            reader = command(directory)
            for name in ('hirsel-compiler', 'hirsel-source', 'hirsel-guest-eval'):
                raw = (ROOT / 'compiler' / name / 'hirsel.hcfg').read_bytes()
                rust = subprocess.run([reference, 'pkg_v1.Package', '/dev/stdin'],
                                      input=raw, capture_output=True, check=True)
                result = subprocess.run([*reader, '--package-input', '/dev/stdin'],
                                        input=raw, capture_output=True, check=True)
                row = json.loads(result.stdout)
                for field, (start, end, left, right) in row.pop('fields').items():
                    if not raw[start:end].startswith(field.encode()) or not start < left < right <= end:
                        raise ValueError(f'{name}: incorrect {field} span')
                extra = row.pop('test_dependencies', None)
                if name == 'hirsel-compiler' and (not extra or b'"evaluator"' not in raw[slice(*extra)]):
                    raise ValueError('missing test dependency range')
                if row != json.loads(rust.stdout) or result.stderr:
                    raise ValueError(f'{name}: package projection differs from Rust')

        def refuse(reason, pin=digest):
            with tempfile.TemporaryDirectory() as directory:
                try:
                    command(directory, pin)
                except export.bootstrap.Refused as error:
                    if reason not in str(error):
                        raise
                else:
                    raise ValueError(f'expected refusal: {reason}')

        refuse('differs from pin', '0' * 64)
        for name in files:
            path = base / name
            data = path.read_bytes()
            path.unlink()
            refuse(f'missing bootstrap projection input: {path}')
            path.write_bytes(data[:-1])
            refuse(f'changed bootstrap projection input: {path}')
            path.write_bytes(data)
        binding = base / 'binding.json'
        malformed = json.loads(binding.read_bytes())
        malformed['files']['runtime/extra'] = digest
        binding.write_text(json.dumps(malformed, sort_keys=True) + '\n')
        refuse('invalid bootstrap projection binding', export.bootstrap.sha256(binding))
    print('three package projections, missing/changed files and pin controls passed', digest)


def compare(args):
    receipt = json.loads((args.work / 'first/receipt.json').read_bytes())
    binary = checked(args.work.resolve() / 'first/exporter/out', receipt['exporter']['produced'])
    reference = args.reference.resolve()
    if reference.samefile(binary):
        raise ValueError('expected an independent reference')

    check_packages(args.work, reference)

    def check(request):
        expected = export.emit(reference, request)
        actual = export.emit(binary, request)
        if not expected or actual != expected:
            raise ValueError(f'projection mismatch: {[k for k in request if actual[k] != expected[k]]}')
        return actual

    request = export.corpus_inputs(ROOT)
    auto = check(request)
    explicit = {json.loads(row['stdout'])['root'] + '/' + key.split('/')[1]: request[key]
                for key, row in auto.items() if not row['status']}
    check(explicit)
    output = args.work / 'config-projections.json'
    if output.read_bytes() != (json.dumps(auto, sort_keys=True) + '\n').encode():
        raise ValueError('offline corpus differs from emitter')
    host_data = (ROOT / HOST).read_bytes()
    host_key = export.kit.hcfg.projection_key(export.HOST_ROOT, host_data)
    host_expected = (json.dumps(check({host_key: host_data.hex()}), sort_keys=True) + '\n').encode()
    if (args.work / 'host-projection.json').read_bytes() != host_expected:
        raise ValueError('offline host projection differs from reference')
    print(len(auto), 'auto,', len(explicit), 'explicit, reference', export.bootstrap.sha256(reference))

    package = (b'pkg_v1.Package(name:"local/demo",version:"1.0.0",description:Some(""),'
               b'charge:ChargeV1,sources:[],dependencies:[])')
    workspace = b'pkg_v1.Workspace(members: [])'
    cases = [
        ('--auto', package, 0),
        ('pkg_v1.Package', package.replace(b'pkg_v1.', b'pkg_v1. // schema\n'), 0),
        ('pkg_v1.Package', workspace, 1),
        ('unknown.Root', workspace, 1),
        ('--auto', b'pkg_v1.Workspace(members: [], unrelated: 42)', 1),
        ('--auto', b'pkg_v1.Workspace(membres: [])', 1),
        ('--auto', b'pkg_v1.Workspace(members: [], members: [])', 1),
        ('--auto', b'pkg_v1.Workspace(members: [false])', 1),
        ('--auto', b'pkg_v1.Workspace()', 1),
        ('--auto', b'pkg_v1.Workspace(members: [)', 1),
        ('--auto', b'\xff', 1),
        ('--auto', package.replace(b'sources:[]', br'sources:[("a","b"),("\x61","x")]'), 1),
        ('--auto', workspace.ljust(1 << 20), 0),
        ('--auto', workspace.ljust((1 << 20) + 1), 1),
    ]
    for n in (63, 127, 128):
        cases.append(('--auto', b'pkg_v1.Workspace(members: ' + b'(' * n + b'[]' + b')' * n + b')', 1))
    for mode, data, status in cases:
        key = export.kit.hcfg.projection_key(mode, data)
        row = check({key: data.hex()})[key]
        if row['status'] != status or bool(row['stdout']) == bool(status) or bool(row['stderr']) != bool(status):
            raise ValueError(f'{key}: unexpected outcome {row}')
    for path, status in [(HOST, 0), ('no-such-input.hcfg', 1)]:
        def file_result(tool):
            r = subprocess.run([tool, '--auto', path], cwd=ROOT, capture_output=True, input=b'')
            return r.returncode, r.stdout, r.stderr
        actual = file_result(binary)
        if actual != file_result(reference) or actual[0] != status:
            raise ValueError(f'{path}: file projection differs')
    print(len(cases), 'stdin controls and 2 file controls passed')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(required=True)
    sub.add_parser('cold', parents=[export.arguments()], add_help=False).set_defaults(run=cold)
    dev = sub.add_parser('development')
    dev.add_argument('--work', type=Path, required=True)
    dev.set_defaults(run=development)
    comparison = sub.add_parser('compare')
    comparison.add_argument('--work', type=Path, required=True)
    comparison.add_argument('--reference', type=Path, required=True)
    comparison.set_defaults(run=compare)
    options = parser.parse_args()
    options.run(options)
