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
ITEM = re.compile(r'^(?:(?:pub|pkg|opaque|scoped|cold|resource)\s+)*(?:fn|type|const)\s+([A-Za-z_][A-Za-z0-9_]*)')
LIST = re.compile(r'if module == "([a-z0-9_]+)" \{\s*return "([^"]*)"', re.S)


def declared(path):
    return {match.group(1) for line in path.read_text().splitlines() if (match := ITEM.match(line))}


def reserved(text):
    return {module: set(names.split()) for module, names in LIST.findall(text)}


def check(root):
    root = Path(root)
    lists = reserved((root / NAMES).read_text())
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
