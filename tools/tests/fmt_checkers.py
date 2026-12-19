#!/usr/bin/env python3
"""Negative-case unit tests for source lint checkers and the sanitizer runner."""

import contextlib
import importlib.util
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

import check_agent_docs
import check_doc_refs
import check_repo_hygiene
import check_spec_narration
import check_workflows
import doc_gate


def load_module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


sanitizers_run = load_module("sanitizers_run", ROOT / "tools/sanitizers/run.py")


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


class SanitizerRunnerTests(unittest.TestCase):
    def test_cli_dx_uses_the_binary_package_for_both_sanitizers(self):
        suites = [suite for suite in sanitizers_run.SUITES if suite.target_args == ("--test", "cli_dx")]
        self.assertCountEqual([suite.tool for suite in suites], ["asan", "tsan"])
        for suite in suites:
            with self.subTest(tool=suite.tool):
                self.assertEqual(suite.crate, "hirsel-cli")
                self.assertEqual((suite.package, suite.cwd_rel), ("hirsel-cli-bin", "crates/hirsel-cli-bin"))

    def test_empty_selection_exits_nonzero(self):
        for argv in (
            ["run.py", "miri", "--crates", "hirsel-cli-args"],
            ["run.py", "miri", "--crates", "hirsel-pack"],
            ["run.py", "tsan", "--crates", "hirsel-cli-args"],
        ):
            with self.subTest(argv=argv), tempfile.TemporaryDirectory() as tmp:
                json_out = Path(tmp) / "summary.json"
                with patch.object(sys, "argv", [*argv, "--json", str(json_out)]), \
                     patch.object(sanitizers_run, "check_toolchain", return_value=(True, "nightly")), \
                     contextlib.redirect_stderr(io.StringIO()):
                    try:
                        code = sanitizers_run.main()
                    except SystemExit as exc:
                        code = exc.code
                self.assertNotEqual(code, 0)
                self.assertFalse(json_out.exists())


class DocGateTests(GitRepoMixin, unittest.TestCase):
    def _fixture(self):
        root = self.make_repo()
        self.write(root, "docs/gated-documents.txt", "docs/guide.md fences\n")
        self.write(root, "docs/guide.md", "# Guide\n\n```hirsel\nfn main() {}\n```\n")
        self.git(root, "add", ".")
        self.git(root, "commit", "-qm", "init")
        return root

    def test_untracked_markdown_with_hirsel_fence_fails(self):
        root = self._fixture()
        self.write(root, "docs/untracked-note.md", "# Draft\n\n```hirsel\nfn bad() {}\n```\n")
        with patch.object(doc_gate.doc_constants, "check", return_value=iter(())):
            errors = list(doc_gate.check(root))
        self.assertTrue(any("docs/untracked-note.md" in err for err in errors), errors)

    def test_clean_fixture_passes_and_missing_listed_doc_fails(self):
        root = self._fixture()
        with patch.object(doc_gate.doc_constants, "check", return_value=iter(())):
            self.assertEqual(list(doc_gate.check(root)), [])
        (root / "docs/guide.md").unlink()
        with patch.object(doc_gate.doc_constants, "check", return_value=iter(())):
            errors = list(doc_gate.check(root))
        self.assertTrue(any("does not exist" in err for err in errors), errors)

    def test_real_examples_page_parses_and_all_16_edits_match_anchors(self):
        page = (ROOT / "docs/examples.md").read_text(encoding="utf-8")
        examples = doc_gate.parse_examples_page(page)
        self.assertEqual([e["number"] for e in examples], list(range(1, 9)))
        self.assertEqual(sum(len(e["edits"]) for e in examples), 16)
        for example in examples:
            self.assertEqual(len(example["edits"]), 2)
            for edit in example["edits"]:
                edited = doc_gate.apply_example_edit(example["source"], edit)
                self.assertNotEqual(edited, example["source"])
        ex3_edit = examples[2]["edits"][0]
        self.assertEqual((ex3_edit["rule"], ex3_edit["primary_line"], ex3_edit["primary_column"], ex3_edit["anchor"]),
                         ("LANG-18", 55, 3, "say"))

    def _examples_fixture(self):
        root = self.make_repo()
        self.write(root, "docs/gated-documents.txt", "docs/examples.md fences\n")
        page = (
            "# Examples\n\n"
            "## 1. First\n\n"
            "```hirsel run\n"
            "pub fn main(out: Stdout) -> Result[(), WriteError] {\n"
            "  stdout.write(out, \"ok\\n\")\n"
            "}\n"
            "```\n\n"
            "Output:\n\n"
            "```text\n"
            "ok\n"
            "```\n\n"
            "Outcome: success.\n\n"
            "Refused edits:\n\n"
            "- Break line 2: refused, LANG-11 at 2:3.\n"
            '  <!-- hirsel-edit {"example":1,"line":2,"op":"replace","original":"  stdout.write(out, \\"ok\\\\n\\")","replacement":"  bad(out)","rule":"LANG-11","primary_line":2,"primary_column":3,"anchor":"bad"} -->\n'
            "- Break line 3: refused, OWN-5 at 3:3.\n"
            '  <!-- hirsel-edit {"example":1,"line":3,"op":"before","original":"}","replacement":"  moved","rule":"OWN-5","primary_line":3,"primary_column":3,"anchor":"moved"} -->\n\n'
            "## 2. Second\n\n"
            "```hirsel run\n"
            "pub fn main(out: Stdout) -> Result[(), WriteError] {\n"
            "  let _ = stdout.write(out, \"drop\\n\")\n"
            "  core.fail(\"stop\")\n"
            "}\n"
            "```\n\n"
            "Output:\n\n"
            "```text\n"
            "drop\n"
            "```\n\n"
            "Outcome: fails with Fail(\"stop\") at 3:3.\n\n"
            "Refused edits:\n\n"
            "- Break line 2: refused, FAIL-11 at 2:11.\n"
            '  <!-- hirsel-edit {"example":2,"line":2,"op":"replace","original":"  let _ = stdout.write(out, \\"drop\\\\n\\")","replacement":"  let _ = ?","rule":"FAIL-11","primary_line":2,"primary_column":11,"anchor":"?"} -->\n'
            "- Break line 3: refused, MEM-4 at 3:3.\n"
            '  <!-- hirsel-edit {"example":2,"line":3,"op":"replace","original":"  core.fail(\\"stop\\")","replacement":"  drop_it","rule":"MEM-4","primary_line":3,"primary_column":3,"anchor":"drop_it"} -->\n'
        )
        self.write(root, "docs/examples.md", page)
        return root, page

    @staticmethod
    def _mock_runner(extra_diag=False, unserved_ex2=False):
        def run(command, cwd, _env):
            src = (cwd / "main.hirsel").read_text(encoding="utf-8")
            sub = command[1]
            if sub == "run":
                if "core.fail" in src:
                    if unserved_ex2:
                        return subprocess.CompletedProcess(command, 70, "", "Tasks requires a staged live target shell\n")
                    return subprocess.CompletedProcess(command, 101, "drop\n", "Fail at main.hirsel:3:3\n")
                return subprocess.CompletedProcess(command, 0, "ok\n", "")
            for needle, rule, line, col in (
                ("bad(out)", "LANG-11", 2, 3),
                ("moved", "OWN-5", 3, 3),
                ("let _ = ?", "FAIL-11", 2, 11),
                ("drop_it", "MEM-4", 3, 3),
            ):
                if needle in src:
                    diags = [{"rule": rule, "primary": {"line": line, "column": col}, "message": "refused"}]
                    if extra_diag:
                        diags.append({"rule": "LANG-18", "primary": {"line": 1, "column": 1}, "message": "extra"})
                    return subprocess.CompletedProcess(
                        command, 1, json.dumps({"v": 2, "result": {"accepted": False}, "diagnostics": diags}), ""
                    )
            return subprocess.CompletedProcess(
                command, 0, json.dumps({"v": 2, "result": {"accepted": True}, "diagnostics": []}), ""
            )
        return run

    def test_examples_verifier_passes_and_catches_all_six_mutations(self):
        root, page = self._examples_fixture()
        runner = self._mock_runner()
        self.assertEqual(
            doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner),
            [],
        )

        # 1. Changed output byte.
        self.write(root, "docs/examples.md", page.replace("```text\nok\n```", "```text\nOK\n```"))
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.assertTrue(any("stdout mismatch" in e for e in errs), errs)

        # 2. Intentional failure changed to success.
        self.write(root, "docs/examples.md", page.replace('Outcome: fails with Fail("stop") at 3:3.', "Outcome: success."))
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.assertTrue(any("expected exit 0" in e for e in errs), errs)

        # 3. Deleted example.
        self.write(root, "docs/examples.md", page.split("## 2. Second")[0])
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.assertTrue(any("expected 2 examples, found 1" in e for e in errs), errs)

        # 4. Duplicated edit.
        dup_line = next(line for line in page.splitlines() if "hirsel-edit" in line)
        self.write(root, "docs/examples.md", page.replace(dup_line, dup_line + "\n" + dup_line, 1))
        with self.assertRaisesRegex(ValueError, "duplicate hirsel-edit"):
            doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)

        # 5. Shifted column (both prose drift and synchronized metadata shift).
        self.write(root, "docs/examples.md", page.replace("LANG-11 at 2:3", "LANG-11 at 2:4"))
        with self.assertRaisesRegex(ValueError, "prose bullet must cite"):
            doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.write(
            root,
            "docs/examples.md",
            page.replace("LANG-11 at 2:3", "LANG-11 at 2:4").replace('"primary_column":3,"anchor":"bad"', '"primary_column":4,"anchor":"bad"'),
        )
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.assertTrue(any("anchor 'bad' not at 2:4" in e for e in errs), errs)

        # 6. Changed old line.
        self.write(root, "docs/examples.md", page.replace('"original":"  core.fail(\\"stop\\")"', '"original":"  other()"'))
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=runner)
        self.assertTrue(any("old line 3 does not match page" in e for e in errs), errs)

        # Unlisted extra diagnostic and unserved base blocking both edits.
        self.write(root, "docs/examples.md", page)
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=self._mock_runner(extra_diag=True))
        self.assertTrue(any("diagnostics" in e for e in errs), errs)
        errs = doc_gate.verify_examples(root, root / "hirsel", expected_examples=2, runner=self._mock_runner(unserved_ex2=True))
        self.assertTrue(any("example 2 run: unserved" in e for e in errs), errs)
        self.assertEqual(sum("unverified because base example 2 failed" in e for e in errs), 2, errs)

    def test_verify_fences_checks_registry_fences_and_fences_std(self):
        root, _ = self._examples_fixture()
        self.write(
            root,
            "docs/gated-documents.txt",
            "docs/examples.md fences\ndocs/std-guide.md fences-std\ndocs/core-guide.md fences\n",
        )
        self.write(
            root,
            "docs/std-guide.md",
            "# Std\n\n```hirsel\nfn ok() {}\n```\n\n```hirsel\n// refused: OWN-5\nfn bad() {}\n```\n",
        )
        self.write(root, "docs/core-guide.md", "# Core\n\n```hirsel\nfn core_only() {}\n```\n")
        seen_locks = {}

        def run(command, cwd, env):
            src = (cwd / "main.hirsel").read_text(encoding="utf-8")
            lock = (cwd / "hirsel.lock").read_text(encoding="utf-8")
            if "fn ok()" in src:
                seen_locks["std"] = '"std@1"' in lock
                return subprocess.CompletedProcess(command, 0, json.dumps({"v": 2, "result": {"accepted": True}, "diagnostics": []}), "")
            if "fn core_only()" in src:
                seen_locks["core"] = '"std@1"' in lock
                return subprocess.CompletedProcess(command, 0, json.dumps({"v": 2, "result": {"accepted": True}, "diagnostics": []}), "")
            if "fn bad()" in src:
                return subprocess.CompletedProcess(
                    command, 1,
                    json.dumps({"v": 2, "result": {"accepted": False}, "diagnostics": [{"rule": "OWN-5", "primary": {"line": 2, "column": 1}, "message": "moved"}]}),
                    "",
                )
            return self._mock_runner()(command, cwd, env)

        with patch.object(doc_gate, "verify_examples", return_value=[]):
            self.assertEqual(doc_gate.verify_fences(root, root / "hirsel", runner=run), [])
        self.assertEqual(seen_locks, {"std": True, "core": False})


class CheckDocRefsTests(GitRepoMixin, unittest.TestCase):
    def _fixture(self):
        root = self.make_repo()
        self.write(root, "crates/hirsel-cli-args/src/lib.rs", '''
commands! {
    "build", "hirsel build [PATH]"
    "test", "hirsel test [PATH]"
}
''')
        self.write(root, "compiler/hirsel-cli-args/flags.hirsel", 'Flag(names: ["--version"])')
        self.write(root, "compiler/hirsel-cli-args/tool_flags.hirsel", 'Flag(names: ["--release", "--all"])')
        self.write(root, "compiler/hirsel-cli-args/types.hirsel", 'Arg(names: ["--help", "-h"])')
        self.write(root, "compiler/hirsel-guest-eval/package_report.hirsel",
                   'const STANDALONE_INSTALLER: String = "curl -fsSL https://hirsel.ai/install.sh | sh"\n')
        install_cmd = (
            "curl -fsSL https://github.com/hirsel-lang/hirsel/releases/download/v0.5.2-pre/install.sh"
            " | env HIRSEL_VERSION=v0.5.2-pre sh"
        )
        self.write(root, "docs/releases/v0.5.2-pre.md", "# Release\n")
        self.write(root, "docs/building.md",
                   "# Build\n\n## The installation\nInstall with `curl -fsSL https://hirsel.ai/install.sh | sh`.\n\n## Next\n")
        self.write(root, "README.md",
                   f"# Doc\n\nRun `hirsel build --release`.\n\n## Install\n\n```sh\n{install_cmd}\n```\n")
        self.write(root, "docs/FAQ.md",
                   f"# FAQ\n\n## Which release do I install?\n\nRun `hirsel build --release`.\n\n```sh\n{install_cmd}\n```\n\n"
                   f"## Ubuntu on WSL2\n\n```sh\n{install_cmd}\n```\n")
        self.write(root, "docs/FIRST-DAY.md",
                   f"# First Day\n\n## Install\n\nRun `hirsel build --release`.\n\n```sh\n{install_cmd}\n```\n")
        for doc in check_doc_refs.DOCS:
            if doc not in {"docs/building.md", "README.md", "docs/FAQ.md", "docs/FIRST-DAY.md"}:
                self.write(root, doc, "# Doc\n\nRun `hirsel build --release`.\n")
        self.write(root, "docs/spec/language.md", "# Spec\n\nUse `hirsel test --all`.\n")
        self.git(root, "add", ".")
        self.git(root, "commit", "-qm", "init")
        return root

    def test_rejects_missing_repo_path_unknown_flag_and_workshop_term(self):
        root = self._fixture()
        self.assertEqual(list(check_doc_refs.check(root)), [])
        self.write(root, "docs/spec/language.md",
                   "# Spec\n\nSee `crates/no-such-crate/src/lib.rs` and `hirsel build --bogus-flag` and workshop.\n")
        errors = list(check_doc_refs.check(root))
        self.assertTrue(any("missing repo path" in e for e in errors), errors)
        self.assertTrue(any("unknown Hirsel flag --bogus-flag" in e for e in errors), errors)
        self.assertTrue(any("workshop" in e.lower() for e in errors), errors)

    def test_rejects_unknown_command_and_installer_mismatch(self):
        root = self._fixture()
        self.write(root, "docs/building.md",
                   "# Build\n\n## The installation\nInstall with `curl https://wrong.example/install.sh`.\n\n## Next\n`hirsel bogus`\n")
        errors = list(check_doc_refs.check(root))
        self.assertTrue(any("STANDALONE_INSTALLER" in e for e in errors), errors)
        self.assertTrue(any("unknown Hirsel command bogus" in e for e in errors), errors)

    def test_checks_commands_gated_documents_from_registry(self):
        root = self._fixture()
        self.write(root, "docs/gated-documents.txt", "docs/custom-cli.md commands\n")
        self.write(root, "docs/custom-cli.md", "# Custom CLI\n\nRun `hirsel build --release`.\n")
        self.assertEqual(list(check_doc_refs.check(root)), [])
        self.write(root, "docs/custom-cli.md", "# Custom CLI\n\nRun `hirsel bogus-cmd` and `hirsel build --bogus-flag`.\n")
        errors = list(check_doc_refs.check(root))
        self.assertTrue(any("docs/custom-cli.md" in e and "unknown Hirsel command bogus-cmd" in e for e in errors), errors)
        self.assertTrue(any("docs/custom-cli.md" in e and "unknown Hirsel flag --bogus-flag" in e for e in errors), errors)


class CheckAgentDocsTests(unittest.TestCase):
    def setUp(self):
        self.commands = {
            'help': dict(options=[dict(names=['--json'])], operands='many', subcommands=[]),
            'docs': dict(options=[], operands='namespace', subcommands=['show', 'list']),
            'docs show': dict(options=[dict(names=['--json', '--app'])], operands='one', subcommands=[]),
            'docs list': dict(options=[dict(names=['--json'])], operands='one', subcommands=[]),
            'run': dict(options=[dict(names=['--grant'])], operands='guest_tail', subcommands=[]),
            'test': dict(options=[dict(names=['--laws'])], operands='one', subcommands=[]),
        }
        self.flags = {'--json', '--app', '--grant', '--laws'}

    def check(self, markdown):
        return list(check_agent_docs.check_document(markdown, self.commands, self.flags))

    def test_selects_command_before_checking_flags(self):
        self.assertEqual(self.check(
            'See `hirsel docs show guide/primer --json` and `hirsel help docs show --json`.\n'
            'Use `hirsel docs show|list --json`.\n'
            'Use `hirsel run --grant "Dir=--test" -- --guest-flag`.\n'
            'The planned `hirsel docs plan`<!-- doc-ref: planned --> is specified elsewhere.\n'
        ), [])
        self.assertEqual(self.check(
            'Use `hirsel docs launch`.\n'
            '```sh\n'
            'sudo hirsel docs show guide/primer \\\n'
            '    --laws\n'
            '```\n'
            'Use `hirsel test [--laws | --typo]`.\n'
            'Use `hirsel docs show guide/primer\n --laws`.\n'
            'Use `hirsel docs show|list --app PATH`.\n'
            'Use `hirsel docs show|bogus --json`.\n'
        ), [
            (1, 'unknown command hirsel docs launch'),
            (3, 'unknown flag --laws for hirsel docs show'),
            (6, 'unknown flag --typo for hirsel test'),
            (7, 'unknown flag --laws for hirsel docs show'),
            (9, 'unknown flag --app for hirsel docs show|list'),
            (10, 'unknown command hirsel docs bogus'),
        ])

    def test_checks_fence_tags_and_stale_text_in_code(self):
        self.assertEqual(self.check('```\nresult.diagnostics\n```\n'), [
            (1, 'code fence needs a language tag'),
            (2, "stale text 'result.diagnostics'"),
        ])

    def test_budget_counts_bytes(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            for path in check_agent_docs.BUDGETS:
                (root / path).parent.mkdir(parents=True, exist_ok=True)
                (root / path).write_text('', encoding='utf-8')
            (root / check_agent_docs.SKILL).write_text('é' * 1751, encoding='utf-8')
            self.assertEqual(list(check_agent_docs.check(root, self.commands)), [
                'skills/hirsel/SKILL.md: 3502 bytes exceeds the 3500-byte budget',
            ])


class CheckSpecNarrationTests(GitRepoMixin, unittest.TestCase):
    def _fixture(self, spec_text, clean_list="docs/spec/sample.md\n"):
        root = self.make_repo()
        self.write(root, "docs/spec/sample.md", spec_text)
        self.write(root, "tools/spec_narration_clean.txt", clean_list)
        self.git(root, "add", ".")
        self.git(root, "commit", "-qm", "init")
        return root

    def test_blocking_fails_on_narration_version_stamp_and_empty_clean_list(self):
        clean_root = self._fixture("# Spec\n\nThe runtime enforces the configured memory bound.\n")
        with contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(check_spec_narration.check(clean_root, blocking=True))

        dirty_root = self._fixture("# Spec\n\nPreviously the runtime used v1.2 and lane 5169.\n")
        with contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertFalse(check_spec_narration.check(dirty_root, blocking=True))
        self.assertIn("narration", err.getvalue())
        self.assertIn("version stamp", err.getvalue())
        self.assertIn("lane/ruling reference", err.getvalue())

        empty_list_root = self._fixture("# Spec\n\nClean.\n", clean_list="")
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertFalse(check_spec_narration.check(empty_list_root, blocking=True))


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
