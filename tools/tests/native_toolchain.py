#!/usr/bin/env python3
"""Check native archive links and engine measurement inputs."""
from contextlib import redirect_stderr, redirect_stdout
import importlib.util
import io
import json
import os
import runpy
from pathlib import Path
import shutil
import subprocess
import tempfile
import sys
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
NATIVE = Path(__file__).resolve().parents[1] / 'native-toolchain'
sys.path.insert(0, str(NATIVE))
import engine_guard


SPEC = importlib.util.spec_from_file_location('unpack_native', Path(__file__).resolve().parents[1] / 'buck2/native-toolchain/unpack.py')
unpack = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(unpack)


def llvm_prefix(required_tool):
    if prefix := os.environ.get('LLVM_SYS_231_PREFIX'):
        return Path(prefix).resolve()
    prepared = NATIVE.parent / 'buck2/toolchains/llvm-files'
    if prepared.is_dir():
        return prepared.resolve()
    for driver in ('clang', 'clang-23', 'clang-21'):
        if executable := shutil.which(driver):
            tools = Path(executable).resolve().parent
            if all(os.access(tools / name, os.X_OK) for name in ('clang', 'llvm-ar', required_tool)):
                return tools.parent
    raise FileNotFoundError(f'set LLVM_SYS_231_PREFIX to an LLVM installation with clang, llvm-ar and {required_tool}')


class ArchiveLinks(unittest.TestCase):
    def test_absolute_usrmerge_loader_comes_from_the_archive(self):
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw) / 'archive'
            library = root / 'usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2'
            library.parent.mkdir(parents=True)
            library.write_bytes(b'pinned loader')
            loader = root / 'usr/lib64/ld-linux-x86-64.so.2'
            loader.parent.mkdir()
            loader.symlink_to('/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2')
            unpack.normalize_links(root)
            output = Path(raw) / 'output'
            unpack.copy_tree(root / 'usr', output)
            copied = output / 'lib64/ld-linux-x86-64.so.2'
            self.assertFalse(copied.is_symlink())
            self.assertEqual(copied.read_bytes(), b'pinned loader')

    def test_relative_in_archive_link_is_accepted_and_escape_is_rejected(self):
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw) / 'archive'
            root.mkdir()
            (root / 'tool').write_bytes(b'pinned tool')
            (root / 'alias').symlink_to('tool')
            unpack.normalize_links(root)
            self.assertEqual((root / 'alias').read_bytes(), b'pinned tool')
            (root / 'escape').symlink_to('../../outside')
            with self.assertRaisesRegex(ValueError, 'escapes its root'):
                unpack.normalize_links(root)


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


class RuntimeArchiveRole(unittest.TestCase):
    """A program runtime archive may hold no Mach-O initializer; a host tool's archive may."""

    def run_parts(self, role):
        tools = Path(__file__).resolve().parents[1]
        llvm = llvm_prefix('llvm-objcopy')
        environment = {'LD_LIBRARY_PATH': str(llvm / 'lib'), 'PATH': '/usr/bin:/bin'}
        with tempfile.TemporaryDirectory() as raw:
            root = Path(raw)
            (root / 'init.c').write_text('int ready;\n__attribute__((constructor)) static void start(void) { ready = 1; }\n')
            subprocess.run([llvm / 'bin/clang', '--target=arm64-apple-macos13', '-c', 'init.c', '-o', 'init.o'],
                           check=True, cwd=root, env=environment)
            subprocess.run([llvm / 'bin/llvm-ar', 'rcsD', '--format=darwin', 'input.a', 'init.o'],
                           check=True, cwd=root, env=environment)
            return subprocess.run([sys.executable, tools / 'buck2/runtime_parts.py', '--llvm', llvm,
                                   '--archive', root / 'input.a', '--output', root / 'out.a', '--role', role],
                                  capture_output=True, text=True, env=environment)

    def test_program_archive_with_a_macho_initializer_is_refused(self):
        result = self.run_parts('program')
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('init.o: __DATA,__mod_init_func', result.stderr)

    def test_host_archive_with_a_macho_initializer_passes(self):
        result = self.run_parts('host')
        self.assertEqual(result.returncode, 0, result.stderr)


TRAINING = ['arena', *(f'{name}-{variant}' for name in
             ('bfs', 'generics', 'lru', 'files', 'json', 'pipeline', 'request-scratch', 'rope', 'versions')
             for variant in ('idiomatic', 'matched')), 'layout-documents']
HELD_OUT = ['layout-graph', 'layout-json', 'm2b-table', 'm2b-dispatch_cross_package']


def measurements(training, held_out, *, stock=100):
    def row(warm):
        return dict(warm=warm, cold=2 * stock, text='a' * 64)
    return {
        'stock': {t: row(stock) for t in TRAINING + HELD_OUT},
        'candidate': {t: row(training if t in TRAINING else held_out) for t in TRAINING + HELD_OUT},
    }


class EngineMeasurement(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def guard(self, sides, previous=0.98):
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            status = engine_guard.report_guard(sides, TRAINING, HELD_OUT, self.root, previous)
        report = json.loads((self.root / 'guard.json').read_text())
        self.assertEqual(report['programs'], sides)
        self.assertEqual(report['cold'], 1.0)
        self.assertEqual(bool(status), bool(report['failures']))
        return status, report, stdout.getvalue(), stderr.getvalue()

    def test_warm_guard_uses_measured_band_for_both_baselines(self):
        cases = [
            (420, False, 'inconclusive', 'inconclusive', 0),
            (440, False, 'inconclusive', 'worse', 1),
            (460, False, 'worse', 'worse', 1),
            (340, False, 'better', 'better', 0),
            (420, True, 'inconclusive', 'inconclusive', 1),
        ]
        for warm, changed, stock_verdict, pin_verdict, expected in cases:
            with self.subTest(warm=warm, changed=changed):
                sides = measurements(warm, warm, stock=400)
                for programs in sides.values():
                    for row in programs.values():
                        row['warm_repeat'] = row['warm'] * 21 // 20
                if changed:
                    sides['candidate']['arena']['text'] = 'b' * 64
                status, report, stdout, _ = self.guard(sides)
                self.assertEqual(status, expected)
                comparisons = report['warm_comparisons']
                self.assertEqual(comparisons['stock']['verdict'], stock_verdict)
                self.assertEqual(comparisons['previous pin']['verdict'], pin_verdict)
                self.assertAlmostEqual(comparisons['stock']['upper'], 1.1025)
                self.assertAlmostEqual(comparisons['previous pin']['upper'], 1.08045)
                self.assertIn(f'{stock_verdict} (band [', stdout)

    def test_held_out_band_uses_only_its_own_repeats(self):
        for noisy, expected in ((TRAINING, 1), (HELD_OUT, 0)):
            with self.subTest(noisy=noisy[0]):
                sides = measurements(50, 110)
                for side, programs in sides.items():
                    for tag, row in programs.items():
                        row['warm_repeat'] = row['warm']
                        if tag in noisy:
                            row['warm_repeat'] = 105 if side == 'stock' else row['warm'] * 10 // 11
                status, report, _, stderr = self.guard(sides, previous=None)
                self.assertEqual(status, expected)
                self.assertEqual(list(report['warm_comparisons']), ['stock'])
                self.assertAlmostEqual(report['held_out']['stock']['upper'], 1.155 if noisy == HELD_OUT else 1)
                self.assertEqual('held-out warm vs stock' in stderr, bool(expected))

    def test_repeated_measurements_require_every_repeat(self):
        for side in ('stock', 'candidate'):
            for tag in ('arena', 'layout-json'):
                sides = measurements(50, 90)
                for programs in sides.values():
                    for row in programs.values():
                        row['warm_repeat'] = row['warm']
                del sides[side][tag]['warm_repeat']
                with self.assertRaisesRegex(ValueError, f'{side} {tag}: invalid warm_repeat'):
                    self.guard(sides)

    def test_modern_guard_refuses_a_regression_hidden_by_training(self):
        import engine_llvm
        rows = measurements(56, 130)
        for programs in rows.values():
            for row in programs.values():
                row['warm_repeat'] = row['warm']
        identity = self.root / 'identity.json'
        identity.write_text(json.dumps(dict(compiler='compiler', runtime='runtime')))
        argv = ['engine_llvm.py', 'guard', 'stock', 'candidate', str(self.root / 'out'),
                '--artifacts', str(identity), '--previous-warm', '0.6458']
        cpu = min(os.sched_getaffinity(0))
        with (patch.dict(os.environ, HIRSEL_MEASURE_CPU=str(cpu)), patch.object(sys, 'argv', argv),
              patch.object(engine_llvm, 'training', return_value=[(t, []) for t in TRAINING]),
              patch.object(engine_llvm, 'held_out', return_value=[(t, []) for t in HELD_OUT]),
              patch.object(engine_llvm, 'shadow', return_value=Path('shadow')),
              patch.object(engine_llvm, 'measure', side_effect=[rows['stock'], rows['candidate']]) as measure,
              redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO())):
            self.assertEqual(engine_llvm.main(), 1)
        self.assertEqual(measure.call_args.kwargs, dict(cpu=cpu, resident_limit=False))
        report = json.loads((self.root / 'out/guard.json').read_text())
        self.assertEqual(len(report['failures']), 1)
        self.assertIn('held-out warm vs stock', report['failures'][0])

    def test_refuses_a_missing_or_unavailable_measurement_cpu(self):
        script = NATIVE / 'engine_llvm.py'
        env = os.environ.copy()
        env.pop('HIRSEL_MEASURE_CPU', None)
        root = self.root
        for choice in ({}, {'HIRSEL_MEASURE_CPU': '9999'}):
            with self.subTest(choice=choice):
                run = subprocess.run(
                    [sys.executable, script, 'guard', root / 'stock', root / 'candidate',
                     root / 'out', '--artifacts', root / 'artifacts.json'],
                    env=env | choice, capture_output=True, text=True,
                )
                self.assertNotEqual(run.returncode, 0)
                self.assertIn('HIRSEL_MEASURE_CPU', run.stderr)


class EngineQualification(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.out = self.root / 'engine'
        self.out.mkdir()
        (self.out / 'libLLVM.so.23.1').write_bytes(b'engine')
        script = self.root / 'source/tools/native-toolchain/engine_llvm.py'
        script.parent.mkdir(parents=True)
        script.write_text(f'''
import json
import os
from pathlib import Path

def training(out):
    return [(t, []) for t in {TRAINING!r}]

def held_out(out):
    return [(t, []) for t in {HELD_OUT!r}]

def shadow(library, compiler, out):
    assert compiler == Path('pinned-compiler')
    assert library == (out.parents[2] if out.parent.name == 'candidate' else
                       out.parents[2] / 'reference/usr/lib' / (os.environ['FIXTURE_ARCH'] + '-linux-gnu'))
    return out.parent.name

def measure(exe, runtime, jobs, out):
    assert [t for t, _ in jobs] == {TRAINING + HELD_OUT!r}
    assert exe == out.name
    return json.loads(runtime.read_text())[exe]
''')
        self.rows = self.root / 'rows.json'
        self.artifacts = self.root / 'artifacts.json'
        self.artifacts.write_text(json.dumps(dict(compiler='pinned-compiler', runtime=str(self.rows))))
        self.shell = self.root / 'dependencies'
        self.shell.write_text('''
uname() { echo "$FIXTURE_ARCH"; }
gcc() { echo /fixture/libgcc.a; }
git() { [[ "$*" == "-C $HIRSEL_LLVM_PROFILE_SOURCE rev-parse HEAD" ]] && echo "$FIXTURE_HEAD"; }
readelf() { printf '  Machine: AArch64\\n1: 0 0 FUNC LOCAL DEFAULT 1 __CortexA53843419_ab\\n'; }
curl() { touch "$4"; }
stat() {
  if [[ "$3" == *.deb ]]; then echo "$size"; else command stat "$@"; fi
}
sha256sum() {
  if [[ "$1" == -c ]]; then cat >/dev/null; else command sha256sum "$@"; fi
}
dpkg-deb() { mkdir -p "$3/usr/lib/$FIXTURE_ARCH-linux-gnu"; }
systemd-run() {
  [[ "${*:1:7}" == "--quiet --user --scope -p MemoryMax=2G -p MemorySwapMax=0" ]] || exit 2
  shift 7
  "$@"
}
''')

    def launch(self, rows, arch='x86_64', head=engine_guard.SINGLE_SAMPLE_SOURCE):
        self.rows.write_text(json.dumps(rows))
        env = dict(os.environ, BASH_ENV=str(self.shell), FIXTURE_ARCH=arch, FIXTURE_HEAD=head,
                   HIRSEL_LLVM_PROFILE_SOURCE=str(self.root / 'source'), CC='true', CXX='true')
        return subprocess.run(['bash', NATIVE / 'build-libllvm', self.out, self.artifacts, 'guard'],
                              env=env, capture_output=True, text=True)

    def test_held_out_regression_alone_withholds_the_engine_record(self):
        for arch in ('x86_64', 'aarch64'):
            with self.subTest(arch=arch):
                result = self.launch(measurements(56, 130), arch)
                self.assertNotEqual(result.returncode, 0)
                self.assertNotRegex(result.stdout, r'(?m)^engine_llvm(?:_aarch64)? [0-9a-f]{64} ')
                self.assertIn('FAIL held-out warm vs stock', result.stderr)
                report = json.loads((self.out / 'guard/guard.json').read_text())
                self.assertEqual(len(report['failures']), 1)
                self.assertAlmostEqual(report['warm'], 0.6443877)
                self.assertAlmostEqual(report['training']['warm'], 0.56)
                self.assertAlmostEqual(report['held_out']['warm'], 1.30)
                self.assertEqual(report['held_out']['stock']['upper'], 1)
                self.assertEqual(report['held_out']['tags'], HELD_OUT)
                self.assertEqual(report['training']['tags'], TRAINING)
                self.assertEqual(report['warm_comparisons']['previous pin']['verdict'], 'better')

    def test_pooled_pin_is_host_specific_and_does_not_apply_to_held_out(self):
        for arch, limit in (('x86_64', 0.6458), ('aarch64', 0.6591)):
            with self.subTest(arch=arch):
                passed = self.launch(measurements(55, 100), arch)
                self.assertEqual(passed.returncode, 0, passed.stderr)
                suffix = '_aarch64' if arch == 'aarch64' else ''
                self.assertTrue(passed.stdout.splitlines()[-1].startswith(f'engine_llvm{suffix} '))
                report = json.loads((self.out / 'guard/guard.json').read_text())
                self.assertEqual(report['warm_comparisons']['previous pin']['upper'], limit)
                self.assertEqual(report['held_out']['warm'], 1)
                self.assertEqual(report['failures'], [])
                result = self.launch(measurements(65, 65), arch)
                self.assertEqual(result.returncode, int(arch == 'x86_64'), result.stderr)
                self.assertEqual('FAIL warm vs previous pin' in result.stderr, arch == 'x86_64')

    def test_refuses_stock_tie_and_changed_text(self):
        tie = self.launch(measurements(100, 100))
        self.assertNotEqual(tie.returncode, 0)
        self.assertIn('strictly below stock', tie.stderr)
        rows = measurements(50, 60)
        rows['candidate']['layout-json']['text'] = 'b' * 64
        result = self.launch(rows)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('FAIL .text differs on layout-json', result.stderr)

    def test_refuses_wrong_source_missing_program_and_invalid_measurements(self):
        result = self.launch(measurements(50, 60), head='0' * 40)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('HIRSEL_LLVM_PROFILE_SOURCE must be at', result.stderr)
        rows = measurements(50, 60)
        for programs in rows.values():
            del programs['layout-graph']
        result = self.launch(rows)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('do not match selected programs', result.stderr)
        for field, value, reason in [('text', '', 'invalid .text digest'), ('warm', 0, 'invalid warm'),
                                     ('cold', True, 'invalid cold'), ('warm_repeat', 150, 'unexpected repeat')]:
            with self.subTest(field=field):
                rows = measurements(50, 60)
                rows['candidate']['arena'][field] = value
                result = self.launch(rows)
                self.assertNotEqual(result.returncode, 0)
                self.assertIn(reason, result.stderr)
                self.assertFalse((self.out / 'guard/guard.json').exists())


if __name__ == '__main__':
    unittest.main()
