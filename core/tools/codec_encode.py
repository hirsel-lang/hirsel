#!/usr/bin/env python3
"""Check native codec output or compare release encoding against the frozen Rust twin."""
import argparse, fcntl, hashlib, json, os, shutil, statistics, subprocess, sys, tempfile, time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'core'))
from twins import control

CEILING = {'rows': 2.80, 'strings': 2.20}
WORKS = {'rows': 0, 'strings': 2}
p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
p.add_argument('--builder', type=Path, required=True, help='the hirsel compiler')
p.add_argument('--runtime', type=Path, help='override the kit with the matching Direct target shell')
p.add_argument('--out', type=Path, required=True)
p.add_argument('--rust-src', type=Path, help='frozen core directory with twins and JSON inputs')
p.add_argument('--twin', type=Path, help='prebuilt release codec from the verified external workspace')
p.add_argument('--smoke', action='store_true', help='check both native workloads without counters or a twin')
p.add_argument('--cpu', default=os.environ.get('HIRSEL_MEASURE_CPU', '16'))
p.add_argument('--samples', type=int, default=5)
p.add_argument('--check', action='store_true', help='fail when a ratio exceeds its row ceiling')
a = p.parse_args()
out = a.out.resolve()
if a.smoke and (a.check or a.twin or a.rust_src):
    p.error('--smoke runs only the native output check')
if not a.smoke and not a.rust_src:
    p.error('measurements require --rust-src')
if a.samples < 1:
    p.error('--samples must be positive')
out.mkdir(parents=True, exist_ok=True)
if not a.smoke:
    with tempfile.TemporaryDirectory() as work:
        control_identity = control.stage(a.rust_src, Path(work) / 'control')
    twin = (a.twin or a.rust_src / 'twins/target/release/codec').resolve()
    if not twin.is_file() or not os.access(twin, os.X_OK):
        p.error(f'supply the prebuilt release codec with --twin (missing {twin})')
    control_identity['binary_sha256'] = hashlib.sha256(twin.read_bytes()).hexdigest()
    (out / 'rust-control.json').write_text(json.dumps(control_identity, indent=2) + '\n')


def wait_load():
    while os.getloadavg()[0] > 32:
        time.sleep(15)


hirsel = out / 'codec-hirsel'
builder = a.builder.resolve()
with tempfile.TemporaryDirectory() as work:
    package = Path(work)
    shutil.copyfile(ROOT / 'core/twins/codec/codec.hirsel', package / 'codec.hirsel')
    (package / 'hirsel.hcfg').write_text("""pkg_v1.Package(
    name: "local/codec", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("codec.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), grants: Some([Stdout]))),
)
""")
    subprocess.run([builder, 'lock', '--offline'], cwd=package, check=True, stdout=subprocess.DEVNULL)
    command = [builder, 'build', '.', '--frozen', '--backend', 'direct', '--release',
               '--set', f'build.root_limit={64 << 20}', '-o', 'codec']
    if a.runtime:
        command.extend(['--runtime', a.runtime.resolve()])
    subprocess.run(command, cwd=package, check=True, stdout=subprocess.DEVNULL)
    shutil.copy2(package / 'codec', hirsel)
if a.smoke:
    for name, work in WORKS.items():
        size = 4 + 10 * (27 if name == 'rows' else 11)
        for mode, expected in ((0, size), (1, 3 * size)):
            actual = subprocess.check_output([hirsel, str(work), str(mode), '10', '2'])
            if actual != f'{expected}\n'.encode():
                sys.exit(f'{name} mode {mode}: expected {expected}, got {actual!r}')
        print(f'PASS {name} setup and encode')
    sys.exit(0)

N, R = 100_000, 20


def count(binary, work, mode):
    wait_load()
    with open('/tmp/hirsel-langarena-measure.lock', 'a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        r = subprocess.run(['timeout', '-s', 'KILL', '120', 'taskset', '-c', a.cpu, 'perf', 'stat', '-x,', '-e', 'instructions:u',
                            str(binary), str(work), str(mode), str(N), str(R)], capture_output=True, text=True)
    assert r.returncode == 0, (binary, work, mode, r.stderr[-800:])
    return int(r.stderr.strip().splitlines()[-1].split(',')[0]), r.stdout


rows, failures = [], []
for name, work in WORKS.items():
    per = {}
    for side, binary in (('hirsel', hirsel), ('rust', twin)):
        samples = []
        for _ in range(a.samples):
            (base, _), (enc, printed) = count(binary, work, 0), count(binary, work, 1)
            samples.append((enc - base) / (N * R))
            per[side + '_output'] = printed
        per[side] = statistics.median(samples)
    assert per['hirsel_output'] == per['rust_output'], (name, per['hirsel_output'], per['rust_output'])
    row = dict(row=name, hirsel=round(per['hirsel'], 1), rust=round(per['rust'], 1), ratio=round(per['hirsel'] / per['rust'], 3))
    rows.append(row)
    print(json.dumps(row), flush=True)
    if row['ratio'] > CEILING[name]:
        failures.append(row)
(out / 'rows.json').write_text(json.dumps(rows, indent=2) + '\n')
if a.check and failures:
    sys.exit('codec encode over its ceiling against the Rust twin: ' + json.dumps(dict(ceiling=CEILING, rows=failures)))
