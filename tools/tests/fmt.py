#!/usr/bin/env python3
"""Exercise the formatting, lint and Buck gate entry points."""

from contextlib import ExitStack, contextmanager, redirect_stderr, redirect_stdout
import hashlib
import io
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / 'tools/buck2'), str(ROOT / 'tools')]
import ci_gates
import fmt
import format_cases
import format_printer
import lint
from gate_paths import Changes


class Fixture(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.git('init', '-q', '-b', 'main')
        self.git('config', 'user.name', 'test')
        self.git('config', 'user.email', 'test@example.invalid')
        self.write('.gitignore', '.buck2/\n')
        self.write('Cargo.toml', '[workspace]\nmembers = ["crates/*"]\n[workspace.package]\nedition = "2024"\n')
        self.write('crates/example/Cargo.toml', '[package]\nname = "example"\nedition = "2021"\n')
        self.write('crates/example/src/lib.rs', 'fn old() {}\n')
        self.write('src/lib.rs', '')
        self.write('core/front/cases/case.hirsel', 'fn f() -> u64 {\n    1\n}\n')
        self.write('core/front/cases/deleted.hirsel', 'fn f() {}\n')
        self.write('core/front/cases/legacy.hirsel', 'fn old() {}\n')
        self.printer_log = self.root / '.buck2/printer-invocations.jsonl'
        printer = self.write('.buck2/bin/direct-printer', f'''#!/usr/bin/env python3
# The fixture's Direct printer: it refuses unbalanced parentheses and otherwise spaces `){{`,
# collapses mid-line doubled spaces and ends with a newline. Selection is what these tests check.
import json, re, sys
data = sys.stdin.read()
with open({str(self.printer_log)!r}, 'a') as log:
    log.write(json.dumps([*sys.argv[1:], data]) + '\\n')
if data.count('(') != data.count(')'):
    sys.exit('refused')
text = re.sub(r'(\\S)  +', r'\\1 ', data.replace('){{', ') {{'))
sys.stdout.write(text if text.endswith('\\n') else text + '\\n')
''')
        printer.chmod(0o755)
        self.projections = self.write('fixture-projections.json', '{}')
        compiler = self.write('.buck2/bin/hirsel', '#!/bin/sh\nexit 0\n')
        compiler.chmod(0o755)
        self.buck_log = self.root / '.buck2/buck.jsonl'
        buck = self.write('.buck2/bin/buck2', f'''#!/usr/bin/env python3
import json, os, sys
with open({str(self.buck_log)!r}, 'a') as log:
    log.write(json.dumps(sys.argv[1:]) + '\\n')
if '--show-json-output' in sys.argv:
    artifacts = {{'{ci_gates.COMPILER}': {str(compiler)!r},
                  '{ci_gates.RUNTIME_PIC}': 'fixture-runtime.a'}}
    target = sys.argv[-1]
    print(json.dumps({{target: artifacts[target]}}))
elif sys.argv[-1] == '{ci_gates.DARWIN_IMPORT_LAW}':
    sys.exit(int(os.environ.get('FIXTURE_DARWIN_STATUS', '0')))
''')
        buck.chmod(0o755)
        self.write(fmt.RUSTFMT, '#!/bin/sh\nexit 0\n').chmod(0o755)
        self.write('tools/buck2/sync.py', '')
        # The fixture's notice record: NOTICES.md and NOTICES-aarch64.md are renders of the
        # inventory beside them, as tools/toolchain-dist/notices.py --check states the law.
        self.write('tools/toolchain-dist/inventory.txt', '# Distribution notices\n\n| `hirsel` | the compiler |\n')
        for record in ('NOTICES.md', 'NOTICES-aarch64.md'):
            self.write(record, (self.root / 'tools/toolchain-dist/inventory.txt').read_text())
        self.write('tools/toolchain-dist/notices.py', '''#!/usr/bin/env python3
import sys
from pathlib import Path
root = Path(__file__).resolve().parents[2]
assert sys.argv[1:] == ['--check'], sys.argv
render = (root / 'tools/toolchain-dist/inventory.txt').read_text()
stale = [name for name in ('NOTICES.md', 'NOTICES-aarch64.md')
         if (root / name).read_text() != render]
if stale:
    print(f'notices: {", ".join(stale)} is stale: run tools/toolchain-dist/notices.py --write',
          file=sys.stderr)
    sys.exit(2)
''')
        self.write('core/std/API-INDEX.md', 'current')
        self.write('docs/gated-documents.txt',
                   'docs/PRIMER.md fences-std commands\n'
                   'docs/COOKBOOK.md fences-std\n'
                   'docs/place-store.md commands\n'
                   'third-party/NOTICES.md exempt: license text\n')
        self.write('core/tools/settings_reference.py', 'import sys\nassert "--check" in sys.argv\n')
        self.write('editors/tree-sitter-hirsel/check-local', 'import sys\nassert "--check-only" in sys.argv\n')
        for script_path, flag in (
            ('compiler/hirsel-compiler/project_format.py', '--check'),
            ('compiler/hirsel-compiler/project_codec.py', '--check'),
            ('compiler/hirsel-compiler/project_heap.py', '--check'),
            ('tools/toolchain-dist/release_version.py', '--floor'),
        ):
            self.write(script_path, f'import sys\nassert sys.argv[1:] == [{flag!r}], sys.argv\n')
        self.write('core/tools/check_std_api_recipes.py', '''import os, sys
print('API signatures')
sys.exit(int(os.environ.get('FIXTURE_RECIPES_STATUS', '0')))
''')
        self.write('core/tools/std_api_index.py', '''import os, subprocess, sys
from pathlib import Path

assert sys.argv[1:] == ['--check']
subprocess.run([os.environ['HIRSEL']], check=True)
index = Path(__file__).resolve().parents[1] / 'std/API-INDEX.md'
sys.exit(index.read_text() != 'current')
''')
        self.git('add', '.')
        self.git('commit', '-qm', 'base')
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        patches = ExitStack()
        self.addCleanup(patches.close)
        for module in (fmt, lint, ci_gates, format_cases):
            patches.enter_context(patch.object(module, 'ROOT', self.root))
        patches.enter_context(patch.object(ci_gates, 'BUCK2', buck))

        @contextmanager
        def fixture_printer(root, output=None):
            yield printer, 'fixture-pin'

        @contextmanager
        def fixture_projection():
            yield lambda manifest, data=None: format_cases.hcfg.projected(
                self.root / manifest, projections=self.projections, input_bytes=data)
        patches.enter_context(patch.object(format_printer, 'development_printer', fixture_printer))
        patches.enter_context(patch.object(format_cases, 'development_projection', fixture_projection))
        patches.enter_context(patch.dict(sys.modules, {'settings_reference': SimpleNamespace(
            DECLARATIONS=(), operator_inputs=lambda: ['docs/operator-settings.md'])}))

    def git(self, *args):
        return subprocess.check_output(['git', *args], cwd=self.root, text=True)

    def write(self, path, text):
        file = self.root / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(text)
        return file

    def run_result(self, main, *args):
        output = io.StringIO()
        run = subprocess.run

        def capture(command, **kwargs):
            if any(key in kwargs for key in ('stdout', 'stderr', 'capture_output')):
                return run(command, **kwargs)
            done = run(command, capture_output=True, **kwargs)
            output.write(os.fsdecode(done.stdout))
            output.write(os.fsdecode(done.stderr))
            return done

        with redirect_stdout(output), redirect_stderr(output), patch('subprocess.run', side_effect=capture):
            status = main(args)
        return status, output.getvalue()

    def run_ci_result(self, *args):
        return self.run_result(ci_gates.main, *args)

    def run_ci(self, *args):
        return ci_gates.main(args)

    def printer_calls(self):
        return self.log_rows(self.printer_log)

    def printer_calls_with(self, text):
        return [args for args in self.printer_calls() if args[-1] == text]

    def log_rows(self, path):
        return [json.loads(line) for line in path.read_text().splitlines()] if path.exists() else []


class ChangedCases(Fixture):
    def test_noncanonical_changed_case_fails_the_check_and_is_never_rewritten(self):
        case = self.write('core/front/cases/case.hirsel', 'fn f(){1}')
        before = case.read_bytes()
        self.assertEqual(fmt.main([]), 0)
        self.assertEqual(self.run_ci('--cases'), 1)
        self.assertEqual(case.read_bytes(), before, 'case diagnostics must not move')

    def test_changed_canonical_case_does_not_check_unchanged_noncanonical_neighbor(self):
        legacy = self.write('core/front/cases/legacy.hirsel', 'fn old(){1}')
        self.git('add', str(legacy))
        self.git('commit', '-qm', 'unchanged canonical debt')
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        self.write('core/front/cases/case.hirsel', 'fn g() -> u64 {\n    1\n}\n')
        self.assertEqual(self.run_ci('--cases'), 0)
        self.assertEqual(self.printer_calls(), [['source', 'fn g() -> u64 {\n    1\n}\n']])
        self.assertEqual(legacy.read_text(), 'fn old(){1}')
        status, output = self.run_ci_result('--full-tree', '--cases')
        self.assertEqual(status, 1, output)
        self.assertIn('core/front/cases/legacy.hirsel', output)
        self.assertEqual(legacy.read_text(), 'fn old(){1}')

    def test_selection_includes_branch_index_worktree_and_untracked_cases_only(self):
        self.write('core/front/cases/branch.hirsel', 'fn f(){1}')
        self.git('add', 'core/front/cases/branch.hirsel')
        self.git('commit', '-qm', 'branch case')
        self.write('src/lib.rs', '// later unrelated commit\n')
        self.git('add', 'src/lib.rs')
        self.git('commit', '-qm', 'later unrelated commit')
        self.write('core/front/cases/case.hirsel', 'fn f(){2}')
        self.write('core/front/cases/staged.hirsel', 'fn f(){3}')
        self.git('add', 'core/front/cases/staged.hirsel')
        self.write('core/front/cases/untracked.hirsel', 'fn f(){4}')
        (self.root / 'core/front/cases/deleted.hirsel').unlink()
        for file in ['core/front/cases/reports/old.hirsel', 'stdlib/std@1/string.hir',
                     'native-tests/library/format-fixture.hirsel']:
            self.write(file, 'fn old(){1}')
        self.assertEqual(self.run_ci('--cases'), 1)
        self.assertCountEqual(self.printer_calls(), [
            call for n in range(1, 5)
            for call in (['source', f'fn f(){{{n}}}'], ['source', f'fn f() {{{n}}}\n'])
        ])

    def test_no_changed_cases_do_not_build_a_formatter(self):
        with patch.object(format_printer, 'run_cases') as run_cases:
            self.assertEqual(self.run_ci('--cases'), 0)
            (self.root / 'core/front/cases/deleted.hirsel').unlink()
            self.assertEqual(self.run_ci('--cases'), 0)
        run_cases.assert_not_called()

    def test_stale_std_index_fails_without_changing_it(self):
        index = self.write('core/std/API-INDEX.md', 'stale')
        self.assertEqual(self.run_ci('--changed'), 1)
        self.assertEqual(index.read_text(), 'stale')

    def test_compiler_metadata_isolates_xdg_config_home_and_preserves_cache_env(self):
        broken_config = self.root / 'broken-xdg-config'
        (broken_config / 'hirsel').mkdir(parents=True)
        (broken_config / 'hirsel' / 'config.hcfg').write_text('user_v1.Config(routes: [], contexts: [])\n')
        observed = self.root / 'compiler-env.jsonl'
        probe_script = f'''import json, os, sys
from pathlib import Path

xdg_config = os.environ.get('XDG_CONFIG_HOME')
assert xdg_config, 'XDG_CONFIG_HOME must be set'
config_dir = Path(xdg_config)
assert config_dir.is_dir(), f'missing XDG_CONFIG_HOME dir: {{xdg_config}}'
if (config_dir / 'hirsel' / 'config.hcfg').exists():
    sys.stderr.write('unknown field `contexts` in config.hcfg\\n')
    sys.exit(2)
with open({str(observed)!r}, 'a') as log:
    log.write(json.dumps({{
        'script': Path(__file__).name,
        'xdg_config': xdg_config,
        'xdg_cache': os.environ.get('XDG_CACHE_HOME'),
        'hirsel_cache': os.environ.get('HIRSEL_CACHE_DIR'),
    }}) + '\\n')
'''
        self.write('core/tools/std_api_index.py', probe_script)
        self.write('core/tools/check_std_api_recipes.py', probe_script)
        self.write('core/tools/settings_reference.py', f'''import sys

def operator_inputs():
    return ['docs/operator-settings.md']

if __name__ == '__main__':
{chr(10).join("    " + line for line in probe_script.splitlines())}
''')
        cache_home = str(self.root / 'persistent-xdg-cache')
        cache_dir = str(self.root / 'persistent-hirsel-cache')
        env = {
            'XDG_CONFIG_HOME': str(broken_config),
            'XDG_CACHE_HOME': cache_home,
            'HIRSEL_CACHE_DIR': cache_dir,
        }
        with patch.dict(os.environ, env):
            self.assertEqual(ci_gates.check_compiler_metadata(), 0)
            self.assertEqual(ci_gates.check_settings_reference(launch=True, operator=False), 0)
        records = [json.loads(line) for line in observed.read_text().splitlines()]
        self.assertEqual([r['script'] for r in records],
                         ['std_api_index.py', 'check_std_api_recipes.py', 'settings_reference.py'])
        for record in records:
            self.assertNotEqual(record['xdg_config'], str(broken_config))
            self.assertFalse(Path(record['xdg_config']).exists(), 'temporary XDG_CONFIG_HOME must be cleaned up')
            self.assertEqual(record['xdg_cache'], cache_home)
            self.assertEqual(record['hirsel_cache'], cache_dir)

    def test_refusal_fixtures_are_preserved_even_when_their_syntax_parses(self):
        for text in ['// expect: refuse LANG-5 at 2:7\nfn f(\n',
                     '// expect: refuse LANG-15 at 2:16\nfn f(){continue}\n',
                     '// expect: gap OWN-1 at 2:7\nfn f(){}\n']:
            with self.subTest(text=text):
                path = self.write('core/front/cases/case.hirsel', text)
                self.assertEqual(self.run_ci('--cases'), 0)
                self.assertEqual(path.read_text(), text)

    def test_unmarked_syntax_error_is_refused_without_modification(self):
        path = self.write('core/std/broken.hirsel', 'fn broken(')
        self.assertEqual(self.run_ci('--cases'), 1)
        self.assertEqual(path.read_text(), 'fn broken(')

    def test_modified_program_source_is_reported(self):
        path = 'core/programs/store/cache.hirsel'
        self.write(path, 'fn f(){1}')
        status, output = self.run_ci_result('--cases')
        self.assertEqual(status, 1)
        self.assertIn(path, output)
        self.assertEqual(self.printer_calls_with('fn f(){1}'), [['source', 'fn f(){1}']])

    def test_modified_program_refusal_fixture_is_skipped(self):
        path = 'core/programs/store/refusal.hirsel'
        self.write(path, '// expect: refuse LANG-5 at 2:7\nfn f(\n')
        status, _output = self.run_ci_result('--cases')
        self.assertEqual(status, 0)
        self.assertEqual(self.printer_calls(), [])

    def test_foreign_source_reaches_the_restrictive_foreign_parser(self):
        path = 'core/programs/ffi_laws/native.hirsel'
        manifest = self.write('core/programs/ffi_laws/hirsel.hcfg', '''pkg_v1.Package(
    name: "hirsel.ai/ffi_laws",
    version: "1.0.0",
    min_hirsel: "0.4.4",
    charge: ChargeV1,
    sources: [("native.hirsel", "native")],
    dependencies: [],
    foreign: Some([("native", Native(symbols: "hfl_", archives: []))]),
)
''')
        projection = {'version': 1, 'root': 'pkg_v1.Package', 'value': {
            'sources': [('native.hirsel', 'native')],
            'foreign': {'case': 'Some', 'fields': [[('native', {})]]},
        }}
        key = format_cases.hcfg.projection_key('--auto', manifest.read_bytes())
        self.write('fixture-projections.json', json.dumps({
            key: {'status': 0, 'stdout': json.dumps(projection), 'stderr': ''},
        }))
        self.write(path, 'pub fn f(x: u64) -> u64\n')
        status, output = self.run_ci_result('--cases')
        self.assertEqual(status, 0, output)
        self.assertEqual(self.printer_calls_with('pub fn f(x: u64) -> u64\n'), [['foreign', 'pub fn f(x: u64) -> u64\n']])

    def test_all_modes_are_dispatched_from_their_actual_file_roles(self):
        cases = {
            'core/core/int.hirsel': ('signatures', 'pub fn f(x: u64) -> u64\n'),
            'core/core/tests/int.hirsel': ('source', 'fn a() {}\n'),
            'core/std/int.hirsel': ('source', 'fn b() {}\n'),
            'core/programs/m1/files/main.hirsel': ('source', 'fn c() {}\n'),
            'core/langarena/sort.hirsel': ('source', 'fn d() {}\n'),
            'deploy/example.hcfg': ('data', 'settings.Config(\n    enabled: true,\n)\n'),
        }
        for path, (_, source) in cases.items():
            self.write(path, source)
        status, output = self.run_ci_result('--cases')
        self.assertEqual(status, 0, output)
        self.assertCountEqual(self.printer_calls(), [
            [source] if mode == 'data' else [mode, source] for mode, source in cases.values()])


class NoticeRecords(Fixture):
    """The default check owns the notice records: a stale `NOTICES.md`, or a record a shipped-file
    change left behind, fails it without the packaging gate's whole-toolchain build."""

    def setUp(self):
        super().setUp()
        for module, result in ((lint.check_doc_refs, ()), (lint.doc_gate, ()), (lint.check_spec_narration, True)):
            substitute = patch.object(module, 'check', return_value=result)
            substitute.start()
            self.addCleanup(substitute.stop)

    STALE = ('# Distribution notices\n\n| `hirsel` | the compiler |\n'
             '| `libexec/hirsel/store_open` | the sealed store restore and repair helper |\n')

    def test_a_stale_record_fails_the_default_check(self):
        self.write('NOTICES.md', self.STALE)
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 1, output)
        self.assertIn('notices: NOTICES.md is stale', output)

    def test_a_changed_inventory_requires_every_host_record(self):
        self.write('tools/toolchain-dist/inventory.txt', self.STALE)
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 1, output)
        self.assertIn('notices: NOTICES.md, NOTICES-aarch64.md is stale', output)

    def test_a_fresh_record_passes(self):
        self.write('tools/toolchain-dist/inventory.txt', (self.root / 'NOTICES.md').read_text() + '\n')
        for path in ('NOTICES.md', 'NOTICES-aarch64.md'):
            self.write(path, (self.root / 'tools/toolchain-dist/inventory.txt').read_text())
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertIn('lint: notices: pass', output)


class GateSelection(Fixture):
    def setUp(self):
        super().setUp()
        self.source_calls = []
        checks = (
            lint.check_boundaries, lint.check_bug_classes, lint.check_core_names, lint.check_engine_free,
            lint.check_env_vars, lint.check_pool_budgets, lint.check_repo_hygiene, lint.check_runtime_kit,
            lint.check_spec_narration, lint.check_target, lint.check_test_runners,
            lint.check_unreachable_rationale, lint.check_workflows,
        )
        patches = ExitStack()
        self.addCleanup(patches.close)
        for module in checks:
            patches.enter_context(patch.object(module, 'check', self.record(module.__name__, True)))
        patches.enter_context(patch.object(lint.check_file_lengths, 'check_changed', self.record('lengths', True)))
        patches.enter_context(patch.object(lint, 'check_cursor_source_pins', self.record('cursor_source_pins', True)))
        for module in (lint.check_doc_refs, lint.doc_gate):
            patches.enter_context(patch.object(module, 'check', self.record(module.__name__, ())))

    def record(self, name, result):
        def check(*args, **kwargs):
            self.source_calls.append(name)
            return result
        return check

    def test_fmt_and_lint_use_no_buck_in_any_mode(self):
        self.write('crates/example/src/lib.rs', 'fn new() {}\n')
        run = subprocess.run
        with patch('subprocess.run', wraps=run) as commands:
            for args in ([], ['--check'], ['--sync'], ['--full-tree'], ['--check', '--full-tree']):
                self.assertEqual(fmt.main(args), 0)
            for args in ([], ['--full-tree']):
                self.assertEqual(lint.main(args), 0)
        self.assertFalse(any(Path(call.args[0][0]).name == 'buck2' for call in commands.call_args_list))
        self.assertEqual(self.log_rows(self.buck_log), [])

    def test_rust_workflow_and_notices_use_independent_paths(self):
        path = self.write('crates/example/src/lib.rs', 'fn new() {}\n')
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertIn('check_target', self.source_calls)
        self.assertNotIn('check_workflows', self.source_calls)
        self.assertNotIn('lint: notices', output)
        self.assertNotIn('check_test_runners', self.source_calls)

        self.git('checkout', '--', str(path))
        self.source_calls.clear()
        self.write('.github/workflows/test.yml', 'name: test\n')
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertIn('check_workflows', self.source_calls)
        self.assertNotIn('check_target', self.source_calls)
        self.assertNotIn('lint: notices', output)

    def test_sync_runs_only_for_a_build_input_or_explicit_sync(self):
        script = self.root / 'tools/buck2/sync.py'
        path = self.write('docs/design.md', 'Design notes\n')
        run = subprocess.run
        with patch('subprocess.run', wraps=run) as commands:
            self.assertEqual(fmt.main(['--check']), 0)
            self.assertFalse(any(str(script) in call.args[0] for call in commands.call_args_list))
            path.unlink()
            self.write('crates/example/Cargo.toml', '[package]\nname = "example"\nedition = "2024"\n')
            self.assertEqual(fmt.main(['--check']), 0)
        self.assertIn([sys.executable, str(script), '--if-stale'], [call.args[0] for call in commands.call_args_list])

    def test_editor_checks_only_changed_corpus_paths(self):
        for file in ('core/front/cases/new.hirsel', 'docs/spec/syntax.md', 'docs/COOKBOOK.md',
                     'docs/place-store.md', 'core/std/api/config.md', 'deploy/example.hcfg',
                     'editors/tree-sitter-hirsel/grammar.js', 'docs/gated-documents.txt'):
            previous = (self.root / file).read_text() if (self.root / file).exists() else None
            path = self.write(file, (previous or '') + 'changed\n')
            with self.subTest(path=file), patch.object(lint, 'script', return_value=False) as script:
                self.assertEqual(lint.main([]), 1)
                full = file.startswith('editors/') or file == 'docs/gated-documents.txt'
                args = [] if full else ['--paths', './' + file]
                script.assert_called_once_with('editors/tree-sitter-hirsel/check-local', '--check-only', *args)
            if previous is None:
                path.unlink()
            else:
                self.write(file, previous)

        exempt = self.write('third-party/NOTICES.md', 'exempt change\n')
        with patch.object(lint, 'script', return_value=False) as script:
            self.assertEqual(lint.main([]), 0)
            script.assert_not_called()
        exempt.unlink()

    def test_projection_checks_track_library_sources_and_skip_docs(self):
        cases = (
            ('core/std/codec.hirsel', {'compiler/hirsel-compiler/project_format.py',
                                       'compiler/hirsel-compiler/project_codec.py'}),
            ('core/std/hirsel.hcfg', {'compiler/hirsel-compiler/project_codec.py'}),
            ('core/core/tests/sample.hirsel', set()),
        )
        for rel, expected in cases:
            added = self.write(rel, 'fn f() {}\n')
            with self.subTest(path=rel), patch.object(lint, 'script', return_value=True) as script:
                self.assertEqual(lint.main([]), 0)
                called = {call.args[0] for call in script.call_args_list if 'project_' in call.args[0]}
                self.assertEqual(called, expected)
            added.unlink()

    def test_ci_reach_queries_only_when_the_test_universe_changes(self):
        use_query = lambda root: subprocess.run([str(ci_gates.BUCK2), 'uquery', 'tests(root//:)'], cwd=root).returncode == 0
        paths = ('docs/design.md', '.github/workflows/test.yml', 'tools/ci/reach.toml',
                 'crates/example/Cargo.toml', 'crates/example/src/new.rs')
        with patch.object(ci_gates, 'check_ci_reach', side_effect=use_query):
            for file in paths:
                path = self.root / file
                previous = path.read_text() if path.exists() else None
                with self.subTest(path=file):
                    self.write(file, (previous or '') + '# changed\n')
                    self.buck_log.unlink(missing_ok=True)
                    self.assertEqual(self.run_ci('--changed'), 0)
                    self.assertEqual(self.log_rows(self.buck_log),
                                     [] if file == 'docs/design.md' else [['uquery', 'tests(root//:)']])
                if previous is None:
                    path.unlink()
                else:
                    self.write(file, previous)

    def test_changed_compiler_declaration_checks_operator_reference(self):
        source = 'compiler/hirsel-guest-eval/fleet_settings.hirsel'
        reference = SimpleNamespace(DECLARATIONS=(source,), operator_inputs=lambda: [source])
        self.write('core/tools/settings_reference.py', '''import sys
if 'operator' in sys.argv and '--check' in sys.argv:
    sys.exit(7)
''')
        self.git('commit', '-qam', 'operator check')
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        with patch.dict(sys.modules, {'settings_reference': reference}):
            self.write('compiler/hirsel-guest-eval/other.hirsel', '')
            self.assertEqual(self.run_ci('--changed'), 0)
            self.write(source, '')
            self.assertEqual(self.run_ci('--changed'), 7)

    def test_full_ci_runs_every_gate_and_builds_the_compiler_once(self):
        self.write('docs/operator-settings.md', 'Settings\n')
        with patch.object(ci_gates, 'check_ci_reach', return_value=True) as reach:
            status, output = self.run_ci_result('--full-tree')
        self.assertEqual(status, 0, output)
        reach.assert_called_once_with(self.root)
        self.assertEqual(self.log_rows(self.buck_log), [
            ['build', '--keep-going', '--materializations', 'none', 'root//:apple-check'],
            ['test', ci_gates.DARWIN_IMPORT_LAW],
            ['test', '-j4', ci_gates.OPENAT2_SUITE],
            ['build', '--target-platforms', '//tools/buck2:release', '--materializations', 'none',
             'root//:native-host-release-archives'],
            ['build', '--show-json-output', ci_gates.COMPILER],
            ['build', '--show-json-output', ci_gates.RUNTIME_PIC],
        ])

    def test_explicit_heavy_gate_propagates_buck_failure(self):
        with patch.dict(os.environ, {'FIXTURE_DARWIN_STATUS': '7'}):
            self.assertEqual(self.run_ci('--heavy'), 7)
        self.assertEqual(self.log_rows(self.buck_log)[-1], ['test', ci_gates.DARWIN_IMPORT_LAW])


class CursorSourcePins(Fixture):
    @staticmethod
    def _digest(data):
        return hashlib.sha256(
            struct.pack('<Q', len(b'hirsel.text.v1')) + b'hirsel.text.v1' + struct.pack('<Q', len(data)) + data
        ).hexdigest()

    @staticmethod
    def _visibility(pins, *, markers='"work_open_", "work_progress", "work_reject"', fallback='_ => return false,',
                    header='pub(super) fn cursor_source(i: &I, m: &M) -> bool', scrutinee='name.as_str()',
                    tail='hirsel_core_ids::ContentHash::of_bytes(source.as_bytes()).to_string() == expected'):
        arms = '\n'.join(f'        "{name}" => "{digest}",' for name, digest in pins)
        return (f'{header} {{\n    if ![\n        {markers}\n    ].iter().any(|k| text.contains(k)) {{ return true; }}\n'
                f'    let expected = match {scrutinee} {{\n{arms}\n        {fallback}\n    }};\n    {tail}\n}}\n')

    def setUp(self):
        super().setUp()
        self.alpha, self.beta = b'fn a() { work_open_a() }\n', b'fn b() { work_progress() }\n'
        (self.root / 'core/core').mkdir(parents=True, exist_ok=True)
        (self.root / 'core/core/alpha.hirsel').write_bytes(self.alpha)
        (self.root / 'core/core/beta.hirsel').write_bytes(self.beta)
        self.write(lint.CURSOR_PINS, self._visibility([('alpha', self._digest(self.alpha)),
                                                       ('beta', self._digest(self.beta))]))
        self.git('add', 'core/core', lint.CURSOR_PINS)
        self.git('commit', '-qm', 'cursor pins')
        self.git('update-ref', 'refs/remotes/origin/main', 'HEAD')
        patches = ExitStack()
        self.addCleanup(patches.close)
        for module in (lint.check_boundaries, lint.check_bug_classes, lint.check_core_names,
                       lint.check_env_vars, lint.check_target, lint.check_unreachable_rationale):
            patches.enter_context(patch.object(module, 'check', return_value=True))

    def test_stale_module_or_pin_fails_and_matching_update_passes(self):
        pin_file = self.root / lint.CURSOR_PINS
        before, updated = pin_file.read_bytes(), b'fn a() { work_open_a() }\r\n'
        (self.root / 'core/core/alpha.hirsel').write_bytes(updated)
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 1, output)
        self.assertIn(f'alpha (core/core/alpha.hirsel) is stale: pinned {self._digest(self.alpha)}, got {self._digest(updated)}', output)
        self.assertNotIn('beta', output)
        self.assertEqual((pin_file.read_bytes(), self.log_rows(self.buck_log)), (before, []))

        self.write(lint.CURSOR_PINS, self._visibility([('alpha', self._digest(updated)), ('beta', self._digest(self.beta))]))
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertIn('lint: cursor source pins: pass', output)

        self.write(lint.CURSOR_PINS, self._visibility([('alpha', self._digest(updated)), ('beta', '0' * 64)]))
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 1, output)
        self.assertIn('beta (core/core/beta.hirsel) is stale', output)
        self.assertNotIn('alpha', output)

    def test_missing_unpinned_nested_and_ignored_paths(self):
        test_file = self.write('core/core/tests/alpha.hirsel', 'fn t() { work_open_x() }\n')
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertNotIn('cursor source pins', output)
        test_file.unlink()

        for rel, body in (('core/core/gamma.hirsel', 'fn g() { work_progress() }\n'),
                          ('core/core/sub/delta.hirsel', 'fn d() { work_reject() }\n')):
            added = self.write(rel, body)
            with self.subTest(path=rel):
                status, output = self.run_result(lint.main)
                self.assertEqual(status, 1, output)
                self.assertIn(f'({rel}) uses a work cursor without a pin', output)
            added.unlink()

        (self.root / 'core/core/alpha.hirsel').unlink()
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 1, output)
        self.assertIn('alpha (core/core/alpha.hirsel) is missing', output)

    def test_malformed_table_fails_and_harmless_refactor_passes(self):
        valid = [('alpha', self._digest(self.alpha)), ('beta', self._digest(self.beta))]
        bad = {
            'missing fn': 'pub(super) fn other() -> bool { true }\n',
            'missing fallback': self._visibility(valid, fallback=''),
            'permissive fallback': self._visibility(valid, fallback='_ => return true,'),
            'empty pins': self._visibility([]),
            'duplicate pin': self._visibility(valid + [valid[0]]),
            'duplicate marker': self._visibility(valid, markers='"work_open_", "work_open_"'),
            'empty markers': self._visibility(valid, markers=''),
            'uppercase digest': self._visibility([('alpha', valid[0][1].upper()), valid[1]]),
            'short digest': self._visibility([('alpha', 'abcd'), valid[1]]),
            'combined pattern': self._visibility(valid, fallback='"g" | "d" => "' + '0' * 64 + '",'),
        }
        for label, text in bad.items():
            with self.subTest(case=label):
                self.write(lint.CURSOR_PINS, text)
                status, output = self.run_result(lint.main)
                self.assertEqual(status, 1, output)
                self.assertIn('lint: cursor source pins: fail', output)

        refactored = self._visibility(
            valid,
            header='fn cursor_source(ctx: Ctx) -> bool',
            scrutinee='stem',
            markers='"work_open_", "work_progress", "work_reject",',
            fallback='_ => return false',
            tail='digest(text.as_bytes()) == expected',
        ) + '\nfn helper() { let _ = ["other"]; }\n'
        self.write(lint.CURSOR_PINS, refactored)
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertIn('lint: cursor source pins: pass', output)

    def test_unrelated_rust_change_skips_cursor_pin_check(self):
        self.write('crates/example/src/lib.rs', 'fn new() {}\n')
        status, output = self.run_result(lint.main)
        self.assertEqual(status, 0, output)
        self.assertNotIn('cursor source pins', output)


class CorpusInventory(Fixture):
    def test_pinned_printer_is_rechecked_before_warm_reuse_and_report_publication(self):
        import fmt_corpus
        import format_printer

        binary = self.root / '.buck2/bin/direct'
        report = self.write('report.json', 'previous')
        original = b'\x7fELFprinter'
        inputs = [('format.hirsel', 'format', 'first')]
        pin = format_printer.printer_pin(inputs, original)

        def publish(data):
            binary.unlink(missing_ok=True)
            binary.write_bytes(data)
            binary.chmod(0o555)

        def mutate(paths, blobs, program, project):
            self.assertNotEqual(program, binary)
            publish(b'\x7fELFother')
            self.assertEqual(program.read_bytes(), original)
            return []

        projections = self.write('projections.json', '{}')
        digest = hashlib.sha256(b'{}').hexdigest()
        argv = ['fmt_corpus.py', 'HEAD',
                '--printer', str(binary), '--printer-pin', pin, '--output', str(report),
                '--config-projections', str(projections), '--config-projections-sha256', digest]
        with patch.object(sys, 'argv', argv), patch.object(fmt_corpus, 'audit_rows', side_effect=mutate) as audit, \
                patch.object(format_printer, 'printer_inputs', return_value=([], inputs)) as capture:
            publish(original)
            with patch.object(sys, 'argv', argv[:-1] + ['0' * 64]), self.assertRaisesRegex(ValueError, 'differ from pin'):
                fmt_corpus.main()
            binary.unlink()
            with self.assertRaises(FileNotFoundError):
                fmt_corpus.main()
            publish(b'\x7fELFother')
            with self.assertRaisesRegex(ValueError, 'wrong printer'):
                fmt_corpus.main()
            publish(original)
            with self.assertRaisesRegex(ValueError, 'changed during use'):
                fmt_corpus.main()
            with self.assertRaisesRegex(ValueError, 'wrong printer'):
                fmt_corpus.main()
            publish(original)
            capture.return_value = ([], [('format.hirsel', 'format', 'second')])
            with self.assertRaisesRegex(ValueError, 'stale'):
                fmt_corpus.main()
            self.assertEqual(audit.call_count, 1)
            self.assertEqual(report.read_text(), 'previous')

    def test_corpus_printer_uses_each_mode_twice_without_oracle_printing(self):
        import fmt_corpus

        log = self.root / 'corpus-printer.jsonl'
        printer = self.write('.buck2/bin/printer', f"""#!/usr/bin/env python3
import json, sys
data = sys.stdin.buffer.read()
with open({str(log)!r}, 'a') as out:
    out.write(json.dumps([*sys.argv[1:], data.decode()]) + '\\n')
if data.startswith(b'pub fn'):
    assert sys.argv[1:] == ['foreign']
elif data.startswith(b'fn') or b'fn f(' in data:
    assert sys.argv[1:] == ['signatures' if b'header' in data else 'source']
else:
    assert not sys.argv[1:]
if b'refuse' in data and b'// expect:' not in data:
    sys.exit(65)
if b'fn f(\\n' in data:
    sys.exit(65)
if b'changed' in data:
    sys.exit(66)
if b'unstable' in data:
    data += b' '
sys.stdout.buffer.write(data.replace(b'( ', b'('))
""")
        printer.chmod(0o755)
        blobs = {
            'clean.hcfg': b'a.B( 1)\n',
            'changed.hcfg': b'a.B("changed")\n',
            'refuse.hcfg': b'a.B("refuse")\n',
            'unstable.hcfg': b'a.B("unstable")\n',
            'original.hcfg': b'// expect: refuse\na.B("refuse")\n',
            'app.hirsel': b'fn f() {}\n',
            'core/core/lib.hirsel': b'fn header()\n',
            'native.hirsel': b'pub fn native()\n',
            'invalid.hirsel': b'// expect: refuse\nfn f(\n',
        }
        paths = {name: b'blob' for name in blobs}
        with patch.object(format_cases, 'declared_foreign_sources', return_value={'native.hirsel'}):
            rows = fmt_corpus.audit_rows(paths, blobs, printer, None)
        self.assertEqual({r['path']: r['outcome'] for r in rows}, {
            'clean.hcfg': 'canonical-drift', 'changed.hcfg': 'oracle-mismatch',
            'refuse.hcfg': 'formatter-refusal', 'unstable.hcfg': 'non-idempotent',
            'original.hcfg': 'original-only', 'invalid.hirsel': 'syntax-refusal',
            'app.hirsel': 'stable', 'core/core/lib.hirsel': 'stable', 'native.hirsel': 'stable',
        })
        modes = {row[0] if len(row) == 2 else 'data' for row in self.log_rows(log)}
        self.assertEqual(modes, set(fmt_corpus.MODES))

    def test_inventory_reads_one_exact_git_tree_and_its_original_blobs(self):
        import fmt_corpus

        unusual = 'core/front/cases/space and newline\nname.hirsel'
        source = self.write(unusual, '')
        original = b'fn f() {}\r\n'
        source.write_bytes(original)
        self.write('config.hcfg', 'demo.Config()\n')
        (self.root / 'link.hirsel').symlink_to(source)
        self.git('add', '.')
        self.git('commit', '-qm', 'inventory fixture')
        candidate = self.git('rev-parse', 'HEAD').strip()
        source.write_text('worktree bytes')
        self.write('untracked.hirsel', 'untracked bytes')

        sha, paths = fmt_corpus.tracked_corpus(candidate)
        self.assertEqual(sha, candidate)
        self.assertEqual(set(paths), {
            'config.hcfg', 'core/front/cases/case.hirsel', 'core/front/cases/deleted.hirsel',
            'core/front/cases/legacy.hirsel', unusual,
        })
        self.assertEqual(fmt_corpus.committed_bytes(paths)[unusual], original)

    def test_modes_come_only_from_the_pinned_projection_of_the_exact_manifest_bytes(self):
        manifest = self.write('core/programs/ffi_laws/hirsel.hcfg', 'pkg_v1.Package(foreign: Some(native))\n')
        projection = {'version': 1, 'root': 'pkg_v1.Package', 'value': {
            'sources': [('native.hirsel', 'native')],
            'foreign': {'case': 'Some', 'fields': [[('native', {})]]},
        }}
        key = format_cases.hcfg.projection_key('--auto', manifest.read_bytes())
        raw = json.dumps({key: {'status': 0, 'stdout': json.dumps(projection), 'stderr': ''}}).encode()
        pinned = self.root / 'pinned.json'
        pinned.write_bytes(raw)
        digest = hashlib.sha256(raw).hexdigest()
        # A prepared Buck projection that disagrees must never be consulted.
        self.write(format_cases.hcfg.PROJECTIONS, '{}')
        paths = ['core/programs/ffi_laws/hirsel.hcfg', 'core/programs/ffi_laws/native.hirsel',
                 'core/core/int.hirsel', 'core/front/cases/bad.hirsel']
        data = {paths[0]: manifest.read_bytes(), paths[1]: b'pub fn f()\n', paths[2]: b'pub fn g()\n',
                paths[3]: b'// expect: refuse LANG-5 at 1:1\nfn f(\n'}
        with format_cases.declared_projection(pinned, digest) as project:
            self.assertEqual(format_cases.corpus(paths, data.__getitem__, project), {
                paths[0]: ('data', None), paths[1]: ('foreign', None), paths[2]: ('signatures', None),
                paths[3]: ('source', ('refuse', '// expect: refuse LANG-5 at 1:1')),
            })
            manifest.write_text('pkg_v1.Package(foreign: None)\n')
            with self.assertRaisesRegex(ValueError, 'stale config projections'):
                format_cases.corpus(paths, lambda path: (self.root / path).read_bytes(), project)
        with self.assertRaisesRegex(ValueError, 'differ from pin'):
            format_cases.declared_projection(pinned, '0' * 64).__enter__()
        with self.assertRaises(FileNotFoundError):
            format_cases.declared_projection(self.root / 'absent.json', digest).__enter__()

    def test_direct_write_prepares_every_case_and_writes_nothing_after_any_refusal(self):
        import format_printer
        printer = self.write('printer', '#!/bin/sh\nread -r line\n'
                             'case "$line" in *broken*) echo refused >&2; exit 65;; esac\n'
                             'printf "%s\\n" "$line" | tr a-z A-Z\n')
        printer.chmod(0o755)
        cases = {'core/std/a.hirsel': 'source', 'core/std/b.hirsel': 'source'}
        self.write('core/std/a.hirsel', 'fn a\n')
        self.write('core/std/b.hirsel', 'broken\n')
        stderr = io.StringIO()
        with redirect_stderr(stderr):
            self.assertEqual(format_printer.format_cases_with(self.root, printer, cases, write=True), 1)
        self.assertIn('core/std/b.hirsel: source formatter refused: refused', stderr.getvalue())
        self.assertEqual((self.root / 'core/std/a.hirsel').read_text(), 'fn a\n')
        self.write('core/std/b.hirsel', 'FN B\n')
        stdout = io.StringIO()
        with redirect_stdout(stdout):
            self.assertEqual(format_printer.format_cases_with(self.root, printer, cases, write=False), 1)
        self.assertEqual(stdout.getvalue(), 'core/std/a.hirsel\n')
        self.assertEqual((self.root / 'core/std/a.hirsel').read_text(), 'fn a\n')
        self.assertEqual(format_printer.format_cases_with(self.root, printer, cases, write=True), 0)
        self.assertEqual((self.root / 'core/std/a.hirsel').read_text(), 'FN A\n')
        self.assertEqual(format_printer.format_cases_with(self.root, printer, cases, write=False), 0)

    def test_direct_check_and_write_reject_noncanonical_and_non_idempotent_outputs(self):
        import format_printer
        printer = self.write('idemp-printer', '#!/usr/bin/env python3\nimport sys\n'
                             'data = sys.stdin.buffer.read()\n'
                             'if b"unstable" in data:\n'
                             '    sys.stdout.buffer.write(data + b" ")\n'
                             'else:\n'
                             '    sys.stdout.buffer.write(data.replace(b"( ", b"("))\n')
        printer.chmod(0o755)
        self.write('clean.hcfg', 'a.B( 1)\n')
        stdout, stderr = io.StringIO(), io.StringIO()
        with redirect_stdout(stdout), redirect_stderr(stderr):
            status = format_printer.format_cases_with(self.root, printer, {'clean.hcfg': 'data'}, write=False)
        self.assertEqual(status, 1)
        self.assertEqual(stdout.getvalue(), 'clean.hcfg\n')
        self.assertEqual(stderr.getvalue(), '')
        self.assertEqual((self.root / 'clean.hcfg').read_text(), 'a.B( 1)\n')

        self.write('unstable.hcfg', 'a.B("unstable")\n')
        cases = {'clean.hcfg': 'data', 'unstable.hcfg': 'data'}
        for write in (False, True):
            stdout, stderr = io.StringIO(), io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                status = format_printer.format_cases_with(self.root, printer, cases, write=write)
            self.assertEqual(status, 1, f'write={write}')
            self.assertIn('unstable.hcfg: data formatter refused: non-idempotent', stderr.getvalue(), f'write={write}')
            self.assertEqual(stdout.getvalue(), '', f'write={write}')
            self.assertEqual((self.root / 'clean.hcfg').read_text(), 'a.B( 1)\n', f'write={write}')
            self.assertEqual((self.root / 'unstable.hcfg').read_text(), 'a.B("unstable")\n', f'write={write}')

if __name__ == '__main__':
    unittest.main()
