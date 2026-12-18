"""Drive the pinned command line through a two-package workspace that uses the
frozen std@1: check, build, test listing, a dependency edit, a broken edit and
its repair. Usage: cli_dev_loop.py CACHE_DIR (run from the checkout root).
"""

from hashlib import sha256
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
sys.path.insert(0, str(ROOT / "tools/self-hosting"))
import cli_args_differential
import config_export
import diag_catalogue
from package_capture import capture, standard_library
from package_shell_laws import FILES
from registered_shell import standalone
from tools.compiler_cycle import development, producer
from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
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


def driver(cache, destination):
    built = producer.cached_driver(cache, ROOT / "compiler", destination)
    print("driver", "hit" if built.hit else "built", built.digest, len(built.data), flush=True)
    return built


def toolchain(work, kit):
    config_export.build_development(work / "export")
    binding = work / "export/binding.json"
    lib = standard_library(ROOT / "core/std", binding, sha256(binding.read_bytes()).hexdigest())
    raw = capture(lib)
    tools = work / "toolchain"
    tools.mkdir()
    (tools / "shell").write_bytes(kit[0])
    (tools / "descriptor").write_text(kit[1])
    (tools / "std@1.capture").write_bytes(raw)
    (tools / "std@1.sha256").write_text(sha256(raw).hexdigest())
    return tools


def component(cache, name, units, grants, limit, dest, deps=()):
    def build(seed, resolved, work):
        return standalone(seed["path"], seed["kit"], resolved, list(grants), work / name, limit).read_bytes()
    built = cache.build_component(ComponentSpec(name, tuple(units), flags=tuple(grants), deps=deps),
                                  materialize=dest, mode=0o500, builder=build)
    print(name, "hit" if built.hit else "built", built.digest, len(built.data), flush=True)
    return dest


def command_line(cache, pin, dest):
    generator = component(cache, "diag-generator", diag_catalogue.generator_units(), ("--dir", "."),
                          diag_catalogue.GENERATOR_LIMIT, dest.parent / "diag-generator")
    units = cli_args_differential.units(diag_catalogue.run_generator(generator))
    units = [u for u in units if u[0] != "pinned"] + [u for u in units if u[0] == "pinned"]
    grants = ("--dir", ".", "--grant", "ReadOnlyDir=/kit", "--grant", f"Exec=driver:{pin.upper()}")
    return component(cache, "hirsel-cli-pinned", units, grants, 12 << 20, dest, deps=(("driver", pin),))


def launcher(cli, compiled, tools, src):
    base = isolated_command(cli)
    at = base.index("--chdir")
    del base[at:at + 2]
    assert base[-2:] == ["--", "/candidate"]
    binds = ["--ro-bind", "/usr/bin/dash", "/setup", "--ro-bind", str(compiled), "/driver",
             "--ro-bind", str(tools), "/kit", "--bind", str(src), "/src", "--chdir", "/src"]
    setup = 'exec 3</driver 4</tmp; exec /candidate "$@"'

    def invoke(*args):
        r = subprocess.run([*base[:-2], *binds, "--", "/setup", "-c", setup, "hirsel", *args],
                           input=b"", capture_output=True, env={}, timeout=240)
        print(args, r.returncode, r.stdout[:160], r.stderr[:240], flush=True)
        return r.returncode, r.stdout, r.stderr
    return invoke


def exit_of(image, work):
    copy = work / "image"
    shutil.copyfile(image, copy)
    copy.chmod(0o700)
    status = subprocess.run(isolated_command(copy), capture_output=True, env={}, timeout=60).returncode
    copy.unlink()
    return status


def write(src, files):
    for path, data in files.items():
        (src / path).parent.mkdir(parents=True, exist_ok=True)
        (src / path).write_bytes(data)


def exercise(state):
    with NativeBuildCache.open(state) as cache, tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        built = driver(cache, work / "driver")
        seed = development.open_development(work)
        tools = toolchain(work, seed["kit"])
        cli = command_line(cache, built.digest, work / "hirsel")
        files = workspace()
        src = work / "src"
        write(src, files)
        invoke = launcher(cli, work / "driver", tools, src)

        checked = invoke("check", "app")
        assert checked[0] == 0 and checked[1].startswith(b"accepted: ") and checked[2] == b"", checked
        assert invoke("check", "./app/") == checked
        assert invoke("build", "app", "-o", "cold") == (0, b"", b"")
        assert invoke("build", "app", "-o", "unchanged") == (0, b"", b"")
        cold = (src / "cold").read_bytes()
        assert (src / "unchanged").read_bytes() == cold and exit_of(src / "cold", work) == 41
        if not os.access(src / "cold", os.X_OK):
            print("missing: build output is not executable until a DirView(CreateExecutable) grant", flush=True)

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
        for op in ("run", "test"):
            status, out, err = invoke(op, "app")
            assert status == 70 and out == b"", (op, status, err)
            print(f"missing: {op} waits on the trusted launcher preparation", flush=True)

        write(src, {LIB: files[LIB].replace(b"Number(n: 41)", b"Number(n: 42)")})
        assert invoke("check", "app") == checked
        assert invoke("build", "app", "-o", "edit") == (0, b"", b"")
        edit = (src / "edit").read_bytes()
        assert edit != cold and exit_of(src / "edit", work) == 42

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
    exercise(Path(sys.argv[1]).resolve())
