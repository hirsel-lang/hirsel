"""Install the Direct Store publication receiver or link the ARM64 host adapter."""

import hashlib
import json
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

import hcfg
from toolchain_programs import store_tool_root


TARGET = 'x86_64-unknown-linux-gnu'
ENGINE = 'hirsel-precompile'
POLICY = 'store-precompile.hcfg'


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').digest()


def stage_receiver(sources, programs):
    # Only this installation has a Compiler and an Exec. Keep those dependencies
    # out of the published Store and the verifier's ordinary package.
    core = sources / 'core/programs'
    packages = ['store', 'claim_rule', 'hirsel-code-admission', 'hirsel-read-source', 'hirsel-source']
    for name in packages:
        parent = sources / 'compiler' if name.startswith('hirsel-') else core
        shutil.copytree(parent / name, programs / name)
    hcfg.workspace(programs, packages)
    store = programs / 'store'
    store.chmod(0o755)
    shutil.copyfile(core / 'platform/store-tool-publication.hirsel', store / 'store-tool-publication.hirsel')
    shutil.copyfile(core / 'platform/installed/store-tool-receive.hirsel', store / 'store-tool-receive.hirsel')
    manifest = store / 'hirsel.hcfg'
    manifest.chmod(0o644)
    manifest.write_text(manifest.read_text().replace('sources: [', '''sources: [
        ("store-tool-publication.hirsel", "store_tool"),
        ("store-tool-receive.hirsel", "store_tool"),
        ("installed/store-admission.hirsel", "store"),''', 1).replace('dependencies: [', '''dependencies: [
        ("admission", Path(package: "local/hirsel_code_admission", major: 0, path: "../hirsel-code-admission",
            authority: [Stdin, Stdout, Stderr, Args, Tasks, Compiler, Exec, Net])),''', 1))
    manifest = programs / 'hirsel-code-admission/hirsel.hcfg'
    manifest.chmod(0o644)
    manifest.write_text(manifest.read_text().replace('sources: [', '''sources: [
        ("installed/receiver.hirsel", "publication"),
        ("installed/engine.hirsel", "publication"),''', 1))


def closure(objects):
    # CAC-1, in canonical (kind, digest) order, from this build's empty code store.
    recipe, = (objects / 'recipes').iterdir()
    root = bytes.fromhex(recipe.name)
    tail = recipe.read_bytes()[-51:]
    if tail[:18] != b'\x11hirsel-precompile' or tail[-1] != 0:
        raise ValueError('expected the installed precompiler as the final receiver grant')

    def number(n):
        return bytes([n]) if n < 128 else bytes([128 | (n & 127)]) + number(n >> 7)

    kinds = ('bodies', 'annexes', 'groups', 'recipes', 'archives', 'values')
    rows = [(i, p) for i, kind in enumerate(kinds) for p in sorted((objects / kind).glob('*')) if len(p.name) == 64]
    frame = bytearray(b'HIRSCLOS\x01\x03' + root + number(len(rows)))
    for kind, path in rows:
        frame.extend(bytes([kind]) + bytes.fromhex(path.name) + number(path.stat().st_size))
        frame.extend(path.read_bytes())
    return root, tail[-33:-1], frame


def compiler_identity(compiler):
    for line in subprocess.check_output([compiler, '--version'], text=True).splitlines():
        if line.startswith('compiler '):
            value = bytes.fromhex(line.split()[1])
            if len(value) == 32 and any(value):
                return value
    raise ValueError(f'missing compiler identity in {compiler} --version')


def assemble_receiver(objects, release, compiler, packed, runtime, kit, engine, source, guest):
    # std.codec cli.DedicatedRequest. Publication is a link-only entry mode.
    def sized(raw):
        return struct.pack('<I', len(raw)) + raw

    def pin(path):
        value = path.read_bytes()
        if len(value) != 32 or not any(value):
            raise ValueError(f'invalid installation pin: {path}')
        return value

    root, policy, frame = closure(objects)
    owner = compiler_identity(compiler)
    limits = struct.pack('<7Q', 16 << 20, 196608, 2 << 30, 2 << 30, 65536, 4194304, 512)
    # Direct, Debug, Executable, no optional sizing or instrumentation.
    options = sized(TARGET.encode()) + struct.pack('<III3?III', 0, 0, 0, False, False, False, 0, 0, 0)
    options += struct.pack('<I', 1) + sized(b'\0install:') + bytes(8)  # no replay or charge report
    options += struct.pack('<I', 1) + pin(source) + struct.pack('<I', 1) + pin(guest)
    options += bytes(11)  # foreign, LLVM, coverage, tests, teardown, capture, simulation
    options += struct.pack('<I', 2) + root + owner + policy + struct.pack('<QIII', 64 << 20, *release)
    options += owner + digest(runtime) * 2 + digest(kit / 'manifest.json')
    options += digest(compiler) + digest(packed) + digest(engine) + bytes(12)  # CPU, features, std side
    reply = subprocess.check_output([packed, 'assemble-dedicated'], input=root + sized(frame) + limits + options)
    if reply[:4] != struct.pack('<I', 2):
        raise ValueError(f'publication assembly refused: {reply[8:].decode(errors="replace")}')
    # LinkObject(DedicatedKey, image, digest).
    size, = struct.unpack_from('<I', reply, 250)
    image = reply[254:-32]
    if len(image) != size or hashlib.sha256(image).digest() != reply[-32:]:
        raise ValueError('invalid publication link object')
    return image


def direct(work, release, output, sources, compiler, product, packed, runtime, kit, engine, source, guest):
    from link_exec_helper import main as link
    store_root = store_tool_root(hcfg.product(product, compiler))
    stage_receiver(sources, work / 'programs')
    output.mkdir()
    shutil.copyfile(engine, output / ENGINE)
    (output / ENGINE).chmod(0o555)
    sha = digest(engine).hex()
    (output / POLICY).write_text(f'''exec_v1.Policy(
    install: Some(Install(target: "{TARGET}", files: [("{ENGINE}", "{sha}")])),
    profiles: [("{ENGINE}", Profile(
        image: "{ENGINE}", sha256: "{sha}", argv0: "{ENGINE}", args: [[]],
        env: [("HIRSEL_MEMORY_LIMIT", Caller)], dirs: [("installation", ".")], installed: true,
    ))],
)
''')
    objects = work / 'objects'
    libraries = sources / 'core'
    grants = ['Clock', 'Random', 'Tasks', 'Compiler', 'Stdin', 'Stdout', 'Stderr', f'InstalledExec={POLICY} {ENGINE}']
    subprocess.run([compiler, 'build', work / 'programs/store', '--entry', 'store@1/store_tool/receive',
                    '--emit', 'recipe', '--code-store', objects, '--libraries', libraries,
                    '--package-store', libraries / 'vendor', '--source-core', '--source-std',
                    '--runtime', runtime, '--set', f'build.root_limit={store_root}', '--dir', '/dev/fd/8',
                    *(arg for grant in grants for arg in ('--grant', grant))],
                   cwd=output, check=True, stdout=subprocess.DEVNULL)
    obj = work / 'receiver.o'
    obj.write_bytes(assemble_receiver(objects, release, compiler, packed, runtime, kit, engine, source, guest))
    link(kit, TARGET, runtime, output / 'store_retain', [obj], decode_component=True)


def link_darwin_host(archive, objects, output):
    """Link a Darwin host tool with the Mac's system linker against the SDK.

    Host tools (the compiler, this helper) are ordinary Mac executables: they
    install hirsel_guard, whose allocator registers a malloc zone, and may use
    any libSystem name. The link kit's stubs hold only the names a Hirsel
    program may import, so they link programs and never a host tool.
    """
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'buck2'))
    from apple_records import AppleRecords, SOURCE

    root = Path(__file__).resolve().parents[2]
    floor = AppleRecords((root / SOURCE).read_text()).rows['macos']['floor']
    subprocess.run(['cc', '-arch', 'arm64', f'-mmacosx-version-min={floor}',
                    '-Wl,-dead_strip', '-Wl,-dead_strip_dylibs', '-Wl,-S', '-Wl,-adhoc_codesign',
                    archive, *objects, '-lSystem', '-liconv',
                    '-framework', 'CoreFoundation', '-framework', 'Security',
                    '-o', output], check=True)


def store_retain_adapter(compiler, product, libraries, llvm_ar, work, output, target):
    """Compile the Hirsel Store adapter shared by the host link and archive laws."""
    product = hcfg.product(product, compiler)
    store_root = store_tool_root(product)
    helpers = product['helpers']
    with tempfile.TemporaryDirectory(dir=work, prefix='store-retain-') as directory:
        directory = Path(directory)
        staged = directory / 'libraries'
        programs = staged / 'programs'
        programs.mkdir(parents=True)
        for library in ('core', 'std'):
            (staged / library).symlink_to((libraries / library).resolve(), target_is_directory=True)
        for package in ('claim_rule', 'platform', 'runner', 'store'):
            shutil.copytree(libraries / 'programs' / package, programs / package,
                            ignore=shutil.ignore_patterns('hirsel.lock', 'corpus'))
        (programs / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["claim_rule", "platform", "runner", "store"])\n')
        objects = directory / 'objects'
        subprocess.run([compiler, '--emit-store-retain-objects', programs / 'platform',
                        '--entry', f"platform@1/{helpers['store_tool']['entry']}", '--emit', 'module',
                        '--target', target,
                        '--source-core', '--source-std', '--libraries', staged,
                        '--set', f'build.root_limit={store_root}', '--store', directory / 'cas',
                        '-o', objects], stdout=subprocess.DEVNULL, check=True)
        # Relative, fixed member names keep the link independent of the scratch path.
        (objects / 'members.rsp').write_text(''.join(f'{p.name}\n' for p in sorted(objects.glob('*.o'))))
        archive_format = 'darwin' if target.endswith('-darwin') else 'gnu'
        subprocess.run([llvm_ar.resolve(), 'rcsD', f'--format={archive_format}', output.resolve(),
                        '@members.rsp'], cwd=objects, check=True)


def store_retain(compiler, product, libraries, archive, kit, llvm_ar, work, output, target=None):
    if target is None:
        environment = json.loads(subprocess.check_output([compiler, 'env', '--json']))['result']
        target = environment['target']
    work.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=work, prefix='store-retain-link-') as directory:
        native = Path(directory) / 'store.a'
        store_retain_adapter(compiler, product, libraries, llvm_ar, work, native, target)
        if target.endswith('-darwin'):
            link_darwin_host(archive, [native], output)
        else:
            from link_exec_helper import main as link_kit_host
            link_kit_host(kit, target, archive, output, [native])


if __name__ == '__main__':
    command, *args = sys.argv[1:]
    if command == 'direct':
        work, version, *paths = args
        direct(Path(work).absolute(), tuple(map(int, version.split('.'))), *(Path(arg).absolute() for arg in paths))
    elif command == 'link':
        store_retain(*map(Path, args[:8]), *(args[8:9]))
    elif command == 'adapter':
        store_retain_adapter(*map(Path, args[:6]), args[6])
    else:
        sys.exit(f'store_retain.py: unknown command {command}')
