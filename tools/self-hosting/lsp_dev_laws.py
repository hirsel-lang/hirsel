"""Live Linux development CLI consumer laws for `tools/hirsel lsp`.

Verifies ordinary `tools/hirsel lsp` from an unrelated project (matching
liveEditorSession.py: open, hover, UTF-16 split refusal, LANG-7, stale edit
refusal, repair, std@1 go-to-definition, shutdown/exit, untouched project and
installation), command-table parity, FD-collision isolation, dynamic relocated
installed-source path resolution, and missing/tampered/mode/hardlink/symlink/
swap refusals with zero unintended execution.
"""

from hashlib import sha256
import json
import os
from pathlib import Path
import selectors
import shutil
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
for extra in (ROOT, ROOT / "tools/lib", ROOT / "tools/toolchain-dist"):
    if str(extra) not in sys.path:
        sys.path.insert(0, str(extra))
import dev_entry
import toolchain_programs

HIRSEL = ROOT / "tools/hirsel"

_RELOC_EXEC = (
    "import os, sys; tc=int(sys.argv[1]); "
    "os.dup2(tc, 3) if tc != 3 else None; "
    "os.close(tc) if tc != 3 else None; "
    "os.set_inheritable(3, True); "
    "os.execve(sys.argv[2], ['hirsel', 'lsp'], {})"
)


def _digest(path: Path) -> str:
    return sha256(path.read_bytes()).hexdigest()


def _inventory(*roots: Path) -> dict[str, str]:
    return {
        str(p): _digest(p)
        for root in roots
        for p in sorted(root.rglob("*"))
        if p.is_file() and not p.is_symlink()
    }


def _stage_project(project: Path) -> None:
    project.mkdir(parents=True, exist_ok=True)
    (project / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "local/demo",\n'
        '    version: "0.1.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("lib.hirsel", "lib")],\n'
        '    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],\n'
        ')\n'
    )
    (project / "hirsel.lock").write_text(
        '// hirsel.lock: written by hirsel; do not edit.\n'
        'pkg_v1.Lock(\n'
        '    packages: [\n'
        '        ("local/demo@0", LockRow(\n'
        '            kind: Member(\n'
        '                version: "0.1.0",\n'
        '                dir: ".",\n'
        '            ),\n'
        '            edges: ["std@1"],\n'
        '        )),\n'
        '        ("std@1", LockRow(\n'
        '            kind: Toolchain,\n'
        '            edges: [],\n'
        '        )),\n'
        '    ],\n'
        ')\n'
    )
    (project / "lib.hirsel").write_text(
        "pub fn answer() -> u64 {\n"
        "    42\n"
        "}\n"
        "pub fn digest(x: Bytes) -> Inline[u8, 32] {\n"
        "    std.sha256.hash(x)\n"
        "}\n"
    )
    (project / "std@1").mkdir(exist_ok=True)
    (project / "std@1/fake").write_bytes(b"decoy")
    (project / "hcfg_schemas@1").mkdir(exist_ok=True)
    (project / "hcfg_schemas@1/fake").write_bytes(b"decoy")


def run_editor_session(
    cmd: list[str],
    project: Path,
    *,
    expected_std_uri: str,
    expected_schema_uri: str,
    pass_fds: tuple[int, ...] = (),
    watch_roots: tuple[Path, ...] = (),
) -> None:
    target = project / "lib.hirsel"
    uri = target.as_uri()
    orig = target.read_text()
    good = "// \U0001f600\n" + orig
    hcfg_target = project / "hirsel.hcfg"
    hcfg_uri = hcfg_target.as_uri()
    hcfg_orig = hcfg_target.read_text()
    prior = _inventory(project, *watch_roots)

    child = subprocess.Popen(
        cmd,
        cwd=project,
        env=dict(os.environ),
        pass_fds=pass_fds,
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        bufsize=0,
    )
    sel = selectors.DefaultSelector()
    sel.register(child.stdout, selectors.EVENT_READ)
    buf = bytearray()

    def send(method, params, req_id=None):
        item = {"jsonrpc": "2.0", "method": method, "params": params}
        if req_id is not None:
            item["id"] = req_id
        data = json.dumps(item, ensure_ascii=False, separators=(",", ":")).encode()
        framed = b"Content-Length: " + str(len(data)).encode() + b"\r\n\r\n" + data
        assert child.stdin.write(framed) == len(framed)

    def receive():
        limit = time.monotonic() + 30
        def more():
            assert sel.select(max(0, limit - time.monotonic())), ("lsp timed out", len(buf), child.poll())
            chunk = os.read(child.stdout.fileno(), 65536)
            if not chunk:
                raise RuntimeError(("lsp server closed unexpectedly", child.poll(), child.stderr.read()))
            buf.extend(chunk)
            assert len(buf) < 16 * 1024 * 1024
        while b"\r\n\r\n" not in buf:
            more()
        sep = buf.index(b"\r\n\r\n")
        fields = bytes(buf[:sep]).split(b"\r\n")
        nums = [int(f.split(b":", 1)[1]) for f in fields if f.lower().startswith(b"content-length:")]
        assert len(nums) == 1 and 0 < nums[0] < 16 * 1024 * 1024
        last = sep + 4 + nums[0]
        while len(buf) < last:
            more()
        result = json.loads(bytes(buf[sep + 4:last]))
        del buf[:last]
        assert result["jsonrpc"] == "2.0", result
        return result

    def call(req_id, method, params, watch_uri=uri):
        send(method, params, req_id)
        news = []
        while True:
            reply = receive()
            if "id" in reply:
                assert reply["id"] == req_id, reply
                return reply, news
            if reply.get("method") == "textDocument/publishDiagnostics" and reply["params"]["uri"] == watch_uri:
                news.append(reply["params"])

    def hover(req_id):
        return call(req_id, "textDocument/hover", {"textDocument": {"uri": uri}, "position": {"line": 1, "character": 8}})

    def change(ver, line, start, end, text):
        send("textDocument/didChange", {
            "textDocument": {"uri": uri, "version": ver},
            "contentChanges": [{
                "range": {"start": {"line": line, "character": start}, "end": {"line": line, "character": end}},
                "text": text,
            }],
        })

    try:
        first, _ = call(1, "initialize", {
            "processId": None,
            "rootUri": project.as_uri(),
            "workspaceFolders": [{"name": "demo", "uri": project.as_uri()}],
            "capabilities": {"general": {"positionEncodings": ["utf-16"]}},
        })
        send("initialized", {})
        send("textDocument/didOpen", {"textDocument": {"uri": uri, "version": 1, "languageId": "hirsel", "text": good}})
        symbol, v1 = hover(2)
        change(2, 0, 4, 4, "???")
        intact, v2 = hover(3)
        change(3, 2, 4, 6, "missing_answer")
        broken, v3 = hover(4)
        change(3, 2, 4, 18, "41")
        stale, v4 = hover(5)
        change(4, 2, 4, 18, "42")
        fixed, v5 = hover(6)
        defn, _ = call(7, "textDocument/definition", {"textDocument": {"uri": uri}, "position": {"line": 5, "character": 18}})
        # Real .hcfg session: clean open, schema hover, definition into hcfg_schemas@1/src/pkg_v1.hirsel, and invalid field diagnostic.
        send("textDocument/didOpen", {"textDocument": {"uri": hcfg_uri, "version": 1, "languageId": "hirsel-config", "text": hcfg_orig}})
        hcfg_hover, hv1 = call(8, "textDocument/hover", {"textDocument": {"uri": hcfg_uri}, "position": {"line": 1, "character": 5}}, watch_uri=hcfg_uri)
        hcfg_def, _ = call(9, "textDocument/definition", {"textDocument": {"uri": hcfg_uri}, "position": {"line": 0, "character": 8}}, watch_uri=hcfg_uri)
        send("textDocument/didChange", {
            "textDocument": {"uri": hcfg_uri, "version": 2},
            "contentChanges": [{
                "range": {"start": {"line": 1, "character": 4}, "end": {"line": 1, "character": 8}},
                "text": "bogus_field",
            }],
        })
        _, hv2 = call(10, "textDocument/hover", {"textDocument": {"uri": hcfg_uri}, "position": {"line": 1, "character": 5}}, watch_uri=hcfg_uri)
        done, _ = call(11, "shutdown", None)
        send("exit", None)
    finally:
        child.stdin.close()
        code = child.wait(timeout=15)
        residual = bytes(buf) + child.stdout.read()
        err = child.stderr.read()
        sel.close()

    assert code == 0 and err == b"" and residual == b"" and done["result"] is None, (code, err, residual, done)
    assert first["result"]["capabilities"]["positionEncoding"] == "utf-16", first
    assert v1 and v1[-1]["version"] == 1 and not v1[-1]["diagnostics"], v1
    assert not v2 and symbol["result"] == intact["result"] and "answer" in str(symbol["result"]), (v2, symbol, intact)
    assert v3 and v3[-1]["version"] == 3 and any(
        x.get("code") == "LANG-7" and "missing_answer" in x.get("message", "") for x in v3[-1]["diagnostics"]
    ), v3
    assert not v4 and stale["result"] == broken["result"], (v4, stale, broken)
    assert v5 and v5[-1]["version"] == 4 and not v5[-1]["diagnostics"], v5
    assert fixed["result"] == symbol["result"], (fixed, symbol)
    assert expected_std_uri in str(defn["result"]), (expected_std_uri, defn)
    assert hv1 and hv1[-1]["version"] == 1 and not hv1[-1]["diagnostics"], hv1
    assert hcfg_hover["result"] is not None and "name" in str(hcfg_hover["result"]), hcfg_hover
    assert expected_schema_uri in str(hcfg_def["result"]), (expected_schema_uri, hcfg_def)
    assert hv2 and hv2[-1]["version"] == 2 and hv2[-1]["diagnostics"], hv2
    assert _inventory(project, *watch_roots) == prior


def verify_lsp(hirsel: Path = HIRSEL, staged: Path | None = None) -> None:
    staged = dev_entry.staged_dir() if staged is None else staged
    with tempfile.TemporaryDirectory(prefix="lsp-dev-laws-") as tmp:
        base = Path(tmp)
        project = base / "demo"
        _stage_project(project)

        checked = subprocess.run([str(hirsel), "check"], cwd=project, capture_output=True, timeout=60)
        assert checked.returncode == 0 and checked.stdout.startswith(b"accepted: "), checked

        # 0. Staged hcfg_schemas@1 matches toolchain_programs.HCFG_SCHEMA_FILES exactly (no forked list).
        staged_schemas_src = staged / "toolchain/lsp/hcfg_schemas@1/src"
        expected_parts = {part: _digest(ROOT / rel) for part, rel in toolchain_programs.HCFG_SCHEMA_FILES}
        actual_parts = {
            p.relative_to(staged_schemas_src).as_posix(): _digest(p)
            for p in sorted(staged_schemas_src.rglob("*"))
            if p.is_file() and not p.is_symlink()
        }
        assert actual_parts == expected_parts, (actual_parts, expected_parts)

        # 1. Ordinary `tools/hirsel lsp` from an unrelated project + decoy std@1 & hcfg_schemas@1 ignored.
        staged_std = (staged / "toolchain/lsp/std@1/src/sha256.hirsel").as_uri()
        staged_schema = (staged / "toolchain/lsp/hcfg_schemas@1/src/pkg_v1.hirsel").as_uri()
        run_editor_session(
            [str(hirsel), "lsp"],
            project,
            expected_std_uri=staged_std,
            expected_schema_uri=staged_schema,
            watch_roots=(staged / "toolchain/lsp",),
        )

        # 2. FD collision: caller passes open inheritable fds including fd 3, 4, 5, 8.
        pipes = []
        try:
            for _ in range(6):
                rfd, wfd = os.pipe()
                os.set_inheritable(rfd, True)
                os.set_inheritable(wfd, True)
                pipes.extend([rfd, wfd])
            run_editor_session(
                [str(hirsel), "lsp"],
                project,
                expected_std_uri=staged_std,
                expected_schema_uri=staged_schema,
                pass_fds=tuple(pipes),
            )
        finally:
            for fd in pipes:
                os.close(fd)

        # 3. Command table parity on `lsp`.
        for args, want_rc, needle in (
            (["help", "lsp"], 0, b"Usage: hirsel lsp"),
            (["lsp", "--help"], 0, b"Usage: hirsel lsp"),
            (["lsp", "--bogus"], 2, b"unknown option `--bogus`"),
            (["lsp", "--json"], 2, b'"code":"invalid_input"'),
            (["lsp", "extra"], 2, b"unexpected argument `extra` for lsp"),
        ):
            r = subprocess.run([str(hirsel), *args], cwd=project, capture_output=True, timeout=30)
            assert r.returncode == want_rc and needle in (r.stdout + r.stderr), (args, r.returncode, r.stdout, r.stderr)

        # 4. Relocated staged dir resolves current installed source paths dynamically.
        reloc = base / "relocated"
        shutil.copytree(staged, reloc)
        reloc_std = (reloc / "toolchain/lsp/std@1/src/sha256.hirsel").as_uri()
        reloc_schema = (reloc / "toolchain/lsp/hcfg_schemas@1/src/pkg_v1.hirsel").as_uri()

        def run_reloc_session(extra_fds=()):
            tfd = os.open(reloc / "toolchain", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                run_editor_session(
                    [sys.executable, "-c", _RELOC_EXEC, str(tfd), str(reloc / "hirsel")],
                    project,
                    expected_std_uri=reloc_std,
                    expected_schema_uri=reloc_schema,
                    pass_fds=(tfd, *extra_fds),
                    watch_roots=(reloc / "toolchain/lsp",),
                )
            finally:
                os.close(tfd)

        def assert_refused(label: str):
            tfd = os.open(reloc / "toolchain", os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW)
            try:
                r = subprocess.run(
                    [sys.executable, "-c", _RELOC_EXEC, str(tfd), str(reloc / "hirsel")],
                    cwd=project,
                    input=b"",
                    pass_fds=(tfd,),
                    capture_output=True,
                    timeout=30,
                )
            finally:
                os.close(tfd)
            assert r.returncode == 1 and r.stdout == b"" and b"the launcher refused lsp" in r.stderr, (
                label, r.returncode, r.stdout, r.stderr
            )

        run_reloc_session()

        # 5. Missing, tampered, wrong-mode, hardlink, symlink, and executable-swap refusals (zero unintended exec).
        lsp_dir = reloc / "toolchain/lsp"
        lsp_bin = lsp_dir / "hirsel-lsp"
        orig_bin = lsp_bin.read_bytes()
        lsp_bin.chmod(0o600)
        lsp_bin.write_bytes(orig_bin[:-1] + bytes([orig_bin[-1] ^ 1]))
        lsp_bin.chmod(0o500)
        assert_refused("tampered hirsel-lsp")
        lsp_bin.chmod(0o600)
        lsp_bin.write_bytes(orig_bin)
        lsp_bin.chmod(0o700)
        assert_refused("wrong mode hirsel-lsp")
        lsp_bin.chmod(0o500)

        hl = base / "hardlink-lsp"
        os.link(lsp_bin, hl)
        assert_refused("hardlinked hirsel-lsp")
        hl.unlink()

        sentinel = base / "unintended-exec"
        lsp_bin.unlink()
        assert_refused("missing hirsel-lsp")
        lsp_bin.write_text(f"#!/bin/sh\necho bad > {sentinel}\n")
        lsp_bin.chmod(0o500)
        assert_refused("swapped hirsel-lsp")
        assert not sentinel.exists(), "swapped executable ran!"

        lsp_bin.unlink()
        outside_bin = base / "outside-lsp"
        outside_bin.write_bytes(orig_bin)
        outside_bin.chmod(0o500)
        lsp_bin.symlink_to(outside_bin)
        assert_refused("symlinked hirsel-lsp")
        lsp_bin.unlink()
        lsp_bin.write_bytes(orig_bin)
        lsp_bin.chmod(0o500)

        def check_bundle_refusals(bundle_name: str, sample_src: str) -> None:
            bdir = lsp_dir / bundle_name
            cap_file = bdir / f"{bundle_name}.capture"
            sha_file = bdir / f"{bundle_name}.sha256"
            sdir = bdir / "src"
            sfile = sdir / sample_src

            orig_cap = cap_file.read_bytes()
            cap_file.chmod(0o600)
            cap_file.write_bytes(orig_cap[:-1] + bytes([orig_cap[-1] ^ 1]))
            cap_file.chmod(0o400)
            assert_refused(f"tampered {bundle_name}.capture")
            cap_file.unlink()
            assert_refused(f"missing {bundle_name}.capture")
            outside_cap = base / f"outside-{bundle_name}.capture"
            outside_cap.write_bytes(orig_cap)
            outside_cap.chmod(0o400)
            cap_file.symlink_to(outside_cap)
            assert_refused(f"symlinked {bundle_name}.capture")
            cap_file.unlink()
            cap_file.write_bytes(orig_cap)
            cap_file.chmod(0o400)

            orig_sha = sha_file.read_bytes()
            sha_file.chmod(0o600)
            sha_file.write_bytes(b"0" * 64 + b"\n")
            sha_file.chmod(0o400)
            assert_refused(f"tampered {bundle_name}.sha256")
            sha_file.unlink()
            assert_refused(f"missing {bundle_name}.sha256")
            outside_sha = base / f"outside-{bundle_name}.sha256"
            outside_sha.write_bytes(orig_sha)
            outside_sha.chmod(0o400)
            sha_file.symlink_to(outside_sha)
            assert_refused(f"symlinked {bundle_name}.sha256")
            sha_file.unlink()
            sha_file.write_bytes(orig_sha)
            sha_file.chmod(0o400)

            orig_src = sfile.read_bytes()
            sfile.chmod(0o600)
            sfile.write_bytes(orig_src + b" ")
            sfile.chmod(0o400)
            assert_refused(f"tampered {bundle_name}/src/{sample_src}")
            sfile.chmod(0o600)
            sfile.write_bytes(orig_src)
            assert_refused(f"wrong mode {bundle_name}/src/{sample_src}")
            sfile.chmod(0o400)
            hl_src = base / f"hardlink-{bundle_name}-{sample_src}"
            os.link(sfile, hl_src)
            assert_refused(f"hardlinked {bundle_name}/src/{sample_src}")
            hl_src.unlink()
            sfile.unlink()
            assert_refused(f"missing {bundle_name}/src/{sample_src}")
            outside_src = base / f"outside-{bundle_name}-{sample_src}"
            outside_src.write_bytes(orig_src)
            outside_src.chmod(0o400)
            sfile.symlink_to(outside_src)
            assert_refused(f"symlinked {bundle_name}/src/{sample_src}")
            sfile.unlink()
            sfile.write_bytes(orig_src)
            sfile.chmod(0o400)

            for target_dir, name in ((sdir, f"{bundle_name}/src"), (bdir, bundle_name)):
                aside = base / f"{name.replace('/', '_')}-aside"
                target_dir.rename(aside)
                assert_refused(f"missing {name}")
                target_dir.symlink_to(aside)
                assert_refused(f"symlinked {name}")
                target_dir.unlink()
                aside.rename(target_dir)

        check_bundle_refusals("std@1", "hirsel.hcfg")
        check_bundle_refusals("hcfg_schemas@1", "pkg_v1.hirsel")

        aside = base / "lsp-aside"
        lsp_dir.rename(aside)
        assert_refused("missing lsp")
        lsp_dir.symlink_to(aside)
        assert_refused("symlinked lsp")
        lsp_dir.unlink()
        aside.rename(lsp_dir)

        # Recovery after restoration.
        run_reloc_session()


if __name__ == "__main__":
    verify_lsp()
    print("lsp_dev_laws passed")
