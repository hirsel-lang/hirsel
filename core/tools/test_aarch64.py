#!/usr/bin/env python3
import contextlib
import io
import os
import sys
import unittest
from unittest.mock import patch

import aarch64


class DirectProfiles(unittest.TestCase):
    def collect(self, dev, release, profile='both'):
        def collect_rows(*args, **kwargs):
            return release if kwargs['direct_profile'] == 'release' else dev

        tools = dict.fromkeys(('HIRSEL_CORE_RT_ARCHIVE', 'HIRSEL_AARCH64_CC',
                               'HIRSEL_QEMU_AARCH64', 'HIRSEL_AARCH64_SYSROOT'), '.')
        output = io.StringIO()
        with (patch.dict(os.environ, tools),
              patch.object(sys, 'argv', ['aarch64.py', '--compiler', '.', '--phase', 'std', '--profile', profile]),
              patch.object(aarch64.std_native, 'discover', return_value=[]),
              patch.object(aarch64.std_native, 'run', collect_rows),
              contextlib.redirect_stderr(output)):
            return aarch64.main(), output.getvalue()

    def test_each_requested_mode_executes_the_same_applicable_direct_laws(self):
        law = dict(file='std/tests/io.hirsel', test='io:read', engine='direct', applicable=True, ran=True, passed=True)
        other = dict(law, test='io:write')
        evaluator = dict(law, engine='evaluator')
        excluded = dict(other, applicable=False, ran=False, passed=None)
        for missing in ([], [other], [evaluator], [dict(law, ran=False)], [dict(law, applicable=False)]):
            for mode in ('dev', 'release'):
                with self.subTest(missing=missing, mode=mode):
                    status, error = self.collect(missing, [law]) if mode == 'dev' else self.collect([law], missing)
                    self.assertEqual(status, 1)
                    self.assertIn(f'profile={mode}', error)
                    self.assertIn('io:read', error)
        self.assertEqual(self.collect([law, other], [other, law])[0], 0)
        self.assertEqual(self.collect([law, excluded], [law])[0], 0)
        self.assertEqual(self.collect([], [law], profile='release')[0], 0)
        self.assertEqual(self.collect([evaluator], [], profile='dev')[0], 1)
        self.assertEqual(self.collect([law, dict(evaluator, passed=False)], [law, evaluator])[0], 1)


if __name__ == '__main__':
    unittest.main()
