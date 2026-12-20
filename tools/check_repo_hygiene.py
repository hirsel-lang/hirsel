#!/usr/bin/env python3
"""Fast tracked-file hygiene gates: private reference guard and a private store key always paired
with a private cache. File sizes are the native `hirsel-ci gate file-size`."""

import ast
import os
from pathlib import Path
import re
import subprocess
import sys


# Assemble the literals so the checker does not match itself.
HOME_PATH = '/' + 'home/'
WORKSPACE_PATH = '/' + 'workspace/'
PRIVATE_BRIEFS = 'hirsel' + '-briefs'
LEGACY_REPO = 'SamGalanakis/' + 'hirsel'
TAILNET_SUFFIX = '.ts' + '.net'
INTERNAL_HOSTS = ('bazelbox' + '-', 'turbo2' + '-', 'personal' + '-netcup')

# Match absolute paths and file URIs at token boundaries. Slashes inside
# relative paths, JSON pointers and shell variable expansions continue a token.
PATH_START = r"(?<![\w./$~+-])(?:file:(?://[^/\s\"'`<>]*)?)?"
FORBIDDEN_PATTERNS = (
    ('private home path', PATH_START + HOME_PATH + r'(?!alice(?:[^\w.-]|$))[\w.-]+'),
    ('private workspace path', PATH_START + WORKSPACE_PATH),
    ('private briefs reference', re.escape(PRIVATE_BRIEFS)),
    ('legacy repository URL', re.escape(LEGACY_REPO) + r'(?:-lang|(?![\w-]))'),
    ('internal hostname', '|'.join(map(re.escape, INTERNAL_HOSTS))),
    ('private tailnet domain', re.escape(TAILNET_SUFFIX) + r'(?![\w-])'),
)
FORBIDDEN_RULES = tuple((label, re.compile(pattern, re.IGNORECASE)) for label, pattern in FORBIDDEN_PATTERNS)
FORBIDDEN_LITERALS = (HOME_PATH, WORKSPACE_PATH, PRIVATE_BRIEFS, LEGACY_REPO, TAILNET_SUFFIX, *INTERNAL_HOSTS)


def check_forbidden_strings(root, paths=None):
    """Report the first private reference in each matching tracked text file."""
    cmd = ['git', 'grep', '-l', '-z', '-I', '-i', '-F']
    for literal in FORBIDDEN_LITERALS:
        cmd.extend(('-e', literal))
    if paths is not None:
        cmd.insert(1, '--literal-pathspecs')
        cmd.extend(('--untracked', '--', *paths))
    result = subprocess.run(cmd, cwd=root, capture_output=True)
    if result.returncode == 1:
        return []
    if result.returncode != 0:
        raise RuntimeError(f'git grep failed ({result.returncode}): {os.fsdecode(result.stderr).strip()}')
    errors = []
    for rel in sorted(filter(None, os.fsdecode(result.stdout).split('\0'))):
        with (root / rel).open(encoding='utf-8', errors='replace') as source:
            for number, line in enumerate(source, 1):
                reason = next((label for label, pattern in FORBIDDEN_RULES if pattern.search(line)), None)
                if reason:
                    errors.append(f'{rel}:{number}: contains a forbidden {reason}.')
                    break
    return errors


STATE, CACHE = 'XDG_STATE_HOME', 'XDG_CACHE_HOME'


def _passes_through(value):
    """A value that reads the caller's own state directory keeps the caller's key and cache."""
    return any(isinstance(node, ast.Constant) and node.value == STATE for node in ast.walk(value))


def _unpaired_states(tree):
    """Each place that points XDG_STATE_HOME somewhere new without XDG_CACHE_HOME beside it."""
    for node in ast.walk(tree):
        if isinstance(node, ast.Call):
            pairs = [(keyword.arg, keyword.value) for keyword in node.keywords]
        elif isinstance(node, ast.Dict):
            pairs = [(key.value if isinstance(key, ast.Constant) else None, value)
                     for key, value in zip(node.keys, node.values) if key is not None]
        elif isinstance(node, ast.Assign):
            pairs = [(target.slice.value, node.value) for target in node.targets
                     if isinstance(target, ast.Subscript) and isinstance(target.slice, ast.Constant)]
        else:
            continue
        names = {name for name, _ in pairs}
        for name, value in pairs:
            if name == STATE and (isinstance(node, ast.Assign) or CACHE not in names) and not _passes_through(value):
                yield node.lineno


def check_scratch_xdg(root, paths=None):
    """Fail if a tracked Python file gives a run a private store key but the shared pack cache.

    A pack cache authenticates its entries with the store key in XDG_STATE_HOME, so a private key
    over the shared XDG_CACHE_HOME fails every entry's Mac and pushes other runs' entries out.
    Set both together, through core/tools/scratch_xdg.py, or pass the caller's state through."""
    cmd = ['git', 'grep', '-l', '-z', '-F', STATE, '--', '*.py']
    if paths is not None:
        sources = [path for path in paths if path.endswith('.py')]
        if not sources:
            return []
        cmd = ['git', '--literal-pathspecs', 'grep', '-l', '-z', '-F', '--untracked', STATE, '--', *sources]
    result = subprocess.run(cmd, cwd=root, capture_output=True)
    if result.returncode == 1:
        return []
    if result.returncode != 0:
        raise RuntimeError(f'git grep failed ({result.returncode}): {os.fsdecode(result.stderr).strip()}')
    errors = []
    for rel in sorted(filter(None, os.fsdecode(result.stdout).split('\0'))):
        tree = ast.parse((root / rel).read_bytes(), filename=rel)
        for line in sorted(set(_unpaired_states(tree))):
            errors.append(f'{rel}:{line}: sets {STATE} without {CACHE}; '
                          'pair a private store key with a private cache (core/tools/scratch_xdg.py).')
    return errors


def check(root, paths=None):
    root = Path(root)
    errors = []
    errors.extend(check_forbidden_strings(root, paths))
    errors.extend(check_scratch_xdg(root, paths))
    for error in errors:
        print(f'repo hygiene: {error}', file=sys.stderr)
    return not errors


if __name__ == '__main__':
    sys.exit(0 if check(Path(__file__).resolve().parents[1]) else 1)
