"""One release check. The checkout selects the inputs and the compiler harness builds them."""

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

import bootstrap
import bootstrap_kit
from bootstrap_driver import probe_drv6
from bootstrap_evidence import inventory
from bootstrap_seed import ROOT, check_lineage, decode, digest, git, require, signed_seed, verify_seed_kit

LOCK = 'tools/self-hosting/bootstrap.lock.json'
HOST = 'crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg'
HOST_ROOT = 'product_v1.HostInventoryV1'
HEX64 = re.compile('[0-9a-f]{64}')
SOURCE = ('compiler', 'core/core', 'core/std', 'crates/hirsel-config-schema/schemas',
          'tools/self-hosting/worker-shell')
PINS = ('record_digest', 'archive_sha256', 'seed_binary_sha256', 'direct_kit_sha256', 'kit_sha256',
        'shell_descriptor', 'shell_sha256', 'projection_sha256', 'bwrap_sha256', 'source_sha256',
        'stdin_sha256', 'native_lock_sha256', 'package_projection_sha256', 'strace_sha256')


def locked_inputs(seed):
    try:
        raw = git('show', 'HEAD:' + LOCK)
    except subprocess.CalledProcessError:
        raise ValueError(f'missing approved predecessor and input lock: HEAD:{LOCK}') from None
    lock = decode(raw)
    require(set(lock) == {*PINS, 'kit_edge', 'runtime', 'payload', 'seed_tools', 'producer_abi'},
            'missing or unknown lock fields')
    require(lock['producer_abi'] in bootstrap_kit.PROFILES, 'invalid producer ABI profile')
    for key in PINS:
        require(re.fullmatch('[a-f0-9]{64}', lock[key]), f'invalid lock: {key}')
    require(re.fullmatch('[a-f0-9]{64}(:[a-f0-9]{64}){3}', lock['kit_edge']), 'invalid kit edge')
    require(isinstance(lock['seed_tools'], dict), 'missing seed tool inventory')
    for name, sha in lock['seed_tools'].items():
        require(name and Path(name).as_posix() == name and not Path(name).is_absolute()
                and '..' not in Path(name).parts and name != 'hirsel' and re.fullmatch('[a-f0-9]{64}', sha),
                'invalid seed tool pin')
    require(isinstance(lock['payload'], list) and len(lock['payload']) == len(set(lock['payload'])),
            'invalid deterministic payload inventory')
    check_predecessor(lock, seed)
    return lock, digest(raw)


def check_predecessor(lock, seed):
    for key in ('record_digest', 'archive_sha256', 'seed_binary_sha256'):
        require(lock[key] == seed[key], f'stale_predecessor: expected {key} {lock[key]}')


def checked(path, expected):
    require(not path.is_symlink() and path.is_file() and bootstrap.sha256(path) == expected,
            f'missing or changed input: {path} (expected {expected})')
    return path


def package_projection(inputs, lock):
    path = inputs.absolute() / 'package-projection/binding.json'
    expected = lock.get('package_projection_sha256')
    require(expected and re.fullmatch('[a-f0-9]{64}', expected), 'missing package projection digest')
    require(path.is_file() and path.resolve() == path, 'missing or redirected package projection binding')
    with tempfile.TemporaryDirectory() as scratch:
        bootstrap.projection_command(Path(scratch), path, expected)
    return path, expected


def _canonical_json(records):
    return (json.dumps(records, sort_keys=True, allow_nan=False) + '\n').encode()


def _host_bytes(binding, binding_sha256, inventory):
    inventory = Path(inventory)
    if inventory.is_symlink() or not inventory.is_file():
        raise bootstrap.Refused(f'missing or redirected host inventory: {inventory}')
    source = inventory.read_bytes()
    key = bootstrap_kit.hcfg.projection_key(HOST_ROOT, source)
    with tempfile.TemporaryDirectory() as scratch:
        command = bootstrap.projection_command(Path(scratch), Path(binding), binding_sha256)
        proc = subprocess.run([*command, HOST_ROOT, '/dev/stdin'], input=source, capture_output=True, env={})
    if proc.returncode or proc.stderr:
        raise bootstrap.Refused(f'{inventory}: host projection failed: {proc.stderr.decode().strip()}')
    row = {'status': proc.returncode, 'stdout': proc.stdout.decode(), 'stderr': proc.stderr.decode()}
    bootstrap_kit.hcfg.validate(inventory, HOST_ROOT, json.loads(row['stdout']))
    return _canonical_json({key: row})


def check_host_projection(path, expected_sha256, *, inventory=None, binding=None, binding_sha256=None):
    path = Path(path)
    if not path.is_absolute() or path.is_symlink() or not path.is_file() or path.resolve() != path:
        raise bootstrap.Refused(f'missing or redirected host projection: {path}')
    if not isinstance(expected_sha256, str) or not HEX64.fullmatch(expected_sha256):
        raise bootstrap.Refused('invalid host projection digest')
    raw = path.read_bytes()
    if digest(raw) != expected_sha256:
        raise bootstrap.Refused('host projection differs from pin')
    try:
        records = json.loads(raw)
    except ValueError as exc:
        raise bootstrap.Refused('invalid host projection') from exc
    inv = Path(ROOT / HOST if inventory is None else inventory)
    if inv.is_symlink() or not inv.is_file():
        raise bootstrap.Refused(f'missing or redirected host inventory: {inv}')
    key = bootstrap_kit.hcfg.projection_key(HOST_ROOT, inv.read_bytes())
    try:
        canonical = isinstance(records, dict) and raw == _canonical_json(records)
    except (TypeError, ValueError):
        canonical = False
    if not canonical:
        raise bootstrap.Refused('invalid host projection')
    if set(records) != {key}:
        raise bootstrap.Refused(f'host projection does not match {inv}')
    row = records[key]
    if (not isinstance(row, dict) or set(row) != {'status', 'stdout', 'stderr'}
            or type(row['status']) is not int or row['status'] != 0
            or not isinstance(row['stdout'], str) or row['stderr'] != ''):
        raise bootstrap.Refused('invalid host projection record')
    try:
        document = bootstrap_kit.hcfg.validate(inv, HOST_ROOT, json.loads(row['stdout']))
    except (KeyError, TypeError, ValueError) as exc:
        raise bootstrap.Refused('invalid host projection document') from exc
    if not isinstance(document.get('schema_digest'), str) or not HEX64.fullmatch(document['schema_digest']):
        raise bootstrap.Refused('invalid host projection schema digest')
    if binding is not None or binding_sha256 is not None:
        if not binding or not binding_sha256:
            raise bootstrap.Refused('missing package projection binding for host verification')
        if _host_bytes(binding, binding_sha256, inv) != raw:
            raise bootstrap.Refused('host projection differs from verified exporter')
    return document


def host_projection(inputs, lock, pair):
    path = inputs.absolute() / 'host-projection.json'
    expected = lock.get('projection_sha256')
    require(expected and re.fullmatch('[a-f0-9]{64}', expected), 'missing host projection digest')
    require(path.is_file() and path.resolve() == path, 'missing or redirected host projection')
    check_host_projection(path, expected, inventory=ROOT / HOST, binding=pair[0], binding_sha256=pair[1])
    return path


@dataclass(frozen=True)
class Release:
    record: Path
    seed_kit: Path
    seed_runtime: list
    lock: dict
    expected: dict

    def validate(self, seed, sha, package):
        require(package == bootstrap.PACKAGE and seed == self.seed_kit / 'hirsel'
                and sha == self.lock['seed_binary_sha256'], 'seed or source substitution')
        signed = signed_seed(self.record, self.seed_kit)
        check_lineage(signed['commit'])
        require(locked_inputs(signed)[0] == self.lock, 'changed release lock')
        require(self.expected['sha256'] == self.lock['stdin_sha256'], 'changed release compiler input')
        require(self.expected['package_projection_sha256'] == self.lock['package_projection_sha256'],
                'changed package projection identity')
        for path, dest in self.seed_runtime:
            checked(path, self.lock['runtime'][Path(dest).name])

    def initial(self, work, inputs):
        from bootstrap_observe import run as observe

        store = work / 'c1'
        store.mkdir()
        scratch = store / 'scratch'
        scratch.mkdir()
        source = store / 'source'
        source.mkdir()
        root = bootstrap.PACKAGE.parent
        compiler, files = inventory(root)
        require(source_digest(compiler) == self.lock['source_sha256'], 'changed source before signed build')
        for name, (_, _, sha) in files.items():
            if Path(name).suffix in ('.hcfg', '.hirsel', '.lock'):
                dest = source / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(root / name, dest)
                checked(dest, sha).chmod(0o444)
        tools = {}
        for name, sha in self.lock['seed_tools'].items():
            checked(self.seed_kit / name, sha)
            tools['/kit/' + name] = sha
        args = ['build', '/source/hirsel-compiler', '--release', '--offline', '--frozen',
                '--set', 'build.root_limit=268435456', '-o', '/work/compiler']
        env = dict(HOME='/work', TMPDIR='/work', HIRSEL_OFFLINE='1', HIRSEL_NO_RESIDENT='1',
                   HIRSEL_CACHE_DIR='/work/cache')
        binary = checked(self.seed_kit / 'hirsel', self.lock['seed_binary_sha256'])
        with open('/dev/null', 'rb') as stdin, (store / 'stdout').open('xb') as out, (store / 'stderr').open('xb') as err:
            row = observe(store, 'c1', binary, args, stdin, out, err, self.seed_runtime,
                          mounts=[(self.seed_kit, '/kit'), (source, '/source')], writable=[(scratch, '/work')],
                          proc=True, env=env, executable='/kit/hirsel', tools=tools)
        require(row['ran'] == self.lock['seed_binary_sha256'] and row['qualified'] is True,
                'unqualified signed CLI invocation')
        require(row['rc'] == 0, f"signed CLI build failed: exit {row['rc']} (see {store / 'stderr'})")
        result = scratch / 'compiler'
        require(result.is_file() and not result.is_symlink() and result.stat().st_nlink == 1,
                'signed CLI did not produce a private C1 executable')
        bootstrap_kit.check_abi(result.read_bytes(), self.lock['producer_abi'], 'c1')
        output = store / 'out'
        result.rename(output)
        output.chmod(0o555)
        shutil.rmtree(scratch)
        return dict(row, producer=inputs['producer']['pin'], target=inputs['target']['pin'],
                    output=str(output), produced=bootstrap.sha256(output), bytes=output.stat().st_size)


def source_digest(compiler=None):
    roots = {name: compiler if name == 'compiler' and compiler else inventory(ROOT / name)[0] for name in SOURCE}
    return digest(''.join(f'{name}\0{sha}\n' for name, sha in roots.items()).encode())


def check_inputs(lock, inputs, pair):
    projection = host_projection(inputs, lock, pair)
    checked(ROOT / 'tools/native-toolchain/native.lock.json', lock['native_lock_sha256'])
    checked(Path(bootstrap.BWRAP), lock['bwrap_sha256'])
    checked(Path('/usr/bin/strace'), lock['strace_sha256'])
    checked(inputs / 'direct-kit', lock['direct_kit_sha256'])
    require(inventory(inputs / 'kit')[0] == lock['kit_sha256'], 'changed native kit')
    require(source_digest() == lock['source_sha256'], 'changed compiler, library or schema input')
    require((ROOT / 'compiler/hirsel.lock').is_file(), 'missing compiler lock')
    runtime = []
    floor = bootstrap_kit.host_abi(projection)
    for name, sha in lock['runtime'].items():
        if name == Path(bootstrap_kit.LOADER).name:
            dest = bootstrap_kit.LOADER
        else:
            require(name in floor['shared_libraries'], f'undeclared runtime tool: {name}')
            dest = '/lib/x86_64-linux-gnu/' + name
        runtime.append((checked(inputs / 'runtime' / name, sha), dest))
    require(runtime, 'missing seed runtime')
    return projection, runtime


def compiler_inputs(kit, scratch, stages, lock):
    inputs = bootstrap.compiler_input(bootstrap.PACKAGE, kit, scratch)
    require(inputs.get('package_projection_sha256') == lock['package_projection_sha256'],
            'missing or changed frozen package projection')
    require(inputs['sha256'] == lock['stdin_sha256'], 'changed standalone input')
    for key in ('stream', 'stdin'):
        inputs[key] = str(stages / Path(inputs[key]).relative_to(scratch))
    for role in ('producer', 'target'):
        for obj in inputs[role]['objects']:
            obj['frozen'] = str(stages / Path(obj['frozen']).relative_to(scratch))
    return inputs


def run(args, evidence):
    revision = git('rev-parse', 'HEAD').decode().strip()
    seed = signed_seed(args.record, args.seed_kit)
    evidence['seed'] = seed
    check_lineage(seed['commit'])
    lock, address = locked_inputs(seed)
    evidence.update(revision=revision, lock_sha256=address)
    pair = package_projection(args.inputs, lock)
    evidence['package_projection_sha256'] = pair[1]
    require(hasattr(bootstrap, 'bind_package_projection'), 'missing verified package projection reader')
    projection, runtime = check_inputs(lock, args.inputs, pair)
    stages = args.work / 'stages'
    with tempfile.TemporaryDirectory(dir=args.work) as tmp:
        scratch = Path(tmp)
        private = scratch / 'seed'
        verified = verify_seed_kit(seed, args.seed_kit, args.archive, private)
        require(signed_seed(args.record, private) == seed, 'changed signed seed')
        seed['kit'] = verified
        seed['drv6_probe'] = probe_drv6(private, scratch, runtime)
        kit = bootstrap.load_kit(argparse.Namespace(
            direct_kit=args.inputs / 'direct-kit', direct_kit_sha256=lock['direct_kit_sha256'],
            kit_root=args.inputs / 'kit', kit_edge=lock['kit_edge'], shell_descriptor=lock['shell_descriptor'],
            producer_runtime=args.inputs / 'producer.deb', target_runtime=args.inputs / 'target.deb',
            producer_abi=lock['producer_abi'],
            host_projection=projection, host_projection_sha256=lock['projection_sha256']))
        require(digest(kit.shell[0]) == lock['shell_sha256'], 'changed registered shell')
        with bootstrap.bind_package_projection(*pair):
            expected = compiler_inputs(kit, scratch, stages, lock)
            approval = Release(args.record, private, runtime, lock, expected)
            receipt = bootstrap.bootstrap(private / 'hirsel', seed['seed_binary_sha256'], stages, kit,
                                          release=True, approval=approval)
        package_projection(args.inputs, lock)
        require(receipt == decode((stages / 'receipt.json').read_bytes()), 'changed stage receipt')
        evidence['payload_sha256'] = receipt['payload_sha256']
        check_inputs(lock, args.inputs, pair)
        require(git('rev-parse', 'HEAD').decode().strip() == revision, 'changed source revision')
        evidence['bootstrap'] = receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument('--record', type=Path, required=True, help='signed release record envelope')
    parser.add_argument('--seed-kit', type=Path, required=True, help='unpacked signed predecessor')
    parser.add_argument('--archive', type=Path, required=True, help='signed host archive')
    parser.add_argument('--inputs', type=Path, required=True, help='offline native inputs matching HEAD:' + LOCK)
    parser.add_argument('--work', type=Path, required=True, help='new private directory for stages and evidence')
    args = parser.parse_args()
    evidence = {'qualified': False}
    try:
        args.work = args.work.resolve()
        for protected in (args.seed_kit, args.inputs, Path.home() / '.hirsel'):
            require(not args.work.is_relative_to(protected.resolve()), 'work directory overlaps installation or inputs')
        args.work.mkdir(mode=0o700)
    except (OSError, ValueError) as error:
        print(f'compiler-bootstrap: {error}', file=sys.stderr)
        return 1
    try:
        run(args, evidence)
        evidence['qualified'] = True
    except (KeyError, TypeError, IndexError, AttributeError) as error:
        evidence['refusal'] = f'missing or invalid evidence: {error}'
    except (bootstrap.Refused, ImportError, OSError, ValueError, subprocess.SubprocessError) as error:
        evidence['refusal'] = str(error)
    try:
        with (args.work / 'bootstrap.json').open('x') as out:
            json.dump(evidence, out, indent=2)
            out.write('\n')
    except OSError as error:
        print(f'compiler-bootstrap: {error}', file=sys.stderr)
        return 1
    if not evidence['qualified']:
        print('compiler-bootstrap: ' + evidence['refusal'], file=sys.stderr)
        return 1
    print(args.work / 'bootstrap.json')
    return 0
