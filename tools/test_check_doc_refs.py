from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_doc_refs


def _write(root: Path, rel: str, content: str) -> None:
    path = root / rel
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding='utf-8')


def _seed_onboarding(root: Path, release: str, *, install_tag: str | None = None, first_day_link: str | None = None) -> None:
    tag = install_tag or release
    link_tag = first_day_link or release
    cmd = f'curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/{tag}/install.sh | env HIRSEL_VERSION={tag} sh'
    _write(root, f'docs/releases/{release}.md', '# Release\n')
    _write(
        root,
        'README.md',
        f'## Install\n\n```sh\n{cmd}\n```\n\n'
        'Use [v0.4.2-pre](https://github.com/hirsel-lang/hirsel/releases/tag/v0.4.2-pre) on macOS.\n',
    )
    _write(
        root,
        'docs/FAQ.md',
        f'## Which release do I install?\n\n'
        f'Install [`{release}`](https://github.com/hirsel-lang/hirsel/releases/tag/{release}).\n\n'
        f'```sh\n{cmd}\n```\n\n'
        'On macOS, use [v0.4.2-pre](https://github.com/hirsel-lang/hirsel/releases/tag/v0.4.2-pre).\n\n'
        f'## Ubuntu on WSL2\n\n```sh\n{cmd}\n```\n',
    )
    _write(
        root,
        'docs/FIRST-DAY.md',
        f'## Install\n\n'
        f'Install [Hirsel `{link_tag}`](https://github.com/hirsel-lang/hirsel/releases/tag/{link_tag}).\n\n'
        f'```sh\n{cmd}\n```\n',
    )


class OnboardingReleaseVersionTest(unittest.TestCase):
    def test_latest_release_tag_semver_order(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for tag in ('v0.4.4-pre', 'v0.5.2-pre', 'v0.10.0-pre'):
                _write(root, f'docs/releases/{tag}.md', '# Release\n')
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.10.0-pre')
            _write(root, 'docs/releases/v0.10.0.md', '# Release\n')
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.10.0')

    def test_matching_onboarding_docs_pass(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _seed_onboarding(root, 'v0.5.2-pre')
            self.assertEqual(list(check_doc_refs.check_onboarding_release_versions(root)), [])

    def test_drifted_installer_and_tag_link_fail(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _seed_onboarding(root, 'v0.5.2-pre', install_tag='v0.4.4-pre', first_day_link='v0.5.0-pre')
            errors = list(check_doc_refs.check_onboarding_release_versions(root))
            self.assertTrue(any('README.md' in err and 'v0.5.2-pre' in err for err in errors), errors)
            self.assertTrue(any('docs/FAQ.md' in err and 'v0.5.2-pre' in err for err in errors), errors)
            self.assertTrue(any('docs/FIRST-DAY.md' in err and 'v0.5.0-pre' in err for err in errors), errors)

    def test_untagged_staged_release_note_ignored_in_git_repo(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            _seed_onboarding(root, 'v0.5.2-pre')
            _write(root, 'docs/releases/v0.6.0-pre.md', '# Staged Release\n')
            subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
            subprocess.run(['git', 'config', 'user.name', 'Test'], cwd=root, check=True)
            subprocess.run(['git', 'config', 'user.email', 'test@example.com'], cwd=root, check=True)
            subprocess.run(['git', 'add', '.'], cwd=root, check=True)
            subprocess.run(['git', 'commit', '-qm', 'init'], cwd=root, check=True)
            subprocess.run(['git', 'tag', 'v0.5.2-pre'], cwd=root, check=True)
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.5.2-pre')
            self.assertEqual(list(check_doc_refs.check_onboarding_release_versions(root)), [])
            subprocess.run(['git', 'tag', 'v0.6.0-pre'], cwd=root, check=True)
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.6.0-pre')
            errors = list(check_doc_refs.check_onboarding_release_versions(root))
            self.assertTrue(any('v0.6.0-pre' in err for err in errors), errors)


if __name__ == '__main__':
    unittest.main()
