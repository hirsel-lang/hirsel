#!/usr/bin/env python3
"""Format first-party Rust and synchronize changed build inputs."""

import argparse
from collections import defaultdict
from pathlib import Path
import re
import subprocess
import sys
import tomllib

from gate_paths import Changes, ROOT, under


RUSTFMT = 'tools/buck2/toolchains/rust-files/bin/rustfmt'
SHARED_RUST_MODULES = {
    'core/front/support/cases.rs', 'core/front/support/refusals.rs',
    'core/langarena/rust-matched/compress_merge_tests.rs', 'core/langarena/rust-matched/json_tests.rs',
    'core/langarena/rust-matched/support.rs', 'core/tools/store_crash_bridge.rs',
    'core/tools/edit_latency.rs', 'core/tools/foreign_kit.rs',
    'crates/hirsel-cli/src/lsp/unit_tests.rs', 'crates/hirsel-core-rt/testdata/embed_abi_fixture.rs',
    'crates/hirsel-core-rt/testdata/embed_stop_fixture.rs', 'crates/hirsel-driver-tests/fixtures/panic_fixture.rs',
    'crates/hirsel-llvm/tests/core_runtime/lib.rs', 'tools/decoder-fuzz/host_target.rs',
    'tools/tests/fixtures/test_report.rs', 'tools/tests/test_tool_profile.rs',
}
AUTO_TARGETS = {'bin': 'src/bin', 'test': 'tests', 'example': 'examples', 'bench': 'benches'}


def manifest(path):
    return tomllib.loads(path.read_text())


def package_edition(package, workspace):
    edition = package.get('edition', '2015')
    return workspace if isinstance(edition, dict) else edition


def crate_roots(crate, package, data):
    if build := package.get('build', 'build.rs'):
        yield crate / build
    if 'lib' in data or package.get('autolib', True):
        yield crate / data.get('lib', {}).get('path', 'src/lib.rs')
    for kind, directory in AUTO_TARGETS.items():
        declared = data.get(kind, [])
        for target in declared:
            name = target['name']
            if 'path' in target:
                yield crate / target['path']
            else:
                yield from (crate / directory / path for path in (f'{name}.rs', f'{name}/main.rs'))
                if kind == 'bin' and name == package['name']:
                    yield crate / 'src/main.rs'
        if package.get(f'auto{kind}s', True):
            if kind == 'bin':
                yield crate / 'src/main.rs'
            yield from (crate / directory).glob('*.rs')
            yield from (crate / directory).glob('*/main.rs')


def registered_modules(root):
    registry = root.with_name('modules.rs')
    if registry.is_file():
        for name in re.findall(r'^mod (\w+);$', registry.read_text(), re.MULTILINE):
            source = registry.with_name(name + '.rs')
            yield source if source.is_file() else registry.parent / name / 'mod.rs'


def rust_files(root, paths=None):
    if paths is not None:
        paths = [path for path in paths if path.endswith('.rs')
                 and (under(path, 'crates') or path in SHARED_RUST_MODULES)
                 and (root / path).is_file() and not (root / path).is_symlink()]
        if not paths:
            return {}
    workspace = manifest(root / 'Cargo.toml')['workspace']
    edition = workspace['package']['edition']
    selected = defaultdict(set)
    if paths is not None:
        editions = {}
        for path in paths:
            if path in SHARED_RUST_MODULES:
                selected[edition].add(path)
            else:
                crate = Path(*Path(path).parts[:2])
                if crate not in editions:
                    file = root / crate / 'Cargo.toml'
                    editions[crate] = package_edition(manifest(file)['package'], edition) if file.is_file() else edition
                selected[editions[crate]].add(path)
        return selected

    selected[edition].update(path for path in SHARED_RUST_MODULES if (root / path).is_file())
    excluded = {path for pattern in workspace.get('exclude', []) for path in root.glob(pattern)}
    members = {path for pattern in workspace['members'] for path in root.glob(pattern)} - excluded
    for crate in sorted(members):
        file = crate / 'Cargo.toml'
        if not file.is_file():
            continue
        data = manifest(file)
        package = data['package']
        files = selected[package_edition(package, edition)]
        for source in sorted(set(crate_roots(crate, package, data))):
            if source.is_file():
                files.add(source.relative_to(root).as_posix())
                files.update(path.relative_to(root).as_posix() for path in registered_modules(source))
    if not any(selected.values()):
        raise SystemExit('fmt: workspace has no Rust target roots')
    return selected


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--check', action='store_true', help='Check Rust formatting without rewriting Rust files.')
    parser.add_argument('--full-tree', action='store_true', help='Format or check every workspace crate.')
    parser.add_argument('--sync', action='store_true', help='Refresh generated build files even without build changes.')
    args = parser.parse_args(argv)
    changes = None if args.full_tree else Changes(ROOT)
    flags = ['--check'] if args.check else []
    if changes is not None:
        flags.extend(('--config', 'skip_children=true'))

    status = 0
    for edition, files in sorted(rust_files(ROOT, None if changes is None else changes.paths).items()):
        if files:
            command = [str(ROOT / RUSTFMT), '--edition', edition, *flags, '--', *sorted(files)]
            status = status or subprocess.run(command, cwd=ROOT).returncode
    if not status and (args.sync or changes is None or changes.graph):
        status = subprocess.run([sys.executable, str(ROOT / 'tools/buck2/sync.py'), '--if-stale'], cwd=ROOT).returncode
    return status


if __name__ == '__main__':
    sys.exit(main())
