"""Offline Direct worker, using the checked delivery law owners and a synthetic C5 list."""

from pathlib import Path
import struct
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import resolver_row as row
from tools.compiler_cycle.build_cache import NativeBuildCache
from tools.compiler_cycle.errors import Refused
from tools.lib.hashutil import sha256_bytes, sha256_file

HERE = row.HERE
EXTRA = b"""
fn row_codes(out: Stdout) waits {
    for name in ["Negative.", "Distinct."] {
        let Work(charge: take charge, ..) = admitted(out, 1, 4096)
        let Ok(System(take state, code)) = resolver_lookup(take charge, Lookup(name: clone(name), capacity: 2)) else {
            fail("lookup did not run")
        }
        let answer = released(take state, code, true)
        if name == "Negative." {
            assert(code == -3 && answer == Some(Error(Resolver(-3))))
        } else {
            assert(code == 0 && answer == Some(Ok([V4(192,0,2,17),V6(0,0,0,0,0,0,0,1)])))
        }
    }
}
"""


def program(cache, work):
    owners = (HERE / "resolver_worker_laws.hirsel").read_bytes()
    start = owners.index(b"fn resolver_lookup_rows(")
    end = owners.index(b"fn settle_reservation(", start)
    laws = (HERE / "resolver_delivery_laws.hirsel").read_bytes()
    if laws.count(b"    fixed_worker(out)") != 1:
        raise Refused("missing fixed worker law")
    laws = laws.replace(b"    fixed_worker(out)", b"    fixed_worker(out)\n    row_codes(out)")
    source = b"\n".join((
        row.WORKER.read_bytes(),
        (row.ROOT / "core/hosts/resolver_startup/completion.hirsel").read_bytes(),
        (HERE / "resolver_delivery.hirsel").read_bytes(),
        (HERE / "resolver_worker.hirsel").read_bytes(),
        laws, owners[:start] + owners[end:], EXTRA,
    ))
    pin = "".join(f"\\x{byte:02x}" for byte in bytes.fromhex(sha256_bytes(source)))
    tool = row.builder(cache, work, [
        ("native", HERE / "resolver_row_laws.hirsel"),
        ("native", f'fn law_pin() -> Bytes {{ b"{pin}" }}\n'.encode()),
        ("kernel", b"pub fn launcher_object(take raw: Bytes) -> Result[Bytes,String] { native.resolver_law(take raw, []) }\n"),
        ("main", HERE / "resolver_row_builder.hirsel"),
    ], "resolver-law")
    write_entry(work, row.emit(work / tool.name, tool.digest, source))


def write_entry(work, image):
    first, end, size = struct.unpack_from("<3Q", image)
    if not (0 < first < end < size < len(image) - 24 and
            image[24 + first:24 + end] == b"\x0f\x0b" + b"\xcc" * 62):
        raise Refused("wrong resolver import slot")
    (work / "program").write_bytes(image)
    (work / "entry.s").write_text(f'''.intel_syntax noprefix
.text
.global _start
_start:
    lea rbx, [rip + .Lpool]
    mov rdi, [rsp]
    lea r12, [rsp + 8]
    mov rsi, r12
    .incbin "program",24,{first}
    jmp hirsel_direct_lookup_launcher
    .fill 59,1,0xcc
    .incbin "program",{24 + end},{size - end}
.section .rodata,"a",@progbits
.Lpool:
    .incbin "program",{24 + size}
.section .note.GNU-stack,"",@progbits
''')


def execute(work, objects, fault=0):
    command = ["cc", "-O2", "-nostdlib", "-static", "-no-pie", "-o", "law", "entry.s",
               HERE / "resolver_row_law.c"]
    for obj in objects:
        path = work / (obj.name + ".o")
        path.write_bytes(obj.data)
        command.append(path)
    if fault:
        (work / "fault.s").write_text(f'''.intel_syntax noprefix
.text
.global __wrap_hirsel_direct_consume_launcher
__wrap_hirsel_direct_consume_launcher:
    sub rsp, 8
    call __real_hirsel_direct_consume_launcher
    add rsp, 8
    mov eax, 1
    mov edx, {fault}
    ret
.section .note.GNU-stack,"",@progbits
''')
        command.extend(["-Wl,--wrap=hirsel_direct_consume_launcher", "fault.s"])
    subprocess.run(command, cwd=work, check=True)
    run = subprocess.run([work / "law"], cwd=work, capture_output=True, env={}, input=b"")
    return run.returncode, run.stdout, run.stderr


class ResolverRowTest(unittest.TestCase):
    def test_worker(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, hit in (("cold", False), ("warm", True)):
                with NativeBuildCache.open(root / "cache", create=not hit) as cache:
                    objects = row.launcher(cache, root / name)
                    self.assertEqual([o.hit for o in objects], [hit] * 3)
                    print(name, sha256_file(root / name / "driver"), [(o.name, o.digest) for o in objects], flush=True)
                    if not hit:
                        cold = objects
                        program(cache, root)
                    else:
                        self.assertEqual([o.data for o in objects], [o.data for o in cold])
                    self.assertEqual(execute(root, objects), (0, (
                        b"free\nsettled\npublished\nfree\nsettled\ndiscarded\n"
                        b"free\nsettled\npublished\nunpin\nsettled\nfree\nsettled\nresolver delivery passed\n"
                    ), b""))
            for status, cause in ((7, b"Capacity"), (8, b"Division")):
                self.assertEqual(execute(root, objects, status), (101, b"free\nsettled\nfaulted\n", cause))

            with NativeBuildCache.open(root / "cache", create=False) as cache:
                bridge = root / "changed.s"
                bridge.write_bytes(row.BRIDGE.read_bytes() + b"\n.text\nint3\n")
                with patch.object(row, "BRIDGE", bridge):
                    edited = row.launcher(cache, root / "edit")
                self.assertEqual([o.hit for o in edited], [True, True, False])
                self.assertNotEqual(edited[2].digest, cold[2].digest)
                self.assertEqual(edited[2].data[:4], b"\x7fELF")
                shadow = root / "worker.hirsel"
                source = row.WORKER.read_bytes()
                with patch.object(row, "WORKER", shadow):
                    with self.assertRaisesRegex(Refused, "cannot open"):
                        row.launcher(cache, root / "missing")
                    shadow.write_bytes(row.TARGET)
                    with self.assertRaisesRegex(Refused, "resolver object role mismatch"):
                        row.launcher(cache, root / "swapped")
                    shadow.write_bytes(source + b"\n")
                    with self.assertRaisesRegex(Refused, "unexpected resolver owner"):
                        row.launcher(cache, root / "changed")
            tool = root / "warm/resolver-builder"
            for bad in (b"embed x86_64-unknown-linux-gnu", b"launcher aarch64-unknown-linux-gnu"):
                with self.assertRaisesRegex(Refused, "unexpected resolver owner"):
                    row.emit(tool, sha256_file(tool), bad)


if __name__ == "__main__":
    unittest.main()
