"""Run the Hirsel release cases against the Python controller with local services."""
import hashlib
import time


def run_driver():
    import os
    import shutil
    import tempfile

    compiler = shutil.which(os.environ.get('HIRSEL_BIN') or os.environ['HIRSEL'])
    selection = sys.argv[2:] if sys.argv[1:2] != ['--catalog'] else ['catalog']
    with tempfile.TemporaryDirectory() as raw:
        scratch = Path(raw).resolve()
        work = scratch / 'work'
        work.mkdir()
        shutil.copytree(DIST / 'ready', scratch / 'ready')
        profiles = []
        env = dict(PATH='/usr/bin:/bin', HOME=str(work), TMPDIR=str(work), GIT_CONFIG_NOSYSTEM='1')
        env['HIRSEL_BIN'] = str(Path(compiler).resolve())
        if cache := os.environ.get('HIRSEL_CACHE_DIR'):
            env['HIRSEL_CACHE_DIR'] = cache
        if git := os.environ.get('HIRSEL_TEST_GIT'):
            tree = Path(git).resolve()
            env.update(PATH=str(tree / 'bin') + os.pathsep + os.defpath,
                       GIT_EXEC_PATH=str(tree / 'libexec/git-core'),
                       GIT_TEMPLATE_DIR=str(tree / 'share/git-core/templates'))
        for role in ('AUTHOR', 'COMMITTER'):
            env[f'GIT_{role}_NAME'] = 'Fixture'
            env[f'GIT_{role}_EMAIL'] = 'fixture@example.invalid'
        if selection and any(name.startswith('catalog') for name in selection[0].split(',')):
            release = Path(os.environ['HIRSEL_RELEASE_TOOL']).resolve(strict=True)
            env['HIRSEL_RELEASE_TOOL'] = str(release)
            for name in ('corpus.json', 'oracle.json'):
                shutil.copyfile(DIST.parent / 'distribution/fixtures' / name, work / name)
            if selection == ['catalog'] or 'catalog_assets' in selection[0]:
                import hcfg
                os.environ['HIRSEL_BIN'] = env['HIRSEL_BIN']
                env['FIXTURE_POLICY'] = str(hcfg.policy())
        if not selection or any(name.startswith('build_') for name in selection[0].split(',')):
            os.environ['HIRSEL_BIN'] = env['HIRSEL_BIN']
            env['FIXTURE_IMAGES'] = str(build_api()['release_images'](scratch))
        bindings = ','.join(f'("{k}",Fixed({json.dumps(v)}))' for k, v in env.items())
        commands = {
            'fixture': f'[[Lit("-I"),Lit("-B"),Lit({json.dumps(str(SCRIPT))}),Rest]]',
            'git': '[[Lit("-C"),Lit("origin"),Rest],'
                   '[Lit("-C"),Lit(".local/share/hirsel-canary/checkout"),Lit("rev-parse"),Lit("HEAD")]]',
            'tar': '[[Lit("-xzf"),Lit("three"),Lit("-C"),Lit("unsealed")]]',
            'chmod': '[[Lit("755"),Any],[Lit("660"),Any],[Lit("600"),Any],[Lit("700"),Any],[Lit("555"),Any]]',
            'ln': '[[Lit("-s"),Lit("ld.lld"),Lit("prefix/bin/ld")],'
                  '[Lit("hirsel"),Lit("original")],[Lit("other"),Lit("kit/file")],'
                  '[Lit("-s"),Lit("../other"),Lit("kit/link")],'
                  '[Lit("-s"),Lit("../hirsel"),Lit("input/bin/hirsel")]]',
        }
        if 'HIRSEL_RELEASE_TOOL' in env:
            commands['release'] = '[[Lit("authorize"),Rest],[Lit("check-core"),Rest],[Lit("sign-record"),Rest],' \
                                  '[Lit("verify-record"),Rest],[Lit("sign-pointer"),Rest]]'
        for name, arguments in commands.items():
            tool = {'fixture': sys.executable, 'release': env.get('HIRSEL_RELEASE_TOOL')}.get(name)
            tool = tool or shutil.which(name, path=env['PATH'])
            path = Path(tool).resolve(strict=True)
            with path.open('rb') as stream:
                digest = hashlib.file_digest(stream, 'sha256').hexdigest()
            profiles.append(f'("{name}",Profile(image:{json.dumps(str(path))},sha256:"{digest}",'
                            f'argv0:{json.dumps(str(path))},args:{arguments},env:[{bindings}],'
                            f'dirs:[("work",{json.dumps(str(work))})]))')
        (scratch / 'exec.hcfg').write_text('exec_v1.Policy(profiles:[' + ','.join(profiles) + '])\n')
        grant = 'exec.hcfg ' + ','.join(commands)
        subprocess.run([compiler, 'build', 'ready', '--frozen', '--grant', 'Tasks', '--grant', 'Stderr',
                        '--grant', 'Stdout', '--grant', 'Exec=' + grant, '--dir', work, '-o', 'check'],
                       cwd=scratch, check=True)
        return subprocess.call([scratch / 'check', '--hirsel-exec=' + grant, SCRIPT, *selection], cwd=scratch)


def controller(op, args):
    """Expose the release controller with all external services confined to the fixture."""
    import os
    import io
    import shutil
    from concurrent.futures import ThreadPoolExecutor
    import release_prepare as preparation
    import release_publish as publisher
    import release_queue as queue
    from release_failure import remember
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

    def log(*words):
        with open('calls', 'a') as calls:
            print(*(str(w).replace(str(root) + '/', '') for w in words), file=calls)

    def build(q, directory, request, **kwargs):
        log('build', request['commit'])
        fault = settings.get('build')
        if fault == 'interrupt':
            raise KeyboardInterrupt
        if fault == 'failure':
            remember(directory / 'failure-gates.json', repo, request['commit'], 'build',
                     'stale call', ['compiler/front.hirsel'])
            raise ValueError('stale call')
        checkout = preparation.checkout_at(q, 'checkout-x86-64', request['commit'])
        gates = preparation.gates(directory, request, checkout)
        release = directory / 'release'
        release.mkdir()
        asset = release / 'kit.tar.gz'
        asset.write_bytes(b'fixture')
        sums = release / 'SHA256SUMS'
        sums.write_text(f'{sha(asset)}  {asset.name}\n')
        candidate = dict(tag=request['tag'], commit=request['commit'], sums_sha256=sha(sums),
                         hosts=settings.get('hosts', []), published_at=1)
        candidate['class'] = request['kind']
        (directory / 'candidate').mkdir()
        queue.write_json(directory / 'candidate/candidate.json', candidate)
        return dict(candidate=candidate, gates=gates)

    def measure(*args, public):
        log('measure', public)
        if settings.get('interrupt_install'):
            raise ValueError('interrupted install')
        return settings['hosts_done']

    def invoke(command, *args, **kwargs):
        tool = Path(command).name
        log(tool, *args)
        if tool == 'stranger-cold-start':
            raise ValueError('stranger refused')
        if tool == 'sign-release' and args[0] == 'prepare-macos':
            shutil.copytree('mac', args[-1])
            return subprocess.CompletedProcess(args, 0, Path('receipt.json').read_text())
        if tool == 'sign-release' and args[0] == 'canary':
            args[-1].write_bytes(b'envelope')
        elif args[0] == 'sign-record':
            kwargs['stdout'].write(b'envelope')
        elif args[0] == 'inspect-record':
            record = queue.read_json(args[-1].parent / 'candidate/candidate.json')
            return subprocess.CompletedProcess(args, 0, json.dumps(dict(record=record)))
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
    publisher.catalog = lambda directory, *words: log('catalog', *words)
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
    if op == 'stable':
        proof = queue.read_json(q.candidates / args[0] / 'ready.json')['verification']
        subprocess.run([sys.executable, '-B', DIST / 'release_decision.py'], check=True,
                       env=dict(os.environ, GITHUB_REF_NAME=args[0], GITHUB_SHA=args[1],
                                RELEASE_DECISION=json.dumps(proof)))
        return
    if op == 'tag':
        return q.rolling_tag(args[0], time.time(), queue.channel_floor(json.loads(args[1])))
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
        cut['require_darwin'](directory, request, ready)
        return publisher.prerelease_payload(directory, ready)
    if op == 'stage':
        return publisher.github_stage(q, directory, request, ready)
    if op == 'publish':
        return publisher.github_publish(q, directory, request, ready)
    raise ValueError(op)


def canary(op, args):
    import os
    import shutil
    from threading import Barrier
    import linux_cut

    root = Path.cwd()
    os.environ.update(HOME=str(root), TMPDIR=str(root / 'tmp'), HIRSEL_CANARY_PUBLISH='0',
                      HIRSEL_CANARY_REPOSITORY=str(root / 'origin'), HIRSEL_RELEASE_STATE=str(root / 'state'))
    main = runpy.run_path(str(DIST / 'canary'))['main']
    api = main.__globals__
    settings = api['read_json'](root / 'services.json', {})
    time.time = lambda: 1700000020
    barrier = Barrier(len(linux_cut.TARGETS), timeout=5)

    def log(*words, path='calls', **kwargs):
        with open(path, 'a') as calls:
            print(*(str(w).replace(str(root) + '/', '') for w in words), file=calls)

    def invoke(*command, **kwargs):
        tool = str(command[0])
        compiler = kwargs.get('env', {}).get('HIRSEL')
        log(*command, *([compiler] if compiler else []), path='commands')
        if tool == 'python3' and command[1] == 'tools/toolchain-dist/release-gates':
            log('gate', command[command.index('--tag') + 1], command[command.index('--work') + 1].is_dir())
            if 'failure' in settings:
                api['write_json'](command[command.index('--failure') + 1], settings['failure'])
            if 'exit' in settings:
                raise subprocess.CalledProcessError(settings['exit'], command)
        elif tool == 'tools/toolchain-dist/build' and '--output' in command:
            log('bundle', command[command.index('--linux-target') + 1])
            if 'report' in settings:
                api['write_json'](command[command.index('--buck-report') + 1], settings['report'])
                raise subprocess.CalledProcessError(1, command)
            command[command.index('--output') + 1].mkdir()
        elif command[1] == 'uquery':
            return subprocess.CompletedProcess(command, 0, json.dumps(settings['inputs']))
        elif tool == linux_cut.BUCK:
            outputs = {'sysroot': 'sysroot'} if '--target-platforms' not in command else {
                'root' + label: str(root / 'helper') for label in linux_cut.HELPERS}
            return subprocess.CompletedProcess(command, 0, json.dumps(outputs))
        elif tool == 'tools/toolchain-dist/candidate':
            directory = command[6]
            directory.mkdir()
            shutil.copyfile('sealed.json', directory / 'candidate.json')
        elif not (tool.endswith('llvm-strip') or '--check-glibc' in command or
                  tool in ('tools/toolchain-dist/pack-release', 'tools/sdk-dist/build.sh')):
            raise RuntimeError(command)

    def smoke(checkout, target, tag, work, release, candidate, digest, invoke):
        log(target, digest, (work / 'qualified.json').exists(), path='smoke-' + target)
        barrier.wait()
        if target == settings.get('reject'):
            raise subprocess.CalledProcessError(1, [target + '-smoke'])

    def qualify(*words, **kwargs):
        try:
            linux_cut.qualify(*words, invoke=invoke, **kwargs)
        finally:
            log('qualified', (api['WORK'] / 'qualified.json').exists())

    def host(checkout, target, tag, work, release, **kwargs):
        log('host', target, release.is_dir(), sorted(p.name for p in release.iterdir()), work.exists())
        linux_cut.build_host(checkout, target, tag, work, release, **kwargs)

    def build(tag, commit, work, timings):
        log('build', commit)
        if 'stop' in settings:
            raise api['Red'](settings['stop'])
        shutil.copytree(root / commit, work)
        return work / api['HOST']

    def publish(tag, source, verifier, published):
        log('publish', tag, sorted(p.name for p in (source / 'release').iterdir()), verifier.read_text())

    def refuse(*words):
        raise RuntimeError('unexpected signing request')

    if op == 'host':
        return linux_cut.build_host(root, *args, root / 'work', root / 'release', invoke=invoke,
                                    docs_signing_key=root / 'signing.der')
    run = api['run']

    def local(*words, **kwargs):
        if words[0] != 'git':
            raise RuntimeError(words)
        return run(*words, stdout=subprocess.DEVNULL, **kwargs)

    api['run'] = log if op == 'install' else local
    if 'stop' in settings or settings.get('prepared'):
        api['build'] = build
    linux_cut.qualify_host = smoke
    api.update(mem_available=lambda: 10**12, in_checkout=invoke, build_host=host, qualify=qualify,
               sign_record=refuse, sign_pointers=refuse, publish=publish, maintain=lambda *_: None,
               nightly_age=lambda _: 0)
    sys.argv = ['canary', op, *args]
    return main()


def catalog(op, args):
    import io
    import os
    from types import SimpleNamespace
    import hcfg

    root = Path.cwd()
    tool = Path(os.environ['HIRSEL_RELEASE_TOOL'])
    os.environ.update(HIRSEL_RELEASE_STATE=str(root / 'state'), XDG_STATE_HOME=str(root / 'state'),
                      XDG_CACHE_HOME=str(root / 'cache'))
    if policy := os.environ.get('FIXTURE_POLICY'):
        hcfg.policy = lambda _: Path(policy)
    settings = json.loads(Path('services.json').read_text()) if Path('services.json').exists() else {}
    time.time = lambda: settings.get('now', 300)
    sign = runpy.run_path(str(DIST / 'sign-release'))['canary_mode']
    signing = sign.__globals__
    signing['TRUST'] = root

    def log(*words):
        with open('calls', 'a') as calls:
            print(*words, file=calls)

    if op == 'hosted':
        env = dict(os.environ, GITHUB_REF_NAME=args[0], GITHUB_SHA=args[1],
                   RELEASE_DECISION=Path('decision.json').read_text())
        subprocess.run([sys.executable, '-B', DIST / 'release_decision.py'], env=env, check=True)
        return
    if op == 'mac':
        return signing['macos_run_ref'](settings, *args)
    if op == 'evidence':
        def receipt(*words):
            log(*words)
            return settings['receipt']
        jobs = [dict(name=name, head_sha=args[1], conclusion=settings['jobs'].get(name, 'success'))
                for name in signing['required_jobs']().values()]
        signing.update(api=lambda _: settings['run'], attempt_jobs=lambda _: jobs, receipt=receipt)
        return signing['evidence'](args[0], args[1], int(args[2]))
    if op == 'archives':
        from fixtures.synthetic_releases import write_release
        write_release(Path('release'), args[0], args[1:])
        return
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
            log('PUT', key)
            path.write_bytes(body)

    store = Store()

    def public(url, *, method='GET'):
        for base in (api['DOWNLOAD'], api['LIVE']):
            if url.startswith(base):
                key = url.removeprefix(base)
                log(method, key)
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
        publish = runpy.run_path(str(DIST / 'canary'))['publish']

        def run(python, script, *words, **kwargs):
            log(script.name, *words[:2])
            if script.name == 'sign-release' and words[0] == 'canary':
                return sign(list(map(str, words[1:])))
            if script.name == 'catalog' and words[:2] == ('--tool', tool):
                return invoke(*words)
            raise RuntimeError(script)

        publish.__globals__.update(KEY=root / args[1], catalog_env=dict, run=run)
        published = {}
        try:
            publish(args[0], root, tool, published)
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
            log('ancestry', old, new)
            return False
        return cat.publish(record, Path(args[2]), lifetime=60, retention=120, ancestry=ancestry)
    raise ValueError(op)


def trace(*words):
    with open('calls', 'a') as calls:
        print(*(str(w).replace(str(Path.cwd()) + '/', '') for w in words), file=calls)


def kit(op, args):
    from contextlib import nullcontext
    import shutil
    import verified_kit as api

    root = Path.cwd()
    if op == 'root':
        return str(root)
    if op == 'freeze':
        return api.kit_tree(root / 'kit', freeze=True)
    if op == 'definitions':
        return api.test_definitions(json.loads(args[1]), args[0], expected=set(args[2:]) or None)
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
    import hcfg
    from unittest.mock import patch
    hosts = {'x86_64-unknown-linux-gnu': {'platform': 'Linux-x86_64'},
             'aarch64-unknown-linux-gnu': {'platform': 'Linux-aarch64'}}
    with (patch.object(hcfg, 'release_product', return_value={'hosts': hosts}),
          patch.object(hcfg, 'host_target', return_value=next(iter(hosts)))):
        return runpy.run_path(str(DIST / 'build'))['main'].__globals__


def build(op, args):
    import hcfg
    import os
    import shutil
    from types import SimpleNamespace
    api = build_api()
    root = Path.cwd()
    images = Path(os.environ['FIXTURE_IMAGES'])
    if op == 'stamp':
        return api['stamp'](images, root / 'hirsel', args[0], darwin=False)

    def run(argv, **kwargs):
        if argv[0] == images:
            return subprocess.run(argv, **kwargs)
        if argv[0] == 'python3':
            return trace(*argv)
        producer, command, prefix, *rest = argv
        trace(producer, command, prefix, *rest[1:3] if command == 'platform-pack' else [])
        for name in ('hirsel', 'hirsel-build.json'):
            shutil.copyfile(prefix / name, command + '-' + name)
        dest = prefix / {'platform-pack': 'core-packages/platform/release.hpack',
                         'toolchain-docs': 'share/hirsel/docs/manifest.v1'}[command]
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(command)

    def collect(action, prefix, target, _):
        files = hcfg.file_inventory(prefix)
        trace(action, target, 'core-packages/platform/release.hpack' in files, 'hirsel-build.json' in files)
        (prefix / 'notices').mkdir()
        (prefix / 'notices/manifest.json').write_text('notices')
        return {name: info['sha256'] for name, info in files.items()}

    def probe(name, compiler, work, env=None):
        trace(name, compiler.name, compiler.is_file(), work.is_dir(), 'QEMU_LD_PREFIX' in (env or {}))
        return []

    api.update(subprocess=SimpleNamespace(run=run, check_output=lambda argv, **_: 'a' * 40 if argv[1] == 'rev-parse' else ''),
               build=lambda out, *a, **kw: shutil.copytree('input', out),
               builder_compiler=lambda _: trace('builder') or root / 'host-hirsel',
               release_images=lambda _: images, inventory_at=lambda *_: {}, notices=collect,
               relocation_witness=lambda *a: probe('relocate', *a), baseline_cpu=lambda _: None,
               compute_smoke=lambda *a: probe('compute', *a))
    if op == 'witness':
        return api['witness'](root / 'input', args[0])
    if op != 'main':
        raise ValueError(op)
    sys.modules['darwin_host'] = SimpleNamespace(TARGET='aarch64-apple-darwin')
    os.environ['RELEASE_TAG'] = args[0]
    sys.argv = ['build', *args[1:]]
    return api['main']()


def archive(op, args):
    import gzip
    import tarfile
    import archive_members as members
    import linux_cut
    pack = runpy.run_path(str(DIST / 'pack-release'))
    prefix = Path('prefix')
    if op == 'digest':
        return hashlib.sha256(Path(args[0]).read_bytes()).hexdigest()
    if op == 'mode':
        return Path(args[0]).stat().st_mode & 0o777
    if op == 'qualify':
        root = Path.cwd()
        linux_cut.qualify(DIST.parents[1], linux_cut.TARGETS, args[0], args[1], root, root / 'release',
                          rolling=True, asset_digests={args[2]: args[3]})
    elif op == 'chunks':
        with open(args[0], 'rb') as stream:
            return hashlib.sha256(b''.join(members.final_chunks(stream))).hexdigest()
    elif op == 'compare':
        return runpy.run_path(str(DIST / 'check-repro'))['compare_release'](Path(args[0]), prefix, Path(args[1]))
    elif op == 'contents':
        with tarfile.open(args[0], 'r|gz') as stream:
            return [[m.name, hashlib.sha256(stream.extractfile(m).read()).hexdigest() if m.isfile()
                     else m.linkname, m.mode] for m in stream]
    elif op == 'pack':
        return members.pack(prefix, Path(args[0]), Path('cache') if len(args) > 1 else None, 'x86')
    elif op == 'limit':
        return pack['MAX_HOST_ARCHIVE_BYTES']
    elif op == 'size':
        return pack['verify_archive_size'](Path(args[0]), args[1], limit=int(args[2]))
    elif op == 'asset':
        name, kind, target, cache, limit, *expanded = args
        if expanded:
            members.MAX_HOST_EXPANDED_BYTES = int(expanded[0])
        pack['pack_asset'](prefix, Path(name), pack[kind], target, archive_cache=Path('cache') if cache else None,
                           limit=int(limit))
        return len(gzip.decompress(Path(name).read_bytes()))
    elif op == 'docs':
        pack['verify_docs_sidecar'](prefix, json.loads(args[0]), args[1], require_signed=True,
                                    verifier=Path(args[2]) if len(args) > 2 else None)
    else:
        raise ValueError(op)


if __name__ == '__main__':
    import json
    from pathlib import Path
    import runpy
    import subprocess
    import sys

    SCRIPT = Path(__file__).resolve()
    DIST = SCRIPT.parents[1]
    sys.path.insert(0, str(DIST))
    if sys.argv[1:] == ['--catalog']:
        sys.exit(run_driver())
    if len(sys.argv) == 1 or sys.argv[1] == '--case':
        if len(sys.argv) > 1 and (len(sys.argv) != 3 or not sys.argv[2]):
            sys.exit('usage: verification.py [--catalog | --case NAME[,NAME...]]')
        sys.exit(run_driver())
    try:
        group, op, *args = sys.argv[1:]
        from contextlib import redirect_stdout
        with redirect_stdout(sys.stderr):
            result = {'archive': archive, 'controller': controller, 'canary': canary,
                      'catalog': catalog, 'kit': kit, 'build': build}[group](op, args)
        if result is not None:
            print(json.dumps(result, separators=(',', ':')))
    except KeyboardInterrupt:
        sys.exit(130)
    except (ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
