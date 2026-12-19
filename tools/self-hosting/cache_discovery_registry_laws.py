"""Focused native CLI laws for `cache`, `search`, `info`, and `registry` admin commands."""

import base64
import json
from pathlib import Path
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))
from tools.compiler_cycle.cache import staged_hirsel

HIRSEL = staged_hirsel()


def _run(args, *, cwd):
    return subprocess.run(
        [str(HIRSEL), *args],
        cwd=cwd,
        env={},
        capture_output=True,
    )


def _json_out(proc, label):
    text = proc.stdout.decode("utf-8")
    try:
        return json.loads(text)
    except json.JSONDecodeError as exc:
        raise AssertionError(f"{label}: bad JSON stdout={text!r} stderr={proc.stderr!r}") from exc


def test_cache_commands(tmp: Path):
    # cache info validation + blocked boundary
    r = _run(["cache", "info", "--target", "bogus-triple", "--json"], cwd=tmp)
    assert r.returncode == 2, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "cache info bad target")
    assert env["v"] == 2 and env["command"] == "cache info" and env["contract"] == "read"
    assert env["exit_class"] == "invalid" and env["error"]["code"] == "invalid_input"
    assert "unknown target bogus-triple" in env["error"]["message"]

    r = _run(["cache", "info", "--target", "wasm32", "--release", "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "unavailable for compute" in _json_out(r, "cache info wasm release")["error"]["message"]

    r = _run(["cache", "info", "--target", "wasm32", "--backend", "cranelift"], cwd=tmp)
    assert r.returncode == 2 and b"compute requires LLVM" in r.stderr

    r = _run(["cache", "info", "--opt-goal", "turbo"], cwd=tmp)
    assert r.returncode == 2

    r = _run(["cache", "info", "--set", "launch.unknown=1"], cwd=tmp)
    assert r.returncode == 2

    r = _run(["cache", "info", "--json"], cwd=tmp)
    assert r.returncode == 75, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "cache info blocked")
    assert env["contract"] == "read" and env["exit_class"] == "blocked"
    assert "$XDG_CACHE_HOME" in env["error"]["message"]

    # cache stats
    r = _run(["cache", "stats", "--json"], cwd=tmp)
    assert r.returncode == 75
    env = _json_out(r, "cache stats blocked")
    assert env["command"] == "cache stats" and env["contract"] == "read" and env["exit_class"] == "blocked"

    # cache gc flag conflicts (matching cache_worker.rs unit tests)
    r = _run(["cache", "gc", "--test-reports", "--max-bytes", "10"], cwd=tmp)
    assert r.returncode == 2 and b"--test-reports cannot be combined" in r.stderr

    r = _run(["cache", "gc", "--test-cache", "/tmp/c"], cwd=tmp)
    assert r.returncode == 2 and b"cache gc --test-cache requires --test-reports" in r.stderr

    r = _run(["cache", "gc", "--capacity", "10", "--max-bytes", "20"], cwd=tmp)
    assert r.returncode == 2 and b"--capacity cannot be combined with --max-bytes" in r.stderr

    r = _run(["cache", "gc", "--max-bytes", "notanumber"], cwd=tmp)
    assert r.returncode == 2 and b"invalid --max-bytes" in r.stderr

    r = _run(["cache", "gc"], cwd=tmp)
    assert r.returncode == 75 and b"$XDG_CACHE_HOME" in r.stderr

    # cache clean
    r = _run(["cache", "clean"], cwd=tmp)
    assert r.returncode == 75 and b"$XDG_CACHE_HOME" in r.stderr

    # cache export
    r = _run(["cache", "export"], cwd=tmp)
    assert r.returncode == 2 and b"cache export requires DIR" in r.stderr

    r = _run(["cache", "export", "out", "--older-than", "bad"], cwd=tmp)
    assert r.returncode == 2 and b"invalid --older-than duration" in r.stderr

    r = _run(["cache", "export", "out", "--older-than", "7d"], cwd=tmp)
    assert r.returncode == 75 and b"$XDG_CONFIG_HOME" in r.stderr

    # cache verdict get / put
    hex64 = "a" * 64
    r = _run(["cache", "verdict", "get", "--key", hex64, "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "requires --domain" in _json_out(r, "verdict missing domain")["error"]["message"]

    r = _run(["cache", "verdict", "get", "--domain", "bad:domain", "--key", hex64, "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "no verify domain" in _json_out(r, "verdict bad domain")["error"]["message"]

    r = _run(["cache", "verdict", "get", "--domain", "tool:lean-v1", "--key", "short", "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "not 64 hex digits" in _json_out(r, "verdict bad key")["error"]["message"]

    r = _run(["cache", "verdict", "get", "--domain", "tool:lean-v1", "--key", hex64, "--tier", "bogus", "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "no trust tier" in _json_out(r, "verdict bad tier")["error"]["message"]

    r = _run(["cache", "verdict", "get", "--domain", f"host:x86_64-unknown-linux-gnu:{hex64}", "--key", hex64, "--json"], cwd=tmp)
    assert r.returncode == 75
    env = _json_out(r, "verdict get blocked")
    assert env["command"] == "cache verdict get" and env["contract"] == "read" and env["exit_class"] == "blocked"

    # verdict put outcome validation
    r = _run(["cache", "verdict", "put", "--domain", "tool:lean-v1", "--key", hex64, "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "requires --outcome" in _json_out(r, "verdict put missing outcome")["error"]["message"]

    r = _run(["cache", "verdict", "put", "--domain", "tool:lean-v1", "--key", hex64, "--outcome", '{"RefutedExpected":{"label":""}}', "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "positive outcome constraints" in _json_out(r, "verdict put empty label")["error"]["message"]

    r = _run(["cache", "verdict", "put", "--domain", "tool:lean-v1", "--key", hex64, "--outcome", f'{{"Sampled":{{"seeds_lo":5,"seeds_hi":3,"law":"{hex64}"}}}}', "--json"], cwd=tmp)
    assert r.returncode == 2
    assert "positive outcome constraints" in _json_out(r, "verdict put bad seeds")["error"]["message"]

    r = _run(["cache", "verdict", "put", "--domain", "tool:lean-v1", "--key", hex64, "--outcome", '"Passed"', "--tier", "sentinel", "--json"], cwd=tmp)
    assert r.returncode == 1
    assert "signing tester remote" in _json_out(r, "verdict put sentinel")["error"]["message"]

    r = _run(["cache", "verdict", "put", "--domain", "tool:lean-v1", "--key", hex64, "--outcome", '{"Proved":{"axioms":["ax1"]}}', "--wall-ms", "42", "--json"], cwd=tmp)
    assert r.returncode == 75
    env = _json_out(r, "verdict put blocked")
    assert env["command"] == "cache verdict put" and env["contract"] == "execute" and env["exit_class"] == "blocked"


def test_search_and_info(tmp: Path):
    # search validation
    r = _run(["search", "   ", "--json"], cwd=tmp)
    assert r.returncode == 2
    env = _json_out(r, "search empty")
    assert env["error"]["field"] == "query"

    r = _run(["search", "json", "--symbol", "--code", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search symbol+code")["error"]["field"] == "mode"

    r = _run(["search", "json", "--local", "--registry", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search local+registry")["error"]["field"] == "mode"

    r = _run(["search", "json", "--authority", "Bogus", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search bad authority")["error"]["field"] == "authority"

    r = _run(["search", "json", "--allow", "Dir,Bogus", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search bad allow")["error"]["field"] == "allow"

    r = _run(["search", "json", "--limit", "0", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search limit 0")["error"]["field"] == "limit"

    r = _run(["search", "json", "--registry-origin", "http://example.com", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "search bad origin")["error"]["field"] == "registry_origin"

    # Real offline local search for std.json
    r = _run(["search", "json", "--local", "--json"], cwd=tmp)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "search local json")
    assert env["v"] == 2 and env["command"] == "search" and env["contract"] == "read"
    assert env["result"]["sources"]["registry"]["status"] == "skipped"
    hints = [h["use_hint"] for h in env["result"]["local"]]
    assert "std.json" in hints, hints
    assert env["next"] and env["next"][0]["argv"][:2] == ["hirsel", "info"]

    # Hybrid search returns local hits + network warning diagnostic
    r = _run(["search", "json", "--json"], cwd=tmp)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "search hybrid json")
    assert env["result"]["sources"]["registry"]["status"] == "unavailable"
    assert any(d["severity"] == "warning" and d["code"] == "network" for d in env["diagnostics"])
    assert any(h["use_hint"] == "std.json" for h in env["result"]["local"])

    # Registry-only search fails closed with blocked/network
    r = _run(["search", "json", "--registry", "--json"], cwd=tmp)
    assert r.returncode == 75, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "search registry blocked")
    assert env["exit_class"] == "blocked" and env["error"]["code"] == "network"
    assert env["error"]["retry"]["kind"] == "read" and env["error"]["field"] == "registry"
    assert env["result"]["sources"]["registry"]["status"] == "unavailable"

    # info validation
    r = _run(["info", "std", "--source", "../etc/passwd", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "info bad source")["error"]["field"] == "source"

    r = _run(["info", "std", "--source", "json.hirsel", "--interface", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "info source+interface")["error"]["field"] == "source"

    r = _run(["info", "std.json", "--module", "hex", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "info mod conflict")["error"]["field"] == "module"

    r = _run(["info", "local/foo@1", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "info bad reg target")["error"]["field"] == "target"

    r = _run(["info", "example.com/foo@1/2.0.0", "--json"], cwd=tmp)
    assert r.returncode == 2 and _json_out(r, "info major mismatch")["error"]["field"] == "target"

    # Real offline built-in info cards
    r = _run(["info", "std", "--json"], cwd=tmp)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "info std")
    assert env["result"]["origin"] == "builtin" and env["result"]["identity"] == "std@1"
    assert "json" in env["result"]["modules"]

    r = _run(["info", "std.json", "--json"], cwd=tmp)
    assert r.returncode == 0
    assert _json_out(r, "info std.json")["result"]["modules"] == ["json"]

    r = _run(["info", "std", "--module", "no_such_mod", "--json"], cwd=tmp)
    assert r.returncode == 1 and _json_out(r, "info missing mod")["error"]["code"] == "missing_file"

    # Built-in source read from checkout root
    r = _run(["info", "std", "--source", "json.hirsel", "--json"], cwd=ROOT)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "info std source")
    assert env["result"]["path"] == "json.hirsel" and "pub fn" in env["result"]["source"]

    # Registry package info fails closed with blocked/network
    r = _run(["info", "example.com/foo@1", "--registry-origin", "http://127.0.0.1:8080", "--json"], cwd=tmp)
    assert r.returncode == 75
    env = _json_out(r, "info registry blocked")
    assert env["exit_class"] == "blocked" and env["error"]["code"] == "network"
    assert env["error"]["retry"]["kind"] == "read"

    # Workspace locked dependency discovery for both search and info
    ws = tmp / "locked_ws"
    ws.mkdir()
    root_hex = "b" * 64
    (ws / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "local/demo",\n'
        '    version: "1.0.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("main.hirsel", "main")],\n'
        '    dependencies: [\n'
        '        (\n'
        '            "widget",\n'
        '            Published(\n'
        '                package: "example.com/widget",\n'
        '                major: 1,\n'
        f'                root: "sha256:{root_hex}",\n'
        '                locator: Registry,\n'
        '                authority: [],\n'
        '            ),\n'
        '        ),\n'
        '    ],\n'
        ')\n',
        encoding="utf-8",
    )
    (ws / "main.hirsel").write_text("pub fn main() {}\n", encoding="utf-8")
    (ws / "hirsel.lock").write_text(
        'pkg_v1.Lock(\n'
        '    packages: [\n'
        '        (\n'
        '            "local/demo@1",\n'
        '            LockRow(\n'
        '                kind: Member(version: "1.0.0", dir: "."),\n'
        '                edges: ["example.com/widget@1"],\n'
        '            ),\n'
        '        ),\n'
        '        (\n'
        '            "example.com/widget@1",\n'
        '            LockRow(\n'
        '                kind: Published(\n'
        '                    version: "1.2.3",\n'
        f'                    root: "sha256:{root_hex}",\n'
        '                    source: Registry("https://registry.hirsel.ai"),\n'
        '                ),\n'
        '                edges: [],\n'
        '            ),\n'
        '        ),\n'
        '    ],\n'
        ')\n',
        encoding="utf-8",
    )

    r = _run(["search", "widget", "--local", "--json"], cwd=ws)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "search locked dep")
    assert env["result"]["sources"]["local"]["locked_deps"] is True
    assert any(h["origin"] == "locked" and h["package"] == "example.com/widget@1" for h in env["result"]["local"])

    r = _run(["info", "widget", "--json"], cwd=ws)
    assert r.returncode == 0, (r.returncode, r.stdout, r.stderr)
    env = _json_out(r, "info locked dep")
    assert env["result"]["origin"] == "locked"
    assert env["result"]["identity"] == "example.com/widget@1"
    assert env["result"]["version"] == "1.2.3"
    assert env["result"]["root"] == f"sha256:{root_hex}"


def test_registry_admin(tmp: Path):
    # registry scope
    r = _run(["registry", "scope", "local", "--json"], cwd=tmp)
    assert r.returncode == 2
    env = _json_out(r, "registry scope bad")
    assert env["command"] == "registry scope" and env["contract"] == "read" and env["error"]["code"] == "invalid_input"

    r = _run(["registry", "scope", "example.com", "--json"], cwd=tmp)
    assert r.returncode == 3
    env = _json_out(r, "registry scope boundary")
    assert env["contract"] == "read" and env["exit_class"] == "refused" and env["error"]["code"] == "registry_authority"

    # --key + --agent-key conflict
    r = _run(["registry", "whoami", "--key", "k", "--agent-key", "SHA256:abc", "--json"], cwd=tmp)
    assert r.returncode == 2 and "choose one of --key and --agent-key" in _json_out(r, "whoami conflict")["error"]["message"]

    r = _run(["registry", "whoami", "--json"], cwd=tmp)
    assert r.returncode == 3
    env = _json_out(r, "registry whoami boundary")
    assert env["command"] == "registry whoami" and env["contract"] == "read" and env["error"]["code"] == "registry_authority"

    # registry retire / reinstate / advise / takedown
    r = _run(["registry", "retire", "local/bad@1.0.0", "--reason", "security", "--json"], cwd=tmp)
    assert r.returncode == 2

    r = _run(["registry", "retire", "example.com/lib@1.0.0", "--reason", "bogus", "--json"], cwd=tmp)
    assert r.returncode == 2 and "--reason must be" in _json_out(r, "retire bad reason")["error"]["message"]

    r = _run(["registry", "retire", "example.com/lib@1.0.0", "--reason", "security", "--dry-run", "--json"], cwd=tmp)
    assert r.returncode == 3
    env = _json_out(r, "retire dry-run boundary")
    assert env["contract"] == "plan" and env["error"]["code"] == "registry_authority"

    r = _run(["registry", "reinstate", "example.com/lib@1.0.0", "--json"], cwd=tmp)
    assert r.returncode == 3 and _json_out(r, "reinstate boundary")["contract"] == "submit"

    r = _run(["registry", "advise", "example.com/lib@1.0.0", "--json"], cwd=tmp)
    assert r.returncode == 2 and "one of --osv FILE or --withdraw OSV-ID" in _json_out(r, "advise missing")["error"]["message"]

    r = _run(["registry", "takedown", "example.com/lib@1.0.0", "--reason", "", "--json"], cwd=tmp)
    assert r.returncode == 2 and "takedown requires --reason TEXT" in _json_out(r, "takedown empty")["error"]["message"]

    # registry enroll
    r = _run(["registry", "enroll", "example.com", "--json"], cwd=tmp)
    assert r.returncode == 2 and "--owner KEY" in _json_out(r, "enroll no owner")["error"]["message"]

    r = _run(["registry", "enroll", "--self-certified", "--generate-owner", "--wait", "5s", "--json"], cwd=tmp)
    assert r.returncode == 2 and "needs no outside proof" in _json_out(r, "enroll self-cert wait")["error"]["message"]

    r = _run(["registry", "enroll", "--self-certified", "--generate-owner", "--dry-run", "--json"], cwd=tmp)
    assert r.returncode == 3
    env = _json_out(r, "enroll boundary")
    assert env["contract"] == "plan" and env["error"]["code"] == "registry_authority"

    # registry grant / revoke
    r = _run(["registry", "grant", "example.com", "key.pub", "--role", "owner", "--advise", "--json"], cwd=tmp)
    assert r.returncode == 2 and "--labels and --advise" in _json_out(r, "grant owner advise")["error"]["message"]

    r = _run(["registry", "grant", "example.com", "key.pub", "--role", "publisher", "--labels", "a,a", "--json"], cwd=tmp)
    assert r.returncode == 2 and "repeats a package label" in _json_out(r, "grant dup labels")["error"]["message"]

    r = _run(["registry", "grant", "example.com", "key.pub", "--role", "publisher", "--labels", "foo,bar", "--dry-run", "--json"], cwd=tmp)
    assert r.returncode == 3 and _json_out(r, "grant boundary")["contract"] == "plan"

    r = _run(["registry", "revoke", "example.com", "SHA256:abc", "--json"], cwd=tmp)
    assert r.returncode == 3 and _json_out(r, "revoke boundary")["error"]["code"] == "registry_authority"

    # registry ci init
    r = _run(["registry", "ci", "init", "--forge", "bogus", "--json"], cwd=tmp)
    assert r.returncode == 2

    r = _run(["registry", "ci", "init", "--forge", "forgejo", "--environment", "prod", "--json"], cwd=tmp)
    assert r.returncode == 2 and "no deployment environment" in _json_out(r, "ci init forgejo env")["error"]["message"]

    r = _run(["registry", "ci", "init", "--json"], cwd=tmp)
    assert r.returncode == 2 and "requires a Hirsel package or workspace" in _json_out(r, "ci init no ws")["error"]["message"]

    ci_ws = tmp / "ci_ws"
    ci_ws.mkdir()
    (ci_ws / "hirsel.hcfg").write_text(
        'pkg_v1.Package(\n'
        '    name: "example.com/my_lib",\n'
        '    version: "1.0.0",\n'
        '    min_hirsel: "0.6.0",\n'
        '    charge: ChargeV1,\n'
        '    sources: [("lib.hirsel", "lib")],\n'
        '    dependencies: [],\n'
        ')\n',
        encoding="utf-8",
    )
    (ci_ws / "lib.hirsel").write_text("pub fn answer() -> u64 { 42 }\n", encoding="utf-8")
    r = _run(["registry", "ci", "init", "--dry-run", "--json"], cwd=ci_ws)
    assert r.returncode == 3
    env = _json_out(r, "ci init scoped ws boundary")
    assert env["contract"] == "plan" and env["error"]["code"] == "registry_authority"
    assert "example.com" in env["error"]["message"]

    # registry recover
    r = _run(["registry", "recover", "example.com", "--json"], cwd=tmp)
    assert r.returncode == 2 and "--code-file PATH" in _json_out(r, "recover no code")["error"]["message"]

    r = _run(["registry", "recover", "example.com", "--code-file", "rec.txt", "--json"], cwd=tmp)
    assert r.returncode == 3 and _json_out(r, "recover boundary")["error"]["code"] == "registry_authority"

    # registry watch
    r = _run(["registry", "watch", "example.com", "--expect", "badfp", "--json"], cwd=tmp)
    assert r.returncode == 2 and "--expect requires a SHA256:" in _json_out(r, "watch bad expect")["error"]["message"]

    valid_fp = "SHA256:" + base64.b64encode(bytes(range(32))).decode("ascii").rstrip("=")
    r = _run(["registry", "watch", "example.com", "--expect", valid_fp, "--dry-run", "--json"], cwd=tmp)
    assert r.returncode == 3
    env = _json_out(r, "watch boundary")
    assert env["contract"] == "plan" and env["error"]["code"] == "registry_authority"


def main():
    with tempfile.TemporaryDirectory() as td:
        tmp = Path(td)
        test_cache_commands(tmp)
        test_search_and_info(tmp)
        test_registry_admin(tmp)
    print("cache_discovery_registry_laws: ok")


if __name__ == "__main__":
    main()
