"""Measure workspace diagnostics via `hirsel check --tests --json` on generated packages."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import time

TOOLCHAIN = ', '.join(
    f'("{p}", Toolchain(package: "{p}", major: 1, authority: []))'
    for p in ('std', 'runner', 'store')
)


def number(n):
    return bytes([n]) if n < 128 else bytes([128 | (n & 127)]) + number(n >> 7)


def text(value):
    data = value.encode()
    return number(len(data)) + data


def package(i):
    # Canonical encoding 7, one module, default comptime envelope.
    name = f'fixture.test/pin{i}'
    bindings = (('runner', 'std'), ('std', 'store'), ('std',))[i % 3]
    source = ''.join(f'pub fn value{j}(x: u64) -> u64 {{ x + {i + j}u64 }}\n' for j in range(240))
    content = (
        bytes([7, 0, 6, 0]) + text(name) + bytes([1, 0, 0, 0]) + text('charge-v1')
        + b''.join(map(number, [1 << 24, 1 << 26, 4096, 1 << 25]))
        + number(len(bindings)) + b''.join(text(dep) + text(dep) + bytes([1, 0]) for dep in bindings)
        + number(1) + text('main.hirsel') + number(1) + text('main') + text(source)
        + bytes([0, 0])
    )
    domain = b'hirsel.library-root.v1'
    digest = hashlib.sha256(
        struct.pack('<Q', len(domain)) + domain + struct.pack('<Q', len(content)) + content
    ).hexdigest()
    return name, digest, content


def stage(root, test_error=False, pins=12):
    store = root / 'cache' / 'hirsel' / 'packages'
    deps = [TOOLCHAIN]
    for i in range(pins):
        name, digest, content = package(i)
        shard = store / digest[:2]
        shard.mkdir(parents=True, exist_ok=True)
        (shard / digest[2:]).write_bytes(content)
        deps.append(
            f'("pin{i}", Published(package: "{name}", major: 1, '
            f'root: "sha256:{digest}", locator: Store, authority: []))'
        )
    large = root / 'workspace'
    large.mkdir()
    (large / 'hirsel.hcfg').write_text('pkg_v1.Workspace(members: ["first", "second", "third"])\n')
    for member in ('control', 'first', 'second', 'third'):
        directory = (root / member) if member == 'control' else (large / member)
        directory.mkdir()
        dependencies = TOOLCHAIN if member == 'control' else ', '.join(deps)
        (directory / 'hirsel.hcfg').write_text(
            f'pkg_v1.Package(\n'
            f'    name: "local/{member}", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,\n'
            f'    sources: [("main.hirsel", "main")], dependencies: [{dependencies}],\n'
            f'    tests: Some(Tests(sources: [("test.hirsel", "main")], root_limit: None, grants: [], runs: [])),\n'
            f')\n'
        )
        body = '1u64' if member == 'control' else ' + '.join(f'pin{i}.main.value0(1u64)' for i in range(pins))
        (directory / 'main.hirsel').write_text(f'pub fn sample() -> u64 {{ {body} }}\n')
        test = 'fn verify() -> u64 { sample() }\n'
        if test_error and member == 'first':
            test = 'fn broken() -> u64 { false }\n'
        (directory / 'test.hirsel').write_text(test)
    return root / 'control', large


def measure(cli, target, env, large, pins, test_error):
    command = [str(cli), 'check', '--tests', '--json', str(target)]
    start = time.monotonic_ns()
    result = subprocess.run(command, env=env, capture_output=True, text=True, timeout=30)
    elapsed_ms = (time.monotonic_ns() - start) / 1e6
    expect_fail = large and test_error
    if expect_fail:
        assert result.returncode != 0, (result.returncode, result.stdout, result.stderr)
        assert 'LANG-11' in (result.stdout + result.stderr), (result.stdout, result.stderr)
    else:
        assert result.returncode == 0, (result.returncode, result.stdout, result.stderr)
    digest = hashlib.sha256((result.stdout + result.stderr).encode()).hexdigest()
    print(json.dumps(dict(
        large=large,
        pins=pins if large else 0,
        total_ms=elapsed_ms,
        diagnostics_sha256=digest,
    )), flush=True)


def run(prefix, root, rounds, pins, test_error=False):
    cli = prefix / 'hirsel'
    control, large = stage(root, test_error, pins)
    env = os.environ | dict(
        XDG_CACHE_HOME=str(root / 'cache'),
        XDG_RUNTIME_DIR=str(root / 'run'),
        XDG_DATA_HOME=str(root / 'data'),
    )
    (root / 'run').mkdir(mode=0o700, exist_ok=True)
    measure(cli, control, env, False, pins, test_error)
    for _ in range(rounds):
        measure(cli, large, env, True, pins, test_error)


if __name__ == '__main__':
    if not __debug__:
        raise RuntimeError('the benchmark requires Python assertions')
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('prefix', type=Path)
    parser.add_argument('--rounds', type=int, default=3)
    parser.add_argument('--pins', type=int, choices=(10, 12, 13), default=12)
    parser.add_argument('--test-error', action='store_true')
    args = parser.parse_args()
    if args.rounds < 1:
        parser.error('--rounds must be positive')
    with tempfile.TemporaryDirectory() as work:
        run(args.prefix.resolve(), Path(work), args.rounds, args.pins, args.test_error)
