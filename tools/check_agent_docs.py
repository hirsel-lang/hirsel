#!/usr/bin/env python3
"""Check Markdown commands, options, fence tags, and agent documentation budgets.

Use the existing doc-ref markers on inline examples of planned, historical, or
external commands and flags. Budgets count bytes.
"""

import argparse
import json
from itertools import takewhile
from pathlib import Path
import re
import subprocess
import sys

from check_doc_refs import CODE_SPAN

ROOT = Path(__file__).resolve().parents[1]
SKILL = Path('skills/hirsel/SKILL.md')
SCAFFOLD = Path('crates/hirsel-cli/src/scaffold/AGENTS.md')
CAPABILITIES = Path('core/std/CAPABILITIES.md')
BUDGETS = {
    SKILL: 3500,
    SCAFFOLD: 2500,
    Path('docs/PRIMER.md'): 17500,
    CAPABILITIES: 4500,
}
BANNED = ('result.diagnostics', 'never shadow names', 'min_hirsel: "0.4', 'hirsel laws check')

FENCE = re.compile(r'^\s*(?:>\s*)*(?P<mark>`{3,}|~{3,})(?P<info>.*)$')
SHELL = {'bash', 'console', 'powershell', 'sh', 'shell', 'text', 'zsh'}
HIRSEL = re.compile(r'^\s*(?:\$\s+)?(?:sudo\s+)?(?:\S*/)?hirsel\s+')
SHELL_PART = re.compile(r"""'(?:[^']*)'|"(?:\\.|[^"\\])*"|(?<!\\)(?:&&|\|\||;|\|)|(?<=\s)#.*$""")
FLAG = re.compile(r'(?<![\w/=-])(?:--[a-zA-Z][\w-]*|-[a-zA-Z])')
STANDALONE_FLAG = re.compile(r'^--[a-zA-Z]|^-[a-zA-Z](?=\s|$)')
INLINE = re.compile(CODE_SPAN.pattern, re.DOTALL)
GUEST_TAIL = re.compile(r'(?:^|\s)--(?=\s|$)')
# These two actions are handled before command schema parsing.
ROOT_FLAGS = {'--version', '--help', '-h'}


def catalog(compiler):
    result = subprocess.run([compiler, 'help', '--json'], cwd=ROOT, check=True,
                            capture_output=True, text=True)
    envelope = json.loads(result.stdout)
    if envelope.get('command') != 'help' or envelope.get('exit') != 0:
        raise ValueError('hirsel help --json returned an unsuccessful envelope')
    rows = envelope['result']['commands']
    commands = {row['name']: row for row in rows}
    if len(commands) != len(rows) or 'help' not in commands:
        raise ValueError('hirsel help --json returned an invalid command catalog')
    return commands


def flags_for(row):
    return {name for option in row['options'] for name in option['names']}


def shell_parts(line, *, usage=False):
    start = 0
    for match in SHELL_PART.finditer(line):
        token = match[0]
        if token.startswith('#'):
            yield line[start:match.start()]
            return
        if usage and token == ';' and not HIRSEL.match(line[start:match.start()]):
            continue
        if usage and token == '|':
            before, after = line[:match.start()], line[match.end():]
            if not before.endswith(' ') or not after.startswith(' ') or after.lstrip().startswith(('-', '[-')):
                continue
        if token in ('&&', '||', ';', '|'):
            yield line[start:match.start()]
            start = match.end()
    yield line[start:]


def arguments(text):
    """Match documented switches without reading quoted values or guest arguments."""
    unquoted = SHELL_PART.sub(lambda m: ' ' * len(m[0]) if m[0][0] in ('"', "'") else m[0], text)
    return set(FLAG.findall(GUEST_TAIL.split(unquoted, maxsplit=1)[0]))


def invocation(ref, commands):
    match = HIRSEL.match(ref)
    rest = ref[match.end():] if match else ref
    # Resolve launcher prefixes before looking up the command.
    rest = re.sub(r'^\+\S+\s+', '', rest)
    prefix = re.match(r'^(?:\[-C\s+[^\]]+\]|-C\s+\S+)\s+', rest)
    if prefix:
        rest = rest[prefix.end():]
    json_prefix = rest.startswith('--json ')
    if json_prefix:
        rest = rest.removeprefix('--json ')
    words = rest.split()
    if not words or words[0].startswith(('<', '[')) or words[0].endswith(':'):
        return None
    name = words.pop(0)
    if not match and (name not in commands or not arguments(rest)):
        return None
    if name.startswith('-'):
        allowed = ROOT_FLAGS.copy()
        if name in ('--help', '-h'):
            allowed |= flags_for(commands['help'])
        return 'hirsel', arguments(rest), allowed
    if name not in commands:
        return f'hirsel {name}', set(), None
    row = commands[name]
    while words and words[0] in row['subcommands']:
        name += ' ' + words.pop(0)
        row = commands[name]
    allowed = None
    if words and '|' in words[0] and row['subcommands']:
        branches = words[0].split('|')
        if all(re.fullmatch(r'[a-z][\w-]*', branch) for branch in branches):
            words.pop(0)
            for branch in branches:
                if branch not in row['subcommands']:
                    return f'hirsel {name} {branch}', set(), None
            name = f"{name} {'|'.join(branches)}"
            allowed = set.intersection(*(flags_for(commands[f"{name.rsplit(' ', 1)[0]} {branch}"]) for branch in branches))
    if allowed is None and words and row['operands'] == 'namespace' and re.fullmatch(r'[a-z][\w-]*', words[0]):
        return f'hirsel {name} {words[0]}', set(), None
    if name == 'help' and words and re.fullmatch(r'[a-z][\w-]*', words[0]):
        target = ' '.join(takewhile(lambda word: not word.startswith('-'), words))
        if target not in commands:
            return f'hirsel help {target}', set(), None
    mentioned = arguments(' '.join(words))
    if allowed is None:
        allowed = flags_for(row)
    if json_prefix:
        mentioned.add('--json')
    if prefix:
        mentioned.add('-C')
        if '-C' in flags_for(commands.get('cache info', {'options': []})):
            allowed.add('-C')
    if mentioned & {'--help', '-h'}:
        allowed |= flags_for(commands['help'])
    return f'hirsel {name}', mentioned, allowed


def reference_errors(ref, commands, all_flags):
    parsed = invocation(ref, commands)
    if parsed:
        name, mentioned, allowed = parsed
        if allowed is None:
            yield f'unknown command {name}'
            return
    elif STANDALONE_FLAG.match(ref):
        name, mentioned, allowed = 'Hirsel', arguments(ref), all_flags
    else:
        return
    for flag in sorted(mentioned - allowed):
        yield f'unknown flag {flag} for {name}'


def prose_errors(lines, first_line, commands, all_flags):
    paragraph = '\n'.join(lines)
    for span in INLINE.finditer(paragraph):
        if span[3]:
            continue
        line = first_line + paragraph.count('\n', 0, span.start())
        for part in shell_parts(' '.join(span[2].split()), usage=True):
            for error in reference_errors(part.strip(), commands, all_flags):
                yield line, error


def check_document(document, commands, all_flags):
    fence = None
    continuation = ''
    prose = []
    prose_line = 1
    for number, line in enumerate(document.splitlines(), 1):
        for stale in BANNED:
            if stale in line:
                yield number, f'stale text {stale!r}'
        marker = FENCE.match(line)
        if not fence and (marker or not line.strip()):
            yield from prose_errors(prose, prose_line, commands, all_flags)
            prose.clear()
        if fence:
            delimiter, language, _ = fence
            if marker and marker['mark'].startswith(delimiter) and not marker['info'].strip():
                fence = None
                continuation = ''
                continue
            if language not in SHELL:
                continue
            command = continuation + re.sub(r'^\s*(?:>\s*)*', '', line)
            if not continuation:
                command_line = number
            if command.endswith('\\'):
                continuation = command[:-1] + ' '
                continue
            continuation = ''
            refs = (part for part in shell_parts(command) if HIRSEL.match(part))
            ref_line = command_line
        elif marker:
            info = marker['info'].split()
            language = info[0] if info else ''
            if not re.fullmatch(r'[A-Za-z][\w+-]*', language):
                yield number, 'code fence needs a language tag'
            fence = marker['mark'], language, number
            continue
        else:
            if line.strip():
                if not prose:
                    prose_line = number
                prose.append(line)
            continue
        for ref in refs:
            for error in reference_errors(ref, commands, all_flags):
                yield ref_line, error
    yield from prose_errors(prose, prose_line, commands, all_flags)
    if fence:
        yield fence[2], 'unclosed code fence'


def check(root, commands):
    for path, limit in BUDGETS.items():
        try:
            size = (root / path).stat().st_size
        except FileNotFoundError:
            yield f'{path}: missing required documentation'
            continue
        if size > limit:
            yield f'{path}: {size} bytes exceeds the {limit}-byte budget'
    all_flags = ROOT_FLAGS.union(*(flags_for(row) for row in commands.values()))
    paths = set((root / 'docs').rglob('*.md'))
    paths.update(root / path for path in BUDGETS if (root / path).is_file())
    for path in sorted(paths):
        for line, error in check_document(path.read_text(encoding='utf-8'), commands, all_flags):
            yield f'{path.relative_to(root)}:{line}: {error}'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--compiler', type=Path, help='path to the Hirsel executable')
    args = parser.parse_args()
    compiler = str(args.compiler.resolve()) if args.compiler else 'hirsel'
    try:
        problems = list(check(ROOT, catalog(compiler)))
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        print(f'check-agent-docs: {error}', file=sys.stderr)
        return 1
    if problems:
        print('\n'.join(problems), file=sys.stderr)
    return bool(problems)


if __name__ == '__main__':
    sys.exit(main())
