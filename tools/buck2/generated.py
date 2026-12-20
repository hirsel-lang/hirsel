"""Track freshness of generated Buck2 build inputs.

BUILD_INPUTS are what sync.py derives from the Cargo workspace and the
committed measurements and pins. They are gitignored and generated on demand:
bootstrap.py writes them, and `sync.py --if-stale` regenerates the parts
whose inputs changed. The client wrapper checks freshness before builds and tests.

The stamp records, for each part of the build inputs, what its generation
read (`Reads`: file contents, existence tests and glob matches, including the
generator's own code) and the outputs it wrote. A part is stale when an output
is missing or edited or when anything it read reads differently, so an edit
to a file generation never reads, such as documentation, regenerates nothing.
Generation writes an output only when its bytes change.
"""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile
import sys
from typing import NamedTuple

# Each part's outputs. Third-party dependency generation (Cargo metadata, then
# Reindeer) and first-party inventory generation (Cargo metadata, then source
# inspection) are stamped apart, so neither reruns for the other's inputs.
PARTS = {
    'third-party': ('third-party/BUCK', 'third-party/Cargo.toml', 'third-party/Cargo.lock', 'third-party/lib.rs', 'third-party/units.json'),
    'first-party': ('BUCK', 'tools/buck2/exec_sizes.bzl', 'tools/buck2/test_sizes.bzl',
                    'tools/buck2/workspace-metadata.json', 'tools/native-toolchain/pins.bzl',
                    'tools/toolchain-dist/product.bzl'),
}
BUILD_INPUTS = tuple(sorted(path for outputs in PARTS.values() for path in outputs))
STAMP = '.buck2/sync-stamp.json'
PROJECTION_INPUT = 'config-projections.json'


CHANGED = 'changed during generation'


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# A macro that includes `concat!("<prefix>", $arg)`: the file's string literals
# that name a file under the prefix are what it includes.
INCLUDE_CONCAT = re.compile(r'include(?:_str|_bytes)?!\(\s*concat!\(\s*"([^"]+)"\s*,\s*\$\w+\s*\)\s*\)')
LITERAL = re.compile(r'"([^"\\\n]+)"')

INCLUDE = re.compile(r'\binclude(?:_str|_bytes)?!\(\s*"([^"]+)"\s*\)')
PATH_ATTR = re.compile(r'#\[path\s*=\s*"([^"]+)"\s*\]')
# The memory guard (crates/hirsel-guard): every binary and test harness makes it
# the global allocator, so each sets its HIRSEL_MEMORY_LIMIT before any work.
GUARD = re.compile(r'^(?:hirsel_guard::)?install!\(', re.MULTILINE)
DOC_BLOCK = re.compile(r'^\s*//[/!]\s*```', re.MULTILINE)
# A file module declared under `#[cfg(test)]`, with the attributes around it:
# only a test build compiles it, so a library target leaves it out.
ATTRIBUTED_MOD = re.compile(r'((?:#\[[^\]]*\]\s*)+)(?:pub(?:\([^)]*\))?\s+)?mod\s+(?:r#)?(\w+)\s*;')
CFG_TEST = re.compile(r'#\[\s*cfg\s*\(\s*test\s*\)\s*\]')


class Source(NamedTuple):
    includes: tuple[str, ...]
    modules: tuple[str, ...]
    prefixes: tuple[str, ...]
    literals: tuple[str, ...]
    guard: bool
    doctests: bool
    # `(name, #[path] or "")` of each `#[cfg(test)] mod name;`.
    test_modules: tuple[tuple[str, str], ...]

    def signature(self) -> str:
        return json.dumps(self, separators=(',', ':'))


def scan(text: str) -> Source:
    """The only Rust source information available to inventory generation."""
    prefixes = tuple(sorted(set(INCLUDE_CONCAT.findall(text))))
    return Source(tuple(INCLUDE.findall(text)), tuple(PATH_ATTR.findall(text)), prefixes,
                  tuple(LITERAL.findall(text)) if prefixes else (),
                  bool(GUARD.search(text)), bool(DOC_BLOCK.search(text)),
                  tuple((name, next(iter(PATH_ATTR.findall(attrs)), ''))
                        for attrs, name in ATTRIBUTED_MOD.findall(text) if CFG_TEST.search(attrs)))


def decode(data: bytes, errors: str = 'strict') -> str:
    return data.decode('utf-8', errors).replace('\r\n', '\n').replace('\r', '\n')


class Reads:
    """What one part's generation read: each file's content digest, each path
    whose existence alone it tested, and each glob's matches. Generation reads
    the tree only through these methods, so the record is everything its
    outputs depend on, ignored files included."""

    def __init__(self, root: Path):
        self.root = root.resolve()
        self.files: dict[str, str] = {}
        self.sources: dict[str, Source] = {}
        self.probes: dict[str, bool] = {}
        self.globs: dict[str, dict[str, list[str]]] = {}

    def key(self, path) -> str:
        return key(self.root, path)

    def bytes(self, path) -> bytes:
        data = Path(path).read_bytes()
        self.note_bytes(self.key(path), digest(data))
        return data

    def note_bytes(self, name: str, checksum: str) -> None:
        self.note(self.files, name, checksum)
        self.sources.pop(name, None)

    def source(self, path, errors: str = 'strict') -> Source:
        data = Path(path).read_bytes()
        name = self.key(path)
        text = decode(data, errors)
        # Any raw read of this path requires byte equality, in either read order.
        projected = name not in self.files or name in self.sources
        self.note(self.files, name, digest(data))
        if not projected or self.files[name] == CHANGED:
            self.sources.pop(name, None)
            return scan(text)
        if name not in self.sources:
            self.sources[name] = scan(text)
        return self.sources[name]

    @staticmethod
    def note(record: dict, name: str, value) -> None:
        """Record what a read saw. One that reads differently a second time in
        the same generation changed while it ran: the record then matches
        nothing, so the part stays stale."""
        record[name] = value if record.get(name, value) == value else CHANGED

    def text(self, path, errors: str = 'strict') -> str:
        """The file as `Path.read_text` reads it: UTF-8 with universal newlines."""
        return decode(self.bytes(path), errors)

    def is_file(self, path) -> bool:
        found = Path(path).is_file()
        self.note(self.probes, self.key(path), found)
        return found

    def glob(self, directory, pattern: str) -> list[Path]:
        matches = sorted(Path(directory).glob(pattern))
        self.note(self.globs.setdefault(self.key(directory), {}), pattern, [self.key(match) for match in matches])
        return matches

    def record(self) -> dict:
        return {'files': self.files, 'probes': self.probes, 'globs': self.globs,
                'sources': {name: facts.signature() for name, facts in self.sources.items()}}


def key(root: Path, path) -> str:
    """A path as a stamp names it: relative to the root, or absolute outside it."""
    text, prefix = os.fspath(path), os.fspath(root)
    if text == prefix:
        return '.'
    return text[len(prefix) + 1:] if text.startswith(prefix + os.sep) else text


def unchanged(root: Path, reads: dict, updates: dict) -> bool:
    """Whether every file, probe and glob a part's generation read reads the same now."""
    root = root.resolve()
    if 'sources' not in reads:
        return False
    for path, recorded in reads['files'].items():
        file = root / path
        if not file.is_file():
            return False
        data = file.read_bytes()
        current = digest(data)
        if current == recorded:
            continue
        if recorded == CHANGED or path not in reads['sources']:
            return False
        try:
            if scan(decode(data)).signature() != reads['sources'][path]:
                return False
        except UnicodeDecodeError:
            return False
        updates[path] = current
    if any((root / path).is_file() != found for path, found in reads['probes'].items()):
        return False
    return all([key(root, match) for match in sorted((root / directory).glob(pattern))] == matches
               for directory, patterns in reads['globs'].items() for pattern, matches in patterns.items())


def outputs(root: Path, part: str) -> dict[str, str]:
    """Each of a part's outputs' content digest, or '' when it is missing."""
    return {path: digest((root / path).read_bytes()) if (root / path).is_file() else '' for path in PARTS[part]}


def load(root: Path) -> dict:
    try:
        stamp = json.loads((root / STAMP).read_text())
    except (OSError, ValueError):
        return {}
    parts = stamp.get('parts') if isinstance(stamp, dict) else None
    if not isinstance(parts, dict) or stamp.get('sha256') != checksum(parts):
        return {}
    return parts


def checksum(parts: dict) -> str:
    """Detect damaged observations, including a dropped file or probe."""
    return digest(json.dumps(parts, sort_keys=True).encode())


def write(path: Path, content: bytes | str) -> None:
    """Replace a generated file only when its bytes change, so an unchanged
    output wakes no file watcher."""
    data = content.encode() if isinstance(content, str) else content
    if path.is_file() and path.read_bytes() == data:
        return
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=f'.{path.name}.', delete=False) as output:
        pending = Path(output.name)
        try:
            output.write(data)
            output.close()
            pending.replace(path)
        finally:
            pending.unlink(missing_ok=True)


def record(root: Path, part: str, reads: Reads) -> None:
    """Note that a part's outputs, as they are now, were generated from `reads`."""
    parts = load(root) | {part: {'reads': reads.record(), 'outputs': outputs(root, part)}}
    save(root, parts)


def save(root: Path, parts: dict) -> None:
    stamp = {'parts': parts, 'sha256': checksum(parts)}
    write(root / STAMP, json.dumps(stamp, indent=1, sort_keys=True) + '\n')


def stale(root: Path, *, refresh: bool = False) -> list[str]:
    """The parts whose outputs are missing, edited, or generated from inputs
    that read differently now."""
    parts = load(root)
    found, changed = validate(root, parts)
    if refresh and changed:
        save(root, parts)
    return found


def validate(root: Path, parts: dict) -> tuple[list[str], bool]:
    """Recheck a candidate stamp in memory, refreshing only validated parts."""
    found = []
    changed = False
    for part in PARTS:
        updates = {}
        entry = parts.get(part)
        current_outputs = outputs(root, part)
        if not (entry and all(current_outputs.values()) and entry.get('outputs') == current_outputs
                and unchanged(root, entry['reads'], updates)):
            found.append(part)
        elif updates:
            entry['reads']['files'].update(updates)
            changed = True
    return found, changed


def current(root: Path) -> bool:
    """Whether every build input exists, unedited, as generated from what is there now."""
    return not stale(root)


def offline(arguments=()) -> bool:
    options = arguments[:arguments.index('--')] if '--' in arguments else arguments
    return (bool(os.environ.get('HIRSEL_OFFLINE')) or os.environ.get('CARGO_NET_OFFLINE') in ('true', '1')
            or any(arg in ('--local-only', '--offline', '--no-remote-cache') or 'hirsel.execution=local' in arg
                   for arg in options))


def for_build(root: Path, arguments) -> None:
    """Refresh before Buck reads the graph, including test-filter's discovery query."""
    if current(root):
        return
    if os.environ.get('CI'):
        raise SystemExit('buck2: generated inputs are stale; run python3 tools/buck2/sync.py --if-stale')
    command = [sys.executable, str(root / 'tools/buck2/sync.py'), '--for-build',
               'offline' if offline(arguments) else 'configured']
    result = subprocess.run(command, cwd=root, stdout=sys.stderr)
    if result.returncode:
        raise SystemExit(result.returncode)
    if not current(root):
        raise SystemExit('buck2: generated inputs still stale after sync. Check for concurrent edits.')


def ensure(root: Path) -> subprocess.CompletedProcess | None:
    """Regenerate the build inputs when they are stale: None when they were
    current, otherwise sync.py's result."""
    if current(root):
        return None
    return subprocess.run([sys.executable, str(root / 'tools/buck2/sync.py'), '--if-stale'], cwd=root,
                          capture_output=True, text=True)


def require(root: Path) -> None:
    """Regenerate stale build inputs, or exit with sync.py's last lines."""
    synced = ensure(root)
    if synced is not None and synced.returncode:
        lines = [line for line in (synced.stdout + synced.stderr).splitlines() if line.strip()]
        raise SystemExit('cannot generate the Buck2 build files (tools/buck2/sync.py)\n' + '\n'.join(lines[-20:]))
