#!/usr/bin/env python3
"""Keep Rust compiler crates and code-generation engines out of the native runtime kit.

The kit's roots (kernel, runtime objects, host, module reader, exec helper, launcher and
compiler supervisor) are linked into programs and the installation, never into a compiler.
An edge from a crate in their link closure to a compiler crate or an engine is refused
unless `tools/runtime_kit_baseline.tsv` lists it; a listed edge that no longer exists must
be deleted from the baseline, so the closure only shrinks. Link closure follows
`check_engine_free`: normal and target dependencies, optional ones included.
"""

from pathlib import Path
import sys
import tomllib

import check_engine_free

ROOT = Path(__file__).resolve().parents[1]
BASELINE = 'tools/runtime_kit_baseline.tsv'
ROOTS = (
    'hirsel-compiler', 'hirsel-core-rt', 'hirsel-distribution', 'hirsel-exec-helper', 'hirsel-launch',
    'hirsel-mod', 'hirsel-rt-host', 'hirsel-rt-kernel',
)
FORBIDDEN = {
    'hirsel-core-contract-eval', 'hirsel-core-diag', 'hirsel-core-driver', 'hirsel-core-eval', 'hirsel-core-front',
    'hirsel-core-ir', 'hirsel-core-materialize', 'hirsel-core-resolve', 'hirsel-core-syntax',
    'hirsel-core-contained', 'hirsel-cranelift', 'hirsel-llvm', 'hirsel-llvm-lazy', 'hirsel-native-link',
    'regalloc2', 'wasmtime',
}
FORBIDDEN_PREFIXES = ('cranelift-', 'wasmtime-')


def forbidden(name):
    return name in FORBIDDEN or name.startswith(FORBIDDEN_PREFIXES)


def crossings(root):
    """Every (crate, forbidden dependency) edge leaving the kit roots' permitted link closure."""
    workspace = tomllib.loads((root / 'Cargo.toml').read_text()).get('workspace', {}).get('dependencies', {})
    manifests = {}
    for path in root.glob('crates/*/Cargo.toml'):
        manifest = tomllib.loads(path.read_text())
        manifests[manifest['package']['name']] = manifest
    graph = check_engine_free.lock_graph(tomllib.loads((root / 'Cargo.lock').read_text()))
    by_name = {}
    for key in graph:
        by_name.setdefault(key[0], key)
    seen = {by_name[name] for name in ROOTS}
    queue = sorted(seen)
    found = set()
    while queue:
        node = queue.pop()
        local, edges = graph[node]
        if local:
            linked = check_engine_free.linked_names(manifests[node[0]], workspace)
            edges = [edge for edge in edges if edge[0] in linked]
        for edge in edges:
            if forbidden(edge[0]):
                found.add((node[0], edge[0]))
            elif edge not in seen:
                seen.add(edge)
                queue.append(edge)
    return found


def baseline(root):
    rows = set()
    for line in (root / BASELINE).read_text().splitlines():
        if line and not line.startswith('#'):
            crate, dependency, _owner = line.split('\t')
            rows.add((crate, dependency))
    return rows


def check(root=ROOT):
    found, known = crossings(root), baseline(root)
    for crate, dependency in sorted(found - known):
        print(f'runtime kit links a compiler or engine crate: {crate} -> {dependency}', file=sys.stderr)
    for crate, dependency in sorted(known - found):
        print(f'{BASELINE}: {crate} -> {dependency} no longer links. Delete it.', file=sys.stderr)
    return found == known


if __name__ == '__main__':
    sys.exit(0 if check() else 1)
