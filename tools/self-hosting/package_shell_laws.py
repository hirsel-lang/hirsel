"""Private Direct package consumer. Pass a pinned compiler-cycle baseline state directory."""

from hashlib import sha256
from pathlib import Path
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from tools.compiler_cycle.producer import load_producer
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


def capture(files):
    return b"".join(struct.pack("<I", len(field)) + field
                    for path, data in files.items() for field in (path.encode(), data))


def change(path, before, after):
    assert before in FILES[path]
    return capture({**FILES, path: FILES[path].replace(before, after)})


def main(state):
    producer = load_producer(Path(state))
    shell, descriptor = producer["kit"]
    cmd = isolated_command(producer["path"])
    client = SessionV1Client(cmd, cwd=state, env={"LC_ALL": "C"})

    def request(label, data, *, mode="standalone", pin=None, refuse=None, status=65, desc=descriptor):
        args = ("--package", "app", pin or sha256(data).hexdigest())
        if mode == "standalone":
            args += ("--shell", str(len(shell)), "--descriptor", desc)
            data = shell + data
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

    def execute(label, capture_bytes, expected):
        reply = request(label, capture_bytes)
        with tempfile.TemporaryDirectory() as tmp:
            image = Path(tmp) / "program"
            image.write_bytes(reply["body"])
            image.chmod(0o500)
            run = subprocess.run(isolated_command(image), capture_output=True)
            assert run.returncode == expected and not run.stdout and not run.stderr, run
        return reply

    try:
        base = capture(FILES)
        edit = change("lib/lib.hirsel", b"41", b"42")
        first = execute("cold", base, 41)
        assert execute("unchanged", base, 41)["meta"]["checked"] == 0
        request("check", base, mode="check")
        second = execute("dependency edit", edit, 42)
        assert second["body"] != first["body"]
        assert second["meta"]["checked"] == 1 and second["meta"]["reused"] > 0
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
        request("broken", change("lib/lib.hirsel", b"41", b"false"), refuse=b"lib/lib.hirsel")
        repaired = execute("repaired", edit, 42)
        assert repaired["body"] == second["body"] and repaired["meta"]["checked"] == 0
        assert execute("revert", base, 41)["body"] == first["body"]
        switched = execute("entry only", change("app/hirsel.hcfg", b'"run"', b'"other"'), 39)
        assert switched["meta"]["checked"] == 2
        default = change("app/hirsel.hcfg", b'module: Some("app.start"), function: Some("run"), ', b'')
        assert execute("default", default, 38)["meta"]["checked"] == 2
        request("authority", change("app/hirsel.hcfg", b"authority: []", b"authority: [Stdout]"),
                refuse=b"nonempty Path authority")
        request("grant", change("app/hirsel.hcfg", b"grants: Some([])", b"grants: Some([Stdout])"),
                refuse=b"program grants unsupported")
        request("missing entry", change("app/hirsel.hcfg", b'"run"', b'"missing"'), refuse=b"missing program entry")
        request("no target", change("lib/lib.hirsel", b"41", b"target.arch"), refuse=b"lib/lib.hirsel")
        request("ungranted check", change("app/entry.hirsel", b"run()", b"run(out: Stdout)"),
                mode="check", refuse=b"no-grant")
        request("ungranted", change("app/entry.hirsel", b"run()", b"run(out: Stdout)"), refuse=b"no-grant")
        request("hidden capability", change("lib/lib.hirsel", b"pub type Number",
                b"fn unused(out: Stdout) {}\npub type Number"), refuse=b"member capability")
        assert execute("restore", base, 41)["body"] == first["body"]
    finally:
        client.close()


if __name__ == "__main__":
    main(sys.argv[1])
