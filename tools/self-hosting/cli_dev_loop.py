"""Shared two-package workspace fixture and component-build helper for Direct self-hosting laws."""

from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))
from package_shell_laws import FILES
from registered_shell import standalone

LIB = "lib/lib.hirsel"
STD_ROW = b'''        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
    ],
)
'''
TESTS = b'''@test
fn pass_answer() -> Result[(), ()] {
    assert(answer.code(same.make()) > 40u8)
    Ok(())
}
@test
fn fail_answer() -> Result[(), ()] {
    assert(answer.code(same.make()) == 0u8)
    Ok(())
}
'''


def workspace():
    files = dict(FILES)
    files["hirsel.lock"] = files["hirsel.lock"].replace(
        b'dir: "lib",\n            ),\n            edges: []', b'dir: "lib",\n            ),\n            edges: ["std@1"]',
    ).replace(b"    ],\n)\n", STD_ROW)
    files["lib/hirsel.hcfg"] = files["lib/hirsel.hcfg"].replace(
        b"dependencies: []", b'dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))]')
    files[LIB] = files[LIB].replace(
        b"pub fn code(x: Number) -> u8 { x.n }",
        b"pub fn code(x: Number) -> u8 { if std.sha256.hash(b\"abc\")[0] == 186u8 { x.n } else { 0 } }")
    files["app/hirsel.hcfg"] = files["app/hirsel.hcfg"].replace(
        b"    program:", b'    tests: Some(Tests(sources: [("tests/laws.hirsel", "laws")], grants: [], runs: [])),\n    program:')
    files["app/tests/laws.hirsel"] = TESTS
    return files


def component(cache, name, units, grants, limit, dest, deps=()):
    from tools.compiler_cycle.cache import ComponentSpec
    def build(seed, resolved, work):
        return standalone(seed["path"], seed["kit"], resolved, list(grants), work / name, limit).read_bytes()
    built = cache.build_component(ComponentSpec(name, tuple(units), flags=tuple(grants), deps=deps),
                                  materialize=dest, mode=0o500, builder=build)
    print(name, "hit" if built.hit else "built", built.digest, len(built.data), flush=True)
    return dest


def write(src, files):
    for path, data in files.items():
        (src / path).parent.mkdir(parents=True, exist_ok=True)
        (src / path).write_bytes(data)
