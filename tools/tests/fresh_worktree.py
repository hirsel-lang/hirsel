#!/usr/bin/env python3
"""Bootstrap makes a fresh worktree buildable, and the wrapper restores missing build inputs."""
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parents[2]

sys.path.insert(0, str(REPO))
from tools.lib import hcfg  # noqa: E402

TARGET = '//:hirsel-core-ids'


def git(*arguments, **kwargs):
    return subprocess.run(['git', *arguments], cwd=REPO, check=True, capture_output=True, text=True,
                          **kwargs).stdout.strip()


def snapshot():
    """A commit of this worktree as it is: its index, then every change and
    untracked file not ignored."""
    with tempfile.TemporaryDirectory() as scratch:
        index = Path(scratch) / 'index'
        shutil.copyfile(REPO / git('rev-parse', '--git-path', 'index'), index)
        env = os.environ | {'GIT_INDEX_FILE': str(index)}
        git('add', '-A', '.', env=env)
        tree = git('write-tree', env=env)
    return git('commit-tree', tree, '-p', 'HEAD', '-m', 'fresh worktree snapshot')


class FreshWorktree(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix='hirsel-fresh-')
        self.addCleanup(self.temp.cleanup)
        self.tree = Path(self.temp.name) / 'tree'
        git('worktree', 'add', '-q', '--detach', str(self.tree), snapshot())
        self.addCleanup(git, 'worktree', 'remove', '--force', str(self.tree))
        if not os.environ.get('HIRSEL_BIN'):
            self.addCleanup(self.stop_daemons)

    def buck2(self, *arguments, env=None):
        return subprocess.run([str(self.tree / '.buck2/bin/buck2'), *arguments], cwd=self.tree,
                              capture_output=True, text=True, env=env)

    def stop_daemons(self):
        if (self.tree / '.buck2/bin/buck2').exists():
            self.buck2('kill')
            self.buck2('--isolation-dir', 'buck2-bootstrap', 'kill')

    def script(self, name, *arguments, env=None):
        result = subprocess.run([sys.executable, str(self.tree / 'tools/buck2' / name), *arguments], cwd=self.tree,
                                capture_output=True, text=True, env=env)
        return result

    def must_run(self, name, *arguments, env=None):
        result = self.script(name, *arguments, env=env)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)

    def test_native_projections_are_private_to_each_worktree(self):
        cache = hcfg.default_projection_path(self.tree)
        self.addCleanup(cache.unlink, missing_ok=True)
        self.assertNotEqual(cache, hcfg.default_projection_path(REPO))
        self.assertFalse(cache.is_relative_to(self.tree))
        env = os.environ.copy()
        for key in ('CI', 'HIRSEL_CONFIG_EXPORTER', 'HIRSEL_CONFIG_PROJECTIONS'):
            env.pop(key, None)
        check = """from tools.lib import hcfg
from pathlib import Path
manifest = Path('core/std/hirsel.hcfg')
assert hcfg.projected(manifest)['value']['name'] == 'std'
manifest.write_bytes(manifest.read_bytes() + b'\\n')
assert hcfg.projected(manifest)['value']['name'] == 'std'
"""
        self.assertFalse(cache.exists())
        subprocess.run([sys.executable, '-B', '-c', check], cwd=self.tree, env=env, check=True)
        self.assertTrue(cache.is_file())
        self.assertFalse((self.tree / '.buck2').exists())

    def test_prepare_makes_a_fresh_tree_build_and_the_wrapper_restores_missing_inputs(self):
        if compiler := os.environ.get('HIRSEL_BIN'):
            output = self.tree / 'target/hirsel-runtime-build'
            output.parent.mkdir(exist_ok=True)
            for attempt in ('fresh', 'restore'):
                with self.subTest(attempt=attempt):
                    subprocess.run([Path(compiler).resolve(), 'build', 'compiler/hirsel-runtime-build',
                                    '-o', output.relative_to(self.tree)], cwd=self.tree, check=True)
                    self.assertTrue(os.access(output, os.X_OK))
                    self.assertEqual(subprocess.check_output(['git', 'status', '--porcelain'], cwd=self.tree), b'')
                    output.unlink()
            return
        sys.path.insert(0, str(REPO / 'tools/buck2'))
        import generated

        self.assertFalse(any((self.tree / path).exists() for path in generated.BUILD_INPUTS))
        # A daemon started before prepare.py writes `.buckconfig.local` (a query
        # run first) must not keep a remote-execution client with no engine.
        self.must_run('bootstrap_client.py', '--client-only')
        self.buck2('uquery', TARGET)
        projections = hcfg.default_projection_path(self.tree)
        self.addCleanup(projections.unlink, missing_ok=True)
        self.assertFalse(projections.exists())
        exporter = Path(self.temp.name) / 'exporter'
        started = exporter.with_suffix('.started')
        exporter.write_text('#!/bin/sh\ntouch "$0.started"\nexit 97\n')
        exporter.chmod(0o755)
        env = dict(os.environ, HIRSEL_CONFIG_EXPORTER=str(exporter))
        env.pop('HIRSEL_CONFIG_PROJECTIONS', None)
        self.must_run('prepare.py', env=env)
        self.assertFalse(started.exists())
        self.assertTrue(projections.is_file())
        self.assertTrue(generated.current(self.tree))
        built = self.buck2('build', '--remote-only', '-j4', '--materializations', 'none', TARGET)
        self.assertEqual(built.returncode, 0, built.stderr[-4000:])
        self.assertEqual(subprocess.run(['git', 'status', '--porcelain'], cwd=self.tree, capture_output=True,
                                        text=True, check=True).stdout, '')
        for path in generated.BUILD_INPUTS:
            (self.tree / path).unlink()
        projections.unlink()
        env = os.environ.copy()
        env.pop('CI', None)
        env.pop('HIRSEL_CONFIG_PROJECTIONS', None)
        env.pop('HIRSEL_CONFIG_EXPORTER', None)
        restored = self.buck2('build', '-j4', '--materializations', 'none', TARGET, env=env)
        self.assertEqual(restored.returncode, 0, restored.stderr[-4000:])
        self.assertTrue(generated.current(self.tree))
        self.assertEqual(subprocess.check_output(['git', 'status', '--porcelain'], cwd=self.tree, text=True), '')


if __name__ == '__main__':
    unittest.main()
