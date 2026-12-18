"""Laws binding checker_scope request/executable identities onto NativeBuildCache."""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import unittest

from tools.compiler_cycle.build_cache import DevelopmentRequest, NativeBuildCache
from tools.compiler_cycle.development import DESCRIPTOR, PIN, open_development
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import fresh_layout
from tools.compiler_cycle.session import isolated_command


def _u64(v: int) -> bytes:
    return struct.pack("<Q", v)


def _field(data: bytes) -> bytes:
    return _u64(len(data)) + data


def _oracle_request(req: DevelopmentRequest, capture: bytes, standard: bytes) -> bytes:
    h = hashlib.sha256()
    h.update(b"hirsel.direct-development.request.v1\0")
    h.update(req.producer_digest if req.producer_digest is not None else bytes.fromhex(PIN))
    h.update(_field(req.member.encode("utf-8")))
    h.update(_field(req.profile.encode("utf-8")))
    h.update(_field(req.target.encode("utf-8")))
    h.update(b"\x01" if req.frozen else b"\x00")
    h.update(b"\x01" if req.offline else b"\x00")
    if req.test is None:
        h.update(b"\x00")
    else:
        h.update(b"\x01")
        h.update(_field(req.test.encode("utf-8")))
    h.update(req.budgets)
    h.update(_field(standard))
    h.update(_field(capture))
    return h.digest()


def _oracle_executable(
    query: bytes, descriptor: bytes, shell: bytes, grants: tuple[tuple[int, str, bool], ...]
) -> bytes:
    h = hashlib.sha256()
    h.update(b"hirsel.direct-development.executable.v1\0")
    h.update(query)
    h.update(descriptor)
    h.update(_field(shell))
    h.update(_u64(len(grants)))
    for kind, value, read_only in grants:
        h.update(_u64(kind))
        h.update(b"\x01" if read_only else b"\x00")
        h.update(_field(value.encode("utf-8")))
    return h.digest()


class DevIdentityCacheLaws(unittest.TestCase):
    def test_cold_warm_invalidation_and_oracle_parity(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-dev-id-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            budgets = bytes.fromhex("11" * 32)
            req_app = DevelopmentRequest(member="app", profile="dev", budgets=budgets)
            req_other = DevelopmentRequest(member="other", profile="dev", budgets=budgets)
            cap_v1 = b"workspace-capture-v1"
            cap_v2 = b"workspace-capture-v2"
            cap_other = b"other-member-capture"
            std_v1 = b"std-capture-v1"
            desc = bytes.fromhex(DESCRIPTOR)

            with tempfile.TemporaryDirectory(dir=base) as work:
                prod = open_development(Path(work))
                shell = prod["kit"][0]
                bin_path = Path(work) / "app"
                res = fresh_layout(
                    prod["path"],
                    prod["kit"],
                    [("main", b"fn main() -> i64 { 41 }\n")],
                    bin_path,
                    expected_sha256=prod["record"]["producer_sha256"],
                )
                self.assertEqual(res["rc"], 0, res["stderr"])
                exe_bytes = bin_path.read_bytes()

                # 1. Cold: verify independent SHA-256 parity, domain separation, and publish.
                with NativeBuildCache.open(root) as c1:
                    rscope, query = c1.derive_request(req_app, cap_v1, std_v1, producer=prod)
                    self.assertEqual(query, _oracle_request(req_app, cap_v1, std_v1))
                    escope, ekey = c1.derive_executable(req_app, query, desc, shell, (), producer=prod)
                    self.assertEqual(ekey, _oracle_executable(query, desc, shell, ()))
                    self.assertNotEqual(rscope, escope)

                    self.assertIsNone(c1.read_request(req_app, cap_v1, std_v1, producer=prod))
                    self.assertIsNone(c1.read_executable(req_app, query, desc, shell, (), producer=prod))

                    pub_req = c1.publish_request(
                        req_app, cap_v1, std_v1, b"checked-ir-v1", recheck=lambda: (cap_v1, std_v1), producer=prod
                    )
                    pub_exe = c1.publish_executable(
                        req_app, query, desc, shell, exe_bytes, (), recheck=lambda: (query, shell), producer=prod
                    )
                    c1.publish_request(
                        req_other, cap_other, std_v1, b"other-ir", recheck=lambda: (cap_other, std_v1), producer=prod
                    )
                    self.assertFalse(pub_req.hit)
                    self.assertFalse(pub_exe.hit)

                # 2. Warm reuse from a fresh cache instance (empty memory); no compiler invoked.
                mat = base / "materialized-app"
                with NativeBuildCache.open(root) as c2:
                    hit_req = c2.read_request(
                        req_app, cap_v1, std_v1, recheck=lambda: (cap_v1, std_v1), producer=prod
                    )
                    self.assertIsNotNone(hit_req)
                    assert hit_req is not None
                    self.assertTrue(hit_req.hit)
                    self.assertEqual(hit_req.data, b"checked-ir-v1")

                    hit_exe = c2.read_executable(
                        req_app,
                        query,
                        desc,
                        shell,
                        (),
                        recheck=lambda: (query, shell),
                        materialize=mat,
                        producer=prod,
                    )
                    self.assertIsNotNone(hit_exe)
                    assert hit_exe is not None
                    self.assertTrue(hit_exe.hit)
                    self.assertEqual(hit_exe.data, exe_bytes)
                    rc = subprocess.run(isolated_command(mat), capture_output=True, env={}).returncode
                    self.assertEqual(rc, 41)

                    # Domain separation: looking up an executable key under request scope
                    # (or vice versa) fails scope-bound MAC verification.
                    with self.assertRaises(Refused):
                        c2.lookup(rscope, ekey)
                    with self.assertRaises(Refused):
                        c2.lookup(escope, query)

                    # 3. Affected-only invalidation:
                    # Editing capture misses app request/exe; unrelated `other` stays warm.
                    self.assertIsNone(c2.read_request(req_app, cap_v2, std_v1, producer=prod))
                    self.assertIsNotNone(c2.read_request(req_other, cap_other, std_v1, producer=prod))
                    # Editing std misses app request.
                    self.assertIsNone(c2.read_request(req_app, cap_v1, b"std-v2", producer=prod))
                    # Test mode is distinct from production; production stays warm.
                    req_all_tests = DevelopmentRequest(member="app", profile="dev", budgets=budgets, test="")
                    req_one_test = DevelopmentRequest(member="app", profile="dev", budgets=budgets, test="pass")
                    self.assertIsNone(c2.read_request(req_all_tests, cap_v1, std_v1, producer=prod))
                    self.assertIsNone(c2.read_request(req_one_test, cap_v1, std_v1, producer=prod))
                    self.assertIsNotNone(c2.read_request(req_app, cap_v1, std_v1, producer=prod))
                    # Changing layout grants changes executable key while request stays warm.
                    grants = ((1, ".", True),)
                    self.assertEqual(
                        c2.derive_executable(req_app, query, desc, shell, grants, producer=prod)[1],
                        _oracle_executable(query, desc, shell, grants),
                    )
                    self.assertIsNone(c2.read_executable(req_app, query, desc, shell, grants, producer=prod))
                    # Changing MEM-34 budgets or profile misses request.
                    req_bud = DevelopmentRequest(member="app", profile="dev", budgets=bytes.fromhex("22" * 32))
                    req_rel = DevelopmentRequest(member="app", profile="release", budgets=budgets)
                    self.assertIsNone(c2.read_request(req_bud, cap_v1, std_v1, producer=prod))
                    self.assertIsNone(c2.read_request(req_rel, cap_v1, std_v1, producer=prod))
                    # Reverting capture recovers the original warm hit.
                    self.assertIsNotNone(c2.read_request(req_app, cap_v1, std_v1, producer=prod))

    def test_refuses_invalid_inputs_recheck_mismatch_and_tamper(self) -> None:
        with tempfile.TemporaryDirectory(prefix="hirsel-dev-refuse-") as tmp:
            base = Path(tmp)
            root = base / "cache"
            gen = root / "packs" / "g0"
            budgets = bytes.fromhex("11" * 32)
            req = DevelopmentRequest(member="app", profile="dev", budgets=budgets)
            desc = bytes.fromhex(DESCRIPTOR)

            with NativeBuildCache.open(root) as cache:
                # Invalid request/executable inputs refuse with zero writes.
                with self.assertRaises(Refused):
                    cache.derive_request(req, b"", b"")
                with self.assertRaises(Refused):
                    cache.derive_request(
                        DevelopmentRequest(member="app", profile="dev", budgets=budgets, target="aarch64-unknown-linux-gnu"),
                        b"cap",
                    )
                with self.assertRaises(Refused):
                    cache.derive_request(DevelopmentRequest(member="app", profile="dev", budgets=b"short"), b"cap")
                _, query = cache.derive_request(req, b"cap", b"")
                with self.assertRaises(Refused):
                    cache.derive_executable(req, query, b"short", b"shell")
                with self.assertRaises(Refused):
                    cache.derive_executable(req, query, desc, b"")
                self.assertEqual(list(gen.iterdir()), [])

                # Recheck mismatch on publish refuses with zero writes.
                with self.assertRaises(Refused):
                    cache.publish_request(req, b"cap", b"", b"val", recheck=lambda: (b"changed", b""))
                with self.assertRaises(Refused):
                    cache.publish_executable(req, query, desc, b"sh", b"img", recheck=lambda: (query, b"other"))
                self.assertEqual(list(gen.iterdir()), [])

                # Publish valid entries, then refuse on hit-path recheck mismatch without materializing.
                pub = cache.publish_request(req, b"cap", b"", b"val")
                cache.publish_executable(req, query, desc, b"sh", b"img")
                out = base / "should-not-exist"
                with self.assertRaises(Refused):
                    cache.read_request(req, b"cap", b"", recheck=lambda: (b"cap", b"std-changed"))
                with self.assertRaises(Refused):
                    cache.read_executable(req, query, desc, b"sh", recheck=lambda: (b"\x00" * 32, b"sh"), materialize=out)
                self.assertFalse(out.exists())

                # Wrong key and tampered pack refuse.
                with NativeBuildCache.open(root, secret=os.urandom(32), create=False) as wrong:
                    with self.assertRaises(Refused):
                        wrong.read_request(req, b"cap", b"")
                raw = bytearray(pub.pack_path.read_bytes())
                raw[-80] ^= 1
                pub.pack_path.chmod(0o600)
                pub.pack_path.write_bytes(bytes(raw))
                with self.assertRaises(Refused):
                    cache.read_request(req, b"cap", b"")


if __name__ == "__main__":
    unittest.main()
