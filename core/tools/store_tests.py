"""Package inputs for the Python Fleet, Lean and VOPR consumers."""
import hashlib
import json
import os
import sys
from pathlib import Path
import shutil
import tempfile
import threading

try:
    from tools.lib import hdata
except ModuleNotFoundError:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
    from tools.lib import hdata

from case_progress import run_case


TOOLCHAIN_PACKAGES = {'store', 'doc', 'runner', 'lease_directory', 'replay', 'platform', 'search', 'mcp', 'cli'}


def _decode_vendored(path, expected_hex):
    data = path.read_bytes()
    domain = b'hirsel.library-root.v1'
    h = hashlib.sha256()
    h.update(len(domain).to_bytes(8, 'little'))
    h.update(domain)
    h.update(len(data).to_bytes(8, 'little'))
    h.update(data)
    if h.hexdigest() != expected_hex:
        raise ValueError(f'{path}: vendored copy does not match sha256:{expected_hex}')
    at = 0
    n = len(data)

    def read_num():
        nonlocal at
        val = 0
        shift = 0
        while True:
            b = data[at]
            at += 1
            val |= (b & 0x7f) << shift
            if (b & 0x80) == 0:
                return val
            shift += 7

    def read_frame():
        nonlocal at
        length = read_num()
        out = data[at:at + length]
        at += length
        return out

    def read_text():
        return read_frame().decode('utf-8')

    def read_module():
        return [read_text() for _ in range(read_num())]

    if (version := read_num()) != 7:
        raise ValueError(f'{path}: unknown version {version}; publisher must repack')
    _min = (read_num(), read_num(), read_num())
    name = read_text()
    major = read_num()
    _minor = read_num()
    _patch = read_num()
    _pre = read_text()
    _charge = read_text()
    comptime = {name: read_num() for name in ('steps', 'bytes', 'activations', 'package_steps')}
    deps = []
    for _ in range(read_num()):
        _alias = read_text()
        dep_name = read_text()
        dep_major = read_num()
        kind = read_num()
        dep_root = None
        if kind == 1:
            dep_root = 'sha256:' + data[at:at + 32].hex()
            at += 32
        elif kind == 2:
            dep_root = 'sha256:' + data[at:at + 32].hex()
            at += 32
            _ = (read_num(), read_num())
        deps.append((dep_name, dep_major, dep_root))
    files = []
    for _ in range(read_num()):
        rel = read_text()
        mod = read_module()
        body = read_frame()
        files.append((rel, mod, body))
    assert at <= n
    return name, major, comptime, deps, files


def vendored_sources_root():
    """Writable, Buck2-free directory holding decoded core/vendor corpora, one subdirectory per digest."""
    override = os.environ.get('HIRSEL_VENDOR_CACHE')
    return Path(override) if override else Path(tempfile.gettempdir()) / 'hirsel-vendor-sources'


def _vendored_corpus(root, hex_digest):
    blob = root / 'core/vendor' / hex_digest[:2] / hex_digest[2:]
    name, major, comptime, deps, files = _decode_vendored(blob, hex_digest)
    dest_root = vendored_sources_root() / hex_digest
    sources = []
    for rel, mod, body in files:
        dest = dest_root / rel
        if not dest.is_file() or dest.read_bytes() != body:
            dest.parent.mkdir(parents=True, exist_ok=True)
            tmp = dest.with_suffix(dest.suffix + f'.{os.getpid()}.{threading.get_ident()}.tmp')
            tmp.write_bytes(body)
            os.replace(tmp, dest)
        sources.append({'file': str(dest), 'modules': mod, 'signatures': False})
    package = {
        'package': {'name': name, 'version': str(major)},
        'comptime': comptime,
        'dependencies': [{'name': 'core', 'version': '1'}] +
                        [{'name': dep_name, 'version': str(dep_major)}
                         for dep_name, dep_major, _ in deps],
        'sources': sources,
        'toolchain': False,
    }
    return package, [dep_root for _, _, dep_root in deps]


def inputs(root, tests=False, package='store', with_tests=(), compiler=None):
    packages = []
    for name in ('core', 'std'):
        packages.append({
            'package': {'name': name, 'version': '1'},
            'comptime': {} if name == 'core' else hdata.package(root / 'core/std', compiler)['comptime'],
            'dependencies': [] if name == 'core' else [{'name': 'core', 'version': '1'}],
            'sources': hdata.library_sources(root / 'core' / name, name == 'core', compiler=compiler)})
    placed = set()
    placed_roots = set()

    def place_vendored(root_ref):
        hex_digest = root_ref.removeprefix('sha256:')
        if hex_digest in placed_roots:
            return
        placed_roots.add(hex_digest)
        package, deps = _vendored_corpus(root, hex_digest)
        for dep_root in deps:
            if dep_root is not None:
                place_vendored(dep_root)
        packages.append(package)

    def place(directory, selected):
        if directory in placed:
            return
        placed.add(directory)
        manifest = hdata.package(directory, compiler)
        with_own_tests = (tests and selected) or manifest['name'] in with_tests
        if with_own_tests:
            manifest['dependencies'].update(manifest['tests']['dependencies'])
        for dep in manifest['dependencies'].values():
            if 'path' in dep:
                place((directory / dep['path']).resolve(), False)
            elif 'root' in dep:
                place_vendored(dep['root'])
        listed = dict(manifest['sources'])
        if with_own_tests:
            listed.update(manifest.get('tests', {}).get('sources', {}))
        dependencies = [{'name': 'core', 'version': '1'}]
        for alias, dep in manifest['dependencies'].items():
            dependency = {'name': dep['package'], 'version': str(dep['major'])}
            if alias != dep['package'].rsplit('/', 1)[-1]:
                raise ValueError(f"{manifest['name']}: --inputs cannot carry alias {alias} for {dep['package']}")
            dependencies.append(dependency)
        packages.append({
            'package': {'name': manifest['name'], 'version': str(manifest['version'].split('.')[0])},
            'comptime': manifest['comptime'],
            'dependencies': dependencies,
            'sources': [{'file': str(directory / file), 'modules': module.split('.'), 'signatures': False}
                        for file, module in listed.items()],
            'toolchain': manifest['name'] in TOOLCHAIN_PACKAGES,
        })

    place((root / 'core/programs' / package).resolve(), True)
    return {'core': {'name': 'core', 'version': '1'}, 'packages': packages}


def runner_inputs(root):
    return inputs(root, tests=True, package='runner', with_tests=('store',))


def split_entry(entry):
    segments = entry.split('/')
    at = next(i for i, segment in enumerate(segments) if '@' in segment)
    name, version = '/'.join(segments[:at + 1]).rsplit('@', 1)
    *modules, function = segments[at + 1:]
    return name, version, modules, function


def fixture_member(work, packages, entry, exports):
    package_name, _, modules, function = split_entry(entry)
    module = '.'.join(modules)
    paths = {p['package']['name']: p['package']['name'].rsplit('/', 1)[-1]
             for p in packages if p['package']['name'] not in ('core', 'std')}
    libraries = work / 'libraries'
    libraries.mkdir(parents=True)
    programs = libraries / 'programs'
    programs.mkdir()
    hdata.workspace(programs, paths.values())
    for package in packages:
        name = package['package']['name']
        sources = package['sources']
        directory = programs / paths[name]
        directory.mkdir()
        source_rows = []
        for row in sources:
            source = Path(row['file'])
            filename = source.name
            if (directory / filename).exists():
                filename = f'{len(source_rows)}-{filename}'
            (directory / filename).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, directory / filename)
            source_rows.append(f'({json.dumps(filename)}, {json.dumps(".".join(row["modules"]))})')
        authority = '[Args, Compiler, Clock, Random, Tasks, Stdin, Stdout, Stderr, Dir, Net, Exec, Foreign, Secret, Cred, Env, Process, Places, Telemetry]'
        dependencies = []
        for dependency in package['dependencies']:
            dep = dependency['name']
            major = dependency['version']
            if dep == 'core':
                continue
            if dep == 'std':
                dependencies.append('("std", Toolchain(package: "std", major: 1, authority: []))')
            else:
                alias = dependency.get('alias', paths[dep])
                dependencies.append(f'("{alias}", Path(package: "{dep}", major: {major}, '
                                    f'path: "../{paths[dep]}", authority: {authority}))')
        fields = ''
        if name == package_name:
            rows = ', '.join(f'("{label}", Export(role: Replay, module: Some("{mod}"), function: "{fn}"))'
                             for label, mod, fn in exports)
            fields = (f'program: Some(Program(module: Some("{module}"), function: Some("{function}"),'
                      f' exports: Some([{rows}]))),')
        tag = package['package']['version']
        minimum = ' min_hirsel: "0.4.4",' if '/' in name else ''
        (directory / 'hirsel.hdata').write_text(
            f'pkg_v1.Package(name: "{name}", version: "{tag}.0.0",{minimum} charge: ChargeV1,\n'
            f'    sources: [{", ".join(source_rows)}],\n'
            f'    dependencies: [{", ".join(dependencies)}],\n'
            f'    {fields}\n)\n')
    return programs / paths[package_name]


def native_fixture(compiler, work, corpus, entry, exports):
    packages = [p for p in corpus['packages'] if p['package']['name'] not in ('core', 'std')]
    member = fixture_member(work, packages, entry, exports)
    run_case(f'{entry}:lock', 'direct', [compiler, 'lock', '.', '--offline'], cwd=member.parent, check=True)
    return member.relative_to(work.parent)
