#!/usr/bin/env python3
"""Audit the regular tracked Hirsel and HCFG blobs of one commit without formatting the checkout."""
import argparse
from collections import Counter, defaultdict
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().with_name('buck2')))
import ci_gates
from format_printer import audit_batch, audit_printed, verified_printer


SUFFIXES = ('.hirsel', '.hcfg')
MODES = ('source', 'signatures', 'foreign', 'data')
GENERATED = {
    'core/langarena/layout/graph_inputs.hirsel': 'core/langarena/layout/generate.py',
    'core/programs/runner/runner_wire.hirsel': 'core/tools/frame_vectors.py',
    'core/programs/store/store_corpus_format25.hirsel': 'tools/decoder-fuzz/fixtures.py',
    'core/std/char.hirsel': 'core/tools/unicode_tables.py',
    'core/std/string.hirsel': 'core/tools/unicode_tables.py',
    'core/std/tests/string_normalization.hirsel': 'core/tools/unicode_tables.py',
}


def git(*args, data=None):
    return subprocess.check_output(['git', '--no-replace-objects', *args], cwd=ci_gates.ROOT, input=data)


def tracked_corpus(revision):
    sha = git('rev-parse', '--verify', '--end-of-options', f'{revision}^{{commit}}').decode().strip()
    paths = {}
    for entry in git('ls-tree', '-r', '-z', '--full-tree', sha).split(b'\0')[:-1]:
        fields, raw_path = entry.split(b'\t', 1)
        mode, kind, oid = fields.split()
        path = os.fsdecode(raw_path)
        if mode in (b'100644', b'100755') and kind == b'blob' and path.endswith(SUFFIXES):
            if path in paths:
                raise ValueError(f'{sha}: duplicate tree path {path!r}')
            paths[path] = oid
    if not paths:
        raise ValueError(f'{sha}: empty formatter corpus')
    return sha, paths


def committed_bytes(paths):
    oids = sorted(set(paths.values()))
    result = io.BytesIO(git('cat-file', '--batch', data=b'\n'.join(oids) + b'\n'))
    blobs = {}
    for oid in oids:
        fields = result.readline().split()
        if len(fields) != 3 or fields[:2] != [oid, b'blob']:
            raise ValueError(f'{oid.decode()}: expected Git blob, got {fields}')
        size = int(fields[2])
        blob = result.read(size)
        if len(blob) != size or result.read(1) != b'\n':
            raise ValueError(f'{oid.decode()}: truncated Git blob')
        blobs[oid] = blob
    if result.read(1):
        raise ValueError('unexpected bytes after Git blob batch')
    return {path: blobs[oid] for path, oid in paths.items()}


def original_byte_reason(path, data):
    if match := ci_gates.FIXTURE_EXPECTATION.search(data.decode(errors='replace')):
        return match.string[match.start():].strip().splitlines()[0]
    return None


def audit_rows(formatter, paths, blobs, printer):
    manifests = [path for path in paths if Path(path).name == 'hirsel.hcfg']
    foreign = ci_gates.declared_foreign_sources(manifests, lambda path: ci_gates.hcfg.projected(
        ci_gates.ROOT / path, projections=ci_gates.hcfg.projection_path(ci_gates.ROOT), input_bytes=blobs[path]))
    rows = {}
    batches = defaultdict(dict)
    with tempfile.TemporaryDirectory(prefix='hirsel-format-corpus-') as scratch:
        for index, (path, oid) in enumerate(sorted(paths.items())):
            data = blobs[path]
            original = original_byte_reason(path, data)
            mode = ci_gates.case_mode(path, foreign)
            rows[path] = {'path': path, 'mode': mode, 'blob': oid.decode()}
            if original:
                rows[path]['original_byte_reason'] = original
            if owner := GENERATED.get(path):
                rows[path]['generator'] = owner
            name = Path(scratch) / str(index)
            name.write_bytes(data)
            batches[mode, bool(original)][name] = path

        for (mode, original_only), files in batches.items():
            if original_only:
                outcomes = audit_batch(formatter, mode, '--audit-original', files, files)
            else:
                outcomes = audit_printed(formatter, printer, mode, files)
            for name, result in outcomes.items():
                rows[files[name]].update(result)
    if rows.keys() != paths.keys() or any('outcome' not in row for row in rows.values()):
        raise ValueError('corpus outcomes do not match the tracked path set exactly')
    return list(rows.values())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('revision', help='Commit whose tree and blobs form the corpus')
    parser.add_argument('--formatter', type=Path, required=True, help='Built hirsel-core-syntax executable with the audit entry points')
    parser.add_argument('--printer', type=Path, required=True, help='Direct printer from format_laws.py')
    parser.add_argument('--printer-pin', required=True, help='Independent printer and source pin from format_laws.py')
    parser.add_argument('--output', type=Path, required=True, help='Per-path JSON outcome report')
    args = parser.parse_args()
    sha, paths = tracked_corpus(args.revision)
    formatter = args.formatter.resolve(strict=True)
    with verified_printer(ci_gates.ROOT, args.printer, args.printer_pin) as printer:
        rows = audit_rows(formatter, paths, committed_bytes(paths), printer)
    counts = Counter(Path(path).suffix for path in paths)
    outcomes = Counter(row['outcome'] for row in rows)
    cohorts = Counter(row['mode'] for row in rows if row['outcome'] in ('stable', 'canonical-drift'))
    args.output.write_text(json.dumps({
        'sha': sha, 'printer': str(args.printer.absolute()), 'printer_pin': args.printer_pin, 'oracle': str(formatter),
        'counts': counts, 'outcomes': outcomes, 'verified_by_mode': cohorts, 'rows': rows,
    }, indent=2, ensure_ascii=True) + '\n')
    print(f'{sha}: {dict(counts)}; {dict(outcomes)}; verified by mode {dict(cohorts)}')
    return int(any(not cohorts[mode] for mode in MODES) or any(
        row['outcome'] not in ('stable', 'canonical-drift')
        and not (row.get('original_byte_reason') and row['outcome'] in
                 ('original-only', 'syntax-refusal', 'resource-refusal')) for row in rows))


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f'fmt_corpus: {error}')
