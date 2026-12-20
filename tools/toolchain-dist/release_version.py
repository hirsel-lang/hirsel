#!/usr/bin/env python3
"""Refuse release tags below the toolchain distribution floor of their source.

    release_version.py TAG       refuse TAG when its version core is below the floor
    release_version.py --floor   print the floor
    release_version.py --terms   print each term of the floor and its source

The floor is the least version core a toolchain built from this source may carry:
the highest of the package minimum base, the first Hirsel that reads the package
encoding this source writes, and the `min_hirsel` of every vendored package. A
toolchain below it refuses its own vendored packages (docs/spec/packages.md, MIN-2).
"""

from pathlib import Path
import re
import subprocess
import sys


MINIMUM_FILE = Path('docs/spec/package-minimum-base')
FIRST_READER_FILE = Path('compiler/hirsel-read-source/content.hirsel')
VENDOR_DIR = Path('core/vendor')
ROOT = Path(__file__).resolve().parents[2]
NUMBER = r'(?:0|[1-9][0-9]*)'
CORE = rf'{NUMBER}\.{NUMBER}\.{NUMBER}'
IDENTIFIERS = r'[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*'
RELEASE_TAG = re.compile(rf'v({CORE})(?:-({IDENTIFIERS}))?(?:\+{IDENTIFIERS})?')
FIRST_READER = re.compile(r'pub const ENCODING_FIRST_READER: Release = '
                          r'Release\(major: ([0-9]+), minor: ([0-9]+), patch: ([0-9]+)\)')
# Encodings from this version on open with the encoding and the declared minimum.
MINIMUM_ENCODING = 7


def spelled(core):
    return '.'.join(map(str, core))


class Source:
    """Tracked files of `root`'s working tree, or of `commit` in its repository."""

    def __init__(self, root, commit=None):
        self.root = Path(root)
        self.commit = commit

    def git(self, *args):
        return subprocess.check_output(['git', '-C', str(self.root), *args])

    def read(self, path):
        if self.commit is None:
            return (self.root / path).read_bytes()
        return self.git('show', f'{self.commit}:{path.as_posix()}')

    def files(self, directory):
        if self.commit is None:
            base = self.root / directory
            return sorted(path.relative_to(self.root) for path in base.rglob('*') if path.is_file())
        listing = self.git('ls-tree', '-r', '-z', '--name-only', self.commit, '--', directory.as_posix())
        return [Path(name) for name in listing.decode().split('\0') if name]


def leb128(content, offset):
    value, shift = 0, 0
    while True:
        if offset >= len(content):
            raise ValueError('truncated')
        byte = content[offset]
        offset += 1
        value |= (byte & 0x7f) << shift
        shift += 7
        if not byte & 0x80:
            return value, offset


def encoded_minimum(content):
    """Items 1 and 2 of canonical content (docs/spec/packages.md section 1): the
    encoding, then from encoding 7 the declared minimum. Earlier encodings declare none."""
    encoding, offset = leb128(content, 0)
    if encoding < MINIMUM_ENCODING:
        return None
    core = []
    for _ in range(3):
        number, offset = leb128(content, offset)
        core.append(number)
    return tuple(core)


def floor_terms(source):
    """Each term of the distribution floor, as (what, core)."""
    minimum = source.read(MINIMUM_FILE).decode().strip()
    if not re.fullmatch(CORE, minimum):
        raise ValueError(f'{MINIMUM_FILE} must contain MAJOR.MINOR.PATCH')
    terms = [(str(MINIMUM_FILE), tuple(map(int, minimum.split('.'))))]
    reader = FIRST_READER.search(source.read(FIRST_READER_FILE).decode())
    if reader is None:
        raise ValueError(f'{FIRST_READER_FILE} no longer spells `ENCODING_FIRST_READER` as `Release(major: MAJOR, minor: MINOR, patch: PATCH)`')
    terms.append((f'ENCODING_FIRST_READER in {FIRST_READER_FILE}', tuple(map(int, reader.groups()))))
    for path in source.files(VENDOR_DIR):
        try:
            declared = encoded_minimum(source.read(path))
        except ValueError as error:
            raise ValueError(f'{path}: {error}') from None
        if declared is not None:
            terms.append((str(path), declared))
    return terms


def distribution_floor(root=ROOT, commit=None):
    """The highest floor term of `root`'s working tree, or of `commit` in its repository."""
    return max(core for _, core in floor_terms(Source(root, commit)))


def check_release_tag(tag, root=ROOT):
    match = RELEASE_TAG.fullmatch(tag)
    if not match or any(part.isdigit() and len(part) > 1 and part.startswith('0')
                        for part in (match[2] or '').split('.')):
        raise ValueError(f'invalid release tag: {tag}')
    floor = distribution_floor(root)
    if tuple(map(int, match[1].split('.'))) < floor:
        raise ValueError(f'{tag} is below the toolchain distribution floor {spelled(floor)} '
                         f'(release_version.py --terms names its terms)')
    return match[1]


if __name__ == '__main__':
    if len(sys.argv) != 2:
        sys.exit(f'usage: {Path(sys.argv[0]).name} TAG | --floor | --terms')
    try:
        if sys.argv[1] == '--floor':
            print(spelled(distribution_floor()))
        elif sys.argv[1] == '--terms':
            for what, core in floor_terms(Source(ROOT)):
                print(f'{spelled(core)}  {what}')
        else:
            check_release_tag(sys.argv[1])
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
