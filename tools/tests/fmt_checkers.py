#!/usr/bin/env python3
"""Negative-case unit tests for source lint checkers."""

import contextlib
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
sys.path.insert(0, str(ROOT / "tools"))

import check_repo_hygiene
import check_workflows


class GitRepoMixin:
    def make_repo(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.git(root, "init", "-q", "-b", "main")
        self.git(root, "config", "user.name", "test")
        self.git(root, "config", "user.email", "test@example.invalid")
        return root

    def git(self, root, *args):
        return subprocess.check_output(["git", *args], cwd=root, text=True)

    def write(self, root, rel, text):
        path = root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path


class CheckWorkflowsTests(GitRepoMixin, unittest.TestCase):
    def test_fails_on_empty_workflows_and_actionlint_error(self):
        root = self.make_repo()
        (root / ".github/workflows").mkdir(parents=True)
        fake_ok = self.write(root, "bin/actionlint-ok", "#!/bin/sh\nexit 0\n")
        fake_fail = self.write(root, "bin/actionlint-fail", "#!/bin/sh\necho 'bad workflow' >&2\nexit 1\n")
        fake_ok.chmod(0o755)
        fake_fail.chmod(0o755)

        with patch.object(check_workflows, "actionlint", return_value=fake_ok), \
             contextlib.redirect_stderr(io.StringIO()):
            self.assertFalse(check_workflows.check(root))

        self.write(root, ".github/workflows/ci.yml",
                   "name: CI\non: push\npermissions:\n  contents: read\njobs: {}\n")
        with patch.object(check_workflows, "actionlint", return_value=fake_fail), \
             contextlib.redirect_stderr(io.StringIO()):
            self.assertFalse(check_workflows.check(root))

        with patch.object(check_workflows, "actionlint", return_value=fake_ok):
            self.assertTrue(check_workflows.check(root))


class CheckRepoHygieneTests(GitRepoMixin, unittest.TestCase):
    def test_rejects_large_file_leaked_strings_and_missing_notice_path(self):
        root = self.make_repo()
        self.write(root, "ok.txt", "clean content\n")
        self.write(root, "third-party/NOTICES.md", "notice\n")
        self.write(root, "tools/toolchain-dist/notice-sources.json",
                   '{"adapted_source_notices": ["third-party/NOTICES.md"]}\n')
        # A private store key with a private cache, through scratch_xdg, or the caller's own state.
        self.write(root, "paired.py", "env = dict(os.environ, XDG_CACHE_HOME=c, XDG_STATE_HOME=s)\n"
                   "other = dict(os.environ, **scratch_xdg(c, s))\n"
                   "env['XDG_STATE_HOME'] = os.environ['XDG_STATE_HOME']\n")
        self.git(root, "add", ".")
        self.git(root, "commit", "-qm", "init")
        self.assertTrue(check_repo_hygiene.check(root))

        (root / "blob.bin").write_bytes(b"x" * (check_repo_hygiene.MAX_TRACKED_BYTES + 1))
        self.write(root, "leak.txt", "host=" + "bazelbox" + "-99\nurl=https://github.com/" + "SamGalanakis/" + "hirsel-lang\n")
        self.write(root, "tools/toolchain-dist/notice-sources.json",
                   '{"adapted_source_notices": ["third-party/MISSING.md"]}\n')
        self.write(root, "state_only.py", "ok = {'XDG_CACHE_HOME': c, 'XDG_STATE_HOME': s}\n"
                   "env = dict(os.environ, XDG_STATE_HOME=s)\n"
                   "env['XDG_STATE_HOME'] = s\n")
        self.git(root, "add", ".")
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertFalse(check_repo_hygiene.check(root))
        output = err.getvalue()
        self.assertIn("blob.bin", output)
        self.assertIn("leak.txt", output)
        self.assertIn("third-party/MISSING.md", output)
        self.assertIn("state_only.py:2:", output)
        self.assertIn("state_only.py:3:", output)
        self.assertNotIn("state_only.py:1:", output)
        self.assertNotIn("paired.py", output)


if __name__ == "__main__":
    unittest.main()
