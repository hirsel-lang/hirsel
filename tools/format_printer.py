"""Build the Direct printer from a declared producer, check or write cases, and audit both passes."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tempfile


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import format_cases


def printer_inputs(root):
    """Freeze the producer's ordered units and bind their two package manifests too."""
    from tools.compiler_cycle.seed import load_bootstrap

    bootstrap = load_bootstrap()
    try:
        paths = bootstrap.package_units(root / 'compiler/hirsel-format')
    except bootstrap.Refused as error:
        raise ValueError(str(error)) from error
    paths.append((root / 'tools/self-hosting/format_laws.hirsel', 'main'))
    manifests = [(root / 'compiler' / package / 'hirsel.hcfg', '')
                 for package in ('hirsel-format', 'hirsel-source')]
    units, inputs = [], []
    for path, unit in manifests + paths:
        name = path.resolve(strict=True).relative_to(root).as_posix()
        data = path.read_bytes()
        inputs.append((name, unit, hashlib.sha256(data).hexdigest()))
        if unit:
            units.append((unit, data))
    return units, inputs


def printer_pin(inputs, image):
    return hashlib.sha256(json.dumps(inputs, separators=(',', ':')).encode() + b'\0' + image).hexdigest()


def read_printer(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_mode & 0o222 or not os.access(path, os.X_OK):
        raise ValueError(f'{path}: expected a read-only executable printer')
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), 'rb') as stream:
        if not os.path.samestat(info, os.fstat(stream.fileno())):
            raise ValueError(f'{path}: printer changed while opening')
        image = stream.read((4 << 20) + 1)
    if not image.startswith(b'\x7fELF') or len(image) > 4 << 20:
        raise ValueError(f'{path}: invalid Direct printer or exceeds 4 MiB')
    return image


@contextmanager
def verified_printer(root, path, pin):
    """Only run a private copy matched against an independently supplied producer pin."""
    image = read_printer(path)
    _, inputs = printer_inputs(root)
    if printer_pin(inputs, image) != pin:
        raise ValueError(f'{path}: wrong printer or stale formatter inputs')
    with tempfile.TemporaryDirectory(prefix='hirsel-printer-') as scratch:
        program = Path(scratch) / 'format'
        program.write_bytes(image)
        program.chmod(0o500)
        yield program
        if read_printer(program) != image or read_printer(path) != image or printer_inputs(root)[1] != inputs:
            raise ValueError(f'{path}: printer or formatter inputs changed during use')


def layout_printer(root, compiler, kit, compiler_sha256, program):
    from tools.compiler_cycle.producer import fresh_layout

    units, inputs = printer_inputs(root)
    result = fresh_layout(compiler, kit, units, program, expected_sha256=compiler_sha256)
    if result['rc']:
        raise ValueError(f"formatter layout failed ({result['rc']}): {result['stderr']}")
    image = read_printer(program)
    if hashlib.sha256(image).hexdigest() != result['candidate_sha256']:
        raise ValueError('formatter changed after layout')
    return printer_pin(inputs, image)


@contextmanager
def declared_printer(root, state, producer_sha256, *, output=None):
    """Lay out the printer with the declared producer and recheck that producer after use."""
    from tools.compiler_cycle.declared import open_declared
    from tools.compiler_cycle.errors import Refused

    try:
        with tempfile.TemporaryDirectory(prefix='hirsel-case-printer-',
                                         dir=output.parent if output else None) as scratch:
            work = Path(scratch)
            producer = open_declared(state, producer_sha256, root / 'compiler', work)
            program = work / 'format'
            pin = layout_printer(root, producer['path'], producer['kit'],
                                 producer['record']['producer_sha256'], program)
            with verified_printer(root, program, pin) as printer:
                yield printer, pin
            with tempfile.TemporaryDirectory(dir=work) as verify:
                open_declared(state, producer_sha256, root / 'compiler', Path(verify))
            if output:
                os.link(program, output)
    except Refused as error:
        raise ValueError(str(error)) from error


def workspace_cases(root, paths, project):
    listed = subprocess.check_output(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard'],
                                     cwd=root).decode().split('\0')
    present = sorted({p for p in listed if p and (root / p).is_file() and not (root / p).is_symlink()})
    selected = present
    if paths:
        selected = []
        for path in paths:
            name = Path(path).absolute().relative_to(root).as_posix()
            if name not in present:
                raise ValueError(f'{path}: not a workspace file')
            selected.append(name)
    return format_cases.checked(selected, lambda path: (root / path).read_bytes(), project, present)


def render(printer, mode, data):
    run = subprocess.run([printer] if mode == 'data' else [printer, mode], input=data, capture_output=True)
    if run.returncode or run.stderr:
        return None, run.stderr.decode(errors='replace').strip() or f'exit {run.returncode}'
    return run.stdout, None


def format_cases_with(root, printer, cases, write):
    """Check prints differing paths. Write prepares every case first and writes nothing after a refusal."""
    originals = {path: (root / path).read_bytes() for path in cases}
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        rendered = dict(zip(cases, pool.map(lambda path: render(printer, cases[path], originals[path]), cases)))
    refused = {path: reason for path, (_, reason) in rendered.items() if reason}
    for path, reason in sorted(refused.items()):
        print(f'{path}: {cases[path]} formatter refused: {reason}', file=sys.stderr)
    differing = sorted(path for path, (text, _) in rendered.items() if text is not None and text != originals[path])
    if refused:
        return 1
    if not write:
        for path in differing:
            print(path)
        return 1 if differing else 0
    for path in differing:
        target = root / path
        if target.read_bytes() != originals[path]:
            raise ValueError(f'{path}: changed during formatting')
        temporary = target.with_name(f'.{target.name}.fmt')
        temporary.write_bytes(rendered[path][0])
        temporary.chmod(stat.S_IMODE(target.stat().st_mode))
        os.replace(temporary, target)
    return 0


def audit_batch(formatter, mode, action, args, expected, *, cwd=None):
    records = subprocess.check_output([formatter, action, f'--{mode}', *args], cwd=cwd).split(b'\0')
    if records.pop() != b'' or len(records) % 3:
        raise ValueError(f'{mode}: malformed audit output')
    outcomes = {}
    for index in range(0, len(records), 3):
        raw_path, outcome, reason = records[index:index + 3]
        name = Path(os.fsdecode(raw_path))
        if name not in expected or name in outcomes:
            raise ValueError(f'{mode}: unexpected or repeated audit row {name}')
        outcomes[name] = dict(outcome=outcome.decode(), reason=reason.decode())
    if outcomes.keys() != expected.keys():
        raise ValueError(f'{mode}: missing audit rows for {expected.keys() - outcomes.keys()}')
    return outcomes


def audit_printed(formatter, printer, mode, files, *, cwd=None):
    with tempfile.TemporaryDirectory(prefix='hirsel-rendered-') as scratch:
        return _render(formatter, printer, mode, files, Path(scratch), cwd)


def _render(formatter, printer, mode, files, scratch, cwd):
    outcomes = audit_batch(formatter, mode, '--audit-original', files, files, cwd=cwd)
    triples = {}
    for index, (original, row) in enumerate(outcomes.items()):
        if row['outcome'] != 'original-only':
            continue
        first = scratch / f'{index}.first'
        second = scratch / f'{index}.second'
        for source, target in [(original, first), (first, second)]:
            command = [printer] if mode == 'data' else [printer, mode]
            run = subprocess.run(command, input=(Path(cwd or '.') / source).read_bytes(), capture_output=True)
            if run.returncode or run.stderr:
                row.update(outcome='formatter-refusal' if source == original else 'non-idempotent',
                           reason=run.stderr.decode(errors='replace').strip() or f'exit {run.returncode}')
                break
            target.write_bytes(run.stdout)
        else:
            triples[original] = (original, first, second)
    if triples:
        args = [path for paths in triples.values() for path in paths]
        outcomes.update(audit_batch(formatter, mode, '--audit-rendered', args, triples, cwd=cwd))
    return outcomes


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('check', 'write'))
    parser.add_argument('paths', nargs='*', help='Workspace files; all selected cases when omitted')
    parser.add_argument('--producer-state', type=Path, required=True,
                        help='Declared Direct producer state from tools/compiler_cycle/declared.py')
    parser.add_argument('--producer-sha256', required=True, help='Independent pin of the producer binding')
    parser.add_argument('--config-projections', type=Path, required=True,
                        help=f'Corpus projections from {format_cases.PRODUCER}')
    parser.add_argument('--config-projections-sha256', required=True)
    args = parser.parse_intermixed_args(argv)
    root = format_cases.ROOT
    try:
        with format_cases.declared_projection(args.config_projections, args.config_projections_sha256) as project:
            cases = workspace_cases(root, args.paths, project)
        if not cases:
            return 0
        with declared_printer(root, args.producer_state.absolute(), args.producer_sha256) as (printer, _):
            return format_cases_with(root, printer, cases, args.action == 'write')
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f'format: {error}')


if __name__ == '__main__':
    sys.exit(main())
