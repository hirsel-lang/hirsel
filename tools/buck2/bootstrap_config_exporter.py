#!/usr/bin/env python3
"""Build the structural exporter before reading checkout manifests or starting Buck."""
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

import bootstrap_store

ROOT = Path(__file__).resolve().parents[2]
EXPORTER = 'hirsel-config-export'
GENERATOR = 'schema-generator'


def driver(*arguments):
    command = [sys.executable, '-B', ROOT / 'tools/self-hosting/config_export.py', 'development', *arguments]
    result = subprocess.run(command, cwd=ROOT, capture_output=True, text=True)
    if result.returncode:
        raise ValueError(result.stderr.strip() or f'exporter bootstrap exited {result.returncode}')
    return result.stdout.strip()


def read_pin(record, identity):
    pin = json.loads(record.read_bytes())
    if isinstance(pin, dict) and (pin.get('inputs') != identity or 'generator' not in pin):
        return None
    if (not isinstance(pin, dict) or set(pin) != {'inputs', 'key', 'sha256', 'generator'}
            or not all(isinstance(v, str) and re.fullmatch('[a-f0-9]{64}', v) for v in pin.values())):
        raise ValueError('invalid exporter build pin')
    return pin


def checked(binary, expected, kind='exporter'):
    if binary.is_symlink() or not binary.is_file() or not os.access(binary, os.X_OK):
        raise ValueError(f'{binary}: missing executable {kind}')
    with binary.open('rb') as source:
        if hashlib.file_digest(source, 'sha256').hexdigest() != expected:
            raise ValueError(f'{binary}: {kind} differs from build receipt')
    return binary


def prepare_exporter():
    def build(tree):
        with tempfile.TemporaryDirectory(prefix='config-export-') as scratch:
            work = Path(scratch) / 'build'
            binary = Path(driver('--work', work))
            receipt = json.loads((work / 'receipt.json').read_bytes())
            pin = dict(inputs=identity, key=receipt['key'], sha256=receipt['exporter']['produced'],
                       generator=receipt['generator']['produced'])
            if driver('--fingerprint') != identity:
                raise ValueError('exporter inputs changed during the build')
            tree.mkdir()
            generator = Path(receipt['generator']['output'])
            for name, tool in [(GENERATOR, checked(generator, pin['generator'], 'generator')),
                               (EXPORTER, checked(binary, pin['sha256']))]:
                shutil.copyfile(tool, tree / name)
                (tree / name).chmod(0o755)
            (tree / 'pin.json').write_text(json.dumps(pin, sort_keys=True))

    directory = ROOT / '.buck2' / EXPORTER
    directory.mkdir(parents=True, exist_ok=True)
    with (directory / 'install.lock').open('a') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        identity = driver('--fingerprint')
        store_key = hashlib.sha256(f'{GENERATOR}:{identity}'.encode()).hexdigest()
        binary = directory / EXPORTER
        record = directory / 'pin.json'
        if record.exists() and (pin := read_pin(record, identity)):
            checked(directory / GENERATOR, pin['generator'], 'generator')
            return checked(binary, pin['sha256']), pin
        stage = directory / 'stage'
        if stage.exists():
            shutil.rmtree(stage)
        try:
            if not bootstrap_store.materialize(ROOT, EXPORTER, store_key, build, stage, private=True):
                build(stage)
            pin = read_pin(stage / 'pin.json', identity)
            if not pin:
                raise ValueError('cached exporter differs from predecessor or source inventory')
            checked(stage / GENERATOR, pin['generator'], 'generator')
            os.replace(checked(stage / EXPORTER, pin['sha256']), binary)
            os.replace(stage / GENERATOR, directory / GENERATOR)
            os.replace(stage / 'pin.json', record)
            return binary, pin
        finally:
            if stage.exists():
                shutil.rmtree(stage)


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
