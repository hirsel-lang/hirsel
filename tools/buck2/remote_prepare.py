"""Send preparation to Kiln as two actions, each keyed on what it reads.

    projections   the exporter runs over the manifests project_config.inputs
                  collects.
    build inputs  sync.py sees raw inputs, Rust inventory observations and
                  the names of files it can only probe.

A commit that changes none of an action's inputs takes its result from the
action cache. preparation/action.py refuses a run in which sync.py read a file
that was sent by name only.
"""

from fnmatch import fnmatch
import hashlib
import io
import json
import os
import platform
from pathlib import Path, PurePosixPath
import shutil
import stat
import subprocess
import sys
import tarfile
import tomllib

import bootstrap_client as bootstrap
import bootstrap_config_exporter
import generated
import project_config
import rust_environment
from test_inputs import DOC_REGISTRY

ROOT = bootstrap.ROOT
HERE = Path(__file__).resolve().parent
PACKAGE = '//tools/buck2/preparation'
PROJECTIONS = PACKAGE + ':projections'
BUILD_INPUTS = PACKAGE + ':build-inputs'
RUST = HERE / 'toolchains/rust-files'
CARGO_FILES = ('Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'rust-toolchain', 'deny.toml')


def normalized(entry):
    entry.mtime = entry.uid = entry.gid = 0
    entry.uname = entry.gname = ''
    return entry


def archive(path, files):
    path.parent.mkdir(exist_ok=True)
    with tarfile.open(path, 'w', dereference=True) as bundle:
        for name, source in sorted(files.items()):
            if isinstance(source, bytes):
                entry = tarfile.TarInfo(name)
                entry.size = len(source)
                bundle.addfile(entry, fileobj=io.BytesIO(source))
            else:
                bundle.add(source, arcname=name, recursive=False, filter=normalized)


def reads_contents(name):
    """Whether sync.py reads this file's contents: Cargo's manifests, locks and
    configuration, the Rust sources it inspects, the compiler source lists, the
    config manifests, the third-party fixups and notices, and the tools' own
    code, pins and measurements. It only tests whether any other file exists."""
    path = PurePosixPath(name)
    return (name in (DOC_REGISTRY, 'core/langarena/rust/crates.tsv',
                     'core/langarena/rust-matched/sources.tsv', 'bench/wire/control.json',
                     'bench/core-std/control.json')
            or path.name in CARGO_FILES or path.suffix in ('.rs', '.hcfg')
            or name.startswith(('.cargo/', 'third-party/'))
            or name.startswith('tools/') and path.suffix in ('.py', '.json', '.lock', '.bzl')
            or '/' not in name and fnmatch(name, 'NOTICES*.md'))


def inventory_source(data):
    """A small source with exactly the same inventory facts, or None for raw bytes.

    Only the inventory scans these files. Cargo discovers targets by name.
    Keep the worker's ordinary scanner as the authority, including when that
    scanner changes. Macro literals can overlap other matches, so keep those
    files intact, as well as inputs whose decoding depends on the caller.
    """
    try:
        facts = generated.scan(generated.decode(data))
    except UnicodeDecodeError:
        return None
    if facts.prefixes:
        return None
    lines = [f'include!("{name}");' for name in facts.includes]
    lines.extend(f'#[path = "{name}"]' for name in facts.modules)
    if facts.guard:
        lines.append('install!();')
    if facts.doctests:
        lines.append('/// ```')
    source = '\n'.join(lines)
    if generated.scan(source) != facts:
        return None
    return source.encode(), facts.signature()


def project_sources(sources):
    """Narrow only the sync archive. Never project the exporter or a raw input."""
    import apple_records

    observations = {}
    for name, path in sources.items():
        if not name.startswith('crates/') or not name.endswith('.rs') or name == apple_records.RUST:
            continue
        data = path.read_bytes()
        projected = inventory_source(data)
        if projected is not None:
            source, signature = projected
            sources[name] = source
            observations[name] = generated.digest(source), signature, generated.digest(data)
    return observations


def sync_sources():
    """The files sync.py reads, and the names of every other file."""
    from check_file_lengths import git_paths

    paths = {name for name in git_paths(ROOT, 'ls-files', '-z', '--cached', '--others', '--exclude-standard')
             if (path := ROOT / name).is_file() and not path.is_symlink()}
    contents = {name for name in paths if reads_contents(name)}
    return {name: ROOT / name for name in contents}, sorted(paths - contents)


def registry_files(env, packages):
    registry = rust_environment.cargo_home(ROOT, env) / 'registry'
    index_roots = sorted((registry / 'index').glob('index.crates.io-*'))
    for index in index_roots:
        files = {f'index/{index.name}/config.json': index / 'config.json'}
        for package in packages:
            name = package['name']
            prefix = name[:2] + '/' + name[2:4] if len(name) >= 4 else (
                f'3/{name[0]}' if len(name) == 3 else str(len(name)))
            metadata = f'index/{index.name}/.cache/{prefix}/{name}'
            crate = f'cache/{index.name}/{name}-{package["version"]}.crate'
            files[metadata] = registry / metadata
            files[crate] = registry / crate
        if all(path.is_file() for path in files.values()):
            return {'registry/' + name: path for name, path in files.items()}
    raise ValueError('missing locked Cargo registry inputs. Run `cargo fetch --locked`.')


def rust_files():
    return {path.relative_to(RUST).as_posix(): path for path in [
        RUST / 'bin/rustc',
        *RUST.glob('lib/*.so*'),
        *(RUST / 'lib/rustlib/x86_64-unknown-linux-gnu').rglob('*'),
    ] if path.is_file()}


def tool_input(path):
    path = Path(path)
    try:
        target = os.readlink(path) if path.is_symlink() else None
        mode = stat.S_IMODE(path.stat().st_mode)
    except FileNotFoundError:
        return None
    return target, mode, project_config.file_digest(path)


def projection_identity(exporter, local_execution):
    """Bind the projection stamp to the verified artifact, actions, manifests and worker."""
    binary, pin = exporter
    digest = project_config.file_digest
    code = [*HERE.glob('preparation/*'), HERE / 'project_config.py', HERE / 'remote_prepare.py',
            HERE / 'bootstrap_config_exporter.py', HERE / 'pool_execution.bzl', ROOT / 'tools/lib/hcfg.py',
            ROOT / '.buckconfig', ROOT / '.buckconfig.local']
    return hashlib.sha256(json.dumps({
        'execution': 'local' if local_execution else 'remote',
        'host': (sys.platform, platform.machine(), sys.version),
        'buck2': bootstrap.PIN['executable_sha256'],
        'exporter': (pin, tool_input(binary)),
        'code': {os.path.relpath(path, ROOT): digest(path) for path in code if path.is_file()},
        'manifests': sorted(project_config.inputs(ROOT)),
    }, sort_keys=True).encode()).hexdigest()


def write_projections(scratch, exporter):
    binary, pin = exporter
    target = scratch / 'exporter'
    shutil.copyfile(bootstrap_config_exporter.checked(binary, pin['sha256']), target)
    target.chmod(0o755)
    bootstrap_config_exporter.checked(target, pin['sha256'])
    request = {'exporter': pin, 'manifests': project_config.inputs(ROOT)}
    (scratch / 'projections.json').write_text(json.dumps(request, sort_keys=True))


def write_sync(scratch, env, lock, arguments):
    import supply_chain

    if not (HERE / 'bin/reindeer').is_file():
        raise ValueError('Reindeer is missing. Run `python3 tools/buck2/prepare.py`.')
    sources, names = sync_sources()
    observations = project_sources(sources)
    archive(scratch / 'sync/source.tar', sources)
    archive(scratch / 'sync/registry.tar', registry_files(
        env, [package for package in tomllib.loads(lock)['package'] if 'source' in package]))
    tools = scratch / 'sync/bin'
    tools.mkdir()
    shutil.copy2(HERE / 'bin/reindeer', tools / 'reindeer')
    shutil.copy2(supply_chain.install(ROOT, bootstrap.PINS['cargo-deny']), tools)
    # The action starts from no build inputs, so it generates every part and
    # its result depends on the tree alone, not on this checkout's stale parts.
    (scratch / 'sync/request.json').write_text(json.dumps(
        {'arguments': [argument for argument in arguments if argument != '--if-stale'], 'names': names},
        sort_keys=True))
    return observations


def install_sync(root, output, observations):
    """Bind the RE result to the actual checkout before publishing its stamp."""
    import apple_records

    parts = generated.load(output)
    if parts.keys() != generated.PARTS.keys():
        raise ValueError('missing or corrupt RE inventory stamp')
    for part, entry in parts.items():
        reads = entry['reads']
        if generated.PROJECTION_INPUT in reads['files']:
            local = project_config.hcfg.default_projection_path(root)
            reads['files'][str(local)] = reads['files'].pop(generated.PROJECTION_INPUT)
        if not reads['sources'].keys() <= reads['files'].keys():
            raise ValueError(f'RE inventory contains an unbound source observation: {part}')
        for name in reads['files'].keys() & observations.keys():
            sent, signature, original = observations[name]
            # A raw read (even in addition to a scan) has no source signature.
            if reads['files'][name] != sent or reads['sources'].get(name) != signature:
                raise ValueError(f'RE inventory read unexpected Rust contents: {name}')
            reads['files'][name] = original
    expected = {name: checksum for entry in parts.values() for name, checksum in entry['outputs'].items()}
    for name in (apple_records.RUST, apple_records.STARLARK):
        expected[name] = parts['first-party']['reads']['files'][name]
    files = {name: (output / name).read_bytes()
             for name in (*generated.BUILD_INPUTS, apple_records.RUST, apple_records.STARLARK)}
    if {name: generated.digest(data) for name, data in files.items()} != expected:
        raise ValueError('corrupt RE inventory outputs')
    for name, data in files.items():
        generated.write(root / name, data)
    # Re-read local bytes even on a cache hit. Changes since archiving still
    # have to pass the ordinary source, raw, glob, probe and output checks.
    stale, _ = generated.validate(root, parts)
    if stale:
        raise ValueError('build inputs changed during RE generation. Run `python3 tools/buck2/prepare.py`.')
    generated.save(root, parts)


def run(executable, env, exporter, *, destination=None, sync=None):
    """Write the config projections to `destination` and, given sync.py's
    arguments, regenerate the build inputs."""
    # The checkout preparation lock owns this directory. Its stable path
    # keeps action keys independent of the checkout and invocation.
    scratch = HERE / 'preparation/.request'
    if scratch.exists():
        shutil.rmtree(scratch)
    scratch.mkdir()
    try:
        write_projections(scratch, exporter)
        if sync is not None:
            lock = (ROOT / 'Cargo.lock').read_text()
            shutil.copy2(env['CARGO'], scratch / 'cargo')
            archive(scratch / 'rust.tar', rust_files())
            observations = write_sync(scratch, env, lock, sync)
        target = PROJECTIONS if sync is None else BUILD_INPUTS
        outputs = json.loads(subprocess.check_output([
            executable, 'build', '--remote-only', '--show-json-output',
            '-c', f'build.execution_platforms=root{PACKAGE}:executor',
            '-c', f'parser.target_platform_detector_spec=target:root//...->root{PACKAGE}:target',
            '-c', f'hirsel.preparation_request={scratch.name}', PROJECTIONS, target,
        ], cwd=ROOT))
        if destination is not None:
            generated.write(destination, (ROOT / outputs['root' + PROJECTIONS]).read_bytes())
        if sync is not None:
            install_sync(ROOT, ROOT / outputs['root' + BUILD_INPUTS], observations)
    finally:
        shutil.rmtree(scratch)
