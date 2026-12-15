"""Exercise the runtime kit closure check on a fixture workspace."""

from pathlib import Path
import tempfile
import unittest

import check_runtime_kit
from test_check_engine_free import crate, locked

RUNTIME = ('[features]\ncontained = ["dep:hirsel-rt-contained"]\nrecord = ["hirsel-rt-contained?/record"]\n'
           '[target.\'cfg(unix)\'.dependencies]\n'
           'hirsel-rt-contained = { path = "../hirsel-rt-contained", optional = true }\n')
LEAVES = ('hirsel-core-driver', 'hirsel-core-ir', 'hirsel-core-syntax', 'hirsel-core-contained', 'hirsel-core-eval')


def workspace(root, baseline, runtime=RUNTIME):
    (root / 'Cargo.toml').write_text('[workspace]\nmembers = ["crates/*"]\n')
    for name in check_runtime_kit.ROOTS:
        if name not in ('hirsel-rt-kernel', 'hirsel-core-rt'):
            crate(root, name)
    crate(root, 'hirsel-core-rt', runtime)
    crate(root, 'hirsel-rt-kernel',
          '[target.\'cfg(unix)\'.dependencies]\nhirsel-data = { path = "../hirsel-data", features = ["readers"] }\n'
          '[build-dependencies]\nhirsel-core-driver = { path = "../hirsel-core-driver" }\n'
          '[dev-dependencies]\nhirsel-core-ir = { path = "../hirsel-core-ir" }\n')
    crate(root, 'hirsel-data', '[features]\nreaders = ["dep:hirsel-core-syntax"]\nscan = ["dep:hirsel-core-ir"]\n'
          '[dependencies]\nhirsel-core-syntax = { path = "../hirsel-core-syntax", optional = true }\n'
          'hirsel-core-ir = { path = "../hirsel-core-ir", optional = true }\n')
    crate(root, 'hirsel-rt-contained', '[features]\nrecord = []\n[dependencies]\n'
          'hirsel-core-contained = { path = "../hirsel-core-contained" }\n')
    for name in LEAVES:
        crate(root, name)
    others = [name for name in check_runtime_kit.ROOTS if name not in ('hirsel-rt-kernel', 'hirsel-core-rt')]
    (root / 'Cargo.lock').write_text(
        'version = 4\n\n' + ''.join(locked(name, '0.1.0', []) for name in [*others, *LEAVES])
        + locked('hirsel-core-rt', '0.1.0', ['hirsel-rt-contained', 'hirsel-core-eval'])
        + locked('hirsel-rt-kernel', '0.1.0', ['hirsel-data', 'hirsel-core-driver', 'hirsel-core-ir'])
        + locked('hirsel-data', '0.1.0', ['hirsel-core-syntax', 'hirsel-core-ir'])
        + locked('hirsel-rt-contained', '0.1.0', ['hirsel-core-contained']))
    (root / 'tools').mkdir()
    (root / check_runtime_kit.BASELINE).write_text(
        '# header\n' + ''.join(f'{crate}\t{dependency}\towner\n' for crate, dependency in baseline))


class RuntimeKit(unittest.TestCase):
    def test_refuses_an_unlisted_edge_a_feature_turns_on_and_ignores_the_rest(self):
        # Ignored: build and dev dependencies, and an optional dependency no enabled feature turns on.
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [])
            found, _ = check_runtime_kit.crossings(root)
            self.assertEqual(found, {('hirsel-data', 'hirsel-core-syntax')})
            self.assertFalse(check_runtime_kit.check(root))

    def test_recording_cannot_enable_profiling_even_through_a_weak_feature(self):
        for feature in ('prof', 'hirsel-rt-contained?/prof'):
            with self.subTest(feature=feature), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                runtime = RUNTIME.replace('[features]', '[features]\nprof = []')
                runtime = runtime.replace('hirsel-rt-contained?/record', feature)
                workspace(root, [('hirsel-data', 'hirsel-core-syntax')], runtime)
                self.assertFalse(check_runtime_kit.check(root))

    def test_a_listed_edge_passes_and_a_stale_row_fails(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, [('hirsel-data', 'hirsel-core-syntax')])
            self.assertTrue(check_runtime_kit.check(root))
            (root / check_runtime_kit.BASELINE).write_text(
                'hirsel-data\thirsel-core-syntax\towner\nhirsel-core-rt\thirsel-core-eval\towner\n')
            self.assertFalse(check_runtime_kit.check(root))

    def test_the_contained_runtime_stays_out_of_the_base_closure(self):
        listed = [('hirsel-data', 'hirsel-core-syntax')]
        linked = RUNTIME.replace(', optional = true', '')
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            workspace(root, listed, linked)
            found, _ = check_runtime_kit.crossings(root)
            self.assertIn(('hirsel-rt-contained', 'hirsel-core-contained'), found)
            self.assertFalse(check_runtime_kit.check(root))

    def test_contained_adds_exactly_the_contained_runtime(self):
        listed = [('hirsel-data', 'hirsel-core-syntax')]
        more = RUNTIME.replace('"dep:hirsel-rt-contained"]', '"dep:hirsel-rt-contained", "dep:hirsel-core-eval"]') \
            + 'hirsel-core-eval = { path = "../hirsel-core-eval", optional = true }\n'
        without = RUNTIME.replace('contained = ["dep:hirsel-rt-contained"]', 'contained = []')
        for runtime in (more, without):
            with tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                workspace(root, listed, runtime)
                self.assertFalse(check_runtime_kit.check(root))


if __name__ == '__main__':
    unittest.main()
