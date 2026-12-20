#!/usr/bin/env python3
"""Instrument, train and optimize the compiler's engine libLLVM with BOLT."""

import argparse
from collections import Counter
import json
import os
from pathlib import Path
import platform
import resource
import shutil
import subprocess
import tempfile

from engine_llvm import CC, TARGET, arena, shadow, shadow_engine, shadow_environment

# BOLT keeps the disassembled functions and their instrumentation tables in
# memory. Profile 16 MiB of code at a time under the 8 GiB cap.
INSTRUMENTATION_SHARD_BYTES = 16 << 20
WORKLOADS = {'release std', 'cold LangArena'}
# rustc src/tools/opt-dist/src/bolt.rs, on x86-64.
OPTIMIZE = [
    '-reorder-blocks=ext-tsp', '-reorder-functions=cdsort',
    '-split-functions', '-split-strategy=cdsplit', '-split-all-cold',
    '-jump-tables=move', '-icf=all', '-update-debug-sections', '-dyno-stats',
]


def run(command, work, env=None, **options):
    subprocess.run(command, cwd=work, env=env, check=True, **options)


def publish_std(compiler, work, env):
    package = work / 'packages'
    run([compiler, 'std-product', '--store', package, '--target', TARGET], work, env,
        stdout=subprocess.DEVNULL)
    return package


def release(compiler, runtime, package, arguments, work, store, output):
    return [compiler, 'build', *arguments, '--backend', 'llvm', '--release',
            '--core-product', package, '--runtime', runtime, '--cc', CC,
            '--store', work / store, '-o', work / output]


def train(compiler, runtime, work, profile):
    work.mkdir()
    env = shadow_environment(compiler) | dict(XDG_CACHE_HOME=str(work / 'cache'),
                                             XDG_STATE_HOME=str(work / 'state'), XDG_DATA_HOME=str(work / 'data'))
    recorded = set()

    def workload(name, build):
        before = set(profile.parent.glob('prof.fdata.*'))
        print(f'bolt: training on {name}', flush=True)
        result = build()
        profiles = set(profile.parent.glob('prof.fdata.*')) - before
        if any(p.stat().st_size for p in profiles):
            recorded.add(name)
        return result

    def build_program(name, arguments):
        run(release(compiler, runtime, package, arguments, work, name + '-store', name), work, env)
        if not (work / name).is_file():
            raise RuntimeError(f'{name} did not produce a release executable')

    package = workload('release std', lambda: publish_std(compiler, work, env))
    workload('cold LangArena', lambda: build_program('arena', arena(work)))
    return recorded


def instrumentation_shards(source, work):
    """Partition defined function symbols by address so aliases stay together."""
    symbols = subprocess.check_output(
        [CC.with_name('llvm-nm'), '--format=posix', '--numeric-sort', '--defined-only', source],
        text=True)
    local_ids = Counter()
    shards = {}
    start = None
    for line in symbols.splitlines():
        name, kind, address, *_ = line.split()
        if kind not in 'TtWwi':
            continue
        address = int(address, 16)
        if start is None:
            start = address
        if kind == 't':
            # BOLT suffixes local symbols with a one-based occurrence number.
            local_ids[name] += 1
            name = f'{name}/{local_ids[name]}'
        shards.setdefault((address - start) // INSTRUMENTATION_SHARD_BYTES, []).append(name)
    if not shards:
        raise RuntimeError(f'no defined function symbols in {source}')
    for index, names in sorted(shards.items()):
        batch = work / str(index)
        batch.mkdir()
        selection = batch / 'functions'
        selection.write_text('\n'.join(names) + '\n')
        yield batch, [f'-funcs-file-no-regex={selection}']


def optimize(compiler, library, runtime, output):
    """Train a profile of `library` on WORKLOADS and rewrite it into `output`."""
    # LangArena opens more files than Docker's default soft descriptor limit.
    _, hard = resource.getrlimit(resource.RLIMIT_NOFILE)
    resource.setrlimit(resource.RLIMIT_NOFILE, (hard, hard))
    bolt = os.environ.get('LLVM_BOLT', 'llvm-bolt')
    # Limit BOLT's per-thread memory during instrumentation and rewriting.
    tool = [bolt, '-thread-count=1', '-relocs']
    with tempfile.TemporaryDirectory(prefix='hirsel-bolt-') as scratch:
        work = Path(scratch)
        profile = profile_of(compiler, library, runtime, tool, work)
        with tempfile.TemporaryDirectory(prefix='.bolt-', dir=output.parent) as staging:
            candidate = Path(staging) / output.name
            run([*tool, library, '-data', profile, *OPTIMIZE, '-o', candidate], work)
            candidate.replace(output)


def profile_of(compiler, library, runtime, tool, work):
    """Instrument `library`, train it on WORKLOADS and return the merged profile in `work`."""
    merge = os.environ.get('MERGE_FDATA', 'merge-fdata')
    instrumented = shadow(library.parent, compiler, work / 'shadow')
    target = shadow_engine(instrumented)
    staged = target.with_name('instrumented')
    recorded = set()
    for batch, selection in instrumentation_shards(library, work):
        print(f'bolt: instrumenting engine function group {batch.name}', flush=True)
        profile = batch / 'prof.fdata'
        run([*tool, library, '-instrument', *selection, f'-instrumentation-binpath={target}',
             f'-instrumentation-file={profile}', '-instrumentation-file-append-pid', '-o', staged], work)
        staged.replace(target)
        recorded.update(train(instrumented, runtime, batch / 'training', profile))
        target.unlink()
        shutil.rmtree(batch / 'training')
    if missing := WORKLOADS - recorded:
        raise RuntimeError(f'no nonempty BOLT profile from {", ".join(sorted(missing))}')
    profile = work / 'merged.fdata'
    raw = sorted(path for path in work.rglob('prof.fdata.*') if path.stat().st_size)
    with profile.open('wb') as merged:
        run([merge, *raw], work, stdout=merged)
    if profile.stat().st_size == 0:
        raise RuntimeError('merge-fdata produced an empty profile')
    for path in raw:
        path.unlink()
    return profile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    engine = commands.add_parser('engine')
    engine.add_argument('library', type=Path)
    engine.add_argument('output', type=Path)
    engine.add_argument('--artifacts', type=Path, required=True)
    args = parser.parse_args()
    if platform.machine() == 'aarch64':
        parser.error('ARM64 links preserve the Cortex-A53 erratum 843419 workaround without BOLT')
    artifacts = json.loads(args.artifacts.read_text())
    optimize(Path(artifacts['compiler']).resolve(), args.library.resolve(),
             Path(artifacts['runtime']).resolve(), args.output.absolute())


if __name__ == '__main__':
    main()
