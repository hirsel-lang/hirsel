"""Measure the shipped SDK with the keynote2 null Place over real WebSockets."""
import argparse
import json
import math
from pathlib import Path
from statistics import median
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('diagnostic', type=Path, help='store-bench/tools/keynote2_diag.py')
    parser.add_argument('--out', required=True, type=Path)
    args = parser.parse_args()
    rounds = {'off': [], '40': []}
    for number in range(1, 4):
        directory = args.out.resolve() / f'round-{number}'
        subprocess.run([sys.executable, args.diagnostic, 'null', '--out', directory], check=True)
        rows = json.loads((directory / 'null.json').read_text())
        if [r['inflight'] for r in rows] != list(rounds):
            raise ValueError('missing keynote2 null workload')
        for row in rows:
            rates = (row['tps'], row['client_cpu_us_per_call'])
            if (row['failed'] != 0 or row['completed'] <= 0 or
                    any(rate is None or not math.isfinite(rate) or rate <= 0 for rate in rates)):
                raise ValueError(f"incomplete {row['label']} round in {directory}")
            rounds[row['inflight']].append(row)
    for depth, rows in rounds.items():
        print(json.dumps({'workload': f'keynote2-null-{depth}', 'rounds': len(rows),
                          'calls_per_second': median(r['tps'] for r in rows),
                          'cpu_us_per_call': median(r['client_cpu_us_per_call'] for r in rows)}))


if __name__ == '__main__':
    main()
