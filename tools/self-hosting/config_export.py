"""Build the private structural exporter from a pinned, registered-shell development C3."""

import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import bootstrap
import bootstrap_kit as kit


ROOT = bootstrap.ROOT
HOST = 'crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg'
HOST_ROOT = 'product_v1.HostInventoryV1'
ZERO_IMPORT_ABI = 'linux-x86_64-libc-only'
HEX64 = re.compile('[0-9a-f]{64}')
DRIVER = ('tools/self-hosting/config_export.py', 'tools/self-hosting/bootstrap.py',
          'tools/self-hosting/bootstrap_kit.py', 'tools/self-hosting/empty_shell_laws.py',
          'tools/lib/deb_unpack.py', 'tools/lib/__init__.py', 'tools/lib/hcfg.py',
          'tools/native-toolchain/native.lock.json')
DEVELOPMENT_DRIVER = ('tools/self-hosting/config_export.py', 'tools/self-hosting/bootstrap.py',
                      'tools/self-hosting/bootstrap_kit.py', 'tools/self-hosting/empty_shell_laws.py',
                      'tools/lib/deb_unpack.py', 'tools/lib/__init__.py', 'tools/lib/atomic.py',
                      'tools/lib/hashutil.py', 'tools/lib/hcfg.py',
                      'tools/compiler_cycle/__init__.py', 'tools/compiler_cycle/cache.py',
                      'tools/compiler_cycle/declared.py', 'tools/compiler_cycle/development.py',
                      'tools/compiler_cycle/errors.py', 'tools/compiler_cycle/producer.py',
                      'tools/compiler_cycle/seed.py', 'tools/compiler_cycle/session.py')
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
                      for file in ('syntax', 'syntax_items', 'syntax_wire', 'syntax_copy')]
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
    tools = str(Path(root) / 'tools')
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


def schema_sources_payload(files):
    return _canonical({
        module: [[Path(path).name, files[path].decode('utf-8')] for path in paths]
        for module, (_, paths) in SCHEMAS.items()
    })


def schema_sources_bytes(root=ROOT):
    root = Path(root)
    files = {path: (root / path).read_bytes() for _, paths in SCHEMAS.values() for path in paths}
    return schema_sources_payload(files)


def _check_empty_abi(data, role):
    try:
        kit.check_abi(data, 'empty', role)
    except ValueError as exc:
        raise bootstrap.Refused(str(exc)) from None


def _layout_development(work, name, loaded, units, flags=()):
    from tools.compiler_cycle import producer
    from tools.compiler_cycle.errors import Refused as CycleRefused

    stage = Path(work) / name
    stage.mkdir()
    dest = stage / 'out'
    digest = loaded['record']['producer_sha256']
    try:
        row = producer.fresh_layout(loaded['path'], loaded['kit'], units, dest,
                                    expected_sha256=digest, flags=flags)
    except CycleRefused as exc:
        raise bootstrap.Refused(f'stage {name}: {exc}') from None
    (stage / 'stderr').write_text(row['stderr'], encoding='utf-8')
    if row['rc']:
        raise bootstrap.Refused(f'stage {name}: exit {row["rc"]}: {row["stderr"].strip()}')
    _check_empty_abi(dest.read_bytes(), name)
    return dict(stage=name, ran=digest, rc=0, produced=row['candidate_sha256'],
                bytes=row['candidate_bytes'], output=str(dest), flags=list(flags))


def _generate_isolated(generator, files):
    from tools.compiler_cycle.session import isolated_command

    plans = {}
    binary = Path(generator['output'])
    expected = generator['produced']
    for module, (roots, paths) in SCHEMAS.items():
        source = b'\n'.join(files[path] for path in paths)
        for root in roots:
            name = f'{module}.{root}'
            if bootstrap.sha256(binary) != expected:
                raise bootstrap.Refused(f'{name}: generator changed')
            result = subprocess.run([*isolated_command(binary), module, root], input=source,
                                    capture_output=True, env={})
            if result.returncode or result.stderr or not result.stdout:
                raise bootstrap.Refused(
                    f'{name}: generator exit {result.returncode}: {result.stderr.decode(errors="replace").strip()}')
            plans[name] = result.stdout
    return plans


def fingerprint_development():
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused as CycleRefused

    try:
        with tempfile.TemporaryDirectory() as tmp:
            loaded = development.open_development(Path(tmp))
            shell, descriptor = loaded['kit']
            if kit.shell_abi(shell, descriptor) != 'empty':
                raise bootstrap.Refused('development shell is not the empty-import profile')
    except (CycleRefused, ValueError) as exc:
        raise bootstrap.Refused(str(exc)) from None
    return sha(json.dumps([development.PIN, [(p, bootstrap.sha256(ROOT / p))
                                             for p in (*DEVELOPMENT_DRIVER, *inventory())]]).encode())


def build_development(work):
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused as CycleRefused

    work = Path(work).resolve()
    files = {path: (ROOT / path).read_bytes() for path in inventory()}
    parent = work.parent if work.parent.is_dir() else None
    with tempfile.TemporaryDirectory(dir=parent) as snap:
        try:
            loaded = development.open_development(Path(snap))
            shell, descriptor = loaded['kit']
            if kit.shell_abi(shell, descriptor) != 'empty':
                raise bootstrap.Refused('development shell is not the empty-import profile')
        except (CycleRefused, ValueError) as exc:
            raise bootstrap.Refused(str(exc)) from None
        _check_empty_abi(loaded['path'].read_bytes(), 'producer compiler')
        work.mkdir(mode=0o700)
        try:
            gen_units = [(unit, files[path]) for unit, path in GENERATOR]
            gen_units.append(('main', b'\n'.join(files[path] for path in SCHEMA_ENTRY)))
            generator = _layout_development(work, 'generator', loaded, gen_units)
            plans = _generate_isolated(generator, files)
            exp_units = [(unit, files[path]) for unit, path in EXPORTER]
            exp_units.append(('main', catalog(plans) + b'\n'.join(files[path] for path in ENTRY)))
            exporter = _layout_development(work, 'exporter', loaded, exp_units, ('--grant', 'ReadOnlyDir=.'))
        except BaseException:
            if work.exists():
                shutil.rmtree(work)
            raise
    sources_bytes = schema_sources_payload(files)
    sources_sha256 = sha(sources_bytes)
    digest = loaded['record']['producer_sha256']
    identity = dict(protocol='standalone.config-export.v2', abi=ZERO_IMPORT_ABI,
                    producer_pin=development.PIN, shell=sha(shell), descriptor=descriptor, seed=digest,
                    sources=[(p, sha(b)) for p, b in files.items()], plans=[(p, sha(b)) for p, b in plans.items()],
                    stages=[(s['stage'], s['flags'], s['produced']) for s in (generator, exporter)])
    result = dict(identity=identity, key=sha(_canonical(identity)), generator=generator, exporter=exporter,
                  sources_sha256=sources_sha256)
    manifest = dict(version=2, abi=ZERO_IMPORT_ABI, producer_sha256=result['key'],
                    files={'exporter/out': exporter['produced']})
    (work / 'binding.json').write_bytes(_canonical(manifest))
    (work / 'schema-sources.json').write_bytes(sources_bytes)
    (work / 'receipt.json').write_text(json.dumps(result, indent=2) + '\n')
    return result


def _immutable_file(path, label, *, executable=False):
    path = Path(path)
    if path.is_symlink() or not path.is_file() or (path.stat().st_mode & 0o222) != 0:
        raise bootstrap.Refused(f'missing, symlinked, or writable {label}: {path}')
    if executable and not os.access(path, os.X_OK):
        raise bootstrap.Refused(f'non-executable {label}: {path}')
    return path


def _verify_cached_development(entry, identity):
    entry = Path(entry)
    if entry.is_symlink() or not entry.is_dir():
        raise bootstrap.Refused(f'missing or symlinked cached exporter directory: {entry}')
    pin_path = _immutable_file(entry / 'pin.json', 'cached exporter pin')
    pin_bytes = pin_path.read_bytes()
    try:
        pin = json.loads(pin_bytes)
    except ValueError as exc:
        raise bootstrap.Refused('invalid cached exporter pin') from exc
    if (not isinstance(pin, dict) or set(pin) != {'binding', 'generator', 'inputs', 'key', 'sha256', 'sources'}
            or any(not isinstance(v, str) or not HEX64.fullmatch(v) for v in pin.values())
            or pin['inputs'] != identity or pin_bytes != _canonical(pin)):
        raise bootstrap.Refused('invalid cached exporter pin')
    binding_path = _immutable_file(entry / 'binding.json', 'cached exporter binding')
    binding_bytes = binding_path.read_bytes()
    if sha(binding_bytes) != pin['binding']:
        raise bootstrap.Refused('cached exporter binding differs from pin')
    try:
        binding = json.loads(binding_bytes)
    except ValueError as exc:
        raise bootstrap.Refused('invalid cached exporter binding') from exc
    if (not isinstance(binding, dict)
            or binding != {'version': 2, 'abi': ZERO_IMPORT_ABI, 'producer_sha256': pin['key'],
                           'files': {'exporter/out': pin['sha256']}}
            or binding_bytes != _canonical(binding)):
        raise bootstrap.Refused('invalid cached exporter binding')
    for role, subdir, key in (('exporter', 'exporter', 'sha256'), ('generator', 'generator', 'generator')):
        parent = entry / subdir
        if parent.is_symlink() or not parent.is_dir():
            raise bootstrap.Refused(f'missing or symlinked cached {role} directory: {parent}')
        binary = _immutable_file(parent / 'out', f'cached {role}', executable=True)
        image = binary.read_bytes()
        if sha(image) != pin[key]:
            raise bootstrap.Refused(f'cached {role} differs from build receipt')
        _check_empty_abi(image, role)
    sources_path = _immutable_file(entry / 'schema-sources.json', 'cached schema sources')
    if sha(sources_path.read_bytes()) != pin['sources']:
        raise bootstrap.Refused('cached schema sources differ from build receipt')
    receipt_path = _immutable_file(entry / 'receipt.json', 'cached exporter receipt')
    try:
        receipt = json.loads(receipt_path.read_bytes())
    except ValueError as exc:
        raise bootstrap.Refused('invalid cached exporter receipt') from exc
    if (not isinstance(receipt, dict) or receipt.get('key') != pin['key']
            or receipt.get('sources_sha256') != pin['sources']
            or not isinstance(receipt.get('exporter'), dict)
            or receipt['exporter'].get('produced') != pin['sha256']
            or not isinstance(receipt.get('generator'), dict)
            or receipt['generator'].get('produced') != pin['generator']):
        raise bootstrap.Refused('invalid cached exporter receipt')
    return dict(dir=str(entry), exporter=str(entry / 'exporter/out'), generator=str(entry / 'generator/out'),
                sources=str(sources_path), binding=str(binding_path), binding_sha256=pin['binding'], pin=pin)


def development_cache_dir():
    from tools.compiler_cycle.cache import cache_root
    from tools.compiler_cycle.errors import Refused as CycleRefused

    try:
        return cache_root() / 'development' / 'config-export'
    except CycleRefused as exc:
        raise bootstrap.Refused(str(exc)) from None


def ensure_development():
    identity = fingerprint_development()
    cache_parent = development_cache_dir()
    cache_parent.mkdir(mode=0o700, parents=True, exist_ok=True)
    if cache_parent.is_symlink() or not cache_parent.is_dir():
        raise bootstrap.Refused(f'missing or symlinked development cache directory: {cache_parent}')
    guard = os.open(cache_parent, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(guard, fcntl.LOCK_EX)
        entry = cache_parent / identity
        if entry.exists() or entry.is_symlink():
            return _verify_cached_development(entry, identity)
        with tempfile.TemporaryDirectory(dir=cache_parent) as tmp:
            stage = Path(tmp) / 'stage'
            result = build_development(stage)
            if fingerprint_development() != identity:
                raise bootstrap.Refused('exporter inputs changed during the build')
            pin = dict(inputs=identity, key=result['key'], sha256=result['exporter']['produced'],
                       generator=result['generator']['produced'],
                       binding=bootstrap.sha256(stage / 'binding.json'),
                       sources=result['sources_sha256'])
            (stage / 'pin.json').write_bytes(_canonical(pin))
            for rel, mode in (('exporter/out', 0o555), ('generator/out', 0o555),
                              ('binding.json', 0o444), ('schema-sources.json', 0o444),
                              ('receipt.json', 0o444), ('pin.json', 0o444)):
                (stage / rel).chmod(mode)
            _verify_cached_development(stage, identity)
            stage.rename(entry)
        return _verify_cached_development(entry, identity)
    finally:
        os.close(guard)


def _exporter_command(scratch, binding_path, binding_sha256):
    path = Path(binding_path)
    if not path.is_absolute() or path.is_symlink() or not path.is_file() or path.resolve() != path:
        raise bootstrap.Refused(f'missing bootstrap projection binding: {path}')
    data = path.read_bytes()
    if sha(data) != binding_sha256:
        raise bootstrap.Refused('bootstrap projection binding differs from pin')
    try:
        record = json.loads(data)
    except ValueError as exc:
        raise bootstrap.Refused('invalid bootstrap projection binding') from exc
    if not isinstance(record, dict) or type(record.get('version')) is not int:
        raise bootstrap.Refused('invalid bootstrap projection binding')
    if record['version'] == 1:
        return bootstrap.projection_command(scratch, path, binding_sha256)
    if (record['version'] != 2 or set(record) != {'version', 'abi', 'producer_sha256', 'files'}
            or record['abi'] != ZERO_IMPORT_ABI
            or not isinstance(record['files'], dict) or set(record['files']) != {'exporter/out'}
            or any(not isinstance(h, str) or not HEX64.fullmatch(h)
                   for h in (record['producer_sha256'], *record['files'].values()))
            or data != _canonical(record)):
        raise bootstrap.Refused('invalid bootstrap projection binding')
    source = path.parent / 'exporter/out'
    if source.parent.is_symlink() or source.is_symlink() or not source.is_file():
        raise bootstrap.Refused(f'missing bootstrap projection input: {source}')
    image = source.read_bytes()
    if sha(image) != record['files']['exporter/out']:
        raise bootstrap.Refused(f'changed bootstrap projection input: {source}')
    _check_empty_abi(image, 'exporter')
    private = Path(scratch) / 'out'
    with private.open('xb') as handle:
        handle.write(image)
    private.chmod(0o555)
    from tools.compiler_cycle.session import isolated_command
    return isolated_command(private)


def _host_bytes(binding, binding_sha256, inventory):
    source = _regular_file(inventory, 'host inventory').read_bytes()
    key = kit.hcfg.projection_key(HOST_ROOT, source)
    with tempfile.TemporaryDirectory() as scratch:
        command = _exporter_command(Path(scratch), Path(binding), binding_sha256)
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
        command = _exporter_command(Path(scratch), Path(binding), binding_sha256)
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
    if argv[:1] == ['development']:
        parser = argparse.ArgumentParser(
            description='Ensure or build the zero-import exporter and schema generator in the Hirsel development cache.')
        mode = parser.add_mutually_exclusive_group()
        mode.add_argument('--work', type=Path, help='build fresh into an explicit private output directory')
        mode.add_argument('--fingerprint', action='store_true', help='verify producer and print input fingerprint')
        mode.add_argument('--json', action='store_true', help='print canonical cached entry metadata as JSON')
        mode.add_argument('--generator', action='store_true', help='print the cached schema-generator executable path')
        mode.add_argument('--sources', action='store_true', help='print the cached schema-sources.json path')
        mode.add_argument('--binding', action='store_true', help='print the cached binding.json path and SHA-256')
        mode.add_argument('--projections', type=Path, help='emit repository corpus projections to PATH atomically')
        parser.add_argument('--root', type=Path, default=ROOT, help='checkout root for --projections')
        args = parser.parse_args(argv[1:])
        if args.fingerprint:
            print(fingerprint_development())
        elif args.work is not None:
            print(build_development(args.work)['exporter']['output'])
        else:
            info = ensure_development()
            if args.json:
                print(json.dumps(info, sort_keys=True))
            elif args.generator:
                print(info['generator'])
            elif args.sources:
                print(info['sources'])
            elif args.binding:
                print(info['binding'], info['binding_sha256'])
            elif args.projections is not None:
                from tools.lib.atomic import atomic_write_bytes

                request = corpus_inputs(args.root)
                with tempfile.TemporaryDirectory() as scratch:
                    command = _exporter_command(Path(scratch), Path(info['binding']), info['binding_sha256'])
                    records = emit(command, request)
                if fingerprint_development() != info['pin']['inputs']:
                    raise bootstrap.Refused('exporter inputs changed during projection')
                atomic_write_bytes(args.projections, _canonical(records), mode=0o444)
                print(args.projections)
            else:
                print(info['exporter'])
    elif argv[:1] == ['host']:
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
