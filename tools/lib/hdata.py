"""Read checked Hirsel config projections or invoke an explicitly supplied tool."""

from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import platform
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
PROJECT = 'python3 tools/lib/hdata.py'


class ProjectionUnavailable(ValueError):
    pass


def default_projection_path(root=ROOT):
    checkout = hashlib.sha256(os.fsencode(Path(root).resolve())).hexdigest()[:16]
    if cache_dir := os.environ.get('HIRSEL_CACHE_DIR'):
        base = Path(cache_dir)
        if not base.is_absolute():
            raise ValueError('HIRSEL_CACHE_DIR must be absolute')
    elif (xdg := Path(os.environ.get('XDG_CACHE_HOME', ''))).is_absolute():
        base = xdg / 'hirsel'
    else:
        base = Path.home() / '.cache/hirsel'
    return base / 'config-projections' / f'{checkout}.json'


def projection_path(root=ROOT):
    override = os.environ.get('HIRSEL_CONFIG_PROJECTIONS')
    return Path(override) if override else default_projection_path(root)


def projection_key(root, data):
    return f'{root}/{hashlib.sha256(data).hexdigest()}'


@lru_cache(maxsize=1)
def load_records(path, identity):
    return json.loads(path.read_bytes())


def validate(path, root, data):
    if data['version'] != 1 or (root != '--auto' and data['root'] != root):
        raise ValueError(f'{path}: expected version 1 {root}')
    return data


def lookup(projections, root, source):
    try:
        stat = projections.stat()
        records = load_records(projections, (stat.st_ino, stat.st_size, stat.st_mtime_ns))
        record = records.get(projection_key(root, source))
        if record is None and root != '--auto':
            record = records.get(projection_key('--auto', source))
    except (OSError, ValueError, AttributeError) as error:
        raise ProjectionUnavailable(
            f'{projections}: cannot read config projections. Run `{PROJECT}`.') from error
    if record is None:
        raise ProjectionUnavailable(
            f'{projections}: stale config projections. Run `{PROJECT}`.')
    return record


@lru_cache(maxsize=1)
def native_exporter():
    if str(ROOT) not in sys.path:
        sys.path.insert(0, str(ROOT))
    from tools.compiler_cycle.cache import stage_config_export

    return stage_config_export()


def refresh(projections):
    exporter = native_exporter()
    from tools.lib.atomic import atomic_write_bytes
    print(f'hdata: regenerating {projections} with the native config exporter', file=sys.stderr, flush=True)
    files = subprocess.check_output(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', '*.hdata'], cwd=ROOT)
    records = {}
    for rel in filter(None, files.split(b'\0')):
        path = ROOT / os.fsdecode(rel)
        if path.is_symlink() or not path.is_file():
            continue
        data = path.read_bytes()
        key = projection_key('--auto', data)
        if key in records:
            continue
        proc = subprocess.run([exporter, '--auto', '/dev/stdin'], input=data, capture_output=True, env={})
        records[key] = dict(status=proc.returncode, stdout=proc.stdout.decode(), stderr=proc.stderr.decode())
    atomic_write_bytes(projections, (json.dumps(records, sort_keys=True) + '\n').encode(), mode=0o444)


def projected(path, root='--auto', *, projections=None, input_bytes=None):
    """Read the projection of the exact input bytes. When this checkout's own projections
    file is missing or lacks those bytes, regenerate it once with the native exporter.
    CI and an explicit projections file are read as given."""
    if projections is None:
        projections = projection_path()
    source = Path(path).read_bytes() if input_bytes is None else input_bytes
    try:
        record = lookup(projections, root, source)
    except ProjectionUnavailable as error:
        own = projections == default_projection_path()
        if not own or any(os.environ.get(key) for key in ('CI', 'HIRSEL_CONFIG_PROJECTIONS')):
            raise
        try:
            if input_bytes is None and not Path(path).resolve().is_relative_to(ROOT):
                command = [native_exporter(), root, '/dev/stdin']
                return validate(path, root, json.loads(subprocess.check_output(command, input=source)))
            refresh(projections)
        except Exception as failure:
            raise ProjectionUnavailable(f'{error} Regeneration failed: {failure}') from failure
        record = lookup(projections, root, source)
    if record['status']:
        raise ValueError(f'{path}: config export failed: {record["stderr"].strip()}')
    return validate(path, root, json.loads(record['stdout']))


def project(path, root='--auto', compiler=None, *, input_bytes=None):
    cwd = None
    if exporter := os.environ.get('HIRSEL_CONFIG_EXPORTER'):
        source = Path(path)
        if str(source) != '/dev/stdin':
            source = source.resolve()
            cwd, source = source.parent, source.name
        command = [Path(exporter).resolve(), root, source]
    elif compiler:
        source = Path(path)
        cwd = source.parent
        if os.path.dirname(compiler):
            compiler = Path(compiler).absolute()
        command = [compiler, 'config', 'export', f'./{source.name}', '--json']
    else:
        return projected(path, root, input_bytes=input_bytes)
    data = json.loads(subprocess.check_output(command, input=input_bytes, cwd=cwd))
    if not exporter and compiler and data.get('v') == 2 and 'result' in data:
        data = data['result']
    return validate(path, root, data)


def read(path, root, compiler=None):
    return project(path, root, compiler)['value']


def option(value):
    return value['fields'][0] if value['case'] == 'Some' else None


def host_target(hosts):
    name = f'{platform.system()}-{platform.machine()}'
    for target, host in hosts.items():
        if host['platform'] == name:
            return target
    raise SystemExit(f'no published Hirsel host for {name}')


def product(path, compiler=None):
    return product_fields(read(path, 'product_v1.Product', compiler))


def product_fields(data):
    for field in ('hosts', 'runtime_targets', 'runtime_slots', 'helpers'):
        data[field] = dict(data[field])
    data['programs'] = option(data['programs'])
    for group, field in [('runtime_targets', 'slots'), ('helpers', 'package'),
                         ('helpers', 'source_workspace'), ('helpers', 'source_package'),
                         ('helpers', 'root_limit')]:
        for row in data[group].values():
            value = option(row.pop(field))
            if value is not None:
                row[field] = value
    return data


def workspace(directory, members):
    (directory / 'hirsel.hdata').write_text(
        'pkg_v1.Workspace(members: ' + json.dumps(list(members), ensure_ascii=False) + ')\n')


def path_closure(roots, siblings, compiler=None, *, include_tests=False):
    """Map workspace member names to source directories: `roots` plus every package their
    `Path` dependencies reach. A dependency path resolves against its dependent's member name,
    and a member that is not a root is read from `siblings / name`."""
    sources = {name: Path(source) for name, source in roots.items()}
    pending = list(sources)
    while pending:
        member = pending.pop()
        manifest = read(sources[member] / 'hirsel.hdata', 'pkg_v1.Package', compiler)
        dependencies = list(manifest['dependencies'])
        if include_tests:
            tests = option(manifest['tests']) or {}
            if tests.get('dependencies'):
                dependencies.extend(option(tests['dependencies']) or [])
        for _, dep in dependencies:
            if dep['case'] != 'Path':
                continue
            name = os.path.normpath(os.path.join(member, dep['fields']['path']))
            if name not in sources:
                sources[name] = Path(siblings) / name
                pending.append(name)
    return sources


@lru_cache(maxsize=4)
def std_sources(path, identity, compiler):
    return sorted(read(path, 'pkg_v1.Package', compiler)['sources'])


def library_sources(directory, signatures, *, compiler=None):
    """The sources of an installed library, in package path order."""
    directory = Path(directory)
    if directory.name == 'std':
        path = directory / 'hirsel.hdata'
        stat = path.stat()
        inventory = std_sources(path, (stat.st_ino, stat.st_mtime_ns, stat.st_size), compiler)
        return [dict(file=str((directory / file).absolute()), package_path=file,
                     modules=module.split('.'), signatures=signatures)
                for file, module in inventory]
    return [dict(file=str(file.resolve()), modules=list(relative.with_suffix('').parts),
                 signatures=signatures)
            for file in sorted(directory.rglob('*.hirsel'))
            if (relative := file.relative_to(directory)).parts[0] != 'tests']


def package(directory, compiler=None):
    """Index the checked fields used when assembling compiler inputs."""
    return package_fields(read(directory / 'hirsel.hdata', 'pkg_v1.Package', compiler))


def package_fields(data):
    data['sources'] = dict(data['sources'])
    # Config JSON quotes u64 for precision; compiler inputs use JSON integers.
    data['comptime'] = {field: int(value) for field, value in (option(data['comptime']) or {}).items()}
    data['dependencies'] = {alias: dep['fields'] for alias, dep in data['dependencies']}
    tests = option(data['tests']) or {}
    tests['sources'] = dict(tests.get('sources', []))
    test_deps = tests.get('dependencies')
    tests['dependencies'] = {alias: dep['fields'] for alias, dep in (option(test_deps) if test_deps else None) or []}
    data['tests'] = tests
    data['program'] = {key: option(value) for key, value in (option(data['program']) or {}).items()}
    return data


def main():
    destination = projection_path()
    refresh(destination)
    print(destination)


if __name__ == '__main__':
    main()
