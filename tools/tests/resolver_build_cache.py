"""Private Direct resolver laws. Run python3 -B -m tools.tests.resolver_build_cache.

The fixture uses the std.net IP parser only. It grants no network access and
does not exercise the host resolver or the selective receive implementation.
"""

from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import Mock, patch

from tools.compiler_cycle.build_cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.development import PIN, check_image
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.producer import fresh_layout
from tools.compiler_cycle.seed import load_bootstrap
from tools.compiler_cycle.session import isolated_command
from tools.lib.hashutil import sha256_bytes

CORE = Path(__file__).resolve().parents[2] / "core"
STD = ("char", "int", "list", "net", "sha256", "string-find", "string-unicode", "string", "utf8")
SOURCES = ("broker", "worker", "client", "ceiling", "stream")
LAWS = {"resolver_laws": 12, "stream_laws": 4}
WORKSPACE = ("hirsel.hcfg", "hirsel.lock")
RESOLVER_ROW = b'''        ("local/resolver_host@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "resolver",
            ),
            edges: ["std@1"],
        )),'''
STD_ROW = b'''        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),'''


def component(root, suite):
    units = [("std." + stem.partition("-")[0], CORE / "std" / (stem + ".hirsel")) for stem in STD]
    units.extend(("resolver_host", root / (stem + ".hirsel")) for stem in SOURCES)
    units.append(("laws", root / (suite + ".hirsel")))
    units.append(("manifest", root / "hirsel.hcfg"))
    units.extend((name, root.parent / name) for name in WORKSPACE)
    return ComponentSpec("resolver-host." + suite + ".v2", tuple(units))


def tests_in(data):
    return re.findall(rb"^@test\nfn (\w+)\(", data, re.MULTILINE)


def layout(producer, units, work):
    # The standalone producer needs a single entry in the private source unit.
    # Preserve the law bodies, reporting each name only after it returns Ok.
    (_, tests), (_, manifest), (_, workspace), (_, lock) = units[-4:]
    members = load_bootstrap()._list(workspace.decode(), "members") or ""
    # Pin the complete resolver dependency closure independently of sibling packages.
    if (sha256_bytes(manifest) != "532a02638e3e793ec9d0a5860676c23e9242a42b53dbbcb2c3bbc44ffaeda8c2"
            or members.count('"resolver"') != 1
            or lock.count(b'("local/resolver_host@1",') != 1 or RESOLVER_ROW not in lock
            or lock.count(b'("std@1",') != 1 or STD_ROW not in lock):
        raise Refused("resolver source inventory or lock changed")
    names = tests_in(tests)
    entry = b"pub fn main(out: Stdout) -> Result[(), Exit] waits {\n"
    for name in names:
        entry += b'    result.unwrap(' + name + b'())\n    result.unwrap(stdout.write(out,"' + name + b'\\n"))\n'
    sources = [data for name, data in units if name == "resolver_host"]
    source = b"\n".join([*sources, tests.replace(b"@test\n", b""), entry + b"    Ok(())\n}\n"])
    path = work / "laws"
    result = fresh_layout(producer["path"], producer["kit"], [*units[:len(STD)], ("resolver_host", source)],
                          path, expected_sha256=producer["record"]["producer_sha256"])
    if result["rc"]:
        raise Refused(result["stderr"])
    check_image(producer["kit"], path, "resolver laws")
    image = path.read_bytes()
    if sha256_bytes(image) != result["candidate_sha256"]:
        raise Refused("resolver laws changed after layout")
    return image


class ResolverCacheTest(unittest.TestCase):
    def test_resolver_consumers(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            root = work / "resolver"
            shutil.copytree(CORE / "hosts/resolver", root, symlinks=True)
            for name in WORKSPACE:
                shutil.copyfile(CORE / "hosts" / name, work / name, follow_symlinks=False)
            print("producer", PIN, flush=True)

            def run(label, misses, broken=False):
                results = {}
                with NativeBuildCache.open(work / "cache", create=label == "cold") as cache:
                    for suite, count in LAWS.items():
                        path = work / label / suite
                        expected = tests_in((root / (suite + ".hirsel")).read_bytes())
                        self.assertEqual(len(set(expected)), count)
                        builder = Mock(wraps=layout)
                        result = cache.build_component(component(root, suite), builder=builder, materialize=path)
                        self.assertEqual(builder.call_count, int(suite in misses))
                        self.assertEqual(result.hit, suite not in misses)
                        self.assertEqual(path.read_bytes(), result.data)
                        answer = subprocess.run(isolated_command(path), input=b"", capture_output=True, env={})
                        if broken and suite == "stream_laws":
                            self.assertEqual(answer.returncode, 101)
                            lines = b"\n".join((root / (stem + ".hirsel")).read_bytes()
                                               for stem in (*SOURCES, suite)).replace(b"@test\n", b"").splitlines()
                            line = lines.index(b'    assert(frame.reply == "reply" && frame.service == 2)') + 1
                            self.assertEqual(answer.stderr, f"Fail at resolver_host.hirsel:{line}:5\n".encode())
                            self.assertFalse(answer.stdout)
                        else:
                            self.assertEqual((answer.returncode, answer.stderr), (0, b""))
                            self.assertEqual(answer.stdout.splitlines(), expected)
                        print(label, suite, result.hit, result.digest, answer.returncode, len(answer.stdout.splitlines()),
                              flush=True)
                        results[suite] = (result.key, result.digest)
                return results

            cold = run("cold", LAWS)
            self.assertEqual(run("warm", ()), cold)
            stream = root / "stream_laws.hirsel"
            original = stream.read_bytes()
            # Supply a wrong right tag without changing the assertion that detects it.
            self.assertEqual(original.count(b'Ok((2, "reply"))'), 1)
            stream.write_bytes(original.replace(b'Ok((2, "reply"))', b'Ok((3, "reply"))'))
            changed = run("wrong-tag", ("stream_laws",), broken=True)
            self.assertNotEqual(changed["stream_laws"][1], cold["stream_laws"][1])
            self.assertEqual(changed["resolver_laws"], cold["resolver_laws"])
            stream.write_bytes(original)
            self.assertEqual(run("revert", ()), cold)

            with NativeBuildCache.open(work / "cache", create=False) as cache:
                spec = component(root, "stream_laws")
                dest = work / "refused"
                lookup = cache.lookup

                for name, old, new in (("hirsel.hcfg", b'"resolver"', b'"missing"'),
                                       ("hirsel.lock", b'dir: "resolver"', b'dir: "net"'),
                                       ("hirsel.lock", STD_ROW, b"")):
                    path = work / name
                    saved = path.read_bytes()
                    self.assertEqual(saved.count(old), 1)
                    path.write_bytes(saved.replace(old, new))
                    with self.assertRaisesRegex(Refused, "resolver source inventory or lock changed"):
                        cache.build_component(spec, builder=layout, materialize=dest)
                    self.assertFalse(dest.exists())
                    path.write_bytes(saved)

                def change_after_lookup(scope, key):
                    hit = lookup(scope, key)
                    self.assertIsNotNone(hit)
                    stream.write_bytes(original + b"\n")
                    return hit

                with patch.object(cache, "lookup", side_effect=change_after_lookup):
                    with self.assertRaisesRegex(Refused, "sources changed during lookup"):
                        cache.build_component(spec, builder=layout, materialize=dest)
                self.assertFalse(dest.exists())
                stream.unlink()
                with self.assertRaisesRegex(Refused, "stream_laws.hirsel"):
                    cache.build_component(spec, builder=layout, materialize=dest)
                self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
