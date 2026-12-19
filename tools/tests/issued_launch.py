"""Run hirsel test on private launch laws, with loopback grants only for --depot.

Pass [--depot] HIRSEL [test flags], or --direct for the offline admission probe.
"""
from contextlib import closing
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
NET = ROOT / "core/hosts/net"
OWNER = ROOT / "tools/self-hosting"


def stage(dest, *, depot=False):
    def source(path, module="net_host"):
        name = path.name if module == "net_host" else "worker_" + path.name
        shutil.copyfile(path, dest / name)
        return f'("{name}", "{module}")'

    production = [source(path) for path in sorted(NET.glob("*.hirsel"))
                  if not path.name.startswith("tls_") and not path.name.endswith("laws.hirsel")]
    production.append(source(OWNER / "issued_launch.hirsel"))
    production.append(source(OWNER / "u18_launch_producer.hirsel"))
    tests = [source(NET / "laws.hirsel"), source(NET / "launch_laws.hirsel"),
             source(NET / "producer_laws.hirsel"), source(OWNER / "issued_launch_laws.hirsel")]
    limits = "grants: []"
    if depot:
        client = ROOT / "core/net_client"
        production.extend([
            source(client / "client.hirsel", "client"),
            source(client / "client_scope.hirsel", "client_scope"),
            source(OWNER / "registry_route.hirsel", "client_scope"),
            source(OWNER / "registry_launch.hirsel"),
            source(OWNER / "depot_scope.hirsel"),
        ])
        tests.append(source(OWNER / "depot_install_laws.hirsel"))
        limits = """root_limit: Some(33554432), grants: [Tasks, Net(Listen(
            cidr: "127.0.0.1/32", first_port: 0, last_port: 65535)),
            Net(Connect(cidr: "127.0.0.1/32", first_port: 1, last_port: 65535)), Clock, Random]"""
    (dest / "hirsel.hcfg").write_text(f'''pkg_v1.Package(
    name: "local/net_host", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(production)}],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    tests: Some(Tests(sources: [{", ".join(tests)}], {limits}, runs: [])),
)
''')


def direct_inputs(root):
    from tools.tests.resolver_build_cache import STD

    stage(root)
    files = re.findall(r'\("([^"]+\.hirsel)", "net_host"\)', (root / "hirsel.hcfg").read_text())
    inputs = [("std." + n.partition("-")[0], ROOT / "core/std" / (n + ".hirsel")) for n in (*STD, "dns", "order", "rand")]
    laws = []
    for name in files:
        path = root / name
        text = path.read_text()
        if name == "laws.hirsel":
            text = "".join(re.findall(r"(?ms)^fn (?:entry|loopback_rule)\(.*?^}\n", text))
            assert text.count("fn ") == 2
        elif name == "launch_laws.hirsel":
            text = text.partition("@test")[0]
        elif name in ("issued_launch_laws.hirsel", "producer_laws.hirsel"):
            laws.extend(re.findall(r"@test\nfn (\w+)\(", text))
        path.write_text(text.replace("@test\n", ""))
        inputs.append(("net_host", path))
    assert len(laws) == 6, laws
    probe = "pub fn exercise() -> i64 {\n" + "".join(
        f"    let Ok(()) = {name}() else {{ return {i + 1} }}\n" for i, name in enumerate(laws)
    ) + "    42\n}\n"
    (root / "probe.hirsel").write_text(probe)
    (root / "main.hirsel").write_text("fn main() -> i64 { net_host.exercise() }\n")
    inputs.extend([("net_host", root / "probe.hirsel"), ("main", root / "main.hirsel")])
    bundle = b"\n".join(path.read_bytes() for mod, path in inputs if mod == "net_host")
    bundled = [(mod, path) for mod, path in inputs if mod.startswith("std.")] + [
        ("net_host", None),
        inputs[-1],
    ]
    return bundled, bundle, laws


def run_direct():
    if str(ROOT) not in sys.path:
        sys.path.insert(0, str(ROOT))
    from tools.compiler_cycle.cache import NativeBuildCache
    from tools.compiler_cycle.development import open_development
    from tools.compiler_cycle.session import ProducerSession, cached_driver
    from tools.compiler_cycle.session import isolated_command

    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        work = Path(tmp)
        compiler = work / "compiler"
        auth = open_development(work)
        comp = cached_driver(cache, ROOT / "compiler", compiler)
        src_root = work / "src"
        src_root.mkdir()
        inputs, bundle, laws = direct_inputs(src_root)
        # Exercise the actual verifier result type at the private handoff. The
        # law supplies independently varied reached rows, not a recipe decoder.
        exports = (ROOT / "compiler/hirsel-code-admission/exports.hirsel").read_bytes()
        declaration = re.findall(rb"(?ms)^pub type ReachedEntry \{.*?^}\n", exports)
        assert len(declaration) == 1
        body = (OWNER / "u18_reached.hirsel").read_bytes()
        tests = (OWNER / "u18_reached_laws.hirsel").read_bytes()
        bundle = b"\n".join((bundle, body, tests))
        entry = b"fn main() -> i64 { net_host.reached_laws() }\n"
        fixed = [(mod, path.read_bytes()) for mod, path in inputs if mod.startswith("std.")]
        fixed.append(("publication", declaration[0]))
        with closing(ProducerSession(compiler, auth["kit"], comp.digest)) as session:
            def build(label, data, expect=42):
                dest = work / label
                units = [*fixed, ("net_host", data), ("main", entry)]
                result = session.lay_out(units, dest)
                if expect is None:
                    assert result["rc"] == 65 and not dest.exists(), (label, result)
                    return result
                assert result["rc"] == 0, (label, result)
                proc = subprocess.run(isolated_command(dest), capture_output=True, env={})
                assert (proc.returncode, proc.stdout, proc.stderr) == (expect, b"", b""), (label, proc)
                return result

            cold = build("cold", bundle)
            warm = build("warm", bundle)
            assert cold["candidate_sha256"] == warm["candidate_sha256"]
            assert warm["work"]["checked"] == 0
            assert warm["work"]["compile"]["compiled"] == 0
            assert warm["work"]["layout"]["rewritten"] == 0
            edit = bundle.replace(b"    42\n}\n", b"    43\n}\n")
            assert edit != bundle and edit.count(b"    43\n}\n") == 1
            changed = build("edit", edit, 43)
            assert changed["candidate_sha256"] != cold["candidate_sha256"]
            assert changed["work"]["compile"]["compiled"] == 1
            join = (src_root / "u18_launch_producer.hirsel").read_bytes()
            assert bundle.count(join) == 1
            build("missing_reached", bundle.replace(body, b""), None)
            build("changed_reached", bundle.replace(b"fn activate_reached(", b"fn changed_reached("), None)
            build("missing", bundle.replace(join, b""), None)
            build("renamed", bundle.replace(b"fn activate_issued_program(", b"fn changed_issued_program("), None)
            print(
                f"direct issued_launch passed: driver={comp.digest[:8]} image={cold['candidate_sha256'][:8]} "
                f"bytes={cold['candidate_bytes']} laws={len(laws)} reused={warm['work']['reused']} "
                f"compiled_reused={warm['work']['compile']['reused']}",
                flush=True,
            )


if __name__ == "__main__":
    if sys.argv[1:] == ["--direct"]:
        run_direct()
        sys.exit(0)
    with tempfile.TemporaryDirectory() as tmp:
        if sys.argv[1] == "--depot":
            stage(Path(tmp), depot=True)
            subprocess.run([sys.argv[2], "test", "--all", tmp, *sys.argv[3:], "--rerun",
                            "--exact", "local/net_host@1/net_host/paid_depot_uses_installed_grant",
                            "--exact", "local/net_host@1/net_host/depot_install_never_recovers_a_denied_peer",
                            "--exact", "local/net_host@1/net_host/depot_slot_rejects_a_different_run"], check=True)
            sys.exit(0)
        stage(Path(tmp))
        subprocess.run([sys.argv[1], "test", "--all", tmp, *sys.argv[2:], "--rerun",
                        "--exact", "local/net_host@1/net_host/issue_only_selected_launch",
                        "--exact", "local/net_host@1/net_host/issued_ids_survive_exit_and_exhaustion",
                        "--exact", "local/net_host@1/net_host/issued_producer_joins_admission_and_issuer",
                        "--exact", "local/net_host@1/net_host/producer_refuses_substituted_identity_and_broader_scope_without_effect",
                        "--exact", "local/net_host@1/net_host/producer_binds_exact_unit_and_rejects_reused_scheduler_slots",
                        "--exact", "local/net_host@1/net_host/producer_keeps_scoped_client_distinct_and_monotonic"], check=True)
