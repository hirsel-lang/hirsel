#!/usr/bin/env python3
"""Pin and verify the compiler and shipping runtime from a native Hirsel kit."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shlex
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
ARCH = 'aarch64' if platform.machine() == 'arm64' else platform.machine()
PLATFORM = f'{ARCH}-apple-darwin' if platform.system() == 'Darwin' else f'{ARCH}-unknown-linux-gnu'
RUNTIME = Path('lib/libhirsel_core_rt.a')
PINS = Path('target/measurement/pinned/sha256')
SHIPPING = 'shipping-native'
PINNED_RUNTIME = re.compile(r'libhirsel_core_rt-(?P<profile>[a-z0-9-]+)-(?P<sha>[0-9a-f]{64})\.a')


def sha256(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def pinned_shipping(runtime):
    match = PINNED_RUNTIME.fullmatch(runtime.name)
    return (match is not None and match['profile'] == SHIPPING
            and runtime.resolve().parent.parts[-(len(PINS.parts) + 1):] == (*PINS.parts, 'runtime')
            and sha256(runtime) == match['sha'])


def identity(compiler, runtime, compiler_profile, runtime_profile=None, diagnostic=False):
    kit = compiler.resolve().parent
    shipping = (pinned_shipping(runtime) or
                ((kit / 'toolchain').is_dir() and runtime.resolve() == (kit / RUNTIME).resolve()))
    profile = SHIPPING if shipping else runtime_profile or 'unknown'
    if not diagnostic and (compiler_profile != 'release' or not shipping):
        raise ValueError('ratios require a release compiler and the shipping native kit runtime; '
                         'run python3 core/tools/measurement_artifacts.py; '
                         'use --diagnostic explicitly for other artifacts')
    return {'compiler_build_profile': compiler_profile,
            'compiler_sha256': sha256(compiler),
            'runtime_archive_profile': profile,
            'runtime_archive_sha256': sha256(runtime),
            'diagnostic': diagnostic}


def pin(source, kind, stem, suffix, mode):
    data = source.read_bytes()
    digest = hashlib.sha256(data).hexdigest()
    directory = ROOT / PINS / kind
    directory.mkdir(parents=True, exist_ok=True)
    target = directory / f'{stem}-{digest}{suffix}'
    if target.exists():
        if sha256(target) != digest:
            raise ValueError(f'pinned {target} no longer matches its name; move it aside and rerun')
        return target, digest
    with tempfile.NamedTemporaryFile(dir=directory, prefix='.pin-', delete=False) as staged:
        staged.write(data)
    os.chmod(staged.name, mode)
    os.replace(staged.name, target)
    return target, digest


def pin_all(compiler, runtime, result):
    digest = result['compiler_sha256']
    directory = ROOT / PINS / 'compiler' / digest / result['runtime_archive_sha256']
    pinned_compiler = directory / 'hirsel'
    if not directory.exists():
        directory.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=directory.parent) as work:
            kit = Path(work) / 'kit'
            kit.mkdir(mode=0o700)
            shutil.copyfile(compiler, kit / 'hirsel')
            (kit / 'hirsel').chmod(0o500)
            for name in ('toolchain', 'lib', 'libexec', 'runtime'):
                source = compiler.resolve().parent / name
                if source.is_dir():
                    shutil.copytree(source, kit / name)
            if sha256(kit / 'hirsel') != digest:
                raise ValueError('compiler changed during pinning')
            try:
                kit.rename(directory)
            except OSError:
                if not directory.is_dir():
                    raise
    compiler_digest = sha256(pinned_compiler)
    if runtime.resolve() == (compiler.resolve().parent / RUNTIME).resolve():
        if sha256(directory / RUNTIME) != result['runtime_archive_sha256']:
            raise ValueError('pinned kit runtime differs from its measured archive')
    pinned_runtime, runtime_digest = pin(runtime, 'runtime', f"libhirsel_core_rt-{result['runtime_archive_profile']}", '.a', 0o444)
    if (compiler_digest, runtime_digest) != (result['compiler_sha256'], result['runtime_archive_sha256']):
        raise ValueError('a live artifact changed while it was pinned; rerun')
    return pinned_compiler, pinned_runtime


def check(path, recorded):
    path = Path(path).absolute()
    wanted = {Path(recorded['compiler']).absolute(): recorded['compiler_sha256'],
              Path(recorded['runtime']).absolute(): recorded['runtime_archive_sha256']}.get(path)
    if wanted is None and 'allocation_runtime' in recorded:
        if path == Path(recorded['allocation_runtime']).absolute():
            wanted = recorded['allocation_runtime_sha256']
    if wanted is None:
        raise ValueError(f'{path} is not a pinned path of this identity; execute only its compiler or runtime')
    actual = sha256(path)
    if actual != wanted:
        raise ValueError(f'{path} hashes to {actual}, the recorded identity is {wanted}')
    return actual


def allocation_linker(cc, directory):
    support = directory / 'allocation_count.o'
    subprocess.run([cc, '-c', '-O2', '-Wall', '-Wextra', '-Werror',
                    ROOT / 'core/tools/measurement_allocation_count.c', '-o', support], check=True)
    wrapper = directory / 'allocation-cc'
    wrapper.write_text('#!/bin/sh\nexec ' + shlex.quote(str(cc)) + ' "$@" '
                       + shlex.quote(str(support)) + ' -Wl,--wrap=write\n')
    wrapper.chmod(0o755)
    return wrapper


def phase_allocations(stderr):
    counts = re.findall(r'^BENCH_ALLOCATIONS (READY|DONE) (\d+)$', stderr, re.M)
    if [phase for phase, _ in counts] != ['READY', 'DONE']:
        raise ValueError('expected one allocation count at READY and one at DONE')
    start, end = (int(value) for _, value in counts)
    if end < start:
        raise ValueError('allocation count went backwards')
    return end - start


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument('--compiler', type=Path)
    p.add_argument('--runtime', type=Path)
    p.add_argument('--compiler-profile', choices=['release', 'checked', 'unknown'])
    p.add_argument('--runtime-profile', choices=['ordinary-release', 'checked', 'unknown'])
    p.add_argument('--diagnostic', action='store_true')
    p.add_argument('--allocation-runtime', type=Path, help='separate allocation-counting archive')
    p.add_argument('--allocation-counter', action='store_true',
                   help='also pin the allocation-counting archive supplied with --allocation-runtime')
    p.add_argument('--check', type=Path, metavar='PATH',
                   help='re-hash PATH and fail unless it matches --identity; call right before each batch')
    p.add_argument('--identity', type=Path, metavar='JSON', help='an earlier output of this tool, for --check')
    args = p.parse_args()
    if bool(args.check) != bool(args.identity):
        p.error('--check and --identity go together')
    if args.check:
        if args.allocation_counter or args.allocation_runtime:
            p.error('allocation options cannot be combined with --check')
        try:
            print(f'ok {check(args.check, json.loads(args.identity.read_text()))} {args.check}')
        except (OSError, ValueError, KeyError) as error:
            p.error(str(error))
        return 0
    if args.runtime and not args.compiler:
        p.error('--runtime needs --compiler')
    try:
        if args.compiler is None:
            executable = os.environ.get('HIRSEL_BIN') or shutil.which('hirsel')
            if not executable:
                p.error('set HIRSEL_BIN or pass --compiler from a native Hirsel kit')
            args.compiler = Path(executable)
        args.compiler = args.compiler.resolve(strict=True)
        if not args.runtime:
            args.runtime = args.compiler.parent / RUNTIME
            args.compiler_profile = args.compiler_profile or 'release'
        else:
            args.compiler_profile = args.compiler_profile or 'unknown'
        result = identity(args.compiler, args.runtime, args.compiler_profile,
                          args.runtime_profile, args.diagnostic)
        compiler, runtime = pin_all(args.compiler, args.runtime, result)
        result.update(compiler=str(compiler), runtime=str(runtime),
                      compiler_source=str(args.compiler.absolute()), runtime_source=str(args.runtime.absolute()),
                      pins=str(ROOT / PINS), compiler_target='hirsel',
                      runtime_archive_target=str(RUNTIME), target=PLATFORM)
        if args.allocation_counter or args.allocation_runtime:
            source = args.allocation_runtime or args.compiler.parent / 'lib/libhirsel_core_rt_allocation_count.a'
            if source.samefile(args.runtime) or sha256(source) == result['runtime_archive_sha256']:
                p.error('allocation counting requires a separate instrumented runtime')
            archive, digest = pin(source, 'runtime', 'libhirsel_core_rt-allocation-count', '.a', 0o444)
            result.update(allocation_runtime=str(archive), allocation_runtime_sha256=digest)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        p.error(str(error))
    print(json.dumps(result, indent=2))
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
