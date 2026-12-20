"""Build and check the native Apple Silicon bundle using the staged Hirsel kit."""
import json
import os
from pathlib import Path
import platform
import runpy
import shutil
import subprocess
import sys
import tempfile
import hdata
from fixture_dist import compute_smoke, programs

ROOT = Path(__file__).resolve().parents[2]
NATIVE = ROOT / 'tools/native-toolchain'
sys.path.insert(0, str(NATIVE))
from apple_records import AppleRecords, SOURCE  # noqa: E402
import link_kit  # noqa: E402

INPUTS = runpy.run_path(str(NATIVE / 'darwin/prepare-inputs.py'))
APPLE = AppleRecords((ROOT / SOURCE).read_text()).rows['macos']
TARGET = APPLE['triple']
FLOOR = APPLE['floor']
PRODUCT = hdata.product(Path(__file__).with_name('product.hdata'), hdata.compiler())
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


def llvm_tree(work):
    plan = hdata.verify('darwin-bootstrap', lock=(NATIVE / 'llvm-23.lock').read_text(), library=LIBLLVM)
    cache = work / 'cache'
    cache.mkdir(exist_ok=True)
    llvm = work / 'llvm'
    with tempfile.TemporaryDirectory(dir=work) as raw:
        stage = Path(raw)
        tools = stage / 'tools'
        binaries, resources = plan['binaries'], plan['resources']
        INPUTS['extract'](INPUTS['fetch'](plan['tools'], cache), tools)
        INPUTS['extract'](INPUTS['fetch'](plan['compiler'], cache), stage,
                          lambda path: path in binaries or path.startswith(resources + '/'))
        tree = shutil.copytree(tools, stage / 'tree')
        for src, dst in binaries.items():
            shutil.copy2(stage / src, tree / dst)
        shutil.copytree(stage / resources, tree / plan['destination'])
        for name in plan['required']:
            if not (tree / name).is_file():
                raise ValueError(f'missing Darwin LLVM input: {name}')
        for tool in plan['probe']:
            run([tree / 'bin' / tool, '--version'])
        if llvm.exists():
            llvm.rename(stage / 'previous')
        tree.rename(llvm)
    return llvm


def link_kit_tree(work, llvm):
    kit = work / 'kit'
    if kit.exists():
        shutil.rmtree(kit)
    kit.mkdir(parents=True)
    allowlists = {library: ROOT / f'tools/native-toolchain/darwin/{library}.symbols'
                  for library in DARWIN}
    pin = json.loads((NATIVE / 'native.lock.json').read_text())['link_kit']['libSystem-tbd']
    stub = INPUTS['fetch'](pin, work / 'cache').read_text()
    row = link_kit.darwin_kit(kit, allowlists, stub, APPLE, REGISTRY)
    linker = kit / 'ld.lld'
    shutil.copy2(llvm / 'bin/ld.lld', linker)
    link_kit.write_manifest(kit, {'targets': {TARGET: row},
                                 'installed_tools': {'ld.lld': link_kit.sha256(linker)}})
    return kit


def build(output, work, archives, images):
    require_host()
    work.mkdir(parents=True, exist_ok=True)
    if not os.environ.get("HIRSEL_BIN"):
        raise SystemExit("Set HIRSEL_BIN to the staged Apple Silicon compiler with its native helpers")
    compiler = Path(os.environ["HIRSEL_BIN"]).resolve(strict=True)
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
    llvm = llvm_tree(work)
    kit = link_kit_tree(work, llvm)
    scratch = work / 'install'
    if scratch.exists():
        shutil.rmtree(scratch)
    scratch.mkdir(parents=True)
    jobs = os.environ.get('HIRSEL_JOBS') or str(os.cpu_count() or 1)
    install = dict(os.environ, **{APPLE['deployment_env']: FLOOR}, LLVM_SYS_231_PREFIX=str(llvm),
                   SOURCE_DATE_EPOCH='0', TMPDIR=str(scratch), XDG_CACHE_HOME=str(scratch / 'cache'),
                   XDG_STATE_HOME=str(scratch / 'state'), HIRSEL_JOBS=jobs)
    run([compiler, 'core-product', '--install', output], env=install, stdout=subprocess.DEVNULL)
    run([compiler, 'std-product', '--install', output,
         *[option for slot, archive in archives.items() for option in (f'--{slot}', archive)],
         '--target', TARGET, '--link-kit', kit, '--exec-helper', helper_image],
        env=install, stdout=subprocess.DEVNULL)
    for name in (LIBLLVM, 'bin/llvm-ar', 'bin/llvm-objcopy'):
        (output / name).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(llvm / name, output / name)
    run([NATIVE / 'build-compute-kit', llvm, output, work / 'compute-kit',
         '--jobs', str(jobs)], cwd=ROOT)
    hdata.install_foreign(output / 'libexec/hirsel/darwin-foreign', kit, TARGET)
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
    programs(compiler, scratch, 'pack', output=output / 'core-packages')
    run([compiler, 'toolchain-images', output], env=install)
    host = scratch / 'platform_main'
    shutil.copy2(validator, output / 'libexec/hirsel/hirsel-precompile')
    programs(output / 'hirsel', scratch, 'darwin', ROOT, output=output / 'libexec/hirsel')
    shutil.copy2(retain, output / 'libexec/hirsel/store_retain')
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
            compute_smoke(fresh / 'hirsel', work)
            outputs = work / 'witness'
            outputs.mkdir()
            for path in [work / 'demo/program', *built]:
                shutil.copyfile(path, outputs / path.name)
            check_machos(work, images, witness=True)
        finally:
            run(['/bin/chmod', '-R', 'u+w', fresh])
    print('dist: Darwin fresh-root acceptance passed', flush=True)
