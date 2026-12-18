#!/usr/bin/env python3
"""Run disk Store evaluator laws.

The disk crash cuts and count scenarios run in the simulator
(store_w2_cut_laws.hirsel and store_w2_count_laws.hirsel)."""
import argparse
import contextlib
import json
from pathlib import Path
import re
import tempfile

from std_native import ROOT, Evaluator
from store_tests import inputs

INSTRUCTION_ALLOWANCES = {'pack_bound': 1_622_341_249}

LAWS = ('frames', 'paged_manifest', 'page_emission', 'paged_inventory', 'page_location_closure',
        'paged_generation', 'import_read_boundaries', 'opening', 'db', 'watermark_reissue',
        'db_refusal', 'schema_refusal', 'publish_refusal', 'pack_bound', 'branches', 'resident_charge')
MANIFEST_LAWS = frozenset({'paged_manifest', 'page_emission', 'page_location_closure'})

ASSEMBLY_OWNER = 'core-ops-914'
KNOWN_ASSEMBLY = frozenset({'opening', 'db', 'db_refusal', 'schema_refusal', 'pack_bound'})


def known_assembly(row):
    return (row.get('engine') == 'evaluator' and row.get('law') in KNOWN_ASSEMBLY
            and re.fullmatch(r'not well formed: f[0-9]+: a[0-9]+: base is not a pointer',
                             row.get('result', {}).get('error', '')) is not None)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--root', type=Path, default=ROOT)
    p.add_argument('--evaluator', type=Path, required=True)
    p.add_argument('--backend', action='append', choices=['evaluator'])
    p.add_argument('--report', type=Path)
    p.add_argument('--test-threads', type=int, choices=[1], default=1)
    args = p.parse_args()
    rows = []
    with tempfile.TemporaryDirectory(prefix='hirsel-store-disk-laws-') as tmp, contextlib.ExitStack() as resources:
        work = Path(tmp)
        manifest = work / 'inputs.json'
        manifest.write_text(json.dumps(inputs(args.root.resolve(), tests=True)))
        evaluator = resources.enter_context(Evaluator(args.evaluator.resolve()))
        for engine in args.backend or ['evaluator']:
            for name in LAWS:
                module = 'manifest' if name in MANIFEST_LAWS else 'store'
                result = evaluator.evaluate(manifest, f'store@1/{module}/disk_law_{name}',
                                            instructions=INSTRUCTION_ALLOWANCES.get(name))
                try:
                    report = json.loads(result.stdout)
                except ValueError:
                    report = {'stdout': result.stdout.decode(errors='replace'), 'stderr': result.stderr.decode(errors='replace')}
                good = result.returncode == 0 and report.get('outcome') == {'kind': 'returned', 'values': [1]}
                rows.append(dict(engine=engine, law=name, passed=good, result=report))
                print(f'{engine} {name}: {"PASS" if good else "FAIL"}', flush=True)
    failures = [row for row in rows if not row['passed']]
    for row in failures:
        if known_assembly(row):
            row['known_failure_owner'] = ASSEMBLY_OWNER
    if args.report:
        args.report.write_text(json.dumps(rows, indent=2) + '\n')
    if failures:
        print(json.dumps(failures, indent=2))
    known = sum(known_assembly(row) for row in failures)
    if known:
        print(f'{known} known evaluator assembly failures ride; owner {ASSEMBLY_OWNER}', flush=True)
    return int(any(not known_assembly(row) for row in failures))


if __name__ == '__main__':
    raise SystemExit(main())
