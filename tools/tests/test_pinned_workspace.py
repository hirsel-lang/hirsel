"""Offline workspace laws. Set HIRSEL and use file-only Git mirrors for the compiler tests."""

import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / 'core/tools'))
import external_pins
import pinned_workspace as pins


class PinnedWorkspace(unittest.TestCase):
    def setUp(self):
        self.work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.cohort = self.work / 'core/programs/realtime_cohort'
        shutil.copytree(pins.REALTIME, self.cohort)
        self.vendor = self.work / 'core/vendor'
        shutil.copytree(pins.REALTIME.parents[1] / 'vendor', self.vendor)
        self.package = pins.hcfg.read(self.cohort / 'hirsel.hcfg', 'pkg_v1.Package')
        self.dtls = dict(self.package['dependencies'])['dtls']['fields']

    def test_cohort_inventory_uses_the_vendored_roots(self):
        members = external_pins.pinned_members(None, {'realtime': self.cohort})
        self.assertEqual(len(members), 14)
        for member in members:
            fields = dict(self.package['dependencies'])[member.alias]['fields']
            self.assertEqual((member.package, member.root), (fields['package'], fields['root']))
            source = pins.QUIC_SOURCE if member.alias == 'quic' else pins.REALTIME_SOURCE
            self.assertEqual((member.url, member.rev), source)

    def test_missing_or_corrupt_vendor_entry_stops_before_checkout(self):
        digest = self.dtls['root'][7:]
        entry = self.vendor / digest[:2] / digest[2:]
        entry.parent.chmod(0o700)
        entry.chmod(0o600)
        with patch.object(pins, 'checkout_revision') as checkout:
            entry.write_bytes(entry.read_bytes() + b'!')
            with self.assertRaisesRegex(ValueError, 'vendored content does not match'):
                pins.realtime(self.work, None, self.cohort)
            entry.unlink()
            with self.assertRaises(FileNotFoundError):
                pins.realtime(self.work, None, self.cohort)
            checkout.assert_not_called()

    def test_missing_root_or_wrong_package_is_not_ignored(self):
        with patch.object(pins.hcfg, 'read', return_value=self.package):
            with patch.dict(self.dtls, package='hirsel.ai/rtp'):
                with self.assertRaisesRegex(ValueError, 'dtls does not match'):
                    pins.repositories(self.cohort, None)
            del self.dtls['root']
            with self.assertRaisesRegex(ValueError, 'dtls needs an exact published root'):
                pins.repositories(self.cohort, None)

    def test_git_requires_a_full_commit_without_reference(self):
        url, rev = pins.REALTIME_SOURCE
        fields = dict(url=url, rev=rev, reference={'case': 'None'}, dir={'case': 'Some', 'fields': ['dtls']})
        self.dtls['locator'] = dict(case='Git', fields=fields)
        with patch.object(pins.hcfg, 'read', return_value=self.package):
            members = pins.repositories(self.cohort, None)[url, rev, 'Git']
            self.assertEqual(members['dtls']['revision'], f'git:{url}#{rev}/dtls')
            for change in (dict(rev=rev[:8]), dict(reference={'case': 'Some', 'fields': ['main']})):
                with patch.dict(fields, change), self.assertRaisesRegex(ValueError, 'full commit'):
                    pins.repositories(self.cohort, None)

    def test_source_name_and_major_must_both_match(self):
        source = dict(member='dtls', package='hirsel.ai/dtls@1', revision='fixture')
        for name, version in [('hirsel.ai/rtp', '1.0.0'), ('hirsel.ai/dtls', '2.0.0')]:
            with patch.object(pins.hcfg, 'package', return_value=dict(name=name, version=version)), \
                    self.assertRaisesRegex(ValueError, 'pinset binds hirsel.ai/dtls@1'):
                pins.check_members(self.work, {'dtls': source}, None)

    def test_only_exact_coalesced_members_count(self):
        source = dict(member='dtls', package='hirsel.ai/dtls@1', root=self.dtls['root'], revision='fixture')
        fields = dict(dir='source/dtls', exact_root={'case': 'Some', 'fields': [source['root']]})
        kind = dict(case='Member', fields=fields)
        lock = {'packages': [(source['package'], {'kind': kind})]}
        with patch.object(pins.hcfg, 'read', return_value=lock):
            pins.verify_store(self.work, {'dtls': source}, None)
            for target, change in [(kind, dict(case='Published')), (fields, dict(dir='source/rtp')),
                                   (fields, dict(exact_root={'case': 'None'})),
                                   (fields, dict(exact_root={'case': 'Some', 'fields': ['sha256:' + '0' * 64]}))]:
                with patch.dict(target, change), self.assertRaisesRegex(ValueError, 'did not reproduce'):
                    pins.verify_store(self.work, {'dtls': source}, None)


@unittest.skipUnless(os.getenv('HIRSEL') and os.getenv('GIT_ALLOW_PROTOCOL') == 'file',
                     'requires HIRSEL and local mirrors of the two source commits')
class OfflineSources(unittest.TestCase):
    def setUp(self):
        self.work = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.compiler = Path(os.environ['HIRSEL']).resolve()

    def observe_offline_lock(self, after_lock=None):
        run = subprocess.run

        def observed(cmd, **kwargs):
            if cmd[:2] != [self.compiler, 'lock'] or '--offline' not in cmd:
                return run(cmd, **kwargs)
            result = run(cmd, stderr=subprocess.PIPE, text=True, **kwargs)
            if after_lock:
                after_lock(Path(kwargs['cwd']) / cmd[2] / 'hirsel.lock')
            return result

        return patch.object(subprocess, 'run', observed)

    def test_stage_real_cohort_and_nightly_inputs(self):
        sources = pins.stage(pins.REALTIME, self.work, self.compiler, fetch=True)
        deps = pins.hcfg.package(pins.REALTIME, self.compiler)['dependencies']
        self.assertEqual(sources.keys(), deps.keys())
        for alias, source in sources.items():
            self.assertEqual(source['root'], deps[alias]['root'])
            self.assertEqual(source['package'], f'{deps[alias]["package"]}@{deps[alias]["major"]}')
            self.assertTrue((source['directory'] / 'hirsel.hcfg').is_file())
        realtime = sources['dtls']['directory'].parent
        for path in ('ci/workspace.py', 'webrtc_sfu/nightly/run.py', 'webrtc_sfu/nightly/pool.hirsel'):
            self.assertTrue((realtime / path).is_file(), path)
        self.assertTrue((sources['quic']['directory'] / 'interop.py').is_file())

    def test_nightly_never_trusts_an_existing_directory(self):
        stale = self.work / 'realtime'
        stale.mkdir()
        (stale / 'hirsel.hcfg').touch()
        checkout = pins.realtime(self.work, self.compiler)
        self.assertNotEqual(stale, checkout)
        self.assertTrue((checkout / 'webrtc_sfu/nightly/run.py').is_file())
        subprocess.run([self.compiler, 'check', 'webrtc_sfu', '--frozen'], cwd=checkout, check=True)

    def test_law_board_materializes_the_same_members(self):
        members = external_pins.pinned_members(self.compiler)
        located = external_pins.materialize(self.compiler, members, self.work / 'sources',
                                            self.work / 'store', os.environ)
        self.assertEqual([member for member, _ in located], members)
        for member, path in located:
            self.assertTrue((path / 'hirsel.hcfg').is_file(), member.label)

    def test_wrong_member_after_offline_lock_prevents_publication(self):
        root = pins.hcfg.package(pins.REALTIME, self.compiler)['dependencies']['dtls']['root']
        url, rev = pins.REALTIME_SOURCE
        locks = []

        def redirect_member(lock):
            locks.append(lock)
            if len(locks) > 1:
                return
            text = lock.read_text()
            self.assertEqual(text.count('dir: "source/dtls"'), 1)
            lock.write_text(text.replace('dir: "source/dtls"', 'dir: "source/rtp"'))

        with self.observe_offline_lock(redirect_member), self.assertRaises(ValueError) as error:
            pins.realtime(self.work, self.compiler)
        self.assertEqual(len(locks), 1)
        self.assertEqual(str(error.exception), f'git:{url}#{rev}/dtls did not reproduce hirsel.ai/dtls@1 at {root}')
        self.assertFalse(list(self.work.iterdir()))

    def test_changed_source_fails_even_with_intact_vendor_and_manifest(self):
        checkout = pins.checkout_revision
        root = pins.hcfg.package(pins.REALTIME, self.compiler)['dependencies']['dtls']['root']

        def changed(stage, *args, **kwargs):
            checkout(stage, *args, **kwargs)
            with (stage / 'dtls/wire.hirsel').open('a') as source:
                source.write('\n// changed\n')

        with patch.object(pins, 'checkout_revision', changed), self.observe_offline_lock(), \
                self.assertRaises(subprocess.CalledProcessError) as error:
            pins.realtime(self.work, self.compiler)
        self.assertEqual(error.exception.cmd[1], 'lock')
        message = error.exception.stderr.splitlines()[0]
        mismatch = re.fullmatch(
            r'hirsel: hirsel\.ai/dtls@1 is bound to (sha256:[0-9a-f]{64}) \(the member source/dtls\), '
            rf'but hirsel\.ai/realtime_cohort@1 -> hirsel\.ai/dtls@1 pins {root} exactly', message)
        self.assertIsNotNone(mismatch, message)
        self.assertNotEqual(mismatch[1], root)
        self.assertFalse(list(self.work.iterdir()))


if __name__ == '__main__':
    unittest.main()
