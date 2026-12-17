"""Focused frame comparisons using the core-std release arms and gate."""
import argparse
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import statistics
import tempfile

import core_std_bench as core

# level, window log, frame checksum
PROFILES = {
    'store': (1, 17, False),
    'publication': (1, 17, True),
    'instance': (1, 19, False),
    'compiler': (3, 21, False),
    'stdlib': (9, 22, False),
    'package': (19, 23, False),
    'host': (19, 27, True),
    'text': (3, 18, True),
}
MODES = ('fresh', 'warm', 'stream', 'fresh-stream')


def sha(data):
    return hashlib.sha256(data).hexdigest()


def expected(data, size, iters):
    h = 0xcbf29ce484222325
    for i in range(iters):
        for value in (len(data), data[(i * 4099) % len(data)]):
            h = ((h ^ value) * 0x100000001b3) & ((1 << 64) - 1)
    return [iters, iters * size, h, len(data)]


def interval(ratios):
    """Distribution-free two-sided median interval, at least 95% coverage."""
    ordered = sorted(ratios)
    n = len(ordered)
    tail = 0
    bounds = None
    for k in range(n // 2):
        tail += math.comb(n, k)
        if 40 * tail > 2**n:
            break
        bounds = [ordered[k], ordered[-1 - k]]
    return bounds


def summarize(pairs):
    ratios = [Fraction(p['hirsel']['op_ns'], p['sota']['op_ns']) for p in pairs]
    bounds = interval(ratios)
    return dict(median=str(statistics.median(ratios)), worst=str(max(ratios)),
                interval95=list(map(str, bounds)) if bounds else None,
                arms={arm: dict(peak_kib=max(p[arm]['peak_kib'] for p in pairs),
                                median_MB_s=statistics.median(p[arm]['result'][1] * 1000 / p[arm]['op_ns']
                                                              for p in pairs)) for arm in core.ARMS})


def prepare(work, settings, src):
    (work / 'zstd.profile').write_text(''.join(f'{int(x)}\n' for x in settings))
    (work / 'zstd.input').write_bytes(src)


def checked(work, op, settings, src, plain, budget):
    prepare(work, settings, src)
    outputs = {}
    results = {}
    ns = {}
    regions = {}
    for arm in core.ARMS:
        if arm == 'hirsel' and budget:
            prepare(work, [*settings[:-1], budget], src)
        cmd = core.child(work, arm, 'zstd-bench-' + op, 1, core.FILL, True)
        out = core.run(cmd, cwd=work, capture_output=True, text=True).stdout
        if arm == 'hirsel' and budget:
            best, loops = core.structures_bench.last(out, 'BEST')
            if best < min(budget, 1000) * 500000 or loops <= 0:
                raise ValueError('invalid calibration')
            print(json.dumps(dict(operation=op, calibration_ns=best, loops=loops)), flush=True)
            prepare(work, settings, src)
        results[arm] = list(core.structures_bench.last(out, 'RESULT'))
        regions[arm], ns[arm] = core.done_regions(out)
        data = core.dump_of(out)
        if not data or results[arm] != expected(data, len(plain), 1):
            raise ValueError(f'{arm} {op} wrong result or empty output')
        if op == 'decode' and data != plain:
            raise ValueError(f'{arm} decoded bytes differ from input')
        outputs[arm] = data
    core.require_pair(dict(id=op), 1, results, regions, ns)
    return outputs


def time_pairs(args, work, settings, op, src, plain, outputs, label):
    prepare(work, settings, src)
    case = dict(id='zstd-bench-' + op)
    wanted = {arm: expected(data, len(plain), args.iters) for arm, data in outputs.items()}
    pairs = []
    for index in range(args.samples):
        pair = {}
        order = list(core.ARMS)[::1 if index % 2 == 0 else -1]
        for arm in order:
            rss = work / 'peak'
            cmd = core.child(work, arm, case['id'], args.iters, 'gate')
            row = core.structures_bench.gated(
                work, ['/usr/bin/time', '-o', rss, '-f', '%M', *cmd], args.perf, work / arm,
                count_cycles=bool(args.perf))
            row['peak_kib'] = int(rss.read_text())
            if list(row['result']) != wanted[arm] or row['peak_kib'] <= 0:
                raise ValueError(f'{arm} timed result differs from preflight or missing RSS')
            pair[arm] = row
        core.require_pair(case, args.iters, *({a: r[key] for a, r in pair.items()}
                                            for key in ('result', 'regions', 'op_ns')))
        pairs.append(pair)
        ratio = Fraction(pair['hirsel']['op_ns'], pair['sota']['op_ns'])
        print(json.dumps(dict(row=label, pair=index, order=order, ratio=str(ratio), raw=pair)), flush=True)
    print(json.dumps(dict(row=label, **summarize(pairs))), flush=True)


def exercise(args, work, plain, mode):
    level, window, checksum = PROFILES[args.profile]
    settings = [level, window, checksum, mode.startswith('fresh'),
                args.chunk if mode.endswith('stream') else 0, len(plain), 0]
    encoded = checked(work, 'encode', settings, plain, plain, args.calibrate_ms)
    frames = dict(encoded)
    decode = {}
    if args.frame:
        frames['original'] = args.frame.read_bytes()
    for name, frame in frames.items():
        decode[name] = checked(work, 'decode', settings, frame, plain, args.calibrate_ms)
    print(json.dumps(dict(profile=args.profile, mode=mode, settings=settings, input_sha256=sha(plain),
                          frames={k: dict(size=len(v), sha256=sha(v), ratio=len(plain) / len(v))
                                  for k, v in frames.items()})), flush=True)
    if args.samples:
        time_pairs(args, work, settings, 'encode', plain, plain, encoded, f'{mode}/encode')
        for name, frame in frames.items():
            time_pairs(args, work, settings, 'decode', frame, plain, decode[name], f'{mode}/decode/{name}')
    return {arm: sha(data) for arm, data in encoded.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('arms', type=Path)
    parser.add_argument('input', type=Path)
    parser.add_argument('--profile', required=True, choices=PROFILES)
    parser.add_argument('--sha256', help='refuse unverified input bytes when a corpus digest is available')
    parser.add_argument('--frame', type=Path, help='additional original frame for both decoders')
    parser.add_argument('--mode', choices=MODES, nargs='+', default=MODES)
    parser.add_argument('--chunk', type=int, default=16384)
    parser.add_argument('--iters', type=int, default=1)
    parser.add_argument('--samples', type=int, default=0, help='alternating pairs after preflight, zero checks only')
    parser.add_argument('--perf', help='perf command to measure gated instructions and cycles')
    parser.add_argument('--calibrate-ms', type=int, default=0, help='run native adaptive timer before fixed work')
    args = parser.parse_args()
    if args.chunk < 1 or args.iters < 1 or args.samples < 0 or args.calibrate_ms < 0:
        parser.error('positive chunk and iteration count, nonnegative samples and calibration required')
    plain = args.input.read_bytes()
    if args.sha256 and sha(plain) != args.sha256:
        parser.error('input SHA-256 mismatch')
    if args.profile == 'host' and len(plain) > 1 << 26:
        parser.error('libzstd may enable long-distance matching above 64 MiB with window log 27')
    if not plain:
        parser.error('empty input')
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for binary in core.ARMS.values():
            (work / binary).symlink_to((args.arms / binary).resolve(strict=True))
        (work / core.FILL).write_bytes(bytes(2))
        seen = {}
        for mode in args.mode:
            encoded = exercise(args, work, plain, mode)
            key = mode.endswith('stream')
            if seen.setdefault(key, encoded) != encoded:
                raise ValueError(f'{mode} fresh and reused frames differ')


if __name__ == '__main__':
    main()
