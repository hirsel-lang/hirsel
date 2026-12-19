"""Drive the bound private launcher through a two-package workspace that uses the
frozen std@1: check, build, test listing, a dependency edit, a broken edit and
its repair. Usage: cli_dev_loop.py CACHE_DIR (run from the checkout root).
"""

from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))
import config_export
from package_capture import capture, standard_library
from package_shell_laws import FILES
from registered_shell import standalone
from source_tools import _read_regular_nofollow
from tools.compiler_cycle.cache import stage_hirsel, staged_hirsel_dir
from tools.compiler_cycle.session import isolated_command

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


def toolchain(work, kit):
    config_export.build_development(work / "export")
    binding = work / "export/binding.json"
    lib = standard_library(ROOT / "core/std", binding, sha256(binding.read_bytes()).hexdigest())
    # The bound driver verifies each core source independently before use.
    for module in ("verify_hash", "verify_field", "verify_ecdsa", "p256", "p384",
                   "verify_ed", "ed25519", "verify_rsa", "rsa"):
        name = module + ".hirsel"
        lib["core@1/" + name] = _read_regular_nofollow(ROOT / "core/core" / name)
    raw = capture(lib)
    schemas = {
        f"{module}/{Path(path).name}": _read_regular_nofollow(ROOT / path)
        for module, (_, paths) in config_export.SCHEMAS.items()
        for path in paths
    }
    schemas_raw = capture(schemas)
    tools = work / "toolchain"
    tools.mkdir()
    (tools / "shell").write_bytes(kit[0])
    (tools / "descriptor").write_text(kit[1])
    (tools / "std@1.capture").write_bytes(raw)
    (tools / "std@1.sha256").write_text(sha256(raw).hexdigest())
    (tools / "builtin-schemas.capture").write_bytes(schemas_raw)
    (tools / "builtin-schemas.sha256").write_text(sha256(schemas_raw).hexdigest())
    return tools


def component(cache, name, units, grants, limit, dest, deps=()):
    from tools.compiler_cycle.build_cache import ComponentSpec
    def build(seed, resolved, work):
        return standalone(seed["path"], seed["kit"], resolved, list(grants), work / name, limit).read_bytes()
    built = cache.build_component(ComponentSpec(name, tuple(units), flags=tuple(grants), deps=deps),
                                  materialize=dest, mode=0o500, builder=build)
    print(name, "hit" if built.hit else "built", built.digest, len(built.data), flush=True)
    return dest


def launcher(work, src):
    def invoke(*args):
        r = subprocess.run(["/usr/bin/dash", "-c", 'exec 3<"$1/toolchain"; exe="$1/hirsel"; shift; exec "$exe" "$@"',
                            "hirsel", work, *args], input=b"", cwd=src, env={}, capture_output=True, timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def exit_of(image):
    assert image.stat().st_mode & 0o777 == 0o700, oct(image.stat().st_mode)
    return subprocess.run(isolated_command(image), capture_output=True, env={}, timeout=60).returncode


def write(src, files):
    for path, data in files.items():
        (src / path).parent.mkdir(parents=True, exist_ok=True)
        (src / path).write_bytes(data)


def exercise(state=None):
    built = stage_hirsel(refresh_units=False)
    print("private launcher", "hit" if built["hit"] else "built", built["digest"], flush=True)
    staged = staged_hirsel_dir()
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        files = workspace()
        src = work / "src"
        write(src, files)
        invoke = launcher(staged, src)
        assert invoke("explain", "index") == (0, (ROOT / "docs/index.md").read_bytes(), b"")

        checked = invoke("check", "app")
        assert checked[0] == 0 and checked[1].startswith(b"accepted: ") and checked[2] == b"", checked
        assert invoke("check", "./app/") == checked
        assert invoke("build", "app", "-o", "cold") == (0, b"", b"")
        assert invoke("build", "app", "-o", "unchanged") == (0, b"", b"")
        cold = (src / "cold").read_bytes()
        assert (src / "unchanged").read_bytes() == cold and exit_of(src / "cold") == 41

        listed = b"local/app@1/laws/fail_answer\nlocal/app@1/laws/pass_answer\n"
        assert invoke("test", "app", "--list") == (0, listed, b"")
        assert invoke("test", "app", "--list", "--filter", "pass") == (0, b"local/app@1/laws/pass_answer\n", b"")
        for selector in (("--filter", "absent"), ("--exact", "local/app@1/laws/absent")):
            status, out, err = invoke("test", "app", "--list", *selector)
            assert status == 2 and out == b"" and selector[1].encode() in err, (selector, status, out, err)
            assert invoke("test", "app", *selector) == (status, out, err)
        assert invoke("test", "lib", "--list") == (0, b"", b"")
        status, out, err = invoke("test", "lib")
        assert status == 2 and out == b"", (status, out, err)

        write(src, {LIB: files[LIB].replace(b"Number(n: 41)", b"Number(n: 42)")})
        assert invoke("check", "app") == checked
        assert invoke("build", "app", "-o", "edit") == (0, b"", b"")
        edit = (src / "edit").read_bytes()
        assert edit != cold and exit_of(src / "edit") == 42

        broken = files[LIB].replace(b"Number(n: 41)", b"Number(n: false)")
        write(src, {LIB: broken})
        line = broken[:broken.index(b"false")].count(b"\n") + 1
        column = broken.index(b"false") - broken.rfind(b"\n", 0, broken.index(b"false"))
        refused = invoke("check", "app")
        assert refused[:2] == (1, b"") and refused[2].startswith(f"{LIB}:{line}:{column}".encode()), refused
        assert b"bool" in refused[2] and invoke("build", "app", "-o", "broken") == refused
        assert not (src / "broken").exists()
        for words in (("--list",), ("--filter", "absent")):
            assert invoke("test", "app", *words) == refused, (words, invoke("test", "app", *words), refused)

        write(src, {LIB: files[LIB].replace(b"Number(n: 41)", b"Number(n: 42)")})
        assert invoke("check", "app") == checked
        assert invoke("build", "app", "-o", "repair") == (0, b"", b"")
        assert (src / "repair").read_bytes() == edit


if __name__ == "__main__":
    exercise(Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else None)
