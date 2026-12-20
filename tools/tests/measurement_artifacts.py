#!/usr/bin/env python3
"""A pinned native kit still runs after the installed compiler and libraries change."""
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / 'core/tools'))
import measurement_artifacts as tool  # noqa: E402

CC = os.environ.get('CC', 'cc')
LIBRARY = 'const char *toolchain(void) { return "toolchain found"; }\n'
PROGRAM = r'''
#include <dlfcn.h>
#include <stdio.h>
int main(void) {
    void *handle = dlopen("libtoolchain.so", RTLD_NOW);
    if (!handle) { fprintf(stderr, "%s\n", dlerror()); return 3; }
    const char *(*toolchain)(void) = (const char *(*)(void))dlsym(handle, "toolchain");
    puts(toolchain());
    puts(VERSION);
    return 0;
}
'''
COMPILER = 'kit/hirsel'
RUNTIME = 'kit/lib/libhirsel_core_rt.a'


class PinnedArtifacts(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(prefix='hirsel-measurement-pins-')
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        lib = self.root / 'kit/lib'
        lib.mkdir(parents=True)
        (self.root / 'kit/toolchain').mkdir()
        (self.root / RUNTIME).write_bytes(b'shipping archive')
        (self.root / 'lib.c').write_text(LIBRARY)
        subprocess.run([CC, '-shared', '-fPIC', self.root / 'lib.c', '-o', lib / 'libtoolchain.so'], check=True)
        (self.root / 'program.c').write_text(PROGRAM)
        self.build('built first')
        self.addCleanup(patch.stopall)
        patch.object(tool, 'ROOT', self.root).start()
        patch.dict(os.environ, {'HIRSEL_BIN': str(self.root / COMPILER)}).start()

    def build(self, version):
        subprocess.run([CC, f'-DVERSION="{version}"', self.root / 'program.c', '-ldl',
                        '-Wl,-rpath,$ORIGIN/lib', '-o', self.root / COMPILER], check=True)

    def tool(self, *argv):
        out = io.StringIO()
        with patch.object(sys, 'argv', ['measurement_artifacts.py', *argv]), contextlib.redirect_stdout(out):
            try:
                code = tool.main()
            except SystemExit as stop:
                code = stop.code
        return code, out.getvalue()

    def test_pinned_compiler_outlives_a_rebuilt_live_path(self):
        code, out = self.tool()
        self.assertEqual(code, 0)
        recorded = json.loads(out)
        live, pinned = self.root / COMPILER, Path(recorded['compiler'])
        self.assertEqual(recorded['compiler_source'], str(live))
        first = hashlib.sha256(live.read_bytes()).hexdigest()
        self.assertEqual(recorded['compiler_sha256'], first)
        self.assertIn(first, pinned.parts)
        self.build('built later')
        self.assertEqual(subprocess.run([str(live)], capture_output=True, text=True).stdout.splitlines()[1], 'built later')
        (self.root / 'kit/lib/libtoolchain.so').unlink()
        (self.root / RUNTIME).write_bytes(b'changed archive')
        ran = subprocess.run([str(pinned)], capture_output=True, text=True, env={'PATH': os.environ['PATH']})
        self.assertEqual((ran.returncode, ran.stdout), (0, 'toolchain found\nbuilt first\n'), ran.stderr)
        identity = self.root / 'identity.json'
        identity.write_text(out)
        self.assertEqual(self.tool('--check', str(pinned), '--identity', str(identity)), (0, f'ok {first} {pinned}\n'))
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.tool('--check', str(live), '--identity', str(identity))[0], 2)
        # The pinned runtime is a shipping identity a harness accepts.
        again = tool.identity(pinned, Path(recorded['runtime']), 'release')
        self.assertEqual(again['runtime_archive_profile'], 'shipping-native')
        self.assertEqual(again['compiler_sha256'], first)

    def test_allocation_counter_requires_distinct_archive(self):
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.tool('--allocation-runtime', str(self.root / RUNTIME))[0], 2)
        archive = self.root / 'kit/lib/libhirsel_core_rt_allocation_count.a'
        archive.write_bytes(b'counting archive')
        code, out = self.tool('--allocation-counter')
        self.assertEqual(code, 0)
        recorded = json.loads(out)
        self.assertEqual(tool.check(recorded['allocation_runtime'], recorded),
                         hashlib.sha256(archive.read_bytes()).hexdigest())

    def test_check_refuses_a_pinned_path_whose_bytes_changed(self):
        code, out = self.tool()
        recorded = json.loads(out)
        identity = self.root / 'identity.json'
        identity.write_text(out)
        runtime = Path(recorded['runtime'])
        runtime.chmod(0o644)
        runtime.write_bytes(b'replaced archive')
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(self.tool('--check', str(runtime), '--identity', str(identity))[0], 2)
        self.assertIn(recorded['runtime_archive_sha256'], err.getvalue())


if __name__ == '__main__':
    unittest.main()
