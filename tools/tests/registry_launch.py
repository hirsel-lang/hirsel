"""Private, offline Direct laws for shared network client launches.

Execute the selectors and refused scheduler installation with a parsed policy.
The full paid entry is checked up to the live Direct publication refusal.
"""
from contextlib import closing
from pathlib import Path
import re
import subprocess
import tempfile

from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.development import open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import ProducerSession, cached_driver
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
)


def registry_probe(laws):
    names = re.findall(r"^@test\s+fn\s+(\w+)\(", laws.decode(), re.M)
    if tuple("net_host/" + name for name in names) != CASES:
        raise Refused("registry test selectors differ from the checked source")
    calls = "".join(f"    let Ok(()) = {name}() else {{ return {code} }}\n"
                    for code, name in enumerate(names, 11))
    return (b"\npub fn test_registry() -> i64 {\n" + calls.encode()
            + b"    let Ok(()) = refused_depot_install() else { return 16 }\n    exercise()\n}\n")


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
        execute("changed_depot", owner.replace(b"fn activate_depot(", b"fn changed_depot("), None)
        execute("changed_release", owner.replace(b"fn activate_release(", b"fn changed_release("), None)
        execute("changed_place", owner.replace(b"fn activate_place(", b"fn changed_place("), None)
        # Reach the real paid dispatch with a scheduler that refuses installation.
        # This checks the capability tuple and Job layout without issuing a grant.
        typed = b"\n".join((bundle, owner, laws, paid, paid_laws))
        entry = (b"pub fn main(t: Tasks, n: Net, c: Clock, r: Random) -> Result[(), Exit] waits { "
                 b"net_host.depot_check() }\n")
        dest = work / "paid"
        result = session.lay_out([*units, ("net_host", typed), ("main", entry)], dest)
        assert result["rc"] == 70 and not dest.exists(), result
        assert "Direct client requires authenticated net_rules" in result["stderr"], result
        print(f"client preflight passed driver={pin.digest} image={cold['candidate_sha256']} "
              f"warm={warm['work']['compile']} edit={edit['work']['compile']}")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp, NativeBuildCache.open() as cache:
        verify(cache, Path(tmp))
