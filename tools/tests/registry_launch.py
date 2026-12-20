"""Private, offline Direct laws for shared network client launches.

Execute the selectors and refused scheduler installation with a parsed policy.
The full paid entry is checked up to the live Direct publication refusal.
"""
from contextlib import closing
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from tools.compiler_cycle.cache import NativeBuildCache, _native_tasks_shell, find_hirsel_seed
from tools.compiler_cycle.development import open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.session import ProducerSession, cached_driver
from tools.compiler_cycle.session import isolated_command
from tools.tests.issued_launch import OWNER, ROOT, direct_inputs


def section(path, start, stop):
    data = (ROOT / "core" / (path + ".hirsel")).read_bytes()
    if data.count(start) != 1 or data.count(stop) != 1 or data.index(start) >= data.index(stop):
        raise Refused(f"changed registry law source boundary in {path}")
    return data[data.index(start):data.index(stop)]


def selectors():
    # Keep whole declarations, including the transport error payloads. The
    # server, socket and worker code is outside this preflight law.
    for name in ("hex", "http1", "uri"):
        yield "std." + name, (ROOT / "core/std" / (name + ".hirsel")).read_bytes()
    for name, kind in (("flate", b"FlateError"), ("zstd", b"ZstdError")):
        yield "std." + name, section("std/" + name, b"pub type " + kind + b":", b"pub type Error =")
    yield "std.http_client", b"\n".join((
        section("std/http_client", b"pub type Error:", b"/// Adds an explicit Idempotency-Key"),
        section("std/http_client", b"pub type CodingError:", b"pub type Response ="),
        section("std/http_client-proxy", b"pub type ProxyError:", b"fn decode_basic_auth("),
        section("std/http_client-proxy", b"pub fn proxy_host(", b"pkg fn connect_tcp("),
        (OWNER / "registry_policy_laws.hirsel").read_bytes(),
    ))
    yield "client", b"\n".join((
        section("net_client/client", b"pub type Route:", b"pub opaque type Session"),
        section("net_client/client", b"fn address(", b"fn proxy_policy_from_endpoint("),
    ))
    yield "client_scope", b"\n".join((
        (ROOT / "core/net_client/client_scope.hirsel").read_bytes(),
        (OWNER / "registry_route.hirsel").read_bytes(),
    ))


# The Direct probe calls each test in order and reports its own failure code.
CASES = (
    "net_host/registry_refuses_substitution_before_issuance",
    "net_host/registry_shares_the_issuer_and_keeps_the_connected_port",
    "net_host/depot_launch_keeps_its_paid_scope_separate",
    "net_host/release_binds_each_hop_before_issuance",
    "net_host/catalog_requires_owned_profile_system_and_no_proxy",
    "net_host/package_hops_require_the_selected_kind_and_exact_url",
)


def registry_probe(laws):
    names = re.findall(r"^@test\s+fn\s+(\w+)\(", laws.decode(), re.M)
    if tuple("net_host/" + name for name in names) != CASES:
        raise Refused("registry test selectors differ from the checked source")
    calls = "".join(f"    let Ok(()) = {name}() else {{ return {code} }}\n"
                    for code, name in enumerate(names, 11))
    return (b"\npub fn test_registry() -> i64 {\n" + calls.encode()
            + b"    let Ok(()) = refused_depot_install() else { return 17 }\n"
            + b"    let Ok(()) = refused_unpaid_install() else { return 18 }\n    exercise()\n}\n")


def client_sources():
    from tools.compiler_cycle.seed import hcfg_list

    manifest = hcfg_list

    def sources(name):
        folder = ROOT / "core" / name
        rows = manifest((folder / "hirsel.hcfg").read_text(), "sources")
        for path, module in re.findall(r'\("([^"]+\.hirsel)", "([^"]+)"\)', rows):
            yield module, folder / path

    yield "core.target", (ROOT / "core/core/target.hirsel").read_bytes()
    modules = set("""
        app arc arena base64 bits bitset char check clock codec codec_mismatch codec_sink
        codec_storage codec_walk crc32 crc64avro cursor data dns edge_claim file flate
        float format hex http http1 http_client http_coding http_connection_fields http_date
        http_diagnostics http_fetch http_multipart http_origin http_range http_request http_writer
        https int io json json.budget json.glyphs json_scan json_schema key_sink list map media_type
        net order path path_pattern pem pool rand result rotate router set sha1 sha256 sse stream
        stream_watch string task telemetry time upgrade uri utf8 websocket x509_build x509_key
        zstd zstd_encode
    """.split())
    standard = [(name, path) for name, path in sources("std") if name in modules]
    if {name for name, _ in standard} != modules:
        raise Refused("missing client standard module")
    for name, path in standard:
        yield "std." + name, path.read_bytes()
    for name, path in sources("net_client"):
        yield name, path.read_bytes()
    yield "client_scope", (OWNER / "registry_route.hirsel").read_bytes()
    yield "std.http_client", (OWNER / "registry_policy_laws.hirsel").read_bytes()


def client_kit(work):
    cli = find_hirsel_seed()
    shell = _native_tasks_shell(ROOT, cli.parent)
    if shell is None:
        raise Refused("registry client laws require a staged Network or Sim shell")
    subprocess.run([sys.executable, "-B", OWNER / "guest_install.py", "driver", work / "compiler"], check=True)
    member = "compiler/hirsel-compiler"
    subprocess.run([cli, "lock", member, "--offline"], cwd=work, check=True)
    subprocess.run([cli, "build", member, "--frozen", "-o", "reader"], cwd=work, check=True)
    descriptor = subprocess.check_output([work / "reader"], input=shell)
    if len(descriptor) != 32:
        raise Refused("invalid target shell descriptor")
    return shell, descriptor.hex()


def verify(cache, work):
    driver = work / "driver"
    auth = open_development(work)
    pin = cached_driver(cache, ROOT / "compiler", driver)
    src = work / "src"
    src.mkdir()
    args, bundle, _ = direct_inputs(src)
    units = [(n, p.read_bytes()) for n, p in args if n.startswith("std.")] + list(selectors())
    owner = (OWNER / "registry_launch.hirsel").read_bytes()
    laws = (OWNER / "registry_launch_laws.hirsel").read_bytes()
    probe = registry_probe(laws)
    laws = laws.replace(b"@test\n", b"")
    paid = (OWNER / "depot_scope.hirsel").read_bytes()
    paid_laws = (OWNER / "depot_scope_laws.hirsel").read_bytes()
    with closing(ProducerSession(driver, auth["kit"], pin.digest)) as session:
        def execute(label, binding, expected=42):
            dest = work / label
            source = b"\n".join((bundle, binding, laws, paid, paid_laws, probe))
            entry = b"fn main() -> i64 { net_host.test_registry() }\n"
            result = session.lay_out([*units, ("net_host", source), ("main", entry)], dest)
            if expected is None:
                assert result["rc"] == 65 and not dest.exists(), (label, result)
                return
            assert result["rc"] == 0, (label, result)
            proc = subprocess.run(isolated_command(dest), capture_output=True, env={})
            assert (proc.returncode, proc.stdout, proc.stderr) == (expected, b"", b""), (label, proc)
            return result

        cold = execute("cold", owner)
        warm = execute("warm", owner)
        assert cold["candidate_sha256"] == warm["candidate_sha256"]
        assert warm["work"]["checked"] == 0
        assert warm["work"]["compile"]["compiled"] == 0
        assert warm["work"]["layout"]["rewritten"] == 0
        # A wrong IPv6 prefix width must fail the authorized proxy case.
        assert owner.count(b"=> 128,") == 1
        edit = execute("edit", owner.replace(b"=> 128,", b"=> 127,"), 12)
        assert edit["candidate_sha256"] != cold["candidate_sha256"]
        assert edit["work"]["compile"]["compiled"] == 1
        execute("missing", b"", None)
        execute("changed", owner.replace(b"fn activate_registry(", b"fn changed_registry("), None)
        execute("changed_archive", owner.replace(b"fn activate_archive(", b"fn changed_archive("), None)
        execute("changed_git", owner.replace(b"fn activate_git(", b"fn changed_git("), None)
        execute("changed_depot", owner.replace(b"fn activate_depot(", b"fn changed_depot("), None)
        execute("changed_release", owner.replace(b"fn activate_release(", b"fn changed_release("), None)
        execute("changed_place", owner.replace(b"fn activate_place(", b"fn changed_place("), None)

    # A network-capable shell reaches the client binding check without granting a run.
    with closing(ProducerSession(driver, client_kit(work), pin.digest)) as session:
        typed = b"\n".join((bundle, owner, laws, paid, paid_laws))
        dispatch = (OWNER / "client_dispatch.hirsel").read_bytes()
        checks = (OWNER / "client_dispatch_laws.hirsel").read_bytes()
        sources = [*client_sources(), ("net_host", typed)]
        signature = "pub fn main(t: Tasks, n: Net, c: Clock, r: Random) -> Result[(), Exit] waits"
        refusal = ("Direct client requires authenticated net_rules and scheduler attach_net, "
                   "STEP_PENDING and wake_operation\n")
        control = work / "unbound"
        result = session.lay_out([("main", (signature + " { Ok(()) }\n").encode())], control)
        assert not control.exists() and result["rc"] == 70 and result["stderr"] == refusal, result
        failures = {}
        for label, probe_name, binding in (
            ("absent", "paid_registry_probe", b""),
            ("registry", "paid_registry_probe", dispatch),
            ("stream", "paid_stream_probe", dispatch),
            ("catalog", "paid_catalog_probe", dispatch),
        ):
            entry = (
                f"{signature} {{\n"
                "    net_host.depot_check()?\n"
                f"    net_host.{probe_name}(t, n, c, r)\n"
                "}\n"
            ).encode()
            dest = work / label
            result = session.lay_out([*sources, ("net_host", binding + checks), ("main", entry)], dest)
            assert not dest.exists(), result
            if label == "absent":
                assert result["rc"] == 65 and "unknown function" in result["stderr"], result
            elif result["rc"] != 70 or result["stderr"] != refusal:
                failures[label] = (result["rc"], result["stderr"])
        assert not failures, (refusal, failures)
        print(f"client preflight passed driver={pin.digest} image={cold['candidate_sha256']} "
              f"warm={warm['work']['compile']} edit={edit['work']['compile']}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        verify(cache, Path(tmp))
