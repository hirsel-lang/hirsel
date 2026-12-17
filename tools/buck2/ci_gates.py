#!/usr/bin/env python3
"""Run the checks that build, test or query the Buck graph."""

import argparse
from functools import cache
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from gate_paths import Changes, ROOT, under, workspace_paths

sys.path.insert(0, str(ROOT / 'tools'))
from check_ci_reach import check as check_ci_reach
from lib import hcfg


SOURCE_ROOTS = ('core/core', 'core/std', 'core/front/cases', 'core/programs', 'core/langarena')
FIXTURE_EXPECTATION = re.compile(r'^\s*//\s*expect:\s*(?:refuse|gap|resource)\b', re.MULTILINE)
DARWIN_IMPORT_LAW = 'root//:hirsel-core-rt-archives-darwin-import-law'


OPENAT2_SUITE = 'root//:core-driver-static-pie-openat2'
COMPILER = 'root//:hirsel-cli-bin-hirsel'
SYNTAX = 'root//:hirsel-core-syntax-bin-hirsel-core-syntax'
RUNTIME_PIC = 'root//:core-driver-runtime-pic'


LAUNCH_SETTINGS_PATHS = ('crates/hirsel-cli/src/request/dispatch.rs', 'crates/hirsel-cli-launcher/src/launch_settings.rs',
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


def is_refusal_fixture(path):
    """Coordinate-bearing refusal/gap fixtures are input bytes, not formatting targets."""
    return bool(FIXTURE_EXPECTATION.search((ROOT / path).read_text(errors='replace')))


def config_projection(path, schema='--auto'):
    return hcfg.projected(ROOT / path, schema, projections=hcfg.projection_path(ROOT))


def declared_foreign_sources(manifests, project):
    """Every source file its package manifest declares as a foreign module."""
    foreign = set()
    for manifest in manifests:
        projection = project(manifest)
        document = projection['value']
        if projection['root'] == 'pkg_v1.Workspace':
            document = hcfg.option(document['root_package'])
        if not document:
            continue
        for module, _ in hcfg.option(document['foreign']) or []:
            matches = [source for source, declared in document['sources'] if declared == module]
            if len(matches) == 1:
                foreign.add(str(Path(manifest).parent / matches[0]))
    return foreign


def case_mode(path, foreign):
    file = Path(path)
    if file.suffix == '.hcfg':
        return 'data'
    if path in foreign:
        return 'foreign'
    if under(path, 'core/core') and not under(path, 'core/core/tests'):
        return 'signatures'
    return 'source'


def case_modes(paths):
    """Select changed cases or the full tracked case set, with modes resolved before checking."""
    candidates = [p for p in paths if p.endswith(('.hirsel', '.hcfg')) and (ROOT / p).is_file()]
    if not candidates:
        return {}
    manifests = [path for path in workspace_paths(ROOT)
                 if Path(path).name == 'hirsel.hcfg' and (ROOT / path).is_file()]
    foreign = declared_foreign_sources(manifests, config_projection)
    return {path: case_mode(path, foreign) for path in candidates
            if (Path(path).suffix == '.hcfg' or under(path, *SOURCE_ROOTS) or path in foreign)
            and 'reports' not in Path(path).parts
            and not (ROOT / path).is_symlink()
            and not is_refusal_fixture(path)}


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
    with tempfile.TemporaryDirectory(prefix='hirsel-settings-config-') as config:
        env = dict(os.environ, XDG_CONFIG_HOME=config)
        if operator:
            runtime = build(RUNTIME_PIC)
            command.extend(('operator', '--runtime', str(runtime)))
            # The bare driver links the probe with the prepared LLVM, not an installed toolchain's.
            env['LLVM_SYS_231_PREFIX'] = str(ROOT / 'tools/buck2/toolchains/llvm-files')
        return subprocess.run(command, cwd=ROOT, env=env).returncode


def check_cases(cases):
    if not cases:
        return 0
    executable = build_executable(SYNTAX)
    status = 0
    for mode in ('foreign', 'signatures', 'source', 'data'):
        selected = [path for path, effective_mode in cases.items() if effective_mode == mode]
        if selected:
            flags = [] if mode == 'source' else [f'--{mode}']
            status = subprocess.run([str(executable), '--check', *flags, *selected], cwd=ROOT).returncode or status
    return status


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
        launch, operator = (True, True) if 'settings' in selected else settings_selection(paths)
        checks = (
            ('ci-reach', 'ci-reach' in selected, lambda: int(not check_ci_reach(ROOT))),
            ('heavy', 'heavy' in selected, run_heavy),
            ('settings', launch or operator, lambda: check_settings_reference(launch, operator, build)),
            ('compiler-metadata', 'compiler-metadata' in selected, lambda: check_compiler_metadata(build)),
            ('cases', 'cases' in selected and (args.full_tree or any(p.endswith(('.hirsel', '.hcfg')) for p in paths)),
             lambda: check_cases(case_modes(workspace_paths(ROOT) if args.full_tree else paths))),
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
