"""Host I/O for the native release product and the toolchain config exporter."""
from functools import lru_cache
import json
import os
from pathlib import Path
import platform
import shutil
import subprocess
import sys
import tempfile
from threading import Lock

DIST = Path(__file__).resolve().parent
sys.path.insert(0, str(DIST.parents[1]))
from tools.lib.hdata import ROOT, host_target, package, product, read  # noqa: E402
from tools.lib.hashutil import sha256_file  # noqa: E402
from tools.compiler_cycle.cache import find_hirsel_seed  # noqa: E402


def compiler():
    return Path(os.environ.get('HIRSEL_BIN') or find_hirsel_seed()).resolve()


@lru_cache(maxsize=1)
def workspace():
    scratch = tempfile.TemporaryDirectory(prefix='release-product-')
    work = Path(scratch.name)
    packages = ['toolchain-dist/verification', 'toolchain-dist/product', 'toolchain-dist/images', 'distribution', 'ci/projection', 'ci/tooling']
    for src in packages:
        shutil.copytree(ROOT / 'tools' / src, work / src)
    (work / 'hirsel.hdata').write_text('pkg_v1.Workspace(members: ' + json.dumps(packages) + ')\n')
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


@lru_cache(maxsize=1)
def verifier():
    work = Path(workspace().name)
    subprocess.run([compiler(), 'build', 'toolchain-dist/verification', '--frozen', '--grant', 'Stdin',
                    '--grant', 'Stdout', '--grant', 'Stderr', '-o', 'verify'], cwd=work, check=True)
    return work / 'verify'


_verifier_lock = Lock()


def verify(command, **data):
    with _verifier_lock:
        binary = verifier()
    return ask(binary, command, None, data)


def query(command, *, directory=None, destination=None, **data):
    return ask(policy(destination), command, directory, data)


def ask(binary, command, directory, data):
    result = subprocess.run([binary, command], cwd=directory or binary.parent,
                            input=json.dumps(data, ensure_ascii=False).encode(), capture_output=True)
    if result.returncode:
        raise ValueError(result.stderr.decode().strip() or f'{command} exited {result.returncode}')
    return json.loads(result.stdout)


def check_release_tag(tag):
    return query('check-tag', directory=ROOT, tag=tag)


def distribution_floor(repository, commit):
    git = ['git', '-C', repository]
    names = subprocess.check_output([*git, 'ls-tree', '-r', '-z', '--name-only', commit, '--',
                                     'docs/spec/package-minimum-base', 'compiler/hirsel-read-source/content.hirsel',
                                     'core/vendor'])
    with tempfile.TemporaryDirectory() as work:
        for name in names.decode().split('\0')[:-1]:
            if Path(name).is_absolute() or '..' in Path(name).parts:
                raise ValueError(f'invalid release input path: {name}')
            dest = Path(work) / name
            dest.parent.mkdir(parents=True, exist_ok=True)
            with dest.open('xb') as stream:
                subprocess.run([*git, 'show', f'{commit}:{name}'], stdout=stream, check=True)
        return tuple(map(int, query('floor', directory=work).split('.')))


def release_product():
    data = product(DIST / 'product.hdata', compiler())
    contract = read(ROOT / 'tools/sdk-dist/host-inventory-v1.hdata', 'product_v1.HostInventoryV1', compiler())
    config = query('model', product=data, contract=contract)
    floors = config.pop('floors')
    for target, host in data['hosts'].items():
        if floor := floors[target]:
            host['linux_floor'] = floor
    return data | config


def user_emulator(machine):
    for name in (f'qemu-{machine}', f'qemu-{machine}-static'):
        if qemu := shutil.which(name):
            return qemu
    raise SystemExit(f'this step needs qemu-{machine} (qemu-user) on PATH')


def emulator(target):
    """The command prefix that runs a `target` image here, empty on its own machine."""
    machine = target.partition('-')[0]
    if not target.endswith('-linux-gnu') or machine == platform.machine():
        return []
    return [user_emulator(machine)]


def libraries(names):
    return {name: [] if name == 'hdata_schemas@1' else
            list(package(ROOT / 'core' / name.partition('@')[0], compiler())['sources']) for name in names}


def inventory_inputs(product, target, files=None):
    installed = files is None or 'libexec/hirsel/hirsel-lsp' in files or 'libexec/hirsel/hirsel-native' in files
    return dict(target=target, host=product['hosts'][target], slots=product['slots'][target],
                roles=product['host_payload'], certificates=product['certificate_packages'],
                libraries=libraries(('std@1', 'hdata_schemas@1')) if installed else {})


def inventory_at(product, target, prefix):
    files = {path.relative_to(prefix).as_posix(): path.stat().st_mode
             for path in prefix.rglob('*') if path.is_file() and not path.is_symlink()}
    registration = json.loads((prefix / 'hirsel-core-toolchain.json').read_bytes())
    recipe = None
    if target == 'aarch64-apple-darwin':
        recipe = json.loads((prefix / 'link' / f'{target}.json').read_bytes())
    return query('inventory', files=files, registration=registration, recipe=recipe,
                 **inventory_inputs(product, target, files))


def installer(hosts, tag, release):
    apple = json.loads((ROOT / 'tools/native-toolchain/apple-targets.json').read_bytes())
    return query('installer', directory=release, hosts=hosts, tag=tag, floor=apple['targets']['macos']['floor'],
                 template=(DIST / 'install.sh.in').read_text())


def stage_archive(spec, stage, supplied):
    import tarfile
    from tools.lib.hashutil import fetch_verified

    digest = spec['sha256']
    cache = Path(os.environ.get('XDG_CACHE_HOME') or Path.home() / '.cache') / 'hirsel/llvm-source'
    archive = Path(supplied) if supplied else cache / (digest + '.tar.xz')
    if not supplied and not archive.exists():
        cache.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=cache) as raw:
            partial = fetch_verified(spec['url'], Path(raw) / 'archive', sha256=digest, size=spec.get('size'))
            partial.replace(archive)
    if sha256_file(archive) != digest or ('size' in spec and archive.stat().st_size != spec['size']):
        raise ValueError(f'{archive} differs from its LLVM pin')
    names, prefixes = set(spec['files']), tuple(spec['prefixes'])
    with tarfile.open(archive, 'r|*') as tar:
        for member in tar:
            if not member.isfile():
                continue
            parts = Path(member.name).parts[spec['strip']:]
            if not parts or '..' in parts or '/' in parts:
                continue
            name = '/'.join(parts)
            if name in names or name.startswith(prefixes):
                dest = stage / name
                dest.parent.mkdir(parents=True, exist_ok=True)
                with tar.extractfile(member) as source, dest.open('xb') as out:
                    shutil.copyfileobj(source, out)


def file_inventory(bundle):
    return {p.relative_to(bundle).as_posix(): dict(sha256=sha256_file(p), size=p.stat().st_size)
            for p in bundle.rglob('*') if p.is_file() and 'notices' not in p.relative_to(bundle).parts
            and p.name != 'hirsel-build.json'}


def install_foreign(output, kit, target):
    native = ROOT / 'tools/native-toolchain'
    source = native / 'darwin'
    row = json.loads((kit / 'manifest.json').read_bytes())['targets'][target]
    plan = verify('foreign-kit', row=row, target=target, lock=(native / 'llvm-23.lock').read_text(),
                  zig=json.loads((source / 'zig-headers.lock.json').read_bytes()))
    output.mkdir(parents=True)
    (output / 'lib').mkdir()
    for name, digest in plan['metadata']['link_stubs'].items():
        stub = output / 'lib' / name
        shutil.copyfile(kit / target / name, stub)
        if sha256_file(stub) != digest:
            raise ValueError(f'Darwin link stub differs from the manifest: {name}')
    for name in plan['sources']:
        shutil.copyfile(source / name, output / name)
    shutil.copyfile(source / 'foreign-cc.sh', output / 'darwin-cc')
    (output / 'darwin-cxx').symlink_to('darwin-cc')
    for name in ('darwin-cc', 'foreign-archive.sh'):
        (output / name).chmod(0o755)
    (output / 'target.sh').write_text(plan['script'])
    (output / 'inputs.json').write_text(json.dumps(plan['metadata'], indent=2, sort_keys=True) + '\n')
    if sorted(p.relative_to(output).as_posix() for p in output.rglob('*') if not p.is_dir()) != plan['files']:
        raise ValueError('unexpected Darwin foreign kit inventory')


def notices(action, bundle=None, target='', llvm=None):
    data = release_product()
    if bundle is not None and not target:
        target = host_target(data['hosts'])
    request = dict(product=data, action=action, target=target)
    if action in ('check', 'collect') and llvm is None:
        dirs = set()
        for name, helper in data['helpers'].items():
            if helper.get('embedded') or name == 'store_retain' or not helper.get('source_package'):
                continue
            program = package(ROOT / 'core' / helper['source_package'], compiler())['program']
            dirs.update(g['fields'][0] for g in program.get('grants') or [] if g['case'] == 'InstalledDir')
        request['libraries'] = libraries(sorted(dirs))
    if bundle is not None:
        request.update(entries=[p.name for p in bundle.iterdir()], bundle=file_inventory(bundle))
        if llvm is not None:
            request['tools'] = file_inventory(llvm)
    if action == 'check':
        return query('notices', directory=ROOT, **request)
    with tempfile.TemporaryDirectory(prefix='.notices-', dir=bundle.parent if bundle else None) as raw:
        stage = Path(raw).resolve()
        request['plan'] = query('notice-plan', directory=ROOT, target=target)
        for name, spec in request['plan'].items():
            supplied = os.environ.get('HIRSEL_LLVM_SOURCE_ARCHIVE') if name == 'source' else None
            stage_archive(spec, stage / name, supplied)
        result = query('notices', directory=ROOT, destination=stage, **request)
        if action == 'collect':
            if file_inventory(bundle) != request['bundle']:
                raise ValueError('bundle changed while collecting notices')
            destination = bundle / 'notices'
            if destination.exists() or destination.is_symlink():
                raise ValueError('notices already exists; use a fresh bundle')
            (stage / 'notices').rename(destination)
        return result


def notice_command(args):
    import difflib

    if args.bundle and args.action != 'write':
        raise ValueError('--bundle requires --write')
    try:
        changes = notices(args.action, args.bundle)
    except ValueError as error:
        if not str(error).startswith('refused: '):
            raise
        print(error, file=sys.stderr)
        return 2
    for name, markdown in changes.items():
        path = ROOT / name
        if args.action == 'write':
            path.write_text(markdown)
        else:
            sys.stdout.writelines(difflib.unified_diff(path.read_text().splitlines(True), markdown.splitlines(True),
                                                       fromfile='committed ' + name, tofile='rendered ' + name))
    if changes and args.action != 'write':
        print('Stale distribution notices. Run python3 tools/toolchain-dist/hdata.py notices --write', file=sys.stderr)
        return 2


def driver(host, package, scratch, tools, arguments, **options):
    work = scratch / 'work'
    images = {}
    for name, tool in tools.items():
        path = Path(tool).resolve(strict=True)
        images[name] = str(path)
    plan = verify('program-profiles' if package == 'programs' else 'fixture-profiles',
                  work=str(work), images=images, **options)
    (scratch / 'exec.hdata').write_text(plan['policy'])
    grant = plan['grant']
    repo = ['--grant', f'ReadOnlyDir={ROOT}'] if package == 'programs' else []
    shutil.copytree(DIST / package, scratch / package)
    subprocess.run([host, 'build', package, '--frozen', '--grant', 'Stdout', '--grant', 'Stderr',
                    '--grant', 'Tasks', *repo, '--dir', work, '--grant', 'Exec=' + grant,
                    '-o', 'driver'], cwd=scratch, check=True)
    return subprocess.call([scratch / 'driver', '--hirsel-exec=' + grant, *arguments], cwd=scratch)


def programs(image, work, mode, *, output=None, node=None, tsc=None, target=None):
    """Run the product program checks or builds. `target` cross-builds the Linux helpers."""
    with tempfile.TemporaryDirectory(prefix='programs-', dir=work) as raw:
        scratch = Path(raw).resolve()
        run = scratch / 'work'
        run.mkdir()
        if mode in ('linux', 'worker'):
            installed = image.resolve().parent / 'toolchain'
            (run / 'toolchain').mkdir()
            for name in ('std@1.capture', 'shell', 'tasks-shell'):
                shutil.copyfile(installed / name, run / 'toolchain' / name)
            if target is None:
                # The build worker compiles the command line, whose tables are generated.
                subprocess.run([image.resolve(), 'self-host', 'gen-units', '--write'], cwd=ROOT,
                               stdout=subprocess.DEVNULL, check=True)
        tools = {'hirsel': image}
        if node:
            tools['node'] = node
        script = str(tsc.resolve()) if tsc else ''
        # Up to HIRSEL_JOBS product helper builds run at once.
        jobs = os.environ.get('HIRSEL_JOBS') or '4'
        arguments = [mode, ROOT, jobs, *([target] if target else [])] if mode in ('darwin', 'linux') else [mode, script] if script else [mode]
        status = driver(image.resolve() if output else compiler(), 'programs', scratch, tools,
                        arguments, mode=mode, tsc=script)
        if status:
            raise subprocess.CalledProcessError(status, arguments)
        if output is None:
            return
        if mode == 'pack':
            shutil.copytree(run / 'archives', output, dirs_exist_ok=True)
            return
        output.mkdir(parents=True, exist_ok=True)
        for path in (run / 'images').iterdir():
            if path.is_file():
                path.chmod(0o500)
                shutil.move(path, output / path.name)
        if mode in ('darwin', 'linux'):
            (run / 'platform_main').chmod(0o500)
            shutil.move(run / 'platform_main', work / 'platform_main')


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('test')
    places = sub.add_parser('places')
    places.add_argument('compiler', type=Path)
    places.add_argument('output', type=Path)
    compute = sub.add_parser('compute')
    compute.add_argument('compiler', type=Path)
    compute.add_argument('case', choices=['witness', 'sizes', 'parity', 'packet_sdk', 'lean', 'residue', 'bundle', 'exports', 'all'])
    compute.add_argument('--node', type=Path)
    compute.add_argument('--tsc', type=Path)
    notice = sub.add_parser('notices')
    action = notice.add_mutually_exclusive_group(required=True)
    for mode in ('check', 'write', 'check-native'):
        action.add_argument('--' + mode, dest='action', action='store_const', const=mode)
    notice.add_argument('--bundle', type=Path)
    for op in ('matrix', 'linux-matrix', 'target'):
        sub.add_parser(op)
    for op in ('asset', 'fixture-asset', 'llvm-path', 'assets', 'installer'):
        cmd = sub.add_parser(op)
        if not op.startswith('llvm-'):
            cmd.add_argument('tag')
        if op == 'installer':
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
    if op == 'places':
        os.environ['HIRSEL_BIN'] = str(args.compiler.resolve())
        return programs(args.compiler, None, 'places', output=args.output)
    if op == 'compute':
        try:
            return programs(args.compiler, None, args.case, node=args.node, tsc=args.tsc)
        except subprocess.CalledProcessError as error:
            return error.returncode
        except ValueError as error:
            parser.error(str(error))
    if op == 'notices':
        return notice_command(args)
    if op == 'test':
        for package in ('verification', 'product'):
            subprocess.run([compiler(), 'test', f'toolchain-dist/{package}', '--all', '--frozen', '-j', '2',
                            '--rerun', '--filter', f'local/release_{package}@1/main/'], cwd=workspace().name, check=True)
        return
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
