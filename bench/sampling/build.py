"""Stage the measurement-only package and runtime in a fresh directory."""
import argparse
import hashlib
from pathlib import Path
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
TOOLS = ROOT / 'tools/buck2/toolchains/llvm-files/bin'
PACKAGE = 'hirsel.ai/sampling@1'
TARGET = 'x86_64-unknown-linux-gnu'


def stage(out, main, compiler, runtime, installed=False, cc=None, ar=None, with_std=False, lock=None, deps=(), min_hirsel=None):
    package = out / 'generator'
    package.mkdir(parents=True)
    for src, dst in (('native.in', 'native.hirsel'), ('samples.hirsel', 'samples.hirsel')):
        shutil.copyfile(HERE / src, package / dst)
    shutil.copyfile(main, package / 'main.hirsel')
    if lock is not None:
        shutil.copyfile(lock, package / 'hirsel.lock')
    manifest = package / 'hirsel.hcfg'
    archive = package / 'libsample.a'
    template = (HERE / 'package.in').read_text()
    if min_hirsel is not None:
        template = template.replace('min_hirsel: "0.4.4",', f'min_hirsel: "{min_hirsel}",', 1)
    dep_list = list(deps)
    if with_std:
        dep_list.insert(0, '("std", Toolchain(package: "std", major: 1, authority: []))')
    if dep_list:
        template = template.replace(
            'dependencies: [],',
            'dependencies: [' + ', '.join(dep_list) + '],',
            1,
        )
    manifest.write_text(template.replace('DIGEST', '0' * 64))
    cmd = [compiler, 'inspect', package, '--foreign-header', PACKAGE + '/native']
    if not installed:
        cmd.extend(['--libraries', ROOT / 'core', '--source-core'])
    with (out / 'native.h').open('wb') as header:
        subprocess.run(cmd, stdout=header, check=True)
    private = out / 'runtime.a'
    shutil.copyfile(runtime, private)
    clang = cc if cc is not None else TOOLS / 'clang'
    llvm_ar = ar if ar is not None else TOOLS / 'llvm-ar'
    for name, lib in [('rate', private), ('sample', archive), ('dispatch', archive)]:
        obj = out / (name + '.o')
        subprocess.run([clang, '--target=' + TARGET, '-std=c11', '-O2', '-fPIC',
                        '-fno-ident', '-I', out, '-c', HERE / (name + '.c'), '-o', obj], check=True)
        subprocess.run([llvm_ar, 'rcsD', lib, obj], check=True)
    manifest.write_text(template.replace('DIGEST', hashlib.sha256(archive.read_bytes()).hexdigest()))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--private-samples', action='store_true', required=True)
    for name in ('out', 'main', 'compiler', 'runtime'):
        parser.add_argument('--' + name, type=Path, required=True)
    parser.add_argument('--installed', action='store_true')
    parser.add_argument('--with-std', action='store_true')
    parser.add_argument('--cc', type=Path, default=None)
    parser.add_argument('--ar', type=Path, default=None)
    parser.add_argument('--lock', type=Path, default=None)
    parser.add_argument('--dep', action='append', default=[])
    parser.add_argument('--min-hirsel', default=None)
    args = parser.parse_args()
    stage(args.out, args.main, args.compiler, args.runtime, args.installed,
          cc=args.cc, ar=args.ar, with_std=args.with_std, lock=args.lock, deps=args.dep,
          min_hirsel=args.min_hirsel)
