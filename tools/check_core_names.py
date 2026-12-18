#!/usr/bin/env python3
"""Check that the self-hosted compiler reserves every item each core module declares.

compiler/hirsel-compiler/check_core.hirsel lists, per core module, the names an
extension of that module may never redeclare (LANG-7). The lists must equal the
top-level items of core/core/<module>.hirsel, so a new core item cannot be
shadowed by an extension the self-hosted compiler accepts.
"""

from pathlib import Path
import re
import sys

CORE = 'core/core'
NAMES = 'compiler/hirsel-compiler/check_core.hirsel'
ITEM = re.compile(r'^(?:(?:pub|pkg|opaque|scoped|cold|secret|resource)\s+)*(?:fn|type|const)\s+([A-Za-z_][A-Za-z0-9_]*)')
GROUP = re.compile(r"^([ \t]*)b'([a-z])' => \{(.*?)^\1\}", re.M | re.S)
LIST = re.compile(r'if module == b"([a-z0-9_]+)" \{\s*return "([^"]*)"')


def declared(path):
    return {match.group(1) for line in path.read_text().splitlines() if (match := ITEM.match(line))}


def reserved(text):
    lists = {}
    for _, initial, group in GROUP.findall(text):
        for module, names in LIST.findall(group):
            if not module.startswith(initial):
                raise ValueError(f'{module} is unreachable under initial {initial}')
            if module in lists:
                raise ValueError(f'duplicate reserved name list for {module}')
            if names != ' ' + ' '.join(names.split()) + ' ':
                raise ValueError(f'{module} needs spaces around its reserved names')
            lists[module] = set(names.split())
    return lists


def check(root):
    root = Path(root)
    try:
        lists = reserved((root / NAMES).read_text())
    except ValueError as error:
        print(f'{NAMES}: {error}', file=sys.stderr)
        return False
    ok = True
    modules = {path.stem: declared(path) for path in sorted((root / CORE).glob('*.hirsel'))}
    for module in sorted(modules.keys() | lists.keys()):
        if module not in lists:
            print(f'{NAMES}: core module {module} has no reserved name list', file=sys.stderr)
            ok = False
            continue
        if module not in modules:
            print(f'{NAMES}: {module} is not a core module in {CORE}', file=sys.stderr)
            ok = False
            continue
        missing = sorted(modules[module] - lists[module])
        extra = sorted(lists[module] - modules[module])
        if missing:
            print(f'{NAMES}: {module} does not reserve {" ".join(missing)}', file=sys.stderr)
            ok = False
        if extra:
            print(f'{NAMES}: {module} reserves undeclared {" ".join(extra)}', file=sys.stderr)
            ok = False
    return ok


if __name__ == '__main__':
    sys.exit(int(not check(Path(__file__).resolve().parents[1])))
