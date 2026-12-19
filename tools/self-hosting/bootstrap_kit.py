"""Private x86-64 Linux inputs for the offline development bootstrap."""

from dataclasses import dataclass
import hashlib
import io
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import tarfile
import tempfile


ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.lib import hcfg
from tools.lib.deb_unpack import data_member


TRIPLE = 'x86_64-unknown-linux-gnu'
LOADER = '/lib64/ld-linux-x86-64.so.2'
EMPTY_LIBRARIES = ('libc.so.6',)
LIBRARIES = ('libc.so.6', 'libpthread.so.0', 'libdl.so.2')
PROFILES = {
    'static': ([], []),
    'empty': ([LOADER.encode() + b'\0'], list(EMPTY_LIBRARIES)),
    'full': ([LOADER.encode() + b'\0'], sorted((*LIBRARIES, Path(LOADER).name))),
}


def host_abi(projections, *, inventory=None):
    if not projections:
        raise ValueError('missing host projection')
    path = Path(projections)
    if not path.is_absolute() or path.is_symlink() or not path.is_file() or path.resolve() != path:
        raise ValueError(f'missing or redirected host projection: {path}')
    source = (ROOT / 'crates/hirsel-distribution/src/tree/host-inventory-v1.hcfg'
              if inventory is None else Path(inventory))
    if source.is_symlink() or not source.is_file():
        raise ValueError(f'missing or redirected host inventory: {source}')
    hosts = hcfg.projected(source, 'product_v1.HostInventoryV1', projections=path)['value']['hosts']
    floor, = dict(hosts)[TRIPLE]['fields']
    if (os.uname().machine != 'x86_64' or sys.platform != 'linux' or floor['glibc'] != '2.28'
            or floor['interpreter'] != LOADER or not set(LIBRARIES) <= set(floor['shared_libraries'])):
        raise ValueError('incompatible bootstrap host ABI')
    return floor


def elf_dependencies(data):
    """Read the program headers, including for a static PIE with PT_DYNAMIC."""
    if data[:7] != b'\x7fELF\x02\x01\x01' or data[18:20] != b'\x3e\0':
        raise ValueError('expected an x86-64 ELF')
    phoff, = struct.unpack_from('<Q', data, 32)
    stride, count = struct.unpack_from('<HH', data, 54)
    if stride != 56 or not count or phoff + count * stride > len(data):
        raise ValueError('invalid program headers')
    loads, interpreters, needed = [], [], []
    strings = None
    for at in range(phoff, phoff + count * stride, stride):
        kind, _, offset, address, _, size = struct.unpack_from('<IIQQQQ', data, at)
        if offset + size > len(data):
            raise ValueError('truncated segment')
        if kind == 1:
            loads.append((address, offset, size))
        elif kind == 3:
            interpreters.append(data[offset:offset + size])
        elif kind == 2:
            for tag, value in struct.iter_unpack('<QQ', data[offset:offset + size]):
                if tag == 0:
                    break
                if tag == 1:
                    needed.append(value)
                if tag == 5:
                    strings = value
                if tag in (15, 29):
                    raise ValueError('unexpected runtime search path')
    names = []
    if needed:
        if strings is None:
            raise ValueError('missing dynamic string table')
        base, = [offset + strings - addr for addr, offset, size in loads if addr <= strings < addr + size]
        for index in needed:
            names.append(data[base + index:data.index(b'\0', base + index)].decode('ascii'))
    return interpreters, sorted(names)


def check_abi(data, profile, role):
    expected = PROFILES.get(profile)
    if expected is None:
        raise ValueError(f'{role} ABI: unknown ABI profile {profile!r}')
    try:
        if elf_dependencies(data) != expected:
            raise ValueError(f'runtime dependencies differ from kit (expected {profile} profile)')
    except (ValueError, struct.error) as error:
        raise ValueError(f'{role} ABI: {error}') from error


def _elf_section(data, target_name):
    if len(data) < 64 or data[:7] != b'\x7fELF\x02\x01\x01' or data[18:20] != b'\x3e\0':
        raise ValueError('expected an x86-64 ELF')
    shoff, = struct.unpack_from('<Q', data, 40)
    shentsize, shnum, shstrndx = struct.unpack_from('<HHH', data, 58)
    if shentsize < 64 or not shnum or shstrndx >= shnum or shoff + shnum * shentsize > len(data):
        raise ValueError('invalid section headers')
    _, _, _, _, str_off, str_sz, *_ = struct.unpack_from('<IIQQQQIIQQ', data, shoff + shstrndx * shentsize)
    if str_off + str_sz > len(data):
        raise ValueError('truncated section string table')
    shstr = data[str_off:str_off + str_sz]
    found = None
    for i in range(shnum):
        name_off, kind, _, _, off, sz, *_ = struct.unpack_from('<IIQQQQIIQQ', data, shoff + i * shentsize)
        end = shstr.find(b'\0', name_off)
        if end < 0:
            raise ValueError('unterminated section name')
        if shstr[name_off:end] == target_name:
            if found is not None:
                raise ValueError(f'duplicate section {target_name.decode()}')
            if kind != 8 and off + sz > len(data):
                raise ValueError(f'truncated section {target_name.decode()}')
            found = b'' if kind == 8 else data[off:off + sz]
    return found


def shell_abi(shell, descriptor):
    """Derive the exact ABI profile ('empty' or 'full') from an approved shell and descriptor."""
    if not isinstance(descriptor, str) or not re.fullmatch('[0-9a-f]{64}', descriptor):
        raise ValueError('invalid shell descriptor')
    import empty_shell_laws

    names = _elf_section(shell, b'.hirsel_host_names')
    task_abi = _elf_section(shell, b'.hirsel_task_abi')
    if names is None:
        raise ValueError('target shell ABI: missing .hirsel_host_names section')
    if len(names) == 0 or task_abi == empty_shell_laws.EMPTY_ABI_TEXT:
        try:
            info = empty_shell_laws.read_empty_shell(TRIPLE, shell)
        except empty_shell_laws.ShellRefusal as error:
            raise ValueError(f'target shell ABI: {error}') from error
        if info['descriptor_digest'] != descriptor:
            raise ValueError('registered shell descriptor differs from pin')
        check_abi(shell, 'empty', 'target shell')
        return 'empty'
    check_abi(shell, 'full', 'target shell')
    return 'full'


def runtime(archive, libraries=LIBRARIES):
    """Derive runtime bindings only from the verified glibc_floor package."""
    pin = json.loads((ROOT / 'tools/native-toolchain/native.lock.json').read_bytes())['link_kit']['glibc:amd64']
    data = Path(archive).read_bytes()
    if len(data) != pin['size'] or hashlib.sha256(data).hexdigest() != pin['sha256']:
        raise ValueError(f'{archive}: expected {TRIPLE} runtime package {pin["sha256"]}')
    mode, offset, size = data_member(io.BytesIO(data))
    with tarfile.open(fileobj=io.BytesIO(data[offset:offset + size]), mode=mode) as package:
        directory = '/lib/x86_64-linux-gnu'
        paths = [LOADER, *(f'{directory}/{name}' for name in libraries)]
        files = {path: package.extractfile(f'.{directory}/{Path(path).name}').read() for path in paths}
    return pin['sha256'], files


@dataclass(frozen=True)
class Binding:
    origin: str
    inventory: str
    archive: str
    files: dict
    abi: str

    def __post_init__(self):
        if self.abi not in PROFILES:
            raise ValueError(f'unknown ABI profile: {self.abi!r}')

    def freeze(self, directory):
        directory.mkdir()
        objects = []
        for path, data in self.files.items():
            frozen = directory / Path(path).name
            frozen.write_bytes(data)
            frozen.chmod(0o555)
            objects.append(dict(path=path, frozen=str(frozen), sha256=hashlib.sha256(data).hexdigest()))
        pin = dict(triple=TRIPLE, origin=self.origin, inventory=self.inventory, runtime=self.archive, abi=self.abi)
        return dict(pin=pin, objects=objects)


@dataclass(frozen=True)
class Kit:
    shell: tuple
    producer: Binding
    target: Binding
    abi: dict
    reader_sha256: str


def load(args):
    import bootstrap_release

    projection = getattr(args, 'host_projection', None)
    digest = getattr(args, 'host_projection_sha256', None)
    if not projection or not digest:
        raise ValueError('missing host projection')
    path = Path(projection).absolute()
    bootstrap_release.check_host_projection(path, digest)
    abi = host_abi(path)
    p, pi, t, ti = args.kit_edge.split(':')
    with tempfile.TemporaryDirectory() as scratch:
        reader = Path(scratch) / 'direct-kit'
        data = args.direct_kit.read_bytes()
        if hashlib.sha256(data).hexdigest() != args.direct_kit_sha256:
            raise ValueError('private kit reader differs from pin')
        reader.write_bytes(data)
        reader.chmod(0o500)
        result = subprocess.run([reader, 'x86_64-unknown-linux-gnu', 'shell', args.kit_root, args.kit_edge], capture_output=True, env={})
        if result.returncode:
            raise ValueError(f'private kit refused: {result.stderr.decode(errors="replace").strip()}')
    registration = json.loads((args.kit_root / 'hirsel-core-toolchain.json').read_bytes())
    row, = registration['native_kits']
    if bytes(dict(row['target']['inputs'])[10]).hex() != args.shell_descriptor:
        raise ValueError('registered shell descriptor differs from pin')
    target_abi = shell_abi(result.stdout, args.shell_descriptor)
    target = Binding(t, ti, *runtime(args.target_runtime, EMPTY_LIBRARIES if target_abi == 'empty' else LIBRARIES),
                     abi=target_abi)
    producer_abi = getattr(args, 'producer_abi', None)
    if args.producer_runtime == 'static':
        if producer_abi not in (None, 'static'):
            raise ValueError('static producer runtime requires static ABI profile')
        producer = Binding(p, pi, 'static', {}, abi='static')
    else:
        if producer_abi not in ('full', 'empty'):
            raise ValueError('missing or invalid producer ABI profile')
        producer = Binding(p, pi, *runtime(args.producer_runtime,
                                           EMPTY_LIBRARIES if producer_abi == 'empty' else LIBRARIES),
                           abi=producer_abi)
    return Kit((result.stdout, args.shell_descriptor), producer, target, abi, args.direct_kit_sha256)
