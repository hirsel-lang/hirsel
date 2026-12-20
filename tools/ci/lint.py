#!/usr/bin/env python3
"""Run source and repository checks on the change, without building."""

import argparse
from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[2]


def under(path, *roots):
    return any(path == root or path.startswith(root + '/') for root in roots)


def git_paths(root, *args):
    return os.fsdecode(subprocess.check_output(['git', *args], cwd=root)).split('\0')[:-1]


class Changes:
    def __init__(self, root):
        base = subprocess.check_output(['git', 'merge-base', 'HEAD', 'origin/main'],
                                       cwd=root, text=True).strip()
        diff = iter(git_paths(root, 'diff', '--name-status', '--no-renames', '-z', base, '--'))
        statuses = dict((path, status) for status, path in zip(diff, diff, strict=True))
        statuses.update(dict.fromkeys(git_paths(root, 'ls-files', '-z', '--others', '--exclude-standard'), 'A'))
        self.paths = sorted(statuses)


sys.path.insert(0, str(ROOT / 'tools'))
import check_boundaries
import check_file_lengths
import check_repo_hygiene
import check_workflows


FLOOR_INPUTS = (
    'tools/toolchain-dist/release_version.py', 'docs/spec/package-minimum-base',
    'compiler/hirsel-read-source/content.hirsel', 'core/vendor',
)
EDITOR = 'editors/tree-sitter-hirsel'
EDITOR_WORDS = 'compiler/hirsel-source/lex.hirsel'
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / EDITOR))
import corpus_manifest



def script(file, *args):
    return subprocess.run([sys.executable, str(ROOT / file), *args], cwd=ROOT, check=False).returncode == 0


def editor_input(path, gated=None):
    return corpus_manifest.is_editor_input(ROOT, path, gated)


def notices_input(path):
    return (under(path, 'tools/native-toolchain', 'tools/toolchain-dist')
            or ('/' not in path and path.startswith('NOTICES') and path.endswith('.md')))


def _library_hirsel(paths, root):
    return any(under(path, root) and not under(path, f'{root}/tests') and path.endswith('.hirsel') for path in paths)


def checks(changes):
    full = changes is None
    paths = changes.paths if changes else []

    def touches(*roots):
        return any(under(path, *roots) for path in paths)

    hirsel = any(path.endswith('.hirsel') for path in paths)
    core_hirsel = _library_hirsel(paths, 'core/core')
    std_hirsel = _library_hirsel(paths, 'core/std')
    editor_full = full or touches(EDITOR, corpus_manifest.REGISTRY)
    gated_docs = corpus_manifest.registry_doc_paths(ROOT)
    editor_paths = [path for path in paths if editor_input(path, gated_docs) and (ROOT / path).is_file()]
    editor_args = [] if editor_full else ['--paths', *('./' + path for path in editor_paths)]

    return [
        ('file lengths', full or bool(paths), lambda: check_file_lengths.check_changed(ROOT, full_tree=full)),
        ('repo hygiene', full or bool(paths), lambda: check_repo_hygiene.check(ROOT, None if full else paths)),
        ('boundaries', full or hirsel, lambda: check_boundaries.check(ROOT)),
        ('workflows', full or touches('.github'), lambda: check_workflows.check(ROOT)),
        # The standalone checker reads core and std declarations projected from their sources.
        ('checker projections', full or core_hirsel or std_hirsel or touches(
            'compiler/hirsel-compiler/project_format.py', 'compiler/hirsel-compiler/project_codec.py',
            'compiler/hirsel-compiler/check_format_core.hirsel'),
         lambda: script('compiler/hirsel-compiler/project_format.py', '--check')),
        ('codec projection', full or std_hirsel or touches(
            'core/std/hirsel.hcfg', 'compiler/hirsel-compiler/project_codec.py',
            'compiler/hirsel-compiler/check_wire.hirsel'),
         lambda: script('compiler/hirsel-compiler/project_codec.py', '--check')),
        ('heap projection', full or touches('compiler/hirsel-compiler/native_heap.s',
                                            'compiler/hirsel-compiler/project_heap.py',
                                            'compiler/hirsel-compiler/native_heap.hirsel'),
         lambda: script('compiler/hirsel-compiler/project_heap.py', '--check')),
        # Only these inputs run it: the members depend on the exact clang++-21 build.
        ('xxh3 projection', touches('tools/native-toolchain/wasm32/xxh3.cpp', 'compiler/hirsel-compiler/project_xxh3.py',
                                    'compiler/hirsel-compiler/native_xxh3.hirsel'),
         lambda: script('compiler/hirsel-compiler/project_xxh3.py', '--check')),
        ('notices', full or any(map(notices_input, paths)), lambda: script('tools/toolchain-dist/notices.py', '--check')),
        # The rolling and release tags read this floor; it must stay derivable from its terms.
        ('distribution floor', full or touches(*FLOOR_INPUTS),
         lambda: script('tools/toolchain-dist/release_version.py', '--floor')),
        ('editor corpus', editor_full or bool(editor_paths) or touches(EDITOR_WORDS),
         lambda: script(f'{EDITOR}/check-local', '--check-only', *editor_args)),
    ]


def run_check(name, check):
    started = time.monotonic()
    try:
        ok = check()
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f'lint: {name}: {error}', file=sys.stderr)
        ok = False
    print(f'lint: {name}: {"pass" if ok else "fail"} in {time.monotonic() - started:.2f}s', flush=True)
    return ok


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--full-tree', action='store_true', help='Run every source check.')
    args = parser.parse_args(argv)
    selected = [(name, check) for name, enabled, check in checks(None if args.full_tree else Changes(ROOT)) if enabled]
    with ThreadPoolExecutor(max_workers=4) as executor:
        results = [executor.submit(run_check, name, check) for name, check in selected]
        return int(not all([result.result() for result in results]))


if __name__ == '__main__':
    sys.exit(main())
