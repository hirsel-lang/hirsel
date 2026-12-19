"""Focused frame comparisons using the core-std release arms and gate."""
import argparse
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import statistics
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'structures'))
import structures_bench  # noqa: E402

ARMS = {'hirsel': 'core-std-hirsel', 'sota': 'core-std-sota'}
FILL = structures_bench.FILL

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
# input SHA-256, profile, modes, stream chunk, libzstd 1.5.7 frame length and SHA-256
CONTROLS = {
    'std': ('25ad0229dcd7aba689019ac5d4a79c329e8e6f98ddf8aee0d6e9d5b66113910b',
            'stdlib', ('fresh',), 16384,
            59257, '0399d47a7636ef80c9f161e1d9955ecff7fc86b3cb8c53c17d9af405c2861e60'),
    'package': ('3bb21ca80f938b38fd3d400ccaddda233dba36f8f819a74dad21e4d6534b2e84',
                'package', ('warm', 'stream'), 8192,
                41246, '6f868b4545184a222c9956c312f8957253debc6d9d8bdc3cd49b9d42f2df6a31'),
}



def child(kit, arm, case, iters, gate, dump=False):
    gate_arg = gate if arm == 'hirsel' else str(kit / gate)
    return [kit / ARMS[arm], case, iters, gate_arg, *(['dump'] if dump else [])]


def done_regions(stdout):
    """(region count, summed ns) of the DONE lines in an ungated child's `stdout`."""
    ns = [int(line.split()[1]) for line in stdout.splitlines() if line.startswith('DONE ')]
    return len(ns), sum(ns)


def dump_of(stdout):
    rows = [line.split()[1] if len(line.split()) > 1 else '' for line in stdout.splitlines()
            if line.startswith('DUMP')]
    if not rows:
        raise RuntimeError('no DUMP line')
    return bytes.fromhex(rows[-1])


def require_pair(case, iters, results, regions, ns):
    """Refuse a timed pair: each arm times one positive region of `iters` iterations and both do equal work."""
    for arm in ARMS:
        if regions[arm] != 1:
            raise ValueError(f"{case['id']} {arm} timed {regions[arm]} regions, expected exactly one")
        if ns[arm] <= 0:
            raise ValueError(f"{case['id']} {arm} timed region is not positive ({ns[arm]} ns)")
        if len(results[arm]) != 4 or min(results[arm]) < 0:
            raise ValueError(f"{case['id']} {arm} RESULT {results[arm]} is not <iters> <bytes> <checksum> <extra>")
        if results[arm][0] != iters:
            raise ValueError(f"{case['id']} {arm} ran {results[arm][0]} iterations, configured {iters}")
    if results['hirsel'][1] != results['sota'][1]:
        raise ValueError(f"{case['id']} arms did unequal work: bytes {results['hirsel'][1]} vs {results['sota'][1]}")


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
    first, second = pairs[0]
    ratios = [Fraction(p[first]['op_ns'], p[second]['op_ns']) for p in pairs]
    bounds = interval(ratios)
    return dict(median=str(statistics.median(ratios)), worst=str(max(ratios)),
                interval95=list(map(str, bounds)) if bounds else None,
                arms={arm: dict(peak_kib=max(p[arm]['peak_kib'] for p in pairs),
                                median_MB_s=statistics.median(p[arm]['result'][1] * 1000 / p[arm]['op_ns']
                                                              for p in pairs)) for arm in (first, second)})


def prepare(work, settings, src):
    (work / 'zstd.profile').write_text(''.join(f'{int(x)}\n' for x in settings))
    (work / 'zstd.input').write_bytes(src)


def checked(work, op, settings, src, plain, budget):
    prepare(work, settings, src)
    outputs = {}
    results = {}
    ns = {}
    regions = {}
    for arm in ARMS:
        if arm == 'hirsel' and budget:
            prepare(work, [*settings[:-1], budget], src)
        cmd = child(work, arm, 'zstd-bench-' + op, 1, FILL, True)
        out = structures_bench.run(cmd, cwd=work, capture_output=True, text=True).stdout
        if arm == 'hirsel' and budget:
            best, loops = structures_bench.last(out, 'BEST')
            if best < min(budget, 1000) * 500000 or loops <= 0:
                raise ValueError('invalid calibration')
            print(json.dumps(dict(operation=op, calibration_ns=best, loops=loops)), flush=True)
            prepare(work, settings, src)
        results[arm] = list(structures_bench.last(out, 'RESULT'))
        regions[arm], ns[arm] = done_regions(out)
        data = dump_of(out)
        if not data or results[arm] != expected(data, len(plain), 1):
            raise ValueError(f'{arm} {op} wrong result or empty output')
        if op == 'decode' and data != plain:
            raise ValueError(f'{arm} decoded bytes differ from input')
        outputs[arm] = data
    require_pair(dict(id=op), 1, results, regions, ns)
    return outputs


def time_pairs(args, work, settings, op, src, plain, outputs, label, publication=False):
    prepare(work, settings, src)
    case = dict(id='zstd-bench-' + op)
    variants = {arm: (arm, case['id']) for arm in ARMS}
    if publication:
        variants = {'reused': ('hirsel', case['id']), 'direct': ('hirsel', 'zstd-publication')}
    wanted = {arm: expected(data, len(plain), args.iters) for arm, data in outputs.items()}
    pairs = []
    for index in range(args.samples):
        pair = {}
        order = list(variants)[::1 if index % 2 == 0 else -1]
        for arm in order:
            rss = work / 'peak'
            image, ident = variants[arm]
            cmd = child(work, image, ident, args.iters, 'gate')
            row = structures_bench.gated(
                work, ['/usr/bin/time', '-o', rss, '-f', '%M', *cmd], args.perf, work / arm,
                count_cycles=bool(args.perf))
            row['peak_kib'] = int(rss.read_text())
            if list(row['result']) != wanted[arm] or row['peak_kib'] <= 0:
                raise ValueError(f'{arm} timed result differs from preflight or missing RSS')
            pair[arm] = row
        ordered = {arm: pair[arm] for arm in variants}
        fields = [{arm: row[key] for arm, row in zip(ARMS, ordered.values(), strict=True)}
                  for key in ('result', 'regions', 'op_ns')]
        require_pair(case, args.iters, *fields)
        pairs.append(ordered)
        first, second = ordered.values()
        ratio = Fraction(first['op_ns'], second['op_ns'])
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
    if args.compare_publication:
        prepare(work, settings, plain)
        cmd = child(work, 'hirsel', 'zstd-publication', 1, FILL, True)
        out = structures_bench.run(cmd, cwd=work, capture_output=True, text=True).stdout
        direct = dump_of(out)
        regions, ns = done_regions(out)
        if regions != 1 or ns <= 0:
            raise ValueError('missing or invalid publication region')
        if direct != encoded['hirsel'] or structures_bench.last(out, 'RESULT') != expected(direct, len(plain), 1):
            raise ValueError('publication bytes differ between direct and reused encoders')
        print(json.dumps(dict(publication_sha256=sha(direct), size=len(direct))), flush=True)
        if args.samples:
            time_pairs(args, work, settings, 'encode', plain, plain,
                       dict(reused=encoded['hirsel'], direct=direct), 'publication/reused-over-direct', True)
    elif args.samples:
        time_pairs(args, work, settings, 'encode', plain, plain, encoded, f'{mode}/encode')
        for name, frame in frames.items():
            time_pairs(args, work, settings, 'decode', frame, plain, decode[name], f'{mode}/decode/{name}')
    return encoded


def control(name, frames):
    """Every mode must give one frame per arm, and the peer frame must be the pinned one."""
    digest, _, _, _, peer_len, peer_sha = CONTROLS[name]
    wire = {}
    for arm in ARMS:
        found = {mode: encoded[arm] for mode, encoded in frames.items()}
        if len(set(found.values())) != 1:
            raise ValueError(f'{arm} frames differ between modes {sorted(found)}')
        wire[arm] = next(iter(found.values()))
    if len(wire['sota']) != peer_len or sha(wire['sota']) != peer_sha:
        raise ValueError(f'peer frame {len(wire["sota"])} B {sha(wire["sota"])} is not the pinned control')
    native = wire['hirsel']
    print(json.dumps(dict(control=name, input_sha256=digest, modes=list(frames), native=len(native),
                          native_sha256=sha(native), peer=peer_len, delta=len(native) - peer_len)), flush=True)
    if len(native) > peer_len:
        raise ValueError(f'native {name} frame is {len(native) - peer_len} B larger than the peer')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('arms', type=Path)
    parser.add_argument('input', type=Path)
    parser.add_argument('--profile', choices=PROFILES)
    parser.add_argument('--control', choices=CONTROLS,
                        help='pinned input, profile, modes and chunk with a pinned peer frame')
    parser.add_argument('--compare-publication', action='store_true',
                        help='compare reused native encoder to the direct level 1 publication call')
    parser.add_argument('--sha256', help='refuse unverified input bytes when a corpus digest is available')
    parser.add_argument('--frame', type=Path, help='additional original frame for both decoders')
    parser.add_argument('--mode', choices=MODES, nargs='+')
    parser.add_argument('--chunk', type=int)
    parser.add_argument('--iters', type=int, default=1)
    parser.add_argument('--samples', type=int, default=0, help='alternating pairs after preflight, zero checks only')
    parser.add_argument('--perf', help='perf command to measure gated instructions and cycles')
    parser.add_argument('--calibrate-ms', type=int, default=0, help='run native adaptive timer before fixed work')
    args = parser.parse_args()
    if args.control:
        if args.profile or args.sha256 or args.mode or args.chunk is not None or args.compare_publication:
            parser.error('--control fixes the profile, digest, modes and chunk')
        args.sha256, args.profile, args.mode, args.chunk, _, _ = CONTROLS[args.control]
    elif not args.profile:
        parser.error('--profile or --control required')
    args.mode = args.mode or MODES
    args.chunk = 16384 if args.chunk is None else args.chunk
    if args.chunk < 1 or args.iters < 1 or args.samples < 0 or args.calibrate_ms < 0:
        parser.error('positive chunk and iteration count, nonnegative samples and calibration required')
    if args.compare_publication and (args.profile != 'publication' or args.mode != ['warm']):
        parser.error('--compare-publication requires --profile publication --mode warm')
    plain = args.input.read_bytes()
    if args.sha256 and sha(plain) != args.sha256:
        parser.error('input SHA-256 mismatch')
    if args.profile == 'host' and len(plain) > 1 << 26:
        parser.error('libzstd may enable long-distance matching above 64 MiB with window log 27')
    if not plain:
        parser.error('empty input')
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        for binary in ARMS.values():
            (work / binary).symlink_to((args.arms / binary).resolve(strict=True))
        (work / FILL).write_bytes(bytes(2))
        seen = {}
        frames = {}
        for mode in args.mode:
            frames[mode] = exercise(args, work, plain, mode)
            key = mode.endswith('stream')
            if seen.setdefault(key, frames[mode]) != frames[mode]:
                raise ValueError(f'{mode} fresh and reused frames differ')
        if args.control:
            control(args.control, frames)


if __name__ == '__main__':
    main()
