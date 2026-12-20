#!/usr/bin/env python3
"""Exercise checkout projections, native self-host cache reuse and Buck staging."""
from concurrent.futures import ThreadPoolExecutor
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from tools.lib import atomic, hcfg


SOURCE = 'compiler/source.hirsel'
SCHEMA = 'core/programs/platform/host-settings.hirsel'
BOOTSTRAP = 'tools/buck2/bootstrap_config_exporter.py'
FAKE_HIRSEL = f'''#!{sys.executable}
import argparse, fcntl, hashlib, json, os, shutil, sys
from pathlib import Path

assert sys.argv[1:3] == ['self-host', 'stage-config-export'], sys.argv
parser = argparse.ArgumentParser()
parser.add_argument('--cache', required=True)
parser.add_argument('--out', required=True)
parser.add_argument('--sources-only', action='store_true')
args = parser.parse_args(sys.argv[3:])
cache = os.environ.get('HIRSEL_CACHE_DIR', '')
if not cache:
    sys.exit('hirsel self-host: missing development producer cache')
cache_root = Path(cache)
marker = cache_root / 'seed'
if marker.read_bytes() != b'seed':
    sys.exit('hirsel self-host: seed differs from pin')
value = Path('compiler/source.hirsel').read_text() + Path('core/programs/platform/host-settings.hirsel').read_text()
key = hashlib.sha256(value.encode()).hexdigest()
parent = cache_root / 'development' / 'config-export'
parent.mkdir(parents=True, exist_ok=True)
guard = os.open(parent, os.O_DIRECTORY | os.O_NOFOLLOW)
try:
    fcntl.flock(guard, fcntl.LOCK_EX)
    entry = parent / key
    exp = entry / 'exporter' / 'out'
    gen = entry / 'generator' / 'out'
    srcs = entry / 'schema-sources.json'
    pin_file = entry / 'pin.json'
    if entry.exists() or entry.is_symlink():
        if entry.is_symlink() or not entry.is_dir():
            sys.exit('hirsel self-host: missing or symlinked cached exporter directory')
        pin = json.loads(pin_file.read_bytes())
        for path, expected, kind in ((exp, pin['sha256'], 'exporter'), (gen, pin['generator'], 'generator'),
                                     (srcs, pin['sources'], 'schema sources')):
            if path.is_symlink() or not path.is_file():
                sys.exit(f'hirsel self-host: missing cached {{kind}}')
            if hashlib.sha256(path.read_bytes()).hexdigest() != expected:
                sys.exit(f'hirsel self-host: cached {{kind}} differs from build receipt')
    else:
        assert not os.environ.get('NO_BUILD')
        exp.parent.mkdir(parents=True)
        gen.parent.mkdir(parents=True)
        exp.write_text('#!/bin/sh\\necho ' + value + '\\n')
        exp.chmod(0o555)
        gen.write_text('#!/bin/sh\\necho gen:' + value + '\\n')
        gen.chmod(0o555)
        srcs.write_text(json.dumps({{'host_v1': [['host-settings.hirsel', value]]}}, sort_keys=True) + '\\n')
        srcs.chmod(0o444)
        pin = dict(inputs=key, key=key, sha256=hashlib.sha256(exp.read_bytes()).hexdigest(),
                   generator=hashlib.sha256(gen.read_bytes()).hexdigest(),
                   sources=hashlib.sha256(srcs.read_bytes()).hexdigest())
        pin_file.write_text(json.dumps(pin, sort_keys=True))
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    for src, dst, mode in ((gen, out_dir / 'schema-generator', 0o500),
                           (srcs, out_dir / 'schema-sources.json', 0o400),
                           (exp, out_dir / 'hirsel-config-export', 0o500)):
        if dst.exists():
            dst.unlink()
        shutil.copyfile(src, dst)
        dst.chmod(mode)
    info = dict(
        ok=True,
        out=args.out,
        exporter=f'{{args.out}}/hirsel-config-export',
        generator=f'{{args.out}}/schema-generator',
        sources=f'{{args.out}}/schema-sources.json',
        inputs_sha256=pin['inputs'],
        key=pin['key'],
        exporter_sha256=pin['sha256'],
        generator_sha256=pin['generator'],
        sources_sha256=pin['sources'],
    )
    print(json.dumps(info, sort_keys=True))
finally:
    os.close(guard)
'''


class CheckoutProjections(unittest.TestCase):
    def test_ci_reads_only_current_manifest_bytes_and_observes_replacement(self):
        with tempfile.TemporaryDirectory() as home, patch.dict(
                os.environ, HOME=home, CI='1', HIRSEL_CONFIG_PROJECTIONS='', HIRSEL_CONFIG_EXPORTER=''):
            directory = Path(home) / 'package'
            directory.mkdir()
            manifest = directory / 'hirsel.hcfg'
            projections = hcfg.default_projection_path()
            schema = 'pkg_v1.Workspace'
            for name, refusal in (('one', 'cannot read config projections'), ('two', 'stale config projections')):
                hcfg.workspace(directory, [name])
                with self.assertRaisesRegex(hcfg.ProjectionUnavailable, refusal):
                    hcfg.read(manifest, schema)
                key = hcfg.projection_key('--auto', manifest.read_bytes())
                value = {'members': [name]}
                record = json.dumps({'version': 1, 'root': schema, 'value': value})
                atomic.atomic_write_json(projections, {key: {'status': 0, 'stdout': record, 'stderr': ''}})
                self.assertEqual(hcfg.read(manifest, schema), value)


class ConfigExporterCache(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.store = self.scratch / 'unused-buck2-store'
        self.cache = self.scratch / 'cache'
        self.cache.mkdir()
        (self.cache / 'seed').write_bytes(b'seed')
        self.fake_seed = self.scratch / 'seed-bin' / 'hirsel'
        (self.fake_seed.parent / 'toolchain').mkdir(parents=True)
        (self.fake_seed.parent / 'toolchain' / 'launcher-shell').write_bytes(b'shell')
        self.fake_seed.write_text(FAKE_HIRSEL)
        self.fake_seed.chmod(0o555)

    def checkout(self, name):
        root = self.scratch / name
        for path, content in {SOURCE: 'old', SCHEMA: '', 'seed': 'seed'}.items():
            output = root / path
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_text(content)
        (root / BOOTSTRAP).parent.mkdir(parents=True)
        shutil.copyfile(ROOT / BOOTSTRAP, root / BOOTSTRAP)
        return root

    def prepare(self, root, **changes):
        env = os.environ | {
            'HIRSEL_BUCK2_STORE': 'off', 'HOME': str(self.scratch),
            'HIRSEL_CACHE_DIR': str(self.cache), 'HIRSEL_CONFIG_EXPORTER': '/unused',
            'HIRSEL_BIN': str(self.fake_seed),
        } | changes
        return subprocess.run([sys.executable, BOOTSTRAP], cwd=root, env=env, capture_output=True, text=True)

    def verify(self, result, value):
        self.assertEqual(result.returncode, 0, result.stderr)
        binary = Path(result.stdout.strip())
        self.assertEqual(subprocess.check_output([binary], text=True), value + '\n')
        self.assertEqual(subprocess.check_output([binary.with_name('schema-generator')], text=True),
                         f'gen:{value}\n')
        self.assertEqual(binary.with_name('schema-sources.json').read_text(),
                         f'{{"host_v1": [["host-settings.hirsel", "{value}"]]}}\n')
        self.assertFalse((binary.parent / 'pin.json').exists())
        self.assertFalse(self.store.exists())
        return binary

    def test_shared_hirsel_cache_reuse_without_buck_store_or_dot_buck2(self):
        first = self.checkout('first')
        second = self.checkout('second')
        self.verify(self.prepare(first, HIRSEL_BUCK2_STORE=str(self.store)), 'old')
        shutil.rmtree(first / '.buck2')
        self.assertFalse((first / '.buck2').exists())
        self.verify(self.prepare(first, NO_BUILD='1', HIRSEL_BUCK2_STORE='off'), 'old')
        with ThreadPoolExecutor(max_workers=2) as pool:
            runs = [pool.submit(self.prepare, second, NO_BUILD='1', HIRSEL_BUCK2_STORE='off') for _ in range(2)]
            for run in runs:
                self.verify(run.result(), 'old')
        (second / SOURCE).write_text('odd')
        self.verify(self.prepare(second), 'odd')
        (second / SCHEMA).write_text('new')
        self.verify(self.prepare(second), 'oddnew')
        self.verify(self.prepare(first, NO_BUILD='1'), 'old')

    def test_warm_cache_requires_producer_and_intact_artifacts(self):
        root = self.checkout('warm')
        binary = self.verify(self.prepare(root), 'old')
        for change, reason in [({'HIRSEL_CACHE_DIR': ''}, 'missing development producer cache'),
                               ({'HIRSEL_CACHE_DIR': str(self.scratch / 'absent')}, 'No such file')]:
            refused = self.prepare(root, **change)
            self.assertEqual(refused.returncode, 1)
            self.assertIn(reason, refused.stderr)
            self.assertFalse(refused.stdout)
        entries = list((self.cache / 'development' / 'config-export').iterdir())
        self.assertEqual(len(entries), 1)
        cached_exp = entries[0] / 'exporter' / 'out'
        saved_exp = cached_exp.read_bytes()
        cached_exp.chmod(0o700)
        cached_exp.write_text('broken')
        self.assertIn('cached exporter differs from build receipt', self.prepare(root, NO_BUILD='1').stderr)
        cached_exp.write_bytes(saved_exp)
        cached_exp.chmod(0o555)
        cached_gen = entries[0] / 'generator' / 'out'
        saved_gen = cached_gen.read_bytes()
        cached_gen.chmod(0o700)
        cached_gen.write_text('broken')
        self.assertIn('cached generator differs from build receipt', self.prepare(root, NO_BUILD='1').stderr)
        cached_gen.write_bytes(saved_gen)
        cached_gen.chmod(0o555)
        cached_srcs = entries[0] / 'schema-sources.json'
        saved_srcs = cached_srcs.read_bytes()
        cached_srcs.chmod(0o600)
        cached_srcs.write_text('broken')
        self.assertIn('cached schema sources differs from build receipt', self.prepare(root, NO_BUILD='1').stderr)
        cached_srcs.write_bytes(saved_srcs)
        cached_srcs.chmod(0o444)
        self.verify(self.prepare(root, NO_BUILD='1'), 'old')

    def test_staged_copies_refuse_symlinks_and_recover_missing_or_altered_files(self):
        root = self.checkout('stage')
        binary = self.verify(self.prepare(root), 'old')
        tool = binary.with_name('schema-generator')
        tool.unlink()
        tool.symlink_to(binary)
        refused = self.prepare(root, NO_BUILD='1')
        self.assertEqual(refused.returncode, 1)
        self.assertIn('symlinked generator', refused.stderr)
        tool.unlink()
        self.verify(self.prepare(root, NO_BUILD='1'), 'old')
        binary.chmod(0o700)
        binary.write_text('stale')
        self.verify(self.prepare(root, NO_BUILD='1'), 'old')
        srcs = binary.with_name('schema-sources.json')
        srcs.unlink()
        srcs.symlink_to(binary)
        refused = self.prepare(root, NO_BUILD='1')
        self.assertEqual(refused.returncode, 1)
        self.assertIn('symlinked schema sources', refused.stderr)
        srcs.unlink()
        self.verify(self.prepare(root, NO_BUILD='1'), 'old')


if __name__ == '__main__':
    unittest.main()
