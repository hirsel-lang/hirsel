"""Build the private structural exporter from a pinned, registered-shell development C3."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import sys

import bootstrap
import bootstrap_kit as kit


ROOT = bootstrap.ROOT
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
                      for file in ('syntax', 'syntax_items', 'syntax_copy')] + [('main', f'{EXPORT}/schema.hirsel')]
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
    binding = kit.Binding(pin['origin'], pin['inventory'], *kit.runtime(args.runtime))
    if binding.archive != pin['runtime']:
        raise ValueError('runtime differs from predecessor')
    if bootstrap.sha256(args.seed) != c3['produced']:
        raise ValueError('seed differs from predecessor')
    return (shell, receipt['shell']['descriptor']), binding, c3['produced']


def compile_units(work, name, seed, digest, shell, runtime, units, grants=()):
    inputs = bootstrap.freeze_layout(shell, [*grants, *(f'{unit}:{len(data)}' for unit, data in units)],
                                     b''.join(data for _, data in units), work / f'{name}.stdin')
    stage = bootstrap.run_stage(work, name, seed, digest, dict(inputs, producer=runtime, target=runtime), '2G', 300)
    kit.check_abi(Path(stage['output']).read_bytes(), True, name)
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
    return dict.fromkeys([path for _, path in GENERATOR + EXPORTER] + ENTRY
                         + [path for _, paths in SCHEMAS.values() for path in paths])


def build(args):
    shell, binding, digest = predecessor(args)
    files = {path: (ROOT / path).read_bytes() for path in inventory()}
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    runtime = binding.freeze(work / 'runtime')
    generator = compile_units(work, 'generator', args.seed, digest, shell, runtime,
                              [(unit, files[path]) for unit, path in GENERATOR])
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


if __name__ == '__main__':
    try:
        print(build(arguments().parse_args())['exporter']['output'])
    except (OSError, ValueError, bootstrap.Refused) as error:
        sys.exit(f'config export: {error}')
