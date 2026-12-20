#!/usr/bin/env python3
"""Offline checks for the macOS APFS launcher."""
from contextlib import redirect_stderr
import io
from pathlib import Path
import plistlib
import subprocess
import unittest
from unittest.mock import call, patch

from recover import attach, create_image, detach


class ApfsImageCommands(unittest.TestCase):
    image = Path('/private/tmp/apfs-case/scratch.sparseimage')
    device = '/dev/disk7'
    info = call('hdiutil', 'info', '-plist')
    eject = call('hdiutil', 'detach', device, stderr=subprocess.PIPE)
    force = call('hdiutil', 'detach', '-force', device, stderr=subprocess.PIPE)

    def registry(self, **images):
        return plistlib.dumps({'images': [
            {'image-path': image, 'system-entities': [{'dev-entry': node} for node in nodes.split()]}
            for image, nodes in images.items()
        ]})

    def test_remount_uses_the_physical_store_even_when_a_synthesized_slice_appears_first(self):
        volume = self.image.parent / 'volume'
        mounted = plistlib.dumps(dict(FilesystemType='apfs', MountPoint=str(volume),
                                      DeviceNode='/dev/disk7s1',
                                      APFSPhysicalStores=[{'APFSPhysicalStore': 'disk6s2'}]))
        attached = plistlib.dumps({'system-entities': [
            {'dev-entry': '/dev/disk7s1', 'mount-point': str(volume)},
            {'dev-entry': '/dev/disk6s2'},
        ]})
        for nodes in ('/dev/disk7s1 /dev/disk6s2 /dev/disk6', '/dev/disk7s1 /dev/disk6s2'):
            with self.subTest(nodes=nodes):
                registry = self.registry(**{str(self.image): nodes})
                with patch('recover.command', side_effect=[self.registry(), attached, mounted, registry]) as command:
                    self.assertEqual(attach(self.image, volume), '/dev/disk6')
                self.assertEqual(command.call_args_list, [
                    self.info,
                    call('hdiutil', 'attach', '-nobrowse', '-mountpoint', volume, self.image),
                    call('diskutil', 'info', '-plist', volume),
                    self.info,
                ])

    def test_attach_refuses_a_mount_backed_by_an_unrelated_device(self):
        volume = self.image.parent / 'volume'
        mounted = plistlib.dumps(dict(FilesystemType='apfs', MountPoint=str(volume),
                                      APFSPhysicalStores=[{'APFSPhysicalStore': 'disk6s2'}]))
        registry = self.registry(**{str(self.image): '/dev/disk7', '/other.dmg': '/dev/disk6'})
        with (patch('recover.command', side_effect=[self.registry(), b'', mounted, registry]) as command,
              self.assertRaisesRegex(ValueError, 'no longer bound')):
            attach(self.image, volume)
        self.assertFalse(any(args[:2] == ('hdiutil', 'detach') for args, _ in command.call_args_list))

    def test_busy_create_releases_its_stale_attachment_and_formats_a_fresh_path(self):
        root = self.image.parent
        failed, fresh = root / 'scratch-0.sparseimage', root / 'scratch-1.sparseimage'
        busy = subprocess.CalledProcessError(1, ('hdiutil', 'create'),
                                             stderr=b'hdiutil: create failed - Resource busy\n')
        attached = {str(failed): self.device}
        calls = []

        def backend(*args, **kwargs):
            calls.append(args)
            if args == self.info.args:
                return self.registry(**attached)
            if args[:2] == ('hdiutil', 'create'):
                if args[-1] == failed:
                    raise busy
                return b''
            self.assertEqual(args, self.eject.args)
            attached.clear()
            return b''

        with (patch('recover.command', side_effect=backend), patch('recover.time.sleep'),
              patch('pathlib.Path.unlink') as unlink, redirect_stderr(io.StringIO())):
            self.assertEqual(create_image(root, 'scratch'), fresh)
        unlink.assert_called_once_with(missing_ok=True)
        self.assertEqual([args[-1] for args in calls if args[:2] == ('hdiutil', 'create')], [failed, fresh])
        self.assertIn(self.eject.args, calls)
        with (patch('recover.command', return_value=self.registry(**{str(self.image): self.device})) as command,
              self.assertRaisesRegex(ValueError, 'stale attachment')):
            attach(self.image, root / 'volume')
        self.assertEqual(command.call_args_list, [self.info])

    def test_busy_detach_retries_by_device_after_the_mountpoint_disappears(self):
        attached = self.registry(**{str(self.image): self.device})
        busy = subprocess.CalledProcessError(16, self.eject.args, stderr=b'hdiutil: detach failed - Resource busy')
        with (patch('recover.command', side_effect=[attached, busy, attached, attached, b'', self.registry()]) as command,
              patch('recover.time.sleep'), patch('recover.holders', return_value='') as holders,
              redirect_stderr(io.StringIO())):
            detach(self.image, self.device)
        holders.assert_called_once_with(self.image, self.device, 'detach')
        self.assertEqual(command.call_args_list, [self.info, self.eject, self.info, self.info, self.eject, self.info])

    def test_detach_never_retries_a_device_reused_by_another_image(self):
        attached = self.registry(**{str(self.image): self.device})
        replaced = self.registry(**{'/private/tmp/some-other-image.dmg': self.device})
        missing = b'hdiutil: detach failed - No such file or directory'
        busy = b'hdiutil: detach failed - Resource busy'
        for message in (busy, missing):
            with self.subTest(message=message):
                error = subprocess.CalledProcessError(1, self.eject.args, stderr=message)
                with (patch('recover.command', side_effect=[attached, error, replaced]) as command,
                      redirect_stderr(io.StringIO())):
                    detach(self.image, self.device)
                self.assertEqual(command.call_args_list, [self.info, self.eject, self.info])

    def test_detach_refuses_identity_mismatch_and_unconfirmed_ejection(self):
        attached = self.registry(**{str(self.image): self.device})
        rebound = self.registry(**{str(self.image): '/dev/disk9', '/another.dmg': self.device})
        with (patch('recover.command', return_value=rebound) as command,
              self.assertRaisesRegex(ValueError, 'no longer bound')):
            detach(self.image, self.device)
        self.assertEqual(command.call_args_list, [self.info])
        with (patch('recover.command', side_effect=[attached, b'', attached]) as command,
              self.assertRaisesRegex(ValueError, 'still attached')):
            detach(self.image, self.device)
        self.assertEqual(command.call_args_list, [self.info, self.eject, self.info])

    def test_detach_keeps_failing_if_the_image_remains_attached(self):
        attached = self.registry(**{str(self.image): self.device})
        for message, attempts in ((b'hdiutil: detach failed - Permission denied', 1),
                                  (b'hdiutil: detach failed - No such file or directory', 1),
                                  (b'hdiutil: detach failed - Resource busy', 5)):
            with self.subTest(message=message):
                failure = subprocess.CalledProcessError(16, self.eject.args, stderr=message)

                def backend(*args, **kwargs):
                    if args == self.info.args:
                        return attached
                    raise failure

                with (patch('recover.command', side_effect=backend) as command,
                      patch('recover.time.sleep') as sleep, redirect_stderr(io.StringIO()),
                      patch('recover.holders', return_value='lsof: mds 42 /dev/disk7'),
                      self.assertRaises(subprocess.CalledProcessError) as raised):
                    detach(self.image, self.device)
                self.assertIs(raised.exception, failure)
                # A busy red names the holder captured at its first busy attempt.
                self.assertEqual(getattr(failure, '__notes__', []),
                                 ['lsof: mds 42 /dev/disk7'] if attempts == 5 else [])
                ejects = command.call_args_list.count(self.eject) + command.call_args_list.count(self.force)
                self.assertEqual(ejects, attempts)
                self.assertEqual(command.call_args_list.count(self.force), int(attempts == 5))
                self.assertEqual(sleep.call_count, attempts - 1)


if __name__ == '__main__':
    unittest.main()
