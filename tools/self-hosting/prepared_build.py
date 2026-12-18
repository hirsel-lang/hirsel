"""Private Linux x86-64 checked launcher build."""

from hashlib import sha256
from itertools import accumulate
from pathlib import Path
import subprocess
import sys
import struct

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT))

import cli_args_differential
import cli_dev_loop
import diag_catalogue
from tools.compiler_cycle import development, producer, seed, session
from tools.compiler_cycle.build_cache import ComponentSpec
from tools.compiler_cycle.errors import Refused
from tools.lib.atomic import atomic_write_bytes


def constant(name, digest):
    literal = "".join(f"\\x{byte:02x}" for byte in bytes.fromhex(digest))
    return f'fn {name}() -> Bytes {{ b"{literal}" }}\n'.encode()


def owner_units(compiler, pin, standard, schemas, cli):
    pins = (constant("compiler_pin", pin) + constant("standard_pin", standard)
            + constant("shell_pin", development.SHELL) + constant("descriptor_pin", development.DESCRIPTOR))
    config_pins = constant("standard_pin", standard) + constant("schemas_pin", schemas)
    startup_std = [("std." + name, (ROOT / "core/std" / f"{name}.hirsel").read_bytes())
                   for name in ("hex", "map", "order")]
    data_schema_units = [
        ("data_schema.schema", (ROOT / "compiler/hirsel-data-schema" / f"{name}.hirsel").read_bytes())
        for name in ("schema", "sites", "builtin", "hooks")
    ]
    pinned = b"\n".join([
        *((HERE / f"cli_{name}.hirsel").read_bytes()
          for name in ("registration", "version", "version_request", "startup", "version_dispatch")),
        (HERE / "prepared_cli.hirsel").read_bytes(),
    ])
    return [
        ("prepared_run", (HERE / "prepared_contract.hirsel").read_bytes()),
        ("dir_view", (HERE / "dir_view_contract.hirsel").read_bytes()),
        ("generation_platform", (HERE / "generation_contract.hirsel").read_bytes()),
        ("dir_view", (HERE / "dir_view.hirsel").read_bytes()),
        ("prepared_run", (HERE / "prepared_run.hirsel").read_bytes()),
        ("prepared_run", (HERE / "prepared_driver.hirsel").read_bytes()),
        ("prepared_run", (HERE / "prepared_results.hirsel").read_bytes()),
        ("prepared_run", pins),
        ("check", (HERE / "prepared_capture.hirsel").read_bytes()),
        *(u for u in compiler if u[0] != "main"),
        *(("driver_call", data) for name, data in compiler if name == "main"),
        ("driver_call", (HERE / "prepared_call.hirsel").read_bytes()),
        ("driver_call", pins),
        *(u for u in cli if u not in compiler),
        ("source.hcfg", (HERE / "config-export/root.hirsel").read_bytes()),
        ("evaluator.validate", (HERE / "config-export/structure.hirsel").read_bytes()),
        ("evaluator.project", (HERE / "config-export/project.hirsel").read_bytes()),
        *data_schema_units,
        ("config_export_cli", (HERE / "prepared_config_export.hirsel").read_bytes()),
        ("config_export_cli", config_pins),
        ("driver", (ROOT / "compiler/hirsel-cli-args/driver.hirsel").read_bytes()),
        *startup_std,
        ("generation", (HERE / "cli_generation.hirsel").read_bytes()),
        ("generation_platform", (HERE / "generation_platform.hirsel").read_bytes()),
        ("evaluator.test_report", (ROOT / "compiler/hirsel-guest-eval/test_report.hirsel").read_bytes()),
        ("pinned", pinned),
    ]


def metadata(owner):
    names = ", ".join(f'"{name}"' for name, _ in owner)
    ends = ", ".join(map(str, accumulate(len(source) for _, source in owner)))
    return (f"fn unit_names() -> List[String] {{ [{names}] }}\n"
            f"fn unit_ends() -> List[u64] {{ [{ends}] }}\n").encode()


def bind(work, obj, sources, *, publication=False, compiler_id=None):
    first, end, size = struct.unpack_from("<3Q", obj)
    if publication:
        targets = (".Lproof_root", ".Lproof_regular", ".Lproof_dir", ".Lproof_dir")
        objects = ("prepared_entry", "checker-files-x86_64", "checker-stat-x86_64")
    else:
        objects = ("prepared_entry", "prepared-run-x86_64", "checker-stat-x86_64",
                   "dir-view-x86_64", "generation-x86_64", "checker-files-x86_64")
        targets = (".Lseal", ".Lissue", ".Ltest", "prepared_time", ".Loutput",
                   ".Lopen_fixture", ".Ltest_fixture",
                   ".Lcreate", ".Lrestrict", ".Ldescend", ".Lreplace",
                   ".Lgen_image", ".Lgen_named", ".Lgen_slot", ".Lgen_compiler",
                   ".Lgen_home", ".Lgen_open", ".Lgen_dir_meta", ".Lgen_file_meta", ".Lgen_inherit")
        if compiler_id is None or len(compiler_id) != 32:
            raise Refused("invalid launcher compiler identity")
    if not (first and first + 64 * len(targets) == end and end < size < len(obj) - 24):
        raise Refused("invalid launcher slot layout")
    code = obj[24:24 + size]
    if code[first:end] != (b"\x0f\x0b" + b"\xcc" * 62) * len(targets):
        raise Refused("invalid launcher import slot")
    (work / "program").write_bytes(obj)
    lines = [f'.incbin "program",24,{first}']
    for label in targets:
        lines.extend([f"    jmp {label}", "    .fill 59,1,0xcc"])
    lines.extend([f'.incbin "program",{24 + end},{size - end}', '.section .rodata,"a",@progbits',
                  '.Lpool:', f'.incbin "program",{24 + size}'])
    if not publication:
        octets = ", ".join(f"0x{b:02x}" for b in compiler_id)
        lines.extend(['.section .rodata.compiler_identity,"a",@progbits',
                      '.globl generation_compiler_identity',
                      '.hidden generation_compiler_identity',
                      'generation_compiler_identity:', f'    .byte {octets}'])
    (work / "program.s").write_text("\n".join(lines) + "\n")
    for name, data in sources:
        (work / name).write_bytes(data)
    for name in objects:
        flags = ["--defsym", "PUBLICATION=1"] if publication and name == "prepared_entry" else []
        subprocess.run(["as", "--64", *flags, "-o", name + ".o", name + ".s"], cwd=work, check=True)
    subprocess.run(["ld", "-static", "--gc-sections", "-z", "noexecstack", "-o", "cli",
                    *(name + ".o" for name in objects)], cwd=work, check=True)
    return (work / "cli").read_bytes()


def launcher(cache, work):
    compiler = seed.read_sources(ROOT / "compiler")
    driver = work / "driver"
    built = producer.cached_driver(cache, ROOT / "compiler", driver)
    loaded = development.open_development(work)
    if seed.read_sources(ROOT / "compiler") != compiler:
        raise Refused("compiler changed during launcher build")
    cli = cli_args_differential.units(diag_catalogue.explain_data_cached(cache, ROOT))
    tools = cli_dev_loop.toolchain(work, loaded["kit"])
    standard = sha256((tools / "std@1.capture").read_bytes()).hexdigest()
    schemas = sha256((tools / "builtin-schemas.capture").read_bytes()).hexdigest()
    owner = owner_units(compiler[1], built.digest, standard, schemas, cli)
    # The assembly wrappers below implement exactly these three ordered signatures.
    if (sha256(owner[0][1]).hexdigest(), sha256(owner[1][1]).hexdigest(), sha256(owner[2][1]).hexdigest()) != (
        "133e7f1667de641b2faffe6ed4d164b6e2738d2883f420e2a58deed760287896",
        "f44364bab39479c8b0eb9e4c7d669eebbc751de19d7ac03427d8797d971ac441",
        "26544751dcf0968982c5f1e30bdb63680fac0ade341a4095e63f4d1e2ea97eba",
    ):
        raise Refused("private launcher ABI changed")
    raw = b"".join(source for _, source in owner)
    meta = metadata(owner) + constant("source_pin", sha256(raw).hexdigest())
    units = [u for u in compiler[1] if u[0] != "main"]
    units += [("native", HERE / "prepared_link.hirsel"), ("main", meta), ("main", HERE / "prepared_builder.hirsel")]
    spec = ComponentSpec("launcher-builder", tuple(units), deps=(("compiler", built.digest),))

    def build_tool(seed, resolved, tmp):
        dest = tmp / "builder"
        resolved = [*resolved[:-2], ("main", resolved[-1][1] + resolved[-2][1])]
        r = producer.fresh_layout(driver, seed["kit"], resolved, dest, expected_sha256=built.digest)
        if r["rc"]:
            raise Refused(f"private launcher builder refused: {r['stderr']}")
        return dest.read_bytes()

    builder = work / "builder"
    tool = cache.build_component(spec, materialize=builder, builder=build_tool)
    assembly = [(n, HERE / n) for n in ("prepared_entry.s", "prepared-run-x86_64.s", "checker-stat-x86_64.s",
                                        "linux-x86_64.s", "dir-view-x86_64.s",
                                        "generation-x86_64.s", "checker-files-x86_64.s")]
    spec = ComponentSpec("private-launcher", (*owner, *assembly), deps=(("builder", tool.digest),
                         ("linker", sha256(Path(__file__).read_bytes()).hexdigest())))

    def layout(_seed, resolved, tmp):
        if sha256(builder.read_bytes()).hexdigest() != tool.digest:
            raise Refused("private launcher builder changed")
        r = subprocess.run(session.isolated_command(builder), input=raw, env={}, capture_output=True)
        if r.returncode or r.stderr:
            raise Refused(f"private launcher refused ({r.returncode}): {r.stderr[:500]}")
        return bind(tmp, r.stdout, resolved[len(owner):], compiler_id=bytes.fromhex(built.digest))

    result = cache.build_component(spec, builder=layout)
    if compiler != seed.read_sources(ROOT / "compiler") or owner != owner_units(
            compiler[1], built.digest, standard, schemas, cli_args_differential.units(dict(cli)["diag_data"])):
        raise Refused("launcher sources changed during build or reuse")
    atomic_write_bytes(work / "hirsel", result.data, mode=0o500)
    return result, owner
