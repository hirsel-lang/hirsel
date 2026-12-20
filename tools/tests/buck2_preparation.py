#!/usr/bin/env python3
"""Check the inventory action boundary using independent, initially empty checkouts."""

import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'buck2'))
import apple_records
import generated
import remote_prepare as remote
from preparation import action


RUST = 'crates/app/src/lib.rs'
BODY = 'hirsel_guard::install!();\n#[path = "a.rs"]\nmod a;\ninclude_str!("x");\n/// ```\nfn one() {}\n'
FILES = {
    RUST: BODY,
    'Cargo.toml': '[workspace]',
    'Cargo.lock': 'version = 4',
    'crates/app/Cargo.toml': '[package]',
    'rust-toolchain.toml': '[toolchain]',
    '.cargo/config.toml': '[build]',
    'tools/buck2/toolchain-lock.json': '{}',
    'tools/buck2/action-sizes.json': '{}',
    'tools/buck2/generated.py': '# scanner',
    'tools/toolchain-dist/product.hcfg': 'runtime',
    apple_records.RUST: 'raw Rust',
    apple_records.STARLARK: 'raw Starlark',
    'third-party/fixups/foo/build.rs': 'raw fixup',
}


class Preparation(unittest.TestCase):
    def directory(self):
        return Path(self.enterContext(tempfile.TemporaryDirectory())).resolve()

    def checkout(self, body=BODY):
        root = self.directory()
        for name, text in (FILES | {RUST: body}).items():
            generated.write(root / name, text)
        return root

    def request(self, root, extra=()):
        sources = {name: root / name for name in (*FILES, *extra) if remote.reads_contents(name)}
        observations = remote.project_sources(sources)
        archive = self.directory() / 'source.tar'
        remote.archive(archive, sources)
        return archive, observations

    def worker(self, archive, raw=False):
        root = self.directory()
        with tarfile.open(archive) as inputs:
            inputs.extractall(root, filter='data')
        for part, files in generated.PARTS.items():
            reads = generated.Reads(root)
            if part == 'first-party':
                reads.source(root / RUST)
                if raw:
                    reads.bytes(root / RUST)
                reads.glob((root / RUST).parent, '*.rs')
                reads.is_file(root / 'build.rs')
                reads.bytes(root / apple_records.RUST)
                reads.bytes(root / apple_records.STARLARK)
            reads.bytes(root / 'Cargo.toml')
            for name in files:
                generated.write(root / name, name)
            generated.record(root, part, reads)
        return root

    def test_fresh_checkouts_reuse_one_action_and_bind_their_own_digests(self):
        first = self.checkout()
        archive, observations = self.request(first)
        output = self.worker(archive)
        remote.install_sync(first, output, observations)
        for body in (BODY, BODY.replace('fn one', 'fn two')):
            with self.subTest(body=body):
                second = self.checkout(body)
                self.assertFalse(generated.current(second))
                other, observations = self.request(second)
                self.assertEqual(archive.read_bytes(), other.read_bytes())
                remote.install_sync(second, output, observations)
                self.assertTrue(generated.current(second))
                reads = generated.load(second)['first-party']['reads']
                self.assertEqual(reads['files'][RUST], generated.digest(body.encode()))
                self.assertEqual(reads['sources'][RUST], generated.scan(body).signature())
                self.assertEqual((second / RUST).read_text(), body)

    def test_remote_projection_is_bound_to_the_local_cache(self):
        checkout = self.checkout()
        archive, observations = self.request(checkout)
        output = self.worker(archive)
        parts = generated.load(output)
        for part in parts.values():
            part['reads']['files'][generated.PROJECTION_INPUT] = generated.digest(b'{}')
        generated.save(output, parts)
        with patch.dict(os.environ, HOME=str(self.directory())):
            local = remote.project_config.hcfg.default_projection_path(checkout)
            generated.write(local, '{}')
            remote.install_sync(checkout, output, observations)
            self.assertTrue(generated.current(checkout))
            local.unlink()
            self.assertFalse(generated.current(checkout))

    def test_archive_changes_with_raw_inputs_inventory_and_names(self):
        root = self.checkout()
        original = self.request(root)[0].read_bytes()
        for name, text in FILES.items():
            if name != RUST:
                with self.subTest(name=name):
                    (root / name).write_text(text + ' changed')
                    self.assertNotEqual(original, self.request(root)[0].read_bytes())
                    (root / name).write_text(text)
        for old in ('install!', 'a.rs', 'x', '```'):
            with self.subTest(old=old):
                (root / RUST).write_text(BODY.replace(old, 'changed'))
                self.assertNotEqual(original, self.request(root)[0].read_bytes())
        (root / RUST).write_text(BODY)
        new = 'crates/app/src/new.rs'
        (root / new).touch()
        self.assertNotEqual(original, self.request(root, [new])[0].read_bytes())

    def test_ambiguous_or_undecodable_sources_stay_raw(self):
        for data in (b'include_str!(concat!("prefix", $file))', b'\xff'):
            self.assertIsNone(remote.inventory_source(data))

    def test_raw_read_or_mismatched_observation_is_rejected_before_publication(self):
        root = self.checkout()
        archive, observations = self.request(root)
        for change in ('raw', 'source', 'digest', 'corrupt', 'truncated'):
            with self.subTest(change=change):
                output = self.worker(archive, raw=change == 'raw')
                parts = generated.load(output)
                reads = parts['first-party']['reads']
                if change == 'source':
                    reads['sources'][RUST] = generated.scan('').signature()
                    generated.save(output, parts)
                elif change == 'digest':
                    reads['files'][RUST] = observations[RUST][2]
                    generated.save(output, parts)
                elif change == 'corrupt':
                    stamp = json.loads((output / generated.STAMP).read_text())
                    stamp['parts']['first-party']['reads']['probes'].clear()
                    (output / generated.STAMP).write_text(json.dumps(stamp))
                elif change == 'truncated':
                    (output / generated.STAMP).write_text('{')
                with self.assertRaises(ValueError):
                    remote.install_sync(root, output, observations)
                self.assertFalse((root / generated.STAMP).exists())

    def test_changes_during_preparation_are_checked_again(self):
        for name in (RUST, 'Cargo.toml', 'build.rs', 'crates/app/src/extra.rs', 'BUCK'):
            with self.subTest(name=name):
                root = self.checkout()
                archive, observations = self.request(root)
                output = self.worker(archive)
                ((output if name == 'BUCK' else root) / name).write_text('drift')
                with self.assertRaises(ValueError):
                    remote.install_sync(root, output, observations)
                self.assertFalse((root / generated.STAMP).exists())

    def test_identity_tracks_execution_exporter_plan_and_manifests(self):
        root = self.checkout()
        here = root / 'tools/buck2'
        files = ['.buckconfig', '.buckconfig.local', 'exporter', 'tools/buck2/bootstrap_config_exporter.py',
                 'tools/buck2/preparation/action.py', 'tools/buck2/pool_execution.bzl']
        for name in files:
            generated.write(root / name, 'original')
        with patch.multiple(remote, ROOT=root, HERE=here), patch.object(
                remote.project_config, 'inputs', return_value={'--auto/one': '01'}) as inputs:
            binary = root / 'exporter'
            exporter = binary, {'key': 'plan'}
            identity = remote.projection_identity(exporter, False)
            self.assertNotEqual(identity, remote.projection_identity(exporter, True))
            self.assertNotEqual(identity, remote.projection_identity((binary, {'key': 'changed'}), False))
            for name in files:
                with self.subTest(name=name):
                    (root / name).write_text('changed')
                    self.assertNotEqual(identity, remote.projection_identity(exporter, False))
                    (root / name).write_text('original')
            inputs.return_value = {'--auto/two': '02'}
            self.assertNotEqual(identity, remote.projection_identity(exporter, False))

    def test_projection_action_requires_declared_binary_and_preserves_refusals(self):
        root = self.checkout()
        binary = root / 'exporter'
        binary.write_text('#!/bin/sh\necho refused >&2\nexit 1\n')
        binary.chmod(0o755)
        scratch = self.directory()
        pin = {'sha256': hashlib.sha256(binary.read_bytes()).hexdigest(), 'key': 'plan', 'inputs': 'sources'}
        manifests = {'--auto/one': '01'}
        with patch.object(remote.project_config, 'inputs', return_value=manifests):
            remote.write_projections(scratch, (binary, pin))
        request = scratch / 'projections.json'
        tool = scratch / 'exporter'
        self.assertEqual(set(scratch.iterdir()), {request, tool})
        self.assertEqual(json.loads(request.read_bytes()), {'exporter': pin, 'manifests': manifests})
        output = root / 'records'
        action.projections(output, tool, request)
        self.assertEqual(json.loads(output.read_bytes()), {
            '--auto/one': {'status': 1, 'stdout': '', 'stderr': 'refused\n'}})
        output.unlink()
        tool.write_text('#!/bin/sh\nexit 74\n')
        with self.assertRaisesRegex(ValueError, 'differs from build receipt'):
            action.projections(output, tool, request)
        with self.assertRaisesRegex(ValueError, 'exit 74'):
            action.emit(tool, manifests)
        self.assertFalse(output.exists())

    def test_cold_request_starts_without_outputs_or_stamps_and_keeps_checks(self):
        root = self.checkout()
        here = root / 'tools/buck2'
        generated.write(here / 'bin/reindeer', 'tool')
        generated.write(here / 'cargo-deny', 'tool')
        generated.write(root / generated.STAMP, 'stale')
        generated.write(root / 'BUCK', 'stale')
        scratch = self.directory()
        with patch.multiple(remote, ROOT=root, HERE=here), \
             patch('check_file_lengths.git_paths', return_value=list(FILES)), \
             patch.object(remote, 'registry_files', return_value={}), \
             patch('supply_chain.install', return_value=here / 'cargo-deny'):
            remote.write_sync(scratch, {}, 'package = []', ['--if-stale', '--check'])
        request = json.loads((scratch / 'sync/request.json').read_text())
        self.assertEqual(request['arguments'], ['--check'])
        with tarfile.open(scratch / 'sync/source.tar') as archive:
            self.assertEqual(set(archive.getnames()), set(FILES))

    def test_buck2_imports_do_not_shadow_self_hosting_bootstrap(self):
        import importlib.util
        import prepare

        self.assertNotIn('bootstrap', sys.modules)
        self.assertIsNone(importlib.util.find_spec('bootstrap'))
        self.assertTrue(callable(prepare.bootstrap.preparation_lock))

    def test_fresh_runner_checks_the_archive_and_executable_before_staging(self):
        import prepare
        from tools.compiler_cycle import seed as cc_seed

        root = self.directory()
        for rel in ('tools/self-hosting/prepared_cli.hirsel', 'core/std/hirsel.hcfg'):
            generated.write(root / rel, 'source')
        binary = root / 'hirsel'
        binary.write_bytes(b'compiler')
        binary.chmod(0o500)
        archive = root / 'seed.tar.gz'
        with tarfile.open(archive, 'w:gz') as output:
            output.add(binary, 'hirsel')
            tools = root / 'toolchain'
            tools.mkdir()
            (tools / 'shell').write_bytes(b'shell')
            (tools / 'shell').chmod(0o400)
            (tools / 'tasks-shell').write_bytes(b'sim')
            output.add(tools, 'toolchain')
            for name in cc_seed.NATIVE_HELPERS:
                output.add(binary, 'toolchain/libexec/hirsel/' + name)
        host = (sys.platform, os.uname().machine)
        pin = dict(url=archive.as_uri(), archive_sha256=prepare.bootstrap.digest(archive),
                   executable_sha256=prepare.bootstrap.digest(binary))
        with patch.object(prepare, 'ROOT', root), patch.object(cc_seed, 'NATIVE_SEEDS', {host: pin}), \
             patch.dict(os.environ, {'HOME': str(root), 'PATH': '', 'CI': 'true'}, clear=True), \
             patch.object(prepare.subprocess, 'run') as run:
            for field in ('archive_sha256', 'executable_sha256'):
                with self.subTest(field=field), patch.dict(pin, {field: '0' * 64}):
                    with self.assertRaisesRegex((SystemExit, ValueError), 'checksum mismatch'):
                        prepare.prepare_native_cli(root)
                with patch.dict(pin):
                    del pin[field]
                    with self.assertRaisesRegex(ValueError, 'no pinned'):
                        prepare.prepare_native_cli(root)
            run.assert_not_called()

            def check_modes(command, **kwargs):
                seed = Path(command[0])
                self.assertEqual(seed.stat().st_mode & 0o777, 0o500)
                self.assertEqual((seed.parent / 'toolchain').stat().st_mode & 0o777, 0o700)
                self.assertEqual((seed.parent / 'toolchain/shell').stat().st_mode & 0o777, 0o400)
                dest = root / command[command.index('--out') + 1]
                generated.write(dest / 'toolchain/launcher-shell', 'shell')
                generated.write(dest / 'hirsel', 'compiler')
                (dest / 'hirsel').chmod(0o500)
                if host == ('linux', 'x86_64'):
                    tasks_arg = Path(command[command.index('--tasks-shell') + 1])
                    self.assertFalse(tasks_arg.is_absolute())
                    source = root / tasks_arg
                    self.assertEqual(source.read_bytes(), b'sim')
                    generated.write(dest / 'toolchain/tasks-shell', 'sim')
                    digest = hashlib.sha256(b'sim').hexdigest()
                    generated.write(dest / 'record.json', json.dumps(dict(tasks_shell_digest=digest)))
                return prepare.subprocess.CompletedProcess(command, 0, '{}')

            run.side_effect = check_modes
            prepare.prepare_native_cli(root)
            run.assert_called_once()
            self.assertEqual(run.call_args.args[0][1:3], ['self-host', 'stage'])
            self.assertIn('tools/buck2/toolchains/hirsel-native', run.call_args.args[0])
            for name in cc_seed.NATIVE_HELPERS:
                helper = root / 'tools/buck2/toolchains/hirsel-native/libexec/hirsel' / name
                helper.chmod(0o700)
                helper.write_bytes(b'old')
                helper.chmod(0o500)
            prepare.prepare_native_cli(root, native_only=True)
            for name in cc_seed.NATIVE_HELPERS:
                helper = root / 'tools/buck2/toolchains/hirsel-native/libexec/hirsel' / name
                self.assertEqual(helper.read_bytes(), binary.read_bytes())
                self.assertEqual(helper.stat().st_mode & 0o777, 0o500)

    @unittest.skipUnless(sys.platform == 'linux' and os.uname().machine == 'x86_64', 'desktop builder')
    def test_native_prepare_installs_repairs_and_reuses_the_selected_helpers(self):
        import prepare

        root = self.directory()
        state = root / '.buck2'
        tools = root / 'tools/buck2/toolchains'
        native = tools / 'hirsel-native'
        helpers = tools / 'hirsel-helpers'
        generated.write(native / 'record.json', json.dumps(dict(driver_digest='a' * 64, digest='cli')))
        generated.write(root / 'tools/native-toolchain/native.lock.json',
                        json.dumps(dict(link_kit={'libSystem-tbd': dict(sha256='sdk')})))
        generated.write(root / 'runtime/source', 'runtime')
        env = dict(HOME=str(root), CI='true')

        def builder(command, **kwargs):
            self.assertIs(kwargs['stdout'], sys.stderr)
            sdk, tree = command[-2:]
            generated.write(tree / 'compiler', 'a' * 64 + '\n')
            for target in ['linux-x86_64'] + (['linux-arm64', 'darwin-arm64'] if sdk else []):
                base = tree / target
                for name in ['hirsel-exec-helper', 'libexec/hirsel/hirsel-precompile',
                             *(['libexec/hirsel/prof'] if sdk else [])]:
                    generated.write(base / name, 'image')
                    (base / name).chmod(0o500)

        with patch.object(prepare, 'ROOT', root), patch.dict(os.environ, env, clear=True), \
             patch.object(prepare, 'prepare_native_cli', return_value=native / 'hirsel'), \
             patch.object(prepare.subprocess, 'check_output', return_value=b'runtime/source\0'), \
             patch.object(prepare.subprocess, 'run', side_effect=builder) as run, patch('builtins.print') as output:
            self.assertEqual(prepare.main(['--native-only']), 0)
            output.assert_called_once_with(native / 'hirsel')
            self.assertTrue((helpers / 'linux-x86_64/hirsel-exec-helper').is_file())
            self.assertFalse((helpers / 'darwin-arm64').exists())
            with patch.object(prepare.bootstrap_config_exporter, 'prepare_exporter', side_effect=StopIteration):
                generated.write(root / 'tools/self-hosting/prepared_cli.hirsel', 'cli')
                with self.assertRaises(StopIteration):
                    prepare.main([])
            run.assert_called_once()
            (helpers / 'linux-x86_64/libexec/hirsel/hirsel-precompile').unlink()
            self.assertEqual(prepare.main(['--native-only']), 0)
            self.assertEqual(run.call_count, 2)
            generated.write(root / 'runtime/source', 'changed')
            self.assertEqual(prepare.main(['--native-only']), 0)
            self.assertEqual(run.call_count, 3)
            generated.write(state / 'libSystem.tbd', 'sdk')
            self.assertEqual(prepare.main(['--native-only']), 0)
            self.assertTrue((helpers / 'linux-arm64/libexec/hirsel/prof').is_file())
            self.assertTrue((helpers / 'darwin-arm64/libexec/hirsel/hirsel-precompile').is_file())

    @unittest.skipUnless(sys.platform == 'linux' and os.uname().machine == 'x86_64', 'desktop builder')
    def test_native_prepare_does_not_require_bootstrap_compiler_for_helpers(self):
        # Helper staging runs without any external HIRSEL_BOOTSTRAP compiler or ~/.hirsel tree.
        import prepare

        root = self.directory()
        native = root / 'tools/buck2/toolchains/hirsel-native'
        helpers = root / 'tools/buck2/toolchains/hirsel-helpers'
        generated.write(native / 'record.json', json.dumps(dict(driver_digest='a' * 64, digest='cli')))
        generated.write(root / 'tools/native-toolchain/native.lock.json',
                        json.dumps(dict(link_kit={'libSystem-tbd': dict(sha256='sdk')})))
        generated.write(root / 'runtime/source', 'runtime')

        def builder(command, **kwargs):
            tree = command[-1]
            generated.write(tree / 'compiler', 'a' * 64 + '\n')
            for name in ['hirsel-exec-helper', 'libexec/hirsel/hirsel-precompile']:
                generated.write(tree / 'linux-x86_64' / name, 'image')
                (tree / 'linux-x86_64' / name).chmod(0o500)

        with patch.object(prepare, 'ROOT', root), patch.dict(os.environ, {'HOME': str(root), 'CI': 'true'}, clear=True), \
             patch.object(prepare, 'prepare_native_cli', return_value=native / 'hirsel'), \
             patch.object(prepare.subprocess, 'check_output', return_value=b'runtime/source\0'), \
             patch.object(prepare.subprocess, 'run', side_effect=builder) as run, patch('builtins.print'):
            self.assertEqual(prepare.main(['--native-only']), 0)
            run.assert_called_once()
            self.assertTrue(os.access(helpers / 'linux-x86_64/hirsel-exec-helper', os.X_OK))
            self.assertFalse((helpers / 'linux-x86_64/libexec/hirsel/store_retain').exists())

    def test_old_seed_reads_protocol_in_private_source_view_only(self):
        import prepare
        from tools.compiler_cycle import cache

        root = self.directory()
        for path in ('compiler', 'core', 'crates/hirsel-config-schema', 'crates/hirsel-client/src',
                     'docs', 'proofs/checked-ir', 'tools/self-hosting', 'tools/native-toolchain',
                     'tools/compiler_cycle/hirsel-build-cache'):
            generated.write(root / path / 'input', path)
        protocol = Path('crates/old-bindings/client/protocol/codec.d.ts')
        generated.write(root / 'tools/sdk-bindings/client/protocol/codec.d.ts', 'declarations')
        calls = []

        def stage(command, cwd, **kwargs):
            self.assertFalse((root / 'crates/old-bindings').exists())
            calls.append(cwd)
            if len(calls) == 1:
                return prepare.subprocess.CompletedProcess(command, 1, '', f'missing file: {protocol}\n')
            if len(calls) == 2:
                self.assertNotEqual(cwd, root)
                self.assertEqual((cwd / protocol).read_text(), 'declarations')
                self.assertEqual((cwd / 'compiler/input').read_text(), 'compiler')
            else:
                self.assertEqual(cwd, root)
                self.assertEqual(command[0], str(calls[1] / 'bootstrap/hirsel'))
            return prepare.subprocess.CompletedProcess(command, 0, '{}')

        with patch.object(cache.subprocess, 'run', side_effect=stage):
            cache.stage_hirsel(root / 'out', root=root, seed=root / 'seed')
        self.assertEqual(len(calls), 3)
        self.assertFalse(calls[1].exists())

    def test_pre_contracts_v2_seed_bootstraps_before_building_the_profiler(self):
        import prepare
        from tools.compiler_cycle import cache

        root = self.directory()
        generated.write(root / 'tools/prof/build.sh', '')
        target = cache.native_cli_dir(root)
        bootstrap = root / 'recheck/bootstrap/hirsel'
        refusal = 'hirsel self-host: contracts.json must pin exactly one rechecked claim\n'
        calls = []

        def run(command, cwd, **kwargs):
            calls.append(list(command))
            if command[0] == 'bash':
                return prepare.subprocess.CompletedProcess(command, 0, '', '')
            if command[0] == str(root / 'seed'):
                return prepare.subprocess.CompletedProcess(command, 1, '', refusal)
            if '--prof-shell' in command:
                generated.write(target / 'toolchain/libexec/hirsel/prof', 'prof')
                generated.write(target / 'record.json', json.dumps({'prof_digest': hashlib.sha256(b'prof').hexdigest()}))
            return prepare.subprocess.CompletedProcess(command, 0, '{}', '')

        with (patch.object(cache.subprocess, 'run', side_effect=run),
              patch.object(cache, '_bootstrap_recheck_layout', return_value=bootstrap) as recheck,
              patch.object(cache.sys, 'platform', 'linux'),
              patch.object(cache.platform, 'machine', return_value='x86_64')):
            cache.stage_hirsel(target, root=root, seed=root / 'seed')
        recheck.assert_called_once()
        self.assertEqual([c[0] for c in calls], [str(root / 'seed'), str(bootstrap), 'bash', str(target / 'hirsel')])
        self.assertEqual(calls[2][2], str(target / 'hirsel'))

    def test_native_cli_passes_materialized_tasks_shell_and_checks_the_native_record(self):
        import prepare
        from tools.compiler_cycle import cache

        root = self.directory()
        for rel in ('tools/self-hosting/prepared_cli.hirsel', 'core/std/hirsel.hcfg'):
            generated.write(root / rel, 'source')
        dest = cache.native_cli_dir(root)
        shell = self.directory() / 'hirsel-target-shell'
        shell.write_bytes(b'live')
        digest = hashlib.sha256(shell.read_bytes()).hexdigest()

        def stage(command, **kwargs):
            arg = Path(command[command.index('--tasks-shell') + 1])
            self.assertFalse(arg.is_absolute())
            self.assertEqual((root / arg).read_bytes(), b'live')
            generated.write(dest / 'toolchain/tasks-shell', staged)
            generated.write(dest / 'record.json', json.dumps(dict(tasks_shell_digest=pin)))
            return prepare.subprocess.CompletedProcess(command, 0, '{}')

        with patch.dict(os.environ, {'HIRSEL_TARGET_SHELL_X86_64': str(shell)}), \
                patch.object(cache.sys, 'platform', 'linux'), \
                patch.object(cache.platform, 'machine', return_value='x86_64'), \
                patch.object(cache, 'find_hirsel_seed', return_value=root / 'hirsel'), \
                patch.object(cache.subprocess, 'run', side_effect=stage):
            staged, pin = 'live', digest
            self.assertEqual(cache.stage_native_cli(root), dest)
            with patch.dict(os.environ, {}, clear=True):
                self.assertEqual(cache.stage_native_cli(root), dest)
                generated.write(dest / 'toolchain/tasks-shell', 'changed')
                with self.assertRaisesRegex(cache.Refused, 'cached Tasks shell'):
                    cache.stage_native_cli(root)
            for staged, pin in (('live', '0' * 64), ('wrong', digest)):
                with self.subTest(staged=staged), self.assertRaisesRegex(cache.Refused, 'staged Tasks shell'):
                    cache.stage_native_cli(root)

    def test_native_cli_relinks_a_stale_cached_tasks_shell_but_rejects_explicit_env_shell(self):
        import prepare
        from tools.compiler_cycle import cache

        root = self.directory()
        for rel in ('tools/self-hosting/prepared_cli.hirsel', 'core/std/hirsel.hcfg'):
            generated.write(root / rel, 'source')
        dest = cache.native_cli_dir(root)
        generated.write(dest / 'toolchain/tasks-shell', 'old-sim177')
        generated.write(dest / 'record.json', json.dumps(dict(tasks_shell_digest=hashlib.sha256(b'old-sim177').hexdigest())))
        seen = []

        def stage(command, **kwargs):
            if command[0] == 'bash':
                seen.append(('link', command[3]))
                Path(command[2], 'sim.shell').write_bytes(b'sim213')
                return prepare.subprocess.CompletedProcess(command, 0, '', '')
            shell = (root / command[command.index('--tasks-shell') + 1]).read_bytes() if '--tasks-shell' in command else None
            seen.append(('stage', command[0], shell))
            if shell == b'old-sim177':
                return prepare.subprocess.CompletedProcess(
                    command, 1, '', 'hirsel self-host: invalid --tasks-shell: standalone.read_shell refused\n')
            if shell is not None:
                generated.write(dest / 'toolchain/tasks-shell', shell.decode())
                generated.write(dest / 'record.json', json.dumps(dict(tasks_shell_digest=hashlib.sha256(shell).hexdigest())))
            return prepare.subprocess.CompletedProcess(command, 0, '{}')

        seed = str(root / 'hirsel')
        with patch.dict(os.environ, {}, clear=True), \
                patch.object(cache.sys, 'platform', 'linux'), \
                patch.object(cache.platform, 'machine', return_value='x86_64'), \
                patch.object(cache, 'find_hirsel_seed', return_value=root / 'hirsel'), \
                patch.object(cache.subprocess, 'run', side_effect=stage):
            self.assertEqual(cache.stage_native_cli(root), dest)
            self.assertEqual(seen, [('stage', seed, b'old-sim177'), ('stage', seed, None),
                                    ('link', str(dest / 'hirsel')), ('stage', str(dest / 'hirsel'), b'sim213')])
            self.assertEqual((dest / 'toolchain/tasks-shell').read_bytes(), b'sim213')

        explicit = self.directory() / 'hirsel-target-shell'
        explicit.write_bytes(b'old-sim177')
        with patch.dict(os.environ, {'HIRSEL_TARGET_SHELL_X86_64': str(explicit)}), \
                patch.object(cache.sys, 'platform', 'linux'), \
                patch.object(cache.platform, 'machine', return_value='x86_64'), \
                patch.object(cache, 'find_hirsel_seed', return_value=root / 'hirsel'), \
                patch.object(cache.subprocess, 'run', side_effect=stage):
            with self.assertRaisesRegex(cache.Refused, 'standalone.read_shell refused'):
                cache.stage_native_cli(root)

    def test_sim_stage_uses_the_linux_shell_for_the_native_cli(self):
        import prepare
        from tools.compiler_cycle import cache

        root = self.directory()
        state = root / '.buck2'
        shell = root / 'buck-out/sim shell'

        def stage(checkout):
            self.assertEqual(checkout, root)
            self.assertEqual(os.environ['HIRSEL_TARGET_SHELL_X86_64'], str(shell))
            return cache.native_cli_dir(root)

        with patch.object(prepare, 'ROOT', root), \
             patch.object(prepare.subprocess, 'check_output', return_value=str(shell) + '\n') as resolve, \
             patch.object(cache, 'stage_native_cli', side_effect=stage) as bind:
            self.assertEqual(prepare.main(['--stage-sim']), 0)
            bind.assert_called_once_with(root)
            resolve.assert_called_once_with([state / 'bin/buck2', 'build', '--show-simple-output',
                                             '//tools/target-shell:sim-shells[x86_64-unknown-linux-gnu]'],
                                            cwd=root, text=True)

    def test_native_only_requires_both_verified_host_helpers_and_companion(self):
        import prepare

        root = self.directory()
        seed = root / 'hirsel'
        seed.write_bytes(b'compiler')
        seed.chmod(0o500)
        archive = root / 'host.tar.gz'
        destination = root / 'tools/buck2/toolchains/hirsel-native'
        variable = f'HIRSEL_SEED_{sys.platform}_{os.uname().machine}'.upper()

        def pin(*helpers):
            with tarfile.open(archive, 'w:gz') as output:
                output.add(seed, 'hirsel')
                for helper in helpers:
                    output.add(seed, 'toolchain/libexec/hirsel/' + helper)
                output.add(seed, 'toolchain/tasks-shell')
            os.environ[variable] = json.dumps(dict(
                url=archive.as_uri(), archive_sha256=prepare.bootstrap.digest(archive),
                executable_sha256=prepare.bootstrap.digest(seed)))

        with patch.object(prepare, 'ROOT', root), patch.object(prepare.subprocess, 'run') as run, \
             patch.dict(os.environ, {'HOME': str(root), 'CI': 'true'}, clear=True):
            for helper in ('pack_host', 'hirsel-fault-laws'):
                pin(helper)
                with self.assertRaisesRegex(ValueError, 'archive lacks executable'):
                    prepare.prepare_native_cli(root, native_only=True)
            run.assert_not_called()
            pin('pack_host', 'hirsel-fault-laws')
            run.return_value = prepare.subprocess.CompletedProcess([], 0, '{}')
            generated.write(destination / 'toolchain/tasks-shell', 'compiler')
            generated.write(destination / 'record.json', json.dumps(dict(tasks_shell_digest=prepare.bootstrap.digest(seed))))
            with self.assertRaisesRegex(ValueError, 'incomplete native CLI stage'):
                prepare.prepare_native_cli(root, native_only=True)
            generated.write(destination / 'toolchain/launcher-shell', 'shell')
            staged = destination / 'hirsel'
            staged.write_bytes(b'staged')
            staged.chmod(0o500)
            self.assertEqual(prepare.prepare_native_cli(root, native_only=True), staged)
            for name in ('pack_host', 'hirsel-fault-laws'):
                helper = destination / 'libexec/hirsel' / name
                self.assertEqual(helper.read_bytes(), seed.read_bytes())
                self.assertTrue(os.access(helper, os.X_OK))
                self.assertFalse((destination / 'toolchain/libexec/hirsel' / name).exists())

    def test_prepare_stages_diag_unit_before_source_tools(self):
        import prepare
        from tools.compiler_cycle import cache as cc_cache

        class StopAfterStaging(Exception):
            pass

        root = self.directory()
        for rel in ('compiler/hirsel-core-diag', 'compiler/hirsel-cli-args',
                    'compiler/hirsel-read-source', 'tools/self-hosting'):
            (root / rel).mkdir(parents=True)

        def fake_stage_diag(r):
            cat = Path(r) / 'tools/buck2/toolchains/core-diag-catalogue.dat'
            cat.parent.mkdir(parents=True, exist_ok=True)
            cat.write_bytes(b'cat')
            unit = Path(r) / 'compiler/hirsel-cli-args/diag_data.hirsel'
            unit.write_bytes(b'pub fn data() -> u64 { 1 }\n')
            return cat

        def fake_stage_source_tools(r):
            unit = Path(r) / 'compiler/hirsel-cli-args/diag_data.hirsel'
            if not unit.is_file():
                raise FileNotFoundError(str(unit))
            (Path(r) / 'staged.ok').write_bytes(unit.read_bytes())
            return {}

        diag_unit = root / 'compiler/hirsel-cli-args/diag_data.hirsel'
        self.assertFalse(diag_unit.exists())
        with patch.object(prepare, 'ROOT', root), \
             patch.object(cc_cache, 'stage_diag_catalogue', side_effect=fake_stage_diag), \
             patch.object(cc_cache, 'stage_source_tools', side_effect=fake_stage_source_tools), \
             patch.object(prepare.bootstrap_config_exporter, 'prepare_exporter', return_value=root / 'exp'), \
             patch.object(prepare.bootstrap, 'prepare_client', side_effect=StopAfterStaging):
            with self.assertRaises(StopAfterStaging):
                prepare.configure(root / '.buck2', -1, True, root / 'projections.json')
        self.assertTrue(diag_unit.is_file())
        self.assertEqual((root / 'staged.ok').read_bytes(), diag_unit.read_bytes())


if __name__ == '__main__':
    unittest.main()
