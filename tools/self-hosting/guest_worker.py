"""Private compiler-worker inputs. One staged package for the entry and its laws."""

from pathlib import Path
import argparse
import base64
import hashlib
import re
import shutil
import subprocess
import sys
import zlib

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.seed import PACKAGE, guest_producer, hdata_list


WORKER_TARGETS = {
    "x86_64-unknown-linux-gnu": ("Linux", "X86_64"),
    "aarch64-unknown-linux-gnu": ("Linux", "Aarch64"),
    "aarch64-apple-darwin": ("Macos", "Aarch64"),
}


# Take every file in each supplied module, in manifest order. The codec
# uses std.string, whose full implementation also needs list and char.
GUEST_MODULES = frozenset({
    "codec", "codec_mismatch", "codec_sink", "codec_storage", "utf8", "int",
    "key_sink", "sha256", "float", "crc64avro", "guest", "string", "char", "list",
})


def worker_sources(compiler=PACKAGE):
    """The reader program itself requires Args and standard streams."""
    reader = compiler.parent / "hirsel-read-source"
    declared = hdata_list((reader / "hirsel.hdata").read_text(), "sources")
    modules = [("content.hirsel", "content"), ("archive.hirsel", "package_archive")]
    selected = [(name, unit) for name, unit in re.findall(r'\("([^"]+)", "([^"]+)"\)', declared)
                if unit in {"content", "package_archive"}]
    if selected != modules:
        raise Refused("guest archive input differs from the reader inventory")
    paths = [(reader / name, unit) for name, unit in selected]
    for name in ("guest_worker.hirsel", "guest_overlay.hirsel", "guest_installed.hirsel", "guest_resolve.hirsel",
                 "guest_library.hirsel", "sizing.hirsel"):
        paths.append((compiler / name, "guest_worker"))
    paths.append((compiler / "guest_entry.hirsel", "main"))
    return tuple((path.relative_to(compiler.parent), unit, path.read_bytes()) for path, unit in paths)


def package_inputs(directory, *, workspace_root=False):
    """Freeze the production manifest and exactly its declared source files."""
    config = directory / "hirsel.hdata"
    text = config.read_text()
    if workspace_root:
        # A workspace root's production lists are inside root_package.
        _, marker, text = text.partition("\n    root_package: Some(Package(")
        if not marker:
            raise Refused(f"missing root package in {config}")
        text = "\n".join(line.removeprefix("    ") for line in text.splitlines())
    text = text.split("\n    tests:", 1)[0]
    declared = hdata_list(text, "sources") or ""
    pattern = re.compile(r'\s*\("([^"]+)",\s*"([^"]+)"\),\s*')
    if not declared or pattern.sub("", declared):
        raise Refused(f"unsupported source inventory in {config}")
    rows = [(Path("hirsel.hdata"), "manifest", text.encode())]
    for path, module in pattern.findall(declared):
        name = Path(path)
        if name.is_absolute() or ".." in name.parts or name.as_posix() != path:
            raise Refused(f"invalid source path in {config}: {path}")
        rows.append((name, module, (directory / name).read_bytes()))
    return tuple(rows)


GUEST_DEPS = ("hirsel-source", "hirsel-unicode-text", "hirsel-guest-eval", "hirsel-registry-check")


def workspace_inputs(workspace):
    rows = [(Path(name), "workspace", (workspace / name).read_bytes())
            for name in ("hirsel.hdata", "hirsel.test.lock")]
    for package in GUEST_DEPS:
        rows.extend((package / path, unit, data)
                    for path, unit, data in package_inputs(workspace / package))
    return tuple(rows)


def worker_identity(producer, sources, workspace, standard, core):
    """Portable implementation inputs only. The launch binding pins the executable separately."""
    digest = hashlib.sha256(b"hirsel.closed-guest-worker.v1\0")
    digest.update(producer.identity)
    seen = set()
    for prefix, rows in (("compiler", sources), ("compiler", workspace),
                         ("core/std", standard), ("core/core", core)):
        for path, unit, data in rows:
            logical = (prefix / path).as_posix()
            if logical in seen:
                raise Refused(f"duplicate worker input: {logical}")
            seen.add(logical)
            if prefix == "core/std" and unit in GUEST_MODULES:
                unit = f"guest:{unit}"
            for field in (logical.encode(), unit.encode(), data):
                digest.update(len(field).to_bytes(8, "little"))
                digest.update(hashlib.sha256(field).digest())
    return digest.digest()


def stage_reference(root, compiler=PACKAGE, *, target, hirsel):
    """Use the compiler's existing test dependencies without granting the reader program."""
    if target not in WORKER_TARGETS:
        raise Refused(f"unsupported guest worker target: {target}")
    os_name, arch = WORKER_TARGETS[target]
    sources = worker_sources(compiler)
    producer = guest_producer(compiler)
    workspace = workspace_inputs(compiler.parent)
    std = compiler.parents[1] / "core/std"
    standard = package_inputs(std)
    core = std.parent / "core"
    providers = tuple((path.relative_to(core), "core", path.read_bytes())
                      for path in sorted(core.rglob("*.hirsel")))
    if not providers:
        raise Refused("missing core provider sources")
    # Project the existing evaluation dependency and the compiler's stream
    # grants together. Other members can have unrelated test-only edges.
    text = (compiler / "hirsel.hdata").read_text()
    program = text[text.index("    program: Some("):]
    deps = hdata_list(text, "dependencies")
    extra = text.split("        dependencies: Some([", 1)[1].split("        ]),", 1)[0]
    rows = "".join(f'        ("{path.name}", "{unit}"),\n' for path, unit, _ in sources)
    rows += '        ("installation.hirsel", "supply"),\n'
    header = producer.manifest.rstrip().removesuffix(")").rstrip()
    header = header.replace(deps, deps.rstrip() + extra + "\n    ", 1)
    original = hdata_list(header, "sources")
    header = header.replace(original, original.rstrip() + "\n" + rows + "    ", 1)
    # Only the supervisor's memory cap refuses memory: status 102,
    # `run stop: HostMemory`, which it answers as Limit::Memory.
    build = "    build: Some(Build(root_limit: Some(9223372036854775807))),\n"
    production = header + "\n" + build + program
    manifest = (Path(compiler.name) / "hirsel.hdata", "manifest", production.encode())
    identity = worker_identity(producer, (*sources, manifest), workspace, standard, providers)
    shutil.copytree(compiler.parent, root, ignore=shutil.ignore_patterns(compiler.name, "*.py", "*.sh"))
    if workspace_inputs(root) != workspace:
        raise Refused("staged guest workspace differs from captured inputs")
    package = root / compiler.name
    producer.write_package(package)
    for path, _, data in sources:
        with (package / path.name).open("xb") as dest:
            dest.write(data)
    tests = []
    for name in ("guest_inputs.hirsel", "guest_overlay_laws.hirsel", "sizing_laws.hirsel"):
        shutil.copyfile(compiler / "tests" / name, package / name)
        tests.append(f'            ("{name}", "laws"),')
    inputs = []
    core_modules = {path.stem for path, _, _ in providers if path.parent == Path(".")}
    found = set()
    for path, module, data in standard:
        if module == "manifest":
            continue
        checked = module in GUEST_MODULES
        if checked:
            found.add(module)
        # The complete std tree exceeds Direct's static text segment. Keep
        # exact, independently bounded source bodies, including unused units.
        encoder = zlib.compressobj(9, zlib.DEFLATED, -15)
        encoded = base64.b64encode(encoder.compress(data) + encoder.flush()).decode("ascii")
        digest = ", ".join(str(b) for b in hashlib.sha256(data).digest())
        inputs.append(f'    guest_worker.StandardSource(path: "{path}", module: "{module}", '
                      f'checked: {str(checked).lower()}, extends_core: {str(module in core_modules).lower()}, '
                      f'digest: [{digest}], text: guest_text("{encoded}", {len(data)})),')
    if found != GUEST_MODULES:
        raise Refused(f"missing std inputs for guest laws: {sorted(GUEST_MODULES - found)}")
    # This private projection has no host calls, extra authorities or
    # installed package registrations. Use the full common implementation
    # for policy, layout and charging until narrower closures are proved.
    tag = ", ".join(str(b) for b in identity)
    (package / "installation.hirsel").write_text(
        """fn guest_text(encoded: String, size: u64) -> Bytes {
    let mut compressed: Bytes = []
    if !std.base64.decode(mut compressed, string.as_bytes(encoded)) { fail("guest source encoding") }
    let mut text: Bytes = []
    let Ok(_) = std.flate.decode(mut text, std.flate.Raw, compressed, size) else { fail("guest source compression") }
    if list.len(text) != size { fail("guest source length") }
    take text
}

"""
        'fn guest_library() -> List[guest_worker.StandardSource] {\n    [\n'
        + "\n".join(inputs) + '\n    ]\n}\n'
        + f"""pub fn installation() -> guest_worker.Installation {{
    if target.os != ({os_name} : target.Os) || target.arch != ({arch} : target.Arch) {{
        fail("guest installation differs from its executable target")
    }}
    let common: Inline[u8, 32] = [{tag}]
    let env = closed.GuestEnvironment(
        compiler: common, target: "{target}",
        schema: common, prices: common, manifests: common, bindings: common,
        authority: common, published_sources: common, declared: common, host_functions: common,
    )
    guest_worker.Installation(
        running: content.Release(major: 0, minor: 0, patch: 0),
        environment: take env, standard: guest_library(),
        registrations: map.new(), packages: map.new(),
    )
}}
""")
    laws = ("    tests: Some(Tests(\n        sources: [\n" + "\n".join(tests)
            + "\n        ],\n        grants: [],\n        runs: [],\n    )),\n")
    (package / "hirsel.hdata").write_text(header + "\n" + build + laws + program)
    subprocess.run([hirsel.absolute(), "lock", "--offline"], cwd=root, check=True)
    return identity


def run_laws(root, hirsel):
    """Run hirsel test against the projected worker and its actual provider inventory."""
    cases = (
        "local/hirsel_compiler@0/laws/sizing_dispatch_binds_the_selected_section",
        "local/hirsel_compiler@0/laws/sizing_preserves_the_native_triple_and_optional_root",
        "local/hirsel_compiler@0/laws/sizing_admits_only_the_closed_adapter_and_preserves_its_envelope",
        "local/hirsel_compiler@0/laws/guest_archive_reports_the_whole_export_and_atomic_repairs",
        "local/hirsel_compiler@0/laws/guest_archive_ranks_visible_members_and_core_extensions",
        "local/hirsel_compiler@0/laws/guest_archive_calls_string_provider",
        "local/hirsel_compiler@0/laws/guest_archive_charges_the_failed_generic_binding",
        "local/hirsel_compiler@0/laws/guest_archive_matches_a_concrete_result_without_an_erasure_edge",
        "local/hirsel_compiler@0/laws/guest_archive_releases_borrowed_text_on_each_exit",
        "local/hirsel_compiler@0/laws/guest_archive_binds_sibling_roots_and_recharges_hits",
        "local/hirsel_compiler@0/laws/guest_archive_keeps_transitive_aliases_private",
        "local/hirsel_compiler@0/laws/guest_archive_selects_split_module_and_locates_the_declaring_file",
        "local/hirsel_compiler@0/laws/guest_archive_rebuilds_the_canonical_head",
        "local/hirsel_compiler@0/laws/guest_archive_rejects_bad_submissions_in_order",
        "local/hirsel_compiler@0/laws/guest_archive_preserves_dependencies_modules_and_assets",
        "local/hirsel_compiler@0/laws/guest_installed_supply_is_pinned_before_binding",
        "local/hirsel_compiler@0/laws/guest_archive_executes_the_bound_export_and_recharges_hits",
        "local/hirsel_compiler@0/laws/guest_archive_unit_rechecks_selection_and_preserves_metered_failures",
        "local/hirsel_compiler@0/laws/guest_archive_reopens_integer_failure_at_both_limits",
        "local/hirsel_compiler@0/laws/guest_service_distinguishes_metered_stops_from_unpublished_refusals",
    )
    subprocess.run([hirsel.absolute(), "test", "--all", "hirsel-compiler", "--offline", "--frozen",
                    "--rerun", "-j", "2", "--test-timeout", "300",
                    *(arg for case in cases for arg in ("--exact", case))], cwd=root, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path)
    parser.add_argument("--target", required=True, choices=WORKER_TARGETS)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--hirsel", type=Path)
    mode.add_argument("--test", type=Path, metavar="HIRSEL", help="run the staged worker laws")
    args = parser.parse_args()
    stage_reference(args.root, target=args.target, hirsel=args.test or args.hirsel)
    if args.test:
        run_laws(args.root, args.test)
