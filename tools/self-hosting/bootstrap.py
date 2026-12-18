#!/usr/bin/env python3
"""Offline compiler bootstrap of the self-hosted compiler on the registered target shell.

Run `bootstrap.py {run,controls} --help` for the required inputs. Both commands reopen an
already composed private kit against the separately retained edge and reader digest. Supply the
locked //tools/buck2/native-toolchain:link-kit-glibc-amd64 package for the target and for a
dynamic seed. Supply `static` for a seed without runtime dependencies. Prepare the checkout's
host inventory projection before going offline.

After the signed CLI crossing, each release stage runs the compiler's standalone writer over one frozen input: the registered shell,
then the sources of `compiler/hirsel-compiler` with its path dependencies first, as the package's
`hirsel.hcfg` lists them, fed as `standalone --shell N --descriptor HEX UNIT:BYTES..` on standard
input. A stage runs in its own fresh store, `DIR/<stage>`, which must not exist yet.
The stage copies its predecessor's bytes there only after they match the SHA-256 recorded when
they were produced (the seed: `--seed-sha256`). `bwrap --unshare-all --clearenv` gives the copy no
network, no environment and an empty root apart from `/program` and its producer runtime. The
target bindings are checked before each build and become the producer bindings when the output
runs. Release builds enter through tools/compiler-bootstrap with a signed CLI for C1 and one
enclosing resource bound. Each private development stage runs
inside a `systemd-run --user --scope` with a hard memory cap, no swap, a task limit and a runtime
limit. A stage must exit 0 with a nonempty ELF on standard output. The
predecessor copy is deleted when its stage ends, so the seed is gone after C1, and C1 is deleted
once C2 has run. C3 is then laid out a second time by C3 itself in another fresh store. Stage
outputs are compared byte for byte, never by build key: C2 and C3 must be identical, and so must
C3 and its rebuild. C1 may differ from C2 when the seed's code generation differs from the
sources it compiles. C3 then lays out one good program, which must run and return 42 in its own
sandbox, and one whose standard output is a pipe with no reader, which must report the write
Closed and return 3, and refuses one bad program at its source position.
The receipt, `DIR/receipt.json`, names the shell, the bytes each stage ran and produced, its wall
time and its cgroup's peak memory.
"""

import argparse
from dataclasses import dataclass, replace
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / 'compiler/hirsel-compiler'
BWRAP = '/usr/bin/bwrap'
SYSTEMD_RUN = '/usr/bin/systemd-run'
ELF_MAGIC = b'\x7fELF'
# Runs in the stage's scope: the sandboxed program on the frozen input, then the scope's peak.
# An empty output path leaves the program the scope's own standard output.
STAGE_SHELL = (
    'if [ -n "$2" ]; then exec > "$2"; fi; "${@:4}" < "$1"; rc=$?; '
    'read -r group < /proc/self/cgroup; read -r peak < "/sys/fs/cgroup${group##*:}/memory.peak"; '
    'echo "$peak" > "$3"; exit $rc')
GOOD = ('good', b'fn twice(x: i64) -> i64 { x + x }\nfn main() -> i64 { twice(21) }\n', 42)
BAD = ('bad', b'fn f() -> u8 { 256u8 }\n', 'exit 65: main:1:16: literal out of range for u8')
# Writes to a standard output whose reader has gone: the write reports Closed, and the run goes on
# to exit 3 rather than die of SIGPIPE; any other write error exits 4.
PIPE = ('pipe', b'fn main(out: Stdout) -> Result[(), Exit] waits {\n'
        b'    match stdout.write_bytes(out, string.into_bytes(string.from("abcd"))) {\n'
        b'        Ok(()) => Ok(()),\n'
        b'        Error(e) => match e.error { Closed => Error(Exit(status: 3)), _ => Error(Exit(status: 4)) },\n'
        b'    }\n}\n', 3)
# Exits as a program whose write reported an error other than Closed; the pipe verdict must refuse it.
WRONG_ERROR = ('wrong-error', b'fn main() -> Result[(), Exit] { Error(Exit(status: 4)) }\n', 4)


class Refused(Exception):
    """The bootstrap cannot continue: the message names the input or stage at fault."""


def sha256(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


# The only executable and loader paths exposed to the offline package reader.
PROJECTION_FILES = {
    'exporter/out': '/program',
    'runtime/ld-linux-x86-64.so.2': '/lib64/ld-linux-x86-64.so.2',
    **{f'runtime/{name}': f'/lib/x86_64-linux-gnu/{name}'
       for name in ('libc.so.6', 'libpthread.so.0', 'libdl.so.2')},
}


def projection_command(directory, path, digest):
    """Stage private copies against an independent digest before making any executable available."""
    if not path.is_absolute() or path.is_symlink() or not path.is_file():
        raise Refused(f'missing bootstrap projection binding: {path}')
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise Refused('bootstrap projection binding differs from pin')
    try:
        record = json.loads(data)
    except ValueError as exc:
        raise Refused('invalid bootstrap projection binding') from exc
    if (not isinstance(record, dict) or set(record) != {'version', 'producer_sha256', 'files'}
            or type(record['version']) is not int or record['version'] != 1
            or not isinstance(record['files'], dict) or record['files'].keys() != PROJECTION_FILES.keys()
            or any(not isinstance(h, str) or not re.fullmatch('[0-9a-f]{64}', h)
                   for h in (record['producer_sha256'], *record['files'].values()))
            or data != (json.dumps(record, sort_keys=True) + '\n').encode()):
        raise Refused('invalid bootstrap projection binding')
    command = [BWRAP, '--unshare-all', '--clearenv', '--die-with-parent', '--new-session']
    for name, guest in PROJECTION_FILES.items():
        source = path.parent / name
        if source.parent.is_symlink() or source.is_symlink() or not source.is_file():
            raise Refused(f'missing bootstrap projection input: {source}')
        private = directory / source.name
        with source.open('rb') as src, private.open('xb') as dst:
            shutil.copyfileobj(src, dst)
        if sha256(private) != record['files'][name]:
            raise Refused(f'changed bootstrap projection input: {source}')
        private.chmod(0o555)
        command.extend(('--ro-bind', str(private), guest))
    return [*command, '--', '/program']


def _list(text, key):
    """The body of the top-level `key: [...]` field of an hcfg text, or None when it has none."""
    m = re.search(rf'^    {key}:\s*\[', text, re.M)
    if not m:
        return None
    depth, quoted = 1, False
    for at in range(m.end(), len(text)):
        c = text[at]
        if quoted:
            quoted = c != '"' or text[at - 1] == '\\'
        elif c == '"':
            quoted = True
        elif c == '[':
            depth += 1
        elif c == ']':
            depth -= 1
            if depth == 0:
                return text[m.end():at]
    raise Refused(f'unterminated `{key}` list')


def package_units(package):
    """`(path, unit)` for every source of `package`, path dependencies first, as `hirsel.hcfg` orders them."""
    return _package_inventory(Path(package))[1]


def _package_inventory(package, *, select=None):
    config = package / 'hirsel.hcfg'
    if not config.is_file():
        raise Refused(f'missing input: {config}')
    text = config.read_text().split('\n    tests:', 1)[0]
    units = []
    deps = _list(text, 'dependencies') or ''
    for alias, kind, body in re.findall(r'\(\s*"([^"]+)",\s*(\w+)\((.*?)\)\s*,?\s*\)', deps, re.S):
        path = re.search(r'path:\s*"([^"]+)"', body)
        if kind != 'Path' or not path:
            raise Refused(f'{config}: dependency `{alias}` is not a path dependency')
        dep = (package / path.group(1)).resolve()
        dep_config = dep / 'hirsel.hcfg'
        if not dep_config.is_file():
            raise Refused(f'missing input: {dep_config}')
        dep_text = dep_config.read_text().split('\n    tests:', 1)[0]
        if (_list(dep_text, 'dependencies') or '').strip():
            raise Refused(f'{dep_config}: a path dependency with dependencies of its own')
        units += [(dep / f, f'{alias}.{u}') for f, u in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', _list(dep_text, 'sources') or '')]
    for file, unit in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', _list(text, 'sources') or ''):
        if select is None or select(file, unit):
            units.append((package / file, unit))
    if not units:
        raise Refused(f'{config}: no sources')
    missing = [str(path) for path, _ in units if not path.is_file()]
    if missing:
        raise Refused('missing input: ' + ', '.join(missing))
    return text, units


@dataclass(frozen=True)
class GuestProducer:
    """One frozen input for the Direct worker and its private Path reference."""

    manifest: str
    sources: tuple[tuple[Path, str, bytes], ...]

    @property
    def units(self):
        return tuple((unit, data) for _, unit, data in self.sources)

    @property
    def identity(self):
        # A file split can leave both the unit name and concatenated bytes unchanged.
        digest = hashlib.sha256(b'hirsel.guest-producer.v1\0')
        digest.update(hashlib.sha256(self.manifest.encode()).digest())
        for path, unit, data in self.sources:
            for field in (path.as_posix().encode(), unit.encode(), data):
                digest.update(len(field).to_bytes(8, 'little'))
                digest.update(field)
        return digest.digest()

    def write_package(self, directory):
        """Stage beside the reference worker's existing hirsel-source dependency."""
        directory = Path(directory).resolve()
        directory.mkdir()
        for path, unit, data in self.sources:
            if not unit.startswith('source.'):
                dest = directory / path.relative_to('hirsel-compiler')
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
        (directory / 'hirsel.hcfg').write_text(self.manifest)
        staged = tuple((path.relative_to(directory.parent), unit, path.read_bytes())
                       for path, unit in package_units(directory))
        if staged != self.sources:
            raise Refused('reference guest producer differs from Direct input')


def guest_producer(package=PACKAGE):
    """Select the closed checker from the compiler inventory, preserving source order."""
    package = Path(package).resolve()
    modules = {'ir', 'types', 'check', 'patterns', 'intrinsic', 'pack_export', 'driver', 'closed', 'test_selection'}

    def selected(file, unit):
        return unit in modules or (unit == 'standalone' and Path(file).name == 'standalone_sha256.hirsel')

    text, inventory = _package_inventory(package, select=selected)
    sources = []
    for path, unit in inventory:
        if unit.startswith('source.'):
            if path.parent != package.parent / 'hirsel-source':
                raise Refused(f'unexpected guest source dependency: {path}')
        elif path.parent != package:
            raise Refused(f'unexpected guest producer path: {path}')
        sources.append((path.relative_to(package.parent), unit, path.read_bytes()))
    rows = ''.join(f'        ("{path.relative_to(package.name)}", "{unit}"),\n'
                   for path, unit, _ in sources if not unit.startswith('source.'))
    manifest = text.replace(_list(text, 'sources'), '\n' + rows + '    ', 1) + '\n)\n'
    return GuestProducer(manifest, tuple(sources))


def freeze_input(package, work):
    """Write the package's sources once, read-only, as `work/input/stream.hirsel`; returns its record."""
    directory = Path(work) / 'input'
    directory.mkdir()
    stream = directory / 'stream.hirsel'
    args = []
    with open(stream, 'wb') as out:
        for path, unit in package_units(package):
            data = path.read_bytes()
            out.write(data)
            args.append(f'{unit}:{len(data)}')
    stream.chmod(0o444)
    return {'stream': str(stream), 'sha256': sha256(stream), 'bytes': stream.stat().st_size, 'units': args}


def freeze_layout(kit, units, sources, path):
    """Freeze one standalone layout's standard input, the shell then `sources`, as `path`."""
    shell, descriptor = kit
    with open(path, 'xb') as out:
        out.write(shell)
        out.write(sources)
    path.chmod(0o444)
    return {'stdin': str(path), 'sha256': sha256(path),
            'args': ['standalone', '--shell', str(len(shell)), '--descriptor', descriptor, *units]}


def compiler_input(package, kit, work):
    inputs = freeze_input(package, work)
    layout = freeze_layout(kit.shell, inputs['units'], Path(inputs['stream']).read_bytes(),
                           Path(work) / 'input' / 'standalone')
    directory = Path(work) / 'input'
    return dict(inputs, **layout, producer=kit.producer.freeze(directory / 'producer'),
                target=kit.target.freeze(directory / 'target'))


def program_input(kit, source, path, runtime):
    return dict(freeze_layout(kit.shell, [f'main:{len(source)}'], source, path), producer=runtime, target=runtime)


def _sandboxed(store, name, program, inputs, memory_max, runtime_max, stdout=None, *, release=False):
    """Run the store's `program` alone on `inputs`, writing to `store/out` or to descriptor `stdout`;
    returns (rc, record)."""
    from bootstrap_kit import check_abi

    producer, target = inputs['producer'], inputs.get('target')
    try:
        check_abi(program.read_bytes(), producer['pin']['abi'], 'producer')
    except (KeyError, ValueError) as error:
        raise Refused(f'stage {name}: {error}') from error
    frozen = {inputs['stdin']: inputs['sha256']}
    for binding in (producer, target):
        if binding:
            frozen.update((o['frozen'], o['sha256']) for o in binding['objects'])
    for path, digest in frozen.items():
        if not Path(path).is_file():
            raise Refused(f'stage {name}: missing frozen input {path}')
        if sha256(path) != digest:
            raise Refused(f'stage {name}: input {path} changed since it was frozen')
    out, err, peak = store / 'out', store / 'stderr', store / 'memory.peak'
    os.close(os.open(out, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o644))
    if release:
        from bootstrap_observe import run
        runtime = [(Path(obj['frozen']), obj['path']) for obj in producer['objects']]
        with open(inputs['stdin'], 'rb') as stdin, out.open('wb') as output, err.open('xb') as stderr:
            row = run(store, name, program, inputs['args'], stdin, output if stdout is None else stdout,
                      stderr, runtime)
        if row['qualified'] is not True or row['ran'] != sha256(program):
            raise Refused(f'unqualified stage: {name}')
        return row['rc'], dict(row, producer=producer['pin'], target=target['pin'] if target else None)
    binds = [arg for o in producer['objects'] for arg in ('--ro-bind', o['frozen'], o['path'])]
    command = [SYSTEMD_RUN, '--user', '--quiet', '--scope', f'--unit=hirsel-bootstrap-{os.getpid()}-{name}',
               '-p', f'MemoryMax={memory_max}', '-p', 'MemorySwapMax=0', '-p', 'TasksMax=128',
               '-p', f'RuntimeMaxSec={runtime_max}',
               '--', '/usr/bin/env', '-i', '/bin/bash', '-c', STAGE_SHELL, 'stage',
               inputs['stdin'], '' if stdout is not None else str(out), str(peak),
               BWRAP, '--unshare-all', '--clearenv', '--die-with-parent', '--new-session', *binds,
               '--ro-bind', str(program), '/program', '--', '/program', *inputs['args']]
    started = time.monotonic()
    with open(err, 'wb') as stderr:
        rc = subprocess.run(command, stdin=subprocess.DEVNULL, stdout=stdout, stderr=stderr).returncode
    wall = time.monotonic() - started
    return rc, {'stage': name, 'producer': producer['pin'], 'target': target['pin'] if target else None,
                'rc': rc, 'wall_s': round(wall, 2),
                'peak_bytes': int(peak.read_text()) if peak.is_file() and peak.read_text().strip() else None}


def _store(work, name, predecessor, expected):
    """A fresh store holding a checked private copy of `predecessor`."""
    store = Path(work) / name
    try:
        store.mkdir()
    except FileExistsError:
        raise Refused(f'stage {name}: store {store} already exists') from None
    program = store / 'program'
    shutil.copyfile(predecessor, program)
    ran = sha256(program)
    if ran != expected:
        program.unlink()
        raise Refused(f'stage {name}: predecessor {predecessor} is {ran}, recorded {expected}')
    program.chmod(0o555)
    return store, program, ran


def run_stage(work, name, predecessor, expected, inputs, memory_max, runtime_max, *, release=False):
    """Lay out `inputs` with `predecessor` (whose bytes must hash to `expected`) in a fresh store."""
    store, program, ran = _store(work, name, predecessor, expected)
    try:
        rc, record = _sandboxed(store, name, program, inputs, memory_max, runtime_max, release=release)
    finally:
        program.unlink()
    if release and record['ran'] != ran:
        raise Refused(f'stage {name}: observed producer differs from predecessor')
    record['ran'] = ran
    out, err = store / 'out', store / 'stderr'
    if rc != 0:
        first = err.read_bytes().decode(errors='replace').strip().splitlines()[:1]
        failure = Refused(f'stage {name}: exit {rc}: {first[0] if first else "no diagnostic"}')
        if release:
            failure.observation = record
        raise failure
    if release and err.stat().st_size:
        raise Refused(f'stage {name}: unexpected diagnostic')
    size = out.stat().st_size
    with open(out, 'rb') as f:
        magic = f.read(4)
    if size == 0 or magic != ELF_MAGIC:
        raise Refused(f'stage {name}: exit 0 without an executable ({size} bytes on standard output)')
    from bootstrap_kit import check_abi
    try:
        check_abi(out.read_bytes(), inputs['target']['pin']['abi'], name)
    except (KeyError, ValueError) as error:
        raise Refused(f'stage {name}: {error}') from error
    out.chmod(0o555)
    record.update(produced=sha256(out), bytes=size, output=str(out))
    return record


def identical(a, b):
    with open(a, 'rb') as x, open(b, 'rb') as y:
        while True:
            p, q = x.read(1 << 20), y.read(1 << 20)
            if p != q:
                return False
            if not p:
                return True


def closed_pipe(work, spec, compiler, expected, kit, runtime, empty, memory_max, runtime_max, *, release=False):
    """Lay out `spec` and run it with a standard output whose reader has gone; returns
    (layout, rc, run, stderr bytes)."""
    name, source, _ = spec
    layout = run_stage(work, name, compiler, expected, program_input(kit, source, work / 'input' / name, runtime),
                       memory_max, runtime_max, release=release)
    store, program, _ = _store(work, f'{name}-run', layout['output'], layout['produced'])
    gone, pipe = os.pipe()
    os.close(gone)
    try:
        rc, run = _sandboxed(store, f'{name}-run', program, {'stdin': str(empty), 'sha256': sha256(empty),
                                                             'args': [], 'producer': runtime}, memory_max, runtime_max,
                             stdout=pipe, release=release)
    finally:
        os.close(pipe)
        program.unlink()
    return layout, rc, run, (store / 'stderr').stat().st_size


def pipe_verdict(name, rc, said):
    """A closed standard output must report Closed: exit 3 and no diagnostic."""
    if rc == 4:
        raise Refused(f'program {name}: a write error other than Closed on a closed standard output (exit 4)')
    if rc != 3 or said:
        raise Refused(f'program {name}: exit {rc} on a closed standard output, expected 3 and no diagnostic')


def programs(work, compiler, expected, kit, runtime, memory_max, runtime_max, log, *, release=False):
    """`compiler` lays out the good program, which must return its code, the pipe probe, which must report
    Closed, and the wrong-error program, which the pipe verdict must refuse; and it refuses the bad one."""
    work = Path(work)
    records = {}
    name, source, code = GOOD
    layout = run_stage(work, name, compiler, expected, program_input(kit, source, work / 'input' / name, runtime),
                       memory_max, runtime_max, release=release)
    empty = work / 'input' / 'empty'
    empty.touch(0o444)
    store, program, _ = _store(work, f'{name}-run', layout['output'], layout['produced'])
    try:
        rc, run = _sandboxed(store, f'{name}-run', program, {'stdin': str(empty), 'sha256': sha256(empty),
                                                             'args': [], 'producer': runtime},
                             memory_max, runtime_max, release=release)
    finally:
        program.unlink()
    if rc != code or (store / 'out').stat().st_size or (store / 'stderr').stat().st_size:
        raise Refused(f'program {name}: exit {rc}, expected {code} and no output')
    records[name] = dict(layout, run=run)
    log(f'program {name}: laid out {layout["produced"]} ({layout["bytes"]} bytes), returned {rc}')

    def closed(spec):
        return closed_pipe(work, spec, compiler, expected, kit, runtime, empty, memory_max, runtime_max, release=release)

    layout, rc, run, said = closed(PIPE)
    pipe_verdict('pipe', rc, said)
    records['pipe'] = dict(layout, run=run, qualified=True)
    log(f'program pipe: laid out {layout["produced"]} ({layout["bytes"]} bytes), returned {rc} on a closed pipe')
    name = WRONG_ERROR[0]
    layout, rc, run, said = closed(WRONG_ERROR)
    try:
        pipe_verdict(name, rc, said)
    except Refused as refused:
        if 'a write error other than Closed' not in str(refused):
            raise Refused(f'program {name}: refused for another reason: {refused}') from None
        records[name] = dict(layout, run=run, refused=str(refused))
        log(f'program {name}: {refused}')
    else:
        raise Refused(f'program {name}: passed the pipe verdict')
    name, source, refusal = BAD
    try:
        run_stage(work, name, compiler, expected, program_input(kit, source, work / 'input' / name, runtime),
                  memory_max, runtime_max, release=release)
    except Refused as refused:
        if str(refused) != f'stage {name}: {refusal}':
            raise Refused(f'program {name}: refused for another reason: {refused}') from None
        records[name] = {'refused': str(refused), 'producer': runtime['pin'], 'target': runtime['pin']}
        if release:
            records[name].update(refused.observation)
        log(f'program {name}: {refused}')
        return records
    raise Refused(f'program {name}: was laid out')


def bootstrap(seed, seed_sha256, work, kit, package=PACKAGE, memory_max='2G', runtime_max=300, log=print,
              *, release=False, approval=None):
    """S -> C1 -> C2 -> C3 and C3 -> C3 again, then C3's programs; returns the receipt or raises Refused."""
    if release:
        from bootstrap_release import Release
        if type(approval) is not Release:
            raise Refused('missing signed release inputs')
        approval.validate(seed, seed_sha256, package)
        try:
            from bootstrap_workers import payload_names, publish
            from bootstrap_evidence import check_receipt
        except ImportError as error:
            raise Refused(f'missing release worker integration: {error}') from None
        if sorted(approval.lock['payload']) != sorted(payload_names()):
            raise Refused('incomplete or undeclared compiler payload')
    work = Path(work)
    try:
        work.mkdir(mode=0o700, parents=True)
    except FileExistsError:
        raise Refused(f'work directory {work} already exists') from None
    shell, descriptor = kit.shell
    from bootstrap_kit import shell_abi
    try:
        if shell_abi(shell, descriptor) != kit.target.abi:
            raise Refused('target ABI profile differs from shell identity')
    except ValueError as error:
        raise Refused(str(error)) from error
    receipt = {'host_abi': kit.abi, 'direct_kit_sha256': kit.reader_sha256,
               'source': str(package), 'seed': {'path': str(seed), 'sha256': seed_sha256},
               'shell': {'sha256': hashlib.sha256(shell).hexdigest(), 'bytes': len(shell), 'descriptor': descriptor},
               'stages': [], 'compared': {}}
    inputs = compiler_input(package, kit, work)
    if release and inputs != approval.expected:
        raise Refused('changed frozen release inputs')
    receipt['input'] = inputs
    log(f'input: shell {receipt["shell"]["sha256"]}, {len(inputs["units"])} units, {inputs["bytes"]} bytes, '
        f'sha256 {inputs["sha256"]}')
    previous, expected = Path(seed), seed_sha256
    chain = [('c1', None), ('c2', 'c1'), ('c3', 'c2'), ('c3-again', None)]
    outputs = {}
    c1_producer = (inputs['producer']
                   if release and inputs['producer']['pin']['abi'] != inputs['target']['pin']['abi'] else None)
    for name, retire in chain:
        if name == 'c3-again':
            previous, expected = outputs['c3']
        if release and name == 'c1':
            record = approval.initial(work, inputs)
        else:
            record = run_stage(work, name, previous, expected, inputs, memory_max, runtime_max, release=release)
        if release:
            record['workers'] = publish(work / name, Path(record['output']), record['produced'], kit, inputs['target'],
                                        producer_runtime=c1_producer if name == 'c1' else None)
        receipt['stages'].append(record)
        peak = record['peak_bytes']
        log(f'{name}: ran {record["ran"]}, produced {record["produced"]} ({record["bytes"]} bytes), '
            f'cgroup peak {"unread" if peak is None else f"{peak / (1 << 20):.0f} MiB"}')
        outputs[name] = (Path(record['output']), record['produced'])
        if retire:
            if name == 'c3':
                receipt['compared']['c2 = c3'] = identical(outputs['c2'][0], outputs['c3'][0])
            if name == 'c2':
                receipt['compared']['c1 = c2'] = identical(outputs['c1'][0], outputs['c2'][0])
            outputs[retire][0].unlink()
        previous, expected = outputs[name]
        if not (name == 'c1' and c1_producer is not None):
            inputs = dict(inputs, producer=inputs['target'])
    receipt['compared']['c3 = c3-again'] = identical(outputs['c3'][0], outputs['c3-again'][0])
    for pair, same in receipt['compared'].items():
        log(f'{pair}: {"identical" if same else "DIFFERENT"}')
    if not (receipt['compared']['c2 = c3'] and receipt['compared']['c3 = c3-again']):
        (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
        raise Refused('no fixed point: ' + ', '.join(p for p, same in receipt['compared'].items() if not same))
    receipt['programs'] = programs(work, *outputs['c3'], kit, inputs['target'], memory_max, runtime_max, log,
                                   release=release)
    receipt['qualified'] = receipt['programs']['pipe']['qualified']
    if release:
        receipt['payload_sha256'] = check_receipt(receipt, work, seed_sha256, approval.expected, approval.lock)
    (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    return receipt


# A static x86-64 ELF whose only instructions are `exit(0)`: a stage that succeeds and writes nothing.
def _exit_zero_elf():
    code = bytes.fromhex('b83c00000031ff0f05')  # mov eax, 60; xor edi, edi; syscall
    entry, header = 0x400078, 64 + 56
    ident = ELF_MAGIC + bytes([2, 1, 1]) + bytes(9)
    ehdr = ident + (2).to_bytes(2, 'little') + (62).to_bytes(2, 'little') + (1).to_bytes(4, 'little') + \
        entry.to_bytes(8, 'little') + (64).to_bytes(8, 'little') + bytes(8) + bytes(4) + \
        (64).to_bytes(2, 'little') + (56).to_bytes(2, 'little') + (1).to_bytes(2, 'little') + bytes(6)
    size = header + len(code)
    phdr = (1).to_bytes(4, 'little') + (5).to_bytes(4, 'little') + bytes(8) + (0x400000).to_bytes(8, 'little') * 2 + \
        size.to_bytes(8, 'little') * 2 + (0x1000).to_bytes(8, 'little')
    return ehdr + phdr + code


def _flip(path):
    """Flip one bit in the middle of `path`."""
    path.chmod(0o644)
    with open(path, 'r+b') as f:
        f.seek(path.stat().st_size // 2)
        byte = f.read(1)
        f.seek(-1, 1)
        f.write(bytes([byte[0] ^ 1]))


def load_kit(args):
    import bootstrap_kit

    try:
        return bootstrap_kit.load(args)
    except (OSError, ValueError) as error:
        raise Refused(str(error)) from error


def controls(args, kit, log=print):
    """Each control must be refused for its own reason; returns {control: refusal}."""
    work, package = args.work.resolve(), args.package.resolve()
    seed, seed_sha256 = args.seed.resolve(), args.seed_sha256
    memory_max, runtime_max = args.memory_max, args.runtime_max
    work.mkdir(mode=0o700, parents=True)
    results = {}

    def expect(name, reason, action):
        try:
            action()
        except Refused as refusal:
            if reason not in str(refusal):
                raise Refused(f'control {name}: refused for another reason: {refusal}') from None
            results[name] = str(refusal)
            log(f'control {name}: refused: {refusal}')
            return
        raise Refused(f'control {name}: was not refused')

    def private_store(name):
        store = work / name
        store.mkdir()
        return store, compiler_input(package, kit, store)

    def offered(**changes):
        return load_kit(argparse.Namespace(**(vars(args) | changes)))

    altered = work / 'altered.deb'
    shutil.copyfile(args.target_runtime, altered)
    _flip(altered)
    for role in ('producer_runtime', 'target_runtime'):
        expect(f'changed {role}', 'expected x86_64-unknown-linux-gnu runtime package',
               lambda: offered(**{role: altered}))
    p, pi, t, ti = args.kit_edge.split(':')
    expect('swapped native kits', 'installed native kit differs from authorized pin',
           lambda: offered(kit_edge=':'.join((t, ti, p, pi))))

    def missing_input():
        with tempfile.TemporaryDirectory(dir=work) as copy:
            shutil.copytree(package.parent, Path(copy) / 'compiler', symlinks=True)
            victim = Path(copy) / 'compiler' / package.name / 'main.hirsel'
            victim.unlink()
            bootstrap(seed, seed_sha256, work / 'missing-input', kit, Path(copy) / 'compiler' / package.name, log=log)
    expect('missing input', 'missing input: ', missing_input)

    def wrong_predecessor():
        bootstrap(seed, '0' * 64, work / 'wrong-predecessor', kit, package, memory_max, runtime_max, log=log)
    expect('wrong predecessor', 'stage c1: predecessor ', wrong_predecessor)

    def reused_store():
        store, inputs = private_store('reused-store')
        (store / 'c1').mkdir()
        (store / 'c1' / 'out').write_bytes(b'')
        run_stage(store, 'c1', seed, seed_sha256, inputs, memory_max, runtime_max)
    expect('reused stage store', 'already exists', reused_store)

    def altered_artifact():
        store, inputs = private_store('altered-artifact')
        private = store / 'seed.elf'
        shutil.copyfile(seed, private)
        recorded = sha256(private)
        _flip(private)
        run_stage(store, 'c1', private, recorded, inputs, memory_max, runtime_max)
    expect('altered private artifact', 'stage c1: predecessor ', altered_artifact)

    def altered_input():
        store, inputs = private_store('altered-input')
        _flip(Path(inputs['stdin']))
        run_stage(store, 'c1', seed, seed_sha256, inputs, memory_max, runtime_max)
    expect('altered frozen input', 'changed since it was frozen', altered_input)

    def runtime_control(name, reason, change):
        store, inputs = private_store(name)
        change(inputs)
        expect(name, reason, lambda: run_stage(store, 'c1', seed, seed_sha256, inputs, memory_max, runtime_max))
        if (store / 'c1' / 'out').exists():
            raise Refused(f'control {name}: stage executed')

    runtime_control('missing loader', 'missing frozen input',
                    lambda i: Path(i['target']['objects'][0]['frozen']).unlink())
    runtime_control('changed libc', 'changed since it was frozen',
                    lambda i: _flip(Path(i['target']['objects'][1]['frozen'])))

    def wrong_kit(inputs):
        if kit.producer.files:
            inputs['producer'] = replace(kit.producer, archive='static', files={}, abi='static').freeze(work / 'static')
        else:
            inputs['producer'] = inputs['target']
    runtime_control('wrong producer kit', 'producer ABI: runtime dependencies differ from kit', wrong_kit)

    def unregistered_shell():
        shell = bytearray(kit.shell[0])
        shell[len(shell) // 2] ^= 1
        store = work / 'unregistered-shell'
        store.mkdir()
        inputs = compiler_input(package, replace(kit, shell=(bytes(shell), kit.shell[1])), store)
        run_stage(store, 'c1', seed, seed_sha256, inputs, memory_max, runtime_max)
    expect('unregistered shell', 'shell descriptor differs from pin', unregistered_shell)

    def cached_no_op():
        store, inputs = private_store('cached-no-op')
        inputs['producer'] = replace(kit.producer, archive='static', files={}, abi='static').freeze(store / 'static')
        noop = store / 'noop.elf'
        noop.write_bytes(_exit_zero_elf())
        run_stage(store, 'c1', noop, sha256(noop), inputs, memory_max, runtime_max)
    expect('cached no-op', 'exit 0 without an executable', cached_no_op)

    def repeated_run():
        done = work / 'repeated-run'
        done.mkdir()
        (done / 'receipt.json').write_text('{}\n')
        bootstrap(seed, seed_sha256, done, kit, package, memory_max, runtime_max, log=log)
    expect('repeated run over a finished store', 'already exists', repeated_run)
    (work / 'controls.json').write_text(json.dumps(results, indent=2) + '\n')
    return results


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n', 1)[0])
    parser.add_argument('command', choices=['run', 'controls'])
    parser.add_argument('--seed', required=True, type=Path, help='the predecessor compiler executable')
    parser.add_argument('--seed-sha256', required=True, help='the SHA-256 the seed bytes must have')
    parser.add_argument('--direct-kit', required=True, type=Path, help='private direct-kit reader')
    parser.add_argument('--direct-kit-sha256', required=True, help='independently retained reader digest')
    parser.add_argument('--kit-root', required=True, type=Path, help='private direct-kit prefix')
    parser.add_argument('--kit-edge', required=True, help='external producer-origin:inventory:target-origin:inventory')
    parser.add_argument('--shell-descriptor', required=True, help='registered target shell descriptor')
    parser.add_argument('--producer-runtime', required=True, help='static or locked glibc:amd64 package for the seed')
    parser.add_argument('--producer-abi', choices=('static', 'full', 'empty'),
                        help='ABI profile of the producer/seed binary (required unless --producer-runtime is static)')
    parser.add_argument('--target-runtime', required=True, type=Path, help='locked glibc:amd64 package for the output')
    parser.add_argument('--host-projection', required=True, type=Path, help='offline host inventory projection JSON')
    parser.add_argument('--host-projection-sha256', required=True,
                        help='the SHA-256 the host projection bytes must have')
    parser.add_argument('--work', required=True, type=Path, help='a directory that does not exist yet')
    parser.add_argument('--package', type=Path, default=PACKAGE, help='the compiler package to build')
    parser.add_argument('--memory-max', default='2G', help='hard memory cap per stage (systemd MemoryMax)')
    parser.add_argument('--runtime-max', type=int, default=300, help='seconds per stage before it is stopped')
    args = parser.parse_args(argv)
    for flag, value in (('--seed-sha256', args.seed_sha256),
                        ('--host-projection-sha256', args.host_projection_sha256)):
        if not re.fullmatch(r'[0-9a-f]{64}', value):
            parser.error(f'{flag} takes 64 lowercase hex digits')
    try:
        kit = load_kit(args)
        if args.command == 'controls':
            controls(args, kit)
        else:
            bootstrap(args.seed.resolve(), args.seed_sha256, args.work.resolve(), kit,
                      args.package.resolve(), args.memory_max, args.runtime_max)
    except (Refused, OSError, ValueError) as refusal:
        print(f'bootstrap: {refusal}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
