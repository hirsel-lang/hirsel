#!/usr/bin/env python3
"""Check that Compute archive bytes do not depend on the checkout path."""
import os
import runpy
from pathlib import Path
import shutil
import tempfile
import sys
import unittest

sys.dont_write_bytecode = True


def llvm_prefix(required_tool):
    if prefix := os.environ.get('LLVM_SYS_231_PREFIX'):
        return Path(prefix).resolve()
    for driver in ('clang', 'clang-23', 'clang-21'):
        if executable := shutil.which(driver):
            tools = Path(executable).resolve().parent
            if all(os.access(tools / name, os.X_OK) for name in ('clang', 'llvm-ar', required_tool)):
                return tools.parent
    raise FileNotFoundError(f'set LLVM_SYS_231_PREFIX to an LLVM installation with clang, llvm-ar and {required_tool}')


class ComputeArchive(unittest.TestCase):
    def test_archive_bytes_survive_relocation(self):
        tools = Path(__file__).resolve().parents[1]
        repo = tools.parent
        llvm = llvm_prefix('ld.lld')
        wasm32 = tools / 'native-toolchain/wasm32'
        kits = []
        with tempfile.TemporaryDirectory() as raw:
            for name in ('a', 'longer-checkout'):
                root = Path(raw) / name
                sources = root / wasm32.relative_to(repo)
                shutil.copytree(wasm32 / 'rt', sources / 'rt')
                for file in ('runtime_archive.py', 'wasm_object.py'):
                    shutil.copyfile(wasm32 / file, sources / file)
                builtins = root / 'llvm/compiler-rt/lib/builtins'
                builtins.mkdir(parents=True)
                producer = runpy.run_path(str(sources / 'runtime_archive.py'))
                for stem in producer['UNITS']:
                    (sources / (stem + '.cpp')).write_text(f'const char *path_{stem}() {{ return __FILE__; }}')
                for stem in producer['BUILTINS']:
                    (builtins / (stem + '.c')).write_text(f'const char *path_{stem}(void) {{ return __FILE__; }}')
                kit = root / 'kit'
                kit.mkdir()
                producer['build'](root / 'llvm', llvm / 'bin', kit)
                kits.append({path.name: path.read_bytes() for path in kit.glob('*.a')})
        self.assertEqual(sorted(kits[0]), ['compute-rt.a'])
        self.assertTrue(kits[0] == kits[1], 'relocated compute archives differ')


if __name__ == '__main__':
    unittest.main()
