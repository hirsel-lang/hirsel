"""One release check. The checkout selects the inputs and the compiler harness builds them."""

import argparse
import inspect
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import bootstrap
import bootstrap_kit
from bootstrap_driver import probe_drv6
from bootstrap_evidence import check_receipt, inventory
from bootstrap_seed import ROOT, check_lineage, decode, digest, git, require, signed_seed, verify_seed_kit

LOCK = 'tools/self-hosting/bootstrap.lock.json'
SOURCE = ('compiler', 'core/core', 'core/std', 'crates/hirsel-config-schema/schemas')
PINS = ('record_digest', 'archive_sha256', 'seed_binary_sha256', 'direct_kit_sha256', 'kit_sha256',
        'shell_descriptor', 'shell_sha256', 'projection_sha256', 'bwrap_sha256', 'source_sha256',
        'stdin_sha256', 'native_lock_sha256')


def locked_inputs(seed):
    try:
        raw = git('show', 'HEAD:' + LOCK)
    except subprocess.CalledProcessError:
        raise ValueError(f'missing approved predecessor and input lock: HEAD:{LOCK}') from None
    lock = decode(raw)
    require(set(lock) == {*PINS, 'kit_edge', 'runtime', 'payload'}, 'missing or unknown lock fields')
    for key in PINS:
        require(re.fullmatch('[a-f0-9]{64}', lock[key]), f'invalid lock: {key}')
    require(re.fullmatch('[a-f0-9]{64}(:[a-f0-9]{64}){3}', lock['kit_edge']), 'invalid kit edge')
    require(isinstance(lock['payload'], list) and len(lock['payload']) == len(set(lock['payload']))
            and any(p.startswith('core-packages/images/') for p in lock['payload']),
            'missing deterministic library inventory')
    check_predecessor(lock, seed)
    return lock, digest(raw)


def check_predecessor(lock, seed):
    for key in ('record_digest', 'archive_sha256', 'seed_binary_sha256'):
        require(lock[key] == seed[key], f'stale_predecessor: expected {key} {lock[key]}')


def checked(path, expected):
    require(not path.is_symlink() and path.is_file() and bootstrap.sha256(path) == expected,
            f'missing or changed input: {path} (expected {expected})')
    return path


def source_digest():
    return digest(''.join(f'{name}\0{inventory(ROOT / name)[0]}\n' for name in SOURCE).encode())


def check_inputs(lock, inputs):
    checked(ROOT / '.buck2/config-projections.json', lock['projection_sha256'])
    checked(ROOT / 'tools/native-toolchain/native.lock.json', lock['native_lock_sha256'])
    checked(Path(bootstrap.BWRAP), lock['bwrap_sha256'])
    checked(inputs / 'direct-kit', lock['direct_kit_sha256'])
    require(inventory(inputs / 'kit')[0] == lock['kit_sha256'], 'changed native kit')
    require(source_digest() == lock['source_sha256'], 'changed compiler, library or schema input')
    require((ROOT / 'compiler/hirsel.lock').is_file(), 'missing compiler lock')
    runtime = []
    floor = bootstrap_kit.host_abi()
    for name, sha in lock['runtime'].items():
        if name == Path(bootstrap_kit.LOADER).name:
            dest = bootstrap_kit.LOADER
        else:
            require(name in floor['shared_libraries'], f'undeclared runtime tool: {name}')
            dest = '/lib/x86_64-linux-gnu/' + name
        runtime.append((checked(inputs / 'runtime' / name, sha), dest))
    require(runtime, 'missing seed runtime')
    return runtime


def compiler_inputs(kit, scratch, stages, lock):
    inputs = bootstrap.compiler_input(bootstrap.PACKAGE, kit, scratch)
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
    runtime = check_inputs(lock, args.inputs)
    stages = args.work / 'stages'
    with tempfile.TemporaryDirectory(dir=args.work) as tmp:
        scratch = Path(tmp)
        private = scratch / 'seed'
        verified = verify_seed_kit(seed, args.seed_kit, args.archive, private)
        require(signed_seed(args.record, private) == seed, 'changed signed seed')
        seed['kit'] = verified
        seed['drv6_probe'] = probe_drv6(private, scratch, runtime)
        if 'release' not in inspect.signature(bootstrap.bootstrap).parameters:
            raise ValueError('missing strict release entry in bootstrap.py (signed CLI to C1)')
        kit = bootstrap.load_kit(argparse.Namespace(
            direct_kit=args.inputs / 'direct-kit', direct_kit_sha256=lock['direct_kit_sha256'],
            kit_root=args.inputs / 'kit', kit_edge=lock['kit_edge'], shell_descriptor=lock['shell_descriptor'],
            producer_runtime=args.inputs / 'producer.deb', target_runtime=args.inputs / 'target.deb'))
        require(digest(kit.shell[0]) == lock['shell_sha256'], 'changed registered shell')
        expected = compiler_inputs(kit, scratch, stages, lock)
        binary = checked(private / 'hirsel', seed['seed_binary_sha256'])
        receipt = bootstrap.bootstrap(binary, seed['seed_binary_sha256'], stages, kit, release=True)
        require(receipt == decode((stages / 'receipt.json').read_bytes()), 'changed stage receipt')
        evidence['payload_sha256'] = check_receipt(receipt, stages, seed['seed_binary_sha256'],
                                                   expected, lock['payload'])
        check_inputs(lock, args.inputs)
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
    except (bootstrap.Refused, OSError, ValueError, subprocess.SubprocessError) as error:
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
