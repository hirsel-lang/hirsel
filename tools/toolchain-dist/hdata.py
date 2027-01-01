"""Host I/O for the native release product and the toolchain config exporter."""
from contextlib import contextmanager
from functools import lru_cache
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
from threading import Lock

DIST = Path(__file__).resolve().parent
sys.path[:0] = [str(DIST.parents[1]), str(DIST.parent / 'self-hosting')]
from tools.lib.hdata import ROOT, host_target, package, product, read  # noqa: E402
from tools.lib.hashutil import sha256_file  # noqa: E402
from tools.compiler_cycle.cache import find_hirsel_seed  # noqa: E402
from package_capture import std_files  # noqa: E402


def compiler():
    return Path(os.environ.get('HIRSEL_BIN') or find_hirsel_seed()).resolve()


def scratch_parent(path=None, *, create=False):
    """Keep path-based launches and signer inputs below non-replaceable directories."""
    if path is None:
        path = Path(tempfile.gettempdir()).resolve(strict=True)
    uid = os.geteuid()
    for parent in (*reversed(path.parents), path):
        try:
            info = os.lstat(parent)
        except FileNotFoundError:
            if not create:
                raise
            parent.mkdir(mode=0o700)
            info = os.lstat(parent)
        if not stat.S_ISDIR(info.st_mode):
            raise ValueError(f'release scratch requires a real directory: {parent}')
        if info.st_uid not in (0, uid) or (info.st_mode & 0o022 and not info.st_mode & stat.S_ISVTX):
            raise ValueError(f'release scratch parent permits replacement by other users: {parent}')
    return path


@contextmanager
def private_tmpdir(path):
    """Bind subprocesses and Python's cached tempfile directory to the same checked root."""
    info = os.lstat(path)
    if not stat.S_ISDIR(info.st_mode):
        raise ValueError(f'release scratch must be a real directory: {path}')
    uid = os.geteuid()
    if info.st_uid != uid:
        raise ValueError(f'release scratch must be owned by uid {uid}: {path}')
    if stat.S_IMODE(info.st_mode) != 0o700:
        raise ValueError(f'release scratch must have mode 0700: {path}')
    previous, cached = os.environ.get('TMPDIR'), tempfile.tempdir
    try:
        os.environ['TMPDIR'] = tempfile.tempdir = str(path)
        yield
    finally:
        tempfile.tempdir = cached
        if previous is None:
            os.environ.pop('TMPDIR', None)
        else:
            os.environ['TMPDIR'] = previous


_workspace_lock = Lock()
_policy_lock = Lock()
_verifier_lock = Lock()
_images_lock = Lock()
_policies = {}
_verifier = None
_images = None


@lru_cache(maxsize=1)
def _create_workspace():
    scratch = tempfile.TemporaryDirectory(prefix='release-product-', dir=scratch_parent())
    work = Path(scratch.name)
    packages = ['toolchain-dist/verification', 'toolchain-dist/product', 'toolchain-dist/images', 'distribution', 'ci/projection', 'ci/tooling']
    for src in packages:
        shutil.copytree(ROOT / 'tools' / src, work / src)
    (work / 'hirsel.hdata').write_text('pkg_v1.Workspace(members: ' + json.dumps(packages) + ')\n')
    subprocess.run([compiler(), 'lock', '.', '--offline'], cwd=work, stdout=sys.stderr, check=True)
    return scratch


def workspace():
    with _workspace_lock:
        return _create_workspace()


def policy(destination=None):
    key = str(Path(destination).resolve()) if destination is not None else None
    with _policy_lock:
        if binary := _policies.get(key):
            return binary
        work = Path(workspace().name)
        name = 'policy-ro' if key is None else f'policy-{hashlib.sha256(key.encode()).hexdigest()[:16]}'
        target = work / name
        staged = work / f'.{name}.{os.getpid()}'
        try:
            subprocess.run([compiler(), 'build', 'toolchain-dist/product', '--frozen', '--grant', 'Stdin', '--grant', 'Stdout',
                            '--grant', 'Stderr', '--grant', 'ReadOnlyDir=.', '--grant',
                            f'Dir={key}' if key else 'ReadOnlyDir=.', '-o', staged.name],
                           cwd=work, stdout=sys.stderr, check=True)
            staged.replace(target)
        finally:
            staged.unlink(missing_ok=True)
        _policies[key] = target
        return target


def verifier():
    global _verifier
    with _verifier_lock:
        if _verifier is not None:
            return _verifier
        work = Path(workspace().name)
        target = work / 'verify'
        staged = work / f'.verify.{os.getpid()}'
        try:
            subprocess.run([compiler(), 'build', 'toolchain-dist/verification', '--frozen', '--grant', 'Stdin',
                            '--grant', 'Stdout', '--grant', 'Stderr', '-o', staged.name],
                           cwd=work, stdout=sys.stderr, check=True)
            staged.replace(target)
        finally:
            staged.unlink(missing_ok=True)
        _verifier = target
        return target


def images():
    global _images
    with _images_lock:
        if _images is not None:
            return _images
        work = Path(workspace().name)
        target = work / 'release-images'
        staged = work / f'.release-images.{os.getpid()}'
        try:
            subprocess.run([compiler(), 'build', 'toolchain-dist/images', '--frozen', '--grant', 'Stdout',
                            '--grant', 'Stderr', '--grant', 'ReadOnlyDir=.', '--no-debug-bundle',
                            '-o', staged.name],
                           cwd=work, stdout=sys.stderr, check=True)
            staged.replace(target)
        finally:
            staged.unlink(missing_ok=True)
        _images = target
        return target


def unique_json_pairs(pairs, message='duplicate field'):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f'{message} {key}')
        result[key] = value
    return result


def load_json_unique(data, message='duplicate field'):
    hook = lambda pairs: unique_json_pairs(pairs, message)
    if isinstance(data, (bytes, bytearray, str)):
        return json.loads(data, object_pairs_hook=hook)
    return json.load(data, object_pairs_hook=hook)


def verify(command, **data):
    return ask(verifier(), command, None, data)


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


@lru_cache(maxsize=32)
def distribution_floor(repository, commit):
    """Read the exact source once. Fetching one blob per vendor starts hundreds of Git processes."""
    git = ['git', '-C', repository]
    paths = ['docs/spec/package-minimum-base', 'compiler/hirsel-source/content.hirsel']
    if subprocess.check_output([*git, 'ls-tree', commit, '--', 'core/vendor']):
        paths.append('core/vendor')
    with tempfile.TemporaryDirectory() as work, tempfile.TemporaryFile() as source:
        subprocess.run([*git, 'archive', '--format=tar', commit, '--', *paths], stdout=source, check=True)
        source.seek(0)
        with tarfile.open(fileobj=source, mode='r:') as tree:
            for entry in tree:
                path = Path(entry.name)
                if path.is_absolute() or '..' in path.parts or not (entry.isfile() or entry.isdir()):
                    raise ValueError(f'invalid release input path: {entry.name}')
                if entry.isfile():
                    dest = Path(work) / path
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    with tree.extractfile(entry) as src, dest.open('xb') as out:
                        shutil.copyfileobj(src, out)
        return tuple(map(int, query('floor', directory=work).split('.')))


def release_product_manifest(source):
    """Locate the product manifest in a checked-out release source tree.

    Releases through v0.5.2-pre shipped tools/toolchain-dist/product.hcfg;
    later releases ship tools/toolchain-dist/product.hdata."""
    dist = Path(source) / 'tools/toolchain-dist'
    for name in ('product.hdata', 'product.hcfg'):
        path = dist / name
        if path.is_file():
            return path
    raise FileNotFoundError(f'no product.hdata or product.hcfg under {dist}')


def release_product():
    data = product(DIST / 'product.hdata', compiler())
    contract = read(ROOT / 'tools/sdk-dist/host-inventory-v1.hdata', 'product_v1.HostInventoryV1', compiler())
    config = query('model', product=data, contract=contract)
    floors = config.pop('floors')
    for target, host in data['hosts'].items():
        if floor := floors[target]:
            host['linux_floor'] = floor
    return data | config


def stage_verify_solver(toolchain, target, archive):
    """Install the optional Verify profile, never a PATH executable or an unchecked zip tree."""
    import zipfile
    profile = DIST / 'verify-solver/profile.hdata'
    asset = json.loads(subprocess.check_output(
        [compiler(), 'run', '.', '--frozen', '--grant', 'ReadOnlyDir=.', '--grant', 'Stdout',
         '--grant', 'Stderr', '--', target], cwd=profile.parent))
    directory = toolchain.resolve(strict=True) / 'verify'
    directory.mkdir(mode=0o755, exist_ok=True)
    root = Path(asset['archive']).stem
    with archive.open('rb') as source:
        digest = hashlib.sha256()
        for part in iter(lambda: source.read(1 << 20), b''):
            digest.update(part)
        if digest.hexdigest() != asset['archive_sha256']:
            raise ValueError(f'{target}: expected {asset["archive"]} sha256 {asset["archive_sha256"]}')
        source.seek(0)
        with tempfile.TemporaryDirectory(dir=directory) as scratch, zipfile.ZipFile(source) as z:
            staged = Path(scratch) / 'z3'
            staged.mkdir(mode=0o755)
            for member, name, expected, mode, limit in (
                    ('bin/z3', 'z3', asset['executable_sha256'], 0o500, 64 << 20),
                    ('LICENSE.txt', 'LICENSE.txt', asset['license_sha256'], 0o400, 64 << 10)):
                item = z.getinfo(f'{root}/{member}')
                if item.file_size > limit:
                    raise ValueError(f'{item.filename}: exceeds profile size bound')
                data = z.read(item)
                if hashlib.sha256(data).hexdigest() != expected:
                    raise ValueError(f'{item.filename}: digest mismatch')
                path = staged / name
                path.write_bytes(data)
                path.chmod(mode)
            shutil.copyfile(profile, staged / 'profile.hdata')
            (staged / 'profile.hdata').chmod(0o400)
            staged.rename(directory / 'z3')
    return directory / 'z3/z3'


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
    cmd = [user_emulator(machine)]
    sysroot = Path(f'/usr/{machine}-linux-gnu')
    if not os.environ.get('QEMU_LD_PREFIX') and (sysroot / 'lib').is_dir():
        cmd.extend(['-L', str(sysroot)])
    return cmd


def libraries(names):
    return {name: [] if name == 'hdata_schemas@1' else list(std_files(ROOT)) for name in names}


def toolchain_sources(target):
    """What build_3target_kits.sh copies from the checkout into a Mac kit's `toolchain/`."""
    core = subprocess.check_output(['git', '-C', ROOT / 'core', 'ls-files', '-z', '--', 'core', 'std',
                                    ':!core/tests', ':!std/tests']).decode().split('\0')[:-1]
    system = sorted(path.name for path in (ROOT / 'tools/native-toolchain/darwin').glob('*.symbols'))
    return core + [f'targets/{target}/system/{name}' for name in system if name != 'Security.symbols']


def cli_programs(product, target):
    """The programs a release's CLI for `target` starts from its toolchain."""
    return product['programs']['darwin' if target == 'aarch64-apple-darwin' else 'linux']


def inventory_inputs(product, target, files=None):
    darwin = target == 'aarch64-apple-darwin'
    installed = (darwin or files is None or 'libexec/hirsel/hirsel-lsp' in files
                 or 'libexec/hirsel/hirsel-native' in files)
    return dict(toolchain=toolchain_sources(target) if darwin else [], programs=cli_programs(product, target),
                target=target, host=product['hosts'][target], slots=product['slots'][target],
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


def file_inventory(bundle):
    return {p.relative_to(bundle).as_posix(): dict(sha256=sha256_file(p), size=p.stat().st_size)
            for p in bundle.rglob('*') if p.is_file() and 'notices' not in p.relative_to(bundle).parts
            and p.name != 'hirsel-build.json'}


def notices(action, bundle=None, target=''):
    data = release_product()
    if bundle is not None and not target:
        target = host_target(data['hosts'])
    request = dict(product=data, action=action, target=target)
    if action in ('check', 'collect'):
        dirs = set()
        for name, helper in data['helpers'].items():
            if helper.get('embedded') or name == 'store_retain' or not helper.get('source_package'):
                continue
            program = package(ROOT / 'core' / helper['source_package'], compiler())['program']
            dirs.update(g['fields'][0] for g in program.get('grants') or [] if g['case'] == 'InstalledDir')
        request['libraries'] = libraries(sorted(dirs))
    if bundle is not None:
        request.update(entries=[p.name for p in bundle.iterdir()], bundle=file_inventory(bundle))
    if action == 'check':
        return query('notices', directory=ROOT, **request)
    with tempfile.TemporaryDirectory(prefix='.notices-', dir=bundle.parent if bundle else None) as raw:
        stage = Path(raw).resolve()
        result = query('notices', directory=ROOT, destination=stage, **request)
        if action == 'collect':
            if file_inventory(bundle) != request['bundle']:
                raise ValueError('bundle changed while collecting notices')
            destination = bundle / 'notices'
            if destination.exists() or destination.is_symlink():
                raise ValueError('notices already exists; use a fresh bundle')
            (stage / 'notices').rename(destination)
        return result


STALE_NOTICES = 'Stale distribution notices. Run python3 tools/toolchain-dist/hdata.py notices --write'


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
        print(STALE_NOTICES, file=sys.stderr)
        return 2


def driver(host, package, scratch, tools, arguments, **options):
    work = scratch / 'work'
    images = {}
    for name, tool in tools.items():
        path = Path(tool).resolve(strict=True)
        images[name] = str(path)
    plan = verify('fixture-profiles', work=str(work), images=images, **options)
    root = shutil.copytree(DIST / package, scratch / package)
    (root / 'exec.hdata').write_text(plan['policy'])
    grant = plan['grant']
    subprocess.run([host, 'build', '.', '--frozen', '--grant', 'Stdout', '--grant', 'Stderr',
                    '--grant', 'Tasks', '--dir', work, '--grant', 'Exec=' + grant,
                    '-o', 'driver'], cwd=root, check=True)
    return subprocess.call([root / 'driver', '--hirsel-exec=' + grant, *arguments], cwd=root)


def program_driver(host, scratch, work, arguments):
    """Build and run the programs driver, which starts hirsel and node as host commands (EXEC-10)."""
    shutil.copytree(DIST / 'programs', scratch / 'programs')
    manifest = scratch / 'programs/hirsel.hdata'
    # The checked-in package declares no grants, because its serving entry is built with others.
    entry = 'Program(module: Some("main")'
    grants = f'[HostExec, Tasks, Cores(1), ReadOnlyDir({json.dumps(str(ROOT))}), Dir({json.dumps(str(work))}), Stdout, Stderr]'
    text = manifest.read_text()
    if text.count(entry) != 1:
        raise ValueError(f'expected one {entry} in the programs manifest')
    manifest.write_text(text.replace(entry, f'{entry}, grants: Some({grants})'))
    built = subprocess.run([host, 'build', 'programs', '--frozen', '--grant', 'Exec=host', '-o', 'driver'], cwd=scratch, capture_output=True, text=True)
    sys.stderr.write(built.stderr)
    built.check_returncode()
    # Its children inherit exactly this environment and start under this directory.
    return subprocess.call([scratch / 'driver', *arguments], cwd=work,
                           env=dict(PATH='', HOME=str(work), TMPDIR=str(work), HIRSEL_JOBS='1'))


def programs(image, work, mode, *, output=None, node=None, tsc=None, target=None, builder=None):
    """Run the product program checks or builds. `target` cross-builds the Linux helpers.
    `builder` compiles the driver when `image` has no library packages yet."""
    if mode in ('parity', 'packet_sdk', 'exports', 'all') and not node:
        raise ValueError('SDK checks require --node')
    if mode in ('exports', 'all') and not tsc:
        raise ValueError('export checks require --tsc')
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
        tools = [image.resolve(strict=True), node.resolve(strict=True) if node else '']
        script = str(tsc.resolve()) if tsc else ''
        # Up to HIRSEL_JOBS product helper builds run at once.
        jobs = os.environ.get('HIRSEL_JOBS') or '4'
        arguments = [mode, ROOT, jobs, *([target] if target else [])] if mode in ('darwin', 'linux') else [mode, script] if script else [mode]
        status = program_driver(builder or (tools[0] if output else compiler()), scratch, run, [*tools, *arguments])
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
        if mode == 'darwin':
            (run / 'platform_main').chmod(0o500)
            shutil.move(run / 'platform_main', work / 'platform_main')


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='command', required=True)
    sub.add_parser('test')
    solver = sub.add_parser('stage-verify-solver', help='stage a pinned upstream Z3 zip in a toolchain')
    solver.add_argument('toolchain', type=Path)
    solver.add_argument('target')
    solver.add_argument('archive', type=Path)
    compute = sub.add_parser('compute')
    compute.add_argument('compiler', type=Path)
    compute.add_argument('case', choices=['witness', 'sizes', 'parity', 'packet_sdk', 'admission', 'lean', 'residue', 'bundle', 'exports', 'all'])
    compute.add_argument('--node', type=Path)
    compute.add_argument('--tsc', type=Path)
    notice = sub.add_parser('notices')
    action = notice.add_mutually_exclusive_group(required=True)
    for mode in ('check', 'write'):
        action.add_argument('--' + mode, dest='action', action='store_const', const=mode)
    notice.add_argument('--bundle', type=Path)
    for op in ('matrix', 'linux-matrix', 'target'):
        sub.add_parser(op)
    for op in ('asset', 'fixture-asset', 'assets', 'installer'):
        cmd = sub.add_parser(op)
        cmd.add_argument('tag')
        if op == 'installer':
            cmd.add_argument('release', type=Path)
        if op in ('installer', 'assets'):
            group = cmd.add_mutually_exclusive_group()
            group.add_argument('--linux', dest='platform', action='store_const', const='Linux-')
            group.add_argument('--macos', dest='platform', action='store_const', const='Darwin-')
            cmd.add_argument('--host', action='append', default=[])
        else:
            cmd.add_argument('target', nargs='?')
    for op in ('export-runtimes', 'compare-runtimes'):
        cmd = sub.add_parser(op)
        cmd.add_argument('target')
        cmd.add_argument('prefix', type=Path)
        cmd.add_argument('archives', type=Path)
    args = parser.parse_args()
    op = args.command
    if op == 'stage-verify-solver':
        print(stage_verify_solver(args.toolchain, args.target, args.archive))
        return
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
                            '--rerun', '--grant', 'Fs', '--filter', f'local/release_{package}@1/main/'],
                           cwd=workspace().name, check=True)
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
        if args.platform and args.host:
            parser.error('--host cannot be combined with --linux or --macos')
        if args.host:
            unknown = [h for h in args.host if h not in hosts]
            if unknown:
                raise ValueError(f'unknown host(s): {", ".join(unknown)}')
            selected = {k: v for k, v in hosts.items() if k in args.host}
        else:
            selected = {k: v for k, v in hosts.items() if v['platform'].startswith(args.platform or '')}
        if op == 'installer':
            print(installer(selected, args.tag, args.release), end='')
        else:
            print(*query(op, hosts=selected, tag=args.tag), sep='\n')
    else:
        print(query(op, hosts=hosts, tag=args.tag, target=args.target or host_target(hosts)))


if __name__ == '__main__':
    try:
        sys.exit(main())
    except (OSError, KeyError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
