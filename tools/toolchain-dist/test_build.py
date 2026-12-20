#!/usr/bin/env python3
"""Check release build record ordering during bundle assembly."""

import hashlib
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader
import json
import os
from pathlib import Path
import struct
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import product

MAGIC = b"HIRSEL-REL-TAG\0\x01"
EMPTY = MAGIC + bytes(128)


spec = spec_from_loader('dist_build', SourceFileLoader('dist_build', str(Path(__file__).with_name('build'))))
build = module_from_spec(spec)
with (patch.object(product, 'load', return_value={'hosts': {}}),
      patch.object(product, 'host_target', return_value='x86_64-unknown-linux-gnu')):
    spec.loader.exec_module(build)


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def elf(sections):
    """A little-endian ELF64 image of `(name, flags, payload)` sections."""
    names = b'\0' + b''.join(name + b'\0' for name, _, _ in sections) + b'.shstrtab\0'
    body, headers, cursor, name_at = b'', [bytes(64)], 64, 1
    for name, flags, payload in sections:
        headers.append(struct.pack('<IIQQQQIIQQ', name_at, 1, flags, 0, cursor, len(payload), 0, 0, 1, 0))
        body, cursor, name_at = body + payload, cursor + len(payload), name_at + len(name) + 1
    headers.append(struct.pack('<IIQQQQIIQQ', name_at, 3, 0, 0, cursor, len(names), 0, 0, 1, 0))
    header = bytearray(64)
    header[:6] = b'\x7fELF\x02\x01'
    struct.pack_into('<Q', header, 0x28, cursor + len(names))
    struct.pack_into('<HHH', header, 0x3A, 64, len(headers), len(headers) - 1)
    return bytes(header) + body + names + b''.join(headers)


ALLOC = 0x2


class BuildRecordTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        work = cls.enterClassContext(tempfile.TemporaryDirectory())
        cls.images = build.release_images(Path(work))

    def test_stamp_preserves_the_original_inode_and_refuses_a_second_stamp(self):
        with tempfile.TemporaryDirectory() as raw:
            compiler = Path(raw) / 'hirsel'
            image = elf([(b'.rodata', ALLOC, EMPTY), (b'.hirsel_host', 0, EMPTY * 2)])
            compiler.write_bytes(image)
            compiler.chmod(0o555)
            original = compiler.with_name('original')
            original.hardlink_to(compiler)
            build.stamp(self.images, compiler, 'v1.2.3', darwin=False)
            self.assertEqual(original.read_bytes(), image)
            self.assertEqual(compiler.stat().st_mode & 0o777, 0o555)
            stamped = image.replace(EMPTY, MAGIC + b'1.2.3'.ljust(128, b'\0'), 1)
            self.assertEqual(compiler.read_bytes(), stamped)
            with self.assertRaises(build.subprocess.CalledProcessError):
                build.stamp(self.images, compiler, 'v1.2.4', darwin=False)
            self.assertEqual(compiler.read_bytes(), stamped)

    def test_stamped_compiler_sees_release_version_before_each_command(self):
        # A cross bundle's commands run on the x86_64 builder: the AArch64
        # compiler cannot execute on the build host (Exec format error).
        cases = [(signed_docs, cross) for signed_docs in (False, True) for cross in (False, True)]
        for signed_docs, cross in cases:
            with (self.subTest(signed_docs=signed_docs, cross=cross),
                  tempfile.TemporaryDirectory() as raw, tempfile.TemporaryDirectory() as host):
                output = Path(raw)
                compiler = output / 'hirsel'
                compiler.write_bytes(elf([(b'.rodata', ALLOC, EMPTY)]))
                builder = Path(host) / 'hirsel' if cross else None
                target = 'aarch64-unknown-linux-gnu' if cross else build.HOST_TARGET
                helpers = output / 'libexec/hirsel'
                helpers.mkdir(parents=True)
                reader = helpers / 'hirsel-read-source'
                payload = target.encode()
                reader.write_bytes(payload)
                reader.chmod(0o500)
                wire = struct.pack('<Q16sQ', 16, b'hirsel.worker.v1', len(payload)) + payload
                (helpers / f'hirsel-read-source.{target}.pin').write_bytes(hashlib.sha256(wire).digest())
                precompile = helpers / 'hirsel-precompile'
                precompile.touch()
                precompile.chmod(0o755)
                record_path = output / 'hirsel-build.json'
                docs = output / 'share/hirsel/docs/manifest.v1'
                pack = output / 'core-packages/platform/release.hpack'
                notices = output / 'notices/manifest.json'
                commands = []

                launch = build.subprocess.run

                def run(arguments, **_kwargs):
                    if arguments[0] == self.images:
                        return launch(arguments, **_kwargs)
                    executable, command, prefix, *rest = arguments
                    self.assertEqual((executable, prefix), (builder or compiler, output))
                    if command == 'platform-pack':
                        # The pack is the bundle's target's, whichever compiler builds it.
                        self.assertEqual(rest[1:3], ['--target', target], rest)
                    image = compiler.read_bytes()
                    slot = image.index(MAGIC)
                    version = image[slot + len(MAGIC):slot + len(EMPTY)].rstrip(b'\0').decode('ascii')
                    self.assertEqual(version, '0.0.0-local')
                    self.assertEqual(json.loads(record_path.read_text())['version'], version)
                    commands.append(command)
                    if command == 'toolchain-docs':
                        docs.parent.mkdir(parents=True)
                        docs.write_bytes(b'docs')
                    elif command == 'platform-pack':
                        pack.parent.mkdir(parents=True)
                        pack.write_bytes(b'pack')
                    else:
                        self.fail(f'unexpected compiler command {command}')

                def collect(*_args):
                    self.assertTrue(pack.is_file())
                    self.assertNotIn(record_path.name, build.notices.file_inventory(output))
                    notices.parent.mkdir()
                    notices.write_bytes(b'notices')
                    return {'files': build.notices.file_inventory(output)}

                with (patch.object(build.subprocess, 'run', side_effect=run),
                      patch.object(build.subprocess, 'check_output', side_effect=['a' * 40, '']),
                      patch.object(build, 'inventory_at', return_value={}),
                      patch.object(build.notices, 'collect', side_effect=collect)):
                    build.manifest(output, 'v0.0.0-local', 'off', None, images=self.images, linux_only=True,
                                   target=target,
                                   builder=builder,
                                   docs_signing_key=output / 'signing-key' if signed_docs else None)

                self.assertEqual(commands, ['toolchain-docs', 'platform-pack'] if signed_docs else ['platform-pack'])
                self.assertEqual(precompile.stat().st_mode & 0o777, 0o555)
                record = json.loads(record_path.read_text())
                self.assertEqual(record['version'], record['embedded_version'])
                self.assertTrue(record['linux_only'])
                self.assertEqual(record['hirsel_sha256'], sha256(compiler))
                self.assertEqual(record['notices_sha256'], sha256(notices))
                packed = json.dumps({'platform/release.hpack': sha256(pack)}, separators=(',', ':')).encode()
                self.assertEqual(record['core_packages_sha256'], hashlib.sha256(packed).hexdigest())
                self.assertEqual(record.get('docs_manifest_sha256'), sha256(docs) if signed_docs else None)

    def test_witness_skips_foreign_target_without_executing_compiler(self):
        with tempfile.TemporaryDirectory() as raw:
            output = Path(raw) / 'dist'
            output.mkdir()
            (output / 'hirsel').write_bytes(b'aarch64 elf')
            with (patch.object(build, 'relocation_witness', side_effect=AssertionError('must not run')),
                  patch.object(build.compute_smoke, 'check', side_effect=AssertionError('must not run')),
                  patch.object(build.subprocess, 'run', side_effect=AssertionError('must not run')),
                  patch.object(build.subprocess, 'check_output', side_effect=AssertionError('must not run'))):
                build.witness(output, 'aarch64-unknown-linux-gnu')
            self.assertEqual((output / 'hirsel').read_bytes(), b'aarch64 elf')

    def test_witness_runs_on_native_target(self):
        with tempfile.TemporaryDirectory() as raw:
            output = Path(raw) / 'dist'
            (output / 'core-packages').mkdir(parents=True)
            (output / 'hirsel').write_bytes(b'native elf')
            seen = []

            def fake_relocation(compiler, work, env):
                self.assertEqual(compiler.name, 'hirsel')
                self.assertNotIn('QEMU_LD_PREFIX', env)
                seen.append(('relocation', compiler.exists(), work.exists()))
                return []

            def fake_compute(compiler, work):
                self.assertEqual(compiler.name, 'hirsel')
                seen.append(('compute', compiler.exists(), work.exists()))

            with (patch.object(build, 'relocation_witness', side_effect=fake_relocation),
                  patch.object(build, 'baseline_cpu', return_value=None),
                  patch.object(build.compute_smoke, 'check', side_effect=fake_compute)):
                build.witness(output, build.HOST_TARGET)

            self.assertEqual(seen, [('relocation', True, True), ('compute', True, True)])
            self.assertTrue((output / 'hirsel').is_file())
            self.assertTrue((output / 'core-packages').is_dir())

    def test_main_cross_build_succeeds_without_qemu_ld_prefix_and_skips_local_witness(self):
        hosts = {
            'x86_64-unknown-linux-gnu': {'platform': 'Linux-x86_64'},
            'aarch64-unknown-linux-gnu': {'platform': 'Linux-aarch64'},
        }
        with tempfile.TemporaryDirectory() as raw:
            output = Path(raw) / 'dist-arm64'
            builder_bin = Path(raw) / 'host-hirsel'
            builder_bin.write_bytes(b'host')
            env = {k: v for k, v in os.environ.items() if k not in ('QEMU_LD_PREFIX', 'QEMU_SET_ENV')}
            env['RELEASE_TAG'] = 'v0.0.0-local'
            manifest_calls = []

            def fake_build(mode, out, options, work, *, linux_only=False):
                out.mkdir(parents=True)
                (out / 'hirsel').write_bytes(b'aarch64 elf')

            def fake_manifest(out, release_tag, mode, fdata, **kwargs):
                manifest_calls.append((out, release_tag, mode, fdata, kwargs))

            argv = ['build', '--linux-target', 'aarch64-unknown-linux-gnu', '--linux-only', '--output', str(output)]
            with (patch.dict(sys.modules, {'darwin_host': SimpleNamespace(TARGET='aarch64-apple-darwin')}),
                  patch.dict(build.PRODUCT, {'hosts': hosts}),
                  patch.dict(os.environ, env, clear=True),
                  patch.object(sys, 'argv', argv),
                  patch.object(build.subprocess, 'run') as mock_run,
                  patch.object(build, 'release_images', return_value=self.images),
                  patch.object(build, 'build', side_effect=fake_build),
                  patch.object(build, 'builder_compiler', return_value=builder_bin) as mock_builder,
                  patch.object(build, 'manifest', side_effect=fake_manifest),
                  patch.object(build, 'relocation_witness', side_effect=AssertionError('must not run')),
                  patch.object(build.compute_smoke, 'check', side_effect=AssertionError('must not run'))):
                build.main()

            mock_run.assert_called_once()
            self.assertEqual(mock_run.call_args.args[0], ['python3', 'tools/buck2/prepare.py'])
            mock_builder.assert_called_once()
            self.assertEqual(len(manifest_calls), 1)
            out, tag, mode, fdata, kwargs = manifest_calls[0]
            self.assertEqual((out, tag, mode, fdata), (output.resolve(), 'v0.0.0-local', 'off', None))
            self.assertEqual(kwargs['target'], 'aarch64-unknown-linux-gnu')
            self.assertEqual(kwargs['builder'], builder_bin)
            self.assertTrue(kwargs['linux_only'])

    def test_main_native_build_runs_witness(self):
        hosts = {
            'x86_64-unknown-linux-gnu': {'platform': 'Linux-x86_64'},
            'aarch64-unknown-linux-gnu': {'platform': 'Linux-aarch64'},
        }
        with tempfile.TemporaryDirectory() as raw:
            output = Path(raw) / 'dist-x86_64'
            env = {k: v for k, v in os.environ.items() if k not in ('QEMU_LD_PREFIX', 'QEMU_SET_ENV')}
            env['RELEASE_TAG'] = 'v0.0.0-local'
            argv = ['build', '--linux-target', build.HOST_TARGET, '--linux-only', '--output', str(output)]
            with (patch.dict(sys.modules, {'darwin_host': SimpleNamespace(TARGET='aarch64-apple-darwin')}),
                  patch.dict(build.PRODUCT, {'hosts': hosts}),
                  patch.dict(os.environ, env, clear=True),
                  patch.object(sys, 'argv', argv),
                  patch.object(build.subprocess, 'run'),
                  patch.object(build, 'release_images', return_value=self.images),
                  patch.object(build, 'build'),
                  patch.object(build, 'builder_compiler', side_effect=AssertionError('native uses output/hirsel')),
                  patch.object(build, 'manifest') as mock_manifest,
                  patch.object(build, 'witness') as mock_witness):
                build.main()

            mock_manifest.assert_called_once()
            self.assertEqual(mock_manifest.call_args.kwargs['target'], build.HOST_TARGET)
            self.assertIsNone(mock_manifest.call_args.kwargs['builder'])
            mock_witness.assert_called_once_with(output.resolve(), build.HOST_TARGET)


if __name__ == '__main__':
    unittest.main()
