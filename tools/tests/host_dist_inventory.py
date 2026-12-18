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
                files.update({row['path']: 0o644 for row in rows})
                kit_file = f'link/kit/{target}/crt1.o'
                files.update({link: 0o644, helper: 0o755, kit_file: 0o644,
                              product['hosts'][target]['llvm_library']: 0o644})
                link_record = dict(target=target, args=[kit_file], native_foreign=None, system={})
                manifest = host_inventory(product, target, files, registration, link_record)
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
                # fleet_sim, fleet_dev and prof: the CLI starts them from the installation.
                for path in (pack, kit_file, 'libexec/hirsel/fleet_link', 'libexec/hirsel/fleet_redeem', 'libexec/hirsel/certs_host',
                             'libexec/hirsel/fleet_sim', 'libexec/hirsel/fleet_dev', 'libexec/hirsel/prof'):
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


class HelperIdentity(unittest.TestCase):
    """A CLI helper is the executable its generation's authenticated inventory records."""

    def test_helper_is_admitted_only_as_its_inventory_record(self):
        sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'tools/self-hosting'))
        from helper_registration import Refused, verify

        tag, target, other = 'v1.0.0', 'x86_64-unknown-linux-gnu', 'aarch64-unknown-linux-gnu'
        archive = 'ab' * 32
        image = b'\x7fELF fleet simulator'

        def install(home, target=target, receipt_target=target):
            generation = home / 'toolchains' / tag / target / archive
            (generation / 'libexec/hirsel').mkdir(parents=True)
            helper = generation / 'libexec/hirsel/fleet_sim'
            helper.write_bytes(image)
            helper.chmod(0o755)
            (generation / 'install-receipt.json').write_text(json.dumps(
                {'target': receipt_target, 'archive_sha256': archive}))
            rows = [{'path': 'libexec/hirsel', 'kind': 'directory'},
                    {'path': 'libexec/hirsel/fleet_sim', 'kind': 'file', 'executable': 0o111,
                     'sha256': hashlib.sha256(image).hexdigest()}]
            inventory = home / '.install/inventories' / f'{archive}.json'
            inventory.parent.mkdir(parents=True)
            inventory.write_bytes(json.dumps(rows).encode())
            history = {'tag': tag, 'archive': archive, 'record': 'cd' * 32,
                       'inventory': hashlib.sha256(inventory.read_bytes()).hexdigest()}
            (home / '.install' / f'generation-{hashlib.sha256(tag.encode()).hexdigest()}.json').write_text(
                json.dumps(history))
            return generation, helper, inventory, rows

        with tempfile.TemporaryDirectory() as work:
            generation, helper, _, _ = install(Path(work) / 'kept')
            self.assertEqual(verify(generation, target, ['fleet_sim']), {'fleet_sim': helper})

            generation, helper, _, _ = install(Path(work) / 'missing')
            helper.unlink()
            with self.assertRaisesRegex(Refused, 'missing helper image fleet_sim'):
                verify(generation, target, ['fleet_sim'])

            generation, helper, _, _ = install(Path(work) / 'changed')
            helper.write_bytes(b'\x7fELF another program')
            with self.assertRaisesRegex(Refused, 'differs from its generation inventory'):
                verify(generation, target, ['fleet_sim'])

            # A writer that replaces the image re-records its row to match.
            generation, helper, inventory, rows = install(Path(work) / 'swapped')
            swapped = b'\x7fELF another program'
            helper.write_bytes(swapped)
            rows[1]['sha256'] = hashlib.sha256(swapped).hexdigest()
            inventory.write_bytes(json.dumps(rows).encode())
            with self.assertRaisesRegex(Refused, 'generation inventory changed'):
                verify(generation, target, ['fleet_sim'])

            generation, _, _, _ = install(Path(work) / 'host')
            with self.assertRaisesRegex(Refused, f'installed for {target}, not {other}'):
                verify(generation, other, ['fleet_sim'])
            # A generation moved under the caller's target still names its own.
            generation, _, _, _ = install(Path(work) / 'moved', target=other, receipt_target=target)
            with self.assertRaisesRegex(Refused, 'another target or archive'):
                verify(generation, other, ['fleet_sim'])


if __name__ == '__main__':
    unittest.main()
