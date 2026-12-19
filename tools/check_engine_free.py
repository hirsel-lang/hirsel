#!/usr/bin/env python3
"""Keep code-generation engines out of the engine-free Compiler worker library's link closure.

`hirsel-compiler-worker` holds the engine-free compiler worker helpers. Its link closure, the
normal and target dependencies of every crate it reaches, holds no engine, native linker,
driver, runtime or `hirsel` crate, so a worker that reads untrusted input carries none of them.
Build and dev dependencies do not link. Optional dependencies count: a feature can enable them.
"""

from pathlib import Path
import sys
import tomllib


ROOT = Path(__file__).resolve().parents[1]
ROOTS = ('hirsel-compiler-worker',)
ENGINES = {
    'hirsel-cli', 'hirsel-core-contained', 'hirsel-core-driver', 'hirsel-core-rt', 'hirsel-cranelift',
    'hirsel-llvm', 'hirsel-llvm-lazy', 'hirsel-native-link', 'hirsel-rt-contained', 'regalloc2', 'wasmtime',
}
ENGINE_PREFIXES = ('cranelift-', 'wasmtime-')
LINKED = ('dependencies',)


def is_engine(name):
    return name in ENGINES or name.startswith(ENGINE_PREFIXES)


def linked_names(manifest, workspace):
    """The package names `manifest` links: normal and target-specific dependencies."""
    tables = [manifest.get(section, {}) for section in LINKED]
    tables += [target.get(section, {}) for target in manifest.get('target', {}).values() for section in LINKED]
    names = set()
    for table in tables:
        for key, spec in table.items():
            if isinstance(spec, dict) and spec.get('workspace'):
                spec = workspace.get(key, spec)
            names.add(spec.get('package', key) if isinstance(spec, dict) else key)
    return names


def lock_graph(lock):
    """Each locked package's dependencies, keyed by (name, version)."""
    packages = lock['package']
    versions = {}
    for package in packages:
        versions.setdefault(package['name'], []).append(package['version'])
    graph = {}
    for package in packages:
        edges = []
        for dependency in package.get('dependencies', []):
            name, *rest = dependency.split(' ')
            edges.append((name, rest[0] if rest else versions[name][0]))
        graph[(package['name'], package['version'])] = (package.get('source') is None, edges)
    return graph


def violations(root):
    workspace_manifest = tomllib.loads((root / 'Cargo.toml').read_text())
    workspace = workspace_manifest.get('workspace', {}).get('dependencies', {})
    manifests = {}
    for path in root.glob('crates/*/Cargo.toml'):
        manifest = tomllib.loads(path.read_text())
        manifests[manifest['package']['name']] = manifest
    graph = lock_graph(tomllib.loads((root / 'Cargo.lock').read_text()))
    by_name = {}
    for key in graph:
        by_name.setdefault(key[0], key)

    found = []
    for start in ROOTS:
        origin = by_name[start]
        parent = {origin: None}
        queue = [origin]
        while queue:
            node = queue.pop(0)
            local, edges = graph[node]
            if local:
                linked = linked_names(manifests[node[0]], workspace)
                edges = [edge for edge in edges if edge[0] in linked]
            for edge in edges:
                if edge in parent:
                    continue
                parent[edge] = node
                if is_engine(edge[0]):
                    path, at = [], edge
                    while at:
                        path.append(at[0])
                        at = parent[at]
                    found.append(' -> '.join(reversed(path)))
                    continue
                queue.append(edge)
    return found


def check(root=ROOT):
    found = violations(root)
    for path in found:
        print(f'engine-free worker links an engine: {path}', file=sys.stderr)
    return not found


if __name__ == '__main__':
    sys.exit(0 if check() else 1)
