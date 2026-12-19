"""Build the private launch fixture and its independent renderer laws with Direct."""

from pathlib import Path
import re
import subprocess
import tempfile

from tools.compiler_cycle.seed import package_units
from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache, gen_units
from tools.compiler_cycle.development import open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.session import _standalone_args
from tools.compiler_cycle.session import isolated_command


ROOT = Path(__file__).resolve().parents[2]
HERE = ROOT / "tools/self-hosting"
PACKAGE = ROOT / "compiler/hirsel-cli-args"
FLAGS = ("--dir", ".")
STD = ("string-find", "string-unicode", "string", "char", "list", "int", "net",
       "float", "float-ieee", "float-math", "cursor", "path_pattern", "path", "file", "dir", "io",
       "sha256", "hex", "map", "order")
LOCK_GUEST_UNITS = (
    ("release_manifest", ("release_manifest", "lock_inspect")),
    ("hook_ops", ("crypto", "digests", "hook_ops", "signatures", "storage", "machine", "guest_image",
                  "cleanup", "packed", "stream", "maps", "scalar", "vectors", "sink")),
    ("ml_verify", ("ml_verify",)), ("hook_kernel", ("argon2_kernel",)), ("hook_blake", ("argon2_blake",)),
    ("hook_block", ("argon2_block",)), ("meter", ("meter",)), ("exec", ("exec",)), ("guest", ("guest",)),
    ("validate", ("origins", "validate")), ("plan", ("plan",)), ("witness", ("witness",)), ("decode", ("decode",)),
)


def explain_data():
    gen_units(ROOT, write=True)
    return (PACKAGE / "diag_data.hirsel").read_bytes()


def cli_args_units(data):
    diag = [("diag", (ROOT / "compiler/hirsel-core-diag" / name).read_bytes())
            for name in ("types.hirsel", "spec.hirsel", "cases.hirsel", "codec.hirsel", "explain.hirsel")]
    units = [
        ("core.sha3", (ROOT / "core/core/sha3.hirsel").read_bytes()),
        *((f"std.{s.partition('-')[0]}", (ROOT / f"core/std/{s}.hirsel").read_bytes()) for s in STD),
        ("std.data", (ROOT / "core/std/data.hirsel").read_bytes()),
        ("std.lock", (ROOT / "core/std/lock-schema.hirsel").read_bytes()),
        *((f"evaluator.{m}", (ROOT / f"compiler/hirsel-guest-eval/{m}.hirsel").read_bytes())
          for m in ("docs_library", "environment_plan")),
        *((f"evaluator.{m}", (ROOT / f"compiler/hirsel-guest-eval/{s}.hirsel").read_bytes())
          for m, fs in LOCK_GUEST_UNITS for s in fs),
        *((u, p.read_bytes()) for p, u in package_units(ROOT / "compiler/hirsel-format")),
    ]
    gen_units(ROOT, write=True)
    units.extend([
        *diag,
        ("diag_data", data),
        ("lock_witness_data", (PACKAGE / "lock_witness_data.hirsel").read_bytes()),
        ("settings_data", (PACKAGE / "settings_data.hirsel").read_bytes()),
    ])
    manifest = (PACKAGE / "hirsel.hcfg").read_text().partition("tests:")[0]
    units.extend(
        (m, (PACKAGE / f).read_bytes())
        for f, m in re.findall(r'\("([^"]+\.hirsel)", "(\w+)"\)', manifest)
        if f not in (
            "diag_data.hirsel",
            "lock_witness_data.hirsel",
            "settings_data.hirsel",
            "show_settings_cli.hirsel",
            "serve_settings_cli.hirsel",
            "watch_cli.hirsel",
            "dep_edit_core.hirsel",
            "eval_options_cli.hirsel",
            "pkg_archive_core.hirsel",
            "pkg_archive_lock.hirsel",
            "publish_core.hirsel",
            "sdk_plan.hirsel",
            "secret_crypto.hirsel",
            "secret_cli.hirsel",
            "cache_cli_core.hirsel",
            "discovery_cli_core.hirsel",
            "registry_admin_core.hirsel",
            "dir_view_parse.hirsel",
            "startup_cmds.hirsel",
            "config_cut1_cli.hirsel",
            "compiler_flags_core.hirsel",
            "build_describe_core.hirsel",
            "ed25519_core.hirsel",
            "dev_launch_core.hirsel",
            "app_review_core.hirsel",
            "app_review_verify.hirsel",
            "app_review_plan.hirsel",
        )
    )
    return units


def startup_spec(startup):
    units = [("std." + stem.partition("-")[0], ROOT / "core/std" / (stem + ".hirsel"))
             for stem in STD]
    units.extend(("evaluator." + name, ROOT / "compiler/hirsel-guest-eval" / (name + ".hirsel"))
                 for name in ("docs_library", "environment_plan"))
    table = ("types", "commands", "flags", "tool_flags", "operate_commands", "profile_commands")
    units.extend(("table" if name in table else name, ROOT / "compiler/hirsel-cli-args" / (name + ".hirsel"))
                 for name in (*table, "parse", "render", "startup_cmds", "startup_version_core"))
    units.append(("generation", HERE / "cli_generation.hirsel"))
    units.append(("main", startup))
    units.extend(("main", HERE / f"cli_{name}.hirsel")
                 for name in ("registration", "version", "version_request", "version_dispatch", "generation_laws"))
    return ComponentSpec("cli-startup-laws", tuple(units), flags=FLAGS)


def version_spec(data):
    # The request laws call cli.arrange directly, without the installed driver entry.
    units = [("cli" if name == "main" else name, data)
             for name, data in cli_args_units(data)]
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
    gen_units(ROOT, write=True)
    renderer = version_spec((ROOT / "compiler/hirsel-cli-args/diag_data.hirsel").read_bytes())
    first = build(fixture, cold)
    control = build(renderer, cold)
    assert not first.hit and not control.hit
    warm = NativeBuildCache.open(cache, create=False)
    again = build(fixture, warm, materialize=program)
    assert again.hit and again.key == first.key and program.read_bytes() == first.data == again.data
    old = b"invalid embedded Hirsel release version"
    assert data.count(old) == 1
    path.write_bytes(data.replace(old, b"changed release diagnostic"))
    edited = build(fixture, warm)
    independent = build(renderer, warm)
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
