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

    def test_prospective_notes_require_a_tag_even_in_a_tagless_checkout(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(['git', 'init', '-q'], cwd=root, check=True)
            _write(root, 'docs/releases/v0.6.0-pre.md', '> Prospective release notes on `main`\n')
            with self.assertRaisesRegex(ValueError, 'no published release notes'):
                check_doc_refs.latest_release_tag(root)
            _seed_onboarding(root, 'v0.5.2-pre')
            self.assertEqual(list(check_doc_refs.check_onboarding_release_versions(root)), [])
            blob = subprocess.check_output(['git', 'hash-object', '-w', 'README.md'], cwd=root, text=True).strip()
            subprocess.run(['git', 'tag', 'v0.5.2-pre', blob], cwd=root, check=True)
            _write(root, 'docs/releases/v0.5.3-pre.md', '# Staged Release\n')
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.5.2-pre')
            self.assertEqual(list(check_doc_refs.check_onboarding_release_versions(root)), [])
            subprocess.run(['git', 'tag', 'v0.6.0-pre', blob], cwd=root, check=True)
            self.assertEqual(check_doc_refs.latest_release_tag(root), 'v0.6.0-pre')
            errors = list(check_doc_refs.check_onboarding_release_versions(root))
            self.assertTrue(any('v0.6.0-pre' in err for err in errors), errors)


class ReferenceTargetTest(unittest.TestCase):
    def setUp(self) -> None:
        check_doc_refs.markdown_anchors.cache_clear()
        check_doc_refs.line_count.cache_clear()
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name).resolve()
        _write(self.root, 'crates/a/src/decls.rs', ''.join(f'line {n}\n' for n in range(1, 31)))
        _write(
            self.root,
            'docs/spec/target.md',
            '# Target\n\n## CAP-7: Attenuation\n\n## Notes\n\n## Notes\n\n'
            '<a id="entry-limit"></a>\n\n## 8. High-throughput loops\n\n'
            '```md\n## Fenced heading\n```\n',
        )

    def errors(self, body: str) -> list[str]:
        _write(self.root, 'docs/spec/doc.md', body)
        doc = self.root / 'docs/spec/doc.md'
        return list(check_doc_refs.reference_errors(self.root, doc, doc.read_text(encoding='utf-8')))

    def test_real_lines_headings_and_anchors_resolve(self) -> None:
        self.assertEqual(self.errors(
            '# Doc\n\n'
            'See `crates/a/src/decls.rs:30` and `crates/a/src/decls.rs:3-30`.\n'
            'See `docs/spec/target.md#notes-1`.\n'
            '[cap](target.md#cap-7-attenuation), [again](target.md#notes-1), '
            '[setting](target.md#entry-limit), [self](#doc), [code](../../crates/a/src/decls.rs#L2-L4).\n'
            '[ref]: /crates/a/src/decls.rs\n'
            '```md\n[example](missing.md#gone)\n```\n'
            'Literal `[x](missing.md)` stays code.\n'
        ), [])

    def test_stale_lines_report_the_citing_line(self) -> None:
        errors = self.errors(
            '# Doc\n\n| rule | `crates/a/src/decls.rs:31`, `crates/a/src/decls.rs:9-3` |\n'
            '[zero](../../crates/a/src/decls.rs#L0)\n'
        )
        self.assertEqual(errors, [
            'docs/spec/doc.md:3: line 31 is past the end of crates/a/src/decls.rs (30 lines)',
            'docs/spec/doc.md:3: invalid line range 9-3 in crates/a/src/decls.rs',
            'docs/spec/doc.md:4: invalid line range 0-0 in crates/a/src/decls.rs',
        ])

    def test_stale_anchors_and_bad_paths_fail(self) -> None:
        errors = self.errors(
            '# Doc\n\n[old](target.md#cap-7-monotonic-narrowing)\n'
            '[fenced](target.md#fenced-heading)\n'
            '[third](target.md#notes-2)\n'
            '[gone](determinism.md#det-1)\n'
            '[out](../../../outside.md)\n'
            '[anchor on code](../../crates/a/src/decls.rs#holds)\n'
        )
        self.assertEqual(errors, [
            'docs/spec/doc.md:3: missing anchor #cap-7-monotonic-narrowing in docs/spec/target.md',
            'docs/spec/doc.md:4: missing anchor #fenced-heading in docs/spec/target.md',
            'docs/spec/doc.md:5: missing anchor #notes-2 in docs/spec/target.md',
            'docs/spec/doc.md:6: missing repo path docs/spec/determinism.md',
            f'docs/spec/doc.md:7: missing repo path {self.root.parent / "outside.md"}',
            'docs/spec/doc.md:8: anchor #holds needs a Markdown file, not crates/a/src/decls.rs',
        ])

    def test_duplicate_numbering_skips_taken_slugs_and_code_is_not_an_anchor(self) -> None:
        _write(
            self.root,
            'docs/spec/example.md',
            '## Run\n\n## Run\n\n## Run-1\n\n## Step-1\n\n## Step\n\n## Step\n\n'
            'Write `<a id="ghost">` to add an anchor.\n',
        )
        self.assertEqual(check_doc_refs.markdown_anchors(self.root / 'docs/spec/example.md'),
                         {'run', 'run-1', 'run-1-1', 'step-1', 'step', 'step-2'})

    def test_only_an_unambiguous_move_is_suggested(self) -> None:
        _write(self.root, 'docs/spec/other.md', '# Other\n\n## Shared\n')
        self.assertEqual(self.errors('# Doc\n\n[loop](target.md#7-high-throughput-loops)\n[moved](target.md#shared)\n'), [
            'docs/spec/doc.md:3: missing anchor #7-high-throughput-loops in docs/spec/target.md '
            '(now docs/spec/target.md#8-high-throughput-loops?)',
            'docs/spec/doc.md:4: missing anchor #shared in docs/spec/target.md (now docs/spec/other.md#shared?)',
        ])
        _write(self.root, 'docs/spec/third.md', '# Third\n\n## Shared\n')
        check_doc_refs.markdown_anchors.cache_clear()
        self.assertEqual(self.errors('# Doc\n\n[moved](target.md#shared)\n'), [
            'docs/spec/doc.md:3: missing anchor #shared in docs/spec/target.md',
        ])


if __name__ == '__main__':
    unittest.main()
