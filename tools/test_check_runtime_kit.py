"""Exercise the runtime kit closure check on a fixture workspace."""

from pathlib import Path
import tempfile
import unittest

import check_runtime_kit
from test_check_engine_free import crate, locked

HOST = ('[features]\nkernel = ["dep:hirsel-rt-kernel"]\nrecord = ["hirsel-rt-kernel?/record"]\n'
        '[target.\'cfg(unix)\'.dependencies]\n'
        'hirsel-rt-kernel = { path = "../hirsel-rt-kernel", optional = true }\n')
LEAVES = ('hirsel-core-driver', 'hirsel-core-syntax', 'hirsel-core-eval')


def workspace(root, baseline, host=HOST):
    (root / 'Cargo.toml').write_text('[workspace]\nmembers = ["crates/*"]\n')
    for name in check_runtime_kit.ROOTS:
        if name not in check_runtime_kit.RUNTIMES:
            crate(root, name)
    crate(root, 'hirsel-rt-host', host)
    crate(root, 'hirsel-rt-kernel',
          '[features]\nrecord = []\n'
          '[target.\'cfg(unix)\'.dependencies]\nhirsel-data = { path = "../hirsel-data", features = ["readers"] }\n'
          '[build-dependencies]\nhirsel-core-driver = { path = "../hirsel-core-driver" }\n'
          '[dev-dependencies]\nhirsel-core-eval = { path = "../hirsel-core-eval" }\n')
    crate(root, 'hirsel-data', '[features]\nreaders = ["dep:hirsel-core-syntax"]\nscan = ["dep:hirsel-core-eval"]\n'
          '[dependencies]\nhirsel-core-syntax = { path = "../hirsel-core-syntax", optional = true }\n'
          'hirsel-core-eval = { path = "../hirsel-core-eval", optional = true }\n')
    for name in LEAVES:
        crate(root, name)
    others = [name for name in check_runtime_kit.ROOTS if name not in check_runtime_kit.RUNTIMES]
    (root / 'Cargo.lock').write_text(
        'version = 4\n\n' + ''.join(locked(name, '0.1.0', []) for name in [*others, *LEAVES])
        + locked('hirsel-rt-host', '0.1.0', ['hirsel-rt-kernel'])
        + locked('hirsel-rt-kernel', '0.1.0', ['hirsel-data', 'hirsel-core-driver', 'hirsel-core-eval'])
        + locked('hirsel-data', '0.1.0', ['hirsel-core-syntax', 'hirsel-core-eval']))
    (root / 'tools').mkdir()
    (root / check_runtime_kit.BASELINE).write_text(
        '# header\n' + ''.join(f'{crate}\t{dependency}\towner\n' for crate, dependency in baseline))


class RuntimeKit(unittest.TestCase):
    def test_refuses_an_unlisted_edge_a_feature_turns_on_and_ignores_the_rest(self):
        # Ignored: build and dev dependencies, and an optional dependency no enabled feature turns on.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [])
            self.assertEqual(check_runtime_kit.crossings(root), {('hirsel-data', 'hirsel-core-syntax')})
            self.assertFalse(check_runtime_kit.check(root))

    def test_a_runtime_feature_cannot_enable_profiling_even_through_a_weak_feature(self):
        for feature in ('prof', 'hirsel-rt-kernel?/prof'):
            with self.subTest(feature=feature), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                host = HOST.replace('[features]', '[features]\nprof = []')
                host = host.replace('hirsel-rt-kernel?/record', feature)
                workspace(root, [('hirsel-data', 'hirsel-core-syntax')], host)
                self.assertFalse(check_runtime_kit.check(root))

    def test_a_listed_edge_passes_and_a_stale_row_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [('hirsel-data', 'hirsel-core-syntax')])
            self.assertTrue(check_runtime_kit.check(root))
            (root / check_runtime_kit.BASELINE).write_text(
                'hirsel-data\thirsel-core-syntax\towner\nhirsel-rt-host\thirsel-core-eval\towner\n')
            self.assertFalse(check_runtime_kit.check(root))


if __name__ == '__main__':
    unittest.main()
