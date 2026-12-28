"""Run the Hirsel release cases against the Python controller with local services."""
import hashlib
import time


def run_driver():
    import shutil
    import tempfile

    compiler = Path(shutil.which(os.environ.get('HIRSEL_BIN') or os.environ['HIRSEL'])).resolve()
    os.environ['HIRSEL_BIN'] = str(compiler)
    with tempfile.TemporaryDirectory() as raw:
        scratch = Path(raw).resolve()
        work = scratch / 'work'
        work.mkdir(mode=0o700)
        git = os.getenv('HIRSEL_TEST_GIT')
        plan = hdata.verify('fixture-plan', args=sys.argv[1:], compiler=str(compiler), work=str(work),
                           git=str(Path(git).resolve()) if git else '', defpath=os.defpath)
        env = plan['env']
        env.update({k: os.environ[k] for k in ('HIRSEL_CACHE_DIR', 'HIRSEL_CONFIG_EXPORTER') if os.getenv(k)})
        # Ubuntu 26.04 links the plain coreutils names to one binary that cannot start from a descriptor.
        tools = {name: shutil.which('gnu' + name, path=env['PATH']) or shutil.which(name, path=env['PATH'])
                 for name in plan['tools']}
        tools['fixture'] = sys.executable
        if 'decision' in tools:
            root = Path(hdata.workspace().name)
            subprocess.run([compiler, 'build', 'toolchain-dist/images', '--frozen',
                            '--entry', 'local/release_images@1/main/hosted',
                            '--grant', 'Env=GITHUB_REF_NAME,GITHUB_SHA,RELEASE_DECISION',
                            '--grant', 'Clock', '--grant', 'Stderr', '-o', 'decision'], cwd=root, check=True)
            tools['decision'] = root / 'decision'
            tools['decision'].chmod(0o500)

        def release_tool():
            if built := os.getenv('HIRSEL_RELEASE_TOOL'):
                return Path(built).resolve(strict=True)
            # The compiler stages only inside the checkout.
            checkout = DIST.parents[1]
            (checkout / 'target').mkdir(exist_ok=True)
            with tempfile.TemporaryDirectory(prefix='release-tool-', dir=checkout / 'target') as staged:
                out = Path(staged).relative_to(checkout) / 'stage'
                subprocess.run([compiler, 'self-host', 'stage', '--no-refresh-units', '--distribution',
                                'hirsel-release', '--out', out],
                               cwd=checkout, stdout=subprocess.DEVNULL, check=True)
                return Path(shutil.copy2(checkout / out / 'hirsel-release', scratch / 'hirsel-release'))

        inputs = {'FIXTURE_POLICY': hdata.policy, 'FIXTURE_VERIFY': hdata.verifier,
                  'FIXTURE_IMAGES': lambda: build_api()['release_images'](scratch),
                  'HIRSEL_RELEASE_TOOL': release_tool}
        for key in plan['required']:
            env[key] = str(inputs[key]())
        if 'HIRSEL_RELEASE_TOOL' in env:
            tools['release'] = env['HIRSEL_RELEASE_TOOL']
            for name in ('corpus.json', 'oracle.json'):
                shutil.copyfile(DIST.parent / 'distribution/fixtures' / name, work / name)
        return hdata.driver(compiler, 'ready', scratch, tools, [SCRIPT, plan['selected']], script=str(SCRIPT), env=env)


def cut_tmp(op, args):
    """Observe the controller at the point where warm would start external work."""
    import stat
    import tempfile

    root = Path.cwd()
    if args:
        os.environ['HIRSEL_RELEASE_TMPDIR'] = args[0]
    if op == 'masked':
        os.umask(0o777)
    if op == 'foreign':
        lstat = os.lstat

        def foreign_owner(path, **kwargs):
            info = lstat(path, **kwargs)
            if Path(path).absolute() == root / args[0]:
                fields = list(info)
                fields[stat.ST_UID] += 1
                return os.stat_result(fields)
            return info

        os.lstat = foreign_owner
    tempfile.gettempdir()
    observed = {}

    def warm(*args, **kwargs):
        path = Path(os.environ['TMPDIR'])
        info = path.lstat()
        observed.update(path=str(path), temporary=tempfile.gettempdir(), directory=stat.S_ISDIR(info.st_mode),
                        mode=oct(stat.S_IMODE(info.st_mode)), owner=info.st_uid, euid=os.geteuid())
        if op == 'interrupt':
            tempfile.mkdtemp(prefix='unfinished-')
            raise KeyboardInterrupt

    main = runpy.run_path(str(DIST / 'cut'))['main']
    main.__globals__.update(ROOT=root / 'origin', warm=warm)
    sys.argv = ['cut', '--state-dir', str(root / 'state'), 'warm']
    try:
        main()
    finally:
        if observed:
            observed['retained'] = os.path.lexists(observed['path'])
            (root / 'observed').write_text(json.dumps(observed))


def controller(op, args):
    """Expose the release controller with all external services confined to the fixture."""
    import io
    import shutil
    from concurrent.futures import ThreadPoolExecutor
    import release_prepare as preparation
    import release_publish as publisher
    import release_queue as queue
    from release_record import sha

    root = Path.cwd()
    repo = root / 'origin'
    state = root / 'state'
    os.environ.update(HIRSEL_RELEASE_STATE=str(state), HIRSEL_RELEASE_TMPDIR=str(root))
    q = queue.Queue(state, repo)
    cut = runpy.run_path(str(DIST / 'cut'))
    cut['main'].__globals__['ROOT'] = repo
    settings = queue.read_json(root / 'services.json') or {}
    queue.QUALIFICATION = q.git('rev-list', '--max-parents=0', 'HEAD')
    time.time = lambda: settings.get('now', 1700000020)
    publisher.rolling_channels = lambda *_: settings.get('channels', {'pre': 'v0.4.4-pre'})

    def build(q, directory, request, **kwargs):
        trace('build', request['commit'])
        fault = settings.get('build')
        if fault == 'interrupt':
            raise KeyboardInterrupt
        checkout = preparation.checkout_at(q, 'checkout-x86-64', request['commit'])
        gates = preparation.gates(directory, request, checkout)
        release = Path(shutil.copytree('template', directory / 'release'))
        candidate = dict(tag=request['tag'], commit=request['commit'], sums_sha256=sha(release / 'SHA256SUMS'),
                         hosts=settings.get('hosts', []), published_at=1)
        candidate['class'] = request['kind']
        (directory / 'candidate').mkdir()
        queue.write_json(directory / 'candidate/candidate.json', candidate)
        return dict(candidate=candidate, gates=gates)

    def measure(*args, public):
        trace('measure', public)
        if settings.get('interrupt_install'):
            raise ValueError('interrupted install')
        return settings['hosts_done']

    def invoke(command, *args, **kwargs):
        tool = Path(command).name
        trace(tool, *args)
        if tool == 'stranger-cold-start':
            raise ValueError('stranger refused')
        if tool == 'sign-release' and args[0] == 'prepare-macos':
            shutil.copytree('mac', args[-1])
            return subprocess.CompletedProcess(args, 0, Path('receipt.json').read_text())
        if tool == 'sign-release' and args[0] == 'canary':
            args[-1].write_bytes(b'envelope')
            return subprocess.CompletedProcess(args, 0, b'')
        if tool == 'sign-release' and args[0] == 'pointer':
            return subprocess.CompletedProcess(args, 0, b'pointer')
        elif args[0] == 'sign-record':
            kwargs['stdout'].write(b'envelope')
        elif args[0] == 'inspect-record':
            record = queue.read_json(q.candidates / args[-2] / 'candidate/candidate.json')
            return subprocess.CompletedProcess(args, 0, json.dumps(dict(record=record, record_sha256='0' * 64)))
        elif args[0] == 'inspect-pointer':
            return subprocess.CompletedProcess(args, 0, b'')
        elif tool == 'catalog':
            if len(args) > 3 and args[2] == 'withdraw' and args[3] == settings.get('keep_withdraw'):
                raise subprocess.CalledProcessError(1, [tool, *args])
            return subprocess.CompletedProcess(args, 0, b'')
        elif tool == 'gh':
            if '--input' in args:
                if settings.get('disconnect'):
                    raise ValueError('connection lost')
                return
            return subprocess.CompletedProcess(args, 0, json.dumps(settings['github'].pop(0)))
        else:
            raise ValueError(f'unexpected release service {tool} {args}')

    preparation.build_candidate = build
    publisher.measure_hosts = measure
    publisher.invoke = invoke
    publisher.catalog_env = dict
    publisher.catalog = lambda directory, *words: trace('catalog', *words)
    if op == 'cut':
        sys.argv = ['cut', '--state-dir', str(state), *args]
        if args[0] == 'record-decision':
            sys.stdin = io.StringIO(Path('decision.json').read_text())
        if settings.get('daemon'):
            import fcntl
            os.mkfifo('hold')
            with os.fdopen(os.open('hold', os.O_RDWR), 'wb'), (state / 'build.lock').open('a') as lock:
                cut['main']()
                fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return
        return cut['main']()
    if op == 'tag':
        return q.rolling_tag(args[0], time.time(), queue.channel_floor(json.loads(args[1])))
    if op == 'select':
        return cut['select'](q, 'canary', args[0], None, None)[1]['tag']
    if op == 'ready':
        return q.ready_canary(args[0], time.time(), *args[1:])[1]['commit']
    directory, request = q.get(args[0])
    if op == 'parallel':
        with ThreadPoolExecutor(2) as pool:
            jobs = [pool.submit(cut['promote'], q, directory, request, root / 'key', time.time()) for _ in range(2)]
            for job in jobs:
                job.result()
        return
    if op == 'locked':
        with ThreadPoolExecutor(1) as pool, q.lock('build'):
            pool.submit(cut['promote'], q, directory, request, root / 'key', time.time(),
                        prepare_missing=True).result(timeout=5)
        return
    ready = dict(candidate=queue.read_json(directory / 'candidate/candidate.json'))
    if op == 'darwin':
        return cut['require_darwin'](directory, request, ready)
    if op == 'stage':
        return publisher.github_stage(q, directory, request, ready)
    if op == 'publish':
        return publisher.github_publish(q, directory, request, ready)
    raise ValueError(op)


def fixture_command(service, argv, **data):
    import shutil

    effects = hdata.verify('fixture-command', service=service, argv=list(map(str, argv)), root=str(Path.cwd()), **data)
    if 'trace' in effects:
        trace(*effects['trace'], *([Path(effects['work']).is_dir()] if 'work' in effects else []))
    if path := effects.get('mkdir'):
        Path(path).mkdir()
    for src, dst in effects.get('copies', []):
        shutil.copyfile(src, dst)
    if 'write' in effects:
        path, report = effects['write']
        Path(path).write_text(json.dumps(report))
    for path, content in effects.get('produce', []):
        Path(path).parent.mkdir(parents=True, exist_ok=True)
        Path(path).write_text(content)
    if status := effects.get('status'):
        raise subprocess.CalledProcessError(status, argv)
    return subprocess.CompletedProcess(argv, 0, json.dumps(effects.get('stdout')))


def canary(op, args):
    import shutil
    from threading import Barrier
    import release_prepare
    from release_queue import read_json

    root = Path.cwd()
    if op == 'units':
        shutil.copytree(DIST.parents[1] / 'deploy/toolchain-canary', root / 'units')
        return
    settings = read_json(root / 'services.json', {})
    barrier = Barrier(len(release_prepare.TARGETS), timeout=5)

    def invoke(*command, **kwargs):
        compiler = kwargs.get('env', {}).get('HIRSEL')
        trace(*command, *([compiler] if compiler else []), path='commands')
        return fixture_command('canary', command, settings=settings)

    if op == 'host':
        return release_prepare.build_host(root, *args, root / 'work', root / 'release', invoke=invoke,
                                          docs_signing_key=root / 'signing.der')
    if op != 'linux-hosts':
        raise ValueError(op)

    tag, commit = args
    work = root / 'work/tick'
    if work.is_symlink() or (work.exists() and not work.is_dir()):
        work.unlink()
    elif work.exists():
        shutil.rmtree(work)
    release = work / 'release'
    release.mkdir(parents=True)
    docs_key = root / '.config/hirsel/hirsel-release-rolling.der'

    def smoke(checkout, target, version, workdir, releasedir, candidate, digest, run):
        trace(target, digest, (workdir / 'qualified.json').exists(), path='smoke-' + target)
        barrier.wait()
        if target == settings.get('reject'):
            raise subprocess.CalledProcessError(1, [target + '-smoke'])

    release_prepare.qualify_host = smoke
    try:
        for target in release_prepare.TARGETS:
            host_work = work / target
            trace('host', target, release.is_dir(), sorted(p.name for p in release.iterdir()), host_work.exists())
            release_prepare.build_host(root / 'origin', target, tag, host_work, release, invoke=invoke,
                                       rolling=True, docs_signing_key=docs_key)
        try:
            release_prepare.qualify(root / 'origin', tag, commit, work, release, rolling=True, invoke=invoke)
        finally:
            trace('qualified', (work / 'qualified.json').exists())
    finally:
        shutil.rmtree(work, ignore_errors=True)


def catalog(op, args):
    import io
    import release_record
    from types import SimpleNamespace

    release_record.archive_notices = lambda _: {'LICENSE': Path('source-license').read_bytes(),
                                                'licenses/NOTICES.md': b'Attribution'}
    release_record.git_material = lambda _: dict(root='a' * 64, path='core-packages/vendor/fixture',
                                                 sha256=hashlib.sha256(b'Git').hexdigest())
    product = hdata.release_product()
    root = Path.cwd()
    tool = Path(os.environ['HIRSEL_RELEASE_TOOL'])
    os.environ.update(HIRSEL_RELEASE_STATE=str(root / 'state'), XDG_STATE_HOME=str(root / 'state'),
                      XDG_CACHE_HOME=str(root / 'cache'))
    settings = json.loads(Path('services.json').read_text()) if Path('services.json').exists() else {}
    time.time = lambda: settings.get('now', 300)
    sign = runpy.run_path(str(DIST / 'sign-release'))['canary_mode']
    signing = sign.__globals__
    signing['TRUST'] = root

    if op == 'mac':
        return signing['macos_run_ref'](settings, *args)
    if op == 'jobs':
        return list(signing['required_jobs']().values())
    if op == 'check-workflows':
        return signing['check_workflow_jobs'](Path(args[0]) if args else None)
    if op == 'evidence':
        signing.update(api=settings['api'].__getitem__, receipt=lambda *words: trace(*words) or settings['receipt'])
        return signing['evidence'](args[0], args[1], int(args[2]))
    if op == 'product':
        return product
    if op == 'hourly':
        import release_decision
        return release_decision.hourly(json.loads(Path('qualified.json').read_bytes())['record'], args[0])
    if op == 'hourly-receipts':
        return hdata.query("hourly", directory=root, **json.loads(Path("hourly.json").read_bytes()))
    if op == 'hourly-ready':
        import release_decision
        import release_queue
        import shutil
        import tempfile
        with tempfile.TemporaryDirectory(dir=root) as raw:
            state = Path(raw)
            os.environ["HIRSEL_RELEASE_STATE"] = raw
            test = json.loads(Path("hourly.json").read_bytes())
            verdict = json.loads(Path("review.json").read_bytes())
            record = test["ready"]["candidate"]
            git = release_record.git_material(record["commit"])
            prior = release_decision.candidate_directory(verdict["tag"])
            current = release_decision.candidate_directory(record["tag"])
            prior.mkdir(mode=0o700, parents=True)
            current.mkdir(mode=0o700)
            write = release_queue.write_json
            write(state / "canary-holds.json", dict(enabled=True, holds=[], git_root=git["root"],
                                                    first_reviewed=verdict["tag"]))
            write(prior / "ready.json", dict(verification=verdict,
                                             candidate=dict(record, tag=verdict["tag"], published_at=1699999999)))
            write(prior / "promotion.json", dict(published_at=1700000012, installed_at=1700000015,
                                                 request_to_install_seconds=10, hosts=test["proof"]["install_run"]))
            write(current / "request.json", test["request"])
            write(current / "ready.json", dict(test["ready"], git_library=git))
            write(current / "qualified.json", test["proof"])
            shutil.copytree("candidate", current / "candidate")
            (current / "release").mkdir()
            shutil.copyfile("release/SHA256SUMS", current / "release/SHA256SUMS")
            return release_decision.hourly(record, "canary")
    if op == 'inventory':
        return hdata.inventory_at(product, args[0], Path('prefix'))
    if op == 'sign':
        return sign(['--tool', str(tool), *args])

    main = runpy.run_path(str(DIST / 'catalog'))['main']
    api = main.__globals__
    objects = root / 'store'

    class Store:
        def get(self, key, limit=None):
            path = objects / key
            if path.exists():
                body = path.read_bytes()
                return api['Object'](body, hashlib.sha256(body).hexdigest())

        def list(self, prefix):
            return [(prefix, obj.etag)] if (obj := self.get(prefix)) else []

        def put(self, key, body, *, previous=None, size=None, **kwargs):
            current = self.get(key)
            if previous != (current.etag if current else None):
                raise ValueError('concurrent write')
            if size is not None:
                body = body.read()
                if len(body) != size:
                    raise ValueError('wrong upload size')
            path = objects / key
            path.parent.mkdir(parents=True, exist_ok=True)
            trace('PUT', key)
            path.write_bytes(body)

    store = Store()

    def public(url, *, method='GET'):
        for base in (api['DOWNLOAD'], api['LIVE']):
            if url.startswith(base):
                key = url.removeprefix(base)
                trace(method, key)
                body = store.get(key).body
                if key == settings.get('corrupt'):
                    body = bytes([body[0] ^ 1]) + body[1:]
                return io.BytesIO(body)
        raise RuntimeError(url)

    api.update(R2=lambda *_: store, public=public, TRUST=root)

    def invoke(*words):
        sys.argv = ['catalog', *map(str, words)]
        main()

    if op == 'cli':
        return invoke('--tool', tool, *args)
    if op == 'publish':
        published = {}
        try:
            tag = args[0]
            key = root / args[1]
            envelope = root / 'record.json'
            envelope.unlink(missing_ok=True)
            trace('sign-release', 'canary', '--evidence')
            sign(['--evidence', str(root), '--tool', str(tool), '--key', str(key), '--output', str(envelope)])
            trace('catalog', '--tool', tool)
            invoke('--tool', tool, 'publish', tag, envelope, '--upload-from', root / 'release',
                   '--key', key, '--lifetime', 7 * 86400, '--retention', 14 * 86400)
            published[tag] = json.loads((root / 'qualified.json').read_text())['record']['published_at']
        finally:
            Path('published.json').write_text(json.dumps(published))
        return
    cat = api['Catalog'](store, tool, root, int(time.time()))
    cat.load_keys()
    channels = api['CHANNELS']
    if op == 'apply':
        return cat.apply({channels: (SimpleNamespace(etag=args[0]), json.loads(args[1]))})
    if op == 'current':
        key = api['pointer_path'](args[0])
        _, wire = cat.snapshot(key)
        pointer, record = cat.current(args[0], wire[args[0]] if key == channels else wire)
        return [pointer, record.digest, record.fields, record.body.decode()]
    if op == 'hosts':
        return cat.tag_record(args[0]).fields['hosts']
    record = cat.record(args[0], Path(args[1]).read_bytes())
    if op == 'write':
        return cat.write_record(record, linux_sums=args[2] if len(args) > 2 else None)
    if op == 'newer':
        return cat.newer(record, cat.record(args[0], Path(args[2]).read_bytes()))
    if op == 'promote':
        api['check_assets'] = lambda *a, **k: None
        return cat.promote(record, Path(args[2]), 60)
    if op == 'advance':
        pending = cat.plan(args[3:], record, int(args[2]), int(args[2]), Path('pointer.der'))
        return cat.apply(pending)
    if op == 'rolling':
        def ancestry(old, new):
            trace('ancestry', old, new)
            return False
        return cat.publish(record, Path(args[2]), lifetime=60, retention=120, ancestry=ancestry)
    raise ValueError(op)


def trace(*words, path='calls', **kwargs):
    with open(path, 'a') as calls:
        print(*(str(w).replace(str(Path.cwd()) + '/', '') for w in words), file=calls)


def kit(op, args):
    from contextlib import nullcontext
    import shutil
    import verified_kit as api

    root = Path.cwd()
    if op == 'freeze':
        return api.kit_tree(root / 'kit', freeze=True)
    if op == 'smoke':
        responses = iter(args)
        api.command = lambda *a, **kw: next(responses) if kw.get('capture') else None
        return api.kit_smoke(root / 'input', root, {})

    rev, consumer = args
    final = root / 'out' / rev

    def stage(_, destination, *_args):
        trace('build', final.exists())
        shutil.copytree('input', destination, symlinks=True)

    def verify(_, sha, staged, *_args):
        trace('verify', final.exists(), staged.is_dir())
        api.kit_tree(staged)
        return {'checks': {'packages': api.installed_packages(staged)}}

    def command(python, script, *words, **kwargs):
        trace(script, *words)
        if 'notices' in words:
            raise subprocess.CalledProcessError(2, [script, *words])

    api.source_at = lambda *_: nullcontext(root)
    api.command = command
    api.verify = verify
    if op == 'publish':
        api.build_kit = stage
    elif op != 'stale':
        raise ValueError(op)
    return api.publish(root, rev, root, consumer, root / 'out', root / 'cache')


def build_api():
    from unittest.mock import patch
    with patch.object(hdata, 'host_target', return_value='x86_64-unknown-linux-gnu'):
        return runpy.run_path(str(DIST / 'build'))['main'].__globals__


def build(op, args):
    import shutil
    from types import SimpleNamespace
    api = build_api()
    root = Path.cwd()
    images = Path(os.environ['FIXTURE_IMAGES'])
    if op == 'stamp':
        return api['stamp'](images, root / 'hirsel', 'stamp', args[0])

    def run(argv, **kwargs):
        if argv[0] == images:
            return subprocess.run(argv, **kwargs)
        return fixture_command('build', argv)

    def collect(action, prefix, target):
        files = hdata.file_inventory(prefix)
        trace(action, target, 'hirsel-build.json' in files)
        (prefix / 'notices').mkdir()
        (prefix / 'notices/manifest.json').write_text('notices')
        return {name: info['sha256'] for name, info in files.items()}

    def probe(name, compiler, work, env=None):
        trace(name, compiler.name, compiler.is_file(), work.is_dir(), 'QEMU_LD_PREFIX' in (env or {}))
        return []

    def release_images(work):
        (root / 'image-work').write_text(str(work.relative_to(root)))
        return images

    def assemble(out, kits, target):
        shutil.copytree('input', out)
        (root / 'kit-work').write_text(str(kits.relative_to(root)))
        if target == api['HOST_TARGET']:
            return out / 'hirsel'
        shutil.copyfile('builder', kits / 'hirsel')
        return kits / 'hirsel'

    api.update(subprocess=SimpleNamespace(run=run, check_output=lambda argv, **_: {
                   'rev-parse': 'a' * 40, 'status': (root / 'edits').read_text()}.get(argv[1], '')),
               assemble=assemble, release_images=release_images,
               check_programs=lambda _, kit, names: trace('programs', kit, len(names) > 0),
               inventory_at=lambda *_: {}, notices=collect,
               relocation_witness=lambda *a: probe('relocate', *a), baseline_cpu=lambda _: None)
    if op == 'floor':
        target = api['HOST_TARGET']
        api['PRODUCT']['hosts'][target]['linux_floor'] = {
            'glibc': '2.28', 'shared_libraries': ['libc.so.6'], 'interpreter': '/lib64/ld-linux-x86-64.so.2'}
        api['subprocess'] = subprocess
        api['check_glibc'](root / 'prefix')
        return
    if op == 'install':
        # The compiler under test installs itself, then its copy builds an Exec program.
        compiler = Path(os.environ['HIRSEL_BIN'])
        (root / 'prefix').mkdir()
        subprocess.run([compiler, 'core-product', '--install', 'prefix'], cwd=root, check=True)
        installed, work = (json.dumps(str(path)) for path in (root / 'prefix/hirsel', root))
        (root / 'exec.hdata').write_text(
            f'exec_v1.Policy(profiles: [("hirsel", Profile(image: {installed}, argv0: "hirsel", '
            f'args: [[Lit("--version")]], env: [], dirs: [("work", {work})]))])\n')
        subprocess.run([root / 'prefix/hirsel', 'lock', 'app', '--offline'], cwd=root, check=True)
        subprocess.run([root / 'prefix/hirsel', 'build', 'app', '--frozen', '--grant', 'Tasks', '--grant', 'Stdout',
                        '--grant', 'Exec=exec.hdata hirsel', '-o', 'launch'], cwd=root, check=True)
        return subprocess.check_output([root / 'launch', '--hirsel-exec=exec.hdata hirsel'], cwd=root, text=True)
    if op == 'witness':
        return api['witness'](root / 'input', args[0])
    if op != 'main':
        raise ValueError(op)
    api['ROOT'] = root / 'checkout'
    api['ROOT'].mkdir(mode=0o700)
    sys.modules['darwin_host'] = SimpleNamespace(TARGET='aarch64-apple-darwin')
    os.environ['RELEASE_TAG'] = args[0]
    sys.argv = ['build', *args[1:]]
    return api['main']()


def archive(op, args):
    import gzip
    import tarfile
    import release_prepare
    pack = runpy.run_path(str(DIST / 'pack-release'))
    prefix = Path('prefix')
    if op == 'qualify':
        root = Path.cwd()
        release_prepare.qualify(DIST.parents[1], args[0], args[1], root, root / 'release',
                                rolling=True,
                                builds={"host": {"commit": args[1], "target": "host", "assets": {args[2]: args[3]}}})
    elif op == 'chunks':
        with open(args[0], 'rb') as stream:
            return hashlib.sha256(b''.join(pack['final_chunks'](stream))).hexdigest()
    elif op == 'compare':
        return runpy.run_path(str(DIST / 'check-repro'))['compare_release'](Path(args[0]), prefix, Path(args[1]))
    elif op == 'jobs':
        return runpy.run_path(str(DIST / 'check-repro'))['check_std_jobs'](Path(args[0]).resolve(), Path(args[1]).resolve())
    elif op == 'contents':
        with tarfile.open(args[0], 'r|gz') as stream:
            return [[m.name, hashlib.sha256(stream.extractfile(m).read()).hexdigest() if m.isfile()
                     else m.linkname, m.mode] for m in stream]
    elif op == 'pack':
        return pack['pack'](prefix, Path(args[0]), Path('cache') if len(args) > 1 else None, 'x86')
    elif op == 'limit':
        return pack['MAX_HOST_ARCHIVE_BYTES']
    elif op == 'size':
        return pack['verify_archive_size'](Path(args[0]), args[1], limit=int(args[2]))
    elif op == 'asset':
        name, kind, target, cache, limit, *expanded = args
        pack['pack_asset'](prefix, Path(name), pack[kind], target, archive_cache=Path('cache') if cache else None,
                           limit=int(limit), expanded_limit=int(expanded[0]) if expanded else pack["MAX_HOST_EXPANDED_BYTES"])
        return len(gzip.decompress(Path(name).read_bytes()))
    elif op == 'docs':
        pack['verify_docs_sidecar'](prefix, json.loads(args[0]), args[1], require_signed=True,
                                    verifier=Path(args[2]) if len(args) > 2 else None)
    elif op == 'seed-programs':
        from tools.compiler_cycle import cache
        product = hdata.release_product()
        target, kit_target = args
        return {
            'cli': hdata.cli_programs(product, target),
            'seed': cache._each_program(hdata.compiler(), ('seed',), kit_target, hdata.ROOT),
        }
    elif op == 'stamp-programs':
        from tools.compiler_cycle import cache
        images = Path(os.environ['FIXTURE_IMAGES'])
        cache.stamp(images, Path(args[0]), 'stamp-programs', *args[1:])
    elif op == 'seed':
        target, commit, stage, out = args
        images = Path(os.environ['FIXTURE_IMAGES'])
        pack['pack_bootstrap'].__globals__['archive_notices'] = lambda _: {
            'LICENSE': b'Permission', 'licenses/NOTICES.md': b'Attribution'}
        pack['pack_bootstrap']('seed', target, commit, Path(stage), Path(out), images=images)
    elif op == 'verify-stage':
        from tools.compiler_cycle import cache
        target, stage = args
        images = Path(os.environ['FIXTURE_IMAGES'])
        return list(pack['verify_stage_programs'](Path(stage), target, images=images,
                                                  require_stage=cache.REQUIRED_STAGE_PROGRAMS))
    else:
        raise ValueError(op)


if __name__ == '__main__':
    import json
    import os
    from pathlib import Path
    import runpy
    import subprocess
    import sys

    SCRIPT = Path(__file__).resolve()
    DIST = SCRIPT.parents[1]
    sys.path.insert(0, str(DIST))
    import hdata
    if policy := os.environ.get('FIXTURE_POLICY'):
        hdata.policy = lambda _: Path(policy)
    if verifier := os.environ.get("FIXTURE_VERIFY"):
        hdata.verifier = lambda: Path(verifier)
    if fixture_images := os.environ.get("FIXTURE_IMAGES"):
        hdata.images = lambda: Path(fixture_images)
    from tools.compiler_cycle.errors import Refused
    try:
        if len(sys.argv) == 1 or sys.argv[1].startswith('--'):
            sys.exit(run_driver())
        group, op, *args = sys.argv[1:]
        from contextlib import redirect_stdout
        with redirect_stdout(sys.stderr):
            result = {'archive': archive, 'controller': controller, 'canary': canary, 'cut-tmp': cut_tmp,
                      'catalog': catalog, 'kit': kit, 'build': build}[group](op, args)
        if result is not None:
            print(json.dumps(result, separators=(',', ':')))
    except KeyboardInterrupt:
        sys.exit(130)
    except (ValueError, Refused, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
