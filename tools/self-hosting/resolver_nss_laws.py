"""Single-threaded x86-64 Linux Direct launcher law with the GNU NSS fixture."""

from pathlib import Path
import socket
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import resolver_row as row
from resolver_row_laws import write_entry
from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes, sha256_file
from tools.tests.resolver_build_cache import CORE, SOURCES, STD

HERE = row.HERE
NSS = row.ROOT / "crates/hirsel-core-driver/src/testdata/resolver_nss.c"
IMPORTS = row.ROOT / "crates/hirsel-core-layout/src/stack/resolver.c"


def staged(units):
    bodies = []
    libraries = []
    for name, data in units:
        if name.startswith("std."):
            libraries.append((name[4:], data))
            continue
        if name == "resolver_worker_laws":
            start = data.index(b"fn resolver_lookup_rows(")
            data = data[:start] + data[data.index(b"fn settle_reservation(", start):]
        if name == "resolver_delivery_laws":
            if data.count(b"    fixed_worker(out)") != 1:
                raise Refused("missing worker law")
            data = data.replace(b"    fixed_worker(out)", b"    nss_laws(out)")
        bodies.append(data)
    source = bytearray(b"\n".join(bodies) + b"\n")
    offsets = []
    for module, data in libraries:
        offsets.append(f'("{module}",{len(source)})')
        source.extend(data)
    return bytes(source), ",".join(offsets)


def build(cache, work, law):
    units = [(name, CORE / "hosts/resolver" / (name + ".hirsel")) for name in SOURCES]
    units.append(("completion", CORE / "hosts/resolver_startup/completion.hirsel"))
    units.extend((name, HERE / (name + ".hirsel")) for name in (
        "resolver_delivery", "resolver_worker", "resolver_worker_laws", "resolver_delivery_laws"))
    units.append(("nss", law))
    units.extend(("std." + stem.partition("-")[0], CORE / "std" / (stem + ".hirsel")) for stem in STD)
    source, offsets = staged([(name, path.read_bytes()) for name, path in units])
    pin = "".join(f"\\x{byte:02x}" for byte in bytes.fromhex(sha256_bytes(source)))
    tool = row.builder(cache, work, [
        ("native", HERE / "resolver_row_laws.hirsel"),
        ("native", f'fn law_pin() -> Bytes {{ b"{pin}" }}\n'.encode()),
        ("native", f'pub fn source_size() -> u64 {{ {len(source)} }}\n'
                 f'pub fn libraries() -> List[(String,u64)] {{ [{offsets}] }}\n'.encode()),
        ("main", HERE / "resolver_nss_builder.hirsel"),
    ], "resolver-nss-builder")
    spec = ComponentSpec("resolver-nss", tuple(units),
                         deps=(("builder", tool.digest), ("recipe", sha256_file(Path(__file__)))))

    def emit(_auth, resolved, _tmp):
        if staged(resolved) != (source, offsets):
            raise Refused("resolver source changed after pinning")
        return row.emit(work / tool.name, tool.digest, source)

    return spec, cache.build_component(spec, builder=emit)


def link(work, image, objects):
    write_entry(work, image.data)
    subprocess.run(["cc", "-shared", "-fPIC", NSS, "-o", "libnss_hirsellaw.so.2"], cwd=work, check=True)
    command = ["cc", "-O2", "-nostartfiles", "-no-pie", "-o", "law", "entry.s", IMPORTS,
               HERE / "resolver_nss_probe.c", "-Wl,--wrap=getaddrinfo,--wrap=freeaddrinfo"]
    for obj in objects:
        path = work / (obj.name + ".o")
        path.write_bytes(obj.data)
        command.append(path)
    subprocess.run(command, cwd=work, check=True)
    return subprocess.run([work / "law"], cwd=work, capture_output=True, input=b"",
                          env={"LD_LIBRARY_PATH": str(work)})


class ResolverNssTest(unittest.TestCase):
    def check_answers(self, run):
        self.assertEqual(run.returncode, 0, (run.stdout, run.stderr))
        events = run.stderr.splitlines()
        self.assertEqual(events.count(b"resolver called"), 7, events)
        v4 = b"\x04\xc0\x00\x02\x11"
        v6 = b"\x06" + bytes(15) + b"\x01"
        orders = {socket.AF_INET: (v4, v6), socket.AF_INET6: (v6, v4)}
        expected = b"refused\n"
        for name in (b"DUP.TEST.", b"relative"):
            self.assertEqual(events.pop(0), b"resolver called")
            prefix, family = events.pop(0).rsplit(b" ", 1)
            self.assertEqual(prefix, b"oracle " + name)
            first, second = orders[int(family)]
            expected += b"settled\n\0" + first + second + b"\0settled\n\0" + first + b"\0"
        expected += b"settled\n\0" + first + second + b"\0settled\nresolver delivery passed\n"
        calls = [b"DUP.TEST."] * 2 + [b"relative"] * 2 + [b"sts.test"]
        self.assertEqual(events, [event for name in calls for event in
                                  (b"lookup " + name, b"resolver called", b"free")] + [b"lookup no-record.test"])
        self.assertEqual(run.stdout, expected)
        print(run.stderr.decode(), end="", flush=True)

    def test_authorized_lookups(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            law = root / "nss.hirsel"
            original = (HERE / "resolver_nss_laws.hirsel").read_bytes()
            law.write_bytes(original)
            for label, hit in (("cold", False), ("warm", True)):
                work = root / label
                with NativeBuildCache.open(root / "cache", create=not hit) as cache:
                    spec, image = build(cache, work, law)
                    objects = row.launcher(cache, work / "objects")
                    self.assertEqual([o.hit for o in [image, *objects]], [hit] * 4)
                    print(label, sha256_file(work / "driver"), image.digest, flush=True)
                    if hit:
                        self.assertEqual(cold, image.data)
                    else:
                        cold = image.data
                    self.check_answers(link(work, image, objects))
            with NativeBuildCache.open(root / "cache", create=False) as cache:
                allowed = b"    nss_answers(out, ceiling, cred, source)"
                self.assertEqual(original.count(allowed), 1)
                law.write_bytes(original.replace(allowed, b""))
                work = root / "denied"
                _, edit = build(cache, work, law)
                self.assertFalse(edit.hit)
                self.assertNotEqual(edit.digest, image.digest)
                reused = row.launcher(cache, work / "objects")
                self.assertTrue(all(o.hit for o in reused))
                denied = link(work, edit, reused)
                self.assertEqual((denied.returncode, denied.stdout, denied.stderr),
                                 (0, b"refused\nresolver delivery passed\n", b""))
                print("denied only", edit.digest, "zero libc calls", flush=True)
                law.write_bytes(original)
                restored = cache.build_component(spec)
                self.assertTrue(restored.hit)
                self.assertEqual(restored.data, cold)
                lookup = cache.lookup

                def change_after_lookup(scope, key):
                    found = lookup(scope, key)
                    self.assertIsNotNone(found)
                    law.write_bytes(original + b"\n")
                    return found

                dest = root / "refused"
                with patch.object(cache, "lookup", side_effect=change_after_lookup):
                    with self.assertRaisesRegex(Refused, "sources changed during lookup"):
                        cache.build_component(spec, materialize=dest)
                self.assertFalse(dest.exists())
                law.unlink()
                with self.assertRaisesRegex(Refused, "cannot open"):
                    cache.build_component(spec, materialize=dest)
                self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
