"""Project checked SDK transport declarations with the declared Direct producer.

The package checker emits a Hirsel data unit. Only the small renderer and that
unit enter the customer emitter. No generator step invokes a Rust toolchain.
"""

from hashlib import sha256
import json
from pathlib import Path
import re
import subprocess

import bootstrap
from guest_worker import GUEST_MODULES, package_inputs
from registered_shell import WORKER_LIMIT
from tools.compiler_cycle.declared import open_declared
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import fresh_layout
from tools.compiler_cycle.session import isolated_command


SOURCE = Path(__file__).with_name('sdk-transport')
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
    client = root / 'core/sdk_client'
    # The client is the root package of a workspace. Only its production
    # source list is indented eight spaces.
    manifest = (client / 'hirsel.hcfg').read_text()
    sources = bootstrap._list('\n'.join(line.removeprefix('    ') for line in manifest.splitlines()), 'sources')
    entries = re.findall(r'\("([^"]+)",\s*"([^"]+)"\)', sources or '')
    if [module for path, module in entries if path == 'transport.hirsel'] != ['driver']:
        raise Refused('missing SDK transport module')
    yield 'core/sdk_client/transport.hirsel', 'client.driver', (client / 'transport.hirsel').read_bytes()


def _layout(producer, units, dest):
    result = fresh_layout(producer['path'], producer['kit'], units, dest,
                          expected_sha256=producer['record']['producer_sha256'])
    if result['rc']:
        raise Refused(f"{dest.name} layout failed: {result['stderr']}")
    return result['candidate_bytes']


def _run(program, data):
    result = subprocess.run(isolated_command(program), input=data, capture_output=True)
    if result.returncode == 65 and not result.stdout and not result.stderr:
        return None
    if result.returncode or result.stderr or not result.stdout:
        raise Refused(f'{program.name} exited {result.returncode}: {result.stderr[:200]!r}')
    return result.stdout


class Transport:
    """One checked inventory. Bind module boundaries, paths, source bytes and producer."""

    def __init__(self, root, state, pin, compiler_root, work):
        self.producer = open_declared(state, pin, compiler_root, work)
        checker = bootstrap.guest_producer(root / 'compiler/hirsel-compiler')
        target = (SOURCE / 'target.hirsel').read_bytes()
        project = (SOURCE / 'project.hirsel').read_bytes()
        entry = (SOURCE / 'main.hirsel').read_bytes()
        self.build = bytes.fromhex(pin) + checker.identity + b''.join(
            sha256(data).digest() for data in (target, project, entry))
        self.files = tuple(transport_sources(root))
        rows = ''.join(f'    ({json.dumps(path)}, {json.dumps(module)}, {len(data)}u64),\n'
                       for path, module, data in self.files)
        literal = ''.join(f'\\x{x:02x}' for x in self.build)
        inventory = ('fn inventory() -> List[(String, String, u64)] { [\n' + rows + '] }\n'
                     + 'fn build_identity() -> Bytes { b"' + literal + '" }\n')
        self.checker = work / 'check-transport'
        main = b'\n'.join((inventory.encode(), project, entry))
        _layout(self.producer, [*checker.units, ('closed', target), ('main', main)], self.checker)

    def project(self, files):
        if [(p, m, len(d)) for p, m, d in files] != [(p, m, len(d)) for p, m, d in self.files]:
            raise Refused('SDK transport source inventory changed')
        return _run(self.checker, b''.join(data for _, _, data in files))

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
        size = _layout(self.producer, [('main', main)], dest)
        if size > WORKER_LIMIT:
            raise Refused(f'SDK transport emitter exceeds {WORKER_LIMIT} bytes')
        return _run(dest, b'')
