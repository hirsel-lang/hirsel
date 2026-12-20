#!/usr/bin/env python3
"""Run the checks that build, test or query the Buck graph."""

import argparse
from functools import cache
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

from gate_paths import Changes, ROOT, under

sys.path.insert(0, str(ROOT / 'tools'))
from check_ci_reach import check as check_ci_reach


DARWIN_IMPORT_LAW = 'root//:desktop-runtime-archives-darwin-import-law'


OPENAT2_SUITE = 'root//:hirsel-core-rt-unittest-openat2'
COMPILER = 'root//:hirsel-native'


LAUNCH_SETTINGS_PATHS = ('tools/self-hosting/prepared_cli.hirsel', 'compiler/hirsel-cli-args/settings_data.hirsel',
                         'docs/launch-settings.md', 'core/tools/settings_reference.py')
# `--libraries core` reads core and std whole; the scripts read the std API contracts and index there.
COMPILER_METADATA_PATHS = ('core/core', 'core/std', 'core/tools/std_api_index.py',
                           'core/tools/check_std_api_recipes.py')
# The local check gates on what can change the std interface or a recipe's check: library sources,
# manifests and API contracts, not the package tests (no std API module lives under `tests`).
COMPILER_METADATA_SUFFIXES = ('.hirsel', '.hcfg', '.md')


CI_REACH_ROOTS = ('.github', 'tools/ci', 'tools/tests', 'proofs', 'tools/toolchain-dist/full-tests',
                  'tools/check_ci_reach.py')


BUCK2 = ROOT / '.buck2/bin/buck2'


def build_executable(target):
    built = subprocess.run([str(BUCK2), 'build', '--show-json-output', target],
                 check=True, cwd=ROOT, stdout=subprocess.PIPE, text=True).stdout
    return ROOT / json.loads(built)[target]


def check_compiler_metadata(build=build_executable):
    """The std operation index and std API recipes match the compiler built from this tree."""
    compiler = build(COMPILER)
    with tempfile.TemporaryDirectory(prefix='hirsel-api-index-') as work:
        config = Path(work) / 'config'
        config.mkdir()
        env = dict(os.environ, HIRSEL=str(compiler), XDG_CONFIG_HOME=str(config))
        index = subprocess.run([sys.executable, str(ROOT / 'core/tools/std_api_index.py'), '--check'],
                     cwd=work, env=env)
        if index.returncode:
            return index.returncode
        return subprocess.run(
            [sys.executable, str(ROOT / 'core/tools/check_std_api_recipes.py'), '--compiler', str(compiler)],
            cwd=ROOT, env=env).returncode


def check_settings_reference(launch, operator, build=build_executable):
    """docs/launch-settings.md matches the compiler and docs/operator-settings.md matches its
    declarations, each as selected."""
    compiler = build(COMPILER)
    command = [sys.executable, str(ROOT / 'core/tools/settings_reference.py'), '--check', '--compiler', str(compiler)]
    if launch:
        command.append('launch')
    if operator:
        command.append('operator')
    with tempfile.TemporaryDirectory(prefix='hirsel-settings-config-') as config:
        env = dict(os.environ, XDG_CONFIG_HOME=config)
        return subprocess.run(command, cwd=ROOT, env=env).returncode


FORMAT_CASES = 'compiler/hirsel-format-cases'
CASE_SUFFIXES = ('.hirsel', '.hcfg')


def check_cases(paths, full_tree, build=build_executable):
    """Check changed cases, or every workspace case, with the tree's formatter without rewriting them."""
    present = [p for p in paths if p.endswith(CASE_SUFFIXES) and (ROOT / p).is_file() and not (ROOT / p).is_symlink()]
    if not full_tree and not present:
        return 0
    listed = subprocess.run(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard'],
                            cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout.split(b'\0')
    workspace = b'\0'.join(sorted({p for p in listed if p and (ROOT / os.fsdecode(p)).is_file()
                                    and not (ROOT / os.fsdecode(p)).is_symlink()}))
    compiler = build(COMPILER)
    # The compiler writes only beneath its workspace, so the tool builds into a scratch member path.
    with tempfile.TemporaryDirectory(prefix='format-cases-', dir=ROOT / 'compiler') as scratch:
        tool = Path(scratch) / 'format-cases'
        subprocess.run([str(compiler), 'build', FORMAT_CASES.removeprefix('compiler/'), '--frozen',
                        '-o', str(tool.relative_to(ROOT / 'compiler')), '--grant', 'Stdout', '--grant', 'Stderr',
                        '--grant', 'Stdin', '--grant', 'ReadOnlyDir=/'], cwd=ROOT / 'compiler', check=True)
        return subprocess.run([str(tool), 'check', str(ROOT), *([] if full_tree else present)],
                              input=workspace).returncode


def settings_selection(paths):
    launch = any(under(path, *LAUNCH_SETTINGS_PATHS, 'crates/hirsel-config-schema') for path in paths)
    operator_candidates = ('core/core', 'core/std', 'core/programs', 'core/vendor', 'core/tools',
                           'compiler', 'crates', 'docs/operator-settings.md')
    if not any(under(path, *operator_candidates) for path in paths):
        return launch, False
    sys.path.insert(0, str(ROOT / 'core/tools'))
    import settings_reference

    # A manifest change can remove a source from the current input list.
    if any(under(path, 'core/vendor') or
           (under(path, 'core/programs', 'core/std') and Path(path).name == 'hirsel.hcfg')
           for path in paths):
        return launch, True
    declarations = set(settings_reference.DECLARATIONS)
    if not any(path in declarations or under(path, 'docs/operator-settings.md', 'core/tools')
               or (under(path, 'core/core', 'core/std', 'core/programs') and path.endswith('.hirsel'))
               for path in paths):
        return launch, False
    return launch, not set(paths).isdisjoint(settings_reference.operator_inputs())


def run_heavy():
    commands = [
        ('apple-check', 'build', '--keep-going', '--materializations', 'none', 'root//:apple-check'),
        ('darwin-import-law', 'test', DARWIN_IMPORT_LAW),
        ('openat2', 'test', '-j4', OPENAT2_SUITE),
        ('release-archives', 'build', '--target-platforms', '//tools/buck2:release',
         '--materializations', 'none', 'root//:native-host-release-archives'),
    ]
    for name, *command in commands:
        print(f'ci_gates: {name}', flush=True)
        if status := subprocess.run([str(BUCK2), *command], cwd=ROOT).returncode:
            return status
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument('--changed', action='store_true', help='Run the affected non-heavy gates.')
    mode.add_argument('--full-tree', action='store_true', help='Check all sources and include the heavy gates.')
    flags = ('cases', 'compiler-metadata', 'settings', 'ci-reach', 'heavy')
    for flag in flags:
        parser.add_argument(f'--{flag}', action='store_true', help=f'Run the {flag} gate.')
    args = parser.parse_args(argv)
    explicit = {flag for flag in flags if getattr(args, flag.replace('-', '_'))}
    if not (explicit or args.changed or args.full_tree):
        parser.error('select a gate, --changed, or --full-tree')

    changes = Changes(ROOT) if args.changed or (args.cases and not args.full_tree) else None
    paths = changes.paths if changes else []
    selected = set(explicit)
    if args.full_tree and not explicit:
        selected.update(flags)
    if args.changed:
        selected.add('cases')
        if any(path in COMPILER_METADATA_PATHS[2:]
               or (under(path, *COMPILER_METADATA_PATHS[:2]) and 'tests' not in Path(path).parts
                   and path.endswith(COMPILER_METADATA_SUFFIXES)) for path in paths):
            selected.add('compiler-metadata')
        if changes.graph or any(under(path, *CI_REACH_ROOTS) for path in paths):
            selected.add('ci-reach')

    try:
        # Metadata and settings share the compiler. Buck caches its targets across runs.
        build = cache(build_executable)
        launch, operator = (True, True) if 'settings' in selected else settings_selection(paths if args.changed else [])
        checks = (
            ('ci-reach', 'ci-reach' in selected, lambda: int(not check_ci_reach(ROOT))),
            ('heavy', 'heavy' in selected, run_heavy),
            ('settings', launch or operator, lambda: check_settings_reference(launch, operator, build)),
            ('compiler-metadata', 'compiler-metadata' in selected, lambda: check_compiler_metadata(build)),
            ('cases', 'cases' in selected and (args.full_tree or any(p.endswith(('.hirsel', '.hcfg')) for p in paths)),
             lambda: check_cases(paths, args.full_tree, build)),
        )
        for name, enabled, check in checks:
            if enabled:
                print(f'ci_gates: {name}', flush=True)
                if status := check():
                    return status
    except subprocess.CalledProcessError as error:
        print(f'ci_gates: {error}', file=sys.stderr)
        return error.returncode or 1
    except (OSError, ValueError) as error:
        print(f'ci_gates: {error}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
