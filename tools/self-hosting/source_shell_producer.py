"""Build compiler/hirsel-compiler and the guest worker programs for source-shell, and check std.data decoding."""

import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from tools.compiler_cycle import development, session
from tools.compiler_cycle.cache import NativeBuildCache
from tools.compiler_cycle.seed import hcfg_list
from package_capture import capture, std_kit
from registered_shell import expect

COMPILER_ROOT_LIMIT = 320 << 20
COMPILER_IMAGE_LIMIT = 20 << 20
_LOCK_ROW = re.compile(
    r'        \("([^"]+)", LockRow\(\n'
    r'            kind: Member\(\n'
    r'                version: "[^"]+",\n'
    r'                dir: "([^"]+)",\n'
    r'            \),\n'
    r'            edges: \[([^\]]*)\],\n'
    r'        \)\),\n',
)


def _capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


def _compiler_lock_subset(workspace):
    lock_text = (workspace / "hirsel.lock").read_text(encoding="utf-8")
    rows = {}
    order = []
    target_id = None
    for match in _LOCK_ROW.finditer(lock_text):
        pkg_id, member_dir, raw_edges = match.groups()
        edges = re.findall(r'"([^"]+)"', raw_edges)
        rows[pkg_id] = (member_dir, edges, match.group(0))
        order.append(pkg_id)
        if member_dir == "hirsel-compiler":
            target_id = pkg_id
    if target_id is None:
        raise SystemExit("compiler/hirsel.lock missing member hirsel-compiler")
    needed = set()
    stack = [target_id]
    while stack:
        pkg_id = stack.pop()
        if pkg_id in needed:
            continue
        if pkg_id not in rows:
            raise SystemExit(f"compiler/hirsel.lock missing workspace member dependency {pkg_id}")
        needed.add(pkg_id)
        stack.extend(rows[pkg_id][1])
    selected = [pkg_id for pkg_id in order if pkg_id in needed]
    member_dirs = [rows[pkg_id][0] for pkg_id in selected]
    ws_hcfg = f'pkg_v1.Workspace(members: [{", ".join(json.dumps(d) for d in member_dirs)}])\n'.encode()
    ws_lock = (
        "// hirsel.lock: written by hirsel; do not edit.\n"
        "pkg_v1.Lock(\n"
        "    packages: [\n"
        + "".join(rows[pkg_id][2] for pkg_id in selected)
        + "    ],\n"
        ")\n"
    ).encode()
    return ws_hcfg, ws_lock


def build_compiler(work, *, root_limit=COMPILER_ROOT_LIMIT):
    """Build compiler/hirsel-compiler with the verified Hirsel development producer."""
    workspace = Path("compiler").resolve()
    dev_work = work / "dev-producer"
    dev_work.mkdir()
    dev_driver = dev_work / "dev-driver"
    with NativeBuildCache.open() as cache:
        session.cached_driver(cache, workspace, dev_driver)
    loaded = development.open_development(dev_work)
    shell, descriptor = loaded["kit"]

    ws_hcfg, ws_lock = _compiler_lock_subset(workspace)
    files = {"hirsel.hcfg": ws_hcfg}

    def plan_round():
        raw = _capture(files)
        result = subprocess.run(
            [*session.isolated_command(dev_driver), "capture-paths", "--package", "hirsel-compiler",
             hashlib.sha256(raw).hexdigest()],
            input=raw, capture_output=True, env={},
        )
        if result.returncode or result.stderr:
            raise SystemExit(f"capture-paths failed ({result.returncode}): {result.stderr.decode(errors='replace')}")
        lines = result.stdout.decode().splitlines()
        if not lines:
            raise SystemExit("empty capture-paths reply for hirsel-compiler")
        return lines[0], lines[1:]

    head, paths = plan_round()
    if head != "manifests":
        raise SystemExit(f"unexpected manifest capture plan: {head!r}")
    for rel in paths:
        files[rel] = ws_lock if rel == "hirsel.lock" else (workspace / rel).read_bytes()
    head, paths = plan_round()
    if head != "sources":
        raise SystemExit(f"unexpected source capture plan: {head!r}")
    for rel in paths:
        files[rel] = (workspace / rel).read_bytes()

    manifest = files["hirsel-compiler/hirsel.hcfg"]
    if b"build:" in manifest or b"\n    program:" not in manifest:
        raise SystemExit("unexpected compiler/hirsel-compiler/hirsel.hcfg layout for root_limit binding")
    files["hirsel-compiler/hirsel.hcfg"] = manifest.replace(
        b"\n    program:",
        f"\n    build: Some(Build(root_limit: Some({root_limit}))),\n    program:".encode(),
        1,
    )
    raw = _capture(files)
    result = subprocess.run(
        [*session.isolated_command(dev_driver), "standalone", "--package", "hirsel-compiler",
         hashlib.sha256(raw).hexdigest(), "--shell", str(len(shell)), "--descriptor", descriptor],
        input=shell + raw, capture_output=True, env={},
    )
    if result.returncode or result.stderr or not result.stdout:
        raise SystemExit(f"Hirsel compiler build failed ({result.returncode}): {result.stderr.decode(errors='replace')}")
    if not result.stdout.startswith(b"\x7fELF") or len(result.stdout) > COMPILER_IMAGE_LIMIT:
        raise SystemExit(
            f"Hirsel compiler image invalid or exceeds {COMPILER_IMAGE_LIMIT}-byte budget ({len(result.stdout)})"
        )
    compiler = work / "compiler"
    partial = work / "compiler.partial"
    fd = os.open(partial, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o500)
    with os.fdopen(fd, "wb") as out:
        out.write(result.stdout)
    os.rename(partial, compiler)
    development.check_image(loaded["kit"], compiler, "source-shell compiler")
    return compiler


COMPILER_WORKERS = {
    "archive_object": "compiler",
    "diagnostic": "compiler",
    "foreign_late_load": "code-admission",
    "test_selection": "compiler",
}

WORKER_GROUPS = {
    "workers": (
        "app_image", "archive_object", "aws_endpoint", "compute_frame", "compute_map", "eval_replay",
        "fleet_settings", "internal_route", "launch_config", "module_plan", "net_allowances",
        "place_url", "release_partition", "resident_route", "sim_flags",
        "std_record_select", "std_side_select", "submission",
    ),
    "reports": (
        "compute_descriptor", "release_manifest", "package_report",
        "doc_examples", "docs_library", "git_source", "diagnostic", "suggestions",
        "foreign_header", "lean_bindings", "lsp_format", "sizing_evidence",
    ),
    "requests": (
        "dev_history_desk", "remote_build_plan", "package_consent",
        "dev_history_image", "environment_plan", "package_add_options", "elf_strip",
    ),
    "audits": ("lean_audit", "test_report", "lean_syntax", "request_envelope", "eval_desk_package"),
    "plans": ("dev_session_plan", "graph_delta", "rebind_plan", "dev_classes"),
    "documents": ("ci_oidc", "mcp_schema", "show_settings"),
    "runtime": (
        "compute_operations", "compute_signature", "foreign_imports", "foreign_late_load",
        "sim_boundary", "source_tree", "std_partition",
    ),
    "testing": (
        "remote_test_client_plan", "remote_test_snapshot_plan", "remote_test_worker_plan",
        "request_fix", "tape_report", "test_selection", "test_session_row",
    ),
    "planning": (
        "cache_cli", "compiler_flags_plan", "compute_parity_plan", "fleet_cli",
        "recipe_grants", "request_output_plan",
    ),
    "lean_emit": ("lean_expr_emit", "lean_extract", "lean_stmt_emit"),
    "preview": ("interface_view", "tape_verdict", "operator_preview", "saved_plan"),
    "dns": ("dns_providers", "dns_grant"),
    "operator": ("edge_policy", "operator_wire"),
    "front": ("dev_front",),
}


def std_closure(root, seeds):
    """Every std unit the seed modules reach through qualified uses, as `std.<module> <file>` rows."""
    std = root / "core/std"
    modules = {}
    for file, module in re.findall(r'\("([^"]+)\.hirsel", "([\w.]+)"\)', hcfg_list((std / "hirsel.hcfg").read_text(), "sources")):
        modules.setdefault(module, []).append(file)
    use = re.compile(r"(?<![\w.])(?:std\.)?([a-z_]\w*(?:\.[a-z_]\w*)?)\.[A-Za-z_]")
    reached, todo = set(), [seed for seed in seeds if seed in modules]
    while todo:
        module = todo.pop()
        if module in reached:
            continue
        reached.add(module)
        for file in modules[module]:
            for name in use.findall((std / f"{file}.hirsel").read_text()):
                todo.extend(n for n in (name, name.split(".")[0]) if n in modules and n not in reached)
    return [f"std.{module} {file}" for module in sorted(reached) for file in modules[module]]


def worker_units(work, root, check_inventory):
    shell = (root / "tools/self-hosting/worker-shell/main.hirsel").read_text()
    arm = re.compile(r'^        "(\w+)" => eval\.\1\.worker\(frame\),$', re.M)
    arms = arm.findall(shell)
    package = root / "compiler/hirsel-guest-eval"
    manifest = (package / "hirsel.hcfg").read_text()
    sources = re.findall(r'\("([^"]+)\.hirsel", "(\w+)"\)', hcfg_list(manifest, "sources"))
    declared = {module for file, module in sources
                if re.search(r"^pub fn worker\(", (package / f"{file}.hirsel").read_text(), re.M)}
    declared.update(COMPILER_WORKERS)
    check_inventory(declared, arms)
    groups = {group: set(members) for group, members in WORKER_GROUPS.items()}
    (work / "worker-groups").write_text("\n".join(groups) + "\ngraph\n")
    floats = ["std.float float", "std.float float-ieee", "std.float float-math"]
    graph = ["core.sha3 sha3", "std.sha256 sha256", *floats]
    lock = ["std.data data", "std.net net", "std.int int", "std.lock lock-schema"]
    hmac = ["std.sha1 sha1", "std.sha512 sha512", "std.sha384 sha384", "std.hmac hmac"]
    strings = ["std.int int", "std.list list", "std.char char", "std.string string-find",
               "std.string string-unicode", "std.string string"]
    graph.extend(f"eval.{module} guest-eval/{file}" for file, module in sources if module not in declared)
    (work / "graph.units").write_text("\n".join(graph) + "\n")
    # The graph entry needs no registry, verifier or worker dispatch.
    entry = shell[shell.index("pub fn main("):]
    entry = entry[:entry.index("    let response =")] + "    let response = graph(frame)\n" + entry[entry.index("    stdout.write_bytes"):]
    graph_shell = shell[:shell.index("fn evaluate(")] + shell[shell.index("fn admit("):shell.index("fn region_exit(")]
    (work / "graph.hirsel").write_text(graph_shell + entry)
    shell = shell[:shell.index("fn admit(")] + shell[shell.index("fn region_exit("):]
    shell = shell.replace('        "graph" => graph(frame),', "")
    for group, members in groups.items():
        selected = members | {"meter", "exec", "guest", "ml_verify"}
        units = ["core.sha3 sha3"]
        if group == "documents":
            units.extend([*floats, "std.base64 base64-decode", "std.hex hex"])
        if group in ("requests", "preview", "dns"):
            units.extend(floats)
        if "dev_classes" in members or group in ("reports", "requests"):
            units.append("std.sha256 sha256")
        if group in ("reports", "requests", "audits", "plans", "documents", "testing", "preview", "dns"):
            units.append("std.cursor cursor")
        units.extend(f"eval.{n} {p}/{n}" for n, p in COMPILER_WORKERS.items() if n in members)
        if members & {"diagnostic", "release_manifest", "test_report"}:
            units.extend(f"unicode_text.unicode unicode-text/{f}" for f in ("grapheme", "width", "grapheme_tables"))
        if "release_manifest" in members:
            units.extend(lock); selected |= {"hook_ops", "hook_kernel", "hook_blake", "hook_block", "validate", "plan", "decode"}
        if "dns_providers" in members:
            # DNS diagnostics use char.category and string.trim. Check all
            # three string units together with their list and int dependencies.
            units.extend(["std.sha256 sha256", *hmac, "std.net net", *strings])
        if group == "operator":
            units.extend([*strings, "std.utf8 utf8", "std.crc64avro crc64avro", "std.key_sink key_sink",
                          "std.codec codec-evolve", "std.codec codec-key", "std.codec codec-schema", "std.codec codec",
                          "std.codec_mismatch codec_mismatch", "std.codec_sink codec_sink",
                          "std.codec_storage codec_storage"])
        if group == "front":
            # std.http's body decoder reaches the whole server, whose ingress reads core.target.
            front = (package / "dev_front.hirsel").read_text()
            units.extend(["core.target target", *std_closure(root, re.findall(r"\bstd\.(\w+)\.", front))])
        if "docs_library" in members:
            units.extend(unit for unit in floats if unit not in units)
        if group in ("testing", "preview"):
            # These workers call std list and string functions the fixed rows above omit.
            used = "".join((package / f"{name}.hirsel").read_text() for name in members if (package / f"{name}.hirsel").exists())
            seeds = re.findall(r"(?<![\w.])(?:std\.)?([a-z_]\w*)\.[a-z_]", used)
            units.extend(unit for unit in std_closure(root, seeds) if unit not in units)
        units.extend(f"eval.{module} guest-eval/{file}" for file, module in sources if module in selected)
        (work / f"{group}.units").write_text("\n".join(units) + "\n")
        main = arm.sub(lambda match: match[0] if match[1] in members else "", shell)
        if group != "documents":
            main = main[:main.index("fn region_exit(")] + main[main.index("fn dispatch("):]
            main = main.replace('        "regions" => regions(frame),', "")
        (work / f"{group}.hirsel").write_text(main)
    return {name: group for group, members in groups.items() for name in members}


def worker_reference(driver, work):
    root = work / "workers"
    wrapper = root / "worker-shell"
    wrapper.mkdir(parents=True)
    (root / "hirsel.hcfg").write_text(
        'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-unicode-text", "hirsel-registry-check", '
        '"hirsel-guest-eval", "worker-shell"])\n')
    for package in ("hirsel-source", "hirsel-unicode-text", "hirsel-registry-check", "hirsel-guest-eval"):
        shutil.copytree(Path("compiler") / package, root / package, copy_function=shutil.copyfile)
    guest = root / "hirsel-guest-eval"
    for n, p in COMPILER_WORKERS.items():
        shutil.copyfile(f"compiler/hirsel-{p}/{n}.hirsel", guest / f"{n}.hirsel")
    add = "".join(f'\n        ("{n}.hirsel", "{n}"),' for n in COMPILER_WORKERS)
    (guest / "hirsel.hcfg").write_text((guest / "hirsel.hcfg").read_text().replace("sources: [", "sources: [" + add, 1))
    source = Path("tools/self-hosting/worker-shell")
    shutil.copyfile(source / "package.hcfg", wrapper / "hirsel.hcfg")
    shutil.copyfile(source / "main.hirsel", wrapper / "main.hirsel")
    subprocess.run([driver, "build", wrapper, "-o", work / "reference-workers"],
                   env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)


def check_data_decode(compiler, kit, work):
    """Decode one document through std@1's data decoder into a native value."""
    member = b"""type Site { name: String, port: i32, tags: List[u8], vars: Map[String, u64], up: Option[bool] }
fn limits() -> std.data.Limits {
    std.data.Limits(input_bytes: 4096, depth: 16, nodes: 256, collection: 64, decoded_bytes: 65536,
        comparison_bytes: 4096, diagnostics: 8, validation_steps: 4096, validation_bytes: 65536)
}
pub fn main() -> Result[(), Exit] {
    let w: std.data.Witness[Site] = std.data.witness("app")
    let doc = b"app.Site(name: \\"ab\\", port: -2, tags: [7, 9], vars: [(\\"a\\", 3), (\\"exactly8\\", 5), (\\"longer key\\", 8)], up: Some(true))"
    let Ok(s) = std.data.decode(w, doc, limits()) else { fail("rejected") }
    assert(s.name == "ab" && s.port == -2 && s.tags == [7u8, 9] && s.up == Some(true) && map.len(s.vars) == 3)
    assert(map.get(s.vars, "a") == Some(3) && map.get(s.vars, "exactly8") == Some(5))
    assert(map.get(s.vars, "longer key") == Some(8) && map.get(s.vars, "absent") == None)
    let Error(_) = std.data.decode(w, b"app.Site(name: 1)", limits()) else { fail("accepted") }
    Error(Exit(status: 42))
}
"""
    files = {
        "hirsel.hcfg": b'pkg_v1.Workspace(members: ["demo"])\n',
        "hirsel.lock": b"""// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("local/demo@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "demo",
            ),
            edges: ["std@1"],
        )),
        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
    ],
)
""",
        "demo/hirsel.hcfg": b"""pkg_v1.Package(
    name: "local/demo",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [("main.hirsel", "main")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    program: Some(Program(module: Some("main"), grants: Some([]))),
)
""",
        "demo/main.hirsel": member,
    }
    shell, descriptor = kit
    std, raw = std_kit(Path.cwd()), capture(files)
    result = subprocess.run(
        [compiler, "standalone", "--package", "demo", hashlib.sha256(raw).hexdigest(),
         "--std", str(len(std)), hashlib.sha256(std).hexdigest(), "--shell", str(len(shell)), "--descriptor", descriptor],
        input=shell + std + raw, capture_output=True)
    if result.returncode or result.stderr or not result.stdout:
        raise SystemExit(f"std.data.decode layout failed: {result.returncode} {result.stderr!r}")
    image = work / "data-decode"
    image.write_bytes(result.stdout)
    image.chmod(0o700)
    expect(subprocess.run([image], capture_output=True), 42, b"")
