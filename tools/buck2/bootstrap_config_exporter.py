#!/usr/bin/env python3
"""Stage verified Hirsel-built exporter and schema-generator copies for Buck consumers.

Canonical verified staging runs natively via `hirsel self-host stage-config-export`.
"""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[2]
EXPORTER = 'hirsel-config-export'
GENERATOR = 'schema-generator'
SOURCES = 'schema-sources.json'
HEX64 = re.compile('[a-f0-9]{64}')


def _cache_root():
    if 'HIRSEL_CACHE_DIR' in os.environ:
        val = os.environ['HIRSEL_CACHE_DIR']
        if not val:
            raise ValueError('missing development producer cache')
        root = Path(val)
        if not root.is_absolute():
            raise ValueError('HIRSEL_CACHE_DIR must be absolute')
        return root
    base = Path(os.environ.get('XDG_CACHE_HOME', ''))
    if not base.is_absolute():
        home = Path(os.environ.get('HOME', ''))
        if not home.is_absolute():
            raise ValueError('missing HIRSEL_CACHE_DIR, XDG_CACHE_HOME or HOME')
        base = home / '.cache'
    return base / 'hirsel'


def _has_self_host_seed(binary):
    return (
        binary.is_file()
        and os.access(binary, os.X_OK)
        and (binary.parent / 'toolchain/launcher-shell').is_file()
    )


def _find_hirsel_seed():
    env_bin = os.environ.get('HIRSEL_BIN')
    if env_bin:
        cand = Path(env_bin)
        if _has_self_host_seed(cand):
            return cand
        raise ValueError(f'missing self-hosting hirsel seed: {cand}')
    cache = _cache_root()
    for cand in (ROOT / 'tools/buck2/toolchains/hirsel-native/hirsel', ROOT / 'target/self-host-stage/hirsel',
                 cache / 'self-host/hirsel'):
        if _has_self_host_seed(cand):
            return cand
    dev_cli = cache / 'development-cli'
    if dev_cli.is_dir():
        cands = [d / 'hirsel' for d in dev_cli.iterdir() if d.is_dir() and _has_self_host_seed(d / 'hirsel')]
        if cands:
            cands.sort(key=lambda p: p.stat().st_mtime, reverse=True)
            return cands[0]
    on_path = shutil.which('hirsel')
    if on_path and _has_self_host_seed(Path(on_path).resolve()):
        return Path(on_path).resolve()
    raise ValueError('no standalone self-hosting hirsel seed found (set HIRSEL_BIN or install ~/.cache/hirsel/self-host/hirsel)')


def driver(*arguments):
    seed = _find_hirsel_seed()
    command = [str(seed), 'self-host', 'stage-config-export', *arguments]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(result.stderr.strip() or f'exporter bootstrap exited {result.returncode}')
    return result.stdout.strip()


def checked(binary, expected, kind='exporter', *, executable=True):
    binary = Path(binary)
    if binary.is_symlink() or not binary.is_file() or (executable and not os.access(binary, os.X_OK)):
        prefix = 'missing executable' if executable else 'missing'
        raise ValueError(f'{binary}: {prefix} {kind}')
    with binary.open('rb') as source:
        if hashlib.file_digest(source, 'sha256').hexdigest() != expected:
            raise ValueError(f'{binary}: {kind} differs from build receipt')
    return binary


def _check_not_symlink(path, kind):
    if path.is_symlink():
        raise ValueError(f'{path}: symlinked {kind}')


def _parse_receipt(raw):
    try:
        info = json.loads(raw)
    except ValueError as exc:
        raise ValueError('invalid exporter cache record') from exc
    if not isinstance(info, dict):
        raise ValueError('invalid exporter cache record')
    pin_keys = ('inputs_sha256', 'key', 'exporter_sha256', 'generator_sha256', 'sources_sha256')
    path_keys = ('exporter', 'generator', 'sources')
    if (not all(isinstance(info.get(k), str) and HEX64.fullmatch(info[k]) for k in pin_keys)
            or not all(isinstance(info.get(k), str) for k in path_keys)):
        raise ValueError('invalid exporter build pin')
    canonical_pin = {
        'inputs': info['inputs_sha256'],
        'key': info['key'],
        'sha256': info['exporter_sha256'],
        'generator': info['generator_sha256'],
    }
    return (
        ROOT / info['exporter'],
        ROOT / info['generator'],
        ROOT / info['sources'],
        info['sources_sha256'],
        canonical_pin,
    )


def prepare_exporter():
    directory = ROOT / '.buck2' / EXPORTER
    directory.mkdir(parents=True, exist_ok=True)
    if directory.is_symlink():
        raise ValueError(f'{directory}: symlinked exporter directory')
    with (directory / 'install.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        legacy_pin = directory / 'pin.json'
        if legacy_pin.exists() or legacy_pin.is_symlink():
            legacy_pin.unlink()
        _check_not_symlink(directory / GENERATOR, 'generator')
        _check_not_symlink(directory / SOURCES, 'schema sources')
        _check_not_symlink(directory / EXPORTER, 'exporter')
        out_rel = f'.buck2/{EXPORTER}'
        raw = driver('--cache', 'target/hirsel-cache', '--out', out_rel)
        exp_path, gen_path, src_path, sources_sha256, pin = _parse_receipt(raw)
        checked(gen_path, pin['generator'], 'generator')
        checked(src_path, sources_sha256, 'schema sources', executable=False)
        binary = checked(exp_path, pin['sha256'], 'exporter')
        return binary, pin


def stage_sources():
    dest = ROOT / '.buck2' / EXPORTER / SOURCES
    _check_not_symlink(dest, 'schema sources')
    try:
        raw = driver('--sources-only', '--out', f'.buck2/{EXPORTER}')
    except ValueError:
        if dest.is_file():
            return dest
        return None
    try:
        info = json.loads(raw)
    except ValueError as exc:
        raise ValueError('invalid schema sources receipt') from exc
    expected = info.get('sources_sha256')
    if not isinstance(expected, str) or not HEX64.fullmatch(expected):
        raise ValueError('invalid schema sources receipt')
    return checked(dest, expected, 'schema sources', executable=False)


def bootstrap_exporter():
    return prepare_exporter()[0]


def write_projections(destination, exporter):
    import generated
    import project_config
    from preparation.action import emit

    binary, pin = exporter
    records = emit(checked(binary, pin['sha256']), project_config.inputs(ROOT))
    if prepare_exporter() != exporter:
        raise ValueError('exporter inputs changed during projection')
    generated.write(destination, json.dumps(records, sort_keys=True) + '\n')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--projections', action='store_true', help='emit config data for local worktree checks')
    args = parser.parse_args()
    if args.projections:
        import project_config

        output = ROOT / project_config.PROJECTIONS
        write_projections(output, prepare_exporter())
        print(output)
    else:
        print(bootstrap_exporter())


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(f'config export: {error}')
