"""Build the release echo cell. Only diagnostic binaries use instrumented copies."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

from floor_control import PINS, REVISION, control

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
sys.path.insert(0, str(ROOT / 'bench/multicore'))
from build import hirsel_inputs

ARCHIVES = ['hirsel-core-rt-archives[x86_64]', 'hirsel-core-rt-record-archives[x86_64]']
CLI = 'hirsel-cli-bin-hirsel'


def buck(targets, *options):
    output = subprocess.check_output([
        '.buck2/bin/buck2', 'build', '-j2', '--target-platforms', '//tools/buck2:release',
        '--show-json-output', *options, *['//:' + t for t in targets]], cwd=ROOT)
    return {k.split(':')[-1]: ROOT / v for k, v in json.loads(output).items()}


def instrument(directory, trace_bytes):
    # The alternate build file changes source roots only. Use the same feature
    # graph and release flags as the production archive. Refuse stale probes.
    graph = (ROOT / 'BUCK').read_text()
    for name in ('rt-reactor', 'rt-kernel', 'rt-host', 'core-rt'):
        source = f'crates/hirsel-{name}/src'
        target = directory / name
        shutil.copytree(ROOT / source, target)
        graph = graph.replace(source + '/', str(target.relative_to(ROOT)) + '/')
    (directory / 'rt-reactor/floor.rs').write_bytes(trace_bytes)

    def replace(name, old, new):
        path = directory / name
        body = path.read_text()
        if body.count(old) != 1:
            raise ValueError(f'check floor probe in {name} at {old}')
        path.write_text(body.replace(old, new))

    lib = directory / 'rt-reactor/lib.rs'
    lib.write_text(lib.read_text() + '\npub mod floor;\n')
    for file, line, probe in [
        ('rt-kernel/units_dedicated.rs', 'run_dedicated_slot(p, ix);', 'start()'),
        ('rt-kernel/units_dedicated.rs', 'if p.slots[ix].poller().drain_files()', 'finish()'),
        ('rt-kernel/units_dedicated.rs', 'crate::code::worker_park();', 'count(4)'),
        ('rt-kernel/units.rs', 'if let Some((job, deadline)) = job.turn() {', 'resume()'),
        ('rt-kernel/units.rs', 'u.set_dispatch(Dispatch::Job(job));', 'park()'),
        ('rt-kernel/units_poll.rs', 'let mut published = 0;', 'turn(n == 0)'),
        ('rt-kernel/mailbox.rs', 'pub fn post(&self, pending: &AtomicBool, refund: Refund) -> bool {', 'count(6)'),
        ('rt-reactor/reactor/uring.rs', 'let Some(cqe) = (unsafe { self.ring.next() }) else {', 'look()'),
        ('rt-reactor/reactor/uring.rs', 'let entry = io_uring::opcode::MsgRingData', 'count(5)'),
        ('rt-reactor/reactor/uring/ring.rs', 'let rc = unsafe {\n            hs_syscall6(\n                libc::SYS_io_uring_enter,', 'count(0)'),
        ('rt-host/os_net.rs', 'send_pair(fd, b, tail)', 'count(2)'),
        ('rt-host/os_net.rs', 'libc::recv(fd, b.data.add(b.len).cast()', 'count(1)'),
        ('core-rt/standalone_allocator.rs', 'if pointer.is_null() {', 'allocated()'),
    ]:
        module = 'crate' if file.startswith('rt-reactor/') else 'hirsel_rt_reactor'
        call = f'{module}::floor::{probe};'
        replace(file, line, line + call if file.endswith('mailbox.rs') else call + line)
    replace("rt-reactor/reactor/uring/ring.rs", "crate::floor::count(0);", "crate::floor::count(0); if want > 0 { crate::floor::blocking(); }")
    replace('rt-kernel/units.rs', 'leave(u, After::Wait(deadline));',
            'hirsel_rt_reactor::floor::park(); leave(u, After::Wait(deadline)); hirsel_rt_reactor::floor::resume();')
    replace('rt-reactor/reactor/uring.rs', 'let res = cqe.result();',
            'let res = cqe.result(); if res > 0 && res & libc::POLLIN as i32 != 0 { crate::floor::ready(); }')
    replace('rt-host/os_net.rs', 'let rc = send_or_receive();',
            'let rc = send_or_receive(); if let Ok(n) = rc && n > 0 { '
            'if receiving { hirsel_rt_reactor::floor::received(); } '
            'else { hirsel_rt_reactor::floor::sent(); } }')
    return graph


def diagnostics(sources):
    # Resolve the feature labels from the same manifest as the reactor.
    with tempfile.TemporaryDirectory(dir=HERE) as tmp:
        graph = instrument(Path(tmp), sources['trace.rs'])
        peer = Path(tmp) / 'peer'
        peer.mkdir()
        for name, data in sources.items():
            (peer / name).write_bytes(data)
        crate = peer.relative_to(ROOT).as_posix()
        deps = [re.search(f'"(//third-party:{name}-[0-9.]+-features-[a-f0-9]+)"', graph)[1]
                for name in ('libc', 'io-uring')]
        alt = ROOT / (Path(tmp).name + '.BUCK')
        with alt.open('x') as out:
            out.write(graph)
            out.write(f'''
hirsel_binary(
    name = "floor", bin_name = "floor", crate = "floor",
    crate_root = "{crate}/main.rs", srcs = glob(["{crate}/*.rs"]),
    features = [], deps = {deps!r}, manifest_dir = "{crate}",
    package_name = "floor", version = "0.1.0", edition = "2024",
)
''')
        try:
            return buck([*ARCHIVES, 'floor'], '-c', f'buildfile.name={alt.name},BUCK')
        finally:
            alt.unlink()


def compile_echo(out, compiler, runtime, tape, listen):
    out.mkdir(parents=True, exist_ok=True)
    inputs = out / 'inputs.json'
    inputs.write_text(json.dumps(hirsel_inputs(HERE / 'echo.hirsel')))
    llvm = ROOT / 'tools/buck2/toolchains/llvm-files'
    cmd = [ROOT / 'tools/capped', compiler, 'run' if tape else 'build', '--inputs', inputs,
           '--entry', 'multicore@1/echo/main', '--release', '--backend', 'llvm',
           '--runtime', runtime, '--cc', llvm / 'bin/clang', '--set', 'build.workers=1',
           '--set', 'build.root_limit=1073741824', '--grant', 'Tasks', '--grant', 'Cores=1',
           '--grant', f'Net=Listen {listen}/32 0-65535', '-o', out / 'echo']
    if tape:
        cmd.extend(['--record', 'echo.tape', '--'])
    subprocess.run(cmd, check=True, cwd=out, env=os.environ | {
        'LD_LIBRARY_PATH': str(llvm / 'lib'), 'HIRSEL_MEMORY_LIMIT': '2G', 'HIRSEL_JOBS': '2', 'FLOOR_ROWS': '0'})


def generator_inputs():
    if str(ROOT) not in sys.path:
        sys.path.insert(0, str(ROOT))
    from bench.units import build as ub
    compiler, digest = ub._pinned_compiler()
    runtime = ub._kit_runtime(compiler)
    cc = ub._find_cc()
    ar = (compiler.parent / 'bin/llvm-ar').resolve(strict=True)
    files = [
        HERE / 'generator/main.hirsel',
        HERE / 'generator/hirsel.lock',
        compiler.parent / 'hirsel-core-toolchain.json',
        *(ub.SAMPLING / name for name in ub.SAMPLING_FILES),
    ]
    manifest_data = {
        'compiler': digest,
        'runtime': ub._sha256(runtime),
        'cc': ub._sha256(cc),
        'ar': ub._sha256(ar),
    }
    for path in files:
        key = str(path.relative_to(ROOT)) if path.is_relative_to(ROOT) else path.name
        manifest_data[key] = ub._sha256(path)
    return (compiler, runtime, cc, ar), manifest_data


def build_generator(out, control_root, listen='127.0.0.1', stage=None):
    control(control_root)
    out = Path(out).resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    stage = Path(stage).resolve() if stage is not None else out.parent / '.generator-stage'
    (compiler, runtime, cc, ar), manifest_data = generator_inputs()
    stamp = hashlib.sha256(json.dumps(manifest_data, sort_keys=True).encode()).hexdigest()
    stamp_file = stage / 'stamp'
    if not (stamp_file.is_file() and stamp_file.read_text().strip() == stamp
            and (stage / 'generator/hirsel.hcfg').is_file() and (stage / 'runtime.a').is_file()):
        shutil.rmtree(stage, ignore_errors=True)
        subprocess.run([sys.executable, '-B', ROOT / 'bench/sampling/build.py', '--private-samples',
                        '--out', stage, '--main', HERE / 'generator/main.hirsel',
                        '--compiler', compiler, '--runtime', runtime, '--installed', '--with-std',
                        '--cc', cc, '--ar', ar, '--lock', HERE / 'generator/hirsel.lock'], check=True)
        stamp_file.write_text(stamp + '\n')
    cmd = [compiler, 'build', stage / 'generator', '--release', '--frozen', '--offline',
           '--backend', 'llvm', '--runtime', stage / 'runtime.a',
           '--grant', 'Foreign=hirsel.ai/sampling@1/samples/Session',
           '--grant', 'Tasks', '--grant', 'Clock',
           '--grant', f'Net=Connect {listen}/32 0-65535',
           '--grant', 'Stdout', '--set', 'build.root_limit=1073741824',
           '--json', '--no-debug-bundle', '-o', out]
    if os.environ.get('UNITS_HIRSEL_STORE'):
        cmd += ['--store', os.environ['UNITS_HIRSEL_STORE']]
    subprocess.run(cmd, check=True)
    return manifest_data


def manifest(out, gen_inputs):
    files = ('live/echo', 'tape/echo', 'trace-live/echo', 'trace-tape/echo', 'floor', 'generator')
    hashes = {p: hashlib.sha256((out / p).read_bytes()).hexdigest() for p in files}
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    (out / 'build.json').write_text(json.dumps(dict(
        revision=revision, sha256=hashes, rust_revision=REVISION, rust_sha256=PINS,
        generator_inputs=gen_inputs)))


def main():
    if len(sys.argv) > 1 and sys.argv[1] == '--generator':
        parser = argparse.ArgumentParser()
        parser.add_argument('out', type=Path)
        parser.add_argument('control', type=Path)
        parser.add_argument('stage', type=Path, nargs='?', default=None)
        parser.add_argument('--listen', default='127.0.0.1')
        args = parser.parse_args(sys.argv[2:])
        try:
            build_generator(args.out, args.control, args.listen, args.stage)
        except (OSError, ValueError) as error:
            parser.error(str(error))
        return
    parser = argparse.ArgumentParser()
    parser.add_argument('out', type=Path)
    parser.add_argument('--listen', default='127.0.0.1')
    parser.add_argument('--rust-control', type=Path, required=True, help='offline source root for the echo peer')
    args = parser.parse_args()
    try:
        sources = control(args.rust_control)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    gen_inputs = build_generator(out / 'generator', args.rust_control, args.listen, out / 'generator-stage')
    base = buck([CLI, *ARCHIVES])
    # Both builds materialize archives at the same paths. Link live images first.
    for prefix in ('', 'trace-'):
        paths = diagnostics(sources) if prefix else base
        for tape, name in enumerate(ARCHIVES):
            compile_echo(out / (prefix + ('tape' if tape else 'live')), base[CLI],
                         paths[name], tape, args.listen)
        if prefix:
            shutil.copy(paths['floor'], out / 'floor')
    manifest(out, gen_inputs)


if __name__ == '__main__':
    main()
