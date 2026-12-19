"""Project checked SDK transport declarations with the pinned development producer.

The package checker emits a Hirsel data unit. Only the small renderer and that
unit enter the customer emitter. The lowering checks a driver unit with the same
sources and emits its reachable bodies. No generator step invokes a Rust toolchain.
"""

from hashlib import sha256
import json
from pathlib import Path
import subprocess

from guest_worker import GUEST_MODULES, package_inputs
from registered_shell import WORKER_LIMIT
from tools.compiler_cycle import development
from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import ProducerSession
from tools.compiler_cycle.seed import guest_producer
from tools.compiler_cycle.session import isolated_command
from tools.lib.hashutil import sha256_file


SOURCE = Path(__file__).with_name('sdk-transport')
DRIVER = 'tools/self-hosting/sdk-transport/frames.hirsel'
SOCKET_FILES = {
    'net.hirsel': 'net', 'http1.hirsel': 'http1', 'websocket.hirsel': 'websocket',
    'wsock-buffer.hirsel': 'wsock', 'wsock-offer.hirsel': 'wsock',
    'wsock-setup.hirsel': 'wsock', 'wsock-unsent.hirsel': 'wsock',
}


def transport_sources(root):
    """Keep the std manifest order, including all files of each shared module."""
    target = Path('core/core/target.hirsel')
    yield target.as_posix(), 'core.target', (root / target).read_bytes()
    modules = GUEST_MODULES | {'base64', 'sha1', 'uri'}
    required = set(SOCKET_FILES)
    found = set()
    for path, module, data in package_inputs(root / 'core/std'):
        name = path.as_posix()
        if name in SOCKET_FILES:
            if name not in required or SOCKET_FILES[name] != module:
                raise Refused(f'unexpected SDK transport source: {name}')
            required.remove(name)
        elif module in modules:
            found.add(module)
        else:
            continue
        yield f'core/std/{name}', f'std.{module}', data
    if required or found != modules:
        raise Refused(f'missing SDK transport inputs: {sorted(required | (modules - found))}')
    # The client is a workspace root, Tap is its one-way dependent.
    # Preserve both manifests' production order, even for repeated module names.
    client = root / 'core/sdk_client'
    for folder, prefix in ((client, 'client.'), (client / 'tap', '')):
        for path, module, data in package_inputs(folder, workspace_root=folder == client):
            if module != 'manifest':
                yield (folder / path).relative_to(root).as_posix(), prefix + module, data


class _Unsupported(Exception):
    """A clean exit 65 produces no artifact to publish."""


def _verify(program, digest):
    if (program.is_symlink() or not program.is_file() or program.stat().st_mode & 0o222
            or sha256_file(program) != digest):
        raise Refused(f'{program.name} changed after layout')


def _run(program, digest, data):
    _verify(program, digest)
    result = subprocess.run(isolated_command(program), input=data, capture_output=True)
    _verify(program, digest)
    if result.returncode == 65 and not result.stdout and not result.stderr:
        raise _Unsupported
    if result.returncode or result.stderr or not result.stdout:
        raise Refused(f'{program.name} exited {result.returncode}: {result.stderr[:200]!r}')
    return result.stdout


class Transport:
    """One checked inventory. Bind module boundaries, paths, source bytes and producer."""

    def __init__(self, root, work):
        self.producer = development.open_development(work)
        self.work = work
        checker = guest_producer(root / 'compiler/hirsel-compiler')
        self.units = (*checker.units, ('closed', (SOURCE / 'target.hirsel').read_bytes()))
        self.identity = checker.identity
        self.files = tuple(transport_sources(root))
        self.checker = work / 'check-transport'
        self.session = None
        self.misses = []
        self.cache = NativeBuildCache.open()
        try:
            self.build, main = self._entry(self.files, ('identity', 'project'))
            spec = ComponentSpec('sdk-check-transport', (*self.units, ('main', main)))
            self.checker_digest = self._layout(spec, self.checker)
        except BaseException:
            self._close(abort=True)
            raise

    def _entry(self, files, parts):
        """Bind the producer, checker, target and generator sources, then inline the inventory."""
        sources = [(SOURCE / f'{name}.hirsel').read_bytes() for name in (*parts, 'main')]
        build = bytes.fromhex(development.PIN) + self.identity + b''.join(
            sha256(data).digest() for data in (self.units[-1][1], *sources))
        rows = ''.join(f'    ({json.dumps(path)}, {json.dumps(module)}, {len(data)}u64),\n'
                       for path, module, data in files)
        literal = ''.join(f'\\x{x:02x}' for x in build)
        inventory = ('fn inventory() -> List[(String, String, u64)] { [\n' + rows + '] }\n'
                     + 'fn build_identity() -> Bytes { b"' + literal + '" }\n')
        return build, b'\n'.join((inventory.encode(), *sources))

    def __enter__(self):
        return self

    def __exit__(self, kind, value, traceback):
        self._close(abort=kind is not None)

    def _close(self, *, abort):
        self.cache.close()
        if self.session is None:
            return
        if abort:
            self.session.abort()
        elif self.session.close()['exit_rc'] != 0:
            raise Refused('SDK producer session failed to close')

    def _component(self, spec, builder, dest=None):
        result = self.cache.build_component(spec, producer=self.producer, builder=builder, materialize=dest)
        if not result.hit:
            self.misses.append(spec.name)
        return result

    def _layout(self, spec, dest, *, limit=None):
        def validate(image):
            if limit is not None and image.stat().st_size > limit:
                raise Refused(f'SDK transport emitter exceeds {limit} bytes')
            development.check_image(self.producer['kit'], image, spec.name)

        def compile_image(producer, units, work):
            if self.session is None:
                self.session = ProducerSession(producer['path'], producer['kit'],
                                               producer['record']['producer_sha256'])
            image = work / spec.name
            result = self.session.lay_out(units, image)
            if result['rc']:
                raise Refused(f"{spec.name} layout failed: {result['stderr']}")
            validate(image)
            data = image.read_bytes()
            if sha256(data).hexdigest() != result['candidate_sha256']:
                raise Refused(f'{spec.name} changed after layout')
            return data

        result = self._component(spec, compile_image, dest)
        validate(dest)
        _verify(dest, result.digest)
        return result.digest

    def project(self, files, *, regenerate=False):
        if [(p, m, len(d)) for p, m, d in files] != [(p, m, len(d)) for p, m, d in self.files]:
            raise Refused('SDK transport source inventory changed')
        _verify(self.checker, self.checker_digest)
        units = tuple((module, data) for _, module, data in files)
        spec = ComponentSpec('sdk-transport-declarations', units,
                             flags=tuple(path for path, _, _ in files),
                             deps=(('sdk-check-transport', self.checker_digest),))

        def check(inputs):
            return _run(self.checker, self.checker_digest, b''.join(data for _, data in inputs))

        try:
            if regenerate:
                return check(units)
            return self._component(spec, lambda _, inputs, work: check(inputs)).data
        except _Unsupported:
            return None

    def lower(self, files, driver):
        """Lower a driver unit and its checked closure to customer Rust, or None on refusal.

        The lowering and its closed instruction table are generator inputs, so the
        emitted identity covers them together with every checked source.
        """
        if [(p, m, len(d)) for p, m, d in files] != [(p, m, len(d)) for p, m, d in self.files]:
            raise Refused('SDK transport source inventory changed')
        rows = (*files, (DRIVER, 'frames', driver))
        _, main = self._entry(rows, ('identity', 'lower', 'instructions'))
        program = self.work / 'lower-transport'
        digest = self._layout(ComponentSpec('sdk-lower-transport', (*self.units, ('main', main))), program)
        units = tuple((module, data) for _, module, data in rows)
        spec = ComponentSpec('sdk-transport-lowered', units, flags=tuple(path for path, _, _ in rows),
                             deps=(('sdk-lower-transport', digest),))
        try:
            return self._component(
                spec, lambda _, inputs, work: _run(program, digest, b''.join(data for _, data in inputs))).data
        except _Unsupported:
            return None

    def render(self, files, checked, dest):
        # Recompute independently of the generated module, even on a cache hit.
        digest = sha256(b'hirsel.sdk-rust.v1\0' + self.build)
        for path, module, data in files:
            for field in (path.encode(), module.encode(), data):
                digest.update(len(field).to_bytes(8, 'little'))
                digest.update(field)
        expected = f'fn declared_digest() -> String {{ "{digest.hexdigest()}" }}\n'.encode()
        renderer = [(SOURCE / f'{name}.hirsel').read_bytes()
                    for name in ('names', 'data', 'render', 'external')]
        main = b'\n'.join((expected, checked, *renderer))
        image = ComponentSpec('sdk-render-transport', (('main', main),),
                              deps=(('sdk-transport-declarations', sha256(checked).hexdigest()),))
        image_digest = self._layout(image, dest, limit=WORKER_LIMIT)
        output = ComponentSpec('sdk-transport-rust', (('main', expected),),
                               deps=((image.name, image_digest),))
        try:
            return self._component(output, lambda *_: _run(dest, image_digest, b'')).data
        except _Unsupported:
            return None
