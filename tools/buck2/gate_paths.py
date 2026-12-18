"""Git change selection shared by the developer checks."""

import os
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[2]
BUILD_FILES = {'BUCK', 'Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'rust-toolchain',
               '.buckconfig', '.buckroot'}
BUILD_ROOTS = ('.cargo', 'third-party/fixups')
GENERATORS = {
    'action_sizes_from_log.py', 'apple_records.py', 'build_script_inputs.py', 'cargo_units.py', 'compiler_source.py',
    'core_gates.py', 'distribution_gates.py', 'fault_packaging.py',
    'host_test_timing.py',
    'python_gates.py', 'runner_gates.py', 'runtime_parts.py', 'starlark_emit.py',
    'sync.py', 'test_inputs.py', 'test_sizes_from_usage.py',
}


def under(path, *roots):
    return any(path == root or path.startswith(root + '/') for root in roots)


def git_paths(root, *args):
    return os.fsdecode(subprocess.check_output(['git', *args], cwd=root)).split('\0')[:-1]


def workspace_paths(root):
    return sorted(set(git_paths(root, 'ls-files', '-z', '--cached', '--others', '--exclude-standard')))


def build_graph(path):
    file = Path(path)
    return (path in ('bench/core-std/control.json', 'bench/wire/control.json', 'core/langarena/rust/crates.tsv')
            or file.name in BUILD_FILES or file.suffix == '.bzl'
            or under(path, *BUILD_ROOTS, 'third-party/reindeer.toml')
            or (file.parent == Path('tools/buck2') and (file.name in GENERATORS or file.suffix == '.json'))
            or (under(path, 'tools/native-toolchain') and file.name != 'README.md')
            or path == 'tools/toolchain-dist/product.hcfg')


class Changes:
    def __init__(self, root):
        base = subprocess.check_output(['git', 'merge-base', 'HEAD', 'origin/main'],
                                       cwd=root, text=True).strip()
        diff = iter(git_paths(root, 'diff', '--name-status', '--no-renames', '-z', base, '--'))
        statuses = dict((path, status) for status, path in zip(diff, diff, strict=True))
        statuses.update(dict.fromkeys(git_paths(root, 'ls-files', '-z', '--others', '--exclude-standard'), 'A'))
        self.paths = sorted(statuses)
        self.added = {path for path, status in statuses.items() if status == 'A'}
        self.deleted = {path for path, status in statuses.items() if status == 'D'}
        self.graph = any(map(build_graph, self.paths)) or any(
            path.endswith('.rs') and under(path, 'crates') for path in self.added | self.deleted)
