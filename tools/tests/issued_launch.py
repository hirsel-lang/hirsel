"""Stage the private launcher with the checked net host and no live grants."""
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
NET = ROOT / "core/hosts/net"
OWNER = ROOT / "tools/self-hosting"


def stage(dest):
    def source(path):
        shutil.copyfile(path, dest / path.name)
        return f'("{path.name}", "net_host")'

    production = [source(path) for path in sorted(NET.glob("*.hirsel"))
                  if not path.name.startswith("tls_") and not path.name.endswith("laws.hirsel")]
    production.append(source(OWNER / "issued_launch.hirsel"))
    production.append(source(OWNER / "u18_launch_producer.hirsel"))
    tests = [source(NET / "laws.hirsel"), source(NET / "launch_laws.hirsel"),
             source(NET / "producer_laws.hirsel"), source(OWNER / "issued_launch_laws.hirsel")]
    (dest / "hirsel.hcfg").write_text(f'''pkg_v1.Package(
    name: "local/net_host", version: "1.0.0", min_hirsel: "0.6.0", charge: ChargeV1,
    sources: [{", ".join(production)}],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    tests: Some(Tests(sources: [{", ".join(tests)}], grants: [], runs: [])),
)
''')


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        stage(Path(tmp))
        subprocess.run([sys.argv[1], "test", tmp, *sys.argv[2:], "--rerun",
                        "--exact", "local/net_host@1/net_host/issue_only_selected_launch",
                        "--exact", "local/net_host@1/net_host/issued_ids_survive_exit_and_exhaustion",
                        "--exact", "local/net_host@1/net_host/issued_producer_joins_admission_and_issuer",
                        "--exact", "local/net_host@1/net_host/producer_refuses_substituted_identity_and_broader_scope_without_effect",
                        "--exact", "local/net_host@1/net_host/producer_binds_exact_unit_and_rejects_reused_scheduler_slots",
                        "--exact", "local/net_host@1/net_host/producer_keeps_scoped_client_distinct_and_monotonic"], check=True)
