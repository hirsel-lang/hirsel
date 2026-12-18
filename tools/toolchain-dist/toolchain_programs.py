"""Pack toolchain packages and build the installed host helpers."""

import fnmatch
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile

import hcfg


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


def helpers(product, root, source, work, host_image, retain_image):
    build = Helpers(product, root, source, work)
    directory = root / 'libexec/hirsel'
    directory.mkdir(parents=True, exist_ok=True)
    for name, helper in build.product['helpers'].items():
        if name == 'store_retain':
            shutil.copy2(retain_image, directory / name)
        else:
            build.build(name, host_image if helper.get('embedded') else directory / name)


def built(name, digest='0' * 64):
    """What the build of helper `name` leaves in its directory: the image and the
    detached DWARF `hirsel build -o` writes for an ELF image with no GNU build ID
    (docs/spec/profiling.md). `digest` stands for the image's."""
    return [f'.hirsel-debug/{digest}.debug', name]


def installed(product, digest='0' * 64):
    """Every path the helpers put under an ELF installation's libexec/hirsel. The
    embedded helper goes into `hirsel`; store_retain is linked, not built."""
    paths = []
    for name, helper in product['helpers'].items():
        if name == 'store_retain':
            paths.append(name)
        elif not helper.get('embedded'):
            paths += built(name, digest)
    return paths


def helper(product, root, source, work, name, output, target=None, *, install_elf=False):
    output.mkdir(parents=True, exist_ok=True)
    builder = Helpers(product, root, source, work, target=target)
    if install_elf:
        linked = work / 'linked'
        builder.build(name, linked)
        subprocess.run([root / 'hirsel', 'toolchain-install-helper', linked, output / name], check=True)
    else:
        builder.build(name, output / name)
    # notices.py classifies the shipped helpers from `installed` without building them.
    left = sorted(p.relative_to(output).as_posix() for p in output.rglob('*') if not p.is_dir())
    if platform.system() != 'Darwin' and not (
            len(left) == 2 and all(fnmatch.fnmatchcase(*pair) for pair in zip(left, built(name, '[0-9a-f]' * 64)))):
        raise ValueError(f'toolchain_programs.built does not name what the {name} build left: {left}')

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
    else:
        sys.exit(f'toolchain_programs.py: unknown command {command}')
