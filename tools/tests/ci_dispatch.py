#!/usr/bin/env python3
"""Exercise manual dispatch and tag cuts against a scratch origin."""

import json
from pathlib import Path
import os
import shutil
import subprocess
import sys
import tempfile
import unittest


DIST = Path(__file__).resolve().parents[1] / "toolchain-dist"
sys.path.insert(0, str(DIST))
from fixtures.verification import decision


class Dispatch(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory(dir='/tmp')
        self.addCleanup(scratch.cleanup)
        self.top = Path(scratch.name)
        self.root, self.origin = self.top / 'checkout', self.top / 'origin.git'
        self.root.mkdir()
        self.home = self.top / 'home'
        self.calls = self.top / 'calls'
        self.runs = self.top / 'runs.json'
        self.env = {**os.environ, 'HOME': str(self.home),
                    'PATH': f'{self.top / "bin"}:{os.environ["PATH"]}'}
        self.env['HIRSEL_RELEASE_STATE'] = str(self.home / 'state')
        self.git('init', '-q', '--bare', '-b', 'main', self.origin)
        self.git('init', '-q', '-b', 'main')
        self.git('config', 'user.name', 'Fixture')
        self.git('config', 'user.email', 'fixture@example.invalid')
        self.git('remote', 'add', 'origin', self.origin)
        for workflow in ('nightly.yml', 'release.yml', 'release-macos.yml', 'editor-release.yml'):
            self.file(f'.github/workflows/{workflow}', '# fixture\n')
        self.file('tools/check_workflows.py', 'def check(root): return True\n')
        self.executable('tools/toolchain-dist/link-probe/check', f'echo probe >> "{self.calls}"')
        self.executable('../bin/gh', f'echo "$*" >> "{self.calls}"\n'
                        f'if [ "$1 $2" = "run list" ]; then cat "{self.runs}" 2>/dev/null || echo "[]"; fi\n'
                        'case "$2" in */commits/*) echo "$SIBLING_HEAD"; exit;; esac\n'
                        'if [ "$1" = api ]; then echo \'{"content": "b246CiAgd29ya2Zsb3dfZGlzcGF0Y2g6Cg=="}\'; fi')
        tools = Path(__file__).resolve().parents[1]
        shutil.copyfile(tools / 'ci-dispatch', self.root / 'tools/ci-dispatch')
        for name in ('release_version.py', 'release_decision.py'):
            shutil.copyfile(DIST / name, self.root / 'tools/toolchain-dist' / name)
        self.file('docs/spec/package-minimum-base', '1.2.0\n')
        self.file('compiler/hirsel-read-source/content.hirsel',
                  'pub const ENCODING_FIRST_READER: Release = Release(major: 0, minor: 6, patch: 0)\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'candidate')
        self.git('push', '-q', 'origin', 'main')
        self.head = self.git('rev-parse', 'HEAD')
        self.sibling_head = 'a' * 40
        self.env['SIBLING_HEAD'] = self.sibling_head
        self.file('../home/.local/share/hirsel-main-sentinel/state.json',
                  f'{{"state": "red", "sha": "{self.head}", "errors": ["Action failed: toolchain"]}}\n')

    def file(self, relative, contents):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(contents)
        return path

    def executable(self, relative, contents):
        self.file(relative, '#!/bin/sh\n' + contents + '\n').chmod(0o755)

    def git(self, *args):
        return subprocess.run(['git', *args], cwd=self.root, env=self.env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def dispatch(self, *args):
        result = subprocess.run([sys.executable, '-B', 'tools/ci-dispatch', *args], cwd=self.root,
                                env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        return result.stdout

    def test_red_sentinel_does_not_block_manual_dispatch(self):
        self.dispatch('nightly.yml', 'main', '-f', 'fixture=value')
        self.assertEqual(self.calls.read_text().splitlines(), [
            f'run list --workflow nightly.yml --commit {self.head} --limit 50 '
            '--json databaseId,status,conclusion,event,headSha,url,createdAt',
            'probe', 'workflow run nightly.yml --ref main -f fixture=value',
        ])

    def test_macos_candidate_dispatches_from_the_exact_branch_head(self):
        tag = 'candidate_tag=v1.2.3-pre'
        commit = f'candidate_commit={self.head}'
        self.dispatch('release-macos.yml', 'main', '-f', tag, '-f', commit)
        self.assertEqual(self.calls.read_text().splitlines()[-1],
                         f'workflow run release-macos.yml --ref main -f {tag} -f {commit}')
        self.assertEqual(self.git('tag', '--list'), '')

        result = subprocess.run(
            [sys.executable, '-B', 'tools/ci-dispatch', 'release-macos.yml', 'main',
             '-f', tag, '-f', 'candidate_commit=' + '0' * 40],
            cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn('candidate_commit must equal', result.stderr)

    def test_release_tag_requires_owner_decision_even_on_green_main(self):
        self.git('push', '-q', 'origin', 'HEAD:release/1.2.3')
        self.file('../home/.local/share/hirsel-main-sentinel/state.json',
                  json.dumps(dict(state="green", sha=self.head)))
        result = subprocess.run([sys.executable, '-B', 'tools/ci-dispatch', 'release.yml', 'v1.2.3', '--push-tag'],
                                cwd=self.root, env=self.env, capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn('missing release evidence', result.stderr)
        self.assertEqual(self.git('ls-remote', 'origin', 'refs/tags/*'), '')
        self.file('../home/.local/share/hirsel-main-sentinel/state.json',
                  json.dumps(dict(state="red", sha=self.head)))
        path = self.file('../home/state/candidates/v1.2.3/ready.json',
                         json.dumps(dict(verification=decision('v1.2.3', self.head))))
        path.chmod(0o600)
        path.parent.chmod(0o700)
        self.dispatch('release.yml', 'v1.2.3', '--push-tag')
        self.assertEqual(self.git('ls-remote', 'origin', 'refs/tags/v1.2.3^{}'),
                         f'{self.head}\trefs/tags/v1.2.3^{{}}')
        self.assertEqual(self.calls.read_text().splitlines()[-1], 'probe')

    def test_editor_cut_checks_pinned_package_and_approval_for_the_hirsel_commit(self):
        tools = Path(__file__).resolve().parents[1]
        shutil.copyfile(tools / 'editor_clients.py', self.root / 'tools/editor_clients.py')
        self.file('vscode/package.json', '{"version":"1.2.3"}')
        self.git('add', 'vscode/package.json')
        self.git('commit', '-qm', 'pinned client')
        pin = self.git('rev-parse', 'HEAD')
        self.file('vscode/package.json', '{"version":"1.2.4"}')
        self.file('editors/clients.rev', pin + '\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'candidate with a different version at tip')
        self.git('push', '-q', 'origin', 'main')
        head = self.git('rev-parse', 'HEAD')
        self.home.mkdir(exist_ok=True)
        self.git('config', '--file', self.home / '.gitconfig', f'url.{self.origin.as_uri()}.insteadOf',
                 'https://github.com/hirsel-lang/editors.git')

        def refused(tag, message):
            result = subprocess.run(
                [sys.executable, '-B', 'tools/ci-dispatch', 'editor-release.yml', tag, '--push-tag', '--dry-run'],
                cwd=self.root, env=self.env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1)
            self.assertIn(message, result.stderr)
            self.assertEqual(self.git('tag', '--list'), '')

        tag = 'editor-v1.2.3'
        refused('editor-v1.2.4', 'must match pinned vscode/package.json (editor-v1.2.3)')
        refused(tag, 'missing release evidence')
        path = self.file(f'../home/state/candidates/{tag}/ready.json', '')
        path.chmod(0o600)
        path.parent.chmod(0o700)

        def approve(commit):
            record = decision(tag, commit)
            for row in [record, *record['rows'].values()]:
                row['configuration'] = 'editor'
            path.write_text(json.dumps(dict(verification=record)))

        approve(pin)
        refused(tag, 'wrong candidate or configuration')
        approve(head)
        out = self.dispatch('editor-release.yml', tag, '--push-tag', '--dry-run')
        self.assertIn('every gate passed', out)
        self.assertEqual(self.git('ls-remote', 'origin', 'refs/tags/*'), '')

    def test_sibling_repo_dispatch_stays_in_that_repo_and_off_release_cuts(self):
        self.dispatch('qns.yml', 'main', '-R', 'hirsel-lang/quic', '-f', 'fixture=value')
        self.assertEqual(self.calls.read_text().splitlines(), [
            'api repos/hirsel-lang/quic/contents/.github/workflows/qns.yml?ref=main',
            'api repos/hirsel-lang/quic/commits/main --jq .sha',
            f'run list -R hirsel-lang/quic --workflow qns.yml --commit {self.sibling_head} --limit 50 '
            '--json databaseId,status,conclusion,event,headSha,url,createdAt',
            'workflow run qns.yml --ref main -R hirsel-lang/quic -f fixture=value',
        ])
        self.calls.unlink()
        for args in (['qns.yml', 'main', '-R', 'someone/hirsel'],
                     ['release.yml', 'main', '-R', 'hirsel-lang/quic'],
                     ['editor-release.yml', 'main', '-R', 'hirsel-lang/quic'],
                     ['qns.yml', 'v1.2.3', '-R', 'hirsel-lang/quic', '--push-tag']):
            result = subprocess.run([sys.executable, '-B', 'tools/ci-dispatch', *args], cwd=self.root,
                                    env=self.env, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1, args)
            self.assertIn('refused', result.stderr)
        self.assertFalse(self.calls.exists())

    def test_sibling_push_run_at_the_head_is_reused_not_duplicated(self):
        url = 'https://github.com/hirsel-lang/quic/actions/runs/77'
        self.runs.write_text(
            f'[{{"databaseId": 76, "status": "completed", "conclusion": "success", "event": "push",'
            f' "headSha": "{"b" * 40}", "url": "old", "createdAt": "2026-12-05T10:00:00Z"}},'
            f' {{"databaseId": 77, "status": "in_progress", "conclusion": "", "event": "push",'
            f' "headSha": "{self.sibling_head}", "url": "{url}", "createdAt": "2026-12-05T11:00:00Z"}}]')
        out = self.dispatch('laws.yml', 'main', '-R', 'hirsel-lang/quic')
        self.assertIn(f'run 77 {url} event=push status=in_progress', out)
        self.assertIn('wait on run 77', out)
        self.assertNotIn('workflow run', self.calls.read_text())


if __name__ == '__main__':
    unittest.main()
