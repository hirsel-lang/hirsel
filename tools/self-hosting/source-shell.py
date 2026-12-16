#!/usr/bin/env python3
"""Build the Hirsel compiler once and exercise registered Direct entries."""
import base64
import hashlib
import json
import os
import re
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

sys.path.insert(0, str(Path("tools/self-hosting").resolve()))
import bootstrap


def worker_units(work):
    shell = Path("tools/self-hosting/worker-shell/main.hirsel").read_text()
    arm = re.compile(r'^        "(\w+)" => eval\.\1\.worker\(frame\),$', re.M)
    workers = set(arm.findall(shell))
    manifest = Path("compiler/hirsel-guest-eval/hirsel.hcfg").read_text()
    sources = re.findall(r'\("([^"]+)\.hirsel", "(\w+)"\)', bootstrap._list(manifest, "sources"))
    root = Path("compiler/hirsel-guest-eval")
    declared = {module for file, module in sources
                if re.search(r"^pub fn worker\(", (root / f"{file}.hirsel").read_text(), re.M)}
    if declared != workers:
        raise SystemExit(f"unexpected worker inventory: {declared ^ workers}")
    # Keep each published program inside the same 4 MiB output budget.
    # Split only the wrapper dispatch. Compile each selected source verbatim.
    reports = {"compute_descriptor", "release_manifest", "package_report", "interface_view",
               "doc_examples", "docs_library", "git_source", "diagnostic", "suggestions",
               "foreign_header", "lean_bindings", "lsp_format", "sizing_evidence"}
    if not reports < workers:
        raise SystemExit(f"unexpected report workers: {reports - workers}")
    audits = {"lean_audit", "test_report", "lean_syntax", "request_envelope", "eval_desk_package"}
    plans = {"dev_session_plan", "graph_delta", "rebind_plan", "dev_classes"}
    documents = {"ci_oidc", "mcp_schema", "show_settings"}
    requests = {"dev_history_desk", "remote_build_plan", "package_consent",
                "dev_history_image", "environment_plan", "package_add_options", "elf_strip"}
    groups = {"workers": workers - reports - audits - plans - documents - requests,
              "reports": reports, "requests": requests,
              "audits": audits, "plans": plans, "documents": documents}
    (work / "worker-groups").write_text("\n".join(groups) + "\ngraph\n")
    floats = ["std.float float", "std.float float-ieee", "std.float float-math"]
    graph = ["core.sha3 sha3", "std.sha256 sha256", *floats]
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
            units.extend([*floats, "std.base64 base64-decode"])
        if "dev_classes" in members or group == "requests":
            units.append("std.sha256 sha256")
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
        'pkg_v1.Workspace(members: ["hirsel-source", "hirsel-registry-check", "hirsel-guest-eval", "worker-shell"])\n')
    for package in ("hirsel-source", "hirsel-registry-check", "hirsel-guest-eval"):
        shutil.copytree(Path("compiler") / package, root / package)
    source = Path("tools/self-hosting/worker-shell")
    shutil.copyfile(source / "package.hcfg", wrapper / "hirsel.hcfg")
    shutil.copyfile(source / "main.hirsel", wrapper / "main.hirsel")
    subprocess.run([driver, "build", wrapper, "-o", work / "reference-workers"],
                   env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)


def check_workers(work, workers):
    # A same-size edit must not acquire the core unit's reserved names.
    sponge = Path("core/core/sha3.hirsel").read_bytes()
    altered = sponge.replace(b"FIPS 202", b"FIPS 203", 1)
    refused = subprocess.run([work / "published/item-0", "check", f"core.sha3:{len(sponge)}"],
                             input=altered, capture_output=True)
    if (refused.returncode, refused.stdout, refused.stderr) != (
            65, b"", b"core.sha3:34:8: extension redeclares a core member\n"):
        raise SystemExit(f"unexpected SHA3 extension result: {refused}")

    exercised = set()
    comparisons = 0

    def observe(frame, expected, *args):
        nonlocal comparisons
        if args:
            exercised.add(args[0])
        group = workers.get(args[0], "workers") if args else "workers"
        if args == ("regions",):
            group = "documents"
        if args == ("graph",):
            group = "graph"
        for program in (work / "reference-workers", work / f"published-{group}/item-0"):
            result = subprocess.run([program, *args], input=frame, capture_output=True)
            if expected is None:
                if not result.stdout:
                    raise SystemExit(f"reference {args} produced no reply: {result}")
                expected = result.stdout
            if (result.returncode, result.stdout, result.stderr) != (0, expected, b""):
                raise SystemExit(f"{program.name} {args} for {frame[:80]!r}: expected {expected!r}, got {result}")
        comparisons += 1
        return expected

    def words(*values):
        return struct.pack(f"<{len(values)}Q", *values)

    def fields(*values):
        return b"".join(words(len(value)) + value for value in values)

    head = fields(b"a", b"fixture.test/head@1", b"1.2.3", b"0.6.0")
    closure = words(1) + head + words(0, 0)
    observe(words(0, 0) + fields(b"a") + closure,
            b'\x00"bindings":[],"header":{"charge":"charge-v1","identity":"fixture.test/head@1",'
            b'"min_hirsel":"0.6.0","version":"1.2.3"}')
    observe(words(0, 0) + fields(b"b") + closure, b"\x01missing root sha256:b")

    reply = (b'{"authority":{"carried":{},"reached":{},"verdict":"pure"},'
             b'"bindings":[],"interface":{},"root":"abc"}')
    facts = fields(b"abc", b'"bindings":[]', b"{}") + words(0) + fields(b"[]") + words(0)
    observe(words(1, len(reply), 0) + facts, b"\x00" + reply)
    observe(words(1, len(reply) - 1, 0) + facts, b"\x02")
    for why in (b"", "é猫😀".encode(), b"x" * 4097):
        observe(words(1, 0, 1) + fields(why), b"\x01" + why)
    observe(words(4, 5, 8, 2, 48, 100, 0, 0, 0, 0, 6), b"\x03head content length 6 exceeds 5 bytes")
    observe(words(9, 5, 8, 2, 48, 100, 5, 0), struct.pack("<BIQ", 0, 4, 100))

    export = fields(b"a/b", b"go")
    adapter = b"pub fn run(input: Bytes) -> Bytes {\n    std.guest.adapt(a.b.go, input)\n}\n"
    observe(words(0) + export + words(1, 0, 0) + fields(b"std@1") + words(1),
            bytes(4) + fields(adapter), "submission")
    signature = words(1) + export + words(1, 1)
    observe(signature + bytes(64), bytes(4), "submission")
    observe(signature + bytes(63) + b"\x01",
            struct.pack("<I", 1) + fields(b"PACK-14", b"export a/b.go must be a public callable with the pinned signature"),
            "submission")
    observe(words(5, 17, 512, 2) + b"x", b"", "submission")

    message = "猫".encode()
    row = b"\x01" + fields(b"R", b"p") + b"\x01" + words(1, 2, 3, 4) + fields(message) + bytes(18)
    encoded = b"\x01\0\0\0R\x01\0\0\0p" + words(1, 2, 3, 4) + struct.pack("<I", 3) + message + bytes(10)
    limit = 12 + len(encoded)
    observe(words(3, limit, 2) + row * 2, struct.pack("<QI", 1, 1) + encoded, "submission")
    observe(words(3, limit - 1, 2) + row * 2, struct.pack("<QI", 2, 0), "submission")

    # Exercise the unchanged worker bodies. Each reference must complete and
    # produce a reply before its bytes can be used as the Direct oracle.
    def compare(name, frame):
        observe(frame, None, name)

    def tags(*values):
        return struct.pack(f"<{len(values)}I", *values)

    observe(bytes([21, 5, 56]), words(42, 5, 48), "evaluate")
    observe(bytes([21, 4, 56]), struct.pack("<qQQ", -1, 4, 48), "evaluate")
    observe(bytes([21, 5, 7]), struct.pack("<qQQ", -2, 0, 0), "evaluate")
    observe(b"", b"\x00\x11\xff\xfe\x44", "words")
    for frame in (b"", bytes(range(136)), bytes(range(255))):
        observe(frame, hashlib.shake_256(frame).digest(160), "shake")

    observe(bytes(1952), b"\0", "ml_verify")
    observe(bytes(1952) + b"\x80" * 3309, b"\0", "ml_verify")
    compare("compute_descriptor", tags(2) + fields(b"wasm32", b'compute-\n"') + words(0)
            + b"\0" + words(0, 0, 0) + tags(1, 2, 3, 4) + bytes(2) + words(5))
    compare("doc_examples", b"\0" + words(1, 1) + fields(b"module") + b"\1" + fields(b"foo.hirsel") + b"\0")
    compare("eval_replay", fields(b"app@1/math/double", b"Compute", b"01ff") + b"\0" + fields(b"")
            + b"\0" + fields(b"__hirsel_eval_entry", b"__hirsel_eval_sink") + b"\0" + words(0))

    observe(b"\0" + fields(b"build") + b"\1", b"\1", "remote_build_plan")
    compare("remote_build_plan", b"\3\1" + fields(b"https://example.test") + words(1) + fields(b"A1" * 32))
    compare("remote_build_plan", b"\4" + words(43, 42))
    compare("remote_build_plan", b"\7" + struct.pack("<H", 422) + fields(b" bad\tinput\n"))
    compare("package_consent", b"\1" + fields(b"demo") + (words(1) + fields(b"Clock")) * 3)
    compare("package_consent", b"\0" + fields(b"demo", b"1", b"abc", b"def") + words(0)
            + fields(b"scope") + b"\0" + words(0, 0) + b"\0" + words(0, 60, 90)
            + fields(b"active") + words(0, 1) + fields(b"dem0") + b"\1")
    compare("package_consent", b"\0")
    desk = "dev_history_desk"
    observe(b"\0" + words(0) + b"\0", b"\1" + tags(2), desk)
    observe(b"\0" + words(1) + b"\0" + words(1, 4, 17) + b"\1" + tags(0) + words(4),
            b"\0" + words(0) + b"\0", desk)
    identity = words(1, 2, 3)
    answer = b"\1" + identity
    observe(answer + words(0) + fields(tags(0)), tags(0) + identity + tags(0), desk)
    for malformed in (b"", tags(6), tags(5) + b"x", tags(1, 1) + b"\xff", tags(1, 0, 0xffffffff)):
        observe(answer + words(0) + fields(malformed), tags(6, 2), desk)
    name = tags(1) + b"a"
    meta = name * 2 + tags(0, 0, 0, 0, 1) + struct.pack("<HQI", 1, 17, 0) + words(1, 4) + b"\1"
    rows = tags(1) + b"k" + tags(1) + b"v"
    store = answer + words(1) + fields(b"a", meta) + words(1) + fields(rows)
    observe(store + fields(tags(0)), tags(0) + identity + tags(1) + meta, desk)
    compare(desk, store + fields(tags(5)))
    compare(desk, store + fields(tags(1) + name + tags(2, 1) + b"k" + tags(1) + b"z"))
    compare(desk, store + fields(tags(2) + name + tags(0, 0) + words(1, 500) + tags(0)))
    compare(desk, store + fields(tags(3) + name + tags(0, 0)))
    compare(desk, store + fields(tags(4) + name + tags(0, 0) + words(1, 500)))

    image = b"\0" + words(1, 2) + tags(0) + words(3, 10, 1)
    image += b"\0" + tags(1, 2, 0) + words(0, 0) + tags(0, 0) + meta + words(0)
    compare("dev_history_image", image)
    observe(image[:-1], b"\1", "dev_history_image")
    observe(b"\1" + words(0, 0), b"\0", "dev_history_image")
    observe(b"\0\1\1", b"\1", "environment_plan")
    compare("environment_plan", b"\1" + fields(b"image") + bytes(2))
    compare("environment_plan", b"\3" + fields(b"1", b"2", b"3") + words(0))

    for source in (b"example.test/pkg@1.2.3", b"std@1", b"sha256:abcd", b"github:owner/repo@main"):
        compare("package_add_options", b"\0" + fields(source))
    observe(b"\1" + words(0) + b"\0" + words(0), b"\1add requires SOURCE", "package_add_options")
    compare("package_add_options", b"\1" + words(1) + b"\2" + fields(b"sha256:" + b"0" * 64)
            + b"\1" + fields(b"demo.hpkg") + words(0))

    def document(data):
        return json.dumps(data, separators=(",", ":")).encode()

    def token(data):
        return b"a." + base64.urlsafe_b64encode(document(data)).rstrip(b"=") + b".b"

    observe(b'[null,"ok"]', words(512), "regions")
    schema = {"root": [19, 0], "definitions": [{"kind": 0, "body": [
        {"name": name, "type": [3], "removed": False} for name in ('z', 'a"', 'a')]}]}
    observe(b"\0" + document({"root": [0], "definitions": []}),
            b'\0{"type":"object","properties":{},"required":[],"additionalProperties":false}', "mcp_schema")
    compare("mcp_schema", b"\0" + document(schema))
    compare("mcp_schema", b"\1" + document({**schema, "arguments": {"a": [1, False, None, "猫😀"]}}))
    observe(b'\1{"root":[3],"definitions":[],"arguments":{"arg":[1.20e-2,{"x":true,"x":null}]}}',
            b'\0[1.20e-2,{"x":true,"x":null}]', "mcp_schema")
    for bad in (b'[0,]', b'"\\ud800"', b'"\\udfff"', b'1e999', b'01', b'{}x', b'[' * 129 + b']' * 129):
        observe(b"\0" + bad, b"\1invalid mcp schema request", "mcp_schema")
    facts = dict.fromkeys(("manifest recipe_root positional libraries core_product installed_cache image_path "
                           "workspace target codegen entry grants store package_store workers instance_limit "
                           "n_place stack_reserve recording_build schema_limits").split())
    facts.update(dict.fromkeys("emit_recipe release locked offline source_core source_std remote_test".split(), False))
    facts.update(kind="Executable", engines=[], native="direct", checkout="lib", root_limit=4096)
    compare("show_settings", document(facts))
    facts.update(engines=["A", "B"], release=True, positional="a\\b", libraries=["α"], schema_limits={"max": 8})
    compare("show_settings", document(facts))
    issuer = "https://example.test"
    gh = token(dict(repository="org/repo", workflow_ref="org/repo/build.yml@main", iss=issuer,
                    repository_id="7", environment="test"))
    observe(b"\0" + fields(gh), b"\0" + fields(issuer.encode(), b"7", b"build.yml") + b"\1" + fields(b"test"), "ci_oidc")
    gl = token(dict(project_path="org/repo", ci_config_ref_uri="example.test/org/repo//ci.yml@main",
                    iss=issuer, project_id="8"))
    observe(b"\1" + fields(gl), b"\0" + fields(issuer.encode(), b"8", b"ci.yml") + b"\0", "ci_oidc")
    for value in ("a", "ab", "abc", "猫😀"):
        observe(b"\2" + fields(token({"aud": value})), b"\0\1" + fields(value.encode()), "ci_oidc")
    for bad in (b"a.e31.b", b"a.A.b", b"a._w.b", b"a.e30=.b"):
        observe(b"\2" + fields(bad), b"\1the CI ID token is not a compact JWS with a JSON claims object", "ci_oidc")
    observe(b"\4" + fields(document({"value": gh.decode()})), b"\0" + gh, "ci_oidc")
    compare("fleet_settings", b"\x04")
    compare("internal_route", fields(b"build", b"dev", b"compile", b"publish") + words(1, 1) + fields(b"dev"))
    compare("release_manifest", b"\x03" + fields(b"reason"))
    compare("release_manifest", b"\x01" + fields(b"0" * 32, b"a" * 32, b"", b"host")
            + words(12, 15, 0, 1) + fields(b"compute", b"app@1/a/f()") + words(0, 2**64 - 1) + fields(b"") + words(0))
    compare("release_manifest", b"\0" + words(257) + fields(b"x" * 32) + words(1) + fields(b"Net")
            + words(2) + fields(b"b") + b"\0" + fields(b"a") + b"\0")
    compare("docs_library", b"\0\0" + words(1, 0, 1) + fields(b"Network"))
    compare("git_source", b"\x01" + fields(b"./local/repo@" + b"0123456789abcdef" * 2 + b"01234567"))
    compare("git_source", b"\0" + fields(b"git+https://example.com/org/repo.git?dir=pkg/sub#v1.0"))

    def revision(commit):
        return fields(b"https://example.com/repo") + b"\0" + fields(commit) + b"\1" + fields(b"refs/tags/v1", b"root")

    compare("git_source", b"\6" + fields(b"pkg") + revision(b"old") + revision(b"new"))
    compare("app_image", tags(0) + b"\x01")
    compare("aws_endpoint", fields(b"https://s3.us-east-1.amazonaws.com", b"us-east-1"))
    compare("diagnostic", b"\x04\x01\x01" + fields(b"f") + words(9, 12))

    observe(b"\0" + words(2) + fields(b"run", b"--rebind-dir=data=."), b"\1", "rebind_plan")
    observe(b"\0" + words(3) + fields(b"run", b"--", b"--rebind-dir"), b"\0", "rebind_plan")
    compare("rebind_plan", b"\1" + fields(b"run") + words(2) + fields(b"rebind", b"a=b", b"backend", b"native, eval "))
    compare("dev_classes", b"\1" + words(0))
    compare("dev_classes", b"\1" + words(1) + fields(b"app") + words(0, 0))
    app = fields(b"local/app") + tags(1)
    dep = fields(b"local/dep") + tags(2)
    delta = app + words(1) + app + words(0, 2) + app + b"\1\0" + words(1) + dep + dep + b"\1\0" + words(0)
    compare("graph_delta", delta)
    compare("graph_delta", delta[:-1])
    for enabled in (False, True):
        header = bytes([enabled, 0, 0]) + fields(b"demo")
        compare("dev_session_plan", header + words(0, 0) + b"\0" + words(0, 0, 0, 0, 0, 0))
    compare("eval_desk_package", b"\0")
    compare("eval_desk_package", b"\1" + words(2) + b"\1\1" + fields(b"example") + b"\0\1" + fields(b"hidden"))
    for args, reply in (((b"run", b"--json"), b"true"), ((b"run", b"--", b"--json"), b"false")):
        observe(fields(b"structured") + words(len(args)) + fields(*args), reply, "request_envelope")

    def node(kind, name, *children):
        return tags(42) + fields(kind, name, name) + words(len(children), *children)

    for width in (b"08", b"18446744073709551616"):
        compare("lean_syntax", fields(b"render") + words(1) + fields(b"T") + words(0) + b"\0" + words(4)
                + node(b"TypePath", b"Inline") + node(b"TypePath", b"T") + node(b"Number", width)
                + node(b"TypeArguments", b"Inline[T,n]", 0, 1, 2))

    audit = fields(b"body", b"f") + b"\1" + words(0, 0, 1) + tags(3, 8) + fields(b"core@1/list/new")
    for pos in (8, 9):
        site = b"\1" + tags(3, pos) + b"\1\1\1"
        compare("lean_audit", audit + words(1) + fields(b"Carrier") + bytes(1) + site
                + fields(b"Empty") + bytes(10) + words(0))

    def failure(seed, detail):
        return (fields(b"case") + bytes(10) + b"\1" + fields(b"direct") + b"\1" + words(seed)
                + b"\1" + fields(b"run") + b"\0" + words(1) + fields(b"failure", b"") + b"\1" + fields(detail))

    compare("test_report", b"\0" + failure(7, b"a") + failure(4, b"b") + failure(2, b"a"))
    compare("test_report", b"\0" + b"".join(failure(i, str(i % 23).encode()) for i in range(60)))
    compare("lean_bindings", b"runner@1/triggers")
    compare("compute_frame", bytes(18) + fields(b"// base\n", b"", b"", b""))
    compare("compute_map", fields(b"    Addr      Off     Size Out     In      Symbol\n") + words(80) + bytes(9))
    foreign = (b"\x01" + fields(b"any") + words(1) + fields(b"api_call") + b"\x01" + words(2)
               + fields(b"src") + b"\x01" + fields(b"i16") + b"\x00"
               + fields(b"dst") + b"\x01" + fields(b"f32") + b"\x01\x02")
    for operation in (0, 1):
        compare("foreign_header", bytes([operation]) + foreign)
    interface = (b"\0" + fields(b"pkg", b"1") + b"\1" + fields(b"a.b") + b"\1" + fields(b"DOC")
                 + b"\0" + words(1, 2) + fields(b"a", b"b") + b"\1" + fields(b"doc\r\n\nend\r") + words(0))
    compare("interface_view", interface)
    header = bytearray(64)
    header[:6] = b"\x7fELF\2\1"
    observe(words(64) + b"\0" + header, tags(0), "elf_strip")
    struct.pack_into("<Q", header, 40, 64)
    struct.pack_into("<HH", header, 58, 64, 2)
    metadata = words(192) + b"\0" + header
    observe(metadata, tags(1) + words(64, 192), "elf_strip")
    sections = bytearray(128)
    struct.pack_into("<I", sections, 68, 2)
    compare("elf_strip", metadata + sections)
    compare("elf_strip", words(128) + metadata[8:])
    outline = b"\3" + words(3)
    for depth, tag, name in ((0, b"TypeDecl", b"Choice"), (1, b"Variants", b""), (2, b"Variant", b"One")):
        outline += words(depth) + fields(tag, name) + b"\0"
    observe(outline, b"\0" + words(1, 0) + bytes([10]) + words(1, 2) + bytes([22]) + words(0), "lsp_format")
    observe(outline[:-1], b"\1", "lsp_format")
    compare("lsp_format", bytes(17) + fields(b"x", b"y") + words(0, 0))
    compare("place_url", b"wss://example.org:443/room")
    compare("resident_route", bytes(6))
    compare("sim_flags", words(0) + tags(1) + bytes(5))
    compare("sizing_evidence", tags(1, 1, 3) + b"app" + tags(1) + b"x")
    compare("suggestions", b"\0" + fields("a.猫".encode(), b"name") + b"\0"
            + fields("pkg@1/a/猫".encode(), b"item", b"pkg@1/a/b", b"other"))
    compare("package_report", fields(b"fetches", b"conflict") + words(2) + fields(b"a", b"b"))
    compare("release_partition", b"\x03\x01\x00" + words(20000))
    record = (words(0, 1) + fields(b"unit") + b"\x01\0\0" + words(0, 0, 1, 0, 1)
              + fields(b"mod") + b"\0" + words(1, 0, 1, 0, 1) + fields(b"part") + words(0) + b"\0" + words(0))
    compare("std_record_select", record)
    compare("std_side_select", b"\0" + words(1) + bytes(5) + words(0, 1, 0))
    compare("launch_config", bytes(17))
    observe(bytes(26), b"host_v1.Network()", "net_allowances")
    compare("net_allowances", bytes(5) + words(67108864, 16777216) + tags(50) + b"\1")

    def candidate(item):
        return fields(b"pkg", b"1") + words(0) + fields(item) + words(0, 0) + b"\0"

    compare("module_plan", b"\0" + words(3) + candidate(b"b") + candidate(b"aa") + candidate(b"a"))
    compare("module_plan", b"\0" + words(2) + candidate(b"a") * 2)

    fixture = Path("compiler/hirsel-guest-eval/fixtures.hirsel").read_text()
    packed = re.search(r'1 => \{\s+inflate\(\s+"([0-9a-f]+)",\s+(\d+),', fixture)
    raw = zlib.decompress(bytes.fromhex(packed[1]))
    if len(raw) != int(packed[2]):
        raise SystemExit("invalid validation fixture")
    plan, = struct.unpack_from("<Q", raw)
    ops = len(raw) - 8 - plan
    # The fixture executes the Port hook. Check both step boundaries independently
    # of byte parity, so an identical refusal or skipped hook cannot pass.
    for steps, value in ((17, 7), (18, 7), (19, 7), (697, 101), (698, 101), (699, 101)):
        frame = words(steps, plan, ops) + raw[8:] + f"app.Port(n: {value})".encode()
        reply = observe(frame, None, "graph")
        cost = 18 if value == 7 else 698
        if not reply.startswith(words(min(steps, cost)) + b"\0" + words(80)):
            raise SystemExit(f"unexpected validation accounting: {reply!r}")
        if steps < cost:
            valid = reply[17:25] == words(1) and fields(b"validation_steps") in reply
        elif value == 7:
            valid = len(reply) == 97 and reply[17:25] == words(value)
        else:
            valid = fields(b"port.range", b"Use at most 100") in reply and reply.endswith(fields(b"n"))
        if not valid:
            raise SystemExit(f"unexpected validation outcome: {reply!r}")
    expected = workers.keys() | {"evaluate", "graph", "shake", "ml_verify", "words", "regions"}
    if exercised != expected:
        raise SystemExit(f"worker coverage mismatch: {exercised ^ expected}")
    print(f"registered Direct: {len(workers)} guest workers, evaluator, SHAKE and verifier, {comparisons} matches")


def run():
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        compiler = work / "compiler"
        driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
        subprocess.run([driver, "build", "compiler/hirsel-compiler",
                        "--set", "build.root_limit=268435456", "-o", compiler],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        reference = work / "reference-reader"
        subprocess.run([driver, "build", "compiler/hirsel-read-source", "-o", reference],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        # The pin tool is a standalone package outside the compiler workspace membership.
        pin = work / "hirsel-pin-source"
        pin.mkdir()
        for name in ("hirsel.hcfg", "hirsel.lock", "main.hirsel"):
            shutil.copyfile(Path("compiler/hirsel-pin-source") / name, pin / name)
        subprocess.run([driver, "build", pin, "-o", work / "reference-pin"],
                       env=dict(os.environ, HIRSEL_NO_RESIDENT="1"), check=True)
        worker_reference(driver, work)
        workers = worker_units(work)
        inputs = bootstrap.freeze_input(Path("compiler/hirsel-compiler"), work)
        with open(inputs["stream"], "rb") as source, (work / "compiler.o").open("wb") as output:
            subprocess.run([compiler, "native-object", *inputs["units"]],
                           stdin=source, stdout=output, check=True)
        harness = Path(os.environ["HIRSEL_SHELL_HARNESS"]).resolve()
        result = subprocess.run(
            [harness, "--ignored", "--exact",
             "native_kit::installed::laws::source_map_program_runs_through_registered_shell",
             "native_kit::installed::laws::source_capabilities_run_through_registered_shell",
             "native_kit::installed::laws::source_process_runs_through_registered_shell",
             "native_kit::installed::laws::self_compiled_compiler_runs_through_registered_shell"],
            cwd="crates/hirsel-cli-launcher", text=True, stdout=subprocess.PIPE,
            env=dict(os.environ, HIRSEL_DIRECT_COMPILER=str(compiler), HIRSEL_SELF_COMPILE=str(work)))
        print(result.stdout)
        result.check_returncode()
        if "test result: ok. 4 passed;" not in result.stdout:
            raise SystemExit("registered Direct program coverage incomplete")
        check_workers(work, workers)


if __name__ == "__main__":
    run()
