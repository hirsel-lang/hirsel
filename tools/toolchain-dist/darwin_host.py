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
shipped Mach-O's load commands by file class, runs
`codesign -v --strict` on it, then installs the bundle into an empty prefix and
runs the fresh-machine sequence under `env -i`.
"""
import hashlib
import json
import os
from pathlib import Path
import platform
import shutil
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
LIBLLVM = PRODUCT['hosts'][TARGET]['llvm_library']


def run(command, **options):
    print('dist:', ' '.join(map(str, command)), flush=True)
    subprocess.run(command, check=True, **options)


def require_host():
    if platform.system() != 'Darwin' or platform.machine() != 'arm64':
        raise SystemExit(f'--host {TARGET} runs on an Apple Silicon Mac')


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


def check_machos(root, images, *, witness=False):
    signed = subprocess.check_output(
        [images, 'check-witness' if witness else 'check', TARGET, FLOOR, str(APPLE['macho_platform']), LIBLLVM,
         SYSTEM['libSystem'], SYSTEM['CoreFoundation'], SYSTEM['Security']], cwd=root)
    programs = [path.decode() for path in signed.split(b'\0') if path]
    failures = check_signatures(root, programs)
    if failures:
        raise SystemExit('\n'.join(failures))
    print(f'dist: Mach-O files passed their classes, {len(programs)} images codesign -v --strict',
          flush=True)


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


def build(output, work, archives, images):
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
    # The native kit installs one content-addressed Exec image for this target.
    helper_image, = (compiler.parent / 'runtime' / TARGET).glob('*/hirsel-exec-helper')
    helpers = compiler.parent / 'libexec/hirsel'
    retain = helpers / 'store_retain'
    validator = helpers / 'hirsel-precompile'
    profiler_image = helpers / 'prof'
    for binary in (helper_image, retain, validator, profiler_image):
        run(['/usr/bin/codesign', '--verify', '--strict', binary])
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
    shutil.copy2(validator, output / 'libexec/hirsel/hirsel-precompile')
    run([sys.executable, programs, 'helpers', Path(__file__).with_name('product.hcfg'),
         output, ROOT / 'core/programs/platform', scratch, host, retain], env=install)
    run(['/usr/bin/codesign', '-v', '--strict', host])
    if subprocess.check_output([images, 'embedded'], cwd=output) != host.read_bytes():
        raise ValueError('the installed compiler does not embed the platform host built from this checkout')
    return llvm


def check(prefix, images, sequence=None, accept=None, relocation=None):
    """Structure-check and signature-check every shipped Mach-O, then, given the
    fresh-machine sequence, run it in an empty prefix the bundle is unpacked into."""
    require_host()
    check_machos(prefix, images)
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
            check_machos(work, images, witness=True)
        finally:
            run(['/bin/chmod', '-R', 'u+w', fresh])
    print('dist: Darwin fresh-root acceptance passed', flush=True)
