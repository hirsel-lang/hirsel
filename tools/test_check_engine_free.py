"""Exercise the engine-free worker closure check on a fixture workspace."""

from pathlib import Path
import tempfile
import unittest

import check_engine_free


def crate(root, name, body=''):
    path = root / 'crates' / name / 'Cargo.toml'
    path.parent.mkdir(parents=True)
    path.write_text(f'[package]\nname = "{name}"\nversion = "0.1.0"\n{body}')


def locked(name, version, dependencies, registry=False):
    source = 'source = "registry+https://github.com/rust-lang/crates.io-index"\n' if registry else ''
    rows = ''.join(f' "{dependency}",\n' for dependency in dependencies)
    return f'[[package]]\nname = "{name}"\nversion = "{version}"\n{source}dependencies = [\n{rows}]\n\n'


class EngineFree(unittest.TestCase):
    def test_reports_a_linked_engine_and_ignores_build_and_dev_dependencies(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / 'Cargo.toml').write_text('[workspace]\nmembers = ["crates/*"]\n\n'
                                             '[workspace.dependencies]\nlexer = { version = "2" }\n')
            crate(root, 'hirsel-compiler-worker', '[dependencies]\nhirsel-check = { path = "../hirsel-check" }\n')
            crate(root, 'hirsel-check',
                  '[target.\'cfg(unix)\'.dependencies]\nlexer = { workspace = true }\n'
                  '[build-dependencies]\nhirsel-core-driver = { path = "../hirsel-core-driver" }\n'
                  '[dev-dependencies]\nhirsel-cranelift = { path = "../hirsel-cranelift" }\n')
            crate(root, 'hirsel-core-driver')
            crate(root, 'hirsel-cranelift')
            (root / 'Cargo.lock').write_text(
                'version = 4\n\n'
                + locked('hirsel-compiler-worker', '0.1.0', ['hirsel-check'])
                + locked('hirsel-check', '0.1.0', ['hirsel-core-driver', 'hirsel-cranelift', 'lexer 2.0.0'])
                + locked('hirsel-core-driver', '0.1.0', [])
                + locked('hirsel-cranelift', '0.1.0', [])
                + locked('lexer', '1.0.0', [], registry=True)
                + locked('lexer', '2.0.0', ['regalloc2'], registry=True)
                + locked('regalloc2', '0.13.0', [], registry=True))
            self.assertEqual(check_engine_free.violations(root),
                             ['hirsel-compiler-worker -> hirsel-check -> lexer -> regalloc2'])


if __name__ == '__main__':
    unittest.main()
