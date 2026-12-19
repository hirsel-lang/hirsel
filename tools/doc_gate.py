#!/usr/bin/env python3
"""Check the registry of gated documents, docs/gated-documents.txt.

Each tracked or untracked Markdown file with a `hirsel` or untagged fence must be listed, as gated or
exempt with a reason; docs/spec/*.md and core/std/api/*.md are gated as directories. A
listed file must exist, and an exempt one must still have such a fence. The Buck fence
harness derives its inputs from this registry. A `max-bytes=N` gate caps the file at N bytes. The
limits and defaults the Store, search, vector and doc specs quote must equal the
constants that define them (tools/doc_constants.py).
Optional --recipes runs the registered rendered recipes in isolated homes.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

import doc_constants

ROOT = Path(__file__).resolve().parents[1]
REGISTRY = 'docs/gated-documents.txt'
RENDERED = 'rendered:'
DIRECTORIES = ('docs/spec/', 'core/std/api/')
GATES = ('fences', 'fences-std', 'commands')
CAP = re.compile(r'max-bytes=([1-9][0-9]*)')
FENCE = re.compile(r'^\s*```(hirsel\b.*)?\s*$')


def registry(root):
    entries = {}
    lines = (root / REGISTRY).read_text(encoding='utf-8').splitlines()
    for number, line in enumerate(lines, 1):
        if not line.strip() or line.startswith('#'):
            continue
        path, _, rest = line.partition(' ')
        location = f'{REGISTRY}:{number}'
        if path in entries:
            raise ValueError(f'{location}: {path} is listed twice')
        if path.startswith(RENDERED):
            relative = Path(path.removeprefix(RENDERED))
            kind, _, recipe = rest.partition('=')
            if relative.is_absolute() or '..' in relative.parts or relative.suffix != '.md':
                raise ValueError(f'{location}: expected a relative rendered Markdown path')
            if kind != 'recipe' or recipe not in RECIPES:
                raise ValueError(f'{location}: unknown rendered recipe {rest!r}')
            entries[path] = [rest]
            continue
        if rest.startswith('exempt:'):
            if not rest.removeprefix('exempt:').strip():
                raise ValueError(f'{location}: an exempt entry needs a reason')
            entries[path] = None
            continue
        gates = rest.split()
        for gate in gates:
            if gate not in GATES and not CAP.fullmatch(gate):
                raise ValueError(f'{location}: unknown gate {gate!r}')
        if not gates:
            raise ValueError(f'{location}: name a gate or exempt: with a reason')
        entries[path] = gates
    return entries


def fenced(text):
    """Whether `text` opens a `hirsel` or untagged fence."""
    inside = False
    for line in text.splitlines():
        if not line.strip().startswith('```'):
            continue
        if not inside and FENCE.match(line):
            return True
        inside = not inside
    return False


def check(root):
    entries = registry(root)
    files = subprocess.run(
        ['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard', '--', '*.md'],
        cwd=root, check=True, capture_output=True, text=True).stdout.split('\0')
    for path in sorted(set(files)):
        if not path or path.startswith(DIRECTORIES) or path in entries or not (root / path).is_file():
            continue
        if fenced((root / path).read_text(encoding='utf-8')):
            yield f'{path}: has hirsel or untagged fences; list it in {REGISTRY} as gated or exempt'
    for path, gates in entries.items():
        if path.startswith(RENDERED):
            continue
        file = root / path
        if not file.is_file():
            yield f'{REGISTRY}: {path} does not exist'
        elif gates is None and not fenced(file.read_text(encoding='utf-8')):
            yield f'{REGISTRY}: {path} has no hirsel or untagged fence; drop its exempt entry'
            continue
        for gate in gates or ():
            cap = CAP.fullmatch(gate)
            size = file.stat().st_size if file.is_file() else 0
            if cap and size > int(cap[1]):
                yield f'{path}: {size} bytes, over its cap of {cap[1]}; cut it or raise {gate} with a reason'
    yield from doc_constants.check(root)


PREFIX = '/opt/hirsel'
WORK = '/work'


def require(condition, message):
    if not condition:
        raise ValueError(message)


def block(markdown, heading, language, contains=''):
    sections = re.split(r'^## (.+)$', markdown, flags=re.M)
    matches = [body for title, body in zip(sections[1::2], sections[2::2]) if title == heading]
    require(len(matches) == 1, f'expected one heading {heading!r}')
    fences = re.findall(r'^```([^\n]*)\n(.*?)^```\s*$', matches[0], re.M | re.S)
    selected = [body for info, body in fences if info == language and contains in body]
    require(len(selected) == 1, f'{heading}: expected one {language} fence containing {contains!r}')
    return selected[0]


def command_line(script, prefix):
    matches = [line for line in script.splitlines()
               if line.split(' #', 1)[0].strip() == prefix]
    require(len(matches) == 1, f'expected one documented {prefix!r} command')
    return matches[0]


def shell(work, toolchain, script, *, directory=WORK, expected=0):
    # The clean root exposes the installation, a new writable home, and OS tools.
    # The recipe can reach neither the checkout nor any caller caches or credentials.
    (work / 'home').mkdir(exist_ok=True)
    sandbox = [
        'bwrap', '--unshare-all', '--die-with-parent', '--proc', '/proc', '--dev', '/dev',
        '--tmpfs', '/tmp', '--ro-bind', '/usr', '/usr', '--ro-bind', '/bin', '/bin',
        '--ro-bind', '/lib', '/lib', '--ro-bind-try', '/lib64', '/lib64',
        '--ro-bind', str(toolchain), PREFIX, '--bind', str(work), WORK, '--chdir', directory,
        '--setenv', 'HOME', f'{WORK}/home', '--setenv', 'PATH', f'{PREFIX}:/usr/bin:/bin',
        '--setenv', 'TMPDIR', '/tmp', '--setenv', 'LC_ALL', 'C', '--setenv', 'HIRSEL_JOBS', '2',
    ]
    # Match the Buck2 launcher: /proc/self/net follows the calling namespace.
    require_offline = '''{
    read -r header
    read -r columns
    IFS=' :' read -r interface counters
    [ "$interface" = lo ]
    if read -r extra; then
        exit 2
    fi
} </proc/self/net/dev
'''
    result = subprocess.run([*sandbox, '--', '/bin/sh', '-ex'], input=require_offline + script,
                            text=True, capture_output=True, env={'PATH': os.defpath})
    require(result.returncode == expected,
            f'expected exit {expected}, got {result.returncode}\n{result.stderr}{result.stdout}')
    print(result.stderr, end='', flush=True)
    print(result.stdout, end='', flush=True)
    return result.stdout + result.stderr


def passed(output, count):
    summary = f'test result: {count} passed, 0 failed, 0 timed out, 0 cached, 0 not run'
    require(summary in output.splitlines(), f'expected a fresh test pass: {summary}')


def first_project(work, toolchain, markdown):
    script = block(markdown, 'Your first project', 'sh')
    require(re.search(r'^hirsel build .*--release .*build\.root_limit=[1-9][0-9]*\b', script, re.M),
            'the first-project recipe must build a release with an explicit root limit')
    output = shell(work, toolchain, 'hirsel --version\n' + script)
    require(re.match(r'hirsel [0-9]+\.[0-9]+\.[0-9]+', output), 'missing installed version on the first line')
    require(any(line.startswith('accepted: ') for line in output.splitlines()),
            'check did not accept the project')
    passed(output, 1)
    require('Hello, Hirsel!' in output.splitlines(), 'run did not print the scaffold greeting')
    released = shell(work, toolchain, './hello\n', directory=f'{WORK}/hello')
    require('Hello, Hirsel!' in released.splitlines(), 'release executable did not print the scaffold greeting')


def grant_repair(work, toolchain, markdown):
    greeting_test = '@test\nfn greets('
    sources = block(markdown, '9. Tests and packages', 'hirsel', greeting_test)
    commands = block(markdown, '10. The loop', 'sh')
    scaffold = command_line(commands, 'hirsel new app && cd app')
    check = command_line(commands, 'hirsel check')
    test = command_line(commands, 'hirsel test')
    shell(work, toolchain, scaffold + '\n')
    project = work / 'app'
    (project / 'tests.hirsel').write_text(sources[sources.index(greeting_test):], encoding='utf-8')
    directory = f'{WORK}/app'
    output = shell(work, toolchain, check + '\n', directory=directory)
    require(any(line.startswith('accepted: ') for line in output.splitlines()),
            'check did not accept the test source')
    refused = shell(work, toolchain, test + '\n', directory=directory, expected=1)
    require('local/app@1/tests/greets: did not start' in refused
            and 'grant `Stdout` for parameter `out`' in refused
            and '`tests.grants` in `hirsel.hcfg`' in refused,
            'test did not refuse the missing manifest grant with the documented repair')
    config = project / 'hirsel.hcfg'
    text = config.read_text(encoding='utf-8')
    require(text.count('grants: []') == 1, 'scaffold needs one empty test grants list')
    config.write_text(text.replace('grants: []', 'grants: [Stdout]'), encoding='utf-8')
    passed(shell(work, toolchain, test + '\n', directory=directory), 1)


def offline_pack(work, toolchain, markdown):
    script = block(markdown, 'Pack a library offline', 'sh')
    output = shell(work, toolchain, script)
    passed(output, 1)
    require(re.search(r'^example\.com/bytesize@\d+ \S+ sha256:[0-9a-f]{64}$', output, re.M),
            'pack did not report the scoped package and content root')
    require('pub fn answer(' in output, 'inspect did not show the scaffolded library interface')
    for name in ('bytesize.hpkg', 'bytesize.closure'):
        with (work / name).open('rb') as result:
            require(result.read(8) == b'HIRSCLOS', f'{name} has no closure header')


RECIPES = {'first-project': first_project, 'grant-repair': grant_repair, 'offline-pack': offline_pack}

EXAMPLE_HEADING = re.compile(r'^## (\d+)\.\s+')
EXAMPLE_EDIT_MARKER = re.compile(r'^\s*<!--\s*hirsel-edit\s+(\{.*\})\s*-->\s*$')
EXAMPLE_EDIT_KEYS = frozenset({
    'example', 'line', 'op', 'original', 'replacement',
    'rule', 'primary_line', 'primary_column', 'anchor',
})
ENTRY_CAPABILITY = re.compile(
    r':\s*(Stdout|Stderr|Stdin|Dir|Net|Clock|Random|Env|Args|Tasks)\b'
)
REFUSED_RULE = re.compile(r'//\s*refused:\s*([A-Z]+-\d+)')
FENCE_OPEN = re.compile(r'^(\s*)```(.*)$')


def _canonical_lock(package_name, deps):
    edges = ', '.join(f'"{dep}@1"' for dep in deps)
    rows = [
        f'        ("{package_name}@1", LockRow(\n'
        '            kind: Member(\n'
        '                version: "1.0.0",\n'
        '                dir: ".",\n'
        '            ),\n'
        f'            edges: [{edges}],\n'
        '        )),'
    ]
    for dep in deps:
        rows.append(
            f'        ("{dep}@1", LockRow(\n'
            '            kind: Toolchain,\n'
            '            edges: [],\n'
            '        )),'
        )
    return (
        '// hirsel.lock: written by hirsel; do not edit.\n'
        'pkg_v1.Lock(\n'
        '    packages: [\n'
        + '\n'.join(rows)
        + '\n    ],\n'
        ')\n'
    )


def _entry_grants(source):
    for line in source.splitlines():
        if line.lstrip().startswith('pub fn main('):
            return ENTRY_CAPABILITY.findall(line)
    return []


def _write_offline_package(directory, package_name, source, *, deps=(), root_limit=1048576):
    directory.mkdir(parents=True, exist_ok=True)
    (directory / 'main.hirsel').write_text(source, encoding='utf-8')
    dep_rows = [
        f'("{dep}", Toolchain(package: "{dep}", major: 1, authority: []))'
        for dep in deps
    ]
    has_main = bool(re.search(r'^\s*pub\s+fn\s+main\b', source, re.M))
    grants = _entry_grants(source) if has_main else []
    program = (
        f'Some(Program(module: Some("main"), grants: Some([{", ".join(grants)}])))'
        if has_main else 'None'
    )
    hcfg = (
        'pkg_v1.Package(\n'
        f'    name: "{package_name}",\n'
        '    version: "1.0.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("main.hirsel", "main")],\n'
        f'    dependencies: [{", ".join(dep_rows)}],\n'
        f'    build: Some(Build(root_limit: Some({root_limit}))),\n'
        f'    program: {program},\n'
        ')\n'
    )
    (directory / 'hirsel.hcfg').write_text(hcfg, encoding='utf-8')
    (directory / 'hirsel.lock').write_text(_canonical_lock(package_name, deps), encoding='utf-8')


def parse_examples_page(text):
    """Parse published `docs/examples.md` bases, outputs, outcomes and structured edits."""
    examples = []
    seen_edits = set()
    current = None
    state = None
    buf = []
    bullet_lines = []
    for lineno, line in enumerate(text.splitlines(), 1):
        if state == 'src':
            if line.strip() == '```':
                current['source'] = '\n'.join(buf) + '\n'
                state = 'after_src'
                buf = []
            else:
                buf.append(line)
            continue
        if state == 'out':
            if line.strip() == '```':
                current['output'] = '\n'.join(buf) + '\n'
                state = 'after_out'
                buf = []
            else:
                buf.append(line)
            continue

        heading = EXAMPLE_HEADING.match(line)
        if heading:
            current = {
                'number': int(heading[1]),
                'heading_line': lineno,
                'source': None,
                'output': None,
                'outcome': None,
                'edits': [],
            }
            examples.append(current)
            state = 'body'
            bullet_lines = []
            continue
        if current is None:
            continue
        if line.strip() == '```hirsel run':
            require(current['source'] is None, f'example {current["number"]}: duplicate hirsel run fence')
            state = 'src'
            buf = []
            continue
        if state == 'after_src' and line.strip() == '```text':
            state = 'out'
            buf = []
            continue
        if line.startswith('Outcome:'):
            require(current['outcome'] is None, f'example {current["number"]}: duplicate Outcome line')
            current['outcome'] = line.strip()
            continue
        if line.strip() == 'Refused edits:':
            state = 'edits'
            bullet_lines = []
            continue
        if state == 'edits':
            marker = EXAMPLE_EDIT_MARKER.match(line)
            if marker:
                try:
                    edit = json.loads(marker[1])
                except json.JSONDecodeError as error:
                    raise ValueError(f'line {lineno}: invalid hirsel-edit JSON: {error}') from None
                require(isinstance(edit, dict) and set(edit) == EXAMPLE_EDIT_KEYS,
                        f'line {lineno}: hirsel-edit must have exact keys {sorted(EXAMPLE_EDIT_KEYS)}')
                require(edit['example'] == current['number'],
                        f'line {lineno}: hirsel-edit example {edit["example"]} != heading {current["number"]}')
                require(edit['op'] in ('replace', 'before'),
                        f'line {lineno}: unsupported hirsel-edit op {edit["op"]!r}')
                for key in ('line', 'primary_line', 'primary_column'):
                    require(isinstance(edit[key], int) and edit[key] >= 1,
                            f'line {lineno}: hirsel-edit {key} must be a positive integer')
                for key in ('original', 'replacement', 'rule', 'anchor'):
                    require(isinstance(edit[key], str), f'line {lineno}: hirsel-edit {key} must be a string')
                require(bool(edit['rule']) and bool(edit['anchor']),
                        f'line {lineno}: hirsel-edit rule and anchor must be non-empty')
                identity = (edit['example'], edit['line'])
                require(identity not in seen_edits,
                        f'line {lineno}: duplicate hirsel-edit for example {identity[0]} line {identity[1]}')
                seen_edits.add(identity)
                prose = ' '.join(item.strip() for item in bullet_lines)
                expected_ref = f'{edit["rule"]} at {edit["primary_line"]}:{edit["primary_column"]}'
                require(expected_ref in prose,
                        f'line {lineno}: prose bullet must cite {expected_ref!r}')
                current['edits'].append(edit)
                bullet_lines = []
            elif line.startswith('- '):
                bullet_lines = [line]
            elif line.strip() and bullet_lines:
                bullet_lines.append(line)
    for example in examples:
        n = example['number']
        require(example['source'] is not None, f'example {n}: missing hirsel run fence')
        require(example['output'] is not None, f'example {n}: missing Output text fence')
        require(example['outcome'] is not None, f'example {n}: missing Outcome line')
    return examples


def apply_example_edit(source, edit):
    """Apply one structured edit to a fresh copy of `source` and verify old line and anchor."""
    lines = source.splitlines()
    line_no = edit['line']
    if line_no < 1 or line_no > len(lines):
        raise ValueError(f'old line {line_no} is out of range (1..{len(lines)})')
    if lines[line_no - 1] != edit['original']:
        raise ValueError(f'old line {line_no} does not match page')
    if edit['op'] == 'replace':
        edited = lines[:line_no - 1] + [edit['replacement']] + lines[line_no:]
    elif edit['op'] == 'before':
        edited = lines[:line_no - 1] + [edit['replacement'], lines[line_no - 1]] + lines[line_no:]
    else:
        raise ValueError(f'unknown edit op {edit["op"]!r}')
    pl, pc, anchor = edit['primary_line'], edit['primary_column'], edit['anchor']
    if pl < 1 or pl > len(edited):
        raise ValueError(f'anchor line {pl} is out of range (1..{len(edited)})')
    target_line = edited[pl - 1]
    if target_line[pc - 1:pc - 1 + len(anchor)] != anchor:
        raise ValueError(f'anchor {anchor!r} not at {pl}:{pc}')
    return '\n'.join(edited) + '\n'


def _default_runner(command, cwd, env):
    return subprocess.run(command, cwd=cwd, env=env, capture_output=True, text=True, timeout=60)


def _diagnostic_bag(stdout):
    try:
        payload = json.loads(stdout)
    except json.JSONDecodeError as error:
        return None, f'invalid check JSON: {error}'
    if payload.get('v') != 2:
        return None, f'unexpected JSON envelope version {payload.get("v")!r}'
    diags = payload.get('diagnostics') or []
    bag = []
    for diag in diags:
        rule = diag.get('rule')
        primary = diag.get('primary') or {}
        line, col = primary.get('line'), primary.get('column')
        if not rule or not isinstance(line, int) or not isinstance(col, int):
            return None, f'unlocated or ruleless diagnostic: {diag.get("message")!r}'
        bag.append((rule, line, col))
    return sorted(bag), None


def _expected_failure_site(outcome):
    match = re.search(r'at (\d+):(\d+)\b', outcome)
    return (int(match[1]), int(match[2])) if match else None


def verify_examples(
    root,
    compiler,
    *,
    page_rel='docs/examples.md',
    expected_examples=8,
    expected_edits_per_example=2,
    runner=_default_runner,
):
    """Verify published examples: bases check and run, and every structured edit matches exact rule/site."""
    entries = registry(root)
    gates = entries.get(page_rel)
    if not gates or 'fences' not in gates:
        return [f'{REGISTRY}: {page_rel} must be registered for fences']
    page = (root / page_rel).read_text(encoding='utf-8')
    examples = parse_examples_page(page)
    failures = []
    if len(examples) != expected_examples:
        failures.append(f'{page_rel}: expected {expected_examples} examples, found {len(examples)}')
    if [e['number'] for e in examples] != list(range(1, len(examples) + 1)):
        failures.append(f'{page_rel}: examples must be numbered 1..{len(examples)}')
    for example in examples:
        if len(example['edits']) != expected_edits_per_example:
            failures.append(
                f'{page_rel}: example {example["number"]} has {len(example["edits"])} edits, '
                f'expected {expected_edits_per_example}'
            )
    if failures:
        return failures

    compiler_str = str(Path(compiler).resolve())
    with tempfile.TemporaryDirectory(prefix='hirsel-doc-examples-') as scratch:
        scratch_dir = Path(scratch)
        env = dict(os.environ, HIRSEL_CACHE_DIR=str(scratch_dir / 'cache'))
        for example in examples:
            n = example['number']
            base_dir = scratch_dir / f'ex-{n}-base'
            _write_offline_package(base_dir, f'local/ex{n}', example['source'])
            checked = runner([compiler_str, 'check', '.', '--offline', '--json'], base_dir, env)
            base_ok = True
            if checked.returncode == 70 or 'is not served' in checked.stderr:
                failures.append(f'example {n} check: unserved ({checked.stderr.strip()})')
                base_ok = False
            elif checked.returncode != 0:
                failures.append(f'example {n} check: refused (exit {checked.returncode})')
                base_ok = False
            else:
                try:
                    payload = json.loads(checked.stdout)
                except json.JSONDecodeError as error:
                    failures.append(f'example {n} check: invalid JSON ({error})')
                    base_ok = False
                else:
                    if not (payload.get('result') or {}).get('accepted'):
                        failures.append(f'example {n} check: not accepted')
                        base_ok = False

            ran = runner([compiler_str, 'run', '.', '--offline'], base_dir, env)
            want_success = example['outcome'].startswith('Outcome: success')
            if ran.returncode == 70 or 'is not served' in ran.stderr:
                failures.append(f'example {n} run: unserved ({ran.stderr.strip()})')
                base_ok = False
            elif ran.returncode in (124, 137):
                failures.append(f'example {n} run: timed out/killed ({ran.returncode})')
                base_ok = False
            else:
                if ran.stdout != example['output']:
                    failures.append(
                        f'example {n} run: stdout mismatch (got {ran.stdout!r}, want {example["output"]!r})'
                    )
                    base_ok = False
                if want_success and ran.returncode != 0:
                    failures.append(
                        f'example {n} run: expected exit 0, got {ran.returncode} ({ran.stderr.strip()})'
                    )
                    base_ok = False
                if not want_success:
                    if ran.returncode == 0:
                        failures.append(f'example {n} run: expected failure, got exit 0')
                        base_ok = False
                    else:
                        site = _expected_failure_site(example['outcome'])
                        if site and f'{site[0]}:{site[1]}' not in ran.stderr:
                            failures.append(
                                f'example {n} run: stderr missing documented failure site '
                                f'{site[0]}:{site[1]} ({ran.stderr.strip()!r})'
                            )
                            base_ok = False

            for edit in example['edits']:
                tag = f'example {n} edit L{edit["line"]}'
                try:
                    edited = apply_example_edit(example['source'], edit)
                except ValueError as error:
                    failures.append(f'{tag}: {error}')
                    continue
                if not base_ok:
                    failures.append(f'{tag}: unverified because base example {n} failed')
                    continue
                edit_dir = scratch_dir / f'ex-{n}-edit-L{edit["line"]}'
                _write_offline_package(edit_dir, f'local/ex{n}', edited)
                res = runner([compiler_str, 'check', '.', '--offline', '--json'], edit_dir, env)
                if res.returncode == 70 or 'is not served' in res.stderr:
                    failures.append(f'{tag}: unserved ({res.stderr.strip()})')
                    continue
                if res.returncode == 0:
                    failures.append(
                        f'{tag}: unexpectedly accepted (want {edit["rule"]} at '
                        f'{edit["primary_line"]}:{edit["primary_column"]})'
                    )
                    continue
                bag, err = _diagnostic_bag(res.stdout)
                if err:
                    failures.append(f'{tag}: {err}')
                    continue
                want = [(edit['rule'], edit['primary_line'], edit['primary_column'])]
                if bag != want:
                    failures.append(f'{tag}: diagnostics {bag} != {want}')
    return failures


def verify_fences(root, compiler, *, runner=_default_runner):
    """Check every `fences` and `fences-std` document registered in docs/gated-documents.txt."""
    failures = list(verify_examples(root, compiler, runner=runner))
    entries = registry(root)
    compiler_str = str(Path(compiler).resolve())
    with tempfile.TemporaryDirectory(prefix='hirsel-doc-fences-') as scratch:
        scratch_dir = Path(scratch)
        env = dict(os.environ, HIRSEL_CACHE_DIR=str(scratch_dir / 'cache'))
        index = 0
        for rel, gates in entries.items():
            if rel == 'docs/examples.md' or rel.startswith(RENDERED) or not gates:
                continue
            if 'fences' not in gates and 'fences-std' not in gates:
                continue
            uses_std = 'fences-std' in gates
            lines = (root / rel).read_text(encoding='utf-8').splitlines()
            inside = None
            start = 0
            buf = []
            for lineno, line in enumerate(lines, 1):
                marker = FENCE_OPEN.match(line)
                if not marker:
                    if inside is not None:
                        buf.append(line)
                    continue
                if inside is None:
                    inside = marker[2].strip()
                    start = lineno
                    buf = []
                else:
                    if inside in ('hirsel', 'hirsel run'):
                        source = '\n'.join(buf) + '\n'
                        refused = sorted(set(REFUSED_RULE.findall(source)))
                        deps = ['std'] if (uses_std or re.search(r'\bstd\.', source)) else []
                        pkg_dir = scratch_dir / f'fence-{index}'
                        _write_offline_package(pkg_dir, f'local/fence_{index}', source, deps=deps)
                        index += 1
                        res = runner([compiler_str, 'check', '.', '--offline', '--json'], pkg_dir, env)
                        loc = f'{rel}:{start}'
                        if res.returncode == 70 or 'is not served' in res.stderr:
                            failures.append(f'{loc}: unserved ({res.stderr.strip()})')
                        elif refused:
                            if res.returncode == 0:
                                failures.append(f'{loc}: expected refusal {refused}, got accepted')
                            else:
                                try:
                                    diags = json.loads(res.stdout).get('diagnostics') or []
                                except json.JSONDecodeError:
                                    diags = []
                                rules = {d.get('rule') for d in diags if d.get('rule')}
                                messages = ' '.join(d.get('message') or '' for d in diags)
                                if 'hirsel.hcfg:' in messages or 'hirsel.lock:' in messages:
                                    failures.append(f'{loc}: manifest/lock error ({messages})')
                                elif not any(rule in rules for rule in refused):
                                    failures.append(
                                        f'{loc}: refused without claimed rule {refused} (got {sorted(rules)})'
                                    )
                        elif res.returncode != 0:
                            failures.append(f'{loc}: fence refused (exit {res.returncode})')
                    inside = None
    return failures


def execute(entries, rendered, toolchain, site_revision, hirsel_revision):
    require(sorted(entries.values()) == sorted(RECIPES), 'the rendered gate must register each recipe once')
    toolchain = toolchain.resolve(strict=True)
    require((toolchain / 'hirsel-core-toolchain.json').is_file() and os.access(toolchain / 'hirsel', os.X_OK),
            'expected an installed Hirsel fixture with its bundled toolchain')
    print(f'rendered sources: Hirsel {hirsel_revision}, site {site_revision}', flush=True)
    with (toolchain / 'hirsel').open('rb') as binary:
        compiler = hashlib.file_digest(binary, 'sha256').hexdigest()
    print(f'installed toolchain: {toolchain} (compiler sha256:{compiler})', flush=True)
    failures = []
    for path, recipe in entries.items():
        try:
            document = (rendered / path).read_bytes()
            digest = hashlib.sha256(document).hexdigest()
            print(f'recipe {recipe}: {path} (sha256:{digest})', flush=True)
            with tempfile.TemporaryDirectory(prefix=f'hirsel-doc-{recipe}-') as scratch:
                RECIPES[recipe](Path(scratch), toolchain, document.decode('utf-8'))
            print(f'recipe {recipe}: passed', flush=True)
        except (OSError, ValueError) as error:
            failures.append(f'recipe {recipe}: {error}')
    return failures


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--recipes', type=Path, metavar='RENDERED_SITE',
                        help="execute recipes from the trusted site build's Markdown output")
    parser.add_argument('--fixture-toolchain', type=Path, metavar='PREFIX',
                        help='the installed toolchain fixture built by //:place-test-install')
    parser.add_argument('--site-revision', help='site source commit used by the renderer')
    parser.add_argument('--hirsel-revision', help='Hirsel source commit used by the renderer')
    parser.add_argument('--examples', action='store_true',
                        help='check and run every published example and refused edit in docs/examples.md')
    parser.add_argument('--fences', action='store_true',
                        help='check every fences and fences-std document registered in docs/gated-documents.txt')
    parser.add_argument('--compiler', type=Path, metavar='HIRSEL',
                        help='native hirsel executable used by --examples or --fences')
    args = parser.parse_args()
    recipe_args = (args.recipes, args.fixture_toolchain, args.site_revision, args.hirsel_revision)
    if any(recipe_args) and not all(recipe_args):
        parser.error('--recipes requires --fixture-toolchain, --site-revision and --hirsel-revision')
    if (args.examples or args.fences) and not args.compiler:
        parser.error('--examples and --fences require --compiler')
    if args.recipes and not all(re.fullmatch(r'[0-9a-f]{40}', revision)
                                for revision in (args.site_revision, args.hirsel_revision)):
        parser.error('rendered source revisions must be full commit SHAs')
    try:
        errors = list(check(ROOT))
        if args.recipes and not errors:
            recipes = {path.removeprefix(RENDERED): gates[0].removeprefix('recipe=')
                       for path, gates in registry(ROOT).items() if path.startswith(RENDERED)}
            errors.extend(execute(recipes, args.recipes, args.fixture_toolchain,
                                  args.site_revision, args.hirsel_revision))
        if args.fences and not errors:
            errors.extend(verify_fences(ROOT, args.compiler))
        elif args.examples and not errors:
            errors.extend(verify_examples(ROOT, args.compiler))
    except (OSError, ValueError) as error:
        errors = [str(error)]
    for error in errors:
        print(error, file=sys.stderr)
    return int(bool(errors))


if __name__ == '__main__':
    sys.exit(main())
