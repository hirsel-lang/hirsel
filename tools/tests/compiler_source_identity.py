#!/usr/bin/env python3
"""Unit laws for compiler_source.toml inventory and closed-manifest identity production."""

import hashlib
import json
from pathlib import Path
import re
import struct
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'tools/buck2'))

import compiler_source  # noqa: E402
import generated  # noqa: E402


class CompilerSourceLists(unittest.TestCase):
    def test_a_pin_added_to_the_lists_reaches_buck_and_manifest_validation(self):
        """A pin added to compiler_source.toml reaches Buck inputs and is required
        by the closed-manifest identity producer."""
        lists = compiler_source.LISTS
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            path = root / lists
            path.parent.mkdir(parents=True)
            text = (ROOT / lists).read_text()
            path.write_text(text.replace('pins = [', 'pins = [\n    "tools/new.lock",', 1))
            pins, *_ = compiler_source.lists(generated.Reads(root), root)
            self.assertIn('tools/new.lock', pins)
            (root / 'crates/d/src').mkdir(parents=True)
            (root / 'crates/d/src/main.rs').write_text('fn main() {}')
            packages = {'d': {'manifest_path': str(root / 'crates/d/Cargo.toml'), 'dependencies': []}}
            globs, *_ = compiler_source.identity_inputs(
                generated.Reads(root), root, 'd', {'d': {'deps': []}}, packages, {'d'})
            self.assertIn('tools/new.lock', globs)
            manifest = root / 'manifest.json'
            manifest.write_text(json.dumps([['crates/d/src/main.rs', str(root / 'crates/d/src/main.rs')]]))
            with self.assertRaisesRegex(ValueError, 'missing pinned inputs.*tools/new.lock'):
                compiler_source.hash_manifest(manifest, path)

    def test_identity_inputs_drop_python_bytecode_at_any_depth_and_keep_nested_sources(self):
        """Buck lays out what the closed identity producer hashes; a bytecode
        cache or BUCK file inside a crate must change neither."""
        def matches(pattern, path):
            regex = re.escape(pattern).replace(r'\*\*/', '(?:.*/)?').replace(r'/\*\*', '(?:/.*)?')
            return re.fullmatch(regex.replace(r'\*', '[^/]*'), path) is not None

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            lists = root / compiler_source.LISTS
            lists.parent.mkdir(parents=True)
            lists.write_bytes((ROOT / compiler_source.LISTS).read_bytes())
            sources = ['crates/d/src/main.rs', 'crates/a/src/lib.rs', 'crates/a/src/deep/nested/mod.rs',
                       'crates/a/src/deep/nested/gen.py', 'crates/a/src/deep/tests/case.rs',
                       'crates/a/src/deep/fixture.hirsel', 'crates/hirsel-llvm/bridge/tools/gen.py']
            ignored = ['crates/a/tests/law.rs', 'crates/a/src/BUCK',
                       'crates/a/__pycache__/build.cpython-312.pyc',
                       'crates/a/src/deep/nested/__pycache__/gen.cpython-312.pyc',
                       'crates/a/src/deep/nested/gen.pyc', 'crates/a/src/deep/nested/gen.pyo',
                       'crates/hirsel-llvm/bridge/tools/__pycache__/gen.cpython-312.pyc']
            for path in sources + ignored:
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text(path)
            packages = {
                'd': {'manifest_path': str(root / 'crates/d/Cargo.toml'),
                      'dependencies': [{'kind': None, 'path': str(root / 'crates/a')}]},
                'a': {'manifest_path': str(root / 'crates/a/Cargo.toml'), 'dependencies': []},
            }
            nodes = {'d': {'deps': []}, 'a': {'deps': []}}
            globs, exclude, files, groups = compiler_source.identity_inputs(
                generated.Reads(root), root, 'd', nodes, packages, set(packages))
        laid_out = {path for path in sources + ignored
                    if any(matches(g, path) for g in globs) and not any(matches(e, path) for e in exclude)}
        self.assertEqual(laid_out, set(sources))
        self.assertEqual(files, {compiler_source.PRODUCT: '//tools/toolchain-dist:product.hcfg'})
        self.assertEqual(groups, {'crates/a/src': '//crates/a/src:compiler-source'})

    def test_closed_manifest_identity_and_refusals(self):
        """The closed producer hashes exact framed inputs and refuses missing,
        tampered, duplicate, unsorted, ignored or malformed inputs."""
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            lists = root / 'lists.toml'
            lists.write_text(
                'pins = ["Cargo.toml"]\n'
                'extra = []\n'
                'skipped = ["tests"]\n'
                'ignored = ["__pycache__", "*.pyc", "*.pyo"]\n'
            )
            f_cargo = root / 'Cargo.toml'
            f_lib = root / 'crates/a/src/lib.rs'
            f_lib.parent.mkdir(parents=True)
            f_cargo.write_bytes(b'[workspace]\n')
            f_lib.write_bytes(b'pub fn a() {}\n')

            op_dir = root / 'op'
            op_dir.mkdir()
            op_bytes = b'pub struct Wire;\n'
            (op_dir / 'operator_wire.rs').write_bytes(op_bytes)

            common_b = bytes(range(32))
            darwin_b = bytes(range(32, 64))
            bundled_dir = root / 'bundled'
            bundled_dir.mkdir()
            (bundled_dir / 'core_sources.rs').write_text(
                f'const COMMON_DIGEST: [u8; 32] = {list(common_b)};\n'
                f'const DARWIN_DIGESTS: &[(&str, [u8; 32])] = &[\n'
                f'    ("aarch64-apple-darwin", {list(darwin_b)}),\n'
                f'];\n'
            )

            manifest = root / 'manifest.json'
            rows = [['Cargo.toml', str(f_cargo)], ['crates/a/src/lib.rs', str(f_lib)]]
            manifest.write_text(json.dumps(rows))
            checker_out = root / 'checker.digest'
            darwin_out = root / 'darwin.digest'
            compiler_source.write_identity(manifest, lists, op_dir, bundled_dir, checker_out, darwin_out)

            expected_source = hashlib.sha256(b'hirsel.compiler-source.v1')
            for logical, actual in rows:
                lb = logical.encode()
                db = Path(actual).read_bytes()
                expected_source.update(struct.pack('<Q', len(lb)) + lb + struct.pack('<Q', len(db)) + db)
            src_d = expected_source.digest()
            op_d = hashlib.sha256(op_bytes).digest()
            self.assertEqual(checker_out.read_bytes(), hashlib.sha256(b'hirsel.compiler-identity.v1' + src_d + op_d + common_b).digest())
            self.assertEqual(darwin_out.read_bytes(), hashlib.sha256(b'hirsel.compiler-identity.v1' + src_d + op_d + darwin_b).digest())
            self.assertNotEqual(checker_out.read_bytes(), darwin_out.read_bytes())

            before = checker_out.read_bytes()
            f_lib.write_bytes(b'pub fn a() { 1 }\n')
            compiler_source.write_identity(manifest, lists, op_dir, bundled_dir, checker_out, darwin_out)
            self.assertNotEqual(checker_out.read_bytes(), before)

            bad_manifests = [
                ([], 'non-empty'),
                ([['crates/a/src/lib.rs', str(f_lib)], ['Cargo.toml', str(f_cargo)]], 'sorted/unique'),
                ([['Cargo.toml', str(f_cargo)], ['Cargo.toml', str(f_cargo)]], 'sorted/unique'),
                ([['Cargo.toml', str(f_cargo)], ['crates/a/missing.rs', str(root / 'missing.rs')]], 'missing'),
                ([['Cargo.toml', str(f_cargo)], ['crates/a/src/BUCK', str(f_lib)]], 'forbidden'),
                ([['Cargo.toml', str(f_cargo)], ['crates/a/.hidden', str(f_lib)]], 'forbidden'),
                ([['Cargo.toml', str(f_cargo)], ['crates/a/__pycache__/x.pyc', str(f_lib)]], 'forbidden'),
                ([['Cargo.toml', str(f_cargo)], ['crates/../escape.rs', str(f_lib)]], 'forbidden'),
            ]
            for payload, pattern in bad_manifests:
                manifest.write_text(json.dumps(payload))
                with self.assertRaisesRegex(ValueError, pattern):
                    compiler_source.hash_manifest(manifest, lists)

            manifest.write_text(json.dumps(rows))
            (op_dir / 'operator_wire.rs').write_bytes(b'')
            with self.assertRaisesRegex(ValueError, 'empty operator_wire.rs'):
                compiler_source.write_identity(manifest, lists, op_dir, bundled_dir, checker_out, darwin_out)
            (op_dir / 'operator_wire.rs').write_bytes(op_bytes)
            (bundled_dir / 'core_sources.rs').write_text('const COMMON_DIGEST: [u8; 32] = [0];\n')
            with self.assertRaisesRegex(ValueError, 'expected 32 bytes'):
                compiler_source.write_identity(manifest, lists, op_dir, bundled_dir, checker_out, darwin_out)

            evidence = root / 'closure.sha256'
            x86_out = root / 'x86.digest'
            valid_hex = '94ee256bbf0d24877fe89f2c403a75e3ecafa219778817c52bd73eae19f2fce9'
            evidence.write_text(valid_hex)
            compiler_source.write_x86_closure(evidence, x86_out)
            self.assertEqual(x86_out.read_bytes(), bytes.fromhex(valid_hex))
            for bad in ('', valid_hex + '\n', valid_hex[:-1], 'z' * 64):
                evidence.write_text(bad)
                with self.assertRaisesRegex(ValueError, 'malformed foreign x86 closure'):
                    compiler_source.write_x86_closure(evidence, x86_out)


if __name__ == '__main__':
    unittest.main()
