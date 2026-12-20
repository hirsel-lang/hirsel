"""Assemble the fixtures shipped beside a relocatable toolchain prefix."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[2]
RUNNER = ROOT / 'tools/decoder-fuzz'
CORPUS = ROOT / 'core/tests/decoder-corpus'
PAIR = 'hirsel-fixture-pair.json'


def sha256(file):
    with file.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def stage(prefix, companion, release, target, revision):
    record = dict(version=1, release=release, host=target, target=target, revision=revision,
                  hirsel_sha256=sha256(prefix / 'hirsel'))
    companion.mkdir()
    for name in ('hirsel-fixtures', 'fixtures.py', 'suites.json'):
        shutil.copy2(RUNNER / name, companion / name)
    (companion / 'fixtures.py').chmod(0o644)
    shutil.copy2(ROOT / 'LICENSE', companion / 'LICENSE')
    corpus = companion / 'corpus'
    corpus.mkdir()
    suites = json.loads((companion / 'suites.json').read_bytes())
    for suite in suites.values():
        for fixture in suite['members'].values():
            if stem := fixture.get('corpus'):
                shutil.copy2(CORPUS / f'{stem}.json', corpus)
    content = json.dumps(record, indent=2) + '\n'
    (companion / PAIR).write_text(content)
    (prefix / PAIR).write_text(content)


def programs(compiler, work, *arguments, node=None, output=None):
    """Build the distribution driver with digest-pinned Exec profiles in a private directory."""
    host = os.environ.get('HIRSEL_BIN') or os.environ.get('HIRSEL')
    host = compiler if output is not None else shutil.which(host or 'hirsel') or compiler
    with tempfile.TemporaryDirectory(prefix='programs-', dir=work) as raw:
        scratch = Path(raw).resolve()
        run = scratch / 'work'
        run.mkdir()
        images = {'hirsel': compiler}
        if node:
            images['node'] = node
        profiles = []
        cwd = json.dumps(str(run), ensure_ascii=False)
        for name, image in images.items():
            path = Path(image).resolve(strict=True)
            digest = sha256(path)
            profiles.append(
                f'("{name}", Profile(image: {json.dumps(str(path), ensure_ascii=False)}, sha256: "{digest}", '
                f'argv0: "{name}", args: [[Rest]], dirs: [("work", {cwd})], env: [("PATH", Fixed("")), '
                f'("HOME", Fixed({cwd})), ("TMPDIR", Fixed({cwd})), ("HIRSEL_JOBS", Fixed("1"))]))')
        (scratch / 'exec.hdata').write_text('exec_v1.Policy(profiles: [' + ','.join(profiles) + '])\n')
        grant = 'exec.hdata ' + ','.join(images)
        shutil.copytree(ROOT / 'tools/toolchain-dist/programs', scratch / 'programs')
        subprocess.run([Path(host).resolve(), 'build', 'programs', '--frozen',
                        '--grant', 'Stdout', '--grant', 'Stderr', '--grant', 'Tasks',
                        '--grant', f'ReadOnlyDir={ROOT}', '--dir', run, '--grant', 'Exec=' + grant,
                        '-o', 'driver'], cwd=scratch, check=True)
        subprocess.run([scratch / 'driver', '--hirsel-exec=' + grant, *arguments],
                       cwd=scratch, check=True)
        if output is None:
            return
        if arguments[0] == 'pack':
            shutil.copytree(run / 'archives', output, dirs_exist_ok=True)
            return
        output.mkdir(parents=True, exist_ok=True)
        for image in (run / 'images').iterdir():
            if image.is_file():
                image.chmod(0o500)
                shutil.move(image, output / image.name)
        if arguments[0] == 'darwin':
            (run / 'platform_main').chmod(0o500)
            shutil.move(run / 'platform_main', work / 'platform_main')


def compute_smoke(compiler, work, case='witness', *, node=None, tsc=None):
    programs(compiler, work, case, *([tsc.resolve()] if tsc else []), node=node)


def dispatch():
    if sys.argv[1:2] not in (['compute'], ['places']):
        sys.exit('expected compute or places')
    command = sys.argv[1]
    parser = argparse.ArgumentParser(prog=f'fixture_dist.py {command}')
    parser.add_argument('compiler', type=Path)
    if command == 'compute':
        parser.add_argument('case', choices=['witness', 'sizes', 'parity', 'packet_sdk', 'exports', 'all'])
        parser.add_argument('--node', type=Path)
        parser.add_argument('--tsc', type=Path)
        options = parser.parse_args(sys.argv[2:])
        if options.case not in ('sizes', 'witness') and not options.node:
            parser.error('SDK checks require --node')
        if options.case in ('exports', 'all') and not options.tsc:
            parser.error('export checks require --tsc')
        compute_smoke(options.compiler, None, options.case, node=options.node, tsc=options.tsc)
    else:
        parser.add_argument('output', type=Path)
        options = parser.parse_args(sys.argv[2:])
        programs(options.compiler, None, 'places', output=options.output)


if __name__ == '__main__':
    try:
        dispatch()
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode)
