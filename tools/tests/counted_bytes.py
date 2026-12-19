"""Private Direct Arc[Bytes] controls on both unmodified Linux empty shells.

Run under the bounded consumer with HIRSEL_AARCH64_SYSROOT set to the LP64
guest sysroot. The checkout launcher exercises the package separately.
"""
import hashlib
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT), str(ROOT / "tools/self-hosting")]
import empty_shell_laws
from tools.compiler_cycle import session as producer
from tools.compiler_cycle.cache import NativeBuildCache, ensure_empty_shell


PRICE = b'''fn main() -> i64 {
    let Ok(()) = (bound bytes 40 {
        let a = arc.new(b"retained")
        let b = arc.share(a)
        drop(take a)
        let Error(cap) = (bound bytes 1 { () }) else { fail("non-last refunded") }
        assert(cap.requested == 1 && cap.available == 0)
        if true {
            let content: View[Bytes] = list.slice(b, 1, 4)
            assert(list.len(content) == 3 && content[0] == 101 && content[1] == 116 && content[2] == 97)
        }
        drop(take b)
        let Error(after) = (bound bytes 41 { () }) else { fail("excess refund") }
        assert(after.requested == 41 && after.available == 40)
        let Ok(()) = (bound bytes 40 { () }) else { fail("no last refund") }
    }) else { return 7 }
    0
}
'''
SINGLE = b'''fn main() -> i64 {
    let Ok(()) = (bound bytes 32 {
        let a = arc.new(b"")
        drop(take a)
        let Ok(()) = (bound bytes 32 { () }) else { fail("node refund") }
    }) else { return 7 }
    0
}
'''
UNDER = b'''fn main() -> i64 {
    let Ok(()) = (bound bytes 39 {
        let a = arc.new(b"retained")
        drop(take a)
    }) else { return 7 }
    0
}
'''
EVICT = b'''fn main() -> i64 {
    let a = arc.new(b"retained")
    let b = arc.share(a)
    let content: View[Bytes] = list.slice(b, 1, 4)
    drop(take a)
    let other = arc.new(b"replaced")
    if list.compare_bytes(content, b"eta") != Equal { return 9 }
    drop(take other)
    0
}
'''


def check(driver, work, triple, emulator):
    work = work / triple
    work.mkdir()
    info = ensure_empty_shell(target=triple)
    shell = info["shell"].read_bytes()
    pin = info["receipt"]["descriptor_digest"]
    inventory = empty_shell_laws.read_empty_shell(triple, shell)
    empty_shell_laws.check_negative_oracles(
        triple, shell, info["shell"].with_name("link.map").read_text(), inventory, None)

    def args(data, desc=pin, raw=shell):
        return ["--shell", str(len(raw)), "--descriptor", desc, f"main:{len(data)}"]

    def emit(source):
        proc = subprocess.run([driver, "standalone", *args(source)], input=shell + source, capture_output=True)
        assert not proc.returncode and not proc.stderr, (triple, proc.returncode, proc.stderr)
        assert proc.stdout.startswith(b"\x7fELF") and b"hirsel_core_" not in proc.stdout
        return proc.stdout

    def execute(name, image, rc=0, err=b""):
        path = work / name
        path.write_bytes(image)
        path.chmod(0o500)
        proc = subprocess.run([*emulator, path], env={}, capture_output=True, timeout=10)
        got = (proc.returncode, proc.stdout, proc.stderr)
        assert got == (rc, b"", err), (triple, name, got)
        print(triple, name, hashlib.sha256(image).hexdigest(), rc, flush=True)

    def refuse(data=PRICE, raw=shell, desc=pin, mode="standalone"):
        flags = args(data, desc, raw) if mode == "standalone" else [f"main:{len(data)}"]
        proc = subprocess.run([driver, mode, *flags], input=raw + data, capture_output=True)
        assert proc.returncode == 70 and not proc.stdout and proc.stderr, (triple, proc.returncode, proc.stderr)

    price = emit(PRICE)
    execute("price", price)
    execute("single", emit(SINGLE))
    execute("under", emit(UNDER), 101, b"Capacity at main.hirsel:3:17\n")
    execute("evict", emit(EVICT))
    # The independent checked graph law executes this very same source
    # and also checks that no allocation remains live after the call.
    law = ROOT / "compiler/hirsel-compiler/tests/view_match_laws.hirsel"
    body = law.read_text().split("fn direct_borrows_a_counted_record_without_transferring_its_fields()", 1)[1]
    fixture = body.split("    assert(rn_gave(source, 42,", 1)
    assert len(fixture) == 2
    source = "\n".join(line.split("#|", 1)[1] for line in fixture[0].splitlines() if "#|" in line)
    execute("record", emit(source.encode()), 42)
    # Seed only the initial count in a disposable copy. The real share
    # instruction sequence, failure edge, shell and producer stay untouched.
    if emulator:
        init, maximum = "290080d2090000f9010080d2c0035fd6", "09008092090000f9010080d2c0035fd6"
    else:
        init, maximum = "48c7070100000031d2c3", "48c707ffffffff31d2c3"
    assert price.count(bytes.fromhex(init)) == 1
    execute("overflow", price.replace(bytes.fromhex(init), bytes.fromhex(maximum)),
            102, b"run stop: CountOverflow\n")

    refuse(desc="0" * 64)
    refuse(raw=shell.replace(empty_shell_laws.EMPTY_ABI_TEXT, empty_shell_laws.EMPTY_ABI_TEXT.replace(b"v1", b"v2")))
    refuse(raw=shell.replace(b".hirsel_task_abi", b".xirsel_task_abi"))
    refuse(raw=price)
    refuse(data=b"fn main() -> i64 { let a = arc.new(3u64)\n drop(take a)\n 0 }\n")
    refuse(data=b"pub fn main(t: Tasks) -> Result[(), Exit] waits { Ok(()) }\n")
    if not emulator:
        refuse(raw=b"", mode="native-object")
    request = f"request standalone {len(shell)+len(PRICE)} {' '.join(args(PRICE))}\n".encode() + shell + PRICE
    proc = subprocess.run([driver], input=b"session v1\n" + request * 2, capture_output=True)
    assert not proc.returncode and not proc.stderr
    stream = io.BytesIO(proc.stdout)
    for code, want in [(b"0", price), (b"70", b"counted binding reuse refused\n")]:
        tag, rc, meta, size = stream.readline().split()
        stream.read(int(meta))
        assert tag == b"response" and rc == code and stream.read(int(size)) == want
    assert not stream.read()
    print(triple, "inventory, pin, scope and reuse refusals passed", flush=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        driver = work / "driver"
        with NativeBuildCache.open() as cache:
            built = producer.cached_driver(cache, ROOT / "compiler", driver)
        print("driver", built.digest, flush=True)
        check(driver, work, "x86_64-unknown-linux-gnu", [])
        check(driver, work, "aarch64-unknown-linux-gnu",
              ["qemu-aarch64-static", "-L", os.environ["HIRSEL_AARCH64_SYSROOT"]])
