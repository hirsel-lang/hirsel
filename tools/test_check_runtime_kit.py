"""Exercise the runtime kit closure check on a fixture workspace."""

from pathlib import Path
import tempfile
import unittest

import check_runtime_kit
from test_check_engine_free import crate, locked


def workspace(root, baseline):
    (root / 'Cargo.toml').write_text('[workspace]\nmembers = ["crates/*"]\n')
    for name in check_runtime_kit.ROOTS:
        if name != 'hirsel-rt-kernel':
            crate(root, name)
    crate(root, 'hirsel-rt-kernel',
          '[target.\'cfg(unix)\'.dependencies]\nhirsel-data = { path = "../hirsel-data" }\n'
          '[build-dependencies]\nhirsel-core-driver = { path = "../hirsel-core-driver" }\n'
          '[dev-dependencies]\nhirsel-core-ir = { path = "../hirsel-core-ir" }\n')
    crate(root, 'hirsel-data', '[dependencies]\nhirsel-core-syntax = { path = "../hirsel-core-syntax", optional = true }\n'
          'hirsel-core-syntax-free = { path = "../hirsel-core-syntax-free" }\n')
    for name in ('hirsel-core-driver', 'hirsel-core-ir', 'hirsel-core-syntax', 'hirsel-core-syntax-free'):
        crate(root, name)
    rows = ''.join(locked(name, '0.1.0', []) for name in check_runtime_kit.ROOTS if name != 'hirsel-rt-kernel')
    (root / 'Cargo.lock').write_text(
        'version = 4\n\n' + rows
        + locked('hirsel-rt-kernel', '0.1.0', ['hirsel-data', 'hirsel-core-driver', 'hirsel-core-ir'])
        + locked('hirsel-data', '0.1.0', ['hirsel-core-syntax', 'hirsel-core-syntax-free'])
        + ''.join(locked(name, '0.1.0', []) for name in
                  ('hirsel-core-driver', 'hirsel-core-ir', 'hirsel-core-syntax', 'hirsel-core-syntax-free')))
    (root / 'tools').mkdir()
    (root / check_runtime_kit.BASELINE).write_text(
        '# header\n' + ''.join(f'{crate}\t{dependency}\towner\n' for crate, dependency in baseline))


class RuntimeKit(unittest.TestCase):
    def test_refuses_an_unlisted_linked_edge_and_ignores_build_and_dev_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [])
            self.assertEqual(check_runtime_kit.crossings(root), {('hirsel-data', 'hirsel-core-syntax')})
            self.assertFalse(check_runtime_kit.check(root))

    def test_a_listed_edge_passes_and_a_stale_row_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [('hirsel-data', 'hirsel-core-syntax')])
            self.assertTrue(check_runtime_kit.check(root))
            (root / check_runtime_kit.BASELINE).write_text(
                'hirsel-data\thirsel-core-syntax\towner\nhirsel-core-rt\thirsel-core-eval\towner\n')
            self.assertFalse(check_runtime_kit.check(root))


if __name__ == '__main__':
    unittest.main()
