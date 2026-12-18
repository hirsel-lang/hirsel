#!/usr/bin/env python3
"""Stage verified Hirsel-built exporter and schema-generator copies for Buck consumers.

Canonical verified caching lives in the Hirsel development cache via
`tools/self-hosting/config_export.py development`. Independent callers outside
Buck should call `config_export.py development` directly.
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
import tempfile


ROOT = Path(__file__).resolve().parents[2]
EXPORTER = 'hirsel-config-export'
GENERATOR = 'schema-generator'
SOURCES = 'schema-sources.json'
HEX64 = re.compile('[a-f0-9]{64}')


def driver(*arguments):
    command = [sys.executable, '-B', ROOT / 'tools/self-hosting/config_export.py', 'development', *arguments]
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


def _parse_entry(raw):
    try:
        info = json.loads(raw)
    except ValueError as exc:
        raise ValueError('invalid exporter cache record') from exc
    if not isinstance(info, dict):
        raise ValueError('invalid exporter cache record')
    pin = info.get('pin')
    if (not isinstance(pin, dict)
            or not {'inputs', 'key', 'sha256', 'generator', 'sources'}.issubset(pin)
            or not all(isinstance(pin[k], str) and HEX64.fullmatch(pin[k])
                       for k in ('inputs', 'key', 'sha256', 'generator', 'sources'))
            or not isinstance(info.get('exporter'), str)
            or not isinstance(info.get('generator'), str)
            or not isinstance(info.get('sources'), str)):
        raise ValueError('invalid exporter build pin')
    canonical_pin = {k: pin[k] for k in ('inputs', 'key', 'sha256', 'generator')}
    return Path(info['exporter']), Path(info['generator']), Path(info['sources']), pin['sources'], canonical_pin


def _stage_copy(source, dest, expected, kind, *, executable=True, mode=0o555):
    checked(source, expected, kind, executable=executable)
    if dest.is_symlink():
        raise ValueError(f'{dest}: symlinked {kind}')
    if dest.is_file() and (not executable or os.access(dest, os.X_OK)):
        with dest.open('rb') as handle:
            if hashlib.file_digest(handle, 'sha256').hexdigest() == expected:
                return dest
    fd, tmp_name = tempfile.mkstemp(prefix=f'.{dest.name}.', dir=dest.parent)
    tmp = Path(tmp_name)
    try:
        os.close(fd)
        shutil.copyfile(source, tmp)
        tmp.chmod(mode)
        checked(tmp, expected, kind, executable=executable)
        os.replace(tmp, dest)
    except BaseException:
        if tmp.exists():
            tmp.unlink()
        raise
    return checked(dest, expected, kind, executable=executable)


def prepare_exporter():
    source_exporter, source_generator, source_sources, sources_sha256, pin = _parse_entry(driver('--json'))
    directory = ROOT / '.buck2' / EXPORTER
    directory.mkdir(parents=True, exist_ok=True)
    if directory.is_symlink():
        raise ValueError(f'{directory}: symlinked exporter directory')
    with (directory / 'install.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        legacy_pin = directory / 'pin.json'
        if legacy_pin.exists() or legacy_pin.is_symlink():
            legacy_pin.unlink()
        _stage_copy(source_generator, directory / GENERATOR, pin['generator'], 'generator')
        _stage_copy(source_sources, directory / SOURCES, sources_sha256, 'schema sources',
                    executable=False, mode=0o444)
        binary = _stage_copy(source_exporter, directory / EXPORTER, pin['sha256'], 'exporter')
        return binary, pin


def stage_sources():
    dest = ROOT / '.buck2' / EXPORTER / SOURCES
    if dest.is_symlink():
        raise ValueError(f'{dest}: symlinked schema sources')
    root_text = str(ROOT)
    if root_text not in sys.path:
        sys.path.insert(0, root_text)
    tools_dir = str(ROOT / 'tools/self-hosting')
    sys.path.insert(0, tools_dir)
    try:
        import config_export

        expected = config_export.schema_sources_bytes(ROOT)
    finally:
        sys.path.pop(0)
    if dest.is_file() and dest.read_bytes() == expected:
        return dest
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused as CycleRefused

    try:
        ready = development.state_path().is_dir()
    except CycleRefused:
        ready = False
    if not ready:
        if dest.exists():
            raise ValueError(f'{dest}: stale schema sources; run python3 tools/buck2/prepare.py')
        return None
    prepare_exporter()
    if not dest.is_file() or dest.read_bytes() != expected:
        raise ValueError(f'{dest}: schema sources changed during staging')
    return dest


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
