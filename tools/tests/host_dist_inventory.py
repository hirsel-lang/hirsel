#!/usr/bin/env python3
"""Signed host payload and serving worker laws."""
import base64
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools/toolchain-dist'))


from fixtures.synthetic_releases import store_companions


class HostProduct(unittest.TestCase):
    def test_synthetic_archives_conform_to_the_release_signer(self):
        from fixtures.synthetic_releases import write_release
        from product import load
        from release_record import targets

        with tempfile.TemporaryDirectory() as work:
            directory = Path(work)
            write_release(directory, "1.0.0")
            for target in load()["hosts"]:
                with self.subTest(target=target):
                    asset = directory / f"hirsel-v1.0.0-{target}.tar.gz"
                    self.assertEqual(targets(asset, "v1.0.0", "0" * 40, target), [target])
                    with tarfile.open(asset) as archive:
                        manifest = json.load(archive.extractfile("hirsel-host.json"))
                    roles = manifest["roles"]
                    self.assertEqual(set(roles), {"platform", "ingress", "serving-pack", "certificates",
                                                  "fleet", "storage", "assembly"})
                    self.assertEqual(roles["serving-pack"], ["libexec/hirsel/pack_host"])
                    self.assertEqual(roles["certificates"], ["libexec/hirsel/certs_host"])
                    required = {
                        "assembly": ["hirsel", "bin/ld.lld"],
                        "platform": ["libexec/hirsel/pin_reader"],

                        "fleet": ["libexec/hirsel/fleet_ask", "libexec/hirsel/fleet_redeem", "core-packages/fleet_kernel-1.hpkg"],
                        "storage": ["libexec/hirsel/" + name for name in
                                    ("store_tool", "store_seal", "store_open", "store_desk",
                                     "store_retain", "bucket_tool", "bucket_open")],
                    }
                    for role, paths in required.items():
                        self.assertFalse(set(paths) - set(roles[role]), (target, role, paths))
                    if target.endswith("-linux-gnu"):
                        self.assertEqual(manifest["linux_floor"]["glibc"], "2.28")
                    else:
                        self.assertIsNone(manifest["linux_floor"])

    def test_release_record_refuses_oversized_and_truncated_host_archives(self):
        from fixtures.synthetic_releases import write_release
        import release_record

        target = "x86_64-unknown-linux-gnu"
        with tempfile.TemporaryDirectory() as work:
            directory = Path(work)
            write_release(directory, "1.0.0", targets=[target], inventory_members=1)
            asset = directory / f"hirsel-v1.0.0-{target}.tar.gz"

            def read():
                return release_record.targets(asset, "v1.0.0", "0" * 40, target)

            raw = gzip.decompress(asset.read_bytes())
            with tarfile.open(asset) as tar:
                entries = tar.getmembers()
                end = tar.offset
            limits = {
                "MAX_HOST_ARCHIVE_BYTES": (asset.stat().st_size, "compressed host archive"),
                "MAX_HOST_EXPANDED_BYTES": (len(raw), "expanded host archive"),
                "MAX_HOST_MEMBERS": (len(entries), "member count"),
                "MAX_HOST_MEMBER_BYTES": (max(e.size for e in entries), "host member"),
                "MAX_HOST_HEADER_BYTES": (max(e.offset_data - e.offset for e in entries), "headers"),
                "MAX_HOST_PATH_BYTES": (sum(len(e.name) + len(e.linkname) for e in entries), "inventory paths"),
            }
            with patch.multiple(release_record, **{k: v[0] for k, v in limits.items()}):
                self.assertEqual(read(), [target])
            for key, (limit, message) in limits.items():
                with self.subTest(key=key), patch.object(release_record, key, limit - 1):
                    with self.assertRaisesRegex(ValueError, message):
                        read()
            for tail in (b"", bytes(512), bytes(1023), bytes(1024) + b"x"):
                asset.write_bytes(gzip.compress(raw[:end] + tail))
                with self.assertRaisesRegex(ValueError, "tar end marker"):
                    read()

            asset.write_bytes(gzip.compress(raw[:end] + b"x" + bytes(1023)))
            with self.assertRaisesRegex(ValueError, "invalid host tar header"):
                read()

    def test_release_record_refuses_incomplete_host_payload(self):
        from product import HOST_INVENTORY, host_inventory, load, runtime_flavour, runtime_slots
        from release_record import targets

        product = load()
        for target in ('x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'):
            with self.subTest(target=target), tempfile.TemporaryDirectory() as work:
                link = f'link/{target}.json'
                helper = f'runtime/{target}/fixture/hirsel-exec-helper'
                rows = []
                for slot, config in runtime_slots(product, target).items():
                    observation, record, embedded = runtime_flavour(config)
                    rows.append(dict(target=target, observation=observation, record=record,
                                     embedded=embedded, path=f'runtime/{target}/{slot}.a'))
                registration = dict(links={target: link}, exec_helpers={target: helper}, runtimes=rows)
                files = {path: 0o755 for paths in product['host_payload'].values() for path in paths}
                files.update(store_companions(target))
                files.update({row['path']: 0o644 for row in rows})
                kit_file = f'link/kit/{target}/crt1.o'
                files.update({link: 0o644, helper: 0o755, kit_file: 0o644,
                              product['hosts'][target]['llvm_library']: 0o644})
                link_record = dict(target=target, args=[kit_file], native_foreign=None, system={})
                manifest = host_inventory(product, target, files, registration, link_record)
                for companion in store_companions(target):
                    missing = files.copy()
                    del missing[companion]
                    with self.assertRaisesRegex(ValueError, 'missing'):
                        host_inventory(product, target, missing, registration, link_record)
                pack = 'libexec/hirsel/pack_host'
                self.assertEqual(manifest['roles']['serving-pack'], [pack])
                self.assertIn(helper, manifest['roles']['assembly'])
                self.assertIn(kit_file, manifest['roles']['assembly'])
                release = Path(work) / 'asset.tar.gz'
                build = dict(version='1.0.0', commit='a' * 40, patch_sha256=hashlib.sha256(b'').hexdigest())

                def write(excluded=(), inventory=manifest, alias=None):
                    documents = {'hirsel-core-toolchain.json': registration, 'hirsel-build.json': build,
                                 link: link_record, HOST_INVENTORY: inventory}
                    with tarfile.open(release, 'w:gz') as archive:
                        for path, mode in (files | {name: 0o644 for name in documents if name not in files}).items():
                            if path in excluded:
                                continue
                            data = json.dumps(documents[path]).encode() if path in documents else path.encode()
                            if alias and path == alias[0]:
                                data = alias[1].encode()
                            entry = tarfile.TarInfo(path)
                            entry.mode, entry.size = mode, len(data)
                            archive.addfile(entry, io.BytesIO(data))

                write()
                self.assertEqual(targets(release, 'v1.0.0', 'a' * 40, target), [target])
                for alias in [('bin/ld.lld', 'hirsel'), (helper, pack)]:
                    write(alias=alias)
                    with self.assertRaisesRegex(ValueError, 'overlapping host assembly'):
                        targets(release, 'v1.0.0', 'a' * 40, target)
                # fleet_sim, fleet_dev, prof, prof-image and explain: the CLI starts them from the installation.
                for path in (pack, kit_file, 'libexec/hirsel/fleet_link', 'libexec/hirsel/fleet_redeem', 'libexec/hirsel/certs_host',
                             'libexec/hirsel/fleet_sim', 'libexec/hirsel/fleet_dev', 'libexec/hirsel/prof',
                             'libexec/hirsel/prof-image', 'libexec/hirsel/explain'):
                    write(excluded=(path,))
                    with self.assertRaisesRegex(ValueError, 'missing'):
                        targets(release, 'v1.0.0', 'a' * 40, target)
                aliased = dict(manifest, roles=dict(manifest['roles'], **{'serving-pack': [pack, 'hirsel']}))
                write(inventory=aliased)
                with self.assertRaisesRegex(ValueError, 'differs from its declared host inventory'):
                    targets(release, 'v1.0.0', 'a' * 40, target)

    def test_docs_sidecar_release_prefix_and_homebrew_libexec_parity(self):
        from archive_members import pack as pack_cached
        from fixtures.synthetic_releases import fixture_host
        from product import (DOCS_MANIFEST, DOCS_PREFIX, HOST_INVENTORY, load,
                             verify_docs_sidecar_at)
        from release_record import targets

        product = load()
        target = 'x86_64-unknown-linux-gnu'
        tag = 'v1.0.0'
        commit = 'b' * 40
        compiler_bytes = b'#!/bin/sh\necho hirsel 1.0.0\n'
        compiler_sha = hashlib.sha256(compiler_bytes).hexdigest()

        def make_sidecar(manifest_tag=tag, manifest_commit=commit, manifest_compiler=compiler_sha):
            blobs = {
                'index.zst': b'synthetic-zstd-index',
                'sections/guides.zst': b'synthetic-zstd-guides',
                'sections/specs.zst': b'synthetic-zstd-specs',
                'sections/rules.zst': b'synthetic-zstd-rules',
                'sections/symbols.zst': b'synthetic-zstd-symbols',
            }

            def blob_meta(path):
                data = blobs[path]
                return dict(
                    path=path,
                    sha256=hashlib.sha256(data).hexdigest(),
                    compressed_bytes=len(data),
                    uncompressed_bytes=len(data) * 2,
                )

            payload = json.dumps(dict(
                schema=1,
                tag=manifest_tag,
                commit=manifest_commit,
                compiler_sha256=manifest_compiler,
                index=blob_meta('index.zst'),
                sections=[
                    dict(id=sid, title=sid.title(), blob=blob_meta(f'sections/{sid}.zst'))
                    for sid in ('guides', 'specs', 'rules', 'symbols')
                ],
                max_entry_bytes=16 * 1024 * 1024,
                max_total_bytes=64 * 1024 * 1024,
            ), separators=(',', ':')).encode()
            envelope = json.dumps(dict(
                key_id='0' * 64,
                payload=base64.b64encode(payload).decode('ascii'),
                signature='AA==',
            ), separators=(',', ':')).encode()
            files = {DOCS_MANIFEST: envelope}
            for rel, data in blobs.items():
                files[f'{DOCS_PREFIX}/{rel}'] = data
            return files, hashlib.sha256(envelope).hexdigest()

        with tempfile.TemporaryDirectory() as work:
            root = Path(work)
            prefix = root / 'prefix'
            inventory, registered, host_files, recipe = fixture_host(product, target)
            sidecar_files, manifest_sha = make_sidecar()
            build = dict(
                version='1.0.0',
                embedded_version='1.0.0',
                commit=commit,
                patch_sha256=hashlib.sha256(b'').hexdigest(),
                hirsel_sha256=compiler_sha,
                docs_manifest_sha256=manifest_sha,
            )
            registration = dict(
                version=12, platform={},
                prepared={},
                products={name: f'products/{name}' for name in ('core', 'std')},
                **registered,
            )

            def write_prefix(dest, *, docs_map=sidecar_files, build_doc=build):
                if dest.exists():
                    shutil.rmtree(dest)
                dest.mkdir(parents=True)
                for path, mode in host_files.items():
                    if path in ('hirsel', 'hirsel-core-toolchain.json'):
                        continue
                    data = (json.dumps(recipe).encode() if path == registered['links'][target]
                            else f'fixture {path}\n'.encode())
                    out = dest / path
                    out.parent.mkdir(parents=True, exist_ok=True)
                    out.write_bytes(data)
                    out.chmod(mode)
                (dest / 'hirsel').write_bytes(compiler_bytes)
                (dest / 'hirsel').chmod(0o755)
                (dest / 'hirsel-core-toolchain.json').write_text(json.dumps(registration))
                (dest / HOST_INVENTORY).write_text(json.dumps(inventory))
                (dest / 'hirsel-build.json').write_text(json.dumps(build_doc))
                for rel, data in docs_map.items():
                    out = dest / rel
                    out.parent.mkdir(parents=True, exist_ok=True)
                    out.write_bytes(data)
                    out.chmod(0o644)

            write_prefix(prefix)
            # Prefix passes pack-release's sidecar gate.
            verify_docs_sidecar_at(prefix, build, tag, compiler_sha)

            # Both cached archive_members.pack and plain tar preserve share/hirsel/docs/*
            # and pass release_record.targets().
            cached_archive = root / 'cached.tar.gz'
            pack_cached(prefix, cached_archive, root / 'cache', target)
            self.assertEqual(targets(cached_archive, tag, commit, target), [target])

            plain_archive = root / 'plain.tar.gz'
            with tarfile.open(plain_archive, 'w:gz') as archive:
                for path in sorted(prefix.rglob('*')):
                    if path.is_file():
                        archive.add(path, arcname='./' + path.relative_to(prefix).as_posix())
            self.assertEqual(targets(plain_archive, tag, commit, target), [target])

            # Simulate Homebrew `libexec.install Dir.children(".")` + `bin.install_symlink libexec/"hirsel"`.
            brew_root = root / 'homebrew'
            libexec = brew_root / 'Cellar/hirsel/1.0.0/libexec'
            libexec.mkdir(parents=True)
            with tarfile.open(cached_archive, 'r:gz') as archive:
                archive.extractall(libexec, filter='data')
            brew_bin = brew_root / 'bin'
            brew_bin.mkdir(parents=True)
            brew_symlink = brew_bin / 'hirsel'
            os.symlink('../Cellar/hirsel/1.0.0/libexec/hirsel', brew_symlink)
            resolved_root = brew_symlink.resolve().parent
            self.assertEqual(resolved_root, libexec.resolve())
            verify_docs_sidecar_at(resolved_root, build, tag, compiler_sha)
            for rel in sidecar_files:
                self.assertTrue((resolved_root / rel).is_file())
                self.assertFalse((resolved_root / rel).is_symlink())

            # Negative cases: missing manifest, tampered blob, stray file, symlink, unrecorded sidecar, tag mismatch.
            missing_manifest = {k: v for k, v in sidecar_files.items() if k != DOCS_MANIFEST}
            write_prefix(root / 'bad-missing', docs_map=missing_manifest)
            with self.assertRaisesRegex(ValueError, 'manifest.v1 is missing'):
                verify_docs_sidecar_at(root / 'bad-missing', build, tag, compiler_sha)

            tampered_blob = dict(sidecar_files)
            tampered_blob[f'{DOCS_PREFIX}/sections/guides.zst'] = b'corrupted-zstd-guides'
            write_prefix(root / 'bad-blob', docs_map=tampered_blob)
            with self.assertRaisesRegex(ValueError, 'differs from manifest'):
                verify_docs_sidecar_at(root / 'bad-blob', build, tag, compiler_sha)
            bad_archive = root / 'bad-blob.tar.gz'
            pack_cached(root / 'bad-blob', bad_archive, root / 'cache', target)
            with self.assertRaisesRegex(ValueError, 'differs from manifest'):
                targets(bad_archive, tag, commit, target)

            stray = dict(sidecar_files)
            stray[f'{DOCS_PREFIX}/stray.txt'] = b'unlisted'
            write_prefix(root / 'bad-stray', docs_map=stray)
            with self.assertRaisesRegex(ValueError, 'unlisted sidecar files'):
                verify_docs_sidecar_at(root / 'bad-stray', build, tag, compiler_sha)

            write_prefix(root / 'bad-symlink')
            index_path = root / 'bad-symlink' / DOCS_PREFIX / 'index.zst'
            decoy = root / 'decoy.zst'
            decoy.write_bytes(index_path.read_bytes())
            index_path.unlink()
            os.symlink(decoy, index_path)
            with self.assertRaisesRegex(ValueError, 'must not be a symlink'):
                verify_docs_sidecar_at(root / 'bad-symlink', build, tag, compiler_sha)

            unrecorded_build = {k: v for k, v in build.items() if k != 'docs_manifest_sha256'}
            write_prefix(root / 'bad-unrecorded', build_doc=unrecorded_build)
            with self.assertRaisesRegex(ValueError, 'without docs_manifest_sha256'):
                verify_docs_sidecar_at(root / 'bad-unrecorded', unrecorded_build, tag, compiler_sha)

            wrong_tag_files, wrong_tag_sha = make_sidecar(manifest_tag='v2.0.0')
            wrong_tag_build = dict(build, docs_manifest_sha256=wrong_tag_sha)
            write_prefix(root / 'bad-tag', docs_map=wrong_tag_files, build_doc=wrong_tag_build)
            with self.assertRaisesRegex(ValueError, 'differs from release'):
                verify_docs_sidecar_at(root / 'bad-tag', wrong_tag_build, tag, compiler_sha)

    def test_direct_helper_staging_and_inventory(self):
        import product as product_mod
        from product import host_inventory, load, runtime_flavour, runtime_slots
        import stat
        import toolchain_programs

        repo_root = Path(__file__).resolve().parents[2]
        with tempfile.TemporaryDirectory() as work:
            tmp = Path(work)
            shell = tmp / 'hirsel-target-shell'
            shell_bytes = b'fake-empty-shell'
            shell.write_bytes(shell_bytes)
            shell.chmod(0o444)
            shell_sha = hashlib.sha256(shell_bytes).hexdigest()

            driver = tmp / 'direct-driver'
            driver_bytes = b'fake-direct-driver'
            driver.write_bytes(driver_bytes)
            driver.chmod(0o555)
            driver_sha = hashlib.sha256(driver_bytes).hexdigest()

            lld = tmp / 'ld.lld'
            lld_bytes = b'fake-static-lld'
            lld.write_bytes(lld_bytes)
            lld.chmod(0o555)
            lld_sha = hashlib.sha256(lld_bytes).hexdigest()

            descriptor = '11' * 32
            out = tmp / 'prefix/libexec/hirsel/dev-control'

            # Unverified Direct helpers stay refused on Darwin.
            with patch.object(toolchain_programs, '_DIRECT_HELPERS', ('dev-control', 'unverified-helper')):
                with self.assertRaisesRegex(ValueError, 'not verified on Darwin'):
                    toolchain_programs.stage_direct_helper(
                        'unverified-helper', 'aarch64-apple-darwin', repo_root, out,
                        driver=driver, driver_sha256=driver_sha,
                        shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                        lld=lld, lld_sha256=lld_sha,
                    )
            self.assertFalse(out.exists())

            # Darwin dev-control requires pinned lld + lld_sha256 and descriptor == shell_sha256.
            with self.assertRaisesRegex(ValueError, 'requires lld and lld_sha256'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'aarch64-apple-darwin', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                )
            with self.assertRaisesRegex(ValueError, 'descriptor == shell_sha256'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'aarch64-apple-darwin', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                    lld=lld, lld_sha256=lld_sha,
                )
            with self.assertRaisesRegex(ValueError, 'Darwin linker.*digest'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'aarch64-apple-darwin', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                    lld=lld, lld_sha256='55' * 32,
                )
            lld.chmod(0o755)
            with self.assertRaisesRegex(ValueError, 'writable'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'aarch64-apple-darwin', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                    lld=lld, lld_sha256=lld_sha,
                )
            lld.chmod(0o555)
            sym_lld = tmp / 'sym-lld'
            sym_lld.symlink_to(lld)
            with self.assertRaisesRegex(ValueError, 'symlink'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'aarch64-apple-darwin', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                    lld=sym_lld, lld_sha256=lld_sha,
                )
            # Linux targets refuse unexpected Darwin linker arguments.
            with self.assertRaisesRegex(ValueError, 'does not accept lld'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                    lld=lld, lld_sha256=lld_sha,
                )

            # Unknown helper, wrong digests, writable driver, and symlinked shell refuse.
            with self.assertRaisesRegex(ValueError, 'unknown direct helper'):
                toolchain_programs.stage_direct_helper(
                    'no-such-helper', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                )
            with self.assertRaisesRegex(ValueError, 'driver.*digest'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256='22' * 32,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                )
            with self.assertRaisesRegex(ValueError, 'shell.*digest'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256='33' * 32, descriptor=descriptor,
                )
            driver.chmod(0o755)
            with self.assertRaisesRegex(ValueError, 'writable'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                )
            driver.chmod(0o555)
            sym_shell = tmp / 'sym-shell'
            sym_shell.symlink_to(shell)
            with self.assertRaisesRegex(ValueError, 'symlink'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=driver, driver_sha256=driver_sha,
                    shell=sym_shell, shell_sha256=shell_sha, descriptor=descriptor,
                )
            sym_driver = tmp / 'sym-driver'
            sym_driver.symlink_to(driver)
            with self.assertRaisesRegex(ValueError, 'symlink'):
                toolchain_programs.stage_direct_helper(
                    'dev-control', 'x86_64-unknown-linux-gnu', repo_root, out,
                    driver=sym_driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                )
            self.assertFalse(out.exists())

            # Successful staging invokes the pinned driver directly (never NativeBuildCache)
            # and records the single-inventory member row on all three hosts.
            target_images = {
                'x86_64-unknown-linux-gnu': b'\x7fELF\x02\x01' + bytes(12) + b'\x3e\x00' + bytes(64),
                'aarch64-unknown-linux-gnu': b'\x7fELF\x02\x01' + bytes(12) + b'\xb7\x00' + bytes(64),
                'aarch64-apple-darwin': b'\xcf\xfa\xed\xfe' + bytes(64),
            }
            for target, fake_image in target_images.items():
                target_out = tmp / target / 'prefix/libexec/hirsel/dev-control'
                fake_sha = hashlib.sha256(fake_image).hexdigest()
                inv_path = tmp / target / 'state/inventories' / f'{"ab" * 32}.json'
                inv_path.parent.mkdir(parents=True, mode=0o700)
                inv_path.write_text(json.dumps([
                    {'path': 'libexec/hirsel/prof-image', 'kind': 'file', 'executable': 0o111, 'sha256': '44' * 32},
                ]))
                gen_path = tmp / target / 'state/generation.json'
                gen_path.write_text(json.dumps({'tag': 'v1.0.0', 'inventory': '00' * 32}))

                seen = {}
                def fake_run(cmd, *, input, capture_output, payload=fake_image, is_mac=(target == 'aarch64-apple-darwin')):
                    seen['cmd'] = cmd
                    seen['stdin'] = input
                    class Res:
                        returncode = 0
                        stdout = b'fake-arm64-macho-obj' if is_mac else payload
                        stderr = b''
                    return Res()

                kwargs = dict(
                    driver=driver, driver_sha256=driver_sha,
                    shell=shell, shell_sha256=shell_sha,
                    descriptor=shell_sha if target == 'aarch64-apple-darwin' else descriptor,
                    inventory=inv_path, generation=gen_path,
                )
                if target == 'aarch64-apple-darwin':
                    kwargs.update(lld=lld, lld_sha256=lld_sha)

                with patch.dict(os.environ, {'HIRSEL_CACHE_DIR': '/nonexistent-s5-no-cache'}), \
                     patch('tools.compiler_cycle.session.BWRAP', driver), \
                     patch.object(toolchain_programs, 'subprocess', run=fake_run), \
                     patch.object(toolchain_programs, '_verify_elf') as mock_elf, \
                     patch.object(toolchain_programs, '_darwin_link_macho', return_value=fake_image) as mock_link, \
                     patch.object(toolchain_programs, '_darwin_verify_macho') as mock_macho:
                    record = toolchain_programs.stage_direct_helper(
                        'dev-control', target, repo_root, target_out, **kwargs,
                    )
                if target == 'aarch64-apple-darwin':
                    mock_link.assert_called_once_with(b'fake-arm64-macho-obj', shell_bytes, lld, lld_sha256=lld_sha, root=repo_root)
                    mock_macho.assert_called_once()
                    mock_elf.assert_not_called()
                    self.assertEqual(record['lld_sha256'], lld_sha)
                else:
                    mock_elf.assert_called_once_with(fake_image, target)
                    mock_link.assert_not_called()
                    mock_macho.assert_not_called()
                    self.assertNotIn('lld_sha256', record)
                self.assertEqual(record['sha256'], fake_sha)
                self.assertEqual(record['path'], 'libexec/hirsel/dev-control')
                self.assertEqual(target_out.read_bytes(), fake_image)
                self.assertEqual(stat.S_IMODE(target_out.stat().st_mode), 0o555)
                self.assertEqual(sorted(p.name for p in target_out.parent.iterdir()), ['dev-control'])
                self.assertIn('--unshare-all', seen['cmd'])
                self.assertIn('standalone', seen['cmd'])
                self.assertIn('UnixClient=/proc/self/fd/8', seen['cmd'])
                self.assertTrue(seen['stdin'].startswith(shell_bytes))
                inv_bytes = inv_path.read_bytes()
                rows = json.loads(inv_bytes)
                self.assertEqual([r['path'] for r in rows], ['libexec/hirsel/dev-control', 'libexec/hirsel/prof-image'])
                self.assertEqual(rows[0], {'path': 'libexec/hirsel/dev-control', 'kind': 'file', 'executable': 0o111, 'sha256': fake_sha})
                self.assertEqual(json.loads(gen_path.read_bytes())['inventory'], hashlib.sha256(inv_bytes).hexdigest())

            # host_inventory admits libexec/hirsel/dev-control in assembly on all three hosts
            # (enforcing executability) and refuses unverified Direct helpers on Darwin.
            product = load()
            for target in ('x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'aarch64-apple-darwin'):
                link = f'link/{target}.json'
                helper = f'runtime/{target}/fixture/hirsel-exec-helper'
                rt_rows = [dict(target=target, observation=obs, record=rec, embedded=emb,
                                path=f'runtime/{target}/{slot}.a')
                           for slot, cfg in runtime_slots(product, target).items()
                           for obs, rec, emb in (runtime_flavour(cfg),)]
                reg = dict(links={target: link}, exec_helpers={target: helper}, runtimes=rt_rows)
                files = {p: 0o755 for paths in product['host_payload'].values() for p in paths}
                files.update(store_companions(target))
                files.update({r['path']: 0o644 for r in rt_rows})
                kit_file = f'link/kit/{target}/crt1.o'
                files.update({link: 0o644, helper: 0o755, kit_file: 0o644,
                              product['hosts'][target]['llvm_library']: 0o644,
                              'libexec/hirsel/dev-control': 0o555})
                recipe = dict(target=target, args=[kit_file], native_foreign=None, system={})
                manifest = host_inventory(product, target, files, reg, recipe)
                self.assertIn('libexec/hirsel/dev-control', manifest['roles']['assembly'])
                files['libexec/hirsel/dev-control'] = 0o644
                with self.assertRaisesRegex(ValueError, 'not executable'):
                    host_inventory(product, target, files, reg, recipe)
                if target == 'aarch64-apple-darwin':
                    files['libexec/hirsel/dev-control'] = 0o555
                    files['libexec/hirsel/unverified-direct'] = 0o555
                    with patch.object(product_mod, 'DIRECT_HOST_PAYLOAD',
                                      ('libexec/hirsel/dev-control', 'libexec/hirsel/unverified-direct')):
                        with self.assertRaisesRegex(ValueError, 'not supported'):
                            host_inventory(product, target, files, reg, recipe)

    def test_direct_hirsel_lsp_inventory_and_notices(self):
        import notices
        from product import (
            DIRECT_HOST_INSTALLED_DIRS, direct_installed_paths, host_inventory,
            load, runtime_flavour, runtime_slots,
        )

        product = load()
        companions = direct_installed_paths(DIRECT_HOST_INSTALLED_DIRS['libexec/hirsel/hirsel-lsp'])
        self.assertIn('libexec/hirsel/std@1/std@1.capture', companions)
        self.assertIn('libexec/hirsel/std@1/src/hirsel.hcfg', companions)
        self.assertIn('libexec/hirsel/hcfg_schemas@1/hcfg_schemas@1.capture', companions)
        self.assertIn('libexec/hirsel/hcfg_schemas@1/src/pkg_v1.hirsel', companions)

        for target in ('x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'aarch64-apple-darwin'):
            link = f'link/{target}.json'
            helper = f'runtime/{target}/fixture/hirsel-exec-helper'
            rt_rows = [dict(target=target, observation=obs, record=rec, embedded=emb,
                            path=f'runtime/{target}/{slot}.a')
                       for slot, cfg in runtime_slots(product, target).items()
                       for obs, rec, emb in (runtime_flavour(cfg),)]
            reg = dict(links={target: link}, exec_helpers={target: helper}, runtimes=rt_rows)
            base_files = {p: 0o755 for paths in product['host_payload'].values() for p in paths}
            base_files.update(store_companions(target))
            base_files.update({r['path']: 0o644 for r in rt_rows})
            kit_file = f'link/kit/{target}/crt1.o'
            base_files.update({link: 0o644, helper: 0o755, kit_file: 0o644,
                               product['hosts'][target]['llvm_library']: 0o644})
            recipe = dict(target=target, args=[kit_file], native_foreign=None, system={})

            files = dict(base_files)
            files['libexec/hirsel/hirsel-lsp'] = 0o555
            for companion in companions:
                files[companion] = 0o444

            if target == 'aarch64-apple-darwin':
                with self.assertRaisesRegex(ValueError, 'not supported'):
                    host_inventory(product, target, files, reg, recipe)
                continue

            manifest = host_inventory(product, target, files, reg, recipe)
            self.assertIn('libexec/hirsel/hirsel-lsp', manifest['roles']['assembly'])
            # Companion data files are checked non-executable and stay out of assembly
            # so hirsel-distribution does not demand execute bits under libexec/hirsel.
            self.assertNotIn('libexec/hirsel/std@1/std@1.capture', manifest['roles']['assembly'])

            bad_mode = dict(files, **{'libexec/hirsel/hirsel-lsp': 0o644})
            with self.assertRaisesRegex(ValueError, 'not executable'):
                host_inventory(product, target, bad_mode, reg, recipe)

            exec_data = dict(files, **{'libexec/hirsel/std@1/std@1.capture': 0o555})
            with self.assertRaisesRegex(ValueError, 'must not be executable'):
                host_inventory(product, target, exec_data, reg, recipe)

            missing_companion = dict(files)
            del missing_companion['libexec/hirsel/hcfg_schemas@1/src/pkg_v1.hirsel']
            with self.assertRaisesRegex(ValueError, 'missing installed directory file'):
                host_inventory(product, target, missing_companion, reg, recipe)

            extra_companion = dict(files, **{'libexec/hirsel/std@1/src/stray.hirsel': 0o444})
            with self.assertRaisesRegex(ValueError, 'unexpected file'):
                host_inventory(product, target, extra_companion, reg, recipe)

            orphan_companion = dict(base_files, **{'libexec/hirsel/std@1/std@1.capture': 0o444})
            with self.assertRaisesRegex(ValueError, 'without direct helper'):
                host_inventory(product, target, orphan_companion, reg, recipe)

            sources, _ = notices.notice_sources(target)
            self.assertEqual(notices.classify('libexec/hirsel/hirsel-lsp', sources), 'libexec/hirsel/hirsel-lsp')
            for companion in companions:
                expected_class = ('libexec/hirsel/std@1/*' if companion.startswith('libexec/hirsel/std@1/')
                                  else 'libexec/hirsel/hcfg_schemas@1/*')
                self.assertEqual(notices.classify(companion, sources), expected_class)

    def test_direct_native_cli_and_confined_helpers_inventory_and_notices(self):
        import notices
        from product import (
            direct_native_toolchain_paths, host_inventory, load, runtime_flavour, runtime_slots,
        )
        import stat
        import toolchain_programs

        repo_root = Path(__file__).resolve().parents[2]
        product = load()
        exec_companions, data_companions = direct_native_toolchain_paths()
        self.assertIn('libexec/hirsel/toolchain/libexec/hirsel/place-starter', exec_companions)
        self.assertIn('libexec/hirsel/toolchain/libexec/hirsel/secret-tool', exec_companions)
        self.assertIn('libexec/hirsel/toolchain/lsp/hirsel-lsp', exec_companions)
        self.assertIn('libexec/hirsel/toolchain/shell', data_companions)
        self.assertIn('libexec/hirsel/toolchain/std@1.capture', data_companions)
        self.assertIn('libexec/hirsel/toolchain/builtin-schemas.capture', data_companions)

        with tempfile.TemporaryDirectory() as work:
            tmp = Path(work)
            shell = tmp / 'hirsel-target-shell'
            shell_bytes = b'fake-empty-shell'
            shell.write_bytes(shell_bytes)
            shell.chmod(0o444)
            shell_sha = hashlib.sha256(shell_bytes).hexdigest()

            driver = tmp / 'direct-driver'
            driver_bytes = b'fake-direct-driver'
            driver.write_bytes(driver_bytes)
            driver.chmod(0o555)
            driver_sha = hashlib.sha256(driver_bytes).hexdigest()

            lld = tmp / 'ld.lld'
            lld_bytes = b'fake-static-lld'
            lld.write_bytes(lld_bytes)
            lld.chmod(0o555)
            lld_sha = hashlib.sha256(lld_bytes).hexdigest()

            descriptor = '11' * 32
            for helper_name, expected_flags in (
                ('place-starter', ['--dir', '.', '--grant', 'Random']),
                ('secret-tool', ['--grant', 'Random']),
            ):
                # Refused on Darwin until verified.
                with self.assertRaisesRegex(ValueError, 'not verified on Darwin'):
                    toolchain_programs.stage_direct_helper(
                        helper_name, 'aarch64-apple-darwin', repo_root, tmp / f'mac-{helper_name}',
                        driver=driver, driver_sha256=driver_sha,
                        shell=shell, shell_sha256=shell_sha, descriptor=shell_sha,
                        lld=lld, lld_sha256=lld_sha,
                    )
                fake_elf = b'\x7fELF\x02\x01' + bytes(12) + b'\x3e\x00' + bytes(64)
                fake_sha = hashlib.sha256(fake_elf).hexdigest()
                out = tmp / f'linux-{helper_name}/libexec/hirsel/{helper_name}'
                inv_path = tmp / f'linux-{helper_name}/inv.json'
                seen = {}

                def fake_run(cmd, *, input, capture_output, payload=fake_elf):
                    seen['cmd'] = cmd
                    seen['stdin'] = input
                    class Res:
                        returncode = 0
                        stdout = payload
                        stderr = b''
                    return Res()

                with patch.dict(os.environ, {'HIRSEL_CACHE_DIR': '/nonexistent-no-cache'}), \
                     patch('tools.compiler_cycle.session.BWRAP', driver), \
                     patch.object(toolchain_programs, 'subprocess', run=fake_run), \
                     patch.object(toolchain_programs, '_verify_elf') as mock_elf:
                    rec = toolchain_programs.stage_direct_helper(
                        helper_name, 'x86_64-unknown-linux-gnu', repo_root, out,
                        driver=driver, driver_sha256=driver_sha,
                        shell=shell, shell_sha256=shell_sha, descriptor=descriptor,
                        inventory=inv_path,
                    )
                mock_elf.assert_called_once_with(fake_elf, 'x86_64-unknown-linux-gnu', label=helper_name, limit=16 << 20)
                self.assertEqual(rec['sha256'], fake_sha)
                self.assertEqual(rec['grants'], expected_flags)
                self.assertEqual(stat.S_IMODE(out.stat().st_mode), 0o555)
                for flag in expected_flags:
                    self.assertIn(flag, seen['cmd'])
                rows = json.loads(inv_path.read_bytes())
                self.assertEqual(rows, [{'path': f'libexec/hirsel/{helper_name}', 'kind': 'file', 'executable': 0o111, 'sha256': fake_sha}])

            # hirsel-native refuses aarch64-unknown-linux-gnu and aarch64-apple-darwin.
            for bad_target in ('aarch64-unknown-linux-gnu', 'aarch64-apple-darwin'):
                kwargs = dict(driver=driver, driver_sha256=driver_sha, shell=shell, shell_sha256=shell_sha,
                              descriptor=shell_sha if bad_target == 'aarch64-apple-darwin' else descriptor)
                if bad_target == 'aarch64-apple-darwin':
                    kwargs.update(lld=lld, lld_sha256=lld_sha)
                with self.assertRaisesRegex(ValueError, 'only supported on x86_64-unknown-linux-gnu|not verified on Darwin'):
                    toolchain_programs.stage_direct_helper('hirsel-native', bad_target, repo_root, tmp / 'bad-native', **kwargs)

        # host_inventory and notices for place-starter, secret-tool, and hirsel-native.
        for target in ('x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu', 'aarch64-apple-darwin'):
            link = f'link/{target}.json'
            helper = f'runtime/{target}/fixture/hirsel-exec-helper'
            rt_rows = [dict(target=target, observation=obs, record=rec, embedded=emb,
                            path=f'runtime/{target}/{slot}.a')
                       for slot, cfg in runtime_slots(product, target).items()
                       for obs, rec, emb in (runtime_flavour(cfg),)]
            reg = dict(links={target: link}, exec_helpers={target: helper}, runtimes=rt_rows)
            base_files = {p: 0o755 for paths in product['host_payload'].values() for p in paths}
            base_files.update(store_companions(target))
            base_files.update({r['path']: 0o644 for r in rt_rows})
            kit_file = f'link/kit/{target}/crt1.o'
            base_files.update({link: 0o644, helper: 0o755, kit_file: 0o644,
                               product['hosts'][target]['llvm_library']: 0o644})
            recipe = dict(target=target, args=[kit_file], native_foreign=None, system={})

            # place-starter and secret-tool: Linux ok, Darwin refused.
            confined_files = dict(base_files, **{
                'libexec/hirsel/place-starter': 0o555,
                'libexec/hirsel/secret-tool': 0o555,
            })
            if target == 'aarch64-apple-darwin':
                with self.assertRaisesRegex(ValueError, 'not supported'):
                    host_inventory(product, target, confined_files, reg, recipe)
            else:
                manifest = host_inventory(product, target, confined_files, reg, recipe)
                self.assertIn('libexec/hirsel/place-starter', manifest['roles']['assembly'])
                self.assertIn('libexec/hirsel/secret-tool', manifest['roles']['assembly'])
                sources, _ = notices.notice_sources(target)
                self.assertEqual(notices.classify('libexec/hirsel/place-starter', sources), 'libexec/hirsel/place-starter')
                self.assertEqual(notices.classify('libexec/hirsel/secret-tool', sources), 'libexec/hirsel/secret-tool')

            # hirsel-native: x86_64-unknown-linux-gnu only, with complete companion toolchain/.
            native_files = dict(base_files)
            native_files['libexec/hirsel/hirsel-native'] = 0o555
            for p in exec_companions:
                native_files[p] = 0o555
            for p in data_companions:
                native_files[p] = 0o444
            if target != 'x86_64-unknown-linux-gnu':
                with self.assertRaisesRegex(ValueError, 'not supported'):
                    host_inventory(product, target, native_files, reg, recipe)
                continue

            manifest = host_inventory(product, target, native_files, reg, recipe)
            self.assertIn('libexec/hirsel/hirsel-native', manifest['roles']['assembly'])
            for p in exec_companions:
                self.assertIn(p, manifest['roles']['assembly'])
            self.assertNotIn('libexec/hirsel/toolchain/shell', manifest['roles']['assembly'])

            with self.assertRaisesRegex(ValueError, 'not executable'):
                host_inventory(product, target, dict(native_files, **{'libexec/hirsel/hirsel-native': 0o644}), reg, recipe)
            with self.assertRaisesRegex(ValueError, 'not executable'):
                host_inventory(product, target, dict(native_files, **{'libexec/hirsel/toolchain/libexec/hirsel/secret-tool': 0o644}), reg, recipe)
            with self.assertRaisesRegex(ValueError, 'must not be executable'):
                host_inventory(product, target, dict(native_files, **{'libexec/hirsel/toolchain/shell': 0o555}), reg, recipe)
            missing_tc = dict(native_files)
            del missing_tc['libexec/hirsel/toolchain/builtin-schemas.capture']
            with self.assertRaisesRegex(ValueError, 'missing companion toolchain file'):
                host_inventory(product, target, missing_tc, reg, recipe)
            with self.assertRaisesRegex(ValueError, 'unexpected file under libexec/hirsel/hirsel-native'):
                host_inventory(product, target, dict(native_files, **{'libexec/hirsel/toolchain/stray': 0o444}), reg, recipe)
            with self.assertRaisesRegex(ValueError, 'companion toolchain files present without direct helper'):
                host_inventory(product, target, dict(base_files, **{'libexec/hirsel/toolchain/shell': 0o444}), reg, recipe)

            sources, _ = notices.notice_sources(target)
            self.assertEqual(notices.classify('libexec/hirsel/hirsel-native', sources), 'libexec/hirsel/hirsel-native')
            for p in (*exec_companions, *data_companions):
                self.assertEqual(notices.classify(p, sources), 'libexec/hirsel/toolchain/*')


if __name__ == '__main__':
    unittest.main()
