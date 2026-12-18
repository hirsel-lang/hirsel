#!/usr/bin/env python3
"""Exercise shared preparation and input checks with a fixture bootstrap driver."""
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
SOURCE = 'compiler/source.hirsel'
SCHEMA = 'core/programs/platform/host-settings.hirsel'
TOOLS = ('tools/buck2/bootstrap_config_exporter.py', 'tools/buck2/bootstrap_store.py',
         'tools/lib/__init__.py', 'tools/lib/hashutil.py')
DRIVER = '''import argparse, hashlib, json, os, sys
from pathlib import Path

assert sys.argv[1] == 'development', sys.argv
parser = argparse.ArgumentParser()
parser.add_argument('--work', type=Path)
parser.add_argument('--fingerprint', action='store_true')
args = parser.parse_args(sys.argv[2:])
cache = os.environ.get('HIRSEL_CACHE_DIR', '')
if not cache:
    sys.exit('config export: missing development producer cache')
marker = Path(cache) / 'seed'
if marker.read_bytes() != b'seed':
    sys.exit('config export: seed differs from pin')
value = Path('compiler/source.hirsel').read_text() + Path('core/programs/platform/host-settings.hirsel').read_text()
key = hashlib.sha256(value.encode()).hexdigest()
if args.fingerprint:
    print(key)
else:
    assert not os.environ.get('NO_BUILD')
    args.work.mkdir()
    exe = args.work / 'out'
    exe.write_text('#!/bin/sh\\necho ' + value + '\\n')
    exe.chmod(0o755)
    digest = hashlib.sha256(exe.read_bytes()).hexdigest()
    receipt = dict(key=key, exporter=dict(produced=digest), generator=dict(output=str(exe), produced=digest))
    (args.work / 'receipt.json').write_text(json.dumps(receipt))
    print(exe)
'''


class ConfigExporterCache(unittest.TestCase):
    def setUp(self):
        self.scratch = Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()
        self.store = self.scratch / 'store'
        self.cache = self.scratch / 'cache'
        self.cache.mkdir()
        (self.cache / 'seed').write_bytes(b'seed')

    def checkout(self, name):
        root = self.scratch / name
        for path, content in {SOURCE: 'old', SCHEMA: '', 'tools/self-hosting/config_export.py': DRIVER,
                              'seed': 'seed'}.items():
            output = root / path
            output.parent.mkdir(parents=True, exist_ok=True)
            output.write_text(content)
        for path in TOOLS:
            (root / path).parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT / path, root / path)
        return root

    def prepare(self, root, **changes):
        env = os.environ | {
            'HIRSEL_BUCK2_STORE': str(self.store), 'HOME': str(self.scratch),
            'HIRSEL_CACHE_DIR': str(self.cache), 'HIRSEL_CONFIG_EXPORTER': '/unused',
        } | changes
        return subprocess.run([sys.executable, TOOLS[0]], cwd=root, env=env, capture_output=True, text=True)

    def verify(self, result, value):
        self.assertEqual(result.returncode, 0, result.stderr)
        binary = Path(result.stdout.strip())
        self.assertEqual(subprocess.check_output([binary], text=True), value + '\n')
        return binary

    def test_shared_build_reuse_and_invalidation(self):
        first = self.checkout('first')
        second = self.checkout('second')
        self.verify(self.prepare(first), 'old')
        with ThreadPoolExecutor(max_workers=2) as pool:
            runs = [pool.submit(self.prepare, second, NO_BUILD='1') for _ in range(2)]
            for run in runs:
                self.verify(run.result(), 'old')
        (second / SOURCE).write_text('odd')
        self.verify(self.prepare(second), 'odd')
        (second / SCHEMA).write_text('new')
        self.verify(self.prepare(second), 'oddnew')
        self.verify(self.prepare(first, NO_BUILD='1'), 'old')

    def test_warm_cache_requires_seed_and_intact_artifact(self):
        root = self.checkout('warm')
        binary = self.verify(self.prepare(root), 'old')
        for change, reason in [({'HIRSEL_CACHE_DIR': ''}, 'missing development producer cache'),
                               ({'HIRSEL_CACHE_DIR': str(self.scratch / 'absent')}, 'No such file')]:
            refused = self.prepare(root, **change)
            self.assertEqual(refused.returncode, 1)
            self.assertIn(reason, refused.stderr)
            self.assertFalse(refused.stdout)
        binary.unlink()
        binary.write_text('broken')
        binary.chmod(0o755)
        self.assertIn('differs from build receipt', self.prepare(root).stderr)
        binary.unlink()
        self.assertIn('missing executable exporter', self.prepare(root).stderr)

    def test_generator_is_required_and_checked_on_reuse(self):
        root = self.checkout('generator')
        binary = self.verify(self.prepare(root), 'old')
        tool = binary.with_name('schema-generator')
        tool.unlink()
        self.assertIn('missing executable generator', self.prepare(root).stderr)
        tool.write_text('broken')
        tool.chmod(0o755)
        self.assertIn('generator differs from build receipt', self.prepare(root).stderr)

    def test_disabled_store_builds_locally(self):
        self.verify(self.prepare(self.checkout('local'), HIRSEL_BUCK2_STORE='off'), 'old')
        self.assertFalse(self.store.exists())


if __name__ == '__main__':
    unittest.main()
