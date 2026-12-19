#!/usr/bin/env python3
"""Build the Hirsel compiler once and exercise registered Direct entries."""
import base64
import hashlib
import json
import os
import re
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zlib

sys.path[:0] = [str(Path(__file__).absolute().parent), str(Path(__file__).resolve().parents[2])]
from source_shell_producer import WORKER_GROUPS, build_compiler, check_data_decode, worker_reference, worker_units
from registered_shell import (
    check_capabilities, check_process, check_self_compiled, check_source_map, check_source_pin,
    check_reader_frames, check_uncaught, expect, expect_reader, paired_program, publish_workers, reader_frame,
    registered_shell, require_bwrap, source_reader, standalone, std_sources, words as _words,
)

_fields = lambda *values: b"".join(_words(len(value)) + value for value in values)
_str_list = lambda *values: _words(len(values)) + _fields(*values)
_opt_field = lambda value: b"\0" if value is None else b"\1" + _fields(value)



def _tags(*values):
    return struct.pack(f"<{len(values)}I", *values)


def _cstr(value):
    return _tags(len(value)) + value


def _document(data):
    return json.dumps(data, separators=(",", ":")).encode()


def _token(data):
    return b"a." + base64.urlsafe_b64encode(_document(data)).rstrip(b"=") + b".b"


def _format_drift(label, missing, extra):
    parts = []
    if missing:
        parts.append(f"missing from {label} ({len(missing)}): {', '.join(missing)}")
    if extra:
        parts.append(f"unexpected in {label} ({len(extra)}): {', '.join(extra)}")
    return "; ".join(parts)


def check_worker_inventory(declared, arms):
    errors = []
    duplicates = sorted({name for name in arms if arms.count(name) > 1})
    if duplicates:
        errors.append(
            f"duplicate dispatch arms in tools/self-hosting/worker-shell/main.hirsel: {', '.join(duplicates)}")
    workers = set(arms)
    if declared != workers:
        errors.append(_format_drift(
            "tools/self-hosting/worker-shell/main.hirsel",
            sorted(declared - workers),
            sorted(workers - declared),
        ))
    group_list = [name for members in WORKER_GROUPS.values() for name in members]
    group_dups = sorted({name for name in group_list if group_list.count(name) > 1})
    if group_dups:
        errors.append(f"duplicate worker group assignments in WORKER_GROUPS: {', '.join(group_dups)}")
    grouped = set(group_list)
    if declared != grouped:
        errors.append(_format_drift(
            "WORKER_GROUPS in tools/self-hosting/source_shell_producer.py",
            sorted(declared - grouped),
            sorted(grouped - declared),
        ))
    covered = set()
    exercise_workers(
        lambda frame, expected, *args: covered.add(args[0]) if args else None,
        lambda name, frame: covered.add(name),
    )
    if declared != covered:
        errors.append(_format_drift(
            "exercise_workers in tools/self-hosting/source-shell.py",
            sorted(declared - covered),
            sorted(covered - declared),
        ))
    if errors:
        raise SystemExit("worker inventory drift:\n  " + "\n  ".join(errors))


ROUTE_NAMES = (b"__build-module", b"--dev-build-worker", b"__compile-source-module",
               b"__restore-publication-module", b"--hirsel-check-app", b"--hirsel-plan-dependencies")


def exercise_workers(observe, compare):
    words = _words
    fields = _fields
    tags = _tags
    document = _document
    token = _token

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

    compare("compute_descriptor", tags(2) + fields(b"wasm32", b'compute-\n"') + words(0)
            + b"\0" + words(0, 0, 0) + tags(1, 2, 3, 4) + bytes(2) + words(5))
    compare("doc_examples", b"\0" + words(1, 1) + fields(b"module") + b"\1" + fields(b"foo.hirsel") + b"\0")
    compare("eval_replay", fields(b"app@1/math/double", b"Compute", b"01ff") + b"\0" + fields(b"")
            + b"\0" + fields(b"__hirsel_eval_entry", b"__hirsel_eval_sink") + b"\0" + words(0)
            + fields(b"__hirsel_eval_event_sink") + b"\0" + fields(b""))

    observe(b"\0" + fields(b"build") + b"\1", b"\1", "remote_build_plan")
    compare("remote_build_plan", b"\3\1" + fields(b"https://example.test") + words(1) + fields(b"A1" * 32))
    compare("remote_build_plan", b"\4" + words(43, 42))
    compare("remote_build_plan", b"\7" + struct.pack("<H", 422) + fields(b" bad\tinput\n"))
    compare("package_consent", b"\1" + fields(b"demo") + (words(1) + fields(b"Clock")) * 3)
    compare("package_consent", b"\0" + fields(b"demo", b"1", b"abc", b"def") + words(0)
            + fields(b"scope") + b"\0" + words(0, 0) + b"\0" + words(0, 60, 90)
            + fields(b"active") + words(0, 1) + fields(b"dem0") + b"\1")
    compare("package_consent", b"\0")
    consent = fields(b'[{"repair":{"kind":"needs_consent_flag","values":["Clock"]}}]')
    reply = tags(1, 5) + b"Clock"
    observe(b"\5" + words(len(reply)) + consent, b"\0\1" + words(len(reply)) + reply, "package_consent")
    observe(b"\5" + words(len(reply) - 1) + consent, b"\0\0", "package_consent")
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

    schema = {"root": [19, 0], "definitions": [{"kind": 0, "body": [
        {"name": name, "type": [3], "removed": False} for name in ('z', 'a"', 'a')]}]}
    unit = {"kind": "call", "path": "demo/run", "root": [0], "definitions": []}
    empty = '{"type":"object","properties":{},"required":[],"additionalProperties":false}'
    observe(b"\4" + document(unit), b"\0" + document(["call demo/run -> ", empty]), "mcp_schema")
    observe(b"\0" + document(unit), b"\1invalid mcp schema request", "mcp_schema")
    compare("mcp_schema", b"\4" + document({**schema, "kind": "call", "path": "demo/run"}))
    compare("mcp_schema", b"\1" + document({**schema, "arguments": {"a": [1, False, None, "猫😀"]}}))
    observe(b'\1{"root":[3],"definitions":[],"arguments":{"arg":[1.20e-2,{"x":true,"x":null}]}}',
            b'\0[1.20e-2,{"x":true,"x":null}]', "mcp_schema")
    for bad in (b'[0,]', b'"\\ud800"', b'"\\udfff"', b'1e999', b'01', b'{}x', b'[' * 129 + b']' * 129):
        observe(b"\4" + bad, b"\1invalid mcp schema request", "mcp_schema")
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
    for args, lease, action in [([ROUTE_NAMES[1]], False, 2), ([ROUTE_NAMES[5]], True, 14),
                                ([ROUTE_NAMES[5], b"extra"], False, 0)]:
        observe(fields(*ROUTE_NAMES) + words(len(args)) + _str_list(*args),
                bytes([lease]) + tags(action), "internal_route")
    compare("release_manifest", b"\x03" + fields(b"reason"))
    compare("release_manifest", b"\x01" + fields(b"0" * 32, b"a" * 32, b"", b"host")
            + words(12, 15, 0, 1) + fields(b"compute", b"app@1/a/f()") + words(0, 2**64 - 1) + fields(b"") + words(0))
    compare("release_manifest", b"\0" + words(257) + fields(b"x" * 32) + words(1) + fields(b"Net")
            + words(2) + fields(b"b") + b"\0" + fields(b"a") + b"\0")
    compare("docs_library", b"\0\0" + words(1, 0, 1) + fields(b"Network"))
    observe(b"\x10" + fields(b"HTTP://127.0.0.1:8080/"), b"\1" + fields(b"http://127.0.0.1:8080"), "docs_library")
    observe(b"\x10" + fields(b"http://[::ffff:127.0.0.1]:8080"), b"\0", "docs_library")
    observe(b"\x11" + words(422) + fields(b'"bad \\"q\\""'), b"\2" + fields(b'bad "q"'), "docs_library")
    observe(b"\x11" + words(503) + fields(b""), b"\3" + fields(b"registry returned HTTP 503"), "docs_library")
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
    compare("compute_frame", bytes(17) + fields(b"// base\n"))
    for frame in (
        b"\0" + fields(b"    Addr      Off     Size Out     In      Symbol\n") + words(80) + b"\0\0" + words(0) + fields(b"trace", b"trace_count") + words(0),
        b"\1" + struct.pack("<IIIBIII", 4, 4096, 0, 1, 1024, 65536, 1 << 30), b"\3" + fields(b"ld: initial memory too small, 999 bytes\n") + struct.pack("<I", 1) + words(65536),
        b"\2\0" + words(70000, 1, 1) + struct.pack("<I", 0) + words(70000) + struct.pack("<I", 65536) + words(93184, 1) + fields(b"f0") + b"\1" + fields(b"a@1/m/f"),
        *(b"\4" + struct.pack("<IQB", 65536, 131072, g) + _str_list(b"hc_run", b"hc_fixture_grants") for g in (0, 1)),
    ):
        compare("compute_map", frame)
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
    observe(b"\x03\x01\x00" + fields(b"20000"), tags(0) + words(16000), "release_partition")
    record = (words(0, 1) + b"\x01\0\0" + words(1) + struct.pack("<I", 0)
              + words(1) + b"\0" + words(1) + struct.pack("<I", 0) + words(1) + b"\0")
    compare("std_record_select", record)
    compare("std_side_select", b"\0" + words(1) + bytes(5) + words(0, 1, 0))
    exports = _str_list(*(b"hirsel_embed_v4_" + suffix for suffix in
                          b"start stop dial hangup send recv wait manifest".split()))
    for triple in (b"x86_64-unknown-linux-gnu", b"aarch64-unknown-linux-gnu", b"aarch64-apple-darwin",
                   b"aarch64-apple-ios", b"aarch64-apple-ios-sim"):
        compare("archive_object", fields(triple, b"0123456789abcdef") + exports)
    observe(fields(b"x86_64-apple-darwin", b"b") + exports, b"", "archive_object")
    compare("launch_config", bytes(17))
    observe(bytes(26), b"host_v1.Network()", "net_allowances")
    compare("net_allowances", bytes(5) + words(67108864, 16777216) + tags(50) + b"\1")

    def candidate(item):
        return fields(b"pkg", b"1") + words(0) + fields(item) + words(0, 0) + b"\0"

    compare("module_plan", b"\0" + words(3) + candidate(b"b") + candidate(b"aa") + candidate(b"a"))
    compare("module_plan", b"\0" + words(2) + candidate(b"a") * 2)

    compare("compiler_flags_plan", b"\0" + fields(b"test") + words(3)
            + b"\1" + fields(b"4096") + b"\x09" + fields(b"on") + b"\x0e" + fields(b"build.workers=2") + tags(1 << 11))
    observe(b"\0" + fields(b"test") + words(1) + b"\1" + fields(b"bad") + tags(0),
            tags(1) + fields(b"--debug-report-bytes needs a decimal u64"), "compiler_flags_plan")
    ops_wasm = observe(b"\0\1provide.clock\0unique.new\0code.revision\0", None, "compute_operations")
    ops_native = observe(b"\1\0", None, "compute_operations")
    if ops_wasm is not None and ops_native is not None:
        if ops_wasm[792:795] != b"-PP" or ops_wasm[272 + 149] != ord("F") or ops_native[8 + 67] != ord("F"):
            raise SystemExit("unexpected compute_operations capability table")
    compare("compute_parity_plan", b"\0" + words(4, 2) + fields(b"b", b"pkg@1/m/b", b"a", b"pkg@1/m/a")
            + words(1) + fields(b"0aFF") + b"\0" + words(0))
    observe(b"\0" + words(64, 0, 0) + b"\0" + words(0),
            tags(1) + fields(b"compute parity requires --export and --input, or --inputs FILE"), "compute_parity_plan")
    observe(bytes([0, 1, 0, 1, 0, 1]), b"\0", "compute_signature")
    observe(bytes([0, 1, 0, 1, 0, 0]), b"compute_state: expected a public type", "compute_signature")
    observe(bytes([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 1, 0]), b"\0S\1\0", "compute_signature")
    observe(bytes([2, 1, 1, 1]), b"boundary carries a capability in", "compute_signature")
    observe(bytes([3, 0, 0]), b"compute_state: no open export", "compute_signature")

    compare("fleet_cli", b"\0\1" + words(2) + b"\0" + fields(b"4") + b"\5" + fields(b""))
    observe(b"\0\0" + words(1) + b"\0" + fields(b"0"), b"\1--hosts must be positive", "fleet_cli")

    info = fields(b"x86_64-linux", b"v1") + _tags(3) + fields(b"c") + b"\0" + words(0, 0, 0) + b"\0"
    compare("cache_cli", b"\0" + info + words(2) + fields(b"x86_64-linux", b"wasm32-unknown-unknown") + b"\0\0\0")
    observe(b"\0" + info + words(1) + fields(b"wasm32-unknown-unknown") + b"\1\0\0",
            b"\1--release is unavailable for compute: omit for the default speed goal or use --opt-goal size", "cache_cli")
    observe(b"\1" + fields(b"cache gc") + b"\0" + words(2) + b"\0" + fields(b"") + b"\2" + fields(b"5"),
            b"\1--test-reports cannot be combined with --max-bytes or --capacity", "cache_cli")
    observe(b"\1" + fields(b"cache gc") + b"\0" + words(3) + b"\0" + fields(b"") + b"\1" + fields(b"/c")
            + b"\5" + fields(b""), b"\0\1\1" + fields(b"/c") + b"\1\0\0\0\0", "cache_cli")
    observe(b"\2" + words(3, 120, 1, 40),
            b"\0" + fields(b"3 test reports removed (120 bytes); 1 active reports skipped (40 bytes)\n"), "cache_cli")
    observe(b"\3" + words(2, 10, 0, 0, 0, 0, 0, 7),
            b"\0" + fields(b"2 dead store root entries removed (10 bytes)\n7 bytes freed\n"), "cache_cli")
    observe(b"\3" + words(0, 0, 1, 2, 3, 4, 5, 6),
            b"\0" + fields(b"1 stale test locks swept, 2 disputes expired, 3 held\n"
                           b"4 protected test report bytes kept; 5 store bytes remain over capacity\n"
                           b"6 bytes freed\n"), "cache_cli")

    inv = (words(1) + fields(b"entry") + words(2)
           + b"\0" + fields(b"alpha") + b"\0\1" + tags(0) + b"\0"
           + b"\0" + fields(b"beta") + b"\0\1" + tags(0) + _opt_field(b"V2") + words(1))

    def fi_archive(libs, ver):
        return (fields(b"a") + _str_list(*libs) + words(1) + fields(b"file.o")
                + words(1) + fields(b"entry", b"entry") + _opt_field(ver) + b"\1" + tags(0))

    observe(inv + fi_archive((b"beta",), b"V2"), b"\0", "foreign_imports")
    observe(inv + fi_archive((), None),
            b"FFI-3: a: member file.o imports entry of system library alpha, which its row does not declare",
            "foreign_imports")

    x86 = b"x86_64-unknown-linux-gnu"
    pin1 = b"ec5823989814d3ab5a0554b291f00720d91e3bcd9a4c952b01a02d9208cea7db"
    closure = b"1" * 64
    compare("foreign_late_load", b"\0" + fields(x86, pin1))
    observe(b"\0" + fields(b"aarch64-unknown-linux-gnu", pin1), b"\0", "foreign_late_load")
    observe(b"\1" + fields(x86, pin1) + _opt_field(closure) + fields(closure), tags(0), "foreign_late_load")
    observe(b"\1" + fields(x86, pin1) + _opt_field(None) + fields(closure),
            tags(1, 0) + fields(b"FFI-3: P3 refuses native archive sha256 " + pin1
                                + b" for " + x86 + b": the selected link closure is unqualified"),
            "foreign_late_load")

    def lean_expr_req(node_text):
        hdr = (b"\1" + words(0) + fields(b"f") + b"\1\0" + _opt_field(b"st")
               + _str_list(b"tx") + fields(b"pkg@1/m") + words(0, 0, 0, 0, 0))
        pnode = b"\0" + fields(b"", b"", node_text) + tags(10, 20) + words(0) + b"\0" + words(0, 0, 0) + bytes(3)
        return hdr + words(1) + pnode

    observe(lean_expr_req(b"st.let"), bytes(80) + tags(0) + fields("(← Hirsel.get).«let»".encode()), "lean_expr_emit")
    observe(lean_expr_req(b"tx"), bytes(80) + tags(1) + fields(b"f: the transaction `tx` used as a value"), "lean_expr_emit")

    observe(b"\0" + fields(b"match"), fields("«match»".encode()), "lean_extract")
    observe(b"\0" + fields(b"plain_1"), fields(b"plain_1"), "lean_extract")
    plan_mod = (b"\1" + fields(b"app@1/match") + _str_list(b"caller", b"helper") + b"\0"
                + words(2)
                + fields(b"Outer") + words(0, 0, 0) + b"\0\1" + words(0) + _str_list(b"Inner") + _str_list()
                + fields(b"Inner") + words(0, 1, 1) + b"\0\0" + words(2) + fields(b"Tag") + words(0)
                + fields(b"Dup") + words(1) + _str_list() + _str_list()
                + words(1) + fields(b"Dup", b"Hirsel.Dup") + words(1)
                + b"\1" + fields(b"caller", b"Inner", b"Tag", b"Custom.Tag")
                + _str_list(b"Outer") + _str_list()
                + words(2) + fields(b"caller") + words(0) + _str_list(b"helper")
                + fields(b"helper") + words(1) + _str_list())
    compare("lean_extract", plan_mod)

    observe(b"\0" + fields(b"f") + b"\0\0\0" + words(0, 2) + b"\0" + words(0, 1, 0, 0),
            tags(0) + fields(b"  pure ()\n"), "lean_stmt_emit")
    observe(b"\0" + fields(b"step") + b"\0\0\0" + words(0, 2) + b"\0" + words(0, 1, 1, 0, 1)
            + tags(1) + fields(b"x") + _str_list(b"x") + _str_list(b"x") + fields(b"=", b"1") + b"\1" + fields(b"x = 1"),
            tags(1) + fields(b"step: assignment to `x`, which is not a `let mut` local"), "lean_stmt_emit")
    match_stmt = (b"\1" + fields(b"f") + b"\0\0\0" + words(0, 2) + b"\0" + words(0, 0, 1)
                  + tags(4) + fields(b"x") + words(2)
                  + fields(b"A n", b"_root_.Option.some (A n)", b"1, A n") + b"\0" + _str_list(b"n")
                  + b"\0" + words(0) + fields(b"n")
                  + fields(b"_", b"_root_.Option.some (_)", b"_, _") + b"\0" + _str_list()
                  + b"\0" + words(0) + fields(b"0"))
    observe(match_stmt, tags(0) + fields(b"match x with\n  | A n => n\n  | _ => 0") + b"\0", "lean_stmt_emit")

    observe(b"\0" + fields(b"/var/data"), fields(b"Dir=/var/data"), "recipe_grants")
    observe(b"\0" + fields(b"\0ro:/etc/certs"), fields(b"ReadOnlyDir=/etc/certs"), "recipe_grants")
    observe(b"\0" + fields(b"\0ro:\0install:assets/web"), fields(b"InstalledDir=assets/web"), "recipe_grants")

    compare("remote_test_client_plan", b"\0\0" + words(3)
            + b"\5" + fields(b"data=/var/data") + _str_list(b"--fixture", b"data=/var/data")
            + b"\6" + fields(b"ReadOnlyDir=/etc/certs") + _str_list(b"--grant", b"ReadOnlyDir=/etc/certs")
            + b"\7" + fields(b"") + _str_list(b"--filter", b"smoke"))
    observe(b"\3" + words(2) + _opt_field(b"boom") + words(1, 0, 0), b"\1" + fields(b"boom"), "remote_test_client_plan")

    observe(b"\0" + fields(b"workspace/main.hirsel"), tags(0), "remote_test_snapshot_plan")
    observe(b"\0" + fields(b"../escape"),
            tags(1) + fields(b"remote test snapshot path must be a normalized relative path"),
            "remote_test_snapshot_plan")
    observe(b"\5" + words(2097153),
            tags(1) + fields(b"remote test snapshot exceeds its metadata limit"),
            "remote_test_snapshot_plan")

    observe(b"\0" + words(5, 7) + b"\0" + words(2) + b"\1\0\0\0\0\1", tags(0), "remote_test_worker_plan")
    observe(b"\0" + words(9, 7) + b"\0" + words(0),
            tags(1) + fields(b"target test needs a host grant unavailable to the remote runner"),
            "remote_test_worker_plan")
    compare("remote_test_worker_plan", b"\1\0\0\1\1" + fields(x86) + b"\1" + words(4) + words(1)
            + fields(b"data", b"/tmp/snap/fixtures/data") + words(2)
            + b"\0" + fields(b"ReadOnlyDir=data") + b"\1" + fields(x86))

    observe(b"\0\1" + fields(b"hirsel.hcfg") + words(0, 0) + b"\0" + words(0),
            fields(b"dry run: no file was written\n"), "request_fix")
    observe(b"\0\0" + fields(b"hirsel.hcfg") + words(1, 1) + fields(b"LANG-10", b"a.hirsel")
            + words(0) + b"\0" + words(1) + fields(b"LANG-12", b"d.hirsel") + tags(0),
            fields(b"fixed LANG-10 in a.hirsel (round 1)\nnot fixed LANG-12 in d.hirsel: needs --maybe or --placeholder\n"),
            "request_fix")

    for inp, out in (
        (b"\0" + fields(b"build") + tags(115), b"\1"), (b"\0" + fields(b"image") + tags(115), b"\0"),
        (b"\1\1\1\0", tags(1) + fields(b"--profile-front needs the front-observer release compiler")),
        (b"\3" + fields(b"build") + _opt_field(b"module"), tags(0) + b"\2"), (b"\x0d\0\1\0\1\0", tags(0) + b"\0" + fields(b"sdk/compute")),
        (b"\3" + fields(b"sdk swift") + _opt_field(b"exe"), tags(1) + fields(b"sdk swift refuses --emit")), (b"\x0c\1\0\1", tags(1) + fields(b"sdk swift --state requires --product compute")),
        (b"\x0c\0" + _opt_field(b"place") + b"\1", tags(1) + fields(b"--product place builds native code; a wasm32 target or --emit wasm builds --product compute")),
        (b"\x0d" + _opt_field(b"staticlib") + b"\2" + _opt_field(b"x86_64-unknown-linux-gnu") + b"\0\1", tags(0) + b"\1" + fields(b"compute")),
    ):
        observe(inp, out, "request_output_plan")

    sim_kinds = (b"Clock", b"Random", b"Telemetry", b"Net", b"Dir", b"Env", b"Tasks")
    sim_params = b"".join(fields(k) + words(1 << i) + fields(f"p{i}".encode()) + b"\0"
                          for i, k in enumerate(sim_kinds))
    compare("sim_boundary", b"\0\1\0\0\0" + words(192) + bytes(6) + fields(b"SEED")
            + _str_list(b"SEED", b"") + words(0) + words(len(sim_kinds)) + sim_params)
    observe(b"\1" + words(1) + fields(b"iface") + b"\1" + _str_list(), tags(0), "sim_boundary")
    observe(b"\1" + words(1) + fields(b"iface") + b"\0" + _str_list(b"native", b"iface", b"native"),
            tags(1) + fields(b"SimForeign: `--sim` refuses native foreign call(s): iface, native. "
                             b"Only contained Wasm foreign modules are admitted under deterministic simulation."),
            "sim_boundary")

    def st_req(kind, pkg, names, lim):
        body = b"".join(_cstr(n) + _cstr(b"\xff") for n in names)
        return bytes([kind]) + words(lim) + _cstr(pkg) + tags(0, 0, len(names)) + body + tags(0)

    observe(st_req(0, b".", (b"a-b", b"a/b", b"a/bb"), 3), b"\0", "source_tree")
    observe(st_req(0, b".", (b"a-b", b"a/b", b"a"), 3),
            b"source tree: a file path is also a directory", "source_tree")
    root_digest = b"0123456789abcdef" * 2
    observe(b"\2" + _cstr(b"--frozen") + tags(1) + root_digest + root_digest + _cstr(b"one") + _cstr(b"archive"),
            b"\0", "source_tree")

    observe(bytes(33), words(0), "std_partition")
    part_units = (words(0, 7) + b"\1\0\1" + words(1) + tags(1)
                  + words(0, 4) + b"\1\0\1" + words(1) + tags(2)
                  + words(0, 6) + b"\0\0\1" + words(1) + tags(1))
    compare("std_partition", b"\1" + words(10, 100, 100, 3) + part_units)

    observe(fields(b"Consistent") + words(3, 0, 0, 2, 0, 0, 0),
            b'{"verdict":"Consistent","sealed":3,"opaque":0,"pruned":0,"blobs":2,"violations":[],"unproven":[],"gaps":[]}',
            "tape_report")
    observe(fields(b"Incomplete") + words(3, 0, 0, 2, 0, 1)
            + fields(b"lost\nsend", b"UnmatchedTake", b'a"b') + words(10, 11) + fields(b"c\\d") + words(12, 1)
            + fields(b"short", b"Truncated", b"c\\d") + tags(4) + words(5),
            b'{"verdict":"Incomplete","sealed":3,"opaque":0,"pruned":0,"blobs":2,"violations":[],'
            b'"unproven":[{"kind":"UnmatchedTake","message":"lost\\nsend","receiver":"a\\"b","take_frame":10,'
            b'"conn":11,"sender":"c\\\\d","send_seq":12}],'
            b'"gaps":[{"kind":"Truncated","message":"short","unit":"c\\\\d","stream":4,"frame":5}]}',
            "tape_report")

    compare("test_selection", b"\0" + words(2) + b"\1" + words(2) + b"\0" + words(100))
    observe(b"\2\1" + fields(b"app@1") + _str_list(b"app@1/m/alpha") + words(1)
            + fields(b"dep@2/m/gamma", b"dep@2") + _str_list() + _str_list(b"dep@2/m/gamma"),
            tags(1) + fields(b'--exact "dep@2/m/gamma": that test belongs to dep@2, not to the tested package app@1'),
            "test_selection")
    observe(b"\5\0\1\0\0\0" + _str_list(b"core@1/core/Dir", b"core@1/core/Clock"), tags(0) + b"\0", "test_selection")
    observe(b"\5\0\1\0\0\0" + _str_list(b"core@1/core/Exec"), tags(0) + b"\1", "test_selection")

    observe(b"\1" + fields(b"app@1/m/t") + b"\0" + fields(b"direct") + b"\0\0\0",
            tags(0) + fields(b"app@1/m/t", b'{"definition":"app@1/m/t","passed":false,"not_run":true,"engine":"direct"}'),
            "test_session_row")
    observe(b"\0\0\0\0\0\0\0\1" + tags(102) + b"\0" + fields(b"") + b"\2" + words(0) + fields(b"SimOutsideWait"),
            tags(0) + fields(b'{"kind":"incomplete","site":null,"detail":"SimOutsideWait"}'),
            "test_session_row")

    observe(b"\1\0sealed: 2 of 3 units; opaque: 1\n",
            b'["Sealed",true,{"verdict":{"kind":"Sealed","sealed":2,"total":3,"opaque":1,"pruned":0}}]',
            "tape_verdict")
    observe(b"\0\1Corrupt at 2 in root\nbuild differs\n",
            b'["Build",false,{"verdict":{"kind":"Refused","reason":"build"}}]',
            "tape_verdict")

    observe(tags(0, 2) + _cstr(b"Clock") + _cstr(b'Dir=a"b') + tags(1) + _cstr(b"Net\n"),
            b'["+ Clock","+ Dir=a\\"b","- Net\\n"]', "operator_preview")
    compare("operator_preview", tags(4, 2, 2) + _cstr(b"*.example.org") + tags(0)
            + _cstr(b"www.example.org") + tags(1, 0) + tags(2, 12) + tags(0, 1))

    sample_digest = "0123456789abcdef" * 4
    sample_host = "host/00000000000000000000000000000001/abcdef0123456789abcdef0123456789"
    deploy_plan = {
        "op": "parse", "v": 2,
        "reply": {
            "v": 2, "exit": 0, "contract": "plan", "command": "deploy",
            "outcome": {"kind": "Planned", "effect": "none"},
            "operation": {"id": sample_host, "authority": "00000000000000000000000000000001"},
            "result": {
                "domain": "hirsel.host.deploy.plan.v2", "plan_digest": sample_digest, "recovery": None,
                "facts": {"triggers": {"rows": [
                    {"class": "held", "path": "orders/sync"},
                    {"class": "auto", "path": "orders/skip"},
                    {"class": "held", "path": "orders/send"},
                ]}},
            },
        },
    }
    compare("saved_plan", document(deploy_plan))
    observe(document({"op": "parse", "v": 2, "reply": {"v": 1}}),
            b'{"ok":false,"unsupported_version":true,"field":"","message":"expected a v2 plan reply"}', "saved_plan")

    compare("dns_providers", b"\0" + fields(b"https://api.cloudflare.com/client/v4/", b"zone/1", b"tok",
            b"*.app.example", b"A", b"203.0.113.10") + tags(120) + b"\0")
    observe(b"\0" + fields(b"http://api.cloudflare.com/client/v4", b"z1", b"t", b"a.example", b"A", b"1.2.3.4")
            + tags(60) + b"\0",
            b"\1plain HTTP DNS endpoints are permitted on loopback only", "dns_providers")
    observe(b"\2" + fields(b"POST dns_records") + b"\1" + struct.pack("<H", 401)
            + fields(b'{"success":false,"errors":[{"code":9109,"message":"Invalid access token"},{"code":1000}]}'),
            b"\1Cloudflare POST dns_records refused with HTTP 401: 9109 (Invalid access token); 1000", "dns_providers")
    compare("dns_providers", b"\3" + fields(b"https://route53.amazonaws.com", b"/hostedzone/Z123456",
            b"AKIAEXAMPLE", b"secret-key", b"*.app.example", b"A", b"203.0.113.5") + tags(300) + words(1709210096))
    observe(b"\6" + words(2) + fields(b" App.Example.org. ", b"app.example.org") + b"\1"
            + fields(b"2001:DB8::1, 203.0.113.10") + b"\1" + fields(b"+60"),
            b"\0" + words(1) + fields(b"app.example.org") + words(2)
            + fields(b"A", b"203.0.113.10", b"AAAA", b"2001:db8::1") + b"\1" + tags(60), "dns_providers")
    observe(b"\6" + words(1) + fields(b"203.0.113.1") + b"\1" + fields(b"203.0.113.1") + b"\0",
            b'\1front DNS name "203.0.113.1" must be a hostname, not an IP address', "dns_providers")
    observe(b"\6" + words(1) + fields("bad\u200b.example".encode()) + b"\1" + fields(b"203.0.113.1") + b"\0",
            b'\1invalid front DNS name: "bad\\u{200b}.example"', "dns_providers")
    observe(b"\6" + words(1) + fields(b"app.example") + b"\1" + fields(b"203.0.113.1") + b"\1" + fields(b"86401"),
            b"\1invalid --ttl 86401: expected 1..=86400 seconds", "dns_providers")
    zones = words(2) + fields(b"example.org") + b"\0" + fields(b"app.example.org.") + b"\1"
    observe(b"\7" + fields(b"svc.app.example.org") + b"\0" + zones + b"\0" + b"\0",
            b"\0" + words(1) + tags(60) + b"\0", "dns_providers")
    observe(b"\7" + fields(b"svc.app.example.org") + b"\0" + zones + b"\0" + b"\1",
            b"\1Route 53 does not support --proxied", "dns_providers")
    compare("dns_grant", b"\0" + tags(2) + words(7) + _cstr(b"app") + tags(0) + _cstr(b"zone-1")
            + words(9) + _cstr(b"api") + tags(1) + _cstr(b"Z123"))
    compare("dns_grant", b"\1" + _cstr(b"example.org") + words(3) + _cstr(b"edge") + tags(0) + _cstr(b"zone-1")
            + tags(2) + words(1) + tags(2) + _cstr(b"203.0.113.10") + _cstr(b"2001:db8::1") + words(2) + tags(0))
    observe(b"\2" + tags(0) + _cstr(b"") + b"\0" + _cstr(b"CF_TOKEN") + b"\0",
            b"\1incomplete DNS provider coordinates", "dns_grant")
    certs = (_cstr(b"cf") + tags(0) + _cstr(b"zone-1") + b"\0" + _cstr(b"CF_TOKEN") + b"\0"
             + _cstr(b"r53") + tags(1) + _cstr(b"Z9") + _cstr(b"AKIA X") + b"\1" + _cstr(b"/run/key") + b"\0")
    observe(b"\3" + tags(1) + _cstr(b"https://acme.example/dir") + tags(1) + _cstr(b"mailto:ops@example.org")
            + tags(2) + certs, b"\1host.certs.dns: r53: Route 53 access key id contains whitespace", "dns_grant")
    observe(b"\3" + tags(1) + _cstr("https://acme.example/\u3000dir".encode()) + tags(0) + tags(0),
            b"\1host.certs.directory requires an HTTPS directory URL", "dns_grant")
    observe(b"\4" + _cstr(b"AKIA\x7f"), b"\1access key id contains a control byte", "dns_grant")

    policy = (b"\1" + fields(b"/api") + tags(1) + words(2) + fields(b"GET", b"POST") + b"\1"
              + b"\1" + words(1) + fields(b"10.0.0.0/8", b"x-forwarded-for")
              + b"\1" + words(100, 1000, 20, 4096) + b"\1" + words(64) + b"\0" + b"\1" + words(5000)
              + words(1) + fields(b"x-frame-options", b"DENY") + b"\1")
    compare("edge_policy", words(2) + policy + b"\0" + tags(0) + words(0) + bytes(6) + words(0) + b"\0")

    sites = (tags(2) + _cstr(b"example.org") + _cstr(b"/") + _cstr(b"example.org") + _cstr(b"/api/")
             + tags(1) + _cstr(b"example.org") + _cstr(b"/api/admin"))
    for target, reply in ((b"/api/users?x=1", tags(0) + words(1)), (b"/apix", tags(0) + words(0)),
                          (b"/api/admin/keys", tags(1) + struct.pack("<H", 404)),
                          (b"/place/x", tags(1) + struct.pack("<H", 404))):
        observe(b"\0" + sites + _cstr(b"Example.org:8080") + _cstr(target), reply, "dev_front")
    observe(b"\0" + sites + _cstr(b"other.org") + _cstr(b"/"), tags(1) + struct.pack("<H", 421), "dev_front")
    compare("dev_front", b"\1" + tags(1) + _cstr(b"localhost") + _cstr(b"/") + tags(0)
            + _cstr(b"GET /index.html HTTP/1.1\r\nHost: localhost:3000\r\nContent-Length: 0\r\n\r\n"))
    observe(b"\2" + _cstr(b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n"),
            tags(1) + struct.pack("<H", 101), "dev_front")
    observe(b"\3" + _cstr(b"1a;ext=1\r\n"), tags(1) + words(26), "dev_front")
    observe(b"\3" + _cstr(b"0\r\n"), tags(1) + words(0), "dev_front")
    ready = document({"channel": "hirsel.dev.ready.v1", "session": "s1", "generation": 3, "input": "main",
                       "endpoint": "http://127.0.0.1:5173"}) + b"\n"
    compare("dev_front", b"\4" + _cstr(ready))
    observe(b"\4" + _cstr(ready.replace(b"127.0.0.1", b"10.0.0.1")),
            tags(1) + _cstr(b"endpoint must be a loopback http:// or tcp:// listener"), "dev_front")
    attempt = b"0123456789abcdef" * 2
    compare("dev_front", b"\5\1" + words(1 << 20) + _cstr(
        b"PUT /v1/build-attempts/" + attempt + b" HTTP/1.1\r\nHost: builder\r\nAuthorization: Bearer t\r\n"
        b"Content-Type: application/vnd.hirsel.build.v1\r\nContent-Length: 42\r\nHirsel-Compiler: c1\r\n\r\n"))

    for name, path in (("edge-policy-schema", "core/programs/runner/edge-policy-schema.hirsel"),
                       ("http_origin", "core/std/http_origin.hirsel")):
        compare("operator_wire", name.encode() + b"\n" + Path(path).read_bytes())


def check_workers(work, workers):
    # A same-size edit must not acquire the core unit's reserved names.
    sponge = Path("core/core/sha3.hirsel").read_bytes()
    altered = sponge.replace(b"FIPS 202", b"FIPS 203", 1)
    refused = subprocess.run([work / "compiler-c2", "check", f"core.sha3:{len(sponge)}"],
                             input=altered, capture_output=True)
    if (refused.returncode, refused.stdout, refused.stderr) != (
            65, b"", b"core.sha3:34:8: extension redeclares a core member\n"):
        raise SystemExit(f"unexpected SHA3 extension result: {refused}")

    for program in (work / "reference-workers", work / "published-workers"):
        unknown = subprocess.run([program, "__unknown_worker__"], input=b"", capture_output=True)
        if unknown.returncode == 0 or unknown.stdout != b"":
            raise SystemExit(f"{program.name} accepted unknown worker: {unknown}")
        malformed = _fields(*ROUTE_NAMES) + _words(1, 0)
        refused = subprocess.run([program, "internal_route"], input=malformed, capture_output=True)
        if (refused.returncode != 101 or refused.stdout
                or not refused.stderr.endswith(b"internal_route.hirsel:109:50\n")):
            raise SystemExit(f"{program.name} wrong internal argument count refusal: {refused}")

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
        for program in (work / "reference-workers", work / f"published-{group}"):
            result = subprocess.run([program, *args], input=frame, capture_output=True)
            if expected is None:
                if not result.stdout:
                    raise SystemExit(f"reference {args} produced no reply: {result}")
                expected = result.stdout
            if (result.returncode, result.stdout, result.stderr) != (0, expected, b""):
                raise SystemExit(f"{program.name} {args} for {frame[:80]!r}: expected {expected!r}, got {result}")
        comparisons += 1
        return expected

    words = _words
    fields = _fields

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

    # Exercise the unchanged worker bodies. Each reference must complete and
    # produce a reply before its bytes can be used as the Direct oracle.
    def compare(name, frame):
        observe(frame, None, name)

    observe(bytes([21, 5, 56]), words(42, 5, 48), "evaluate")
    observe(bytes([21, 4, 56]), struct.pack("<qQQ", -1, 4, 48), "evaluate")
    observe(bytes([21, 5, 7]), struct.pack("<qQQ", -2, 0, 0), "evaluate")
    observe(b"", b"\x00\x11\xff\xfe\x44", "words")
    for frame in (b"", bytes(range(136)), bytes(range(255))):
        observe(frame, hashlib.shake_256(frame).digest(160), "shake")

    observe(bytes(1952), b"\0", "ml_verify")
    observe(bytes(1952) + b"\x80" * 3309, b"\0", "ml_verify")
    observe(b'[null,"ok"]', words(512), "regions")
    exercise_workers(observe, compare)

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


def check_else_if(compiler, kit, work):
    # Exercise a late arm and the default through a self-compiled producer.
    chain = b"".join(f"if n == {i} {{ {i} }} else ".encode() for i in range(100))
    program = (b"fn classify(n: i64) -> i64 { " + chain + b"{ 1 } }\n"
               b"fn main() -> i64 { classify(99) - classify(100) - classify(56) }\n")
    image = standalone(compiler, kit, [("main", program)], [], work / "else-if")
    expect(subprocess.run([image], capture_output=True), 42, b"")


def check_list_get(driver, compiler, kit, work):
    paired_program(driver, compiler, kit, work, "list_lookup", b"""type Row { name: String, data: Bytes }
fn at(rows: List[Row], i: u64) -> Option[View[Row]] in rows noalloc {
    list.get(rows, i)
}
pub fn main() -> Result[(), Exit] {
    let xs = b"abc"
    let Some(kind) = list.get(xs, 0u64) else { fail("missing") }
    assert(kind == 97u8)
    let None = list.get(xs, 3) else { fail("end") }
    let None = list.get(xs, 18446744073709551615u64) else { fail("wrapped") }
    let mut rows: List[Row] = list.new()
    let None = at(rows, 0) else { fail("empty") }
    list.push(mut rows, Row(name: string.from("one"), data: [41u8]))
    let Some(row) = at(rows, 0) else { fail("element") }
    assert(row.name == "one" && row.data[0] == 41u8)
    assert(rows[0].name == "one")
    Error(Exit(status: 42))
}
""")


def check_codec(driver, compiler, kit, work):
    paired_program(driver, compiler, kit, work, "structural_codec", b"""type Row: codec { id: u64, note: Option[String] }
fn enc[T: codec](x: T) -> Bytes {
    let c: std.codec.Codec[T] = std.codec.of()
    let mut out: Bytes = list.new()
    let Ok(()) = std.codec.encode(c, mut out, x) else { fail("encode") }
    out
}
fn root[T: codec](want: Bytes) -> bool {
    let c: std.codec.Codec[T] = std.codec.of()
    let Ok(s) = std.codec.describe(c) else { fail("describe") }
    let r = std.codec.schema_root(s)
    if list.len(r) != list.len(want) { return false }
    for i in 0u64 .. list.len(want) {
        if r[i] != want[i] { return false }
    }
    true
}
pub fn main() -> Result[(), Exit] {
    let hi: Option[String] = Some(string.from("hi"))
    assert(enc(hi) == [1u8, 0, 0, 0, 2, 0, 0, 0, 104, 105])
    let none: Option[String] = None
    assert(enc(none) == [0u8, 0, 0, 0])
    let oc: std.codec.Codec[Option[String]] = std.codec.of()
    let Ok(Some(back)) = std.codec.decode(oc, [1u8, 0, 0, 0, 2, 0, 0, 0, 104, 105]) else { fail("option") }
    assert(back == "hi")
    let Error(Invalid(tag)) = std.codec.decode(oc, [2u8, 0, 0, 0]) else { fail("tag") }
    assert(tag == 0)
    let Error(Trailing(end)) = std.codec.decode(oc, [0u8, 0, 0, 0, 9]) else { fail("trailing") }
    assert(end == 4)
    let rows: List[(u64, String, Result[String, String])] = [(7, string.from("a"), Error(string.from("e")))]
    let wire = enc(rows)
    assert(wire == [1u8, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 97, 1, 0, 0, 0, 1, 0, 0, 0, 101])
    let lc: std.codec.Codec[List[(u64, String, Result[String, String])]] = std.codec.of()
    let Ok(again) = std.codec.decode(lc, wire) else { fail("rows") }
    assert(enc(again) == wire)
    let Error(Truncated(short)) = std.codec.decode(lc, [2u8, 0, 0, 0]) else { fail("count") }
    assert(short == 0)
    let data: Bytes = [5u8, 6]
    assert(enc(data) == [2u8, 0, 0, 0, 5, 6])
    let bc: std.codec.Codec[Bytes] = std.codec.of()
    let Error(Truncated(cut)) = std.codec.decode(bc, [3u8, 0, 0, 0, 5, 6]) else { fail("bytes") }
    assert(cut == 0)
    let ok: (Result[String, (String, String)], u8, String, bool) = (Ok(string.from("x")), 3, string.from(""), true)
    assert(enc(ok) == [0u8, 0, 0, 0, 1, 0, 0, 0, 120, 3, 0, 0, 0, 0, 1])
    let err: (Result[String, (String, String)], u8, String, bool) =
        (Error((string.from("a"), string.from("b"))), 0, string.from(""), false)
    assert(enc(err) == [1u8, 0, 0, 0, 1, 0, 0, 0, 97, 1, 0, 0, 0, 98, 0, 0, 0, 0, 0, 0])
    let tc: std.codec.Codec[(Result[String, (String, String)], u8, String, bool)] = std.codec.of()
    let Error(Invalid(flag)) = std.codec.decode(tc, [0u8, 0, 0, 0, 1, 0, 0, 0, 120, 3, 0, 0, 0, 0, 2]) else { fail("bool") }
    assert(flag == 14)
    let records: List[Row] = [Row(id: 1, note: Some(string.from("z")))]
    assert(enc(records) == [1u8, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 122])
    assert(root::[Option[String]]([16u8, 13]))
    assert(root::[Bytes]([14u8, 3]))
    assert(root::[List[u64]]([14u8, 6]))
    assert(root::[Result[String, bool]]([17u8, 13, 1]))
    assert(root::[(u8, bool)]([18u8, 2, 0, 0, 0, 3, 1]))
    assert(root::[Option[(u8, String)]]([16u8, 18, 2, 0, 0, 0, 3, 13]))
    Error(Exit(status: 42))
}
""", units=[("std.float", b"")])


def check_box(driver, compiler, kit, work):
    paired_program(driver, compiler, kit, work, "box_node", b"""resource type Note { err: Stderr } drop(n) {
    let _ = stderr.write(n.err, "cleanup\\n")
}
fn wrap(take data: Bytes) -> Box[Bytes] { box.new(take data) }
fn unwrap(take b: Box[Bytes]) -> Bytes noalloc { box.unbox(take b) }
pub fn main(err: Stderr) -> Result[(), Exit] waits {
    let Ok(Error(take cause)) = isolate(fn() {
        let _ = bound bytes 7 { drop(box.new(1u8)) }
    }) else { fail("small") }
    drop(take cause)
    let Ok(()) = (bound bytes 8 {
        let a = box.new(1u8)
        drop(take a)
        let b: Box[u64] = box.new(42)
        assert(box.unbox(take b) == 42)
        drop(box.new(2u8))
    }) else { fail("refund") }
    let Ok(Error(take cause)) = isolate(fn() {
        let _ = bound bytes 15 { drop(box.new((1u64, 2u8))) }
    }) else { fail("round") }
    drop(take cause)
    let Ok(()) = (bound bytes 16 {
        let pair = box.new((42u64, 2u8))
        let (x, y) = box.unbox(take pair)
        assert(x == 42 && y == 2)
    }) else { fail("pair") }
    let data = unwrap(wrap([42u8]))
    assert(data[0] == 42)
    let Ok(Error(take cause)) = isolate(fn() {
        let Ok(first) = Note(err: err) else { fail("first") }
        let _ = bound bytes 0 { drop(box.new(take first)) }
    }) else { fail("accepted") }
    drop(take cause)
    let Ok(last) = Note(err: err) else { fail("last") }
    let nested = box.new(box.new(take last))
    drop(take nested)
    Error(Exit(status: 42))
}
""", "Stderr", b"cleanup\ncleanup\n")
    source = b"fn main() -> i64 { let b = box.new([42i64])\n b[0] }\n"
    shell, pin = kit
    result = subprocess.run([compiler, "standalone", "--shell", str(len(shell)),
                             "--descriptor", pin, f"main:{len(source)}"],
                            input=shell + source, capture_output=True)
    expect(result, 70, b"", b"main:2:3: an element read through its Box or Arc payload is outside the native subset\n")


def check_utf8_tail(driver, compiler, kit, work):
    paired_program(driver, compiler, kit, work, "utf8_tail", b"""fn tail(data: Bytes) -> Result[(), Option[u64]] noalloc {
    let Some(head) = string.utf8_head(data[0]) else { fail("lead") }
    string.utf8_tail(head, list.len(data), fn(i: u64) -> u8 { data[i] })
}
pub fn main() -> Result[(), Exit] {
    let Ok(()) = tail([65u8]) else { fail("ascii") }
    let Ok(()) = tail([0xc2u8, 0x80]) else { fail("two") }
    let Ok(()) = tail([0xe0u8, 0xa0, 0x80]) else { fail("three") }
    let Ok(()) = tail([0xf4u8, 0x8f, 0xbf, 0xbf]) else { fail("four") }
    let Error(None) = tail([0xf0u8, 0x90, 0x80]) else { fail("short") }
    let Error(Some(1)) = tail([0xe0u8, 0x9f]) else { fail("overlong") }
    let Error(Some(1)) = tail([0xedu8, 0xa0]) else { fail("surrogate") }
    let Error(Some(1)) = tail([0xf4u8, 0x90]) else { fail("past end") }
    let Error(Some(2)) = tail([0xe1u8, 0x80, 65]) else { fail("third") }
    let Error(Some(3)) = tail([0xf0u8, 0x90, 0x80, 0xc0]) else { fail("fourth") }
    Error(Exit(status: 42))
}
""")
    std = std_sources(driver)
    units = [(f"std.{name}", (std / f"{name}.hirsel").read_bytes()) for name in ("int", "net", "uri")]
    paired_program(driver, compiler, kit, work, "uri_scalar", b"""pub fn main() -> Result[(), Exit] {
    let mut out = string.new()
    let span = std.http1.Span(start: 0, end: 9)
    let Ok(()) = std.uri.decode_text(b"%E2%82%AC", span, mut out) else { fail("scalar") }
    assert(string.as_bytes(out) == b"\\xe2\\x82\\xac")
    let Error(NotUtf8(0)) = std.uri.decode_text(b"%ED%A0%80", span, mut out) else { fail("surrogate") }
    assert(string.as_bytes(out) == b"\\xe2\\x82\\xac")
    Error(Exit(status: 42))
}
""", units=units)


def check_reader_protocol(reader):
    text = "// 猫\n// α\n".encode()
    archive = (b"\x07\x00\x06\x00\x17github.com/example/leaf\x01\x00\x00\x00\x09charge-v1"
               b"\0\0\0\0\0\x02\x10src/empty.hirsel\x01\x05empty\0"
               b"\x0esrc/one.hirsel\x01\x04leaf\x0d" + text + b"\0\0")
    check_reader_frames(reader, archive, text)
    foreign = archive[:-2] + b"\1\1\x04leaf\0"
    wasm = b"\x06m.wasm" + hashlib.sha256(b"").digest() + b"\0\0"
    for tag, binding, status in [(1, b"", 0), (3, _words(1), 0), (2, b"", 76), (3, _words(0), 76)]:
        content = foreign + bytes([tag]) + wasm + binding + b"\0"
        expect_reader(reader, reader_frame(b"\0src/one.hirsel", content, 13), status, text if status == 0 else b"")

    def exact(request, content, reply):
        expect_reader(reader, reader_frame(request, content, len(reply)), 0, reply)
        expect_reader(reader, reader_frame(request, content, len(reply) - 1), 77)

    empty = _tags(0) + _cstr(b"src/empty.hirsel") + _tags(1) + _cstr(b"empty") + _tags(0, 0)
    leaf = _tags(1) + _cstr(b"src/one.hirsel") + _tags(1) + _cstr(b"leaf")
    member = leaf + _tags(13, 2)
    sidebar = _tags(2, 2) + empty + member
    exact(b"\2" + _words(0), archive, sidebar)
    exact(b"\3" + _words(0, 1) + b"src/one.hirsel", archive, sidebar + member + _tags(0, 0) + _cstr(text))

    source = b"// hi\npub fn answer() -> u8 { 42 }\n"
    indexed = archive.replace(b"\x0d" + text, bytes([len(source)]) + source)
    budget = [2, len(source), len(source), 2, len(source) - 7, 1]
    reply = (_tags(2) + empty + _cstr(b"") + _tags(0) + leaf + _tags(len(source), 2) + _cstr(source)
             + _tags(1) + b"\0" + _cstr(b"answer") + _tags(6))
    exact(b"\1" + _words(*budget), indexed, reply)
    for i, status in enumerate((78, 79, 80, 82, 81, 83)):
        short = budget.copy()
        short[i] -= 1
        expect_reader(reader, reader_frame(b"\1" + _words(*short), indexed, len(reply)), status)


def run():

    require_bwrap()
    with tempfile.TemporaryDirectory() as work:
        work = Path(work).resolve()
        compiler = build_compiler(work)
        driver = Path(os.environ["HIRSEL_PREPARED_INSTALL"]).resolve() / "hirsel"
        worker_reference(driver, work)
        workers = worker_units(work, Path.cwd(), check_worker_inventory)
        kit = registered_shell(work)
        check_source_map(compiler, kit, work)
        check_capabilities(compiler, kit, work)
        check_uncaught(driver, compiler, kit, work)
        check_list_get(driver, compiler, kit, work)
        check_codec(driver, compiler, kit, work)
        check_box(driver, compiler, kit, work)
        check_utf8_tail(driver, compiler, kit, work)
        check_data_decode(compiler, kit, work)
        check_process(compiler, kit, work)
        c2 = check_self_compiled(compiler, kit, work)
        check_else_if(c2, kit, work)
        reader = source_reader(c2, kit, work)
        check_reader_protocol(reader)
        check_source_pin(c2, kit, work, reader)
        publish_workers(c2, kit, work, root=Path.cwd(), layout=standalone)
        check_workers(work, workers)
        print("registered Direct: C2 reproduces itself through the registered shell")


if __name__ == "__main__":
    run()
