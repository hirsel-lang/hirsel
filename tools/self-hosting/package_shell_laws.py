"""Direct package laws. Supply a pinned producer directory and optionally
the std directory, P9 binding, P9 digest and frozen std capture digest.
--publish-plan [NEW_FIXTURE_DIR], --publish-leased and --minimum [RECORD] use the pinned development producer.
"""

from hashlib import sha256
from pathlib import Path
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from package_capture import capture, standard_library
from package_shell_cases import dir_build_cases, ordered_key_case, prog3_error_and_default_entry_cases, suite_cases
from tools.compiler_cycle.session import load_producer
from tools.compiler_cycle.session import SessionV1Client, isolated_command


# Literal ordinary manifests and a frozen lock. The transport supplies no
# ownership, entry, source ordering, alias resolution or package identities.
FILES = {
    "hirsel.hcfg": b'pkg_v1.Workspace(members: ["lib", "app"])\n',
    "hirsel.lock": b'''// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("local/app@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "app",
            ),
            edges: ["local/math@1"],
        )),
        ("local/math@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "lib",
            ),
            edges: [],
        )),
    ],
)
''',
    "app/hirsel.hcfg": b'''pkg_v1.Package(
    name: "local/app", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("entry.hirsel", "app.start"), ("other.hirsel", "app.start"), ("main.hirsel", "main")],
    dependencies: [
        ("answer", Path(package: "local/math", major: 1, path: "../lib", authority: [])),
        ("same", Path(package: "local/math", major: 1, path: "../lib", authority: [])),
    ],
    program: Some(Program(module: Some("app.start"), function: Some("run"), grants: Some([]))),
)
''',
    "lib/hirsel.hcfg": b'''pkg_v1.Package(
    name: "local/math", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("lib.hirsel", "math")], dependencies: [],
)
''',
    "app/entry.hirsel": b'pub fn run() -> Result[(), Exit] { Error(Exit(status: value())) }\n',
    "app/other.hirsel": b'''fn value() -> u8 { answer.code(same.make()) }
pub fn other() -> Result[(), Exit] { Error(Exit(status: 39)) }
''',
    "app/main.hirsel": b'pub fn main() -> Result[(), Exit] { Error(Exit(status: 38)) }\n',
    "lib/lib.hirsel": b'''pub type Number { n: u8 }
pub fn make() -> Number { Number(n: 41) }
pub fn code(x: Number) -> u8 { x.n }
''',
}


def change(path, before, after):
    assert before in FILES[path]
    return capture({**FILES, path: FILES[path].replace(before, after)})


def plan(cmd, files, *, member="app", pin=None, error=None):
    data = capture(files)
    result = subprocess.run([*cmd, "capture-paths", "--package", member, pin or sha256(data).hexdigest()],
                            input=data, capture_output=True)
    if error is not None:
        assert (result.returncode, result.stdout, result.stderr) == (65, b"", error + b"\n"), result
    else:
        assert result.returncode == 0 and not result.stderr, result
        return result.stdout


def planning(cmd):
    root = {"hirsel.hcfg": FILES["hirsel.hcfg"]}
    manifests = plan(cmd, root)
    assert manifests == b"manifests\nhirsel.lock\napp/hirsel.hcfg\nlib/hirsel.hcfg\n"
    files = dict(root)
    for path in manifests.decode().splitlines()[1:]:
        files[path] = FILES[path]
    sources = plan(cmd, files)
    assert sources == b"sources\napp/entry.hirsel\napp/main.hirsel\napp/other.hirsel\nlib/lib.hirsel\n"
    plan(cmd, root, pin="0" * 64, error=b"capture digest mismatch")
    plan(cmd, {"hirsel.hcfg": b'pkg_v1.Workspace(members: ["app", "../lib"])'},
         error=b"hirsel.hcfg:1: expected direct member directory")
    plan(cmd, {"hirsel.hcfg": b'pkg_v1.Workspace(members: ["app", "app"])'},
         error=b"hirsel.hcfg:1: duplicate member directory")
    plan(cmd, {**files, "hirsel.lock": b""}, error=b"hirsel.lock:1: frozen member lock mismatch")
    plan(cmd, {**files, "lib/hirsel.hcfg": files["lib/hirsel.hcfg"].replace(b"lib.hirsel", b"../lib.hirsel")},
         error=b"lib/hirsel.hcfg:1: expected a direct member source file")
    plan(cmd, {**files, "unlisted": b""}, error=b"unclaimed captured file")
    for path in sources.decode().splitlines()[1:]:
        files[path] = FILES[path]
    assert files == FILES
    # Genuine pkg_v1.Package at the supplied root with member ".".
    plan(cmd, {k: v for k, v in files.items() if k.endswith((".hcfg", ".lock"))},
         member=".", error=b"hirsel.hcfg:1: missing selected member")
    plan(cmd, {"hirsel.hcfg": b'pkg_v1.Workspace(members: ["."])'},
         error=b"hirsel.hcfg:1: expected direct member directory")
    pkg_cfg = FILES["lib/hirsel.hcfg"].replace(b'lib.hirsel', b'main.hirsel')
    pkg_lock = b'''// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("local/math@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: ".",
            ),
            edges: [],
        )),
    ],
)
'''
    assert plan(cmd, {"hirsel.hcfg": pkg_cfg}, member=".") == b"manifests\nhirsel.lock\n"
    assert plan(cmd, {"hirsel.hcfg": pkg_cfg, "hirsel.lock": pkg_lock}, member=".") == b"sources\nmain.hirsel\n"
    plan(cmd, {"hirsel.hcfg": pkg_cfg, "hirsel.lock": pkg_lock, "./hirsel.hcfg": pkg_cfg},
         member=".", error=b"unclaimed captured file")
    plan(cmd, {"hirsel.hcfg": pkg_cfg, "hirsel.lock": pkg_lock},
         member="other", error=b"hirsel.hcfg:1: missing selected member")
    plan(cmd, {"hirsel.hcfg": pkg_cfg, "hirsel.lock": b""},
         member=".", error=b"hirsel.lock:1: frozen member lock mismatch")
    plan(cmd, {
        "hirsel.hcfg": pkg_cfg.replace(b"dependencies: []", b'dependencies: [("x", Path(package: "local/x", major: 1, path: "../x", authority: []))]'),
        "hirsel.lock": pkg_lock,
    }, member=".", error=b"hirsel.lock:1: missing frozen dependency local/x@1")
    return capture(files)


def exercise(compiler, kit, standard=None):
    shell, descriptor = kit
    cmd = isolated_command(compiler)
    client = SessionV1Client(cmd, cwd=str(compiler.parent), env={"LC_ALL": "C"})

    def request(label, data, *, mode="standalone", pin=None, refuse=None, status=65, desc=descriptor,
                library=None, member="app", flags=()):
        args = ("--package", member, pin or sha256(data).hexdigest())
        if library is not None:
            raw, std_pin = library
            args += ("--std", str(len(raw)), std_pin)
            data = raw + data
        if mode in ("standalone", "test") and "--list" not in flags:
            args += ("--shell", str(len(shell)), "--descriptor", desc)
            data = shell + data
        args += flags
        warm = client.request(mode, data, args)
        fresh = subprocess.run([*cmd, mode, *args], input=data, capture_output=True)
        print(label, warm["status"], warm["meta"].get("checked"), warm["meta"].get("reused"),
              warm["meta"].get("compile"), warm["body"][:120] if warm["status"] else "", flush=True)
        assert fresh.returncode == warm["status"] == (status if refuse else 0), fresh.stderr[:300]
        if refuse:
            assert not fresh.stdout and refuse in fresh.stderr and warm["body"] == fresh.stderr, fresh.stderr
        else:
            assert not fresh.stderr and fresh.stdout == warm["body"]
        return warm

    def execute(label, capture_bytes, expected, library=None):
        reply = request(label, capture_bytes, library=library)
        with tempfile.TemporaryDirectory() as tmp:
            image = Path(tmp) / "program"
            image.write_bytes(reply["body"])
            image.chmod(0o500)
            run = subprocess.run(isolated_command(image), capture_output=True)
            assert run.returncode == expected and not run.stdout and not run.stderr, run
        return reply

    try:
        base = planning(cmd)
        edit = change("lib/lib.hirsel", b"41", b"42")
        mismatch = (b"lib/lib.hirsel:2:37-42: LANG-11 expected `u8`, found `bool`\n"
                    b"  2 | pub fn make() -> Number { Number(n: false) }\n"
                    b"    | " + b" " * 36 + b"^~~~~\n"
                    b"  declared: bool\n  required: u8\n  hint: hirsel explain LANG-11\n")
        bad = change("lib/lib.hirsel", b"41", b"false")
        # Six source functions. Only run -> value -> make, code are reachable.
        def work(reply, checked, compiled):
            meta = reply["meta"]
            assert (meta["checked"], meta["reused"]) == (checked, 6 - checked)
            code = meta["compile"]
            assert (code["compiled"], code["reused"]) == (compiled, 4 - compiled)

        first = execute("cold", base, 41)
        work(first, 6, 4)
        warm = execute("unchanged", base, 41)
        work(warm, 0, 0)
        assert warm["body"] == first["body"]
        summary = b"accepted: 4 files, 7 checked definitions\n"
        assert request("check", base, mode="check")["body"] == summary
        second = execute("dependency edit", edit, 42)
        assert second["body"] != first["body"]
        work(second, 1, 1)
        request("stale pin", edit, pin=sha256(base).hexdigest(), refuse=b"capture digest")
        request("wrong member", change("lib/hirsel.hcfg", b"local/math", b"local/other"),
                refuse=b"missing frozen dependency")
        request("wrong path", change("app/hirsel.hcfg", b"../lib", b"../app"), refuse=b"wrong member path")
        request("wrong lock", change("hirsel.lock", b"local/math@1", b"local/math@2"), refuse=b"lock mismatch")
        request("missing member", capture({p: b for p, b in FILES.items() if p != "lib/hirsel.hcfg"}),
                refuse=b"missing captured file")
        request("wrong version", change("lib/hirsel.hcfg", b"1.0.0", b"1.0.1"), refuse=b"lock mismatch")
        request("missing source", capture({p: b for p, b in FILES.items() if p != "lib/lib.hirsel"}),
                refuse=b"missing captured file")
        request("no lock", capture({p: b for p, b in FILES.items() if p != "hirsel.lock"}),
                refuse=b"missing captured file")
        request("duplicate path", base + base, refuse=b"duplicate capture path")
        request("short file", base[:-1], refuse=b"short capture field")
        cycle = dict(FILES)
        cycle["hirsel.lock"] = cycle["hirsel.lock"].replace(b'edges: []', b'edges: ["local/app@1"]')
        cycle["lib/hirsel.hcfg"] = cycle["lib/hirsel.hcfg"].replace(
            b'dependencies: []',
            b'dependencies: [("back", Path(package: "local/app", major: 1, path: "../app", authority: []))]')
        request("cycle", capture(cycle), refuse=b"member dependency cycle")
        request("bad descriptor", edit, desc="0" * 64, status=70, refuse=b"layout refused")
        request("private", change("lib/lib.hirsel", b"pub fn code", b"pkg fn code"), refuse=b"app/other.hirsel")
        assert request("broken", bad, refuse=mismatch)["body"] == mismatch
        repaired = execute("repaired", edit, 42)
        work(repaired, 0, 0)
        assert repaired["body"] == second["body"]
        assert execute("revert", base, 41)["body"] == first["body"]
        switched = execute("entry only", change("app/hirsel.hcfg", b'"run"', b'"other"'), 39)
        assert switched["meta"]["checked"] == 2
        default = change("app/hirsel.hcfg", b'module: Some("app.start"), function: Some("run"), ', b'')
        assert execute("default", default, 38)["meta"]["checked"] == 2
        request("authority", change("app/hirsel.hcfg", b"authority: []", b"authority: [Net]"),
                refuse=b"unsupported member capability")
        request("grant", change("app/hirsel.hcfg", b"grants: Some([])", b"grants: Some([Stdout])"),
                refuse=b"do not match declared stream grants")
        request("missing entry", change("app/hirsel.hcfg", b'"run"', b'"missing"'), refuse=b"missing program entry")
        request("no target", change("lib/lib.hirsel", b"41", b"target.arch"), refuse=b"lib/lib.hirsel")
        request("ungranted check", change("app/entry.hirsel", b"run()", b"run(out: Stdout)"),
                mode="check", refuse=b"do not match declared stream grants")
        request("ungranted", change("app/entry.hirsel", b"run()", b"run(out: Stdout)"),
                refuse=b"do not match declared stream grants")
        request("hidden capability", change("lib/lib.hirsel", b"pub type Number",
                b"fn unused(out: Stdout) {}\npub type Number"), refuse=b"member capability")
        streams = dict(FILES)
        config = "app/hirsel.hcfg"
        streams[config] = streams[config].replace(b"grants: Some([])", b"grants: Some([Stdin, Stdout, Stderr])")
        streams["app/entry.hirsel"] = streams["app/entry.hirsel"].replace(
            b"run()", b"run(a: Args, input: Stdin, out: Stdout, err: Stderr)")
        connected = execute("declared streams", capture(streams), 41)
        for label, grants, reason in [
            ("missing stream", b"Stdin, Stdout", b"do not match declared"),
            ("duplicate stream", b"Stdin, Stdin, Stdout, Stderr", b"duplicate member capability"),
            ("foreign grant", b"Stdin, Stdout, Stderr, Clock", b"unsupported member capability"),
        ]:
            changed = streams[config].replace(b"Stdin, Stdout, Stderr", grants)
            request(label, capture({**streams, config: changed}), refuse=reason)
        authority = b"pub fn leak(out: Stdout) waits { let _ = stdout.write(out, \"text\") }\n"
        request("dependency cannot inherit streams", capture({
            **streams, "lib/lib.hirsel": streams["lib/lib.hirsel"] + authority,
        }), refuse=b"member capability")
        recovered = execute("restore streams", capture(streams), 41)
        assert recovered["body"] == connected["body"] and recovered["meta"]["checked"] == 0
        request("foreign file", capture({**FILES, "lib/extra.hirsel": b""}), refuse=b"unclaimed captured file")
        assert execute("restore", base, 41)["body"] == first["body"]

        request("library cannot emit", base, member="lib", refuse=b"missing member program")
        checked = request("library", base, mode="check", member="lib")
        assert checked["body"] == b"accepted: 1 files, 3 checked definitions\n"
        assert request("library broken", bad, mode="check", member="lib", refuse=mismatch)["body"] == mismatch
        shifted = FILES["lib/lib.hirsel"].replace(b"Number(n: 41", b"\n\tNumber(n: false")
        shifted = shifted.replace(b"\n", b"\r\n")
        request("CRLF tab site", capture({**FILES, "lib/lib.hirsel": shifted}), mode="check",
                refuse=b"lib/lib.hirsel:3:12-17: LANG-11 expected `u8`, found `bool`\n"
                       b"  3 |     Number(n: false) }\n    |               ^~~~~\n")
        # Per packages.md §11 a library signature grants nothing; checking `lib` directly accepts
        # explicit capability parameters, while binding `lib` with `authority: []` still refuses it.
        carried_lib = change("lib/lib.hirsel", b"pub type Number",
                             b"fn unused(out: Stdout) {}\npub fn peek(d: Dir) {}\npub type Number")
        request("library carried stream", carried_lib, mode="check", member="lib")
        request("library carried stream refused via empty dep edge", carried_lib, mode="check",
                refuse=b"member capability")
        assert request("library repair", base, mode="check", member="lib")["body"] == checked["body"]

        # MEM-24 pays the initial 288 bytes before entry. Only the limit
        # changes on this warm transition. The start member must change.
        bounded = dict(FILES)
        bounded["app/entry.hirsel"] = b"""pub fn run() -> Result[(), Exit] {
    let Ok(value) = (bound bytes 64 { 41u8 }) else { return Error(Exit(status: 42)) }
    Error(Exit(status: value))
}
"""

        def root(n):
            build = f"    build: Some(Build(root_limit: Some({n}))),\n".encode()
            return capture({**bounded, config: bounded[config].replace(b"    program:", build + b"    program:")})

        request("below startup charge", root(287), refuse=b"below entry charge")
        enough = execute("exact root", root(352), 41)
        short = execute("one byte short", root(351), 42)
        assert short["body"] != enough["body"] and short["meta"]["compile"]["compiled"] == 0
        assert execute("restore root", root(352), 41)["body"] == enough["body"]

        # MEM-34: lib's manifest bounds lib's constants. Each warm transition changes only that
        # manifest, so a refusal follows a warm hit on the same sources. count(1000) takes 1,002
        # steps (the entry, the call and 1,000 back edges) and two activations.
        counted = dict(FILES)
        lib = "lib/hirsel.hcfg"
        counted["lib/lib.hirsel"] = FILES["lib/lib.hirsel"].replace(b"Number(n: 41)", b"Number(n: int.narrow(SMALL - 959))") + (
            b"fn count(n: u64) -> u64 { let mut i: u64 = 0; while i < n { i += 1 }; i }\n"
            b"const SMALL: u64 = count(1000)\n")

        def budget(fields, files=counted):
            limits = f"    comptime: Some(Comptime({fields})),\n    sources:".encode()
            return capture({**files, lib: files[lib].replace(b"    sources:", limits)})

        plain = execute("default budget", capture(counted), 41)
        explicit = "steps: 16777216, bytes: 67108864, activations: 4096, package_steps: 33554432"
        assert execute("explicit defaults", budget(explicit), 41)["body"] == plain["body"]
        assert execute("exact steps", budget("steps: 1002"), 41)["body"] == plain["body"]
        request("one step short", budget("steps: 1001"), refuse=b"(OutOfTime, MEM-34, steps=1001)")
        request("library one step short", budget("steps: 1001"), mode="check", member="lib",
                refuse=b"(OutOfTime, MEM-34, steps=1001)")
        request("zero steps", budget("steps: 0"), refuse=b"(OutOfTime, MEM-34, steps=0)")
        assert execute("zero steps, no computed constant", budget("steps: 0", FILES), 41)["body"] == first["body"]
        assert execute("exact activations", budget("activations: 2"), 41)["body"] == plain["body"]
        request("one activation short", budget("activations: 1"), refuse=b"(Activations, MEM-34, activations=1)")
        assert execute("exact package steps", budget("package_steps: 1002"), 41)["body"] == plain["body"]
        request("package one step short", budget("package_steps: 1001"), refuse=b"package_steps=1001)")
        request("activations past u32", budget("activations: 4294967296"), refuse=b"invalid unsigned integer")
        request("unknown budget field", budget("seconds: 1"), refuse=b"unsupported package field")
        request("not a budget", capture({**counted, lib: counted[lib].replace(
            b"    sources:", b"    comptime: Some(Build(steps: 1)),\n    sources:")}), refuse=b"expected Comptime")
        assert execute("restore budget", capture(counted), 41)["meta"]["checked"] == 0

        # A disconnected member still binds the production lock. Its sources
        # and the application's test-only bindings never enter this program.
        wide = dict(FILES)
        wide["hirsel.hcfg"] = b'pkg_v1.Workspace(members: ["lib", "more-tools", "app"])\n'
        wide["more-tools/hirsel.hcfg"] = b"""pkg_v1.Package(
    name: "example.org/more", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [("util.hirsel", "util")],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
)
"""
        wide["more-tools/util.hirsel"] = b'pub fn value() -> u8 { 6 }\n'
        wide[config] = wide[config].replace(b'    program:', b"""    tests: Some(Tests(
        dependencies: Some([("util", Path(package: "example.org/more", major: 1,
            path: "../more-tools", authority: []))]), grants: [], runs: [],
    )),
    program:""")
        request("incomplete lock", capture(wide), refuse=b"lock mismatch")
        wide["hirsel.lock"] = wide["hirsel.lock"].replace(b'    packages: [\n', b'''    packages: [
        ("example.org/more@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "more-tools",
            ),
            edges: ["std@1"],
        )),
''').replace(b'    ],\n)\n', b'''        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
    ],
)
''')
        paths = b"app/entry.hirsel\napp/main.hirsel\napp/other.hirsel\nlib/lib.hirsel\nmore-tools/util.hirsel\n"
        sibling = "more-tools/hirsel.hcfg"
        wide[sibling] = wide[sibling].replace(
            b"    sources:", b'    program: Some(Program(grants: Some([Stdin, Stdout, Stderr, Dir("."), Compiler]))),\n    sources:')
        assert plan(cmd, {p: b for p, b in wide.items() if not p.endswith(".hirsel")}) == b"sources\n" + paths
        assert execute("separate toolchain member", capture(wide), 41)["body"] == first["body"]
        request("malformed sibling grant", capture({**wide, sibling: wide[sibling].replace(b'Dir(".")', b'Dir("")')}),
                refuse=b"invalid directory grant")
        installed = {**wide, sibling: wide[sibling].replace(b'Dir(".")', b'Dir("."), InstalledDir("std@1")')}
        assert execute("sibling installed directory", capture(installed), 41)["body"] == first["body"]
        request("selected installed directory without param",
                change(config, b"grants: Some([])", b'grants: Some([InstalledDir("std@1")])'),
                refuse=b"do not match declared stream grants")
        request("installed directory in authority",
                change(config, b"authority: []", b'authority: [InstalledDir("std@1")]'),
                refuse=b"unsupported member capability")
        for value, reason in [(b"Compiler, Compiler", b"duplicate member capability"),
                              (b"Compiler(1)", b"unsupported member capability")]:
            request("invalid sibling " + value.decode(), capture({**wide, sibling: wide[sibling].replace(b"Compiler", value)}),
                    refuse=b"more-tools/hirsel.hcfg:1: " + reason)
        request("selected compiler", change(config, b"grants: Some([])", b"grants: Some([Compiler])"),
                refuse=b"app/hirsel.hcfg:1: unsupported member capability")
        request("compiler in authority", change(config, b"authority: []", b"authority: [Compiler]"),
                refuse=b"app/hirsel.hcfg:1: unsupported member capability")
        request("selected directory without param", change(config, b"grants: Some([])", b'grants: Some([Dir(".")])'),
                refuse=b"do not match declared stream grants")
        request("directory in authority", change(config, b"authority: []", b'authority: [Dir(".")]'),
                refuse=b"unsupported member capability")
        # Check-only and standalone admit declared Dir/ReadOnlyDir while refusing InstalledDir/absent/overbroad grants.
        dir_checked = {
            **FILES,
            config: FILES[config].replace(b"grants: Some([])", b'grants: Some([Stdin, Stdout, Stderr, Dir(".")])'),
            "app/entry.hirsel": FILES["app/entry.hirsel"].replace(
                b"run()", b"run(i: Stdin, o: Stdout, e: Stderr, root: Dir)"),
        }
        request("check selected dir", capture(dir_checked), mode="check")
        dir_build_cases(request, FILES)
        prog3_error_and_default_entry_cases(request, FILES)
        request("check undeclared dir refused", capture({
            **dir_checked, config: FILES[config].replace(b"grants: Some([])", b"grants: Some([Stdin, Stdout, Stderr])"),
        }), mode="check", refuse=b"do not match declared stream grants")
        request("check malformed dir refused", change(config, b"grants: Some([])", b'grants: Some([Dir("")])'),
                mode="check", refuse=b"invalid directory grant")
        request("check unknown cap refused", change(config, b"grants: Some([])", b"grants: Some([Clock])"),
                mode="check", refuse=b"unsupported member capability")
        lsp_dir_checked = {
            **FILES,
            config: FILES[config].replace(
                b"grants: Some([])", b'grants: Some([Stdin, Stdout, Stderr, Dir("."), InstalledDir("std@1")])'),
            "app/entry.hirsel": FILES["app/entry.hirsel"].replace(
                b"run()", b"run(i: Stdin, o: Stdout, e: Stderr, root: Dir, tools: Dir)"),
        }
        request("check selected dir + installed dir", capture(lsp_dir_checked), mode="check")
        request("standalone selected dir + installed dir", capture(lsp_dir_checked))
        request("check missing second dir binding refused", capture({
            **lsp_dir_checked, "app/entry.hirsel": dir_checked["app/entry.hirsel"],
        }), mode="check", refuse=b"do not match declared stream grants")
        request("check extra dir binding refused", capture({
            **dir_checked, "app/entry.hirsel": lsp_dir_checked["app/entry.hirsel"],
        }), mode="check", refuse=b"do not match declared stream grants")
        for bad_inst in (b"", b"/abs", b"a/../b", b"a/./b", b"a//b"):
            request("check malformed installed dir " + bad_inst.decode(),
                    change(config, b"grants: Some([])", b'grants: Some([InstalledDir("' + bad_inst + b'")])'),
                    mode="check", refuse=b"invalid directory grant")
        for dup_label, dup_grants in [
            ("dup dir", b'Dir("."), Dir(".")'),
            ("dup installed dir", b'InstalledDir("std@1"), InstalledDir("std@1")'),
            ("conflated dir + installed dir", b'Dir("."), InstalledDir(".")'),
            ("conflated dir + readonly dir", b'Dir("."), ReadOnlyDir(".")'),
            ("conflated readonly + installed dir", b'ReadOnlyDir("std@1"), InstalledDir("std@1")'),
        ]:
            request("check " + dup_label,
                    change(config, b"grants: Some([])", b"grants: Some([" + dup_grants + b"])"),
                    mode="check", refuse=b"duplicate directory grant")
        ro_dir_checked = {
            **FILES,
            config: FILES[config].replace(b"grants: Some([])", b'grants: Some([Stdin, Stdout, Stderr, ReadOnlyDir(".")])'),
            "app/entry.hirsel": dir_checked["app/entry.hirsel"],
        }
        request("check selected readonly dir", capture(ro_dir_checked), mode="check")
        request("check malformed readonly dir refused",
                change(config, b"grants: Some([])", b'grants: Some([ReadOnlyDir("")])'),
                mode="check", refuse=b"invalid directory grant")
        auth_checked = {
            **FILES,
            config: FILES[config].replace(b"authority: []", b"authority: [Stdout]"),
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b'\npub fn say(o: Stdout) waits { let _ = stdout.write(o, "x") }\n',
        }
        request("check authorized path dep", capture(auth_checked), mode="check")
        request("standalone authorized path dep", capture({
            **auth_checked,
            config: auth_checked[config].replace(b"grants: Some([])", b"grants: Some([Stdout])"),
            "app/entry.hirsel": b"pub fn run(o: Stdout) -> Result[(), Exit] waits { answer.say(o); Error(Exit(status: 41)) }\n",
        }))
        request("standalone narrower second edge not widened", capture({
            **auth_checked,
            config: FILES[config].replace(b"authority: []", b"authority: [Stdout]", 1),
        }), refuse=b"member capability unsupported")
        request("standalone path dep exceeds authority", capture({
            **auth_checked,
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b"\npub fn bad_in(i: Stdin) {}\n",
        }), refuse=b"member capability unsupported")
        request("check narrower second edge not widened", capture({
            **auth_checked,
            config: FILES[config].replace(b"authority: []", b"authority: [Stdout]", 1),
        }), mode="check", refuse=b"member capability unsupported")
        request("check path dep exceeds authority", capture({
            **auth_checked,
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b"\npub fn bad_in(i: Stdin) {}\n",
        }), mode="check", refuse=b"member capability unsupported")
        # Causes comes from pure isolate() and is not a Tasks capability; entry parameters still refuse it.
        causes_checked = {
            **FILES,
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b"\npub fn check_fail() { let _ = isolate(fn() { fail(\"x\") }); if let Ok(Error(cs)) = isolate(fn() { fail(\"y\") }) { let _ = take cs } }\n",
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] { answer.check_fail(); Error(Exit(status: 41)) }\n",
        }
        request("check isolate causes needs no Tasks grant", capture(causes_checked), mode="check")
        request("check entry Causes parameter refused", capture({
            **FILES,
            "app/entry.hirsel": b"pub fn run(c: Causes) -> Result[(), Exit] { let _ = view c; Error(Exit(status: 41)) }\n",
        }), mode="check", refuse=b"unsupported or repeated entry capability")
        # Pure memory handles (arc/box/shared/channel and nonblocking conn) are not host capabilities;
        # blocking conn.send/conn.receive and Tasks stay refused.
        arc_checked = {
            **FILES,
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b"\npub fn keep(n: u64) -> u64 { let a = arc.new(n); let b = arc.share(a); drop(take a); drop(take b); n }\n",
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] { let _ = answer.keep(41); Error(Exit(status: 41)) }\n",
        }
        request("check arc handles need no host grant", capture(arc_checked), mode="check")
        request("check channel handles need no host grant", capture({
            **FILES,
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] { let (take tx, take rx): (Sender[u64], Receiver[u64]) = channel.new(1); let tx2 = channel.sender(tx); let _ = channel.try_send(tx, 1u64); let _ = channel.try_receive(rx); drop(take tx2); Error(Exit(status: 41)) }\n",
        }), mode="check")
        request("check conn nonblocking handles need no host grant", capture({
            **FILES,
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] { let Ok((take tx, take rx)): Result[(Client[u32], Inbox[u32]), Capacity] = conn.new(1, bytes 64) else { return Error(Exit(status: 1)) }; let _ = conn.try_send(tx, 1u32); let _ = conn.try_receive(rx); Error(Exit(status: 41)) }\n",
        }), mode="check")
        request("check blocking conn.send still refused", capture({
            **FILES,
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] waits { let Ok((take tx, take rx)): Result[(Client[u32], Inbox[u32]), Capacity] = conn.new(1, bytes 64) else { return Error(Exit(status: 1)) }; let _ = conn.send(tx, 1u32); drop(take rx); Error(Exit(status: 41)) }\n",
        }), mode="check", refuse=b"member capability unsupported")
        request("check blocking conn.receive still refused", capture({
            **FILES,
            "app/entry.hirsel": b"pub fn run() -> Result[(), Exit] waits { let Ok((take tx, take rx)): Result[(Client[u32], Inbox[u32]), Capacity] = conn.new(1, bytes 64) else { return Error(Exit(status: 1)) }; let _ = conn.receive(rx); drop(take tx); Error(Exit(status: 41)) }\n",
        }), mode="check", refuse=b"member capability unsupported")
        request("check Tasks parameter in dep still refused", capture({
            **FILES,
            "lib/lib.hirsel": FILES["lib/lib.hirsel"] + b"\npub fn bad_task(t: Tasks) {}\n",
        }), mode="check", refuse=b"member capability unsupported")
        request("test-only alias", capture({
            **wide, "app/entry.hirsel": wide["app/entry.hirsel"].replace(b"value()", b"util.value()"),
        }), refuse=b"app/entry.hirsel")
        request("missing peer source", capture({p: b for p, b in wide.items() if p != "more-tools/util.hirsel"}),
                refuse=b"missing captured file")
        # Bind the actual toolchain under an alias in the selected closure.
        # The disconnected edge already established the std row in the lock.
        active = dict(wide)
        active[config] = active[config].replace(b'        ("answer",', (
            b'        ("toolkit", Toolchain(package: "std", major: 1, authority: [])),\n        ("answer",'))
        active["hirsel.lock"] = active["hirsel.lock"].replace(
            b'edges: ["local/math@1"]', b'edges: ["local/math@1", "std@1"]')
        active["app/entry.hirsel"] = b"""pub fn run() -> Result[(), Exit] {
    let digest = toolkit.sha256.hash(b"abc")
    Error(Exit(status: digest[0]))
}
"""
        assert plan(cmd, {p: b for p, b in active.items() if not p.endswith(".hirsel")}) == b"sources std@1\n" + paths
        data = capture(active)
        request("missing std", data, refuse=b"missing frozen std@1")
        request("wrong std digest", data, library=(b"x", "0" * 64), refuse=b"std capture digest")
        if standard is not None:
            lib, pin = standard
            raw = capture(lib)
            assert sha256(raw).hexdigest() == pin
            request("unused std", base, library=(raw, pin), refuse=b"unused frozen std")
            request("changed std", data, library=(raw + b"x", pin), refuse=b"std capture digest")
            incomplete = capture({k: v for k, v in lib.items() if k != "sha256.hirsel"})
            request("missing std file", data, library=(incomplete, sha256(incomplete).hexdigest()),
                    refuse=b"missing captured file")
            assert request("workspace without toolchain counts", data, mode="check", library=(raw, pin))["body"] == summary
            hashed = execute("aliased std", data, 0xba, (raw, pin))
            assert execute("reuse std", data, 0xba, (raw, pin))["meta"]["checked"] == 0
            broken = capture({**lib, "sha256.hirsel": lib["sha256.hirsel"] + b"\nfn bad() -> bool { 7u8 }\n"})
            request("changed std body", data, library=(broken, sha256(broken).hexdigest()),
                    refuse=b"std@1/sha256.hirsel")
            assert execute("repair std", data, 0xba, (raw, pin))["body"] == hashed["body"]
            ordered_key_case(execute, active, (raw, pin))
        suite_cases(request, FILES)
    finally:
        client.close()


def archive_units(repo):
    std = repo / "core/std"
    units = [("std." + p.stem.partition("-")[0], p) for p in sorted(std.glob("*.hirsel"))
             if p.stem.partition("-")[0] in {"sha256", "zstd", "zstd_encode", "crc32", "flate"}]
    return [*units, ("content", repo / "compiler/hirsel-read-source/content.hirsel"),
            ("package_archive", repo / "compiler/hirsel-read-source/archive.hirsel")]


def publication_units(repo):
    from tools.compiler_cycle.seed import guest_producer

    return [*guest_producer().units, *archive_units(repo),
            ("publish_driver", repo / "tools/self-hosting/cli_publish_driver.hirsel"),
            ("check", repo / "tools/self-hosting/cli_publish_plan.hirsel")]


def publication_component(cache, name, units, grants, limit, dest, deps=()):
    from registered_shell import standalone
    from tools.compiler_cycle import session as producer
    from tools.compiler_cycle.cache import ComponentSpec

    driver = dest.with_name("compiler")
    built = producer.cached_driver(cache, Path(__file__).resolve().parents[2] / "compiler", driver)

    def layout(seed, resolved, work):
        producer._verified_compiler(driver, built.digest)
        image = standalone(driver, seed["kit"], resolved, list(grants), work / name, limit)
        producer._verified_compiler(driver, built.digest)
        return image.read_bytes()

    spec = ComponentSpec(name, tuple(units), flags=tuple(grants), deps=(*deps, ("compiler", built.digest)))
    cache.build_component(spec, materialize=dest, mode=0o500, builder=layout)
    return dest


def publication_driver_law():
    from tools.compiler_cycle.cache import NativeBuildCache

    repo = Path(__file__).resolve().parents[2]
    units = [
        ("source.lex", repo / "compiler/hirsel-source/lex.hirsel"),
        *archive_units(repo),
        ("publish_driver", repo / "tools/self-hosting/cli_publish_driver.hirsel"),
        ("main", repo / "tools/self-hosting/cli_publish_driver_laws.hirsel"),
    ]
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        program = publication_component(cache, "publication-driver", units, (), 8 << 20, Path(tmp) / "driver")
        result = subprocess.run(isolated_command(program), env={}, capture_output=True)
        assert result.returncode == 0 and not result.stdout and not result.stderr, result
        print("checked publication driver closure, opaque history, route trust, single-member path proof and floor/diamond refusals")


def _pub_constant(name, digest):
    return f'fn {name}() -> Bytes {{ b"{"".join(f"\\x{b:02x}" for b in bytes.fromhex(digest))}" }}\n'.encode()

def _pub_metadata(owner):
    from itertools import accumulate
    return (f"fn unit_names() -> List[String] {{ [{', '.join(f'\"{n}\"' for n, _ in owner)}] }}\n"
            f"fn unit_ends() -> List[u64] {{ [{', '.join(map(str, accumulate(len(s) for _, s in owner)))}] }}\n").encode()

def _pub_bind(work, obj, sources):
    import struct
    from tools.compiler_cycle.errors import Refused
    first, end, size = struct.unpack_from("<3Q", obj)
    targets = (".Lproof_root", ".Lproof_regular", ".Lproof_dir", ".Lproof_dir")
    if not (first and first + 64 * len(targets) == end and end < size < len(obj) - 24) or obj[24 + first:24 + end] != (b"\x0f\x0b" + b"\xcc" * 62) * len(targets):
        raise Refused("invalid publication slot layout")
    (work / "program").write_bytes(obj)
    lines = [f'.incbin "program",24,{first}', *[s for t in targets for s in (f"    jmp {t}", "    .fill 59,1,0xcc")],
             f'.incbin "program",{24 + end},{size - end}', '.section .rodata,"a",@progbits', '.Lpool:', f'.incbin "program",{24 + size}']
    (work / "program.s").write_text("\n".join(lines) + "\n")
    for name, data in sources:
        (work / name).write_bytes(data)
    objs = ("prepared_entry", "checker-files-x86_64", "checker-stat-x86_64")
    for name in objs:
        subprocess.run(["as", "--64", *(["--defsym", "PUBLICATION=1"] if name == "prepared_entry" else []), "-o", name + ".o", name + ".s"], cwd=work, check=True)
    subprocess.run(["ld", "-static", "--gc-sections", "-z", "noexecstack", "-o", "cli", *(n + ".o" for n in objs)], cwd=work, check=True)
    return (work / "cli").read_bytes()


def publication_entry(repo, standard, issuer):
    sys.path.insert(0, str(repo / "compiler/hirsel-compiler"))
    from project_codec import declarations
    helpers = declarations("main", "MAX_REQUEST_BYTES parse_u64 hex_digest", repo / "compiler/hirsel-compiler")
    entry = repo / "tools/self-hosting/cli_publish_main.hirsel"
    return ("main", b"\n".join([*(h.encode() for h in helpers), _pub_constant("standard_pin", sha256(standard).hexdigest()),
                               entry.with_name("cli_publish_registry_laws.hirsel").read_bytes(),
                               issuer.read_bytes(), entry.read_bytes()]))



def publication_standard(repo):
    from tools.compiler_cycle.cache import stage_config_export
    exporter = stage_config_export(repo)
    return capture(standard_library(repo / "core/std", Path(exporter["exporter"])))


def publication_law(destination=None):
    from tools.compiler_cycle.cache import NativeBuildCache

    repo = Path(__file__).resolve().parents[2]
    standard = publication_standard(repo)
    issuer = repo / "tools/self-hosting/cli_publish_plan_laws.hirsel"
    units = [*publication_units(repo), publication_entry(repo, standard, issuer)]
    files = {path: data.replace(b"local/", b"fixture.test/") for path, data in FILES.items()}

    # packages §1 production files in byte order, default MEM-34 values, two aliases of one library.
    def field(data):
        assert len(data) < 128
        return bytes([len(data)]) + data

    def root(data):
        domain = b"hirsel.library-root.v1"
        return sha256(len(domain).to_bytes(8, "little") + domain + len(data).to_bytes(8, "little") + data).digest()

    def header(name):
        return (b"\x07\0\x06\0" + field(b"fixture.test/" + name) + b"\x01\0\0\0\x09charge-v1"
                b"\x80\x80\x80\x08\x80\x80\x80\x20\x80\x20\x80\x80\x80\x10")

    leaf = (header(b"math") + b"\0\x01\x0alib.hirsel\x01\x04math" + field(files["lib/lib.hirsel"]) + b"\0\0")
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        launch = proof_fixture(cache, work, "publication-plan", units, publication_component)

        def run(rows, mode="single"):
            raw = capture(rows)
            args = ["--package", "app", sha256(raw).hexdigest()]
            return launch(args + (["--all"] if mode == "all" else []), raw)

        raw = capture(files)
        pin = sha256(raw).hexdigest()
        args = ["--package", "app", pin]
        usage = b"expected --package MEMBER SHA256 [--std N SHA256] [--all]"
        for words, data, why in (
            (["--package", "absent", pin], raw, b"hirsel.hcfg:1: missing selected member"),
            (args + ["--offline"], raw, usage),
            (args[:-1], raw, usage),
            ([], raw, usage),
            (args, raw[:-1], b"capture digest mismatch"),
            (args, raw + raw, b"capture digest mismatch"),
            (args + ["--std", "1", "0" * 64], b"!" + raw, b"std capture digest mismatch"),
            (args + ["--std", "1", sha256(b"!").hexdigest()], b"!" + raw, b"untrusted standard library"),
        ):
            refused = launch(words, data)
            assert (refused.returncode, refused.stdout, refused.stderr) == (2, b"", why + b"\n"), refused

        with_std = args + ["--std", str(len(standard)), sha256(standard).hexdigest()]
        unused = launch(with_std, standard + raw)
        assert (unused.returncode, unused.stdout, unused.stderr) == (2, b"", b"unused frozen std@1\n"), unused

        for mode, edge in (("single", b"\x01" + root(leaf)), ("all", b"\x02" + root(leaf) + b"\0\0")):
            child = field(b"fixture.test/math") + b"\x01" + edge
            head = (header(b"app") + b"\x02\x06answer" + child + b"\x04same" + child
                    + b"\x03\x0centry.hirsel\x02\x03app\x05start" + field(files["app/entry.hirsel"])
                    + b"\x0bmain.hirsel\x01\x04main" + field(files["app/main.hirsel"])
                    + b"\x0cother.hirsel\x02\x03app\x05start" + field(files["app/other.hirsel"]) + b"\0\0")
            result = run(files, mode)
            assert result.returncode == 0 and not result.stderr, result
            data = result.stdout
            assert data[:43] == b"HIRSCLOS\x01\x06" + root(head) + b"\x02", data[:43]
            at = 43
            for digest, expected in sorted(((root(head), head), (root(leaf), leaf))):
                assert data[at:at+33] == b"\x06" + digest
                at += 33
                size = data[at]
                at += 1
                if size >= 128:
                    assert 0 < data[at] < 128
                    size = size - 128 + (data[at] << 7)
                    at += 1
                assert subprocess.check_output(["zstd", "-qd"], input=data[at:at+size]) == expected
                at += size
            assert at == len(data)

        for member, mode in (("app", "single"), ("lib", "all")):
            path = f"{member}/hirsel.hcfg"
            too_old = {**files, path: files[path].replace(b"0.6.0", b"0.5.0")}
            refused = run(too_old, mode)
            expected = (f'{path}: min_hirsel: this Hirsel writes package encoding 7, '
                        'which Hirsel 0.6.0 first reads; declare at least "0.6.0"\n')
            assert (refused.returncode, refused.stdout, refused.stderr) == (2, b"", expected.encode()), refused

        changed = {**files, "lib/lib.hirsel": files["lib/lib.hirsel"].replace(b"n: 41", b"n: 42")}
        refused = run(changed, "all")
        assert refused.returncode == 2 and not refused.stdout and (
            b"publish: lib/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/math@1: "
            b"check under v0.6.0-pre exited 2\ninvalid closure" in refused.stderr), refused
        for rows, why in (
            (changed, b"dependency fixture.test/math@1 1.0.0 has no authenticated release locator at https://fixture.test"),
            (FILES, b"local/app@1"),
            ({**files, "hirsel.lock": b""}, b"frozen member lock mismatch"),
            ({**files, "lib/lib.hirsel": b"pub fn bad() -> bool { 7u8 }"}, b"lib/lib.hirsel"),
        ):
            refused = run(rows)
            assert refused.returncode == 2 and not refused.stdout and why in refused.stderr, refused
        if destination:
            import shutil
            dest = Path(destination)
            dest.mkdir(mode=0o700)
            for image in ("proof", "checker"):
                shutil.copy2(work / image, dest / image)
            (dest / "scratch").mkdir(mode=0o700)
            (dest / "capture").write_bytes(raw)
            print("private proof", dest, *args)
        print("checked publication closure, exact and floor roots, minimum and preflight refusals and a failed dependency check")


def proof_fixture(cache, work, name, units, build):
    from cli_dev_loop import component

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"
    anchor = work / "scratch"
    anchor.mkdir(mode=0o700)
    names = "XDG_CONFIG_HOME,HIRSEL_NO_RESIDENT,HIRSEL_TOOLCHAIN,HIRSEL_COMPILER_SELECTED_BY"
    from tools.compiler_cycle.seed import package_units
    reader = [("source." + unit, path) for path, unit in package_units(repo / "compiler/hirsel-source")]
    reader.extend(archive_units(repo))
    child = component(cache, "minimum-child", [*reader, ("main", sources / "cli_publish_child.hirsel")],
                      ("--dir", ".", "--grant", f"Env={names}"), 8 << 20, work / "checker")
    pin = sha256(child.read_bytes()).hexdigest().upper()
    profile = f"minimum-{'ab'*32}:{pin}:hirsel:=check,=proof.hpkg,=--store,=compiler,=--offline:{names}:work"
    common = [("std.hex", repo / "core/std/hex.hirsel"), ("minimum", sources / "cli_publish_minimum.hirsel")]
    program = build(cache, name, [*common, *units], ("--dir", ".", "--grant", "Exec=" + profile),
                    16 << 20, work / "proof", deps=(("checker", pin.lower()),))

    def launch(args, data, wrong=False):
        image = program if wrong else child
        run = subprocess.run([*isolated_command(program)[:-2], "--dev", "/dev", "--proc", "/proc",
                              "--ro-bind", "/usr/bin/dash", "/setup", "--ro-bind", image, "/checker",
                              "--bind", anchor, "/work", "--", "/setup", "-c",
                              'cd /work && exec 3</checker 4</work && exec /candidate "$@"', "proof", *args],
                             env={}, input=data, capture_output=True)
        assert not list(anchor.iterdir())
        return run
    return launch


def publication_sources(repo, units):
    from tools.compiler_cycle.cache import _read_regular_nofollow
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.seed import package_units

    owner = [(name, _read_regular_nofollow(src) if isinstance(src, Path) else src) for name, src in units]
    library = [unit for unit in owner if unit[0] == "std.json"]
    if not library:
        return owner
    expected = [_read_regular_nofollow(path) for path, module in package_units(repo / "core/std")
                if module == "json"]
    if [src for _, src in library] != expected:
        raise Refused("publication std.json differs from its manifest inventory")
    return [unit for unit in owner if unit[0] != "std.json"] + library


def publication_library_law(repo, cache, work, owner):
    from cli_dev_loop import component
    from tools.compiler_cycle import development
    from tools.compiler_cycle.errors import Refused
    from tools.compiler_cycle.seed import guest_producer, package_units

    sys.path.insert(0, str(repo / "tools/tests"))
    import minimum_profile

    library = [("std.json", path.read_bytes()) for path, module in package_units(repo / "core/std")
               if module == "json"]
    program = publication_sources(repo, owner)
    assert publication_sources(repo, owner[:1] + library + owner[1:]) == program + library, "std.json before main"
    changed = [("std.json", library[0][1] + b"\n"), *library[1:]]
    for invalid in [library[:-1], library[::-1], changed]:
        try:
            stage_proof(cache, work, owner[:1] + invalid + owner[1:])
        except Refused as e:
            assert str(e) == "publication std.json differs from its manifest inventory", e
        else:
            raise AssertionError("unverified std.json entered publication library")
        assert not (work / "builder").exists() and not (work / "proof").exists()

    proof = minimum_profile.proof_units(repo)
    other = proof[-1][1].replace(b"pub fn main(", b"fn original(") + (
        b"\npub fn main(d: Dir, e: Exec) -> Result[(), Exit] waits { "
        b"let _ = host.open_regular(d, result.unwrap(host.component(b\"root.pub\"))) "
        b"Ok(()) }\n")
    try:
        stage_proof(cache, work, [*proof[:-1], ("main", other)], publication=True)
    except Refused as e:
        assert str(e) == "scratch view requires the verified publication entry", e
    else:
        raise AssertionError("scratch view reached an unrelated entry")
    assert not (work / "builder").exists() and not (work / "proof").exists()

    graph = publication_sources(repo, proof)
    kit = development.open_development(work)["kit"]
    raw, entry = publication_builder(graph, kit)
    law = Path(__file__).with_name("cli_publish_staging_laws.hirsel").read_bytes()
    units = [*guest_producer().units, ("main", entry + law)]
    checker = component(cache, "publication-staging", units, (), 16 << 20, work / "staging")
    result = subprocess.run(isolated_command(checker), env={}, input=raw, capture_output=True)
    assert (result.returncode, result.stdout, result.stderr) == (0, b"std.json library checked\n", b""), result
    print("checked publication library ownership, source offsets and compact document types")


def publication_builder(owner, kit, *, publication=False):
    shell, descriptor = kit
    raw = shell + b"".join(source for _, source in owner)
    signatures = "[true, true]" if publication else "[true]"
    entry = (_pub_metadata(owner) + f"fn unit_signatures() -> List[bool] {{ {signatures} }}\n".encode()
             + _pub_constant("source_pin", sha256(raw).hexdigest())
             + _pub_constant("descriptor_pin", descriptor)
             + f"fn shell_size() -> u64 {{ {len(shell)} }}\n".encode()
             + Path(__file__).with_name("cli_publish_builder.hirsel").read_bytes())
    return raw, entry


def stage_proof(cache, work, units, *, publication=False):
    from cli_dev_loop import component
    from tools.compiler_cycle import development, seed
    from tools.compiler_cycle.cache import ComponentSpec
    from tools.compiler_cycle.errors import Refused
    from tools.lib.atomic import atomic_write_bytes

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"

    def verified_graph():
        owner = publication_sources(repo, units)
        if publication:
            import minimum_profile
            if owner != publication_sources(repo, minimum_profile.proof_units(repo)):
                raise Refused("scratch view requires the verified publication entry")
            contract = (sources / "proof_view_contract.hirsel").read_bytes()
            if sha256(contract).hexdigest() != "e9f6eedf985e2af9cec492e919d475bc27b283441fa7fae3f2f5ab03748d68d8":
                raise Refused("private proof view ABI changed")
            owner.insert(1, ("proof_view", contract))
        return owner

    owner = verified_graph()
    compiler = seed.read_sources(repo / "compiler")
    _, entry = publication_builder(owner, development.open_development(work)["kit"], publication=publication)
    build_units = [(name, data) for name, data in compiler[1] if name != "main"]
    assembly = []
    deps = []
    if publication:
        build_units.extend(("native", sources / name) for name in ("prepared_link.hirsel", "prepared_publication.hirsel"))
        assembly = [(n, sources / n) for n in ("prepared_entry.s", "prepared_proof.s", "dir-view-x86_64.s",
                                               "checker-stat-x86_64.s", "checker-files-x86_64.s")]
        deps.append(("linker", sha256(Path(__file__).read_bytes()).hexdigest()))
    emitter = "cli_publish_prepared.hirsel" if publication else "cli_publish_layout.hirsel"
    grants = (sources / "cli_publish_grants.hirsel").read_bytes()
    build_units.append(("main", entry + grants + (sources / emitter).read_bytes()))
    builder = component(cache, "publication-builder", build_units, (), 16 << 20, work / "builder")
    digest = sha256(builder.read_bytes()).hexdigest()

    def layout(producer, resolved, tmp):
        if sha256(builder.read_bytes()).hexdigest() != digest:
            raise Refused("publication builder changed")
        data = producer["kit"][0] + b"".join(src for _, src in resolved[:len(owner)])
        run = subprocess.run(isolated_command(builder), input=data, capture_output=True, env={})
        if run.returncode or run.stderr:
            raise Refused(f"publication layout refused ({run.returncode}): {run.stderr[:500]!r}")
        image = _pub_bind(tmp, run.stdout, resolved[len(owner):]) if publication else run.stdout
        if not image.startswith(b"\x7fELF") or len(image) > 16 << 20:
            raise Refused("invalid publication image")
        return image

    spec = ComponentSpec("publication-leased", (*owner, *assembly), deps=(("builder", digest), *deps))
    result = cache.build_component(spec, builder=layout)
    if compiler != seed.read_sources(repo / "compiler") or owner != verified_graph():
        raise Refused("publication sources changed during build or reuse")
    proof = work / "proof"
    if proof.is_symlink():
        raise Refused(f"refusing to materialize over symlink: {proof}")
    atomic_write_bytes(proof, result.data, mode=0o500)
    print("leased proof", result.digest, len(result.data), flush=True)


def leased_law():
    from tools.compiler_cycle.cache import NativeBuildCache

    repo = Path(__file__).resolve().parents[2]
    sources = repo / "tools/self-hosting"
    standard = publication_standard(repo)
    files = {path: data.replace(b"local/", b"fixture.test/") for path, data in FILES.items()}
    raw = capture(files)
    args = ["--package", "app", sha256(raw).hexdigest()]
    # The same ordinary exec.spawn used by --publish-plan must not arm a LEASED profile.
    owner = [("worker", sources / "minimum_contract.hirsel"), ("std.hex", repo / "core/std/hex.hirsel"),
             ("minimum", sources / "cli_publish_minimum.hirsel"), *publication_units(repo),
             publication_entry(repo, standard, sources / "cli_publish_plan_laws.hirsel")]
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        staging = work / "library"
        staging.mkdir()
        publication_library_law(repo, cache, staging, owner)
        stage_proof(cache, work, owner)
        anchor = work / "scratch"
        anchor.mkdir(mode=0o700)
        program = work / "proof"
        r = subprocess.run([*isolated_command(program)[:-2], "--dev", "/dev", "--proc", "/proc",
                            "--ro-bind", "/usr/bin/dash", "/setup", "--bind", anchor, "/work",
                            "--", "/setup", "-c", 'cd /work && exec 3</work && exec /candidate "$@"', "proof", *args],
                           env={}, input=raw, capture_output=True)
        assert (r.returncode, r.stdout, r.stderr) == (2, b"",
            b"publish: app/hirsel.hcfg: cannot prove min_hirsel 0.6.0 for fixture.test/app@1: run tagged check: denied\n"), r
        assert not list(anchor.iterdir())
        print("leased publication denied ordinary spawn and removed the staged proof")


def minimum_law(record=None):
    import base64
    import json
    from cli_dev_loop import component

    tag = "v0.5.0-pre"
    if record is not None:
        envelope = Path(record).read_bytes()
        assert sha256(envelope).hexdigest() == "552d1c9a51325c5df64d5ff7d177bee5b5fcadd41702c597d61656400c19550c"
        tag = json.loads(base64.b64decode(json.loads(envelope)["payload"], validate=True))["tag"]
        print("pinned record", tag, flush=True)
    core = tag.removeprefix("v").split("-", 1)[0].split(".")
    from tools.compiler_cycle.cache import NativeBuildCache

    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        law = Path(__file__).with_name("cli_publish_minimum_laws.hirsel")
        launch = proof_fixture(cache, Path(tmp), "minimum-law", [("main", law)], component)
        for wrong, expected in ((True, (103, b"")), (False, (0, b"checked\n"))):
            run = launch(core, b"", wrong)
            assert (run.returncode, run.stdout) == expected and not run.stderr, run
        print("minimum check passed, exact offline arguments and closure, refused image, record and child error")


if __name__ == "__main__":
    handlers = {"--publish-plan": publication_law, "--publish-leased": leased_law, "--publish-driver": publication_driver_law, "--minimum": minimum_law}
    if sys.argv[1:2] and sys.argv[1] in handlers:
        handlers[sys.argv[1]](*sys.argv[2:])
        sys.exit(0)
    producer = load_producer(Path(sys.argv[1]))
    standard = (standard_library(sys.argv[2], Path(sys.argv[3]), sys.argv[4]), sys.argv[5]) if len(sys.argv) > 2 else None
    exercise(producer["path"], producer["kit"], standard)
