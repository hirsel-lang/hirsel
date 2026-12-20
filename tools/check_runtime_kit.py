#!/usr/bin/env python3
"""Keep Rust compiler crates and code-generation engines out of the native runtime kit.

The kit's roots (kernel, runtime objects, the archive's loader, host,
module reader, exec helper, launcher and compiler supervisor) are linked into programs and
the installation, never into a compiler. Each root is resolved as Cargo builds it: normal
and target dependencies, with an optional dependency only when an enabled feature turns it
on. The runtime is resolved twice: with every feature but `contained`, the base archive a
program without contained Wasm links, and with `contained` as well. The base closures may
only add the edges `tools/runtime_kit_baseline.tsv` lists, and a listed edge that no longer
exists must be deleted, so the closure only shrinks. `contained` may add exactly the edges
in `CONTAINED`: the execution-only contained Wasm runtime and nothing else.
"""

from pathlib import Path
import sys
import tomllib

import check_engine_free

ROOT = Path(__file__).resolve().parents[1]
BASELINE = 'tools/runtime_kit_baseline.tsv'
# The archive compiles the loader with these runtime and module dependencies.
# The Cargo package also enables contained Wasm for the launcher.
ROOTS = (
    'hirsel-compiler', 'hirsel-core-ids', 'hirsel-core-layout', 'hirsel-core-rt', 'hirsel-distribution', 'hirsel-exec-helper', 'hirsel-host-tools',
    'hirsel-mod', 'hirsel-rt-host', 'hirsel-rt-kernel',
)
RUNTIME = 'hirsel-core-rt'
CONTAINED_FEATURE = 'contained'
CONTAINED = {('hirsel-rt-contained', 'hirsel-core-contained')}
FORBIDDEN = {
    'hirsel-core-diag', 'hirsel-core-driver', 'hirsel-core-eval', 'hirsel-core-front',
    'hirsel-core-ir', 'hirsel-core-materialize', 'hirsel-core-resolve', 'hirsel-core-syntax',
    'hirsel-core-contained', 'hirsel-cranelift', 'hirsel-llvm', 'hirsel-llvm-lazy', 'hirsel-native-link',
    'hirsel-prof', 'regalloc2', 'wasmtime',
}
FORBIDDEN_PREFIXES = ('cranelift-', 'wasmtime-')


def forbidden(name):
    return name in FORBIDDEN or name.startswith(FORBIDDEN_PREFIXES)


class Workspace:
    def __init__(self, root):
        self.shared = tomllib.loads((root / 'Cargo.toml').read_text()).get('workspace', {}).get('dependencies', {})
        self.manifests = {}
        for path in root.glob('crates/*/Cargo.toml'):
            manifest = tomllib.loads(path.read_text())
            self.manifests[manifest['package']['name']] = manifest
        self.graph = check_engine_free.lock_graph(tomllib.loads((root / 'Cargo.lock').read_text()))
        self.keys = {}
        for key in self.graph:
            self.keys.setdefault(key[0], key)

    def linked(self, name):
        """(package, key, spec) for each normal and target dependency of a workspace crate."""
        manifest = self.manifests[name]
        tables = [manifest.get('dependencies', {})]
        tables += [target.get('dependencies', {}) for target in manifest.get('target', {}).values()]
        for table in tables:
            for key, spec in table.items():
                spec = spec if isinstance(spec, dict) else {'version': spec}
                if spec.get('workspace'):
                    spec = {**self.shared.get(key, {}), **spec}
                yield spec.get('package', key), key, spec

    def enabled(self, name, requested):
        """The optional dependencies `requested` features turn on, with the features they ask of each."""
        table = self.manifests[name].get('features', {})
        explicit = {value[4:] for values in table.values() for value in values if value.startswith('dep:')}
        features, deps, weak, pending = set(), {}, [], list(requested)
        while pending:
            feature = pending.pop()
            if feature in features:
                continue
            features.add(feature)
            if feature not in table:
                if feature not in explicit and feature != 'default':
                    deps.setdefault(feature, set())  # an optional dependency's implicit feature
                continue
            for value in table[feature]:
                if value.startswith('dep:'):
                    deps.setdefault(value[4:], set())
                elif '?/' in value:
                    weak.append(tuple(value.split('?/')))
                elif '/' in value:
                    dep, wanted = value.split('/')
                    deps.setdefault(dep, set()).add(wanted)
                else:
                    pending.append(value)
        for dep, wanted in weak:
            if dep in deps:
                deps[dep].add(wanted)
        return features, deps

    def closure(self, root, features=()):
        """Return forbidden edges and the crates that enabled profiling."""
        requested = {root: {'default', *features}}
        found, outside, queue = set(), set(), [root]
        profiled = set()
        while queue:
            name = queue.pop()
            enabled, turned_on = self.enabled(name, requested[name])
            if 'prof' in enabled:
                profiled.add(name)
            names = set()
            for package, key, spec in self.linked(name):
                if spec.get('optional') and key not in turned_on:
                    continue
                names.add(package)
                if forbidden(package):
                    found.add((name, package))
                elif package in self.manifests:
                    wanted = {*spec.get('features', []), *turned_on.get(key, ())}
                    if spec.get('default-features', True):
                        wanted.add('default')
                    before = requested.get(package)
                    if before is None or not wanted <= before:
                        requested[package] = (before or set()) | wanted
                        queue.append(package)
            third = [edge for edge in self.graph[self.keys[name]][1]
                     if edge[0] in names and edge[0] not in self.manifests and not forbidden(edge[0])]
            while third:
                node = third.pop()
                if node in outside:
                    continue
                outside.add(node)
                for edge in self.graph[node][1]:
                    if forbidden(edge[0]):
                        found.add((node[0], edge[0]))
                    else:
                        third.append(edge)
        return found, profiled


def crossings(root):
    """The base configurations' edges, and the edges `contained` adds to the runtime."""
    workspace = Workspace(root)
    runtime = set(workspace.manifests[RUNTIME].get('features', {})) - {'default'}
    base, _ = workspace.closure(RUNTIME, runtime - {CONTAINED_FEATURE})
    full, _ = workspace.closure(RUNTIME, runtime)
    found = base.union(*(workspace.closure(name)[0] for name in ROOTS))
    return found, full - base


def baseline(root):
    rows = set()
    for line in (root / BASELINE).read_text().splitlines():
        if line and not line.startswith('#'):
            crate, dependency, _owner = line.split('\t')
            rows.add((crate, dependency))
    return rows


def implicit_profiling(root):
    workspace = Workspace(root)
    profiled = set()
    for name in (RUNTIME, 'hirsel-rt-host', 'hirsel-rt-kernel', 'hirsel-rt-contained'):
        features = set(workspace.manifests[name].get('features', {})) - {'prof'}
        _, enabled = workspace.closure(name, features)
        profiled.update(enabled)
    return profiled


def check(root=ROOT):
    (found, added), known = crossings(root), baseline(root)
    profiled = implicit_profiling(root)
    for name in sorted(profiled):
        print(f'{name} enables profiling without an explicit prof feature', file=sys.stderr)
    for crate, dependency in sorted(found - known):
        print(f'runtime kit links a compiler or engine crate: {crate} -> {dependency}', file=sys.stderr)
    for crate, dependency in sorted(known - found):
        print(f'{BASELINE}: {crate} -> {dependency} no longer links. Delete it.', file=sys.stderr)
    for crate, dependency in sorted(added ^ CONTAINED):
        state = 'adds' if (crate, dependency) in added else 'no longer adds'
        print(f'`{CONTAINED_FEATURE}` {state} {crate} -> {dependency}; it adds exactly {sorted(CONTAINED)}',
              file=sys.stderr)
    return not profiled and found == known and added == CONTAINED


if __name__ == '__main__':
    sys.exit(0 if check() else 1)
