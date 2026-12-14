#!/usr/bin/env python3
"""Offline bootstrap of the self-hosted compiler: a pinned seed builds C1, C1 builds C2, C2 builds C3.

    bootstrap.py run --seed ELF --seed-sha256 HEX --work DIR       S -> C1 -> C2 -> C3, then C3 again
    bootstrap.py controls --seed ELF --seed-sha256 HEX --work DIR  the negative controls, each must refuse

Every stage compiles one frozen input: the sources of `compiler/hirsel-compiler` with its path
dependencies first, as the package's `hirsel.hcfg` lists them, fed as `native UNIT:BYTES..`
on standard input. A stage runs in its own fresh store, `DIR/<stage>`, which must not exist yet.
The stage copies its predecessor's bytes there only after they match the SHA-256 recorded when
they were produced (the seed: `--seed-sha256`). The copy is the only file the stage can see:
`bwrap --unshare-all --clearenv` gives it no network, no environment and an empty root apart
from `/compiler`, inside a `systemd-run --user --scope` with a hard memory cap, no swap and a
runtime limit. A stage must exit 0 with a nonempty ELF on standard output. The predecessor copy
is deleted when its stage ends, so the seed is gone after C1, and C1 is deleted once C2 has run.
C3 is then built a second time by C3 itself in another fresh store. Stage outputs are compared
byte for byte, never by build key: C2 and C3 must be identical, and so must C3 and its rebuild.
C1 may differ from C2 when the seed's code generation differs from the sources it compiles.
The receipt, `DIR/receipt.json`, names the bytes each stage ran and produced, its wall time and
its cgroup's peak memory.
"""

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
import time


ROOT = Path(__file__).resolve().parents[2]
PACKAGE = ROOT / 'compiler/hirsel-compiler'
BWRAP = '/usr/bin/bwrap'
SYSTEMD_RUN = '/usr/bin/systemd-run'
ELF_MAGIC = b'\x7fELF'
# Runs in the stage's scope: the compiler alone in an empty namespace, then the scope's peak.
STAGE_SHELL = (
    '"$1" --unshare-all --clearenv --die-with-parent --new-session --ro-bind "$2" /compiler '
    '-- /compiler native "${@:6}" < "$3" > "$4"; rc=$?; '
    'read -r group < /proc/self/cgroup; read -r peak < "/sys/fs/cgroup${group##*:}/memory.peak"; '
    'echo "$peak" > "$5"; exit $rc')


class Refused(Exception):
    """The bootstrap cannot continue: the message names the input or stage at fault."""


def sha256(path):
    digest = hashlib.sha256()
    with open(path, 'rb') as f:
        for block in iter(lambda: f.read(1 << 20), b''):
            digest.update(block)
    return digest.hexdigest()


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
    package = Path(package)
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
    units += [(package / f, u) for f, u in re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', _list(text, 'sources') or '')]
    if not units:
        raise Refused(f'{config}: no sources')
    missing = [str(path) for path, _ in units if not path.is_file()]
    if missing:
        raise Refused('missing input: ' + ', '.join(missing))
    return units


def freeze_input(package, work):
    """Write the stage input once, read-only, under `work/input`; returns its record."""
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


def run_stage(work, name, predecessor, expected, inputs, memory_max, runtime_max):
    """Run `predecessor` (whose bytes must hash to `expected`) on the frozen input in a fresh store."""
    store = Path(work) / name
    try:
        store.mkdir()
    except FileExistsError:
        raise Refused(f'stage {name}: store {store} already exists') from None
    compiler = store / 'compiler'
    shutil.copyfile(predecessor, compiler)
    ran = sha256(compiler)
    if ran != expected:
        compiler.unlink()
        raise Refused(f'stage {name}: predecessor {predecessor} is {ran}, recorded {expected}')
    compiler.chmod(0o555)
    if sha256(inputs['stream']) != inputs['sha256']:
        raise Refused(f'stage {name}: input {inputs["stream"]} changed since it was frozen')
    out, err, peak = store / 'out.elf', store / 'stderr', store / 'memory.peak'
    os.close(os.open(out, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o644))
    command = [SYSTEMD_RUN, '--user', '--quiet', '--scope', f'--unit=hirsel-bootstrap-{os.getpid()}-{name}',
               '-p', f'MemoryMax={memory_max}', '-p', 'MemorySwapMax=0', '-p', f'RuntimeMaxSec={runtime_max}',
               '--', '/usr/bin/env', '-i', '/bin/bash', '-c', STAGE_SHELL, 'stage',
               BWRAP, str(compiler), inputs['stream'], str(out), str(peak), *inputs['units']]
    started = time.monotonic()
    with open(err, 'wb') as stderr:
        rc = subprocess.run(command, stdin=subprocess.DEVNULL, stderr=stderr).returncode
    wall = time.monotonic() - started
    compiler.unlink()
    record = {'stage': name, 'ran': ran, 'rc': rc, 'wall_s': round(wall, 2),
              'peak_bytes': int(peak.read_text()) if peak.is_file() and peak.read_text().strip() else None}
    if rc != 0:
        first = err.read_bytes().decode(errors='replace').strip().splitlines()[:1]
        raise Refused(f'stage {name}: exit {rc}: {first[0] if first else "no diagnostic"}')
    size = out.stat().st_size
    with open(out, 'rb') as f:
        magic = f.read(4)
    if size == 0 or magic != ELF_MAGIC:
        raise Refused(f'stage {name}: exit 0 without an executable ({size} bytes on standard output)')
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


def bootstrap(seed, seed_sha256, work, package=PACKAGE, memory_max='3G', runtime_max=900, log=print):
    """S -> C1 -> C2 -> C3 and C3 -> C3 again; returns the receipt or raises Refused."""
    work = Path(work)
    try:
        work.mkdir(parents=True)
    except FileExistsError:
        raise Refused(f'work directory {work} already exists') from None
    receipt = {'source': str(package), 'seed': {'path': str(seed), 'sha256': seed_sha256}, 'stages': [], 'compared': {}}
    inputs = freeze_input(package, work)
    receipt['input'] = inputs
    log(f'input: {len(inputs["units"])} units, {inputs["bytes"]} bytes, sha256 {inputs["sha256"]}')
    previous, expected = Path(seed), seed_sha256
    chain = [('c1', None), ('c2', 'c1'), ('c3', 'c2'), ('c3-again', None)]
    outputs = {}
    for name, retire in chain:
        if name == 'c3-again':
            previous, expected = outputs['c3']
        record = run_stage(work, name, previous, expected, inputs, memory_max, runtime_max)
        receipt['stages'].append(record)
        peak = record['peak_bytes']
        log(f'{name}: ran {record["ran"]}, produced {record["produced"]} ({record["bytes"]} bytes), '
            f'{record["wall_s"]} s, cgroup peak {"unread" if peak is None else f"{peak / (1 << 20):.0f} MiB"}')
        outputs[name] = (Path(record['output']), record['produced'])
        if retire:
            if name == 'c3':
                receipt['compared']['c2 = c3'] = identical(outputs['c2'][0], outputs['c3'][0])
            if name == 'c2':
                receipt['compared']['c1 = c2'] = identical(outputs['c1'][0], outputs['c2'][0])
            outputs[retire][0].unlink()
        previous, expected = outputs[name]
    receipt['compared']['c3 = c3-again'] = identical(outputs['c3'][0], outputs['c3-again'][0])
    (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    for pair, same in receipt['compared'].items():
        log(f'{pair}: {"identical" if same else "DIFFERENT"}')
    if not (receipt['compared']['c2 = c3'] and receipt['compared']['c3 = c3-again']):
        raise Refused('no fixed point: ' + ', '.join(p for p, same in receipt['compared'].items() if not same))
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


def controls(seed, seed_sha256, work, package=PACKAGE, memory_max='3G', runtime_max=900, log=print):
    """Each control must be refused for its own reason; returns {control: refusal}."""
    work = Path(work)
    work.mkdir(parents=True)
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

    def missing_input():
        with tempfile.TemporaryDirectory(dir=work) as copy:
            shutil.copytree(package.parent, Path(copy) / 'compiler', symlinks=True)
            victim = Path(copy) / 'compiler' / package.name / 'main.hirsel'
            victim.unlink()
            bootstrap(seed, seed_sha256, work / 'missing-input', Path(copy) / 'compiler' / package.name, log=log)
    expect('missing input', 'missing input: ', missing_input)

    def wrong_predecessor():
        bootstrap(seed, '0' * 64, work / 'wrong-predecessor', package, memory_max, runtime_max, log=log)
    expect('wrong predecessor', 'stage c1: predecessor ', wrong_predecessor)

    def reused_store():
        store = work / 'reused-store'
        store.mkdir()
        inputs = freeze_input(package, store)
        (store / 'c1').mkdir()
        (store / 'c1' / 'out.elf').write_bytes(b'')
        run_stage(store, 'c1', seed, seed_sha256, inputs, memory_max, runtime_max)
    expect('reused stage store', 'already exists', reused_store)

    def altered_artifact():
        store = work / 'altered-artifact'
        store.mkdir()
        inputs = freeze_input(package, store)
        private = store / 'seed.elf'
        shutil.copyfile(seed, private)
        recorded = sha256(private)
        with open(private, 'r+b') as f:
            f.seek(private.stat().st_size // 2)
            byte = f.read(1)
            f.seek(-1, 1)
            f.write(bytes([byte[0] ^ 1]))
        run_stage(store, 'c1', private, recorded, inputs, memory_max, runtime_max)
    expect('altered private artifact', 'stage c1: predecessor ', altered_artifact)

    def cached_no_op():
        store = work / 'cached-no-op'
        store.mkdir()
        inputs = freeze_input(package, store)
        noop = store / 'noop.elf'
        noop.write_bytes(_exit_zero_elf())
        run_stage(store, 'c1', noop, sha256(noop), inputs, memory_max, runtime_max)
    expect('cached no-op', 'exit 0 without an executable', cached_no_op)

    def repeated_run():
        done = work / 'repeated-run'
        done.mkdir()
        (done / 'receipt.json').write_text('{}\n')
        bootstrap(seed, seed_sha256, done, package, memory_max, runtime_max, log=log)
    expect('repeated run over a finished store', 'already exists', repeated_run)
    (work / 'controls.json').write_text(json.dumps(results, indent=2) + '\n')
    return results


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split('\n', 1)[0])
    parser.add_argument('command', choices=['run', 'controls'])
    parser.add_argument('--seed', required=True, type=Path, help='the predecessor compiler executable')
    parser.add_argument('--seed-sha256', required=True, help='the SHA-256 the seed bytes must have')
    parser.add_argument('--work', required=True, type=Path, help='a directory that does not exist yet')
    parser.add_argument('--package', type=Path, default=PACKAGE, help='the compiler package to build')
    parser.add_argument('--memory-max', default='3G', help='hard memory cap per stage (systemd MemoryMax)')
    parser.add_argument('--runtime-max', type=int, default=900, help='seconds per stage before it is stopped')
    args = parser.parse_args(argv)
    if not re.fullmatch(r'[0-9a-f]{64}', args.seed_sha256):
        parser.error('--seed-sha256 takes 64 lowercase hex digits')
    action = bootstrap if args.command == 'run' else controls
    try:
        action(args.seed.resolve(), args.seed_sha256, args.work.resolve(), args.package.resolve(),
               args.memory_max, args.runtime_max)
    except Refused as refusal:
        print(f'bootstrap: {refusal}', file=sys.stderr)
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main())
