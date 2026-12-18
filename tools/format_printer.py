"""Run both Direct passes against the independent syntax and anchor oracle."""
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
