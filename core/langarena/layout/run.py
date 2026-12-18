#!/usr/bin/env python3
"""LAYOUT correctness and one-sample measurements through the native product path."""
import argparse
import fcntl
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / 'core/tools'))
from std_native import build_result, first_stop, library_sources, wait_load

# The layout Rust twins are a frozen offline control, laid out like core/langarena; see README.md.
REVISION = '1163d25ed7fd1151459fc48aa21dac0392a6eb7f'
PINS = {
    'layout/rust.rs': '13b6fce1c3c83b19ec24da0520878932911021672adaa19160ea6c16f72bf0cf',
    'layout/json_matched.rs': '39f383fdccd0899a3a89944724c577f840b0db0cfdd8788a8032baf346bb4fa5',
    'layout/json_serde.rs': '864025d3a99ad27b82351a959e1c907aabe7ac697d28bd18309df37550f21dd4',
    'layout/graph_matched.rs': '6462719d231f67cd23d98b5441c62e33223122eea066c9c2a19354cb5f5a43eb',
    'layout/graph_idiomatic.rs': '585eb22e074c9506f6cef523e3b4be82548d7e51e26b996e5ab78c91ec9e4062',
    'layout/graph_inputs.rs': '0b93dafca553d2fc3e46ead3900ebb81ce1d51c51ea29bc4e4ead065cca9b819',
}


def stage_control(control, target):
    """Copy every pinned twin from `control` into target/layout and return that folder; refuse an omitted, missing or altered file."""
    if control is None:
        raise ValueError('--rust-control is required for the Rust twins')
    for name, digest in PINS.items():
        data = (control / name).read_bytes()
        if hashlib.sha256(data).hexdigest() != digest:
            raise ValueError(f'{control / name}: expected SHA-256 {digest} at {REVISION}')
        path = target / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
    return target / 'layout'


def control_record():
    return {'rust_revision': REVISION, 'rust_sha256': PINS}


def toolchain_identity(compiler, runtime, compiler_profile):
    spec = importlib.util.spec_from_file_location('langarena_runner', ROOT / 'core/langarena/run.py')
    runner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(runner)
    return runner.toolchain_identity(compiler, runtime, compiler_profile)


PHASES = {'exclusive_capacity': 'graph', 'churn_capacity': 'graph', 'rc_capacity': 'graph', 'arc_capacity': 'graph', 'ordinary_capacity': 'documents', 'sized_capacity': 'documents', 'streaming_capacity': 'documents', 'json_utf8': 'json', 'ordinary': 'documents', 'sized': 'documents', 'streaming': 'documents',
          'document_capacity': 'documents', 'document_malformed': 'documents', 'graph_capacity': 'graph', 'graph_malformed': 'graph', 'exclusive': 'graph', 'churn': 'graph', 'rc': 'graph', 'arc': 'graph', 'json_parse': 'json', 'json_print': 'json', 'json_reject': 'json', 'json_capacity': 'json', 'charges': 'graph', 'lifetime': 'graph'}


def manifest(module):
    core = {'name': 'core', 'version': '1'}
    std = {'name': 'std', 'version': '1'}
    app = {'name': 'layout', 'version': '1'}
    generated = ([{'file': str(Path(__file__).with_name('graph_inputs.hirsel')), 'modules': ['graph_inputs'], 'signatures': False}] if module == 'graph' else [])
    return {'core': core, 'packages': [
        {'package': core, 'sources': library_sources(ROOT / 'core/core', True), 'dependencies': []},
        {'package': std, 'sources': library_sources(ROOT / 'core/std', True), 'dependencies': [core]},
        {'package': app, 'sources': [{'file': str(Path(__file__).with_name(module + '.hirsel')),
                                    'modules': [module], 'signatures': False}, *generated], 'dependencies': [core, std]}]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--phase', action='append', choices=PHASES)
    parser.add_argument('--backend', choices=['both', 'llvm', 'cranelift'], default='both')
    parser.add_argument('--measure', action='store_true')
    parser.add_argument('--compiler-profile', choices=['release', 'checked', 'unknown'], default='unknown')
    parser.add_argument('--rust-control', type=Path, help='offline layout control directory; required with --measure')
    args = parser.parse_args()
    if args.measure:
        with tempfile.TemporaryDirectory() as tmp:
            try:
                twins = stage_control(args.rust_control, Path(tmp))
                reviewed = 'Reviewed-by:' in (twins / 'rust.rs').read_text()
            except (OSError, ValueError) as error:
                parser.error(str(error))
        if not reviewed:
            parser.error('matched Rust twin needs independent review before ratios')
    args.out.mkdir(parents=True, exist_ok=True)
    expected = json.loads(Path(__file__).with_name('inputs').joinpath('expected.json').read_text())['phases']
    rows = []
    measure = None
    if args.measure:
        try:
            identity = toolchain_identity(args.compiler, args.runtime, args.compiler_profile)
        except ValueError as error:
            parser.error(str(error))
        (args.out / 'toolchain.json').write_text(json.dumps(dict(identity, **control_record()), indent=2) + '\n')
        os.environ["HIRSEL_MEMORY_LIMIT"] = "2G"
        spec = importlib.util.spec_from_file_location('layout_measure', ROOT / 'core/tools/measure.py')
        measure = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(measure)
    for phase in args.phase or PHASES:
        module = PHASES[phase]
        for backend in ['cranelift', 'llvm'] if args.backend == 'both' else [args.backend]:
            stem = args.out / f'{phase}-{backend}'
            source = stem.with_suffix('.inputs.json')
            source.write_text(json.dumps(manifest(module)))
            command = [str(args.compiler.resolve()), 'build', '--inputs', str(source), '--entry',
                       f'layout@1/{module}/{phase}_main', '--backend', backend, '--runtime', str(args.runtime.resolve()),
                       '--store', str(args.out / 'store'), '--grant', 'Stdout', '--json', '-o', str(stem)]
            if module == 'json': command.extend(['--dir', str(Path(__file__).with_name('inputs'))])
            if backend == 'llvm':
                command.extend(['--release', '--set', f'build.root_limit={64 << 20}'])
            wait_load()
            built = subprocess.run(command, capture_output=True)
            stem.with_suffix('.build.stdout').write_bytes(built.stdout)
            stem.with_suffix('.build.stderr').write_bytes(built.stderr)
            try: product = build_result(built.stdout)
            except ValueError: product = {'stopped': built.stderr.decode(errors='replace')}
            row = dict(phase=phase, backend=backend, status='not-run', cause=None)
            if built.returncode or not product.get('native'):
                row['cause'] = first_stop(product)
            else:
                wait_load()
                run = subprocess.run([str(stem)], capture_output=True)
                row.update(status='pass' if run.returncode == 0 and run.stdout == f'{expected[phase]}\n'.encode() and not run.stderr else 'fail',
                           output=run.stdout.decode(errors='replace'), stderr=run.stderr.decode(errors='replace'), exit=run.returncode)
                if measure and row['status'] == 'pass':
                    wait_load()
                    with open('/tmp/hirsel-langarena-measure.lock', 'a') as lock:
                        fcntl.flock(lock, fcntl.LOCK_EX)
                        row['measurement'] = measure.sample(['taskset', '-c', '16', str(stem)], args.out / f'{phase}-{backend}-sample')
                    sample = row['measurement']
                    if (Path(sample['directory']) / 'stdout').read_bytes() != f'{expected[phase]}\n'.encode():
                        sample['status'] = 'wrong-output'
                    if sample['status'] != 'ok':
                        row['status'] = 'measurement-failed'
            rows.append(row)
            (args.out / 'results.json').write_text(json.dumps(rows, indent=2, default=str) + '\n')
            print(json.dumps(row, default=str), flush=True)
    return int(any(r['status'] != 'pass' for r in rows))


if __name__ == '__main__':
    raise SystemExit(main())
