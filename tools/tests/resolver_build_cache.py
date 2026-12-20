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

from tools.compiler_cycle.cache import ComponentSpec, NativeBuildCache
from tools.compiler_cycle.development import check_image
from tools.compiler_cycle.errors import Refused
from tools.compiler_cycle.session import cached_driver, fresh_layout
from tools.compiler_cycle.seed import hcfg_list
from tools.compiler_cycle.session import isolated_command
from tools.lib.hashutil import sha256_bytes

CORE = Path(__file__).resolve().parents[2] / "core"
STD = ("char", "int", "list", "net", "sha256", "string-find", "string-unicode", "string", "utf8")
SOURCES = ("broker", "worker", "client", "ceiling", "stream")
LAWS = {"resolver_laws": 12, "stream_laws": 5}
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


def component(root, suite, compiler):
    units = [("std." + stem.partition("-")[0], CORE / "std" / (stem + ".hirsel")) for stem in STD]
    units.extend(("resolver_host", root / (stem + ".hirsel")) for stem in SOURCES)
    units.append(("laws", root / (suite + ".hirsel")))
    units.append(("manifest", root / "hirsel.hcfg"))
    units.extend((name, root.parent / name) for name in WORKSPACE)
    return ComponentSpec("resolver-host." + suite + ".v2", tuple(units), deps=(("compiler", compiler.digest),))


def tests_in(data):
    return re.findall(rb"^@test\nfn (\w+)\(", data, re.MULTILINE)


def layout(producer, units, work, *, driver, compiler):
    # The standalone producer needs a single entry in the private source unit.
    # Preserve the law bodies, reporting each name only after it returns Ok.
    (_, tests), (_, manifest), (_, workspace), (_, lock) = units[-4:]
    members = hcfg_list(workspace.decode(), "members") or ""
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
    result = fresh_layout(driver, producer["kit"], [*units[:len(STD)], ("resolver_host", source)],
                          path, expected_sha256=compiler.digest)
    if result["rc"]:
        raise Refused(result["stderr"])
    check_image(producer["kit"], path, "resolver laws")
    image = path.read_bytes()
    if sha256_bytes(image) != result["candidate_sha256"]:
        raise Refused("resolver laws changed after layout")
    return image


class ResolverCacheTest(unittest.TestCase):
    def test_metered_delivery(self):
        # The frozen seed predates generic resource cleanup and static byte lending.
        tools = CORE.parent / "tools/self-hosting"
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            driver = work / "driver"
            with NativeBuildCache.open() as cache:
                compiler = cached_driver(cache, CORE.parent / "compiler", driver)
            print("delivery compiler", compiler.digest, flush=True)
            laws = work / "resolver_delivery_laws.hirsel"
            shutil.copyfile(tools / laws.name, laws, follow_symlinks=False)
            binding = work / "resolver_worker_laws.hirsel"
            shutil.copyfile(tools / binding.name, binding, follow_symlinks=False)
            spec = ComponentSpec("resolver-host.delivery.v2", (
                ("worker", CORE / "hosts/resolver/worker.hirsel"),
                ("completion", CORE / "hosts/resolver_startup/completion.hirsel"),
                ("delivery", tools / "resolver_delivery.hirsel"),
                ("entry", tools / "resolver_worker.hirsel"),
                ("binding", binding),
                ("laws", laws),
            ), deps=(("compiler", compiler.digest),))

            def build(producer, units, stage):
                source = b"\n".join(data for _, data in units)
                path = stage / "delivery"
                result = fresh_layout(driver, producer["kit"], [("resolver_host", source)], path,
                                      expected_sha256=compiler.digest)
                self.assertEqual(result["rc"], 0, result["stderr"])
                check_image(producer["kit"], path, "resolver delivery")
                image = path.read_bytes()
                self.assertEqual(sha256_bytes(image), result["candidate_sha256"])
                return image

            trace = (b"released\nsettled\npublished\nreleased\nsettled\ndiscarded\n"
                     b"settled\npublished\nunpin\nresolver delivery passed\n")
            builder = Mock(wraps=build)
            for label, hit in (("cold", False), ("reopen", True)):
                path = work / label
                with NativeBuildCache.open(work / "cache", create=not hit) as cache:
                    result = cache.build_component(spec, builder=builder, materialize=path)
                self.assertEqual(result.hit, hit)
                self.assertEqual(builder.call_count, 1)
                answer = subprocess.run(isolated_command(path), input=b"", capture_output=True, env={})
                self.assertEqual((answer.returncode, answer.stdout, answer.stderr),
                                 (0, trace, b""))
                print(label, "delivery", result.hit, result.digest, flush=True)
            self.assertEqual((work / "cold").read_bytes(), (work / "reopen").read_bytes())

            with NativeBuildCache.open(work / "cache", create=False) as cache:
                # Resume a managed fault at the binding return. No partial answer
                # may reach publication, and both detached owners must clean up.
                source = binding.read_bytes()
                release = b'        result.unwrap(stdout.write(meter.out, "released\\n"))'
                self.assertEqual(source.count(release), 1)
                fault = b'            fail("row failure")'
                binding.write_bytes(source.replace(
                    release, release + b'\n        if name == "Relative." {\n' + fault + b'\n        }'))
                trap = work / "row-fault"
                broken = cache.build_component(spec, builder=builder, materialize=trap)
                self.assertFalse(broken.hit)
                self.assertNotEqual(broken.digest, result.digest)
                failed = subprocess.run(isolated_command(trap), input=b"", capture_output=True, env={})
                lines = b"\n".join(src.read_bytes() for _, src in spec.units).splitlines()
                line = lines.index(fault) + 1
                self.assertEqual((failed.returncode, failed.stdout, failed.stderr),
                                 (101, b"released\nsettled\nfaulted\n",
                                  f"Fail at resolver_host.hirsel:{line}:13\n".encode()))
                binding.write_bytes(source)
                # Change the issuer's token, leaving the receiving assertion intact.
                original = laws.read_bytes()
                self.assertEqual(original.count(b"begin_outside(owner, 77,"), 1)
                laws.write_bytes(original.replace(b"begin_outside(owner, 77,", b"begin_outside(owner, 78,"))
                wrong = work / "wrong-token"
                changed = cache.build_component(spec, builder=builder, materialize=wrong)
                self.assertFalse(changed.hit)
                self.assertNotEqual(changed.digest, result.digest)
                failed = subprocess.run(isolated_command(wrong), input=b"", capture_output=True, env={})
                lines = b"\n".join(src.read_bytes() for _, src in spec.units).splitlines()
                line = lines.index(b"    assert(owner == 41 && token == 77)") + 1
                self.assertEqual((failed.returncode, failed.stdout, failed.stderr),
                                 (101, b"", f"Fail at resolver_host.hirsel:{line}:5\n".encode()))
                laws.write_bytes(original)
                restored = cache.build_component(spec, builder=builder)
                self.assertTrue(restored.hit)
                self.assertEqual(restored.data, result.data)
                lookup = cache.lookup

                def change_binding(scope, key):
                    hit = lookup(scope, key)
                    self.assertIsNotNone(hit)
                    binding.write_bytes(source + b"\n")
                    return hit

                dest = work / "changed"
                with patch.object(cache, "lookup", side_effect=change_binding):
                    with self.assertRaisesRegex(Refused, "sources changed during lookup"):
                        cache.build_component(spec, builder=builder, materialize=dest)
                self.assertFalse(dest.exists())
                binding.write_bytes(source)
                laws.unlink()
                dest = work / "missing"
                with self.assertRaisesRegex(Refused, laws.name):
                    cache.build_component(spec, builder=builder, materialize=dest)
                self.assertFalse(dest.exists())

    def test_resolver_consumers(self):
        with tempfile.TemporaryDirectory() as tmp:
            work = Path(tmp)
            root = work / "resolver"
            shutil.copytree(CORE / "hosts/resolver", root, symlinks=True)
            for name in WORKSPACE:
                shutil.copyfile(CORE / "hosts" / name, work / name, follow_symlinks=False)
            driver = work / "driver"
            with NativeBuildCache.open() as cache:
                compiler = cached_driver(cache, CORE.parent / "compiler", driver)
            print("resolver compiler", compiler.digest, flush=True)

            def emit(producer, units, stage):
                return layout(producer, units, stage, driver=driver, compiler=compiler)

            def run(label, misses, broken=False):
                results = {}
                with NativeBuildCache.open(work / "cache", create=label == "cold") as cache:
                    for suite, count in LAWS.items():
                        path = work / label / suite
                        expected = tests_in((root / (suite + ".hirsel")).read_bytes())
                        self.assertEqual(len(set(expected)), count)
                        builder = Mock(wraps=emit)
                        result = cache.build_component(component(root, suite, compiler), builder=builder, materialize=path)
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
                spec = component(root, "stream_laws", compiler)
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
                        cache.build_component(spec, builder=emit, materialize=dest)
                    self.assertFalse(dest.exists())
                    path.write_bytes(saved)

                def change_after_lookup(scope, key):
                    hit = lookup(scope, key)
                    self.assertIsNotNone(hit)
                    stream.write_bytes(original + b"\n")
                    return hit

                with patch.object(cache, "lookup", side_effect=change_after_lookup):
                    with self.assertRaisesRegex(Refused, "sources changed during lookup"):
                        cache.build_component(spec, builder=emit, materialize=dest)
                self.assertFalse(dest.exists())
                stream.unlink()
                with self.assertRaisesRegex(Refused, "stream_laws.hirsel"):
                    cache.build_component(spec, builder=emit, materialize=dest)
                self.assertFalse(dest.exists())


if __name__ == "__main__":
    unittest.main()
