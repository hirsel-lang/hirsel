"""Judge warm build cost and code identity for the LLVM engine."""
import argparse
import importlib.util
import json
import math
from pathlib import Path
import re
import shutil
import sys

from llvm_lock import parse_lock


SINGLE_SAMPLE_SOURCE = '8b13c2585ac114773d28d7dcef8b43e3a131c026'


def geomean(xs):
    return math.exp(sum(map(math.log, xs)) / len(xs))


def warm_spread(programs, tags):
    pairs = [(programs[t]['warm'], programs[t]['warm_repeat']) for t in tags]
    return geomean([max(pair) / min(pair) for pair in pairs])


def warm_comparison(ratio, baseline, spread, single_sample):
    lower, upper = baseline / spread, baseline * spread
    verdict = 'equal' if single_sample else 'inconclusive'
    if ratio < lower:
        verdict = 'better'
    elif ratio > upper:
        verdict = 'worse'
    return dict(baseline=baseline, lower=lower, upper=upper, verdict=verdict)


def validate_rows(sides, tags, single_sample):
    counts = ('warm', 'cold') if single_sample else ('warm', 'cold', 'warm_repeat')
    for side in ('stock', 'candidate'):
        rows = sides.get(side)
        if not isinstance(rows, dict) or rows.keys() != set(tags):
            raise ValueError(f'{side} measurements do not match selected programs')
        for tag, row in rows.items():
            if not isinstance(row, dict):
                raise ValueError(f'{side} {tag}: missing measurement')
            for key in counts:
                if type(row.get(key)) is not int or row[key] <= 0:
                    raise ValueError(f'{side} {tag}: invalid {key} instruction count')
            if single_sample and 'warm_repeat' in row:
                raise ValueError(f'{side} {tag}: unexpected repeat from single-sample pin')
            if not isinstance(row.get('text'), str) or not re.fullmatch('[0-9a-f]{64}', row['text']):
                raise ValueError(f'{side} {tag}: invalid .text digest')


def report_guard(sides, training, held_out, out, previous_warm, *, source=None):
    tags = training + held_out
    if not training or not held_out or len(set(tags)) != len(tags):
        raise ValueError('expected nonempty, disjoint training and held-out jobs with unique tags')
    single_sample = source == SINGLE_SAMPLE_SOURCE
    validate_rows(sides, tags, single_sample)
    stock, candidate = sides['stock'], sides['candidate']

    def ratio(group, field):
        return geomean([candidate[t][field] / stock[t][field] for t in group])

    def spread(group):
        # The two libraries can vary in opposite directions.
        return 1.0 if single_sample else warm_spread(stock, group) * warm_spread(candidate, group)

    def group_result(group):
        return dict(tags=group, warm=ratio(group, 'warm'), spread=spread(group))

    warm = ratio(tags, 'warm')
    band = spread(tags)
    comparisons = {'stock': warm_comparison(warm, 1.0, band, single_sample)}
    if previous_warm is not None:
        comparisons['previous pin'] = warm_comparison(warm, previous_warm, band, single_sample)
    held = group_result(held_out)
    held['stock'] = warm_comparison(held['warm'], 1.0, held['spread'], single_sample)
    differing = [t for t in tags if stock[t]['text'] != candidate[t]['text']]
    report = dict(programs=sides, differing=differing, warm=warm, cold=ratio(tags, 'cold'),
                  warm_comparisons=comparisons, training=group_result(training), held_out=held)
    failures = [f'.text differs on {t}' for t in differing]
    if single_sample and warm == 1:
        failures.append('warm build cost geomean must be strictly below stock')
    print(f"engine_llvm guard: warm {warm:.10f}, cold {report['cold']:.3f}, "
          f"training {report['training']['warm']:.10f}, held-out {held['warm']:.10f}, "
          f"{len(tags) - len(differing)}/{len(tags)} .text identical")

    def check(label, value, comparison):
        verdict = comparison['verdict']
        bounds = f"[{comparison['lower']:.10f}, {comparison['upper']:.10f}]"
        print(f'engine_llvm guard: {label}: {verdict} (band {bounds})', flush=True)
        if verdict == 'worse':
            failures.append(f'{label} geomean {value:.10f} exceeds band {bounds}')

    for name, comparison in comparisons.items():
        check(f'warm vs {name}', warm, comparison)
    check('held-out warm vs stock', held['warm'], held['stock'])
    report['failures'] = failures
    (out / 'guard.json').write_text(json.dumps(report, indent=1, allow_nan=False))
    for failure in failures:
        print('engine_llvm guard: FAIL', failure, file=sys.stderr)
    return 1 if failures else 0


def run(benchmark, args, identity, *, source=None, **measure_options):
    if args.previous_warm is not None and not (0 < args.previous_warm < math.inf):
        raise ValueError('invalid previous warm ratio')
    compiler, runtime = Path(identity['compiler']), Path(identity['runtime'])
    if args.out.exists():
        shutil.rmtree(args.out)
    inputs = args.out / 'inputs'
    inputs.mkdir(parents=True)
    training = benchmark.training(inputs)
    held_out = benchmark.held_out(inputs)
    jobs = training + held_out
    sides = {}
    for side, library in (('stock', args.stock), ('candidate', args.candidate)):
        exe = benchmark.shadow(library, compiler, args.out / side / 'shadow')
        sides[side] = benchmark.measure(exe, runtime, jobs, args.out / side, **measure_options)
    return report_guard(sides, [t for t, _ in training], [t for t, _ in held_out],
                        args.out, args.previous_warm, source=source)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('benchmark', type=Path)
    parser.add_argument('arch', choices=('x86_64', 'aarch64'))
    parser.add_argument('stock', type=Path)
    parser.add_argument('candidate', type=Path)
    parser.add_argument('out', type=Path)
    parser.add_argument('--artifacts', type=Path, required=True)
    args = parser.parse_args()
    lock = parse_lock(Path(__file__).with_name('llvm-23.lock').read_text())
    source, = lock['engine_llvm_guard_source']
    if source != SINGLE_SAMPLE_SOURCE:
        parser.error(f'unsupported single-sample guard source {source}')
    key = 'engine_llvm_guard_aarch64' if args.arch == 'aarch64' else 'engine_llvm_guard'
    args.previous_warm = float(lock[key][0])
    spec = importlib.util.spec_from_file_location('engine_llvm', args.benchmark)
    benchmark = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(benchmark)
    return run(benchmark, args, json.loads(args.artifacts.read_text()), source=source)


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(f'engine_llvm guard: FAIL {error}')
