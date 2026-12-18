"""Direct entry checks on the two registered Linux shells."""
from pathlib import Path
import subprocess

from registered_shell import expect, standalone


def check_direct_entries(compiler, x86, arm, work, arm_runner):
    vectors = Path("core/std/tests/check.hirsel").read_bytes()
    source = vectors[:vectors.index(b"fn stripes_step_bound(")].replace(b"check.", b"std.check.") + b"""
fn main() -> i64 {
    if !published_vectors() { return 1 }
    if !reference_lengths() { return 2 }
    if !streaming_splits() { return 3 }
    if !streaming_block_boundaries() { return 4 }
    let b = image()
    for n in 0u64 .. 241 {
        let mut s = std.check.start()
        std.check.add(mut s, b, 11, 11 + n)
        if std.check.finish(s) != HASHES[n] { return 5 }
    }
    0
}
"""
    units = [("std.check", Path("core/std/check.hirsel").read_bytes()), ("main", source)]
    for arch, kit, runner in (("x86", x86, []), ("arm", arm, arm_runner)):
        image = standalone(compiler, kit, units, [], work / ("xxh3-" + arch))
        expect(subprocess.run([*runner, image], capture_output=True), 0, b"")

    shell, pin = arm
    source = b"fn main(c: Clock) -> Result[(), Exit] { Ok(()) }\n"
    refused = subprocess.run([compiler, "standalone", "--shell", str(len(shell)), "--descriptor", pin,
                              "--grant", "Clock", f"main:{len(source)}"], input=shell + source, capture_output=True)
    expect(refused, 70, b"", b"unsupported AArch64 entry capability\n")
