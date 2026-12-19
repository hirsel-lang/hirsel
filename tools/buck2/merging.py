"""How a rebase merges the files many changes edit at once instead of stopping:
two changes that each add to one of them conflict without disagreeing.

Git runs this as the `hirsel` merge driver for the paths .gitattributes names
(bootstrap.py installs the driver in the clone's config).

- third-party/NOTICES.md is append-only: hunks where both sides only add
  lines keep main's lines, then the change's;
- module declarations use a three-way set merge:
  either side's removal wins and both sides' additions survive;
- in hirsel.hcfg, a hunk where both sides only add list entries at one
  indentation keeps main's entries, then the change's;
- core/std/API-INDEX.md and CAPABILITIES.md merge their generated table rows
  by first cell. The generator sorts index rows and capability cells, so the
  merge re-sorts them; one row changed differently by both sides stays a
  conflict, except capability cells, which merge as module sets.

Anything else, or a hunk that both sides edit differently, stays a conflict:
the driver then leaves git's usual conflict markers.
"""

from __future__ import annotations

from fnmatch import fnmatchcase
import os
import re
import subprocess
import sys
import tempfile

APPEND_ONLY = ('third-party/NOTICES.md',)
# Whole-line identities, without key or ordering semantics. Keep this in sync
# with the independent-line patterns in .gitattributes.
LINE_SETS = ('crates/*/tests/*/modules.rs',)
PACKAGE = 'hirsel.hcfg'
API_INDEX = 'core/std/API-INDEX.md'
CAPABILITIES = 'core/std/CAPABILITIES.md'
DRIVER = 'hirsel'
ENTRY = re.compile(r'([ \t]*)\(.*\),\n?')


class Conflict(Exception):
    """Both sides changed the same part differently."""


def line_set(path: str) -> bool:
    return any(fnmatchcase(path, pattern) for pattern in LINE_SETS)


def package(path: str) -> bool:
    return path.rsplit('/', 1)[-1] == PACKAGE


def resolvable(path: str) -> bool:
    return line_set(path) or package(path) or path in (*APPEND_ONLY, API_INDEX, CAPABILITIES)


def resolve(path: str, base: str | None, ours: str | None, theirs: str | None) -> str | None:
    """The merged text of a path, from its merge base and the two sides
    (`ours` is main's side in a rebase, `theirs` the change's), or None when it
    stays a conflict. A missing side (a delete) is never resolved."""
    if ours is None or theirs is None or not resolvable(path):
        return None
    try:
        if line_set(path):
            return merge_line_set(base or '', ours, theirs)
        if package(path):
            return line_merge(base or '', ours, theirs, entries_added)
        if path == API_INDEX:
            return line_merge(base or '', ours, theirs, index_rows)
        if path == CAPABILITIES:
            return line_merge(base or '', ours, theirs, capability_rows)
        return line_merge(base or '', ours, theirs, appended)
    except Conflict:
        return None


def merge_line_set(base: str, ours: str, theirs: str) -> str:
    """(base & ours & theirs) | (ours - base) | (theirs - base).

    Merge the whole file so Git's hunk
    boundaries must not decide whether a deleted row returns. Keep ours' order,
    then theirs' new lines; these lists have no ordering semantics.
    """
    ancestor, left, right = (text.splitlines() for text in (base, ours, theirs))
    removed = (set(ancestor) - set(left)) | (set(ancestor) - set(right))
    lines = dict.fromkeys(line for line in left + right if line not in removed)
    return ''.join(line + '\n' for line in lines)


def line_merge(base: str, ours: str, theirs: str, stretch) -> str:
    """A three-way line merge whose conflicting hunks `stretch` resolves from
    main's lines, the base's and the change's, and the lines around the hunk."""
    with tempfile.TemporaryDirectory() as scratch:
        names = []
        for name, text in (('ours', ours), ('base', base), ('theirs', theirs)):
            path = os.path.join(scratch, name)
            with open(path, 'w', encoding='utf-8', errors='surrogateescape') as file:
                file.write(text)
            names.append(path)
        merge = subprocess.run(['git', 'merge-file', '-p', '--diff3', '-L', 'ours', '-L', 'base', '-L', 'theirs',
                                *names], capture_output=True, encoding='utf-8', errors='surrogateescape')
    if merge.returncode < 0 or merge.returncode > 127:
        raise Conflict(merge.stderr)
    # Clean runs of lines (lists) and conflicting hunks (dicts), in order.
    parts, part, sides = [], None, {'ours': [], 'base': [], 'theirs': []}
    for line in merge.stdout.splitlines(keepends=True):
        if line.startswith('<<<<<<< ours'):
            part = 'ours'
        elif part == 'ours' and line.startswith('||||||| base'):
            part = 'base'
        elif part == 'base' and line.startswith('======='):
            part = 'theirs'
        elif part == 'theirs' and line.startswith('>>>>>>> theirs'):
            parts.append(sides)
            part, sides = None, {'ours': [], 'base': [], 'theirs': []}
        elif part is None:
            if not parts or isinstance(parts[-1], dict):
                parts.append([])
            parts[-1].append(line)
        else:
            sides[part].append(line)
    if part is not None:
        raise Conflict('unterminated conflict')
    out = []
    for index, chunk in enumerate(parts):
        if isinstance(chunk, list):
            out += chunk
            continue
        following = parts[index + 1] if index + 1 < len(parts) else None
        after = following[0] if isinstance(following, list) else None
        out += stretch(chunk['ours'], chunk['base'], chunk['theirs'], out[-1] if out else None, after)
    return ''.join(out)


def appended(ours, base, theirs, before, after):
    if base:
        raise Conflict('both sides edit the same lines')
    return ours + theirs


def entries_added(ours, base, theirs, before, after):
    added = [ENTRY.fullmatch(line) for line in ours + theirs]
    if base or not all(added) or len({found.group(1) for found in added}) != 1:
        raise Conflict('not only list entries added at one indentation')
    return ours + [line for line in theirs if line not in ours]


def _rows(lines, prefix):
    rows = {}
    for line in lines:
        if not line.startswith(prefix) or not line.endswith(' |\n'):
            raise Conflict('not a generated table row')
        cells = [cell.strip() for cell in line[1:-3].split('|')]
        if cells[0] in rows:
            raise Conflict('repeated row key')
        rows[cells[0]] = cells
    return rows


def _merge_rows(ours, base, theirs, prefix, cell_merge):
    sides = [_rows(lines, prefix) for lines in (base, ours, theirs)]
    merged = {}
    for key in dict.fromkeys([*sides[1], *sides[2], *sides[0]]):
        old, left, right = (side.get(key) for side in sides)
        if left == right or right == old:
            row = left
        elif left == old:
            row = right
        elif None in (old, left, right) or len({len(old), len(left), len(right)}) != 1:
            raise Conflict(f'both sides edit row {key}')
        else:
            row = [key, *(cell_merge(*cells) for cells in zip(old[1:], left[1:], right[1:]))]
        if row is not None:
            merged[key] = row
    return merged


def _row_line(cells):
    return '| ' + ' | '.join(cells) + ' |\n'


def index_rows(ours, base, theirs, before, after):
    def same_only(old, left, right):
        raise Conflict('both sides edit one module row')
    rows = _merge_rows(ours, base, theirs, '| [', same_only)
    return [_row_line(rows[key]) for key in sorted(rows, key=lambda link: link[1:link.index(']')])]


def _module_order(entry):
    return entry.strip('`').removeprefix('std.')


def capability_rows(ours, base, theirs, before, after):
    def modules(cell):
        return {entry.strip() for entry in cell.split(',') if entry.strip()}

    def module_set(old, left, right):
        a, l, r = modules(old), modules(left), modules(right)
        return ', '.join(sorted((a & l & r) | (l - a) | (r - a), key=_module_order))
    rows = _merge_rows(ours, base, theirs, '| ', module_set)
    if any(key in ('Domain', '---') for key in rows):
        raise Conflict('table header edited')
    return [_row_line(row) for row in rows.values()]


def install(root) -> None:
    """Make this file the clone's `hirsel` merge driver (.gitattributes)."""
    for name, value in (('name', 'files many lanes add to (tools/buck2/merging.py)'),
                        ('driver', 'python3 tools/buck2/merging.py %O %A %B %P')):
        key = f'merge.{DRIVER}.{name}'
        configured = subprocess.run(['git', 'config', '--local', '--get-all', key], cwd=root,
                                    stdout=subprocess.PIPE, text=True)
        if configured.returncode == 0 and configured.stdout == f'{value}\n':
            continue
        subprocess.run(['git', 'config', '--local', key, value], cwd=root, check=True)


def main(base_file: str, ours_file: str, theirs_file: str, path: str) -> int:
    """Git's merge driver: the merge into `ours_file`, or git's conflict
    markers there and exit status 1 when it stays a conflict."""
    def read(name):
        with open(name, encoding='utf-8', errors='surrogateescape') as file:
            return file.read()
    text = resolve(path, read(base_file), read(ours_file), read(theirs_file))
    if text is None:
        return 1 if subprocess.run(['git', 'merge-file', '-L', 'ours', '-L', 'base', '-L', 'theirs',
                                    ours_file, base_file, theirs_file]).returncode else 0
    with open(ours_file, 'w', encoding='utf-8', errors='surrogateescape') as file:
        file.write(text)
    return 0


if __name__ == '__main__':
    sys.exit(main(*sys.argv[1:]))
