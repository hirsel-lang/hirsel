#!/usr/bin/env python3
"""The installed Buck entry point refreshes stale inventories before invoking the pinned Buck client."""
import fcntl
import hashlib
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest.mock import patch

SCRIPTS = Path(__file__).resolve().parents[1] / 'buck2'
sys.path.insert(0, str(SCRIPTS))
import bootstrap_client as bootstrap
import generated
from llvm_projection_fixture import install as setUpModule


class ClientCheckout(unittest.TestCase):
    # The fake client records exactly when Buck itself was reached.
    BINARY = '#!/bin/sh\nprintf "%s\\n" "$@" > "$(dirname "$0")/called"\nexit 17\n'

    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        scripts = self.root / 'tools/buck2'
        scripts.mkdir(parents=True)
        for name in ('client.py', 'generated.py', 'bootstrap_llvm.py', 'bootstrap_store.py',
                     'llvm-cxx-headers-lock.json'):
            if (SCRIPTS / name).exists():
                shutil.copy(SCRIPTS / name, scripts / name)
        cycle = scripts.parent / 'compiler_cycle'
        cycle.mkdir()
        for name in ('__init__.py', 'cache.py', 'errors.py'):
            shutil.copy(SCRIPTS.parent / 'compiler_cycle' / name, cycle / name)
        self.object_bytes = b'pinned external object'
        digest = hashlib.sha256(self.object_bytes).hexdigest()
        self.staged = scripts / 'toolchains/baseline-fma.o'
        self.staged.parent.mkdir()
        self.staged.with_suffix('.sha256').write_text(digest + '\n')
        cache = self.root / 'cache'
        self.cached = cache / 'baseline-fma' / digest / self.staged.name
        cache_env = patch.dict(os.environ, HIRSEL_CACHE_DIR=str(cache))
        cache_env.start()
        self.addCleanup(cache_env.stop)
        lib = scripts.parent / 'lib'
        lib.mkdir()
        for name in ('__init__.py', 'atomic.py', 'hashutil.py', 'hcfg.py'):
            shutil.copy(SCRIPTS.parent / 'lib' / name, lib / name)
        dist = scripts.parent / 'toolchain-dist'
        dist.mkdir()
        for name in ('product.py', 'hcfg.py', 'product.hcfg'):
            shutil.copy(SCRIPTS.parent / 'toolchain-dist' / name, dist / name)
        binary = self.BINARY
        state = self.root / '.buck2'
        (state / 'bin').mkdir(parents=True)
        pin = {'executable_sha256': hashlib.sha256(binary.encode()).hexdigest()}
        (scripts / 'pins.json').write_text(json.dumps({'buck2': pin, 'buck2-aarch64': pin}))
        # A release left by an earlier pin, which bootstrap removes.
        for name in ('buck2', f"buck2-{pin['executable_sha256']}", 'buck2-real'):
            file = state / 'bin' / name
            file.write_text(binary)
            file.chmod(0o755)
        with patch.object(bootstrap, 'ROOT', self.root), patch.object(bootstrap, 'PIN', pin):
            bootstrap.prepare_client(state, -1)
        self.client = state / 'bin/buck2'
        self.called = state / 'bin/called'
        (self.root / 'source').mkdir()
        (self.root / 'source/a.rs').write_text('original')
        for part in generated.PARTS:
            reads = generated.Reads(self.root)
            reads.text(self.root / 'source/a.rs')
            reads.glob(self.root / 'source', '*.rs')
            for output in generated.PARTS[part]:
                file = self.root / output
                file.parent.mkdir(parents=True, exist_ok=True)
                file.write_text(output)
            generated.record(self.root, part, reads)
        # A minimal prepared LLVM tree, using the production receipt check.
        sys.path.insert(0, str(SCRIPTS))
        import bootstrap_llvm
        self.llvm = scripts / 'toolchains/llvm-files'
        self.receipt = self.llvm / bootstrap_llvm.RECEIPT
        self.required_paths = []
        for output, wanted in bootstrap_llvm.trees(bootstrap_llvm.DEFAULT_OUTPUT):
            tree = self.llvm.parent / output.name
            paths = bootstrap_llvm.required(wanted['target'])
            self.required_paths.append(tree / paths[0])
            for name in paths:
                file = tree / name
                file.parent.mkdir(parents=True, exist_ok=True)
                file.touch()
            (tree / bootstrap_llvm.RECEIPT).write_text(json.dumps(wanted))
        # identity() reads this lock relative to the copied checkout.
        lock = self.root / 'tools/native-toolchain/llvm-23.lock'
        lock.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy(bootstrap_llvm.NATIVE_LOCK, lock.parent)
        shutil.copy(bootstrap_llvm.LOCK, lock)
        shutil.copy(bootstrap_llvm.LOCK.with_name('llvm_lock.py'), lock.parent)

    def run_client(self, *args):
        return subprocess.run([str(self.client), *args], cwd=self.root, capture_output=True, text=True)


class BuckClient(ClientCheckout):
    @unittest.skipUnless(sys.platform == 'linux' and os.uname().machine == 'x86_64', 'Linux Direct shell')
    def test_sdk_recovery_stages_a_missing_shell_before_invoking_buck(self):
        generated.write(self.root / 'tools/self-hosting/prepared_cli.hirsel', 'source')
        install = self.root / 'tools/buck2/toolchains/hirsel-native'
        generated.write(install / 'hirsel', 'bootstrap')
        generated.write(install / 'toolchain/shell', 'development')
        generated.write(install / 'record.json', '{"tasks_shell_digest": null}')
        generated.write(self.root / 'tools/buck2/prepare.py',
                        'def stage_sim(state, *, buck, offline):\n'
                        '    assert buck.parent == state / "bin" and buck.name.startswith("buck2-")\n'
                        '    raise ValueError("shell build refused")\n')
        for args in (['test', 'root//:core-sdk-recovery'], ['build', '//:core-sdk-recovery[inputs]']):
            result = self.run_client(*args)
            self.assertIn('shell build refused', result.stderr)
            self.assertFalse(self.called.exists())
        other = self.run_client('test', '//:target', '--', '//:core-sdk-recovery')
        self.assertEqual(other.returncode, 17, other.stderr)
        generated.write(install / 'record.json', json.dumps({'tasks_shell_digest': '1' * 64}))
        pinned = self.run_client('test', '//:core-sdk-recovery')
        self.assertEqual(pinned.returncode, 17, pinned.stderr)
        self.assertEqual(self.called.read_text().splitlines(), ['test', '//:core-sdk-recovery'])

    def test_native_fma_is_staged_only_from_the_pinned_bytes(self):
        self.cached.parent.mkdir(parents=True)
        self.cached.write_bytes(self.object_bytes + b'!')
        self.cached.chmod(0o444)
        refused = self.run_client('build', 'toolchains//:baseline-fma')
        self.assertIn('differs from the verified pin', refused.stderr)
        self.assertFalse(self.called.exists())
        self.assertFalse(self.staged.exists())
        self.cached.unlink()
        self.cached.write_bytes(self.object_bytes)
        self.cached.chmod(0o444)
        result = self.run_client('test', '//:target')
        self.assertEqual(result.returncode, 17, result.stderr)
        self.assertEqual(self.staged.read_bytes(), self.object_bytes)
        self.assertFalse(self.staged.samefile(self.cached))
        self.called.unlink()
        self.cached.unlink()
        refused = self.run_client('build', 'toolchains//:baseline-fma')
        self.assertIn('missing, writable or symlinked', refused.stderr)
        self.assertFalse(self.called.exists())

    def test_diag_catalogue_refuses_bogus_stale_and_symlinked_data(self):
        (self.root / 'compiler/hirsel-core-diag').mkdir(parents=True)
        (self.root / 'docs/spec').mkdir(parents=True)
        (self.root / 'docs/spec/example.md').write_text('### TEST-1: Example\n\nStatement.\n')
        (self.root / 'core/front/cases').mkdir(parents=True)
        (self.root / 'core/front/cases/example.hirsel').write_text('// expect: refuse TEST-1 at 1:1\n')
        staged = self.root / 'tools/buck2/toolchains/core-diag-catalogue.dat'

        from tools.compiler_cycle import cache as cc_cache
        inputs_hex = cc_cache.diag_inputs_fingerprint(self.root)

        staged.write_bytes(b'bogus\n')
        refused = self.run_client('build', '//:compiler-source-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('malformed diagnostic catalogue', refused.stderr)
        self.assertFalse(self.called.exists())

        rules = '1\n6\nTEST-1\n7\nExample\n20\ndocs/spec/example.md\n14\ntest-1-example\n10\nStatement.\n0\n'
        examples = '0\n0\n'
        stale_hex = '0' * 64
        staged.write_text(f'hirsel-diag-v1\ninputs {stale_hex}\n{len(rules)}\n{rules}\n{len(examples)}\n{examples}\n')
        refused = self.run_client('build', '//:compiler-source-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('stale diagnostic catalogue', refused.stderr)
        self.assertFalse(self.called.exists())

        staged.unlink()
        other = self.root / 'elsewhere.dat'
        other.write_text(f'hirsel-diag-v1\ninputs {inputs_hex}\n{len(rules)}\n{rules}\n{len(examples)}\n{examples}\n')
        staged.symlink_to(other)
        refused = self.run_client('build', '//:compiler-source-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('symlinked diagnostic catalogue', refused.stderr)
        self.assertFalse(self.called.exists())

        staged.unlink()
        staged.write_bytes(other.read_bytes())
        staged.chmod(0o444)
        ok = self.run_client('build', '//:compiler-source-laws')
        self.assertEqual(ok.returncode, 17, ok.stderr)
        self.assertTrue(self.called.exists())

    def test_source_tools_refuse_bogus_stale_and_symlinked_files(self):
        (self.root / 'compiler/hirsel-read-source').mkdir(parents=True)
        (self.root / 'compiler/hirsel-read-source/main.hirsel').write_text('pub fn main() {}\n')
        (self.root / 'compiler/hirsel-pin-source').mkdir(parents=True)
        (self.root / 'compiler/hirsel-pin-source/main.hirsel').write_text('pub fn main() {}\n')
        (self.root / 'tools/tests/fixtures/package-codec').mkdir(parents=True)
        (self.root / 'tools/tests/fixtures/package-codec/main.hirsel').write_text('pub fn main() {}\n')
        (self.root / 'tools/tests/fixtures/command-laws').mkdir(parents=True)
        (self.root / 'tools/tests/fixtures/command-laws/main.hirsel').write_text('pub fn main() {}\n')
        (self.root / 'core/std').mkdir(parents=True)
        (self.root / 'core/std/sha256.hirsel').write_text('pub fn hash() {}\n')

        from tools.compiler_cycle import cache as cc_cache
        reader_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'hirsel-read-source')
        binder_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'hirsel-pin-source')
        plans_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'hirsel-plans')
        packed_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'hirsel-packed-place')
        codec_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'package-codec-law')
        cmd_laws_in = cc_cache.source_tool_inputs_fingerprint(self.root, 'command-laws-law')

        # Absent is allowed when the development producer is not installed (Buck refuses only if built).
        ok = self.run_client('build', '//:unrelated')
        self.assertEqual(ok.returncode, 17, ok.stderr)
        self.called.unlink()

        elf = b'\x7fELF\x02\x01\x01' + b'\x00' * 11 + b'\x3e\x00' + b'\x00' * 44
        elf_hex = hashlib.sha256(elf).hexdigest()
        tc = self.root / 'tools/buck2/toolchains'

        def write_pair(name, data, inputs_hex, *, receipt_override=None):
            bpath = tc / name
            rpath = tc / f'{name}.sha256'
            for p in (bpath, rpath):
                if p.exists() or p.is_symlink():
                    p.unlink()
            bpath.write_bytes(data)
            bpath.chmod(0o555)
            rpath.write_bytes(
                receipt_override
                if receipt_override is not None
                else f'hirsel-source-tool-v1\nbinary {hashlib.sha256(data).hexdigest()}\ninputs {inputs_hex}\n'.encode()
            )
            rpath.chmod(0o444)

        # Half-staged (only reader, missing binder) is refused.
        write_pair('hirsel-read-source', elf, reader_in)
        refused = self.run_client('build', '//:hirsel-read-source')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('missing hirsel-pin-source artifact', refused.stderr)
        self.assertFalse(self.called.exists())

        # Half-staged (missing hirsel-packed-place) is refused.
        write_pair('hirsel-pin-source', elf, binder_in)
        write_pair('hirsel-plans', elf, plans_in)
        refused = self.run_client('build', '//:hirsel-packed-place')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('missing hirsel-packed-place artifact', refused.stderr)
        self.assertFalse(self.called.exists())

        # Half-staged (missing package-codec-law) is refused.
        write_pair('hirsel-packed-place', elf, packed_in)
        refused = self.run_client('build', '//:core-package-codec')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('missing package-codec-law artifact', refused.stderr)
        self.assertFalse(self.called.exists())

        # Half-staged (missing command-laws-law) is refused.
        write_pair('package-codec-law', elf, codec_in)
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('missing command-laws-law artifact', refused.stderr)
        self.assertFalse(self.called.exists())

        # Bogus receipt is refused.
        write_pair('command-laws-law', elf, cmd_laws_in, receipt_override=b'bogus\n')
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('malformed source tool receipt', refused.stderr)
        self.assertFalse(self.called.exists())

        # Stale inputs digest is refused.
        write_pair('command-laws-law', elf, '0' * 64)
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('stale source tool receipt', refused.stderr)
        self.assertFalse(self.called.exists())

        # Mismatched binary digest is refused.
        write_pair('command-laws-law', elf, cmd_laws_in)
        (tc / 'command-laws-law').chmod(0o644)
        (tc / 'command-laws-law').write_bytes(elf + b'!')
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('differs from receipt', refused.stderr)
        self.assertFalse(self.called.exists())

        # Non-ELF binary with matching digest is refused.
        write_pair('command-laws-law', b'#!/bin/sh\n' + b'0' * 64, cmd_laws_in)
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('expected an x86-64 ELF executable', refused.stderr)
        self.assertFalse(self.called.exists())

        # Symlinked binary is refused.
        other = self.root / 'elsewhere-command-laws'
        other.write_bytes(elf)
        write_pair('command-laws-law', elf, cmd_laws_in)
        (tc / 'command-laws-law').unlink()
        (tc / 'command-laws-law').symlink_to(other)
        refused = self.run_client('build', '//:core-command-laws')
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('symlinked command-laws-law artifact', refused.stderr)
        self.assertFalse(self.called.exists())

        # Valid quadruple passes through to Buck.
        write_pair('command-laws-law', elf, cmd_laws_in)
        self.assertEqual(hashlib.sha256((tc / 'hirsel-read-source').read_bytes()).hexdigest(), elf_hex)
        ok = self.run_client('build', '//:core-command-laws')
        self.assertEqual(ok.returncode, 17, ok.stderr)
        self.assertTrue(self.called.exists())

    def test_stale_graph_must_be_repaired_before_buck(self):
        script = self.root / 'tools/buck2/sync.py'
        (self.root / 'source/b.rs').touch()
        with patch.dict(os.environ, CI='1'):
            refused = self.run_client('build', '//:target')
        self.assertIn('generated inputs are stale', refused.stderr)
        self.assertFalse(self.called.exists())
        with patch.dict(os.environ, CI=''):
            script.write_text('raise SystemExit("dependency policy failed")')
            failed = self.run_client('test', '//:target')
            self.assertNotEqual(failed.returncode, 0)
            self.assertIn('dependency policy failed', failed.stderr)
            self.assertFalse(self.called.exists())
            script.write_text('')
            unchanged = self.run_client('test', '//:target')
            self.assertNotEqual(unchanged.returncode, 0)
            self.assertFalse(self.called.exists())
            script.write_text("""from pathlib import Path
import generated
root = Path.cwd()
for part in generated.PARTS:
    reads = generated.Reads(root)
    reads.glob(root / 'source', '*.rs')
    generated.record(root, part, reads)
""")
            args = ['--isolation-dir', 'test', 'build', '//:new-target']
            result = self.run_client(*args)
            self.assertEqual(result.returncode, 17, result.stderr)
            self.assertEqual(self.called.read_text().splitlines(), args)
            self.assertTrue(generated.current(self.root))

    def test_fresh_build_and_test_preserve_arguments_without_regeneration(self):
        before = (self.root / generated.STAMP).read_bytes()
        for command in ('build', 'test'):
            args = ['--isolation-dir=build', command, '//:target', '--', 'argument with spaces']
            result = self.run_client(*args)
            self.assertEqual(result.returncode, 17, result.stderr)
            self.assertEqual(self.called.read_text().splitlines(), args)
            self.assertEqual((self.root / generated.STAMP).read_bytes(), before)

    def test_toolchain_build_injects_git_head_commit_unless_overridden(self):
        sha = 'a1b2c3d4' * 5
        (self.root / '.git/refs/heads').mkdir(parents=True)
        (self.root / '.git/HEAD').write_text('ref: refs/heads/main\n', encoding='utf-8')
        (self.root / '.git/refs/heads/main').write_text(f'{sha}\n', encoding='utf-8')

        result = self.run_client('build', '//:hirsel-toolchain')
        self.assertEqual(result.returncode, 17, result.stderr)
        self.assertEqual(
            self.called.read_text().splitlines(),
            ['build', '-c', f'hirsel.commit={sha}', '//:hirsel-toolchain'],
        )

        explicit = ['build', '-c', 'hirsel.commit=' + '0' * 40, '//:hirsel-toolchain']
        result = self.run_client(*explicit)
        self.assertEqual(result.returncode, 17, result.stderr)
        self.assertEqual(self.called.read_text().splitlines(), explicit)

        # Non-toolchain builds and tests keep the exact original arguments.
        for args in (['build', '//:target'], ['test', '//:hirsel-toolchain']):
            result = self.run_client(*args)
            self.assertEqual(result.returncode, 17, result.stderr)
            self.assertEqual(self.called.read_text().splitlines(), args)

    def test_maintenance_commands_skip_checks_even_when_an_argument_is_build(self):
        (self.root / generated.STAMP).unlink()
        for command in ('kill', 'status', 'log'):
            result = self.run_client('--isolation-dir', 'test', command, 'build')
            self.assertEqual(result.returncode, 17, result.stderr)

    def test_a_changed_pin_refuses_the_installed_release(self):
        # An older release with the stale sweep must not run under a config made for the new pin.
        self.assertFalse((self.root / '.buck2/bin/buck2-real').exists())
        stale = {'executable_sha256': 'f' * 64}
        (self.root / 'tools/buck2/pins.json').write_text(json.dumps({'buck2': stale, 'buck2-aarch64': stale}))
        for command in ('build', 'kill'):
            result = self.run_client(command, '//:target')
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn('python3 tools/buck2/prepare.py', result.stderr)
            self.assertFalse(self.called.exists())

    def test_a_runtime_the_executor_no_longer_runs_is_reprepared_before_buck(self):
        """A warm checkout reused across a Kiln executor upgrade asks workers for the old runtime and
        matches none; the guard re-prepares it, unless a preparation holding the lock is running."""
        manifest = self.root / 'manifest.env'
        manifest.write_text('# the installed executor\nRUNTIME_FINGERPRINT=kiln-runtime-new\n')
        local = self.root / '.buckconfig.local'
        prepared = self.root / 'prepared'
        # prepare.py reruns the hook, which writes the installed runtime.
        (self.root / 'tools/buck2/prepare.py').write_text(
            'from pathlib import Path\n'
            f'Path({str(prepared)!r}).touch()\n'
            f'Path({str(local)!r}).write_text("[hirsel]\\nremote_properties = kiln_executor_runtime=kiln-runtime-new\\n")\n')
        env = dict(os.environ, KILN_EXECUTOR_MANIFEST=str(manifest))
        for configured, held, reprepared in (('kiln-runtime-new', False, False), ('kiln-runtime-old', True, False),
                                             ('kiln-runtime-old', False, True)):
            with self.subTest(configured=configured, held=held):
                prepared.unlink(missing_ok=True)
                local.write_text(f'[hirsel]\nremote_properties = kiln_executor_runtime={configured},cpu_class=fast\n')
                lock = os.open(self.root / '.buck2/prepare.lock', os.O_CREAT | os.O_RDWR)
                try:
                    if held:
                        fcntl.flock(lock, fcntl.LOCK_EX)
                    result = subprocess.run([str(self.client), 'build', '//:target'], cwd=self.root, env=env,
                                            capture_output=True, text=True)
                finally:
                    os.close(lock)
                self.assertEqual(result.returncode, 17, result.stderr)
                self.assertEqual(self.called.read_text().splitlines(), ['build', '//:target'])
                self.assertEqual(prepared.exists(), reprepared, result.stderr)
                self.assertEqual('kiln-runtime-new' in local.read_text(), not held)

    def test_bootstrap_failure_names_the_path_or_pin(self):
        for required in self.required_paths:
            with self.subTest(required=required):
                required.unlink()
                result = self.run_client('test', '//:target')
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn(f'missing required LLVM path {required}', result.stderr)
                self.assertIn('python3 tools/buck2/prepare.py', result.stderr)
                self.assertFalse(self.called.exists())
                required.touch()
        wanted = json.loads(self.receipt.read_text())
        actual_hash = '0' * 64
        for problem, diagnostic in (
            ('mismatch', f"lock_sha256 mismatch (expected {wanted['lock_sha256']}, actual {actual_hash})"),
            ('malformed', f'malformed LLVM receipt {self.receipt}'),
        ):
            with self.subTest(problem=problem):
                if problem == 'mismatch':
                    self.receipt.write_text(json.dumps({**wanted, 'lock_sha256': actual_hash}))
                else:
                    self.receipt.write_text('{')
                result = self.run_client('test', '//:target')
                self.assertEqual(result.returncode, 1, result.stderr)
                self.assertIn(diagnostic, result.stderr)
                self.assertIn('python3 tools/buck2/prepare.py', result.stderr)
                self.assertEqual(len(result.stderr.splitlines()), 1)
                self.assertFalse(self.called.exists())


def eventually(condition, what, seconds=30):
    deadline = time.monotonic() + seconds
    while not condition():
        if time.monotonic() > deadline:
            raise AssertionError(f'timed out waiting for {what}')
        time.sleep(0.05)


def descendants(pid):
    found, stack = [], [pid]
    while stack:
        for task in Path(f'/proc/{stack.pop()}/task').glob('*'):
            try:
                kids = [int(kid) for kid in (task / 'children').read_text().split()]
            except OSError:
                continue
            found += kids
            stack += kids
    return found


@unittest.skipUnless(Path('/proc/self/task').is_dir(), 'walks the process tree through /proc')
class DetachedRun(ClientCheckout):
    """A build whose waiter an agent tool kills on its wall clock (Buck builds 9a3d992f at 30 min,
    932af165 at 10 min) kept no exit status, and the daemon cancelled its in-flight kit actions, which
    the next build re-executed from zero (535a1ab8, 32c43f62)."""

    # Each call appends its pid, prints on both streams, waits for its own gate ($GATE), and exits
    # with $EXIT.
    BINARY = ('#!/bin/sh\nd="$(dirname "$0")"\necho $$ >> "$d/calls"\necho "out $GATE $*"\necho "err $GATE" >&2\n'
              'while [ ! -e "$d/release-$GATE" ]; do sleep 0.05; done\nexit "$EXIT"\n')

    def setUp(self):
        super().setUp()
        self.bin = self.root / '.buck2/bin'
        self.waiters = []
        self.addCleanup(self.finish)
        logs = tempfile.TemporaryDirectory()
        self.addCleanup(logs.cleanup)
        self.logs = Path(logs.name)

    def finish(self):
        for gate in ('a', 'b'):
            (self.bin / f'release-{gate}').touch()
        for waiter in self.waiters:
            waiter.kill()
            waiter.wait()

    def calls_made(self):
        calls = self.bin / 'calls'
        return [int(pid) for pid in calls.read_text().split()] if calls.exists() else []

    def start(self, *args, gate='a', code=0, detach=True):
        log = self.logs / f'waiter-{len(self.waiters)}.err'
        env = dict(os.environ, GATE=gate, EXIT=str(code))
        if detach:
            env['HIRSEL_BUCK2_DETACH'] = '1'
        waiter = subprocess.Popen([str(self.client), *args], cwd=self.root, stdout=subprocess.PIPE,
                                  stderr=log.open('wb'), start_new_session=True, env=env)
        self.waiters.append(waiter)
        return waiter, log

    def run_name(self, log):
        eventually(lambda: 'detached run ' in log.read_text(), 'the run name')
        return log.read_text().split('detached run ', 1)[1].split(';', 1)[0]

    def test_a_killed_waiter_leaves_the_run_to_finish_and_reattach_returns_its_status(self):
        args = ['build', '--target-platforms', '//tools/buck2:release', '//:hirsel-toolchain', '--show-full-output']
        first, log = self.start(*args, code=17)
        run = self.run_name(log)
        eventually(lambda: self.calls_made(), 'the client to start')
        # As an agent tool's timeout does: the whole tree and process group, without warning.
        for pid in [first.pid, *descendants(first.pid)]:
            os.kill(pid, signal.SIGKILL)
        first.wait()
        (client,) = self.calls_made()
        os.kill(client, 0)  # still running: the daemon has not been told to cancel

        again = subprocess.Popen([str(self.client), 'reattach', run], cwd=self.root, stdout=subprocess.PIPE,
                                 stderr=subprocess.PIPE)
        self.waiters.append(again)
        (self.bin / 'release-a').touch()
        out, err = again.communicate(timeout=30)
        self.assertEqual(again.returncode, 17, err)
        self.assertEqual(self.calls_made(), [client])
        # The whole run's output, from its start, reaches the waiter that reattached.
        self.assertEqual(out.decode(), f'out a {" ".join(args)}\n')
        self.assertIn(b'err a', err)
        # A finished run still answers with its own status.
        self.assertEqual(self.run_client('reattach', run).returncode, 17)

    def test_overlapping_identical_runs_each_report_their_own_status(self):
        """An identical invocation started while an earlier one is running or finishing never
        shares, replaces or removes the earlier run's directory or exit status."""
        args = ['build', '//:hirsel-toolchain']
        old, old_log = self.start(*args, gate='a', code=0)
        eventually(lambda: len(self.calls_made()) == 1, 'the first run')
        new, new_log = self.start(*args, gate='b', code=3)
        eventually(lambda: len(self.calls_made()) == 2, 'the second run')
        self.assertNotEqual(self.run_name(old_log), self.run_name(new_log))
        (self.bin / 'release-a').touch()
        self.assertEqual(old.wait(timeout=30), 0, old_log.read_text())
        # A third identical invocation after the first finished must not touch its record either.
        third, third_log = self.start(*args, gate='b', code=5)
        (self.bin / 'release-b').touch()
        self.assertEqual(new.wait(timeout=30), 3, new_log.read_text())
        self.assertEqual(third.wait(timeout=30), 5, third_log.read_text())
        for log, code in ((old_log, 0), (new_log, 3), (third_log, 5)):
            self.assertEqual(self.run_client('reattach', self.run_name(log)).returncode, code)

    def test_without_the_opt_in_the_client_runs_in_the_callers_own_process(self):
        """Watched and capped wrappers and CI probe, cap and time the process they started."""
        (self.bin / 'release-a').touch()
        waiter, log = self.start('test', '//:target', code=17, detach=False)
        self.assertEqual(waiter.wait(timeout=30), 17, log.read_text())
        self.assertEqual(self.calls_made(), [waiter.pid])
        self.assertFalse((self.root / 'buck-out/client-runs').exists())


class PrivateLlvmTree(unittest.TestCase):
    """The compiler trusts the LLVM tree's files by stat, so another checkout's install must move none of it."""

    def test_another_checkout_installing_the_same_pin_moves_no_stat_of_this_tree(self):
        import bootstrap_llvm

        def build(stage, wanted):
            (stage / 'lib').mkdir(parents=True)
            (stage / 'lib/libLLVM.so.23.1').write_bytes(b'llvm')

        def status(path):
            s = os.stat(path)
            return s.st_dev, s.st_ino, s.st_nlink, s.st_size, s.st_mode, s.st_mtime_ns, s.st_ctime_ns

        with tempfile.TemporaryDirectory() as raw, patch.dict(os.environ, HIRSEL_BUCK2_STORE=str(Path(raw) / 'store')), \
                patch.object(bootstrap_llvm, 'build', build):
            first, second = Path(raw) / 'one/llvm-files', Path(raw) / 'two/llvm-files'
            bootstrap_llvm.install(first, {'pin': 1})
            before = status(first / 'lib/libLLVM.so.23.1')
            bootstrap_llvm.install(second, {'pin': 1})
            self.assertEqual(status(first / 'lib/libLLVM.so.23.1'), before)
            self.assertTrue(bootstrap_llvm.private(first))
            # A tree that already shares an inode with another checkout is stale.
            os.link(second / 'lib/libLLVM.so.23.1', Path(raw) / 'shared')
            self.assertFalse(bootstrap_llvm.private(second))


if __name__ == '__main__':
    unittest.main()
