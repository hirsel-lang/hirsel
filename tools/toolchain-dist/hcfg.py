"""Host I/O for the native release product and the toolchain config exporter."""
from functools import lru_cache
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

DIST = Path(__file__).resolve().parent
sys.path.insert(0, str(DIST.parents[1]))
from tools.lib.hcfg import ROOT, host_target, package, product, read  # noqa: E402
from tools.compiler_cycle.cache import find_hirsel_seed  # noqa: E402


def compiler():
    return Path(os.environ.get('HIRSEL_BIN') or find_hirsel_seed()).resolve()


@lru_cache(maxsize=1)
def workspace():
    scratch = tempfile.TemporaryDirectory(prefix='release-product-')
    work = Path(scratch.name)
    packages = ['toolchain-dist/product', 'toolchain-dist/images', 'distribution', 'ci/projection', 'ci/tooling']
    for src in packages:
        shutil.copytree(ROOT / 'tools' / src, work / src)
    (work / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ' + json.dumps(packages) + ')\n')
    subprocess.run([compiler(), 'lock', '.', '--offline'], cwd=work, check=True)
    return scratch


@lru_cache(maxsize=1)
def policy(destination=None):
    work = Path(workspace().name)
    subprocess.run([compiler(), 'build', 'toolchain-dist/product', '--frozen', '--grant', 'Stdin', '--grant', 'Stdout',
                    '--grant', 'Stderr', '--grant', 'ReadOnlyDir=.', '--grant',
                    f'Dir={destination}' if destination else 'ReadOnlyDir=.', '-o', 'policy'],
                   cwd=work, check=True)
    return work / 'policy'


def query(command, *, directory=None, destination=None, **data):
    result = subprocess.run([policy(destination), command], cwd=directory or workspace().name,
                            input=json.dumps(data, ensure_ascii=False).encode(), capture_output=True)
    if result.returncode:
        raise ValueError(result.stderr.decode().strip() or f'{command} exited {result.returncode}')
    return json.loads(result.stdout)


def release_product():
    data = product(DIST / 'product.hcfg', compiler())
    contract = read(ROOT / 'tools/sdk-dist/host-inventory-v1.hcfg', 'product_v1.HostInventoryV1', compiler())
    config = query('model', product=data, contract=contract)
    floors = config.pop('floors')
    for target, host in data['hosts'].items():
        if floor := floors[target]:
            host['linux_floor'] = floor
    return data | config


def libraries(names):
    return {name: [] if name == 'hcfg_schemas@1' else
            list(package(ROOT / 'core' / name.partition('@')[0], compiler())['sources']) for name in names}


def host_inventory(product, target, files, registration, recipe):
    installed = ('libexec/hirsel/hirsel-lsp' in files or 'libexec/hirsel/hirsel-native' in files)
    return query('inventory', target=target, files=files, registration=registration, recipe=recipe,
                 host=product['hosts'][target], slots=product['slots'][target],
                 roles=product['host_payload'], certificates=product['certificate_packages'],
                 libraries=libraries(('std@1', 'hcfg_schemas@1')) if installed else {})


def inventory_at(product, target, prefix):
    files = {path.relative_to(prefix).as_posix(): path.stat().st_mode
             for path in prefix.rglob('*') if path.is_file() and not path.is_symlink()}
    registration = json.loads((prefix / 'hirsel-core-toolchain.json').read_bytes())
    recipe = json.loads((prefix / 'link' / f'{target}.json').read_bytes())
    return host_inventory(product, target, files, registration, recipe)


def installer(hosts, tag, release):
    apple = json.loads((ROOT / 'tools/native-toolchain/apple-targets.json').read_bytes())
    return query('installer', directory=release, hosts=hosts, tag=tag, floor=apple['targets']['macos']['floor'],
                 template=(DIST / 'install.sh.in').read_text())


def manifest(path):
    import tarfile
    with tarfile.open(path, 'r|gz') as archive:
        for member in archive:
            if member.name == './hirsel-build.json' and member.isfile():
                return json.load(archive.extractfile(member))
    raise ValueError(f'{path} has no build manifest')


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('test')
    for op in ('matrix', 'linux-matrix', 'target'):
        sub.add_parser(op)
    for op in ('asset', 'fixture-asset', 'llvm-path', 'llvm-engine', 'profiles', 'assets', 'installer'):
        cmd = sub.add_parser(op)
        if not op.startswith('llvm-'):
            cmd.add_argument('tag')
        if op in ('installer', 'profiles'):
            cmd.add_argument('release', type=Path)
        if op in ('installer', 'assets'):
            group = cmd.add_mutually_exclusive_group()
            group.add_argument('--linux', dest='platform', action='store_const', const='Linux-')
            group.add_argument('--macos', dest='platform', action='store_const', const='Darwin-')
        else:
            cmd.add_argument('target', nargs='?')
    for op in ('export-runtimes', 'compare-runtimes'):
        cmd = sub.add_parser(op)
        cmd.add_argument('target')
        cmd.add_argument('prefix', type=Path)
        cmd.add_argument('archives', type=Path)
    args = parser.parse_args()
    op = args.command
    if op == 'test':
        return subprocess.run([compiler(), 'test', 'toolchain-dist/product', '--all', '--frozen', '--rerun',
                               '--filter', 'local/release_product@1/main/'], cwd=workspace().name).returncode
    data = release_product()
    hosts = data['hosts']
    if op.endswith('-runtimes'):
        if op == 'export-runtimes':
            args.archives.mkdir(parents=True)
        count = query(op, directory=args.prefix, destination=args.archives.resolve(),
                      registration=json.loads((args.prefix / 'hirsel-core-toolchain.json').read_bytes()),
                      target=args.target, slots=data['slots'][args.target])
        if op == 'compare-runtimes':
            print(f'{args.target}: all {count} runtime archives match byte for byte')
    elif op in ('matrix', 'linux-matrix'):
        print(json.dumps(query(op, hosts=hosts)))
    elif op == 'profiles':
        linux = [k for k, row in hosts.items() if row['platform'].startswith('Linux-')]
        if args.target and args.target not in linux:
            parser.error('unknown Linux target')
        records = [manifest(args.release / f'hirsel-{args.tag}-{t}.tar.gz')
                   for t in ([args.target] if args.target else linux)]
        for name in query(op, records=records):
            print(name)
    elif op == 'target':
        print(host_target(hosts))
    elif op in ('installer', 'assets'):
        selected = {k: v for k, v in hosts.items() if v['platform'].startswith(args.platform or '')}
        if op == 'installer':
            print(installer(selected, args.tag, args.release), end='')
        else:
            print(*query(op, hosts=selected, tag=args.tag), sep='\n')
    else:
        print(query(op, hosts=hosts, tag=getattr(args, 'tag', ''), target=args.target or host_target(hosts)))


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
