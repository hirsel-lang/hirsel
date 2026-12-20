#!/usr/bin/env python3
"""Run the @test laws of compiler/ workspace members.

    compiler_laws.py [MEMBER...]
    compiler_laws.py --compiler COMPILER [MEMBER...]

On Linux x86-64, runs each member through the supplied or staged standalone
native `hirsel test MEMBER --json` binary and reads package manifests via
the verified config exporter or projections, with no Rust CLI, runtime archive, Python
runtime wrapper, or Buck build dependency. On other hosts, --compiler preserves the
dev-compiler path.

The gate fails unless every @test its test sources declare was executed once and
passed, refusing missing, duplicate, unexpected, not-executed, or failed laws.
"""
import argparse
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
WORKSPACE = ROOT / 'compiler'
DEFAULT_MEMBERS = (
    'hirsel-source',
    'hirsel-source-laws',
    'hirsel-read-source',
    'hirsel-format',
    'hirsel-core-diag',
    'hirsel-registry-check',
)

for _entry in (str(ROOT), str(ROOT / 'core/tools'), str(ROOT / 'tools/self-hosting')):
    if _entry not in sys.path:
        sys.path.insert(0, _entry)

from scratch_xdg import scratch_xdg  # noqa: E402
from tools.lib import hcfg  # noqa: E402


def _read_manifest_native(path):
    """Read a package manifest via HIRSEL_CONFIG_EXPORTER, HIRSEL_CONFIG_PROJECTIONS,
    or the verified zero-import development config exporter."""
    if os.environ.get('HIRSEL_CONFIG_EXPORTER') or os.environ.get('HIRSEL_CONFIG_PROJECTIONS'):
        return hcfg.read(path, 'pkg_v1.Package')
    from tools.compiler_cycle.cache import emit_config_projections, stage_config_export

    info = stage_config_export(ROOT)
    raw = path.read_bytes()
    key = hcfg.projection_key('pkg_v1.Package', raw)
    row = emit_config_projections(Path(info['exporter']), {key: raw.hex()})[key]
    if row['status'] or row['stderr']:
        raise ValueError(f'{path}: config export failed: {row["stderr"].strip()}')
    return hcfg.validate(path, 'pkg_v1.Package', json.loads(row['stdout']))['value']


def declared(member, *, compiler=None):
    """The definitions of the @test laws in the member's test sources, plus any duplicates."""
    manifest_path = WORKSPACE / member / 'hirsel.hcfg'
    manifest = (hcfg.read(manifest_path, 'pkg_v1.Package', compiler)
                if compiler is not None else _read_manifest_native(manifest_path))
    identity = f"{manifest['name']}@{manifest['version'].split('.')[0]}"
    tests = hcfg.option(manifest['tests'])
    names = set()
    duplicates = []
    for file, module in tests['sources'] if tests else []:
        text = (WORKSPACE / member / file).read_text()
        for name in re.findall(r'^@test\s+fn\s+(\w+)', text, re.M):
            definition = f'{identity}/{module}/{name}'
            if definition in names:
                duplicates.append(definition)
            names.add(definition)
    return names, sorted(set(duplicates))


def check_report(member, expected, stdout, returncode, stderr=''):
    """Validate one member's `hirsel test --json` output against declared @test names."""
    try:
        doc = json.loads(stdout)
        if not isinstance(doc, dict) or doc.get('v') != 2 or doc.get('command') != 'test':
            raise ValueError('not a v2 test envelope')
        result = doc['result']
        if not isinstance(result, dict):
            raise ValueError('missing test result object')
        rows = result['tests']
        if not isinstance(rows, list):
            raise ValueError('tests is not a list')
    except (ValueError, KeyError, TypeError):
        diagnostic = stderr.strip() or stdout.strip()
        detail = f': {diagnostic}' if diagnostic else ''
        return [f'{member}: exit {returncode} without a test report{detail}'], 0

    problems = []
    seen = set()
    passed = 0
    for row in rows:
        if not isinstance(row, dict) or not isinstance(row.get('definition'), str):
            problems.append(f'{member}: malformed test row {row!r}')
            continue
        name = row['definition']
        if name in seen:
            problems.append(f'{member}: duplicate test result for {name}')
            continue
        seen.add(name)
        source = row.get('source')
        ok = row.get('passed') is True
        not_run = row.get('not_run') is True
        if source != 'executed' or not_run or not ok:
            problems.append(f'{member}: {name} {source} passed={row.get("passed")}')
        else:
            passed += 1

    missing = expected - seen
    problems += [f'{member}: {name} did not run' for name in sorted(missing)]
    unexpected = seen - expected
    problems += [f'{member}: unexpected test result {name}' for name in sorted(unexpected)]
    if result.get('passed') is not True and not problems:
        problems.append(f'{member}: report marked passed={result.get("passed")!r}')
    if returncode and not problems:
        problems.append(f'{member}: exit {returncode}')
    return problems, passed


def ensure_native_entry():
    """Ensure the checkout's verified standalone native launcher is staged and fresh."""
    from tools.compiler_cycle.cache import ensure_staged_hirsel

    return ensure_staged_hirsel()


def run_native_checked(member, hirsel=None):
    from tools.compiler_cycle.cache import staged_hirsel

    expected, dup_declared = declared(member)
    if dup_declared:
        return [f'{member}: duplicate @test declaration {name}' for name in dup_declared], 0
    if not expected:
        return [f'{member}: its test sources declare no @test'], 0
    binary = staged_hirsel() if hirsel is None else Path(hirsel)
    command = [str(binary), 'test', '--all', member, '--json']
    if member == 'hirsel-cli-args':
        command += ['--grant', 'Fs', '--grant', 'Tasks']
    result = subprocess.run(command, cwd=WORKSPACE, stdin=subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    problems, passed = check_report(member, expected, result.stdout, result.returncode, result.stderr)
    if not problems:
        print(f'{member}: {passed} laws passed')
    return problems, passed


def run_native(member, hirsel=None):
    problems, _ = run_native_checked(member, hirsel=hirsel)
    return problems


def run_compiler(compiler, runtime, member, scratch):
    expected, dup_declared = declared(member, compiler=compiler)
    if dup_declared:
        return [f'{member}: duplicate @test declaration {name}' for name in dup_declared]
    if not expected:
        return [f'{member}: its test sources declare no @test']
    command = [compiler, 'test', '--all', str(WORKSPACE / member), '--runtime', runtime,
               '--libraries', str(ROOT / 'core'), '--store', str(scratch / 'store'),
               '--test-cache', str(scratch / 'test-cache'), '--test-timeout', '300', '--json']
    env = os.environ | scratch_xdg(scratch / 'cache', scratch / 'state')
    result = subprocess.run(command, cwd=ROOT, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    problems, passed = check_report(member, expected, result.stdout, result.returncode, result.stderr)
    if not problems:
        print(f'{member}: {passed} laws passed')
    return problems


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--compiler', type=Path, default=None,
                        help='Use this compiler binary instead of staging a checkout entry.')
    parser.add_argument('--no-stage', action='store_true',
                        help='Require an already-staged development launcher without restaging.')
    parser.add_argument('members', nargs='*', default=list(DEFAULT_MEMBERS))
    args = parser.parse_args(argv)
    problems = []
    native = sys.platform == 'linux' and platform.machine() == 'x86_64'
    if args.compiler is not None and not native:
        runtime = str(Path(os.environ['HIRSEL_CORE_RT_ARCHIVE']).resolve())
        compiler = str(args.compiler.resolve())
        with tempfile.TemporaryDirectory(prefix='compiler-laws-') as scratch:
            for member in args.members:
                problems += run_compiler(compiler, runtime, member, Path(scratch) / member)
    else:
        if not native:
            print('compiler_laws: native checkout entry requires Linux x86-64; pass --compiler on other hosts',
                  file=sys.stderr)
            return 2
        from tools.compiler_cycle.cache import staged_hirsel

        if args.compiler is not None:
            hirsel = args.compiler.resolve()
        else:
            hirsel = staged_hirsel() if args.no_stage else ensure_native_entry()
        for member in args.members:
            problems += run_native(member, hirsel=hirsel)
        if not problems and args.members == list(DEFAULT_MEMBERS):
            problems += run_native('hirsel-cli-args', hirsel=hirsel)
        if not problems and args.members == list(DEFAULT_MEMBERS):
            import check_build_json_laws
            check_build_json_laws.verify_all("hirsel-source", hirsel=hirsel)
            print('check/build --json and Unicode LANG-11 consumer laws passed')
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == '__main__':
    sys.exit(main())
