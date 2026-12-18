"""Build the private launch fixture and its independent renderer laws with Direct."""

from pathlib import Path
import subprocess
import tempfile

import cli_args_differential
import diag_catalogue
from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.development import open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import _standalone_args
from tools.compiler_cycle.session import isolated_command


ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "tools/self-hosting"
FLAGS = ("--dir", ".")


def startup_spec(startup):
    units = [("std." + stem.partition("-")[0], ROOT / "core/std" / (stem + ".hirsel"))
             for stem in (*cli_args_differential.STD, "hex", "map", "order")]
    units.extend(("evaluator." + name, ROOT / "compiler/hirsel-guest-eval" / (name + ".hirsel"))
                 for name in ("docs_library", "environment_plan"))
    table = ("types", "commands", "flags", "tool_flags", "operate_commands", "profile_commands")
    units.extend(("table" if name in table else name, ROOT / "compiler/hirsel-cli-args" / (name + ".hirsel"))
                 for name in (*table, "parse", "render"))
    units.append(("generation", HERE / "cli_generation.hirsel"))
    units.append(("main", startup))
    units.extend(("main", HERE / f"cli_{name}.hirsel")
                 for name in ("registration", "version", "version_request", "version_dispatch", "generation_laws"))
    return ComponentSpec("cli-startup-laws", tuple(units), flags=FLAGS)


def version_spec(data):
    # The request laws call cli.arrange directly, without the installed driver entry.
    units = [("cli" if name == "main" else name, data)
             for name, data in cli_args_differential.units(data) if name != "pinned"]
    units.extend(("main", HERE / f"cli_{name}.hirsel")
                 for name in ("version", "version_request", "version_request_laws", "version_laws"))
    return ComponentSpec("cli-version-laws", tuple(units))


def layout(producer, units, flags):
    # The standalone reader chooses the last unit as the entry. Keep each
    # input distinct in the cache key and assemble the private unit only here.
    main = b"\n".join(data for name, data in units if name == "main")
    sources = [(name, data) for name, data in units if name != "main"]
    args, data = _standalone_args(producer["kit"], [*sources, ("main", main)], flags)
    built = subprocess.run([*isolated_command(producer["path"]), "standalone", *args],
                           input=data, capture_output=True, env={})
    if built.returncode or built.stderr or not built.stdout.startswith(b"\x7fELF"):
        raise Refused(f"startup layout failed ({built.returncode}): {built.stderr[:500]!r}")
    return built.stdout


def build(spec, cache, *, materialize=None, after_layout=None):
    def builder(producer, units, _work):
        output = layout(producer, units, spec.flags)
        if after_layout:
            after_layout()
        return output

    with tempfile.TemporaryDirectory() as work:
        producer = open_development(Path(work))
        return cache.build_component(spec, producer=producer, builder=builder, materialize=materialize)


def build_laws(root):
    # The fixture gets Dir(".") only on root. Never put the controller key
    # or the writable cache there.
    program = root / "check"
    with tempfile.TemporaryDirectory() as work:
        check_build(Path(work), program)
    return program


def check_build(root, program):
    cache = root / "cache"
    original = HERE / "cli_startup.hirsel"
    path = root / original.name
    data = original.read_bytes()
    path.write_bytes(data)
    fixture = startup_spec(path)
    cold = NativeBuildCache.open(cache)
    generator = ComponentSpec("cli-startup-diag", (*diag_catalogue.std_units(), *diag_catalogue.diag_units(),
                              ("main", diag_catalogue.DIAG_DIR / "generator.hirsel")), flags=FLAGS)
    catalogue = root / "generator"
    generated = build(generator, cold, materialize=catalogue)
    renderer = version_spec(diag_catalogue.run_generator(catalogue))
    first = build(fixture, cold)
    control = build(renderer, cold)
    assert not first.hit and not control.hit and not generated.hit
    warm = NativeBuildCache.open(cache, create=False)
    again = build(fixture, warm, materialize=program)
    assert again.hit and again.key == first.key and program.read_bytes() == first.data == again.data
    old = b"invalid embedded Hirsel release version"
    assert data.count(old) == 1
    path.write_bytes(data.replace(old, b"changed release diagnostic"))
    edited = build(fixture, warm)
    independent = build(renderer, warm)
    assert build(generator, warm).hit
    assert not edited.hit and edited.key != first.key and edited.data != first.data
    assert independent.hit and independent.data == control.data
    path.unlink()
    try:
        build(fixture, warm)
    except Refused as exc:
        assert str(path) in str(exc), exc
    else:
        raise AssertionError("missing startup input accepted")
    path.write_bytes(data + b"\n")
    try:
        build(fixture, warm, after_layout=lambda: path.write_bytes(data))
    except Refused as exc:
        assert "sources changed during build" in str(exc), exc
    else:
        raise AssertionError("changed startup input accepted")
    restored = build(fixture, warm)
    assert restored.hit and restored.data == first.data
    print(f"startup {first.digest} cold, warm, selective invalidation, missing and changed refusals, revert passed")
