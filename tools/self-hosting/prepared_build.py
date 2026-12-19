"""Private Linux x86-64 checked launcher build."""

from hashlib import sha256
from itertools import accumulate
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import struct

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
for path in (ROOT, ROOT / "tools/lib", ROOT / "tools/toolchain-dist"):
    if str(path) not in sys.path:
        sys.path.insert(0, str(path))

import cli_args_differential
import cli_dev_loop
import diag_catalogue
import lock_witness
import package_capture
import place_starter
import sdk_protocol_data
import secret_tool
import settings_data
from source_tools import _read_regular_nofollow
import toolchain_programs
from tools.compiler_cycle import dev_control, development, empty_shell, producer, seed, session
from tools.compiler_cycle.build_cache import ComponentSpec
from tools.compiler_cycle.errors import Refused
from tools.lib.atomic import atomic_write_bytes


LIVE_TASKS_V2 = "115a7137803ff3c97a98bc0182653508911d15ceb8acb2754ed2d533e8c54709"


def _load_live_tasks_shell():
    raw_path = os.environ.get("HIRSEL_TARGET_SHELL_X86_64")
    if raw_path is None:
        return None
    if not raw_path:
        raise Refused("HIRSEL_TARGET_SHELL_X86_64 is empty")
    try:
        shell_path = Path(raw_path).resolve(strict=True)
        data = _read_regular_nofollow(shell_path)
    except OSError as error:
        raise Refused(f"cannot read HIRSEL_TARGET_SHELL_X86_64 ({raw_path}): {error}") from None
    import bootstrap_kit
    try:
        names = bootstrap_kit._elf_section(data, b".hirsel_host_names")
        task_abi = bootstrap_kit._elf_section(data, b".hirsel_task_abi")
        if names is None or task_abi is None:
            raise ValueError("missing .hirsel_host_names or .hirsel_task_abi section")
        exports = [n for n in names.split(b"\0") if n]
        if len(exports) != 68:
            raise ValueError(f"expected 68 live task exports, found {len(exports)}")
        abi = sha256(names + b"\0" + task_abi).hexdigest()
        if abi != LIVE_TASKS_V2:
            raise ValueError(f"live task shell ABI digest {abi} != {LIVE_TASKS_V2}")
        bootstrap_kit.check_abi(data, "full", "live tasks target shell")
    except ValueError as error:
        raise Refused(f"invalid HIRSEL_TARGET_SHELL_X86_64: {error}") from None
    return data, sha256(data).hexdigest()


def constant(name, digest):
    literal = "".join(f"\\x{byte:02x}" for byte in bytes.fromhex(digest))
    return f'fn {name}() -> Bytes {{ b"{literal}" }}\n'.encode()


def recheck_pins():
    """The single rechecked claim's pins for `hirsel verify --recheck`, from the claim contract registry."""
    contracts = json.loads((ROOT / "proofs/checked-ir/contracts.json").read_text(encoding="utf-8"))
    rows = [(claim_id, claim, claim["consumers"]["lean4"]) for claim_id, claim in contracts["claims"].items()
            if "checker" in claim.get("consumers", {}).get("lean4", {})]
    if len(rows) != 1:
        raise Refused("contracts.json must pin exactly one rechecked claim")
    claim_id, claim, lean = rows[0]
    predicate, bundle = lean["statement"].split(" ")
    names = [claim_id, claim["name"], lean["theorem"], predicate, bundle, *lean["allowed_axioms"],
             *(subject["selector"] for subject in claim["subjects"])]
    if not all(re.fullmatch(r"[A-Za-z0-9_.]+", name) for name in names):
        raise Refused("contracts.json names a rechecked claim outside [A-Za-z0-9_.]")

    def strings(items):
        return "[" + ", ".join(f'"{item}"' for item in items) + "]"
    base = lean["base"]
    return (f'fn recheck_claim_id() -> String {{ "{claim_id}" }}\n'
            f'fn recheck_claim_name() -> String {{ "{claim["name"]}" }}\n'
            f'fn recheck_claim() -> Claim {{\n    Claim(\n'
            f'        subjects: {strings(subject["selector"] for subject in claim["subjects"])},\n'
            f'        theorem: "{lean["theorem"]}",\n        predicate: "{predicate}",\n        bundle: "{bundle}",\n'
            f'        axioms: {strings(lean["allowed_axioms"])},\n        base_bytes: {int(base["bytes"])},\n'
            f'        base_sha256: checked_base_pin(),\n    )\n}}\n').encode() + constant(
                "checked_base_pin", base["sha256"]) + constant("checker_pin", lean["checker"]["sha256"])


def owner_units(
    compiler, pin, standard, schemas, cli,
    lsp_digest, lsp_std_digest, lsp_hcfg_schemas_digest,
    dev_control_digest, place_starter_digest, secret_tool_digest,
    empty_shell_digest, empty_shell_descriptor,
    launcher_shell_digest="",
    tasks_shell_digest="",
):
    pins = (constant("compiler_pin", pin) + constant("standard_pin", standard)
            + constant("shell_pin", development.SHELL) + constant("descriptor_pin", development.DESCRIPTOR)
            + constant("empty_shell_pin", empty_shell_digest)
            + constant("empty_shell_descriptor_pin", empty_shell_descriptor)
            + constant("launcher_shell_pin", launcher_shell_digest)
            + constant("tasks_shell_pin", tasks_shell_digest)
            + constant("lsp_pin", lsp_digest) + constant("lsp_std_pin", lsp_std_digest)
            + constant("lsp_hcfg_schemas_pin", lsp_hcfg_schemas_digest)
            + constant("dev_control_pin", dev_control_digest)
            + constant("place_starter_pin", place_starter_digest)
            + constant("secret_tool_pin", secret_tool_digest))
    config_pins = constant("standard_pin", standard) + constant("schemas_pin", schemas)
    startup_std = [("std." + name, (ROOT / "core/std" / f"{name}.hirsel").read_bytes())
                   for name in ("hex", "map", "order")]
    zstd_std = [
        ("std.crc32", (ROOT / "core/std/crc32.hirsel").read_bytes()),
        ("std.flate", (ROOT / "core/std/flate.hirsel").read_bytes()),
        ("std.flate", (ROOT / "core/std/flate-fast.hirsel").read_bytes()),
        *[("std.zstd", (ROOT / "core/std" / f"{name}.hirsel").read_bytes())
          for name in ("zstd", "zstd-frame", "zstd-header", "zstd-tables", "zstd-encoder")],
        *[("std.zstd_encode", (ROOT / "core/std" / f"{name}.hirsel").read_bytes())
          for name in ("zstd_encode", "zstd_encode-literals", "zstd_encode-parse")],
    ]
    pkg_archive_units = [("pkg_archive", (HERE / f"prepared_pkg_{name}.hirsel").read_bytes())
                         for name in ("codec", "archive", "lock", "vendor", "assets", "publish", "pack", "bridge",
                                      "cache", "discovery", "registry_admin")]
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
        ("check", (HERE / "prepared_audit_check.hirsel").read_bytes()),
        ("check", (HERE / "prepared_fix_check.hirsel").read_bytes()),
        *(u for u in compiler if u[0] != "main"),
        *(("driver_call", data) for name, data in compiler if name == "main"),
        ("driver_call", (HERE / "prepared_call.hirsel").read_bytes()),
        ("driver_call", (HERE / "prepared_eval_engine.hirsel").read_bytes()),
        ("driver_call", (HERE / "prepared_app_eval.hirsel").read_bytes()),
        ("driver_call", pins),
        *(u for u in cli if u not in compiler),
        ("source.hcfg", (HERE / "config-export/root.hirsel").read_bytes()),
        ("evaluator.validate", (HERE / "config-export/structure.hirsel").read_bytes()),
        ("evaluator.project", (HERE / "config-export/project.hirsel").read_bytes()),
        *data_schema_units,
        ("config_export_cli", (HERE / "prepared_config_export.hirsel").read_bytes()),
        ("config_export_cli", config_pins),
        *zstd_std,
        *pkg_archive_units,
        ("secret_x25519", (HERE / "secret_x25519.hirsel").read_bytes()),
        ("secret_runner", (HERE / "prepared_secret_runner.hirsel").read_bytes()),
        ("recheck", (HERE / "prepared_recheck.hirsel").read_bytes()),
        ("recheck", (HERE / "prepared_recheck_cli.hirsel").read_bytes()),
        ("recheck", recheck_pins()),
        ("driver", (ROOT / "compiler/hirsel-cli-args/driver.hirsel").read_bytes()),
        *startup_std,
        ("generation", (HERE / "cli_generation.hirsel").read_bytes()),
        ("generation_platform", (HERE / "generation_platform.hirsel").read_bytes()),
        ("evaluator.test_report", (ROOT / "compiler/hirsel-guest-eval/test_report.hirsel").read_bytes()),
        ("evaluator.show_settings", (ROOT / "compiler/hirsel-guest-eval/show_settings.hirsel").read_bytes()),
        ("evaluator.remote_build_plan", (ROOT / "compiler/hirsel-guest-eval/remote_build_plan.hirsel").read_bytes()),
        ("evaluator.remote_test_client_plan", (ROOT / "compiler/hirsel-guest-eval/remote_test_client_plan.hirsel").read_bytes()),
        ("evaluator.request_fix", (ROOT / "compiler/hirsel-guest-eval/request_fix.hirsel").read_bytes()),
        ("show_settings_cli", (HERE / "prepared_show_settings.hirsel").read_bytes()),
        ("compiler_flags_cli", (HERE / "prepared_compiler_flags.hirsel").read_bytes()),
        ("app_cli", (HERE / "prepared_app_plan.hirsel").read_bytes()),
        ("app_cli", (HERE / "prepared_app_cli.hirsel").read_bytes()),
        ("app_cli", (HERE / "prepared_app_dist_codec.hirsel").read_bytes()),
        ("app_cli", (HERE / "prepared_app_dist.hirsel").read_bytes()),
        ("app_cli", constant("standard_pin", standard)),
        ("serve_cli", (HERE / "prepared_serve.hirsel").read_bytes()),
        ("watch_cli", (HERE / "prepared_watch.hirsel").read_bytes()),
        ("eval_cli", (HERE / "prepared_eval.hirsel").read_bytes()),
        ("audit_cli", (HERE / "prepared_audit_model.hirsel").read_bytes()),
        ("audit_cli", (HERE / "prepared_audit.hirsel").read_bytes()),
        ("dep_edit_cli", (HERE / "prepared_dep_edit_hcfg.hirsel").read_bytes()),
        ("dep_edit_cli", (HERE / "prepared_dep_edit.hirsel").read_bytes()),
        ("dep_edit_cli", (HERE / "prepared_pkg_ops.hirsel").read_bytes()),
        ("dep_edit_cli", (HERE / "prepared_fix.hirsel").read_bytes()),
        ("sdk_protocol_data", sdk_protocol_data.unit_bytes(ROOT)),
        ("sdk_cli", (HERE / "prepared_sdk.hirsel").read_bytes()),
        ("builtin_rules_cli", (HERE / "config-export/identity.hirsel").read_bytes()),
        ("builtin_rules_cli", (HERE / "prepared_builtin_rules.hirsel").read_bytes()),
        ("builtin_rules_cli", config_pins),
        ("build_describe_cli", (HERE / "prepared_build_describe.hirsel").read_bytes()),
        ("evaluator.dev_session_plan", (ROOT / "compiler/hirsel-guest-eval/dev_session_plan.hirsel").read_bytes()),
        ("evaluator.dev_classes", (ROOT / "compiler/hirsel-guest-eval/dev_classes.hirsel").read_bytes()),
        ("dev_cli", (HERE / "prepared_ed25519.hirsel").read_bytes()),
        ("dev_cli", (HERE / "prepared_dev_token.hirsel").read_bytes()),
        ("dev_cli", (HERE / "prepared_launcher_run.hirsel").read_bytes()),
        ("dev_cli", (HERE / "prepared_dev.hirsel").read_bytes()),
        ("evaluator.mcp_schema", (ROOT / "compiler/hirsel-guest-eval/mcp_schema.hirsel").read_bytes()),
        ("mcp_cli", (HERE / "prepared_mcp.hirsel").read_bytes()),
        ("std.check", (ROOT / "core/std/check.hirsel").read_bytes()),
        ("pack", (ROOT / "tools/compiler_cycle/hirsel-build-cache/pack.hirsel").read_bytes()),
        ("cache_auth", (ROOT / "tools/compiler_cycle/hirsel-build-cache/auth.hirsel").read_bytes()),
        ("checker_scope", (ROOT / "tools/compiler_cycle/hirsel-build-cache/checker_scope.hirsel").read_bytes()),
        ("root_state", (ROOT / "tools/compiler_cycle/hirsel-build-cache/root_state.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_build_cache.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_launcher_bind.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_self_host_gen.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_self_host_helpers.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_self_host_stage.hirsel").read_bytes()),
        ("self_host", (HERE / "prepared_self_host.hirsel").read_bytes()),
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
                   ".Lopen_installed_file", ".Linstalled_dir_path", ".Lissue_installed", ".Lissue_libexec",
                   "prepared_parallelism", "prepared_poll_ready",
                   ".Lopen_readonly_dir", ".Lstat_dir", ".Lopen_default_store",
                   ".Lissue_piped", ".Lwrite_staged",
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


def build_launcher_shell(work, sources):
    work.mkdir(mode=0o700, parents=True, exist_ok=True)
    objects = ("prepared_entry", "prepared-run-x86_64", "checker-stat-x86_64",
               "dir-view-x86_64", "generation-x86_64", "checker-files-x86_64")
    for name, path in sources:
        (work / name).write_bytes(path.read_bytes())
    for name in objects:
        flags = ["--defsym", "LAUNCHER_SHELL=1"] if name == "prepared_entry" else []
        subprocess.run(["as", "--64", *flags, "-o", name + ".o", name + ".s"], cwd=work, check=True)
    subprocess.run(["ld", "-static", "--gc-sections", "-u", "hirsel_launcher_abi", "-z", "noexecstack",
                    "-o", "launcher-shell", *(name + ".o" for name in objects)], cwd=work, check=True)
    return (work / "launcher-shell").read_bytes()


def _build_lsp(cache, driver, driver_digest, kit, std_kit, diag_data):
    generated = {
        "hirsel-cli-args/diag_data.hirsel": diag_data,
        "hirsel-lsp/rule_links.hirsel": diag_catalogue.rule_links_unit(diag_data),
        "hirsel-cli-args/lock_witness_data.hirsel": lock_witness.unit_bytes(ROOT),
        "hirsel-cli-args/settings_data.hirsel": settings_data.unit_bytes(ROOT),
    }
    files = package_capture.compiler_member(session.isolated_command(driver), ROOT / "compiler", "hirsel-lsp", generated)
    std_kit_sha = sha256(std_kit).hexdigest()
    shell, descriptor = kit
    spec = ComponentSpec(
        "hirsel-lsp",
        tuple((path, data) for path, data in files.items()),
        deps=(
            ("driver", driver_digest),
            ("shell", development.SHELL),
            ("descriptor", development.DESCRIPTOR),
            ("std", std_kit_sha),
        ),
    )

    def build_image(_seed, resolved, _tmp):
        raw_capture = package_capture.capture(dict(resolved))
        cap_sha = sha256(raw_capture).hexdigest()
        args = [
            *session.isolated_command(driver),
            "standalone", "--package", "hirsel-lsp", cap_sha,
            "--std", str(len(std_kit)), std_kit_sha,
            "--shell", str(len(shell)), "--descriptor", descriptor,
        ]
        proc = subprocess.run(args, input=shell + std_kit + raw_capture, capture_output=True)
        if proc.returncode or proc.stderr or not proc.stdout.startswith(b"\x7fELF"):
            raise Refused(f"hirsel-lsp build refused ({proc.returncode}): {proc.stderr[:500]!r}")
        return proc.stdout

    return cache.build_component(spec, builder=build_image)


def _stage_installed_dir(lsp_dir, name, entries):
    capture = toolchain_programs._frame_capture(entries)
    digest = sha256(capture).hexdigest()
    bundle_dir = lsp_dir / name
    bundle_dir.mkdir(mode=0o700)
    atomic_write_bytes(bundle_dir / f"{name}.capture", capture, mode=0o400)
    atomic_write_bytes(bundle_dir / f"{name}.sha256", (digest + "\n").encode("ascii"), mode=0o400)
    src_dir = bundle_dir / "src"
    src_dir.mkdir(mode=0o700)
    reread = []
    for rel, data in entries:
        target = src_dir / rel
        target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
        atomic_write_bytes(target, data, mode=0o400)
        reread.append((rel, _read_regular_nofollow(target)))
    if sha256(toolchain_programs._frame_capture(reread)).hexdigest() != digest:
        raise Refused(f"staged lsp {name}/src does not match pinned capture")
    return digest


def _stage_lsp_assembly(tools, lsp_bytes, binding):
    std_lib = package_capture.standard_library(ROOT / "core/std", binding, sha256(binding.read_bytes()).hexdigest())
    hcfg_schemas = [(part, _read_regular_nofollow(ROOT / rel)) for part, rel in toolchain_programs.HCFG_SCHEMA_FILES]
    lsp_dir = tools / "lsp"
    lsp_dir.mkdir(mode=0o700)
    atomic_write_bytes(lsp_dir / "hirsel-lsp", lsp_bytes, mode=0o500)
    std_digest = _stage_installed_dir(lsp_dir, "std@1", list(std_lib.items()))
    schemas_digest = _stage_installed_dir(lsp_dir, "hcfg_schemas@1", hcfg_schemas)
    return std_digest, schemas_digest


def launcher(cache, work):
    compiler = seed.read_sources(ROOT / "compiler")
    driver = work / "driver"
    built = producer.cached_driver(cache, ROOT / "compiler", driver)
    loaded = development.open_development(work)
    if seed.read_sources(ROOT / "compiler") != compiler:
        raise Refused("compiler changed during launcher build")
    diag_data = diag_catalogue.explain_data_cached(cache, ROOT)
    cli = cli_args_differential.units(diag_data)
    tools = cli_dev_loop.toolchain(work, loaded["kit"])
    empty_info = empty_shell.ensure_empty_shell()
    empty_shell_bytes = empty_info["shell"].read_bytes()
    empty_shell_digest = empty_info["receipt"]["image_sha256"]
    empty_shell_descriptor = empty_info["receipt"]["descriptor_digest"]
    if sha256(empty_shell_bytes).hexdigest() != empty_shell_digest:
        raise Refused("empty-shell changed after verification")
    atomic_write_bytes(tools / "empty-shell", empty_shell_bytes, mode=0o400)
    atomic_write_bytes(tools / "empty-shell.descriptor", empty_shell_descriptor.encode("ascii"), mode=0o400)
    live_tasks = _load_live_tasks_shell()
    tasks_shell_digest = ""
    if live_tasks is not None:
        atomic_write_bytes(tools / "tasks-shell", live_tasks[0], mode=0o400)
        tasks_shell_digest = live_tasks[1]
    std_kit = (tools / "std@1.capture").read_bytes()
    standard = sha256(std_kit).hexdigest()
    schemas = sha256((tools / "builtin-schemas.capture").read_bytes()).hexdigest()
    lsp_built = _build_lsp(cache, driver, built.digest, loaded["kit"], std_kit, diag_data)
    lsp_std_digest, lsp_hcfg_schemas_digest = _stage_lsp_assembly(tools, lsp_built.data, work / "export/binding.json")
    dev_ctrl = dev_control.build(ROOT, cache=cache, driver=driver, driver_digest=built.digest)
    starter = place_starter.build(cache, work / "place-build", driver=driver)
    sec_tool = secret_tool.build(cache, work / "secret-build", driver=driver)
    libexec_dir = tools / "libexec/hirsel"
    libexec_dir.mkdir(mode=0o700, parents=True, exist_ok=True)
    atomic_write_bytes(libexec_dir / "dev-control", dev_ctrl.data, mode=0o500)
    atomic_write_bytes(libexec_dir / "place-starter", starter.data, mode=0o500)
    atomic_write_bytes(libexec_dir / "secret-tool", sec_tool.data, mode=0o500)
    assembly = [(n, HERE / n) for n in ("prepared_entry.s", "prepared-run-x86_64.s", "libexec-helper-x86_64.s",
                                        "checker-stat-x86_64.s", "linux-x86_64.s", "dir-view-x86_64.s",
                                        "generation-x86_64.s", "checker-files-x86_64.s")]
    launcher_shell_bytes = build_launcher_shell(work / "launcher-shell-build", assembly)
    launcher_shell_digest = sha256(launcher_shell_bytes).hexdigest()
    atomic_write_bytes(tools / "launcher-shell", launcher_shell_bytes, mode=0o400)
    owner = owner_units(
        compiler[1], built.digest, standard, schemas, cli,
        lsp_built.digest, lsp_std_digest, lsp_hcfg_schemas_digest,
        dev_ctrl.digest, starter.digest, sec_tool.digest,
        empty_shell_digest, empty_shell_descriptor, launcher_shell_digest, tasks_shell_digest,
    )
    # The assembly wrappers below implement exactly these three ordered signatures.
    if (sha256(owner[0][1]).hexdigest(), sha256(owner[1][1]).hexdigest(), sha256(owner[2][1]).hexdigest()) != (
        "bad713e6673f1fb1f91b74662be5b2bcc0e074c4722ef988547c878d9e31ac4d",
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
            compiler[1], built.digest, standard, schemas, cli_args_differential.units(dict(cli)["diag_data"]),
            lsp_built.digest, lsp_std_digest, lsp_hcfg_schemas_digest,
            dev_ctrl.digest, starter.digest, sec_tool.digest,
            empty_shell_digest, empty_shell_descriptor, launcher_shell_digest, tasks_shell_digest):
        raise Refused("launcher sources changed during build or reuse")
    atomic_write_bytes(work / "hirsel", result.data, mode=0o500)
    return result, owner
