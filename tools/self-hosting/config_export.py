"""Build the private structural exporter from a pinned, registered-shell development C3."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import bootstrap
import bootstrap_kit as kit


ROOT = bootstrap.ROOT
HOST = 'crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg'
HOST_ROOT = 'product_v1.HostInventoryV1'
HEX64 = re.compile('[0-9a-f]{64}')
EXPORT = 'tools/self-hosting/config-export'
BASE = 'crates/hirsel-config-schema/schemas'
READER = [('source.lex', 'compiler/hirsel-source/lex.hirsel'),
          ('source.number', 'compiler/hirsel-source/number.hirsel'),
          ('source.hcfg', 'compiler/hirsel-source/hcfg.hirsel'),
          ('source.hcfg', 'compiler/hirsel-source/keys.hirsel'),
          ('std.sha256', 'core/std/sha256.hirsel')]
GUEST = {
    'hook_ops': ('crypto', 'digests', 'hook_ops', 'signatures', 'storage', 'cleanup', 'sink',
                 'machine', 'guest_image', 'packed', 'maps', 'scalar', 'vectors', 'stream'),
    'ml_verify': ('ml_verify',),
    'hook_kernel': ('argon2_kernel',),
    'hook_blake': ('argon2_blake',),
    'hook_block': ('argon2_block',),
    'meter': ('meter',),
    'exec': ('exec',),
    'guest': ('guest',),
    'validate': ('origins', 'validate'),
    'plan': ('plan',),
    'witness': ('witness',),
    'decode': ('decode',),
}
GRANTS = f'{BASE}/grants.hirsel'
SCHEMAS = {
    'pkg_v1': (('Package', 'Workspace', 'VectorTests', 'Lock', 'EdgePolicy', 'SavedAssets'),
               (f'{BASE}/pkg_v1.hirsel', 'core/std/lock-schema.hirsel',
                'core/programs/runner/edge-policy-schema.hirsel', GRANTS)),
    'registry': (('Settings',), ('core/programs/registry_policy/policy-schema.hirsel',)),
    'user_v1': (('Config',), (f'{BASE}/user_v1.hirsel', GRANTS)),
    'host_v1': (('Host', 'FleetDnsSteering', 'Decision', 'Network', 'DevSession', 'ResidentSession', 'PackSession'),
                (f'{BASE}/host_v1.hirsel', 'core/programs/platform/host-settings.hirsel', GRANTS)),
    'exec_v1': (('Policy',), (f'{BASE}/exec_v1.hirsel',)),
    'runner_profile_v1': (('RunnerProfileV1',), (f'{BASE}/runner_profile_v1.hirsel',)),
    'product_v1': (('Product', 'HostInventoryV1'), (f'{BASE}/product_v1.hirsel', GRANTS)),
    'toolchain_v1': (('Packages',), (f'{BASE}/toolchain_v1.hirsel',)),
    'workloads_v1': (('Config',), (f'{BASE}/workloads_v1.hirsel', GRANTS)),
}
GENERATOR = READER + [('source.syntax', f'compiler/hirsel-source/{file}.hirsel')
                      for file in ('syntax', 'syntax_items', 'syntax_copy')]
SCHEMA_ENTRY = [f'{EXPORT}/schema.hirsel', f'{EXPORT}/typed.hirsel', f'{EXPORT}/identity.hirsel']
EXPORTER = READER + [
    ('std.float', f'core/std/{file}.hirsel') for file in ('float-ieee', 'float-math', 'float')
] + [('core.sha3', 'core/core/sha3.hirsel')] + [
    (module, f'compiler/hirsel-guest-eval/{file}.hirsel') for module, files in GUEST.items() for file in files
] + [(module, f'{EXPORT}/{file}.hirsel') for module, file in (
    ('source.hcfg', 'root'), ('plan', 'open'), ('validate', 'structure'))]
ENTRY = [f'{EXPORT}/project.hirsel', f'{EXPORT}/main.hirsel']


def sha(data):
    return hashlib.sha256(data).hexdigest()


def predecessor(args):
    record = args.receipt.read_bytes()
    if sha(record) != args.receipt_sha256:
        raise ValueError('predecessor receipt differs from pin')
    receipt = json.loads(record)
    abi = receipt['host_abi']
    c2, c3, again = receipt['stages'][1:]
    pin = c3['target']
    if (sys.platform != 'linux' or os.uname().machine != 'x86_64' or pin['triple'] != kit.TRIPLE
            or abi['glibc'] != '2.28' or abi['interpreter'] != kit.LOADER
            or not set(kit.LIBRARIES) <= set(abi['shared_libraries'])):
        raise ValueError('incompatible predecessor host')
    if ([s['stage'] for s in (c2, c3, again)] != ['c2', 'c3', 'c3-again']
            or any(s['rc'] or s['produced'] != c3['produced'] or s['target'] != pin for s in (c2, c3, again))
            or again['ran'] != c3['produced'] or again['producer'] != pin):
        raise ValueError('expected verified C3 fixed point')
    shell = args.shell.read_bytes()
    if sha(shell) != receipt['shell']['sha256'] or len(shell) != receipt['shell']['bytes']:
        raise ValueError('registered shell differs from predecessor')
    profile = kit.shell_abi(shell, receipt['shell']['descriptor'])
    if 'abi' in pin and pin['abi'] != profile:
        raise ValueError('shell ABI profile differs from predecessor')
    binding = kit.Binding(pin['origin'], pin['inventory'], *kit.runtime(args.runtime), abi=profile)
    if binding.archive != pin['runtime']:
        raise ValueError('runtime differs from predecessor')
    if bootstrap.sha256(args.seed) != c3['produced']:
        raise ValueError('seed differs from predecessor')
    return (shell, receipt['shell']['descriptor']), binding, c3['produced']


def compile_units(work, name, seed, digest, shell, runtime, units, grants=()):
    inputs = bootstrap.freeze_layout(shell, [*grants, *(f'{unit}:{len(data)}' for unit, data in units)],
                                     b''.join(data for _, data in units), work / f'{name}.stdin')
    stage = bootstrap.run_stage(work, name, seed, digest, dict(inputs, producer=runtime, target=runtime), '2G', 300)
    kit.check_abi(Path(stage['output']).read_bytes(), runtime['pin']['abi'], name)
    return dict(stage, **inputs)


def generate(work, generator, runtime, files):
    plans = {}
    for module, (roots, paths) in SCHEMAS.items():
        source = b'\n'.join(files[path] for path in paths)
        path = work / f'{module}.source'
        path.write_bytes(source)
        path.chmod(0o444)
        for root in roots:
            name = f'{module}.{root}'
            stage, program, _ = bootstrap._store(work, name, generator['output'], generator['produced'])
            try:
                inputs = dict(stdin=str(path), sha256=sha(source), producer=runtime, args=[module, root])
                rc, _ = bootstrap._sandboxed(stage, name, program, inputs, '2G', 300)
            finally:
                program.unlink()
            plan = (stage / 'out').read_bytes()
            if rc or not plan:
                raise ValueError(f'{name}: generator exit {rc}: {(stage / "stderr").read_text()}')
            plans[name] = plan
    return plans


def catalog(plans):
    rows = ['fn catalog(root: String) -> Option[Bytes] {', '    match root {']
    for name, plan in plans.items():
        data = ''.join(chr(b) if 32 <= b < 127 and b not in (34, 92) else f'\\x{b:02x}' for b in plan)
        rows.append(f'        "{name}" => Some(b"{data}"),')
    return ('\n'.join(rows) + '\n        _ => None,\n    }\n}\n').encode()


def inventory():
    return dict.fromkeys([path for _, path in GENERATOR + EXPORTER] + SCHEMA_ENTRY + ENTRY
                         + [path for _, paths in SCHEMAS.values() for path in paths])


def build(args):
    shell, binding, digest = predecessor(args)
    files = {path: (ROOT / path).read_bytes() for path in inventory()}
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    runtime = binding.freeze(work / 'runtime')
    units = [(unit, files[path]) for unit, path in GENERATOR]
    units.append(('main', b'\n'.join(files[path] for path in SCHEMA_ENTRY)))
    generator = compile_units(work, 'generator', args.seed, digest, shell, runtime, units)
    plans = generate(work, generator, runtime, files)
    units = [(unit, files[path]) for unit, path in EXPORTER]
    units.append(('main', catalog(plans) + b'\n'.join(files[path] for path in ENTRY)))
    exporter = compile_units(work, 'exporter', args.seed, digest, shell, runtime, units,
                             ('--grant', 'ReadOnlyDir=.'))
    identity = dict(protocol='standalone.config-export.v1', predecessor=args.receipt_sha256,
                    host=runtime['pin'], shell=sha(shell[0]), descriptor=shell[1], seed=digest,
                    sources=[(p, sha(b)) for p, b in files.items()], plans=[(p, sha(b)) for p, b in plans.items()],
                    stages=[(s['args'], s['sha256']) for s in (generator, exporter)])
    result = dict(identity=identity, key=sha(json.dumps(identity, sort_keys=True).encode()),
                  generator=generator, exporter=exporter, runtime=runtime)
    # Bind only portable names and content. The local receipt also contains scratch paths and timings.
    objects = {'exporter/out': exporter['produced']}
    objects.update({f"runtime/{Path(obj['path']).name}": obj['sha256'] for obj in runtime['objects']})
    if objects.keys() != bootstrap.PROJECTION_FILES.keys():
        raise ValueError('incomplete package projection runtime')
    manifest = dict(version=1, producer_sha256=result['key'], files=objects)
    (work / 'binding.json').write_text(json.dumps(manifest, sort_keys=True) + '\n')
    (work / 'receipt.json').write_text(json.dumps(result, indent=2) + '\n')
    return result


def emit(exporter, request):
    command = [exporter] if isinstance(exporter, (str, os.PathLike)) else list(exporter)
    records = {}
    for key, contents in request.items():
        expected, _ = key.split('/', 1)
        result = subprocess.run([*command, expected, '/dev/stdin'], input=bytes.fromhex(contents),
                                capture_output=True, env={})
        records[key] = {'status': result.returncode, 'stdout': result.stdout.decode(),
                        'stderr': result.stderr.decode()}
    return records


def corpus_inputs(root=ROOT):
    tools = str(ROOT / 'tools')
    if tools not in sys.path:
        sys.path.insert(0, tools)
    from check_boundaries import package_manifests
    from check_file_lengths import git_paths, snapshot

    paths = git_paths(root, 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', '*.hcfg')
    files = snapshot(root, None, set(paths))
    staged = package_manifests(root, staged=True)
    return {kit.hcfg.projection_key('--auto', data): data.hex()
            for data in (*files.values(), *staged.values())}


def _regular_file(path, label):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise bootstrap.Refused(f'missing or redirected {label}: {path}')
    return path


def _canonical(records):
    return (json.dumps(records, sort_keys=True, allow_nan=False) + '\n').encode()


def _host_bytes(binding, binding_sha256, inventory):
    source = _regular_file(inventory, 'host inventory').read_bytes()
    key = kit.hcfg.projection_key(HOST_ROOT, source)
    with tempfile.TemporaryDirectory() as scratch:
        command = bootstrap.projection_command(Path(scratch), Path(binding), binding_sha256)
        row = emit(command, {key: source.hex()})[key]
    if row['status'] or row['stderr']:
        raise bootstrap.Refused(f'{inventory}: host projection failed: {row["stderr"].strip()}')
    kit.hcfg.validate(inventory, HOST_ROOT, json.loads(row['stdout']))
    return _canonical({key: row})


def project_host(binding, binding_sha256, output, *, inventory=None):
    raw = _host_bytes(binding, binding_sha256, ROOT / HOST if inventory is None else inventory)
    output = Path(output)
    with output.open('xb') as handle:
        handle.write(raw)
    output.chmod(0o444)
    return sha(raw)


def check_host_projection(path, expected_sha256, *, inventory=None, binding=None, binding_sha256=None):
    path = Path(path)
    if not path.is_absolute() or path.is_symlink() or not path.is_file() or path.resolve() != path:
        raise bootstrap.Refused(f'missing or redirected host projection: {path}')
    if not isinstance(expected_sha256, str) or not HEX64.fullmatch(expected_sha256):
        raise bootstrap.Refused('invalid host projection digest')
    raw = path.read_bytes()
    if sha(raw) != expected_sha256:
        raise bootstrap.Refused('host projection differs from pin')
    try:
        records = json.loads(raw)
    except ValueError as exc:
        raise bootstrap.Refused('invalid host projection') from exc
    inventory = _regular_file(ROOT / HOST if inventory is None else inventory, 'host inventory')
    key = kit.hcfg.projection_key(HOST_ROOT, inventory.read_bytes())
    try:
        canonical = isinstance(records, dict) and raw == _canonical(records)
    except (TypeError, ValueError):
        canonical = False
    if not canonical:
        raise bootstrap.Refused('invalid host projection')
    if set(records) != {key}:
        raise bootstrap.Refused(f'host projection does not match {inventory}')
    row = records[key]
    if (not isinstance(row, dict) or set(row) != {'status', 'stdout', 'stderr'}
            or type(row['status']) is not int or row['status'] != 0
            or not isinstance(row['stdout'], str) or row['stderr'] != ''):
        raise bootstrap.Refused('invalid host projection record')
    try:
        document = kit.hcfg.validate(inventory, HOST_ROOT, json.loads(row['stdout']))
    except (KeyError, TypeError, ValueError) as exc:
        raise bootstrap.Refused('invalid host projection document') from exc
    if not isinstance(document.get('schema_digest'), str) or not HEX64.fullmatch(document['schema_digest']):
        raise bootstrap.Refused('invalid host projection schema digest')
    if binding is not None or binding_sha256 is not None:
        if not binding or not binding_sha256:
            raise bootstrap.Refused('missing package projection binding for host verification')
        if _host_bytes(binding, binding_sha256, inventory) != raw:
            raise bootstrap.Refused('host projection differs from verified exporter')
    return document


def project_corpus(binding, binding_sha256, output, *, root=ROOT):
    request = corpus_inputs(root)
    with tempfile.TemporaryDirectory() as scratch:
        command = bootstrap.projection_command(Path(scratch), Path(binding), binding_sha256)
        records = emit(command, request)
    raw = _canonical(records)
    output = Path(output)
    with output.open('xb') as handle:
        handle.write(raw)
    output.chmod(0o444)
    return sha(raw), len(records)


def _add_binding(parser):
    parser.add_argument('--binding', required=True, type=Path, help='package projection binding.json')
    parser.add_argument('--binding-sha256', required=True, help='expected SHA-256 of binding.json')


def arguments():
    parser = argparse.ArgumentParser(description=__doc__)
    for name, description in (
        ('receipt', 'verified development bootstrap receipt'),
        ('seed', 'the receipt’s C3 executable'),
        ('shell', 'registered shell bytes for the same target'),
        ('runtime', 'the pinned glibc:amd64 package used by C3'),
        ('work', 'fresh output directory'),
    ):
        parser.add_argument('--' + name, required=True, type=Path, help=description)
    parser.add_argument('--receipt-sha256', required=True)
    return parser


def main(argv=None):
    argv = sys.argv[1:] if argv is None else list(argv)
    if argv[:1] == ['host']:
        parser = argparse.ArgumentParser(description='Emit the canonical host inventory projection.')
        _add_binding(parser)
        parser.add_argument('--output', required=True, type=Path, help='new host projection path')
        parser.add_argument('--inventory', type=Path, default=None, help='host-inventory-v1.hcfg path')
        args = parser.parse_args(argv[1:])
        print(project_host(args.binding, args.binding_sha256, args.output, inventory=args.inventory))
    elif argv[:1] == ['verify-host']:
        parser = argparse.ArgumentParser(description='Verify a host inventory projection.')
        parser.add_argument('--projection', required=True, type=Path, help='host projection JSON path')
        parser.add_argument('--projection-sha256', required=True, help='expected SHA-256 of the host projection')
        parser.add_argument('--inventory', type=Path, default=None, help='host-inventory-v1.hcfg path')
        parser.add_argument('--binding', type=Path, default=None, help='package projection binding.json')
        parser.add_argument('--binding-sha256', default=None, help='expected SHA-256 of binding.json')
        args = parser.parse_args(argv[1:])
        check_host_projection(args.projection, args.projection_sha256, inventory=args.inventory,
                              binding=args.binding, binding_sha256=args.binding_sha256)
        print(args.projection_sha256)
    elif argv[:1] == ['corpus']:
        parser = argparse.ArgumentParser(description='Emit projections for the repository config corpus.')
        _add_binding(parser)
        parser.add_argument('--output', required=True, type=Path, help='new config projections path')
        parser.add_argument('--root', type=Path, default=ROOT, help='checkout root')
        args = parser.parse_args(argv[1:])
        digest, count = project_corpus(args.binding, args.binding_sha256, args.output, root=args.root)
        print(count, digest)
    else:
        print(build(arguments().parse_args(argv))['exporter']['output'])


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, bootstrap.Refused) as error:
        sys.exit(f'config export: {error}')
