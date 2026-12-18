"""Private Direct differential. Build with config_export.py's inputs, then compare with --work and --launcher."""

import argparse
import json
from pathlib import Path
import subprocess
import sys
import tempfile

import config_export as export


def build(args):
    shell, binding, digest = export.predecessor(args)
    work = args.work.resolve()
    work.mkdir(mode=0o700)
    runtime = binding.freeze(work / 'runtime')

    def source(name):
        return (export.ROOT / export.EXPORT / f'toolchain_{name}.hirsel').read_bytes()

    def compile_entry(name, inventory, extra, main):
        units = [(module, (export.ROOT / path).read_bytes()) for module, path in inventory]
        units.extend(extra)
        units.append(('main', source('input') + main))
        return export.compile_units(work, name, args.seed, digest, shell, runtime, units)

    *reader, (_, generator) = export.GENERATOR
    stage = compile_entry('generator', reader, [('schema', (export.ROOT / generator).read_bytes()),
                                               ('schema', source('schema'))], source('generate'))
    raw = b'\n'.join((export.ROOT / path).read_bytes() for path in export.SCHEMAS['pkg_v1'][1])

    def generate(root, data, name):
        path = work / f'{name}.source'
        path.write_bytes(data)
        store, program, _ = export.bootstrap._store(work, name, stage['output'], stage['produced'])
        try:
            inputs = dict(stdin=str(path), sha256=export.sha(data), producer=runtime, args=[root])
            rc, _ = export.bootstrap._sandboxed(store, name, program, inputs, '2G', 300)
        finally:
            program.unlink()
        return rc, (store / 'out').read_bytes(), (store / 'stderr').read_bytes()

    plans = {}
    for root in ('Package', 'Workspace'):
        rc, data, err = generate(root, raw, root)
        if rc or err or not data:
            raise ValueError(f'{root}: generator exit {rc}: {err!r}')
        plans[f'pkg_v1.{root}'] = data
    changed = raw.replace(b'pub type ToolchainPin', b'@validate(check_pin)\npub type ToolchainPin', 1)
    if generate('Package', changed, 'hook') != (
            65, b'', b'schema declares a validation hook this reader cannot run\n'):
        raise ValueError('reachable validation hook was not refused')
    entry = export.catalog(plans) + (export.ROOT / export.EXPORT / 'toolchain.hirsel').read_bytes() + source('law')
    program = compile_entry('toolchain', export.EXPORTER, [('source.hcfg', source('source')),
                                                         ('validate', source('validate'))], entry)
    receipt = dict(predecessor=args.receipt_sha256, generator=stage, program=program, runtime=runtime,
                   plans={name: export.sha(data) for name, data in plans.items()})
    (work / 'receipt.json').write_text(json.dumps(receipt, indent=2) + '\n')
    print(program['produced'])

PIN = ['stable', '1.0.0', 'ab' * 32]
FIELD = ('toolchain: Some(ToolchainPin(request:"stable",release:"1.0.0",record_sha256:"'
         + PIN[2] + '"))')
NO_DEFAULT = 'no default toolchain; run hirsel toolchain default SPEC'


def package(fields=''):
    return f'pkg_v1.Package({fields})'.encode()


def workspace(fields=''):
    return f'pkg_v1.Workspace({fields})'.encode()


def command(work):
    record = json.loads((work / 'receipt.json').read_bytes())
    args = [export.bootstrap.BWRAP, '--unshare-all', '--clearenv', '--die-with-parent', '--new-session']
    paths = [(work / 'toolchain/out', '/program', record['program']['produced'])]
    paths.extend((work / 'runtime' / Path(obj['path']).name, obj['path'], obj['sha256'])
                 for obj in record['runtime']['objects'])
    for path, target, digest in paths:
        if export.bootstrap.sha256(path) != digest:
            raise ValueError(f'changed Direct input {path}')
        args.extend(('--ro-bind', str(path), target))
    return [*args, '--', '/program']


def compare(work, launcher, root):
    reader = command(work)
    home = root / 'home'
    (root / '.git').mkdir()
    parent = root / 'hirsel.hcfg'
    member = root / 'app'
    member.mkdir()
    child = member / 'hirsel.hcfg'
    counts = dict(pin=0, root=0, show=0, update=0)

    def project(raw, expected, mode='pin'):
        run = subprocess.run([*reader, mode], input=raw, capture_output=True)
        if isinstance(expected, str):
            actual = run.returncode, run.stdout, run.stderr
            want = 65, b'', (expected + '\n').encode()
        else:
            actual = run.returncode, json.loads(run.stdout) if run.stdout else None, run.stderr
            want = 0, expected, b''
        if actual != want:
            raise ValueError(f'Direct {mode} {raw[:100]!r}: {actual!r}, expected {want!r}')
        counts[mode] += 1

    def launch(expected, directory=root, update=False, owner=parent):
        args = ['pin', '--update'] if update else ['show']
        inputs = {path: path.read_bytes() for path in (parent, child) if path.exists()}
        run = subprocess.run([launcher, 'toolchain', *args], cwd=directory, capture_output=True,
                             env={'HIRSEL_HOME': str(home), 'HIRSEL_OFFLINE': '1'})
        if any(path.read_bytes() != raw for path, raw in inputs.items()):
            raise ValueError('manifest changed during discovery')
        if isinstance(expected, str):
            actual = run.returncode, run.stdout, run.stderr
            want = 2, b'', f'hirsel: invalid_input: {expected}\n'.encode()
        else:
            result = json.loads(run.stdout) if run.stdout else {}
            pin = dict(source='project', source_path=str(owner), installed=False, request=expected[0],
                       tag='v' + expected[1], record_sha256=expected[2])
            actual = run.returncode, {k: result.get(k) for k in pin}, run.stderr
            want = 0, pin, b''
        if actual != want:
            raise ValueError(f'launcher {args}: {actual!r}, expected {want!r}')
        counts['update' if update else 'show'] += 1

    def check(raw, *, ws=False, pin=None, error=None, syntax=False, semantic=None):
        parent.write_bytes(raw)
        project(raw, error or [ws, pin])
        project(raw, error if syntax else [ws, None], 'root')
        if error or semantic:
            launch(f'{parent}: {error or semantic}')
            launch(error or semantic, update=True)
        else:
            launch(pin or NO_DEFAULT)

    for name in ('compiler', 'compiler/hirsel-compiler', 'compiler/hirsel-source', 'core/programs/wire'):
        raw = (export.ROOT / name / 'hirsel.hcfg').read_bytes()
        check(raw, ws=name == 'compiler')
        check(raw.replace(b'(', b'(' + FIELD.encode() + b',', 1), ws=name == 'compiler', pin=PIN)
    example = (export.ROOT / 'docs/spec/hcfg.md').read_bytes().split(b'## Project toolchain\n', 1)[1]
    check(example.split(b'```hcfg\n', 1)[1].split(b'```', 1)[0], ws=True,
          pin=['pre', '1.0.0-pre.2', '0123456789abcdef' * 4])
    check(package('toolchain: None'))
    check(package('toolchain: ((None))'))
    for future in ('Future.Kind(1)', '-y', 'fn', '((x.y.z))', 'Other(a: -(-x),b: [1,2])'):
        check(package(f'other: {future}'))
    check(workspace('future: X(toolchain: Broken), future: "toolchain: Some(Broken())",'
                    '// toolchain: None\n' + FIELD.replace('"stable"', r'("sta\x62le")')), ws=True, pin=PIN)
    check(package('other: _'), error='data syntax (bytes 22..23)', syntax=True)
    check(package('other: Future._'), error='data syntax (bytes 29..30)', syntax=True)
    check(package('other: "test\\z"'), error='data syntax (bytes 27..29)', syntax=True)
    check(b'pkg_v1.Package(\xff)', error='data syntax (bytes 15..16)', syntax=True)
    check(b'pkg_v1.Package() x', error='data syntax (bytes 17..18)', syntax=True)
    check(b'other.Package()', error='wrong nominal root (bytes 0..13)', syntax=True)
    check(b'pkg_v1.Lock()', error='wrong nominal root (bytes 0..11)', syntax=True)
    check(package('toolchain: None, 42'), error='expected a labelled field (bytes 32..34)')
    check(package('toolchain:None,toolchain:None'), error='toolchain: duplicate field (bytes 30..39)')
    check(package('toolchain: Some(pkg.ToolchainPin())'),
          error='toolchain: expected unqualified constructor (bytes 31..47)')
    check(package('toolchain:Some.None'), error='toolchain: expected unqualified constructor (bytes 25..34)')
    check(package('toolchain:Broken'), error='toolchain: expected an option constructor (bytes 25..31)')
    check(package('toolchain: ("a")'), error='toolchain: expected constructor (bytes 27..30)')
    check(package('toolchain:Some(A(1))'), error='toolchain: wrong record constructor (bytes 30..34)')
    omitted = '\nadditional diagnostics omitted'
    check(package('toolchain:Some(ToolchainPin())'),
          error='toolchain.request: missing required field (bytes 43..43)' + omitted)
    check(package('toolchain:Some(ToolchainPin(request:1))'),
          error='toolchain.request: expected scalar literal (bytes 51..52)' + omitted)
    check(package('toolchain:Some(ToolchainPin(request:"x",request:"x"))'),
          error='toolchain.request: duplicate field (bytes 55..62)' + omitted)
    check(package('toolchain:Some(ToolchainPin(releas: 42))'),
          error='toolchain: unknown field (bytes 43..49)\n  hint: did you mean `release`? '
                'legal fields: request, release, record_sha256' + omitted)
    for index, value, reason in [(0, 'unknown', 'invalid toolchain selector "unknown"'),
                                 (0, '1.2.3', 'release "1.0.0" does not resolve "1.2.3"'),
                                 (2, '0', 'expected 64 lowercase hexadecimal digits')]:
        changed = PIN.copy()
        changed[index] = value
        check(package(FIELD.replace(PIN[index], value)), pin=changed, semantic=reason)

    check(package().ljust(1 << 20))
    check(package().ljust((1 << 20) + 1), error='the input bytes limit was reached', syntax=True)
    check(package('x:' + '-' * 127 + 'y'))
    check(package('x:' + '-' * 128 + 'y'), error='the parser nesting limit was reached', syntax=True)
    for depth in (62, 63):
        check(package('toolchain:' + '(' * depth + 'None' + ')' * depth),
              error='the depth limit was reached' if depth == 63 else None)
    # Root call and path, one label, one list, then two nodes per call.
    check(package('x:[' + 'A(),' * 65534 + ']'))
    check(package('x:[' + 'A(),' * 65534 + '0]'), error='the nodes limit was reached', syntax=True)
    check(package('0,' * 65536), error='expected a labelled field (bytes 15..16)')
    check(package('0,' * 65537), error='the collection length limit was reached')

    child.write_bytes(package(FIELD))
    parent.write_bytes(package('toolchain:Broken,toolchain:Broken,42'))
    project(parent.read_bytes(), [False, None], 'root')
    launch(PIN, member, owner=child)
    parent.write_bytes(workspace('toolchain:Broken'))
    project(parent.read_bytes(), [True, None], 'root')
    launch(f'Project("{child}"): declare the pin on the owning workspace {parent}', member)
    launch(f'{child} declares a member pin; the owning manifest is {parent}', member, update=True)
    child.write_bytes(package())
    reason = 'toolchain: expected an option constructor (bytes 27..33)'
    project(parent.read_bytes(), reason)
    launch(f'{parent}: {reason}', member)
    launch(reason, member, update=True)
    parent.write_bytes(workspace(FIELD))
    project(parent.read_bytes(), [True, PIN])
    launch(PIN, member)
    (member / '.git').mkdir()
    launch(NO_DEFAULT, member)
    launch('project has no pin to refresh', member, update=True)
    print(counts)


if __name__ == '__main__':
    if '--launcher' in sys.argv:
        parser = argparse.ArgumentParser(description=__doc__)
        parser.add_argument('--work', type=Path, required=True)
        parser.add_argument('--launcher', type=Path, required=True)
        opts = parser.parse_args()
        with tempfile.TemporaryDirectory() as directory:
            compare(opts.work.resolve(), opts.launcher.resolve(), Path(directory))
    else:
        build(export.arguments().parse_args())
