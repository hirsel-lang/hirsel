"""Build and check the distribution bundle natively on an Apple Silicon Mac.

    tools/toolchain-dist/build --host aarch64-apple-darwin --output DIR --runtime-archives DIR [--work DIR]
    tools/toolchain-dist/build --host aarch64-apple-darwin --check-fresh PREFIX

The Mac uses the native HIRSEL_BIN installation and builds the Exec helper with Cargo. It packages:

- the native compiler with its signed platform host and pinned LLVM tree
  (tools/buck2/bootstrap_llvm.py), whose ld.lld and libLLVM.23.1.dylib ship;
- the Darwin runtime archives built for the release commit;
- the Darwin link kit, the text stubs link_kit.py makes from Hirsel's allowlists
  and the pinned Zig libSystem.tbd;
- the core and std images, the toolchain packages and the helpers, installed by
  the bundle's own compiler (toolchain_programs.py).

Every Mach-O is built for the floor in the macOS target record and carries an
ad-hoc signature. The check reads every
shipped Mach-O's load commands by file class (macho_check), runs
`codesign -v --strict` on it, then installs the bundle into an empty prefix and
runs the fresh-machine sequence under `env -i`.
"""
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import compute_smoke
import darwin_foreign
import hcfg
import toolchain_programs
import urllib.request

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/buck2/native-toolchain'))
sys.path.insert(0, str(ROOT / 'tools/buck2'))
from apple_records import AppleRecords, SOURCE  # noqa: E402
import link_kit  # noqa: E402

APPLE = AppleRecords((ROOT / SOURCE).read_text()).rows['macos']
TARGET = APPLE['triple']
FLOOR = APPLE['floor']
PRODUCT = hcfg.product(Path(__file__).with_name('product.hcfg'))
REGISTRY = json.loads((ROOT / 'tools/native-toolchain/system-libraries.json').read_text())
DARWIN = link_kit.darwin_libraries(REGISTRY)
SYSTEM = {name: DARWIN[name] for name in REGISTRY['apple_runtime']}
LIBSYSTEM = SYSTEM['libSystem']
LIBCXX = '/usr/lib/libc++.1.dylib'
LIBZ = '/usr/lib/libz.1.dylib'
LIBICONV = '/usr/lib/libiconv.2.dylib'
LIBLLVM = PRODUCT['hosts'][TARGET]['llvm_library']
LIBLLVM_ID = '@rpath/' + Path(LIBLLVM).name


def run(command, **options):
    print('dist:', ' '.join(map(str, command)), flush=True)
    subprocess.run(command, check=True, **options)


def require_host():
    if platform.system() != 'Darwin' or platform.machine() != 'arm64':
        raise SystemExit(f'--host {TARGET} runs on an Apple Silicon Mac')


MH_MAGIC_64 = 0xfeedfacf
MACHO_MAGICS = {b'\xcf\xfa\xed\xfe', b'\xce\xfa\xed\xfe', b'\xfe\xed\xfa\xcf', b'\xfe\xed\xfa\xce',
                b'\xca\xfe\xba\xbe', b'\xbe\xba\xfe\xca'}
CPU_ARM64, CPU_SUBTYPE_ARM64_ALL = 0x0100000c, 0
MH_OBJECT, MH_EXECUTE, MH_DYLIB, MH_DSYM = 1, 2, 6, 10
LC_SEGMENT_64, LC_UUID, LC_CODE_SIGNATURE = 0x19, 0x1b, 0x1d
LC_ID_DYLIB, LC_BUILD_VERSION, LC_VERSION_MIN_MACOSX = 0xd, 0x32, 0x24
LC_RPATH = 0x8000001c
DYLIB_LOADS = {0xc: 'load', 0x80000018: 'weak', 0x8000001f: 'reexport', 0x20: 'lazy', 0x80000023: 'upward'}
S_MOD_INIT_FUNC_POINTERS, S_INIT_FUNC_OFFSETS = 0x9, 0x16
VM_PROT_WRITE, VM_PROT_EXECUTE = 2, 4


def is_macho(path):
    with open(path, 'rb') as stream:
        return stream.read(4) in MACHO_MAGICS


def load_commands(data):
    """The facts the structure rules read from one thin arm64 Mach-O."""
    magic, cpu, subtype, filetype, count, _, _, _ = struct.unpack_from('<IiiIIIII', data, 0)
    if magic != MH_MAGIC_64 or cpu != CPU_ARM64 or subtype & 0xffffff != CPU_SUBTYPE_ARM64_ALL:
        raise ValueError('not a thin little-endian arm64 (ALL) Mach-O')
    facts = dict(filetype=filetype, dylibs=[], rpaths=[], id=None, minos=None, uuid=None,
                 signature=False, writable_code=[], init=[], version_min=False)
    def string(offset, base, size):
        return data[base + offset:base + size].split(b'\0', 1)[0].decode()
    at = 32
    for _ in range(count):
        command, size = struct.unpack_from('<II', data, at)
        if command == LC_SEGMENT_64:
            name = data[at + 8:at + 24].rstrip(b'\0').decode()
            maxprot, _, sections, _ = struct.unpack_from('<iiII', data, at + 56)
            if maxprot & VM_PROT_WRITE and maxprot & VM_PROT_EXECUTE:
                facts['writable_code'].append(name)
            for index in range(sections):
                section = at + 72 + 80 * index
                sectname = data[section:section + 16].rstrip(b'\0').decode()
                length, = struct.unpack_from('<Q', data, section + 40)
                if name == '__TEXT' and sectname == '__hirsel_host':
                    offset, = struct.unpack_from('<I', data, section + 48)
                    if 'embedded_host' in facts or not length or offset + length > len(data):
                        raise ValueError('invalid embedded platform host')
                    facts['embedded_host'] = data[offset:offset + length]
                flags, = struct.unpack_from('<I', data, section + 64)
                if (flags & 0xff in (S_MOD_INIT_FUNC_POINTERS, S_INIT_FUNC_OFFSETS)
                        or sectname in ('__mod_init_func', '__init_offsets')) and length:
                    facts['init'].append(f'{name},{sectname}')
        elif command in DYLIB_LOADS:
            facts['dylibs'].append(string(struct.unpack_from('<I', data, at + 8)[0], at, size))
        elif command == LC_ID_DYLIB:
            facts['id'] = string(struct.unpack_from('<I', data, at + 8)[0], at, size)
        elif command == LC_RPATH:
            facts['rpaths'].append(string(struct.unpack_from('<I', data, at + 8)[0], at, size))
        elif command == LC_BUILD_VERSION:
            platform_id, minos = struct.unpack_from('<II', data, at + 8)
            if platform_id == APPLE['macho_platform']:
                facts['minos'] = f'{minos >> 16}.{minos >> 8 & 0xff}'
                if minos & 0xff:
                    facts['minos'] += f'.{minos & 0xff}'
        elif command == LC_VERSION_MIN_MACOSX:
            facts['version_min'] = True
        elif command == LC_UUID:
            facts['uuid'] = data[at + 8:at + 24]
        elif command == LC_CODE_SIGNATURE:
            facts['signature'] = struct.unpack_from('<I', data, at + 12)[0] != 0
        at += size
    return facts


DSYM = re.compile(r'(?P<program>(?:libexec/hirsel|witness)/[^/]+)\.dSYM/Contents/Resources/DWARF/[^/]+')
STD_OBJECT = re.compile(r'core-packages/[0-9a-f]{64}/native/o/[0-9a-f]{2}/[0-9a-f]+')


def file_class(relative):
    """The structure rules of a bundle path. A Mach-O outside these is refused.
    An image is signed and built for the floor; `signed=False` marks a file the
    loader never maps."""
    if STD_OBJECT.fullmatch(relative):
        # The std's native object cache (std-product, and the helpers' builds):
        # unlinked objects, whose platform version the final link sets.
        return dict(filetype=MH_OBJECT, dylibs=set(), rpaths=[], init=None, signed=False)
    if match := DSYM.fullmatch(relative):
        # A program's debug companion, which `hirsel build` writes beside it.
        return dict(filetype=MH_DSYM, dylibs=set(), rpaths=[], init=None, signed=False,
                    uuid_of=match['program'])
    if relative == 'hirsel':
        return dict(filetype=MH_EXECUTE, dylibs={LIBSYSTEM, SYSTEM['CoreFoundation'], SYSTEM['Security']},
                    rpaths=[], init=None)
    if relative in {'libexec/hirsel/store_retain', 'libexec/hirsel/prof', 'libexec/hirsel/pack_host'}:
        # Host tools like the compiler: the system linker links their Rust
        # main against the SDK (store_retain.link_darwin_host for the
        # receiver, cargo for the profiler), and their allocator may register
        # initializers.
        return dict(filetype=MH_EXECUTE, dylibs={LIBSYSTEM, SYSTEM['CoreFoundation'], SYSTEM['Security'], LIBICONV},
                    subset=True, rpaths=[], init=None)
    if re.fullmatch(rf'runtime/{re.escape(TARGET)}/[0-9a-f]{{64}}/hirsel-exec-helper', relative):
        # Signed nested code. A sandboxed app signs its own copy with the App
        # Sandbox inherit entitlement (EMB-3).
        return dict(filetype=MH_EXECUTE, dylibs={*SYSTEM.values(), LIBICONV},
                    subset=True, rpaths=[], init=None)
    if relative == 'bin/ld.lld':
        return dict(filetype=MH_EXECUTE, dylibs={LIBSYSTEM, LIBCXX, LIBZ, LIBLLVM_ID},
                    rpaths=['@loader_path/../lib'], init=None)
    if relative in {'bin/llvm-ar', 'bin/llvm-objcopy'}:
        return dict(filetype=MH_EXECUTE, dylibs={LIBSYSTEM, LIBCXX, LIBLLVM_ID},
                    rpaths=['@loader_path/../lib'], init=None)
    if relative == LIBLLVM:
        return dict(filetype=MH_DYLIB, dylibs={LIBSYSTEM, LIBCXX, LIBZ}, rpaths=[], init=None, id=LIBLLVM_ID)
    if relative.startswith('libexec/hirsel/') or relative.startswith('witness/'):
        # A program the bundle's compiler links: the link policy of
        # the kit's system
        # libraries only, no search path, no initializers. The driver's
        # laws cover the images it links. The bundle's other files have
        # their own rules, so this check reads every class here.
        return dict(filetype=MH_EXECUTE, dylibs=set(SYSTEM.values()), subset=True, rpaths=[], init=[])
    return None


def macho_check(root, relatives):
    """Check each Mach-O by its class; return the failures."""
    failures = []
    for relative in relatives:
        rules = file_class(relative)
        if rules is None:
            failures.append(f'{relative}: Mach-O of no shipped class')
            continue
        try:
            facts = load_commands((root / relative).read_bytes())
        except (ValueError, struct.error, UnicodeDecodeError) as error:
            failures.append(f'{relative}: {error}')
            continue
        problems = []
        image = rules.get('signed', True)
        if facts['filetype'] != rules['filetype']:
            problems.append(f"file type {facts['filetype']}")
        if rules.get('minos_at_most') and facts['minos']:
            wrong_floor = tuple(map(int, facts['minos'].split('.'))) > tuple(map(int, FLOOR.split('.')))
        else:
            wrong_floor = facts['minos'] != FLOOR
        if facts['version_min'] or image and wrong_floor:
            problems.append(f"minos {facts['minos']}, not the floor {FLOOR}")
        if image and not facts['uuid']:
            problems.append('no LC_UUID')
        if image and not facts['signature']:
            problems.append('no LC_CODE_SIGNATURE')
        if image and facts['writable_code']:
            problems.append(f"W+X segments {facts['writable_code']}")
        if 'uuid_of' in rules:
            program = root / rules['uuid_of']
            if not program.is_file() or facts['uuid'] is None or load_commands(program.read_bytes())['uuid'] != facts['uuid']:
                problems.append(f"UUID is not {rules['uuid_of']}'s")
        dylibs = set(facts['dylibs'])
        if len(dylibs) != len(facts['dylibs']):
            problems.append(f"repeated dylibs {facts['dylibs']}")
        if rules.get('subset') and not dylibs <= rules['dylibs']:
            problems.append(f"dylibs off the kit {sorted(dylibs - rules['dylibs'])}")
        if not rules.get('subset') and dylibs != rules['dylibs']:
            problems.append(f"dylibs {sorted(dylibs)}, expected {sorted(rules['dylibs'])}")
        if facts['rpaths'] != rules['rpaths']:
            problems.append(f"LC_RPATH {facts['rpaths']}, expected {rules['rpaths']}")
        if rules['init'] is not None and facts['init'] != rules['init']:
            problems.append(f"initializer sections {facts['init']}")
        if facts['id'] != rules.get('id'):
            problems.append(f"LC_ID_DYLIB {facts['id']}")
        failures.extend(f'{relative}: {problem}' for problem in problems)
        if rules['filetype'] == MH_OBJECT and not problems:
            continue
        print(f"dist: {relative}: {'FAIL' if problems else 'ok'} minos {facts['minos']}, "
              f"dylibs {sorted(dylibs)}, rpaths {facts['rpaths']}, init {facts['init']}", flush=True)
    return failures


def check_signatures(root, relatives):
    failures = []
    for relative in relatives:
        checked = subprocess.run(['/usr/bin/codesign', '-v', '--strict', root / relative],
                                 capture_output=True, text=True)
        if checked.returncode:
            failures.append(f'{relative}: codesign -v --strict: {checked.stderr.strip()}')
        signed = subprocess.run(['/usr/bin/codesign', '-dv', root / relative], capture_output=True, text=True)
        if 'Signature=adhoc' not in signed.stderr:
            failures.append(f'{relative}: not ad-hoc signed')
    return failures


def check_machos(root, relatives):
    images = [relative for relative in relatives if (file_class(relative) or {}).get('signed', True)]
    failures = macho_check(root, relatives) + check_signatures(root, images)
    if failures:
        raise SystemExit('\n'.join(failures))
    print(f'dist: {len(relatives)} Mach-O files passed their classes, {len(images)} images codesign -v --strict',
          flush=True)


def shipped_machos(prefix):
    return [path.relative_to(prefix).as_posix() for path in sorted(prefix.rglob('*'))
            if path.is_file() and not path.is_symlink() and is_macho(path)]


def cargo_env(work, llvm):
    return {**os.environ, APPLE['deployment_env']: FLOOR,
            'LLVM_SYS_231_PREFIX': str(llvm), 'CARGO_TARGET_DIR': str(work / 'target'),
            'SOURCE_DATE_EPOCH': '0'}


def zig_libsystem(work):
    pin = json.loads((ROOT / 'tools/native-toolchain/native.lock.json').read_text())['link_kit']['libSystem-tbd']
    cache_dir = work / 'cache'
    cached = cache_dir / f"{pin['sha256']}.libSystem.tbd"
    if cached.is_file():
        data = cached.read_bytes()
        if len(data) == pin['size'] and hashlib.sha256(data).hexdigest() == pin['sha256']:
            return data.decode()
    with urllib.request.urlopen(urllib.request.Request(pin['url'], headers={'User-Agent': 'hirsel-dist'}),
                                timeout=120) as response:
        data = response.read()
    if len(data) != pin['size'] or hashlib.sha256(data).hexdigest() != pin['sha256']:
        raise SystemExit(f"{pin['url']}: size or SHA-256 differs from native.lock.json")
    cache_dir.mkdir(parents=True, exist_ok=True)
    tmp = cached.with_suffix('.tmp')
    tmp.write_bytes(data)
    tmp.replace(cached)
    return data.decode()


def link_kit_tree(work):
    kit = work / 'kit'
    if kit.exists():
        shutil.rmtree(kit)
    kit.mkdir(parents=True)
    allowlists = {library: ROOT / f'tools/native-toolchain/darwin/{library}.symbols'
                  for library in DARWIN}
    row = link_kit.darwin_kit(kit, allowlists, zig_libsystem(work), APPLE, REGISTRY)
    link_kit.write_manifest(kit, {'targets': {TARGET: row}})
    return kit


def build(output, work, archives):
    require_host()
    work.mkdir(parents=True, exist_ok=True)
    llvm = work / 'llvm'
    run([sys.executable, ROOT / 'tools/buck2/bootstrap_llvm.py', '--output', llvm], cwd=ROOT)
    env = cargo_env(work, llvm)
    if not env.get("HIRSEL_BIN"):
        raise SystemExit("Set HIRSEL_BIN to the staged Apple Silicon compiler with its native helpers")
    compiler = Path(env["HIRSEL_BIN"]).resolve(strict=True)
    pack = (compiler.parent / 'libexec/hirsel/pack_host').resolve(strict=True)
    for binary in (compiler, pack):
        run(['/usr/bin/codesign', '--verify', '--strict', binary])
    helper = 'hirsel-exec-helper'
    run(['cargo', 'build', '--locked', '--profile', 'dist', '--target', TARGET,
         '--jobs', '8', '-p', helper, '--bin', helper], cwd=ROOT, env=env)
    helper_image = work / 'target' / TARGET / 'dist' / helper
    run(['/usr/bin/codesign', '--force', '--sign', '-', helper_image])
    # The profiler `hirsel prof` hands its jobs to; it alone links SQLite.
    profiler = 'hirsel-prof'
    run(['cargo', 'build', '--locked', '--profile', 'dist', '--target', TARGET,
         '--jobs', '8', '-p', profiler, '--bin', profiler], cwd=ROOT, env=env)
    profiler_image = work / 'target' / TARGET / 'dist' / profiler
    run(['/usr/bin/codesign', '--force', '--sign', '-', profiler_image])
    kit = link_kit_tree(work)
    scratch = work / 'install'
    if scratch.exists():
        shutil.rmtree(scratch)
    scratch.mkdir(parents=True)
    jobs = os.environ.get('HIRSEL_JOBS') or str(os.cpu_count() or 1)
    install = dict(env, TMPDIR=str(scratch), XDG_CACHE_HOME=str(scratch / 'cache'),
                   XDG_STATE_HOME=str(scratch / 'state'), HIRSEL_JOBS=jobs)
    run([compiler, 'core-product', '--install', output], env=install, stdout=subprocess.DEVNULL)
    run([compiler, 'std-product', '--install', output,
         *[option for slot, archive in archives.items() for option in (f'--{slot}', archive)],
         '--target', TARGET, '--link-kit', kit, '--exec-helper', helper_image],
        env=install, stdout=subprocess.DEVNULL)
    native_tools = ROOT / 'tools/native-toolchain'
    run([native_tools / 'build-compute-kit', llvm, output, work / 'compute-kit',
         '--jobs', str(jobs)], cwd=ROOT)
    darwin_foreign.install(output / 'libexec/hirsel/darwin-foreign', kit,
                           native_tools / 'llvm-23.lock', native_tools / 'darwin', TARGET)
    shutil.copy2(profiler_image, output / 'libexec/hirsel/prof')
    # Register the final signed executable. Neither tool holds Compiler.
    reader = output / 'libexec/hirsel/hirsel-read-source'
    binder = scratch / 'hirsel-pin-source'
    standalone = shutil.copytree(ROOT / 'compiler' / binder.name, scratch / 'binder')
    for package, program in ((ROOT / 'compiler' / reader.name, reader), (standalone, binder)):
        run([output / 'hirsel', 'build', package, '--no-debug-bundle',
             '-o', program], env=install, stdout=subprocess.DEVNULL)
    with reader.open('rb') as source, reader.with_suffix(f'.{TARGET}.pin').open('wb') as pin:
        run([binder, str(reader.stat().st_size)], stdin=source, stdout=pin, env=install)
    pack_host = output / 'libexec/hirsel/pack_host'
    shutil.copy2(pack, pack_host)
    run(['/usr/bin/codesign', '--force', '--sign', '-', pack_host])
    programs = ROOT / 'tools/toolchain-dist/toolchain_programs.py'
    packages = hcfg.read(ROOT / 'core/programs/toolchain-packages.hcfg', 'toolchain_v1.Packages')['packages']
    examples = [arg for name, example in toolchain_programs.closed_examples(ROOT / 'core/programs', packages).items()
                for arg in ('--closed-example', f'{name}={example}')]
    run([sys.executable, programs, 'pack', compiler, ROOT / 'core/programs', output / 'core-packages', scratch / 'packs',
         *packages, *examples], env=install)
    run([compiler, 'toolchain-images', output], env=install)
    host = scratch / 'platform_main'
    receiver = 'hirsel-store-retain'
    run(['cargo', 'build', '--locked', '--profile', 'dist', '--target', TARGET,
         '--jobs', '8', '-p', receiver, '--lib'], cwd=ROOT, env=env)
    retain = scratch / 'store_retain'
    run([sys.executable, programs.with_name('store_retain.py'), 'link', compiler, programs.with_name('product.hcfg'),
         ROOT / 'core', work / 'target' / TARGET / 'dist' / 'libhirsel_store_retain.a',
         kit, llvm / 'bin/llvm-ar', scratch, retain], env=install)
    run([sys.executable, programs, 'helpers', Path(__file__).with_name('product.hcfg'),
         output, ROOT / 'core/programs/platform', scratch, host, retain], env=install)
    run(['/usr/bin/codesign', '-v', '--strict', host])
    installed = (output / 'hirsel').read_bytes()
    if load_commands(installed).get('embedded_host') != host.read_bytes():
        raise ValueError('the installed compiler does not embed the platform host built from this checkout')
    return llvm


def check(prefix, sequence=None, accept=None, relocation=None):
    """Structure-check and signature-check every shipped Mach-O, then, given the
    fresh-machine sequence, run it in an empty prefix the bundle is unpacked into."""
    require_host()
    check_machos(prefix, shipped_machos(prefix))
    print('dist: every shipped Mach-O passed its structure and codesign checks', flush=True)
    if sequence is None:
        return
    with tempfile.TemporaryDirectory(prefix='hirsel-fresh-') as raw:
        scratch = Path(raw)
        bundle = scratch / 'bundle.tar'
        run(['/usr/bin/tar', '-cf', bundle, '-C', prefix, '.'])
        fresh = scratch / 'prefix'
        fresh.mkdir()
        run(['/usr/bin/tar', '-xf', bundle, '-C', fresh])
        bundle.unlink()
        work = scratch / 'work'
        work.mkdir()
        # The prefix is read-only, as the Linux witness binds it.
        run(['/bin/chmod', '-R', 'a-w', fresh])
        try:
            env = dict(PATH=f'{fresh}:/usr/bin:/bin', HOME=str(work), TMPDIR=str(work),
                       XDG_CACHE_HOME=str(work / 'cache'), XDG_STATE_HOME=str(work / 'state'))
            passed = subprocess.run(['/usr/bin/env', '-i', *[f'{name}={value}' for name, value in env.items()],
                                     '/bin/sh', '-c', sequence], cwd=work, capture_output=True, text=True)
            accept(passed, fresh)
            # Each relocation build also runs with exactly `env`, no inherited variable.
            built = relocation(fresh / 'hirsel', work, env)
            compute_smoke.check(fresh / 'hirsel', work)
            outputs = work / 'witness'
            outputs.mkdir()
            for path in [work / 'demo/program', *built]:
                shutil.copyfile(path, outputs / path.name)
            check_machos(work, [f'witness/{path.name}' for path in sorted(outputs.iterdir())])
        finally:
            run(['/bin/chmod', '-R', 'u+w', fresh])
    print('dist: Darwin fresh-root acceptance passed', flush=True)
