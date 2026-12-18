"""Pack toolchain packages and build the installed host helpers."""

import argparse
import fnmatch
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile

import hcfg

DIRECT_HELPER_MODE = 0o555
_HEX64 = re.compile(r'^[0-9a-f]{64}$')
_DARWIN_TARGET = 'aarch64-apple-darwin'
_DIRECT_HELPERS = ('dev-control',)
_VERIFIED_DARWIN_DIRECT_HELPERS = frozenset({'dev-control'})


def place(compiler, source, destination, libraries=None, closed_example=None, left_out=None):
    """Stage `source` at `destination` as its installed manifest. A driver's
    `closed_example` binds its Open client for the staging check only: it is
    no binding of the staged manifest, and its source `left_out` of `source`
    is no file of the staged package."""
    package = hcfg.read(source / 'hirsel.hcfg', 'pkg_v1.Package', compiler)
    ignore = None
    if left_out is not None:
        ignore = lambda directory, names: [
            name for name in names if (Path(directory) / name).resolve() == left_out.resolve()]
    shutil.copytree(source, destination, dirs_exist_ok=True, ignore=ignore)
    manifest = destination / 'hirsel.hcfg'
    stage = [compiler, '--stage-toolchain-package', destination]
    if libraries is not None:
        stage.append(libraries)
    if closed_example is not None:
        stage += ['--closed-example', closed_example]
    edited = subprocess.check_output(stage)
    # A Buck action's staged source files can have read-only permissions.
    with tempfile.NamedTemporaryFile(dir=destination, delete=False) as output:
        output.write(edited)
    Path(output.name).replace(manifest)
    return package['name'], package['version'].split('.')[0]


def stage_helper(compiler, sources, work, package, members, source_package):
    if source_package is not None:
        staged = work / source_package
        shutil.copytree(sources.parent / source_package, staged)
        manifest = hcfg.package(staged, compiler)
        bound, major = manifest['name'], manifest['version'].split('.')[0]
        # A source package that declares its program grants or root limit is
        # their one authority; its product row leaves them out.
        build = hcfg.option(manifest['build']) or {}
        own = {'grants': bool(manifest['program'].get('grants')),
               'root_limit': hcfg.option(build.get('root_limit', {'case': 'None'})) is not None}
        libraries = []
    elif members is None:
        staged = work / package
        bound, major = place(compiler, sources / package, staged)
        libraries, own = [], {}
    else:
        root = work / 'source-workspaces' / package
        workspace = root / 'programs'
        for member in members:
            shutil.copytree(sources / member, workspace / member,
                            ignore=shutil.ignore_patterns('hirsel.lock', 'corpus'))
        hcfg.workspace(workspace, members)
        for library in ('core', 'std'):
            (root / library).symlink_to((sources.parent / library).resolve(strict=True), target_is_directory=True)
        staged = workspace / package
        manifest = hcfg.package(staged, compiler)
        bound, major = manifest['name'], manifest['version'].split('.')[0]
        libraries, own = ['--libraries', root], {}
    return staged, f'{bound}@{major}', libraries, own


def helper_args(grants, values):
    args = []
    network = []
    for grant in grants:
        kind, fields = grant['case'], grant['fields']
        if kind == 'Net':
            rule = fields[0]
            case, body = rule['case'], rule['fields']
            if case.startswith('Unix'):
                network.append(f"{case} {body['label']} {body['path'].format_map(values)}")
            elif case in ('Resolve', 'Tls'):
                network.append(f'{case} {body[0]}')
            else:
                public = ' public' if case == 'Connect' and hcfg.option(body['public_only']) else ''
                network.append(f"{case} {body['cidr']} {body['first_port']}-{body['last_port']}{public}")
        elif kind == 'Env':
            args.extend(['--grant', 'Env=' + ','.join(fields[0])])
        elif kind == 'Secret':
            binding = fields['source']
            source = {'Environment': 'env', 'File': 'file', 'Sealed': 'sealed'}[binding['case']]
            args.extend(['--grant', f"Secret:{fields['parameter']}={source}:{binding['fields'][0]} {fields['policy']}"])
        elif kind == 'Cred':
            args.extend(['--grant', f"Cred:{fields['parameter']}={fields['source']} {fields['policy']}"])
        elif kind == 'Dir':
            args.extend(['--dir', fields[0].format_map(values)])
        elif kind == 'ReadOnlyDir':
            args.extend(['--grant', 'ReadOnlyDir=' + fields[0].format_map(values)])
        elif not fields:
            args.extend(['--grant', kind])
        else:
            raise ValueError(f'unsupported installed helper grant {kind}')
    if network:
        args.extend(['--grant', 'Net=' + ';'.join(network)])
    return args


def closed_examples(sources, names, compiler=None):
    """Each driver's closed example client among `names`: a package with an Open
    dependency keeps it at sources/<name>/fixtures/example_client, as
    tools/buck2/distribution_gates.py builds it."""
    return {name: sources / name / 'fixtures/example_client' for name in names
            if any(dependency['case'] == 'Open' for _, dependency in hcfg.read(
                sources / name / 'hirsel.hcfg', 'pkg_v1.Package', compiler)['dependencies'])}


def pack(compiler, sources, output, work, names, installed=(), closed_examples=None):
    """Pack each package sources/<name>, in order, as output/<name>-<major>.hpkg.
    A package binds the toolchain packages packed before it and the archives
    in `installed`, which must hold its whole toolchain dependency closure.
    `closed_examples` maps a driver's name to its author's closed example
    client, which its stage and pack checks bind and nothing ships."""
    output.mkdir(parents=True, exist_ok=True)
    work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work, prefix='prefix-') as directory:
        prefix = Path(directory)
        subprocess.run([compiler, 'std-product', '--install', prefix],
                       stdout=subprocess.DEVNULL, check=True)
        for archive in installed:
            shutil.copyfile(archive, prefix / 'core-packages' / archive.name)
        pack_into(prefix, sources, output, work, names, closed_examples)


def pack_into(prefix, sources, output, work, names, closed_examples=None):
    """Pack in dependency order with the compiler registered in prefix."""
    closed_examples = closed_examples or {}
    unknown = sorted(set(closed_examples) - set(names))
    if unknown:
        raise ValueError(f'closed examples for packages not packed here: {unknown}')
    compiler = prefix / 'hirsel'
    libraries = work / 'libraries'
    (libraries / 'programs').mkdir(parents=True)
    for library in ('core', 'std'):
        (libraries / library).symlink_to((sources.parent / library).resolve(), target_is_directory=True)
    for name in names:
        staged = work / name
        (libraries / 'programs' / name).symlink_to(staged.resolve(), target_is_directory=True)
        example, left_out = None, closed_examples.get(name)
        if left_out is not None:
            # Outside the staged package and any workspace, so nothing resolves it but the checks.
            example = work / 'closed-examples' / name
            shutil.copytree(left_out, example)
        bound, major = place(compiler, sources / name, staged, libraries, example, left_out)
        archive = output / f"{bound}-{major}.hpkg"
        subprocess.run([compiler, 'pack', staged, '--libraries', libraries, '--package-store', work / 'packages',
                        *(['--closed-example', example] if example else []),
                        '--output', archive], stdout=subprocess.DEVNULL, check=True)
        installed = prefix / 'core-packages' / archive.name
        if archive != installed:
            shutil.copyfile(archive, installed)


def store_tool_root(product):
    root = int(product['build']['store_tool']['root_bytes'])
    if root < 288:
        raise ValueError(f'build.store_tool.root_bytes: {root} bytes supplied, root startup needs 288 bytes')
    return root


class Helpers:
    """Build the host programs product.hcfg names with the installation at `root`."""

    def __init__(self, product, root, source, work, target=None):
        cwd, fd = ('.', '/dev/fd') if platform.system() == 'Darwin' else ('/proc/self/cwd', '/proc/self/fd')
        self.product = hcfg.product(product, root / 'hirsel')
        self.store_root = store_tool_root(self.product)
        self.values = dict(self.product['sockets'], cwd=cwd, fd=fd)
        self.root, self.source, self.work = root, source, work
        self.target = target
        self.staged = {}

    def build(self, name, image):
        helper = self.product['helpers'][name]
        package_name = helper.get('package', self.source.name)
        members = helper.get('source_workspace')
        source_package = helper.get('source_package')
        key = package_name, tuple(members or ()), source_package
        if key not in self.staged:
            self.staged[key] = stage_helper(self.root / 'hirsel', self.source.parent, self.work,
                                            package_name, members, source_package)
        staged, identity, libraries, own = self.staged[key]
        restated = [field for field in ('grants', 'root_limit') if own.get(field) and helper.get(field)]
        if restated:
            raise ValueError(f'helpers.{name}: {", ".join(restated)} restate what its source package declares')
        installs = installed_dirs(hcfg.package(staged, self.root / 'hirsel'))
        grants = helper_args(helper['grants'], self.values)
        default_limit = (self.store_root
                         if name in ('store_tool', 'store_seal', 'store_open', 'store_desk',
                                     'bucket_tool', 'bucket_open')
                         else 1 << 30)
        limit = helper.get('root_limit', default_limit)
        settings = [] if own.get('root_limit') else ['--set', f'build.root_limit={limit}']
        # Installed helpers ship the executable and its detached DWARF.
        subprocess.run([self.root / 'hirsel', 'build', staged, '--entry', f"{identity}/{helper['entry']}",
                        '--no-debug-bundle',
                        *(['--target', self.target] if self.target else []),
                        *(['--frozen'] if source_package is not None else []),
                        *libraries, *grants, *settings, '-o', image],
                       stdout=subprocess.DEVNULL, check=True)
        for directory in installs:
            install_library(self.source.parent.parent, directory, Path(image).parent, self.root / 'hirsel')
        return installs


def installed_dirs(manifest):
    """The installed directories a helper's own manifest grants
    (docs/spec/launch.md, installed directories)."""
    return [grant['fields'][0] for grant in manifest['program'].get('grants') or []
            if grant['case'] == 'InstalledDir']


HCFG_SCHEMA_FILES = (
    ('edge-policy-schema.hirsel', 'core/programs/runner/edge-policy-schema.hirsel'),
    ('exec_v1.hirsel', 'crates/hirsel-config-schema/schemas/exec_v1.hirsel'),
    ('grants.hirsel', 'crates/hirsel-config-schema/schemas/grants.hirsel'),
    ('host-settings.hirsel', 'core/programs/platform/host-settings.hirsel'),
    ('host_v1.hirsel', 'crates/hirsel-config-schema/schemas/host_v1.hirsel'),
    ('lock-schema.hirsel', 'core/std/lock-schema.hirsel'),
    ('pkg_v1.hirsel', 'crates/hirsel-config-schema/schemas/pkg_v1.hirsel'),
    ('policy-schema.hirsel', 'core/programs/registry_policy/policy-schema.hirsel'),
    ('product_v1.hirsel', 'crates/hirsel-config-schema/schemas/product_v1.hirsel'),
    ('runner_profile_v1.hirsel', 'crates/hirsel-config-schema/schemas/runner_profile_v1.hirsel'),
    ('toolchain_v1.hirsel', 'crates/hirsel-config-schema/schemas/toolchain_v1.hirsel'),
    ('user_v1.hirsel', 'crates/hirsel-config-schema/schemas/user_v1.hirsel'),
    ('workloads_v1.hirsel', 'crates/hirsel-config-schema/schemas/workloads_v1.hirsel'),
)


def _frame_capture(files):
    return b''.join(struct.pack('<I', len(field)) + field
                    for path, data in files for field in (path.encode(), data))


def library_capture(directory, compiler):
    """A toolchain library as an installed helper loads it: hirsel.hcfg, then each
    source in manifest order, each path and its bytes length-framed as
    tools/self-hosting/package_capture.capture frames them."""
    manifest = hcfg.package(directory, compiler)
    files = [('hirsel.hcfg', (directory / 'hirsel.hcfg').read_bytes())]
    files += [(path, (directory / path).read_bytes()) for path in manifest['sources']]
    return manifest, _frame_capture(files)


def install_library(libraries, name, output, compiler):
    """Install directory `name`, a toolchain library `package@major` or
    `hcfg_schemas@1`: its capture and the SHA-256 the helper refuses any other
    capture under."""
    if name == 'hcfg_schemas@1':
        repo = libraries.parent
        files = [(part, (repo / rel).read_bytes()) for part, rel in HCFG_SCHEMA_FILES]
        capture = _frame_capture(files)
        (output / name).mkdir(parents=True, exist_ok=True)
        (output / name / f'{name}.capture').write_bytes(capture)
        digest = hashlib.sha256(capture).hexdigest()
        (output / name / f'{name}.sha256').write_text(digest + '\n')
        sources = output / name / 'src'
        sources.mkdir(parents=True, exist_ok=True)
        for part, data in files:
            dest = sources / part
            if dest.exists():
                dest.unlink()
            dest.write_bytes(data)
            dest.chmod(0o444)
        installed = _frame_capture([(part, (sources / part).read_bytes()) for part, _ in HCFG_SCHEMA_FILES])
        if hashlib.sha256(installed).hexdigest() != digest:
            raise ValueError(f'installed directory {name}: src/ does not match the pinned capture')
        return
    package, _, major = name.partition('@')
    manifest, capture = library_capture(libraries / package, compiler)
    if f"{manifest['name']}@{manifest['version'].split('.')[0]}" != name:
        raise ValueError(f'installed directory {name} names no toolchain library')
    (output / name).mkdir(parents=True, exist_ok=True)
    (output / name / f'{name}.capture').write_bytes(capture)
    digest = hashlib.sha256(capture).hexdigest()
    (output / name / f'{name}.sha256').write_text(digest + '\n')
    sources = output / name / 'src'
    for path in ['hirsel.hcfg', *manifest['sources']]:
        (sources / path).parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(libraries / package / path, sources / path)
    _, installed = library_capture(sources, compiler)
    if hashlib.sha256(installed).hexdigest() != digest:
        raise ValueError(f'installed directory {name}: src/ does not match the pinned capture')


def _installed_src_paths(directory, libraries):
    if directory == 'hcfg_schemas@1':
        return [part for part, _ in HCFG_SCHEMA_FILES]
    return ['hirsel.hcfg', *hcfg.package(libraries / directory.partition('@')[0])['sources']]


def helpers(product, root, source, work, host_image, retain_image):
    build = Helpers(product, root, source, work)
    directory = root / 'libexec/hirsel'
    directory.mkdir(parents=True, exist_ok=True)
    for name, helper in build.product['helpers'].items():
        if name == 'store_retain':
            shutil.copy2(retain_image, directory / name)
        else:
            build.build(name, host_image if helper.get('embedded') else directory / name)


def built(name, digest='0' * 64, installs=(), libraries=Path(__file__).resolve().parents[2] / 'core'):
    """What the build of helper `name` leaves in its directory: the image, the
    detached DWARF `hirsel build -o` writes for an ELF image with no GNU build ID
    (docs/spec/profiling.md), and each directory it `installs` with the library's
    sources under src/. `digest` stands for the image's."""
    return sorted([f'.hirsel-debug/{digest}.debug', name,
                   *(f'{directory}/{directory}.{suffix}' for directory in installs
                     for suffix in ('capture', 'sha256')),
                   *(f'{directory}/src/{path}' for directory in installs
                     for path in _installed_src_paths(directory, libraries))])


def installed(product, digest='0' * 64, sources=Path(__file__).resolve().parents[2] / 'core'):
    """Every path the helpers put under an ELF installation's libexec/hirsel. The
    embedded helper goes into `hirsel`; store_retain is linked, not built. Only a
    source package's own manifest grants installed directories."""
    paths = set()
    for name, helper in product['helpers'].items():
        if name == 'store_retain':
            paths.add(name)
        elif not helper.get('embedded'):
            source_package = helper.get('source_package')
            installs = installed_dirs(hcfg.package(sources / source_package)) if source_package else ()
            paths.update(built(name, digest, installs))
    return sorted(paths)


def helper(product, root, source, work, name, output, target=None, *, install_elf=False):
    output.mkdir(parents=True, exist_ok=True)
    builder = Helpers(product, root, source, work, target=target)
    if install_elf:
        linked = work / 'linked'
        installs = builder.build(name, linked)
        for directory in installs:
            shutil.copytree(linked.parent / directory, output / directory)
        subprocess.run([root / 'hirsel', 'toolchain-install-helper', linked, output / name], check=True)
    else:
        installs = builder.build(name, output / name)
    # notices.py classifies the shipped helpers from `installed` without building them.
    left = sorted(p.relative_to(output).as_posix() for p in output.rglob('*') if not p.is_dir())
    if platform.system() != 'Darwin' and not (
            len(left) == len(expected := built(name, '[0-9a-f]' * 64, installs)) and
            all(fnmatch.fnmatchcase(*pair) for pair in zip(left, expected))):
        raise ValueError(f'toolchain_programs.built does not name what the {name} build left: {left}')

def _check_hex64(label, value):
    if not isinstance(value, str) or not _HEX64.fullmatch(value):
        raise ValueError(f'{label} must be 64 lowercase hex digits')


def _read_pinned_file(path, expected_sha256, label, *, executable=False):
    path = Path(path)
    if path.is_symlink() or not path.is_file():
        raise ValueError(f'{label} missing or symlinked: {path}')
    mode = stat.S_IMODE(path.stat().st_mode)
    if mode & 0o222:
        raise ValueError(f'refusing writable {label}: {path}')
    if executable and not os.access(path, os.X_OK):
        raise ValueError(f'{label} is not executable: {path}')
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected_sha256:
        raise ValueError(f'{label} digest mismatch at {path}, expected {expected_sha256}')
    return data


def _write_atomic(path, data, mode):
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=path.parent, prefix=f'.{path.name}.')
    tmp = Path(tmp_name)
    try:
        os.fchmod(fd, mode)
        with os.fdopen(fd, 'wb') as handle:
            handle.write(data)
            handle.flush()
            os.fsync(handle.fileno())
        tmp.replace(path)
    except BaseException:
        tmp.unlink(missing_ok=True)
        raise


def _record_inventory_member(inventory_path, member, generation_path=None):
    inventory_path = Path(inventory_path)
    if inventory_path.is_symlink():
        raise ValueError(f'inventory path must not be a symlink: {inventory_path}')
    rows = json.loads(inventory_path.read_bytes()) if inventory_path.exists() else []
    if not isinstance(rows, list):
        raise ValueError(f'inventory at {inventory_path} must be a JSON array')
    updated = [row for row in rows if row.get('path') != member['path']]
    updated.append(member)
    updated.sort(key=lambda row: row['path'])
    encoded = json.dumps(updated, separators=(',', ':')).encode('utf-8')
    _write_atomic(inventory_path, encoded, 0o600)
    if generation_path is not None:
        generation_path = Path(generation_path)
        if generation_path.is_symlink() or not generation_path.is_file():
            raise ValueError(f'generation record missing or symlinked: {generation_path}')
        record = json.loads(generation_path.read_bytes())
        record['inventory'] = hashlib.sha256(encoded).hexdigest()
        _write_atomic(generation_path, (json.dumps(record, separators=(',', ':')) + '\n').encode('utf-8'), 0o600)


def stage_direct_helper(name, target, root, output, *, driver, driver_sha256, shell, shell_sha256,
                        descriptor, lld=None, lld_sha256=None, inventory=None, generation=None):
    """Build and stage a Direct empty-shell helper directly from the release toolchain's
    pinned Direct driver and empty shell (or Darwin libSystem.tbd + pinned ld.lld).

    Never reads dev NativeBuildCache or HIRSEL_CACHE_DIR, creates no second cache, and
    requires no Buck rule. Refuses aarch64-apple-darwin for any helper not explicitly
    verified on Darwin.
    """
    if name not in _DIRECT_HELPERS:
        raise ValueError(f'unknown direct helper: {name}')
    if target == _DARWIN_TARGET and name not in _VERIFIED_DARWIN_DIRECT_HELPERS:
        raise ValueError(f'direct helper {name} refuses {target}: not verified on Darwin')
    repo = str(Path(root).resolve())
    if repo not in sys.path:
        sys.path.insert(0, repo)
    from tools.compiler_cycle import darwin_link, dev_control, session

    if target not in dev_control.TARGETS:
        raise ValueError(f'unsupported direct helper target for {name}: {target}')
    _check_hex64('driver_sha256', driver_sha256)
    _check_hex64('shell_sha256', shell_sha256)
    _check_hex64('descriptor', descriptor)
    is_darwin = target == _DARWIN_TARGET
    if is_darwin:
        if lld is None or lld_sha256 is None:
            raise ValueError(f'direct helper {name} for {target} requires lld and lld_sha256')
        _check_hex64('lld_sha256', lld_sha256)
        if descriptor != shell_sha256:
            raise ValueError(f'direct helper {name} for {target} requires descriptor == shell_sha256')
        lld = Path(lld)
        _read_pinned_file(lld, lld_sha256, 'Darwin linker', executable=True)
    elif lld is not None or lld_sha256 is not None:
        raise ValueError(f'direct helper {name} for {target} does not accept lld')
    output = Path(output)
    if output.is_symlink() or output.is_dir():
        raise ValueError(f'direct helper output must be a file path, not symlink or directory: {output}')
    driver = Path(driver)
    _read_pinned_file(driver, driver_sha256, 'Direct driver', executable=True)
    shell_label = 'Darwin libSystem.tbd' if is_darwin else 'empty shell'
    shell_bytes = _read_pinned_file(shell, shell_sha256, shell_label)

    root_path = Path(root)
    resolved = []
    unit_digests = []
    for module, rel in dev_control.DEV_CONTROL_UNITS:
        unit_path = root_path / rel
        if unit_path.is_symlink() or not unit_path.is_file():
            raise ValueError(f'direct helper source missing or symlinked: {unit_path}')
        data = unit_path.read_bytes()
        resolved.append((module, data))
        unit_digests.append((unit_path, hashlib.sha256(data).hexdigest()))

    flags = dev_control.grant_flags(target)
    args = [
        'standalone',
        '--shell', str(len(shell_bytes)),
        '--descriptor', descriptor,
        *flags,
        *(f'{module}:{len(data)}' for module, data in resolved),
    ]
    proc = subprocess.run(
        [*session.isolated_command(driver), *args],
        input=shell_bytes + b''.join(data for _, data in resolved),
        capture_output=True,
    )
    _read_pinned_file(driver, driver_sha256, 'Direct driver (post-layout)', executable=True)
    for unit_path, expected in unit_digests:
        if unit_path.is_symlink() or not unit_path.is_file() or hashlib.sha256(unit_path.read_bytes()).hexdigest() != expected:
            raise ValueError(f'direct helper source changed during layout: {unit_path}')
    if proc.returncode != 0 or proc.stderr or not proc.stdout:
        detail = proc.stderr.decode('utf-8', errors='replace').strip()
        raise ValueError(f'direct helper {name} layout failed ({proc.returncode}): {detail}')
    if is_darwin:
        _read_pinned_file(lld, lld_sha256, 'Darwin linker (pre-link)', executable=True)
        image = darwin_link.link_macho(proc.stdout, shell_bytes, lld, lld_sha256=lld_sha256)
        _read_pinned_file(lld, lld_sha256, 'Darwin linker (post-link)', executable=True)
        darwin_link.verify_macho(image, image_limit=dev_control.IMAGE_LIMIT)
    else:
        image = proc.stdout
        dev_control.verify_elf(image, target)
    digest = hashlib.sha256(image).hexdigest()
    _write_atomic(output, image, DIRECT_HELPER_MODE)
    member = {
        'path': f'libexec/hirsel/{name}',
        'kind': 'file',
        'executable': DIRECT_HELPER_MODE & 0o111,
        'sha256': digest,
    }
    if inventory is not None:
        _record_inventory_member(inventory, member, generation)
    record = {
        'name': name,
        'target': target,
        'path': member['path'],
        'output': str(output),
        'sha256': digest,
        'bytes': len(image),
        'driver_sha256': driver_sha256,
        'shell_sha256': shell_sha256,
        'descriptor': descriptor,
        'grants': list(flags),
        'member': member,
    }
    if is_darwin:
        record['lld_sha256'] = lld_sha256
    return record


def _direct_helper_cli(args):
    parser = argparse.ArgumentParser(prog='toolchain_programs.py direct-helper')
    parser.add_argument('name')
    parser.add_argument('target')
    parser.add_argument('root', type=Path)
    dest = parser.add_mutually_exclusive_group(required=True)
    dest.add_argument('--output', type=Path)
    dest.add_argument('--prefix', type=Path)
    parser.add_argument('--driver', type=Path, required=True)
    parser.add_argument('--driver-sha256', required=True)
    parser.add_argument('--shell', type=Path, required=True)
    parser.add_argument('--shell-sha256', required=True)
    parser.add_argument('--descriptor', required=True)
    parser.add_argument('--lld', type=Path)
    parser.add_argument('--lld-sha256')
    parser.add_argument('--inventory', type=Path)
    parser.add_argument('--generation', type=Path)
    parser.add_argument('--json', action='store_true')
    parsed = parser.parse_args(args)
    if parsed.generation is not None and parsed.inventory is None:
        parser.error('--generation requires --inventory')
    output = parsed.output if parsed.output is not None else parsed.prefix / 'libexec/hirsel' / parsed.name
    try:
        record = stage_direct_helper(
            parsed.name, parsed.target, parsed.root, output,
            driver=parsed.driver, driver_sha256=parsed.driver_sha256,
            shell=parsed.shell, shell_sha256=parsed.shell_sha256,
            descriptor=parsed.descriptor,
            lld=parsed.lld, lld_sha256=parsed.lld_sha256,
            inventory=parsed.inventory, generation=parsed.generation,
        )
    except (OSError, ValueError) as exc:
        sys.exit(f'toolchain_programs.py: {exc}')
    if parsed.json:
        print(json.dumps(record, sort_keys=True))


if __name__ == '__main__':
    command, *args = sys.argv[1:]
    if command == 'pack':
        # pack COMPILER SOURCES OUTPUT WORK NAME... [--closed-example NAME=DIR]... [-- INSTALLED.hpkg...]
        rest = args[4:] + ['--'] * ('--' not in args)
        split = rest.index('--')
        names, examples = [], {}
        positional = iter(rest[:split])
        for arg in positional:
            if arg == '--closed-example':
                name, _, directory = next(positional).partition('=')
                examples[name] = Path(directory)
            else:
                names.append(arg)
        pack(*map(Path, args[:4]), names, [Path(archive) for archive in rest[split + 1:]], examples)
    elif command == 'helpers':
        helpers(*map(Path, args))
    elif command == 'helper':
        install_elf = args[6:7] == ['--install-elf']
        helper(*map(Path, args[:4]), args[4], Path(args[5]), *args[7 if install_elf else 6:], install_elf=install_elf)
    elif command == 'direct-helper':
        _direct_helper_cli(args)
    else:
        sys.exit(f'toolchain_programs.py: unknown command {command}')
