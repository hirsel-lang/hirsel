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
            if not settings.get('defer_decimal') or '--bootstrap-format-cutover' not in args:
                raise ValueError('stranger refused')
            candidate = queue.read_json(args[args.index('--candidate') + 1] / 'candidate.json')
            host, = candidate['hosts']
            routes = {}
            for route, archive in [('curl', 'curl installed archive'), ('brew', 'Homebrew selected archive')]:
                steps = {name: dict(result='pass') for name in (
                    archive, 'hirsel --version', 'hirsel new app --place', 'hirsel test --all -j 2',
                    'hirsel dev', 'hirsel dev token', 'Chromium sign-in', 'Chromium save',
                    'Chromium read', 'hirsel check')}
                steps['hirsel add hirsel.ai/decimal@1.0.3'] = dict(
                    result='registry-deferred', observed='hirsel: hirsel.ai/decimal@1.0.3: no eligible release of '
                                                        'hirsel.ai/decimal@1: 1.0.3 is not published')
                routes[route] = steps
            if settings.get('dev_refused'):
                routes['curl']['hirsel dev']['result'] = 'fail'
            queue.write_json(args[args.index('--receipt') + 1], dict(
                result='registry-deferred', mode='staged', tag=candidate['tag'], commit=candidate['commit'],
                sums_sha256=candidate['sums_sha256'], target=host['host'], archive_sha256=host['sha256'],
                registry='https://pkg.hirsel.ai', routes=routes))
            return subprocess.CompletedProcess(args, 0)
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
    if op == 'parse-workflow':
        return signing['_parse_workflow_jobs'](Path(args[0]))
    if op == 'receipt-zip-bomb':
        import struct
        import zipfile
        expanded_size = int(args[0]) if args else 16385
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, 'w', compression=zipfile.ZIP_DEFLATED) as zf:
            info = zipfile.ZipInfo('qualified.json', date_time=(2026, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            zf.writestr(info, b'\x00' * expanded_size)
        raw = bytearray(buf.getvalue())
        assert len(raw) <= 65536
        # Spoof uncompressed_size in both the local file header and central directory header to 100.
        assert raw[0:4] == b'PK\x03\x04'
        raw[22:26] = struct.pack('<I', 100)
        cd = raw.index(b'PK\x01\x02')
        raw[cd + 24:cd + 28] = struct.pack('<I', 100)
        bomb = bytes(raw)
        with zipfile.ZipFile(io.BytesIO(bomb)) as check_zf:
            assert check_zf.namelist() == ['qualified.json']
            assert check_zf.infolist()[0].file_size == 100
        signing['api'] = lambda _path: {
            'artifacts': [{'id': 9, 'name': 'qualified-v1.2.3-attempt-1', 'expired': False, 'size_in_bytes': len(bomb)}]
        }
        signing['api_bytes'] = lambda _path: bomb
        return signing['receipt'](42, 'qualified-v1.2.3-attempt-1', '.github/workflows/release.yml',
                                  'refs/tags/v1.2.3', 'a' * 40)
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
        cache = Path(args[1]) if len(args) > 1 else None
        return pack['pack'](prefix, Path(args[0]), cache, 'x86')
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
        verifier = None
        if len(args) > 2:
            verifier = Path(os.environ['HIRSEL_RELEASE_TOOL']) if args[2] == 'release' else Path(args[2])
        pack['verify_docs_sidecar'](prefix, json.loads(args[0]), args[1], require_signed=True,
                                    verifier=verifier)
    elif op == 'docs-cli':
        proc = subprocess.run([sys.executable, '-B', str(DIST / 'pack-release'), *args],
                              capture_output=True, text=True)
        if proc.returncode != 0:
            raise ValueError((proc.stderr or proc.stdout).strip())
        return proc.stdout.strip()
    elif op == 'member-checks':
        import io
        import release_record

        def make_tar(members):
            path = Path('members.tar.gz')
            with tarfile.open(path, 'w:gz') as tf:
                for name, body, mode in members:
                    info = tarfile.TarInfo(name)
                    info.size = len(body)
                    info.mode = mode
                    tf.addfile(info, io.BytesIO(body))
            return path

        kind = args[0]
        if kind == 'valid-prefix':
            arc = make_tar([
                ('././bin/tool', b'#!/bin/sh\n', 0o755),
                ('././LICENSE', b'MIT\n', 0o644),
                ('././licenses/NOTICES.md', b'Attribution\n', 0o644),
            ])
            release_record.check_archive_executables(arc, ['bin/tool'])
            release_record.check_notices(arc, {'LICENSE': b'MIT\n', 'licenses/NOTICES.md': b'Attribution\n'})
            return 'ok'
        if kind == 'dup-exec-exact':
            arc = make_tar([('bin/tool', b'a', 0o755), ('bin/tool', b'b', 0o755)])
            release_record.check_archive_executables(arc, ['bin/tool'])
        elif kind == 'dup-exec-prefix':
            arc = make_tar([('./bin/tool', b'a', 0o755), ('././bin/tool', b'b', 0o755)])
            release_record.check_archive_executables(arc, ['bin/tool'])
        elif kind == 'dup-exec-empty-expected':
            arc = make_tar([('./a', b'1', 0o644), ('././a', b'2', 0o644)])
            release_record.check_archive_executables(arc, [])
        elif kind == 'dup-notice-prefix':
            arc = make_tar([
                ('LICENSE', b'MIT\n', 0o644),
                ('././LICENSE', b'OTHER\n', 0o644),
                ('licenses/NOTICES.md', b'Attribution\n', 0o644),
            ])
            release_record.check_notices(arc, {'LICENSE': b'MIT\n', 'licenses/NOTICES.md': b'Attribution\n'})
        elif kind == 'restrictive-exec':
            arc = make_tar([('bin/tool', b'#!/bin/sh\n', 0o500)])
            release_record.check_archive_executables(arc, ['bin/tool'])
        elif kind == 'restrictive-file':
            arc = make_tar([('LICENSE', b'MIT\n', 0o400)])
            release_record.check_notices(arc, {'LICENSE': b'MIT\n'})
        elif kind == 'restrictive-dir':
            path = Path('members.tar.gz')
            with tarfile.open(path, 'w:gz') as tf:
                info = tarfile.TarInfo('bin')
                info.type = tarfile.DIRTYPE
                info.mode = 0o700
                tf.addfile(info)
            release_record.check_archive_executables(path, [])
        elif kind == 'nonzero-owner':
            path = Path('members.tar.gz')
            with tarfile.open(path, 'w:gz') as tf:
                info = tarfile.TarInfo('bin/tool')
                info.size = 1
                info.mode = 0o755
                info.uid = 1000
                tf.addfile(info, io.BytesIO(b'x'))
            release_record.check_archive_executables(path, ['bin/tool'])
        else:
            raise ValueError(kind)
    elif op == 'normalized-modes':
        import stat
        import tempfile
        from unittest.mock import patch
        import release_record
        from tools.compiler_cycle import seed as seed_mod

        def check_tar_members(arc_path):
            count = 0
            with tarfile.open(arc_path, 'r:gz') as tf:
                for m in tf.getmembers():
                    if m.uid != 0 or m.gid != 0 or m.uname != '' or m.gname != '':
                        raise ValueError(f'{arc_path.name}:{m.name} non-normalized owner')
                    mode = m.mode & 0o7777
                    if (mode & 0o444) != 0o444:
                        raise ValueError(f'{arc_path.name}:{m.name} not world-readable: {oct(mode)}')
                    if m.isdir():
                        if mode != 0o755 or (mode & 0o555) != 0o555:
                            raise ValueError(f'{arc_path.name}:{m.name} dir mode {oct(mode)}')
                    elif m.issym():
                        if mode not in (0o755, 0o777):
                            raise ValueError(f'{arc_path.name}:{m.name} link mode {oct(mode)}')
                    elif m.isreg():
                        expected = 0o755 if (mode & 0o111) else 0o644
                        if mode != expected:
                            raise ValueError(f'{arc_path.name}:{m.name} reg mode {oct(mode)} != {oct(expected)}')
                    count += 1
            if count == 0:
                raise ValueError(f'{arc_path.name} is empty')

        def check_extracted_tree(root_dir, *, check_root=True):
            paths = [root_dir, *root_dir.rglob('*')] if check_root else list(root_dir.rglob('*'))
            for path in paths:
                st = path.lstat()
                if stat.S_ISLNK(st.st_mode):
                    continue
                mode = stat.S_IMODE(st.st_mode)
                if (mode & 0o444) != 0o444:
                    raise ValueError(f'extracted {path} not world-readable: {oct(mode)}')
                if stat.S_ISDIR(st.st_mode):
                    if mode != 0o755 or (mode & 0o555) != 0o555:
                        raise ValueError(f'extracted dir {path} mode {oct(mode)}')
                elif stat.S_ISREG(st.st_mode):
                    expected = 0o755 if (mode & 0o111) else 0o644
                    if mode != expected:
                        raise ValueError(f'extracted file {path} mode {oct(mode)} != {oct(expected)}')

        commit = '0' * 40
        with tempfile.TemporaryDirectory() as raw:
            td = Path(raw).resolve()
            stage = td / 'stage'
            (stage / 'bin').mkdir(parents=True)
            (stage / 'core-packages').mkdir(parents=True)
            (stage / 'toolchain/libexec/hirsel').mkdir(parents=True)
            (stage / 'hirsel').write_bytes(b'#!/bin/sh\necho hi\n')
            (stage / 'toolchain/libexec/hirsel/tool').write_bytes(b'#!/bin/sh\necho tool\n')
            (stage / 'revision').write_bytes((commit + '\n').encode())
            (stage / 'hirsel-build.json').write_bytes(b'{"v":1}\n')
            (stage / 'core-packages/std.hpkg').write_bytes(b'pkg\n')
            # Force restrictive 0700/0500/0400/0600 modes across the source tree.
            os.chmod(stage / 'hirsel', 0o500)
            os.chmod(stage / 'toolchain/libexec/hirsel/tool', 0o700)
            os.chmod(stage / 'revision', 0o400)
            os.chmod(stage / 'hirsel-build.json', 0o600)
            os.chmod(stage / 'core-packages/std.hpkg', 0o400)
            os.chmod(stage / 'bin', 0o700)
            os.chmod(stage / 'core-packages', 0o700)
            os.chmod(stage / 'toolchain/libexec/hirsel', 0o700)
            os.chmod(stage / 'toolchain/libexec', 0o700)
            os.chmod(stage / 'toolchain', 0o700)
            os.chmod(stage, 0o700)

            gnu_out = td / 'gnu.tar.gz'
            py_out = td / 'py.tar.gz'
            seed_out = td / 'seed.tar.gz'
            pack['pack'](stage, gnu_out, None, 'x86_64-unknown-linux-gnu')
            pack['_pack_deterministic_tar_gz'](stage, py_out)
            notices = {'LICENSE': b'MIT\n', 'licenses/NOTICES.md': b'Notice\n'}
            pb_globals = pack['pack_bootstrap'].__globals__
            orig_notices = pb_globals['archive_notices']
            orig_verify = pb_globals['verify_stage_programs']
            try:
                pb_globals['archive_notices'] = lambda _c: notices
                pb_globals['verify_stage_programs'] = lambda _s, _t, **kw: ('toolchain/libexec/hirsel/tool',)
                pack['pack_bootstrap']('seed', 'x86_64-unknown-linux-gnu', commit, stage, seed_out)
            finally:
                pb_globals['archive_notices'] = orig_notices
                pb_globals['verify_stage_programs'] = orig_verify

            for arc in (gnu_out, py_out, seed_out):
                check_tar_members(arc)
                release_record.check_archive_executables(arc, ['hirsel', 'toolchain/libexec/hirsel/tool'])
                ext = td / f'ext-{arc.stem}'
                ext.mkdir(mode=0o755)
                old_mask = os.umask(0o022)
                try:
                    subprocess.run(['tar', '-xzf', str(arc), '-C', str(ext)], check=True)
                finally:
                    os.umask(old_mask)
                check_extracted_tree(ext)

            # Verify seed.py unpacked_seed preserves clean 0755/0644 modes even under umask 0002.
            pin = {
                'archive_sha256': hashlib.sha256(seed_out.read_bytes()).hexdigest(),
                'executable_sha256': hashlib.sha256((stage / 'hirsel').read_bytes()).hexdigest(),
            }
            old_mask = os.umask(0o002)
            try:
                with patch.object(seed_mod, 'check_seed_image', lambda *a, **k: None):
                    with seed_mod.unpacked_seed(seed_out, pin, scratch=td) as unpacked_hirsel:
                        check_extracted_tree(unpacked_hirsel.parent, check_root=False)
            finally:
                os.umask(old_mask)
            return 'ok'
    elif op == 'pack-fallback-repro':
        import tempfile
        kind, target = args
        with tempfile.TemporaryDirectory() as raw:
            td = Path(raw)
            tree = td / 'tree'
            (tree / 'bin').mkdir(parents=True)
            (tree / 'bin/tool').write_bytes(b'#!/bin/sh\necho hi\n')
            os.chmod(tree / 'bin/tool', 0o775)
            (tree / 'data.txt').write_bytes(b'hello world\n')
            os.chmod(tree / 'data.txt', 0o664)
            os.symlink('tool', tree / 'bin/link')
            os.chmod(tree, 0o775)
            out1, out2 = td / 'one.tar.gz', td / 'two.tar.gz'
            old_tar_opt, old_gzip = os.environ.get('TAR_OPTIONS'), os.environ.get('GZIP')
            try:
                os.environ['TAR_OPTIONS'] = '--invalid-poisoned-option'
                os.environ['GZIP'] = '-9 --invalid-poisoned-option'
                pack['pack_asset'](tree, out1, pack[kind], target, archive_cache=None, limit=1048576)
                os.utime(tree / 'data.txt', (1700000100, 1700000100))
                os.utime(tree / 'bin/tool', (1700000200, 1700000200))
                os.chmod(tree / 'data.txt', 0o666)
                os.environ['TAR_OPTIONS'] = '--verbose'
                os.environ['GZIP'] = '-1'
                pack['pack_asset'](tree, out2, pack[kind], target, archive_cache=None, limit=1048576)
            finally:
                if old_tar_opt is None:
                    os.environ.pop('TAR_OPTIONS', None)
                else:
                    os.environ['TAR_OPTIONS'] = old_tar_opt
                if old_gzip is None:
                    os.environ.pop('GZIP', None)
                else:
                    os.environ['GZIP'] = old_gzip
            b1, b2 = out1.read_bytes(), out2.read_bytes()
            if b1 != b2:
                raise ValueError('fallback pack_asset output is not deterministic')
            with tarfile.open(out1, 'r:gz') as tf:
                for member in tf.getmembers():
                    if member.uid != 0 or member.gid != 0 or member.mtime != 0:
                        raise ValueError(f'non-normalized tar metadata on {member.name}')
                    if not member.issym() and (member.mode & 0o022):
                        raise ValueError(f'unsafe tar mode {oct(member.mode)} on {member.name}')
            return 'ok'
    elif op == 'validate-install':
        import base64
        import tempfile
        mode = args[0]
        tag = 'v1.2.3'
        target = 'x86_64-unknown-linux-gnu'
        archive_name = f'hirsel-{tag}-{target}.tar.gz'
        archive_sha = hashlib.sha256(b'linux-archive').hexdigest()
        other_sha = hashlib.sha256(b'other-archive').hexdigest()
        mac_sha = hashlib.sha256(b'mac-archive').hexdigest()
        launcher_body = b'#!/bin/sh\nprintf "hirsel 1.2.3 (0123456789)\\n"\n'
        launcher_sha = hashlib.sha256(launcher_body).hexdigest()
        with tempfile.TemporaryDirectory() as raw:
            td = Path(raw)
            mock_bin = td / 'bin'
            assets = td / 'assets'
            home = td / 'home'
            mock_bin.mkdir()
            assets.mkdir()
            home.mkdir()
            (mock_bin / 'uname').write_text(
                '#!/bin/sh\ncase "$1" in -s) echo Linux;; -m) echo x86_64;; *) exit 1;; esac\n'
            )
            os.chmod(mock_bin / 'uname', 0o755)
            (mock_bin / 'gh').write_text(
                '#!/bin/sh\nset -eu\nshift 3\ndir=""\nwhile [ "$#" -gt 0 ]; do\n'
                '  case "$1" in\n'
                '    --repo) shift 2;;\n'
                '    --dir) dir=$2; shift 2;;\n'
                '    -p) name=$2; shift 2\n'
                '        [ -f "$MOCK_ASSETS/$name" ] || exit 1\n'
                '        cp "$MOCK_ASSETS/$name" "$dir/$name";;\n'
                '    *) shift;;\n'
                '  esac\ndone\n'
            )
            os.chmod(mock_bin / 'gh', 0o755)
            has_darwin = mode in ('dual-inventory', 'mutated-dual-inventory', 'missing-macos-sums')
            hosts = [{
                'host': target,
                'name': archive_name,
                'sha256': archive_sha,
                'assets': [{'role': 'launcher', 'name': f'hirsel-launcher-{target}', 'sha256': launcher_sha}],
            }]
            if has_darwin:
                hosts.append({
                    'host': 'aarch64-apple-darwin',
                    'name': f'hirsel-{tag}-aarch64-apple-darwin.tar.gz',
                    'sha256': mac_sha,
                    'assets': [{'role': 'launcher', 'name': 'hirsel-launcher-aarch64-apple-darwin', 'sha256': launcher_sha}],
                })
            installer_body = (
                '#!/bin/sh\nset -eu\n'
                'mkdir -p "$HIRSEL_INSTALL_DIR/.install" "$HIRSEL_INSTALL_DIR/bin" '
                f'"$HIRSEL_INSTALL_DIR/toolchains/{tag}/{target}/{archive_sha}"\n'
                'cp "$MOCK_ASSETS/default.json" "$HIRSEL_INSTALL_DIR/.install/default.json"\n'
                'cp "$MOCK_ASSETS/record.json" "$HIRSEL_INSTALL_DIR/.install/record-$(cat "$MOCK_ASSETS/record.sha").json"\n'
                'cp "$MOCK_ASSETS/launcher" "$HIRSEL_INSTALL_DIR/bin/hirsel"\n'
                'chmod 755 "$HIRSEL_INSTALL_DIR/bin/hirsel"\n'
            ).encode()
            installer_sha = hashlib.sha256(installer_body).hexdigest()
            linux_sums = (
                f'{installer_sha}  install.sh\n'
                f'{archive_sha}  {archive_name}\n'
                f'{other_sha}  hirsel-{tag}-aarch64-unknown-linux-gnu.tar.gz\n'
            ).encode()
            macos_sums = f'{mac_sha}  hirsel-{tag}-aarch64-apple-darwin.tar.gz\n'.encode()
            signed_sums = linux_sums + macos_sums if has_darwin else linux_sums
            payload = json.dumps({
                'schema': 3,
                'tag': tag,
                'commit': 'a' * 40,
                'published_at': 1700000000,
                'sums_sha256': hashlib.sha256(signed_sums).hexdigest(),
                'hosts': hosts,
            }, separators=(',', ':')).encode()
            rec_sha = hashlib.sha256(payload).hexdigest()
            (assets / 'install.sh').write_bytes(installer_body)
            (assets / 'launcher').write_bytes(launcher_body)
            (assets / 'default.json').write_text(json.dumps({'record': rec_sha}))
            (assets / 'record.sha').write_text(rec_sha)
            (assets / 'record.json').write_text(json.dumps({'payload': base64.b64encode(payload).decode()}))
            if mode in ('mutated-linux-only', 'mutated-dual-inventory'):
                # Host archive and install.sh lines still match; only another line is tampered.
                tampered_sha = hashlib.sha256(b'tampered-other-archive').hexdigest()
                linux_sums = (
                    f'{installer_sha}  install.sh\n'
                    f'{archive_sha}  {archive_name}\n'
                    f'{tampered_sha}  hirsel-{tag}-aarch64-unknown-linux-gnu.tar.gz\n'
                ).encode()
            (assets / 'SHA256SUMS').write_bytes(linux_sums)
            if has_darwin and mode != 'missing-macos-sums':
                (assets / 'SHA256SUMS-macos').write_bytes(macos_sums)
            env = dict(os.environ, HOME=str(home), MOCK_ASSETS=str(assets),
                       PATH=f'{mock_bin}:{os.environ["PATH"]}')
            for var in ('HIRSEL_RELEASE_DIR', 'HIRSEL_CANDIDATE', 'HIRSEL_VALIDATION_RECEIPT'):
                env.pop(var, None)
            proc = subprocess.run(['sh', str(DIST / 'validate-install'), tag],
                                  capture_output=True, text=True, env=env)
            if proc.returncode != 0:
                raise ValueError((proc.stderr or proc.stdout).strip())
            return proc.stdout.strip()
    elif op == 'check-installer-prev-tag':
        import tempfile
        raw_json = args[0]
        with tempfile.TemporaryDirectory() as raw:
            td = Path(raw)
            release = td / 'release'
            candidate = td / 'candidate'
            (candidate / 'release').mkdir(parents=True)
            release.mkdir()
            (candidate / 'previous.json').write_text(raw_json)
            recorded = td / 'recorded'
            stub_hirsel = td / 'hirsel'
            stub_hirsel.write_text(
                '#!/bin/sh\nset -eu\nout=""\nwhile [ "$#" -gt 0 ]; do\n'
                '  if [ "$1" = -o ]; then out=$2; shift 2; else shift; fi\ndone\n'
                f'cat > "$out" <<\'EOF\'\n#!/bin/sh\nprintf \'%s\\n\' "$@" > "{recorded}"\nEOF\n'
                'chmod 755 "$out"\n'
            )
            os.chmod(stub_hirsel, 0o755)
            env = dict(os.environ, HIRSEL_BIN=str(stub_hirsel))
            proc = subprocess.run(
                ['sh', str(DIST / 'check-installer'), '--qualify', 'v1.2.3', str(release), str(candidate)],
                capture_output=True, text=True, env=env,
            )
            if proc.returncode != 0:
                raise ValueError((proc.stderr or proc.stdout).strip())
            lines = recorded.read_text().splitlines()
            # gate args: --hirsel-exec=... --qualify <work> <candidate> <prev_tag> <tag> <host>
            return lines[4]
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
