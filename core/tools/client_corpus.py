#!/usr/bin/env python3
"""Regenerate the client conformance corpus from Runner sessions checked against Store."""
import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib

from store_tests import ROOT, inputs, place_fixture


PROBE = """pub fn main(input: Stdin, out: Stdout, tasks: Tasks, telemetry: Telemetry) -> Result[(), Exit] waits {
    let mut raw: Bytes = list.new()
    result.unwrap(std.io.read_all(input, mut raw))
    room_client.replay_room(take raw)
    match stdout.write(out, CORPUS_OUTPUT) {
        Ok(()) => Ok(()),
        Error(_) => Error(Exit(status: 1u8)),
    }
}
"""


def contract_digest(root, step_schema, corpus):
    parts = [(root / 'docs/spec/CLIENT-SPEC.md').read_bytes(),
             (root / 'core/programs/runner/frame-schema.bin').read_bytes(), step_schema, corpus]
    whole = hashlib.sha256(b'hirsel.client.contract.v1')
    for part in parts:
        whole.update(hashlib.sha256(part).digest())
    return whole.hexdigest()


def generate(root, compiler, runtime, node=None, controls=(), playout_only=False):
    digests = None
    with tempfile.TemporaryDirectory(prefix='hirsel-client-corpus-') as directory:
        work = Path(directory)
        source = work / 'probe.hirsel'
        tests = root / 'core/programs/runner/tests'
        output = '""' if playout_only else 'runner_calls.client_corpus(tasks, telemetry)'
        source.write_text(PROBE.replace('CORPUS_OUTPUT', output))
        manifest = inputs(root, tests=True, package='runner', compiler=compiler)
        manifest['packages'][-1]['sources'].append(
            {'file': str(tests / 'client_room_playout.hirsel'), 'modules': ['room_client'], 'signatures': False})
        manifest['packages'][-1]['sources'].append(
            {'file': str(source), 'modules': ['corpus_probe'], 'signatures': False})
        package = place_fixture(work / 'fixture', manifest, 'runner@1/corpus_probe/main', [])
        executable = work / 'probe'
        command = [compiler, 'build', *package, '--source-core', '--source-std',
                   '--store', work / 'store', '--set', 'build.root_limit=1342177280',
                   '-o', executable]
        for capability in ('Tasks', 'Stdout', 'Stdin', 'Telemetry'):
            command.extend(['--grant', capability])
        if runtime:
            command.extend(['--runtime', runtime])
        subprocess.run(command, cwd=work, check=True, stdout=subprocess.DEVNULL)
        corpus = subprocess.check_output([executable], cwd=work, input=json.dumps({
            'playout': json.loads((tests / 'client-room-playout.json').read_bytes()),
            'full': json.loads((tests / 'client-room-full.json').read_bytes()),
        }).encode())
        if playout_only:
            print('PASS native room_playout and room_full')
            return corpus, None
        if node:
            protocol = work / 'protocol'
            subprocess.run([compiler, 'sdk', 'ts-protocol', '--output', protocol], cwd=work, check=True)
            for artifact in protocol.iterdir():
                shipped = root / 'crates/hirsel-sdk/client/protocol' / artifact.name
                if shipped.read_bytes() != artifact.read_bytes():
                    raise SystemExit(f'{shipped.name} is stale. Regenerate crates/hirsel-sdk/client/protocol with hirsel sdk ts-protocol.')
            (work / 'corpus.json').write_bytes(corpus)
            program = (f'import {{Frame}} from {json.dumps((protocol / "frame.js").as_uri())};'
                       f'import {{corpusLaws}} from {json.dumps((tests / "client.mjs").as_uri())};'
                       'await corpusLaws(Frame,process.argv[1],process.argv.slice(2));')
            subprocess.run([node, '--input-type=module', '--eval', program, work / 'corpus.json',
                            *controls], cwd=work, check=True)
            digests = (json.loads((root / 'crates/hirsel-sdk/client/protocol/package.json').read_text())['clientContractDigest'],
                       contract_digest(root, (protocol / 'step-schema.json').read_bytes(), corpus))
        return corpus, digests


PLACE_GRANTS = ('Clock', 'Random', 'Telemetry', 'Tasks', 'Stdin', 'Stdout', 'Net=Listen 127.0.0.1/32 0-65535')
PLACE_ALLOWANCE = ('--set', 'place.n_place=1048576')
RUSTC_FLAGS = ('--edition=2024', '-Copt-level=3', '-Dwarnings')


def check_transport_projection(rustc):
    """Qualify the private Direct projection before switching the public SDK."""
    import sys

    sys.path[:0] = [str(ROOT), str(ROOT / 'tools/self-hosting')]
    try:
        from sdk_transport import Transport
        from tools.compiler_cycle.errors import Refused
    finally:
        del sys.path[:2]

    with (tempfile.TemporaryDirectory(prefix='hirsel-transport-') as directory,
          Transport(ROOT, Path(directory)) as projection):
        work = Path(directory)
        files = projection.files
        checked = projection.project(files)
        if not checked:
            raise SystemExit('transport projection refused current inputs')

        output = projection.render(files, checked, work / 'current')
        if not output:
            raise SystemExit('transport emitter refused current declarations')

        # A second valid program from the same producer is still the wrong
        # executable for checking these inputs. Restore and use the good one.
        original = work / 'original'
        projection.checker.rename(original)
        try:
            os.link(work / 'current', projection.checker)
            try:
                projection.project(files)
            except Refused as error:
                if 'check-transport changed' not in str(error):
                    raise
            else:
                raise SystemExit('SDK checker accepted the renderer in place of its own image')
        finally:
            original.replace(projection.checker)
        if projection.project(files, regenerate=True) != checked:
            raise SystemExit('restored SDK checker did not reproduce its module')

        def edited(name, old, new):
            path = f'core/sdk_client/{name}'
            matches = [i for i, row in enumerate(files) if row[0] == path]
            if len(matches) != 1:
                raise SystemExit(f'checked SDK input does not cover {path} exactly once')
            i, = matches
            _, module, contents = files[i]
            changed = contents.replace(old, new, 1)
            if changed == contents or len(changed) != len(contents):
                raise SystemExit(f'invalid SDK projection fixture for {path}')
            return (*files[:i], (path, module, changed), *files[i + 1:])

        # An edited limit or recording format must invalidate the old module,
        # even though no declaration has changed.
        for name, old, new in (('live.hirsel', b'65536', b'65535'),
                               ('tap/tap.hirsel', b'hirsel.tap.v1', b'hirsel.tap.v2'),
                               ('transport.hirsel', b'8192', b'8191')):
            changed = edited(name, old, new)
            fresh = projection.project(changed)
            if not fresh or fresh == checked:
                raise SystemExit(f'{name} edit did not change the checked module')
            if projection.render(changed, checked, work / f'stale-{Path(name).stem}') is not None:
                raise SystemExit(f'transport emitter admitted stale {name} declarations')
            if projection.render(changed, fresh, work / f'fresh-{Path(name).stem}') != output:
                raise SystemExit(f'{name} edit refused or changed unrelated declarations')

        # Use the same input boundaries and leave every function in place.
        # The driver may acquire a new unsigned close code, never a signed one.
        comment = b'// A prefix held by the socket writer must stay in front of later frames, including'
        signed = b'pub type Reply = Closed(i32)'.ljust(len(comment))
        unsigned = signed.replace(b'i32', b'u32')
        if not projection.project(edited('transport.hirsel', comment, unsigned)):
            raise SystemExit('transport projection refused an unsigned close code')
        if projection.project(edited('transport.hirsel', comment, signed)) is not None:
            raise SystemExit('transport projection silently changed a signed close code')
        emitter_bytes = (work / 'current').stat().st_size

    # Reopen from an empty workspace after closing the resident. No SDK
    # component should need to be rebuilt to recover these exact bytes.
    with (tempfile.TemporaryDirectory(prefix='hirsel-transport-warm-') as directory,
          Transport(ROOT, Path(directory)) as warm):
        if warm.project(warm.files) != checked:
            raise SystemExit('warm SDK projection changed the checked module')
        if warm.render(warm.files, checked, Path(directory) / 'warm') != output:
            raise SystemExit('warm SDK renderer changed the customer output')
        if warm.misses:
            raise SystemExit(f'unchanged SDK components rebuilt: {warm.misses}')

    # External validation receives the finished output only after the native
    # producer has closed and verified the session.
    with tempfile.TemporaryDirectory(prefix='hirsel-transport-rust-') as directory:
        work = Path(directory)
        source = work / 'transport.rs'
        source.write_bytes(output)
        subprocess.run([rustc, *RUSTC_FLAGS, '--crate-type=rlib', '--out-dir', work, source],
                       check=True, cwd=work)
    print(f'PASS {len(files)} transport units, WebSocket upgrade state, {len(output)} external Rust bytes, '
          f'{emitter_bytes} emitter bytes, deterministic regeneration, warm native reuse, '
          'image substitution, stale and unsupported type refusals')


def check_transport_lowering(rustc):
    """Lower the frame driver and its checked closure, then round-trip every recorded frame."""
    import sys

    sys.path[:0] = [str(ROOT), str(ROOT / 'tools/self-hosting')]
    try:
        from sdk_transport import SOURCE, Transport
    finally:
        del sys.path[:2]

    # The closure is the driver, the wire types and the std.codec bodies. The
    # instruction table is closed, so a driver using an operation it does not
    # list must produce no customer output.
    driver = (SOURCE / 'frames.hirsel').read_bytes()
    comment = b'// Count only frames that came back byte for byte.'
    unlisted = driver.replace(comment, b'list.insert(mut again, 0, 0u8)'.ljust(len(comment)), 1)
    if unlisted == driver:
        raise SystemExit('invalid SDK lowering fixture')
    with (tempfile.TemporaryDirectory(prefix='hirsel-lower-') as directory,
          Transport(ROOT, Path(directory)) as projection):
        lowered = projection.lower(projection.files, driver)
        if not lowered:
            raise SystemExit('SDK lowering refused the frame driver')
        if projection.lower(projection.files, unlisted) is not None:
            raise SystemExit('SDK lowering admitted an operation outside its instruction table')
    with (tempfile.TemporaryDirectory(prefix='hirsel-lower-warm-') as directory,
          Transport(ROOT, Path(directory)) as warm):
        if warm.lower(warm.files, driver) != lowered:
            raise SystemExit('warm SDK lowering changed the customer output')
        if warm.misses:
            raise SystemExit(f'unchanged SDK components rebuilt: {warm.misses}')

    # Only this external step compiles and runs the lowered Rust.
    corpus = json.loads((ROOT / 'core/programs/runner/tests/client-corpus.json').read_bytes())
    frames = [bytes.fromhex(step[key]) for case in corpus['cases'] for step in case['steps']
              for key in ('up', 'down') if step.get(key)]
    with tempfile.TemporaryDirectory(prefix='hirsel-lower-rust-') as directory:
        work = Path(directory)
        (work / 'frames.rs').write_bytes(lowered)
        program = work / 'frames'
        subprocess.run([rustc, *RUSTC_FLAGS, '-o', program, work / 'frames.rs'], check=True, cwd=work)
        stream = b''.join(len(frame).to_bytes(4, 'big') + frame for frame in frames)
        run = subprocess.run([program], input=stream, capture_output=True, check=True)
        if run.stdout != f'frames {len(frames)}\n'.encode():
            raise SystemExit(f'lowered frame codec printed {run.stdout[:200]!r}')
        # A frame with one extra byte must not survive the round trip.
        bad = frames[0] + b'\0'
        if subprocess.run([program], input=len(bad).to_bytes(4, 'big') + bad, capture_output=True).returncode != 1:
            raise SystemExit('lowered frame codec accepted a frame with a trailing byte')
    print(f'PASS {len(frames)} recorded frames through {len(lowered)} lowered Rust bytes, '
          'warm native reuse, closed instruction table')


def place_flags(release, directory):
    return [*(('--release',) if release else ()), '--source-core', '--source-std', '--dir', str(directory),
            '--set', 'build.root_limit=268435456', *PLACE_ALLOWANCE]


def remote_bindings(root, compiler, runtime, work, command, names, *, release=False, directory=None):
    tests = root / 'core/programs/runner/tests'
    fixture = inputs(root, package='runner', compiler=compiler)
    fixture['packages'][-1]['sources'].extend([
        {'file': str(tests / 'client_corpus_swift_place.hirsel'), 'modules': ['runner'], 'signatures': False},
        {'file': str(tests.parent / 'fixtures/ingress.hirsel'),
         'modules': ['ingress_fixture'], 'signatures': False},
    ])
    package = place_fixture(work / 'fixture', fixture, 'runner@1/runner/swift_corpus_main', [])
    executable = work / 'place'
    build = [compiler, 'build', *package, *place_flags(release, work if directory is None else directory),
             '--store', work / 'store', '-o', executable]
    if runtime:
        build.extend(['--runtime', runtime])
    for capability in PLACE_GRANTS:
        build.extend(['--grant', capability])
    subprocess.run(build, cwd=work, check=True)
    consumer = work / 'consumer'
    consumer.mkdir()
    for name in names:
        subprocess.run([compiler, 'sdk', command, executable, *PLACE_ALLOWANCE, '-o', consumer / name],
                       check=True, cwd=work)
    protocol = work / 'protocol'
    subprocess.run([compiler, 'sdk', 'ts-protocol', '--output', protocol], check=True, cwd=work)
    return executable, consumer, (protocol / 'step-schema.json').read_bytes()


def swift_check(root, compiler, runtime, swift, corpus):
    import client_erasure
    with tempfile.TemporaryDirectory(prefix='hirsel-swift-corpus-') as directory:
        work = Path(directory).resolve()
        executable, consumer, schema = remote_bindings(root, compiler, runtime, work, 'swift-remote',
                                                       ('RemotePlace', 'SecondPlace'))
        kernel, = consumer.glob('hirsel-client-*')
        sources = consumer / 'Sources' / 'Corpus'
        sources.mkdir(parents=True)
        tests = root / 'core/programs/runner/tests'
        (sources / 'Corpus.swift').write_bytes((tests / 'client_corpus_swift.swift').read_bytes())
        (sources / 'Peer.swift').write_bytes((tests / 'client_corpus_peer.swift').read_bytes())
        (sources / 'RoomPlayout.swift').write_bytes((tests / 'client_room_playout.swift').read_bytes())
        (sources / 'Feature.swift').write_bytes((tests / 'client_corpus_feature.swift').read_bytes())
        (sources / 'Tap.swift').write_bytes((tests / 'client_tap_swift.swift').read_bytes())
        (sources / 'LocalReads.swift').write_bytes((tests / 'client_local_reads.swift').read_bytes())
        local_reads = root / 'crates/hirsel-sdk/client/tests/local-reads.json'
        expected = contract_digest(root, schema, corpus.read_bytes())
        (consumer / 'Package.swift').write_text(f"""// swift-tools-version: 6.0
import PackageDescription
let tap = Context.environment["HIRSEL_TAP"] == "1"
let tapProducts: [Target.Dependency] = tap ? [.product(name: "HirselTap", package: "{kernel.name}")] : []
let tapSettings: [SwiftSetting] = tap ? [.define("HIRSEL_TAP")] : []
let package = Package(
    name: "SwiftCorpus", platforms: [.macOS(.v14)],
    dependencies: [.package(path: "RemotePlace"), .package(path: "SecondPlace"),
                   .package(path: "{kernel.name}")],
    targets: [.executableTarget(name: "Corpus", dependencies: [
        "RemotePlace", "SecondPlace",
        .product(name: "HirselCore", package: "{kernel.name}"),
        .product(name: "HirselLive", package: "{kernel.name}"),
        .product(name: "HirselObservable", package: "{kernel.name}")
    ] + tapProducts, swiftSettings: tapSettings)]
)
""")
        subprocess.run([swift, '--version'], check=True)
        graph = json.loads(subprocess.check_output(
            [swift, 'package', 'show-dependencies', '--format', 'json'], cwd=consumer))
        packages = set()

        def inspect(dependency):
            path = Path(dependency['path']).resolve()
            if not path.is_relative_to(consumer):
                raise SystemExit(f'Swift consumer resolved an external package at {path}')
            if path not in packages:
                manifest = json.loads(subprocess.check_output([swift, 'package', 'dump-package'], cwd=path))
                if any(target['type'] == 'binary' for target in manifest['targets']):
                    raise SystemExit(f'Swift consumer resolved a binary target at {path}')
                packages.add(path)
            for child in dependency['dependencies']:
                inspect(child)

        inspect(graph)
        if packages != {consumer, consumer / 'RemotePlace', consumer / 'SecondPlace', kernel}:
            raise SystemExit(f'Unexpected Swift consumer graph: {packages}')
        print('Swift resolved package graph has one shared source kernel and zero binary targets', flush=True)
        print(json.dumps(graph, indent=2), flush=True)
        products = []
        for name, scratch, env in (('plain', '.build', {}), ('Tap', '.build-tap', {'HIRSEL_TAP': '1'})):
            env = {**os.environ, **env}
            build = [swift, 'build', '-j', '2', '--scratch-path', scratch]
            subprocess.run([*build, '--product', 'Corpus'], cwd=consumer, check=True, env=env)
            bin_path = Path(subprocess.check_output([*build, '--show-bin-path'], cwd=consumer, text=True,
                                                    env=env).strip())
            with subprocess.Popen([executable], cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True) as place:
                try:
                    port = int(place.stdout.readline())
                    subprocess.run([bin_path / 'Corpus', corpus, expected, local_reads, f'ws://127.0.0.1:{port}/hirsel'],
                                   check=True, cwd=consumer)
                finally:
                    place.stdin.close()
            if place.returncode != 0:
                raise SystemExit(f'Swift corpus Runner exited with {place.returncode} for the {name} build')
            products.append([path for path in bin_path.rglob('*') if path.is_file()])
        try:
            client_erasure.check_artifacts(*products, what='Swift build products')
        except client_erasure.Erasure as error:
            raise SystemExit(f'client_erasure: {error}')
        print('Swift erasure scan: %d plain build products hold no Tap symbol; %d Tap products hold each'
              % tuple(map(len, products)), flush=True)


RUST_TAP = ('hirsel.tap.v1', 'hirsel.repro.v1', 'TapRecorder', 'install_tap')


def check_rust_packages(root, consumer, kernel):
    """Check the graph a customer gets. Explicit --extern flags bypass the manifests."""
    def manifest(directory):
        with (directory / 'Cargo.toml').open('rb') as src:
            return tomllib.load(src)

    workspace = manifest(root)['workspace']['package']

    def package(directory, name, dependency):
        doc = manifest(directory)
        expected = {'name': name, 'edition': workspace['edition'], 'version': workspace['version']}
        if doc['package'] != expected:
            raise SystemExit(f'{name}: incorrect package name, edition or version')
        dependencies = {} if dependency is None else {'hirsel-client': {'path': dependency}}
        if doc['dependencies'] != dependencies or doc.keys() - {'package', 'dependencies', 'lints'}:
            raise SystemExit(f'{name}: expected only offline dependencies {dependencies}')
        return doc

    for name in ('remote_place', 'second_place'):
        package(consumer / name, name, f'../{kernel.name}')
    for name, directory, dependency in (('hirsel-client', kernel, None),
                                        ('hirsel-client-tap', kernel / 'tap', '..')):
        published = package(directory, name, dependency)
        source = root / 'crates' / name
        original = manifest(source)
        if original['package']['edition'] != {'workspace': True}:
            raise SystemExit(f'{name}: expected the workspace edition')
        if published['lints'] != original['lints']:
            raise SystemExit(f'{name}: published lints differ from the workspace')

        def files(path):
            return {file.relative_to(path) for file in (path / 'src').rglob('*') if file.is_file()}

        paths = files(source)
        if files(directory) != paths:
            raise SystemExit(f'{name}: published source inventory differs from the workspace')
        for path in sorted(paths):
            if (directory / path).read_bytes() != (source / path).read_bytes():
                hint = ' Regenerate protocol.rs with hirsel sdk rust-protocol.' if path.name == 'protocol.rs' else ''
                raise SystemExit(f'crates/{name}/{path} is stale.{hint}')


def rust_clients(root, compiler, runtime, rustc, work, variants, client, *, release=False, directory=None):
    executable, consumer, schema = remote_bindings(root, compiler, runtime, work, 'rust-remote',
                                                   ('remote_place', 'second_place'), release=release,
                                                   directory=directory)
    kernel, = consumer.glob('hirsel-client-*')
    check_rust_packages(root, consumer, kernel)
    prefix = Path(os.environ.get('LLVM_SYS_231_PREFIX', root / 'tools/buck2/toolchains/llvm-files'))
    linker = next((tool for tool in (prefix / 'bin/hirsel-clang', prefix / 'bin/clang') if tool.is_file()), 'cc')
    subprocess.run([rustc, '--version'], check=True)
    outputs = {}
    for name, flags in variants:
        out = work / ('rust-' + name.lower())
        out.mkdir()
        base = [rustc, *RUSTC_FLAGS, f'-Clinker={linker}', '--out-dir', out, '-L', f'dependency={out}', *flags]

        def library(crate, source, *needs):
            externs = [f'--extern={need}={out}/lib{need}.rlib' for need in needs]
            subprocess.run([*base, '--crate-type=rlib', '--crate-name', crate, source, *externs],
                           check=True, cwd=work)

        library('hirsel_client', kernel / 'src/lib.rs')
        library('hirsel_client_tap', kernel / 'tap/src/lib.rs', 'hirsel_client')
        library('remote_place', consumer / 'remote_place/src/lib.rs', 'hirsel_client')
        library('second_place', consumer / 'second_place/src/lib.rs', 'hirsel_client')
        crates = ('hirsel_client', 'hirsel_client_tap', 'remote_place', 'second_place')
        subprocess.run([*base, '--crate-type=bin', '--crate-name', 'corpus', client / 'client_corpus_rust.rs',
                        *(f'--extern={need}={out}/lib{need}.rlib' for need in crates)], check=True, cwd=work)
        outputs[name] = out
    return executable, schema, outputs


def reject_contradictory_entry_roles(rustc, work, out):
    for role, code, detail in (
        ('Query { event: check }', 'E0559', 'no field named `event`'),
        ('Room { state: check }', 'E0063', 'missing field `message`'),
    ):
        source = f'''use hirsel_client::{{bindings::EntryRole, codec::CodecError}};
fn check(_: &[u8]) -> Result<(), CodecError> {{ Ok(()) }}
pub fn role() -> EntryRole {{ EntryRole::{role} }}
'''
        result = subprocess.run(
            [rustc, '--edition=2024', '--crate-type=lib', '--emit=metadata',
             '--crate-name=invalid_entry_role', '--out-dir', work,
             f'--extern=hirsel_client={out}/libhirsel_client.rlib', '-'],
            input=source, capture_output=True, text=True, cwd=work)
        if result.returncode != 1 or f'error[{code}]' not in result.stderr or detail not in result.stderr:
            raise SystemExit(f'wrong compile result for EntryRole::{role}: {result.stderr}')
    print('PASS contradictory Query and Room constructors refused by rustc', flush=True)


def rust_check(root, compiler, runtime, rustc, corpus, frames=None, seconds=10):
    import client_erasure
    import frame_timing
    with tempfile.TemporaryDirectory(prefix='hirsel-rust-corpus-') as directory:
        work = Path(directory).resolve()
        executable, schema, outputs = rust_clients(root, compiler, runtime, rustc, work,
                                                   (('plain', []), ('Tap', ['--cfg', 'hirsel_tap'])),
                                                   root / 'core/programs/runner/tests')
        reject_contradictory_entry_roles(rustc, work, outputs['plain'])
        expected = contract_digest(root, schema, corpus.read_bytes())
        products = []
        for name, out in outputs.items():
            with subprocess.Popen([executable], cwd=work, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  text=True) as place:
                try:
                    url = f'ws://127.0.0.1:{int(place.stdout.readline())}/hirsel'
                    subprocess.run([out / 'corpus', corpus, expected, url], check=True, cwd=work)
                    for hz in (frames or ()) if name == 'plain' else ():
                        trace = subprocess.check_output(
                            [out / 'corpus', '--frames', str(hz), str(seconds), url], text=True, cwd=work)
                        print(f'Frames {hz} Hz: {frame_timing.report(trace, hz, seconds)}', flush=True)
                finally:
                    place.stdin.close()
            if place.returncode != 0:
                raise SystemExit(f'Rust corpus Runner exited with {place.returncode} for the {name} build')
            products.append([path for path in out.iterdir() if path.is_file()])
        try:
            client_erasure.check_artifacts(*products, needles=RUST_TAP, what='Rust build products')
        except client_erasure.Erasure as error:
            raise SystemExit(f'client_erasure: {error}')
        print('Rust erasure scan: %d plain build products hold no Tap symbol; %d Tap products hold each'
              % tuple(map(len, products)), flush=True)


def frames_kit(root, compiler, runtime, rustc, control, kit):
    """Builds the Frames workload: the release Place and the plain Rust client, whose source is the
    frozen control at CONTROL (bench/http/controls.py), checked before it is compiled."""
    spec = importlib.util.spec_from_file_location('frames_controls', root / 'bench/http/controls.py')
    controls = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(controls)
    kit.mkdir()
    with tempfile.TemporaryDirectory(prefix='hirsel-frames-kit-') as directory:
        work = Path(directory).resolve()
        client = controls.stage(control, 'frames', work / 'control')
        executable, _, outputs = rust_clients(root, compiler, runtime, rustc, work, (('plain', []),), client,
                                              release=True, directory='.')
        shutil.copy2(executable, kit / 'place')
        shutil.copy2(outputs['plain'] / 'corpus', kit / 'corpus')
    return {'place': {'flags': place_flags(True, '.'), 'grants': list(PLACE_GRANTS)},
            'client': {'flags': list(RUSTC_FLAGS)}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, required=True)
    parser.add_argument('--runtime', type=Path, default=os.environ.get('HIRSEL_CORE_RT_ARCHIVE'))
    parser.add_argument('--node', type=Path, help='replay the corpus into the TypeScript client')
    parser.add_argument('--swift', type=Path, help='qualify the source-only Swift port on macOS')
    parser.add_argument('--rust', type=Path, nargs='?', const=Path(os.environ.get('HIRSEL_ARCHIVE_RUST', '')) / 'bin/rustc',
                        help='qualify the Rust port with this rustc, or the pinned one')
    parser.add_argument('--frames', type=int, action='append',
                        help='with --rust: also run the frame workload at this rate')
    parser.add_argument('--frame-seconds', type=int, default=10, help='how long each --frames rate runs')
    parser.add_argument('--frames-kit', type=Path, metavar='OUT',
                        help='with --rust and --rust-control: build the release Place and plain client of the '
                             'frame workload into OUT')
    parser.add_argument('--rust-control', type=Path, metavar='ROOT',
                        help='the frozen Frames client source root (bench/http/controls.py)')
    parser.add_argument('--control', action='append', default=[],
                        help='a mutation control the replay must reject; "all" runs each')
    parser.add_argument('--room-playout', action='store_true', help='replay only the shared native Room playout traces')
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    if (args.frames or args.frames_kit) and not args.rust:
        parser.error('frame workloads require --rust')
    if args.frames_kit and args.frames:
        parser.error('--frames-kit builds the frame workload and runs nothing')
    if args.frames_kit and not args.rust_control:
        parser.error('--frames-kit requires --rust-control')
    if args.frames and (min(args.frames) <= 0 or args.frame_seconds <= 0):
        parser.error('frame rates and duration must be positive')
    path = ROOT / 'core/programs/runner/tests/client-corpus.json'
    runtime = args.runtime.resolve() if args.runtime else None
    if args.frames_kit:
        print(json.dumps(frames_kit(ROOT, args.compiler.resolve(), runtime, args.rust.resolve(),
                                    args.rust_control.resolve(), args.frames_kit)))
        return
    if args.rust:
        rust_check(ROOT, args.compiler.resolve(), runtime, args.rust.resolve(), path, args.frames, args.frame_seconds)
        return
    if args.swift:
        swift_check(ROOT, args.compiler.resolve(), args.runtime.resolve() if args.runtime else None,
                    args.swift.resolve(), path)
        return
    current, digests = generate(ROOT, args.compiler.resolve(), args.runtime.resolve() if args.runtime else None,
                       args.node.resolve() if args.node else None, args.control, args.room_playout)
    if args.room_playout:
        return
    if args.check:
        if not path.is_file() or path.read_bytes() != current:
            raise SystemExit('client-corpus.json is stale. Regenerate it with core/tools/client_corpus.py.')
    else:
        path.write_bytes(current)
    if digests and digests[0] != digests[1]:
        message = (f'clientContractDigest is {digests[0]} and its inputs hash to {digests[1]}. '
                   'Set CLIENT_CONTRACT_DIGEST in crates/hirsel-sdk/src/contract.rs.')
        if args.check:
            raise SystemExit(message)
        print(message)
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
