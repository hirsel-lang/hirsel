"""Direct entry checks on the two registered Linux shells."""
from pathlib import Path
import subprocess

from registered_shell import expect, standalone


def check_integer_assertions(compiler, kit, work, runner):
    # PROG-3. The second operand observes the first call's mutation. Re-evaluating
    # either expression changes the expected detail.
    cases = [
        ("order", b"""fn next(mut n: u8) -> u8 { n += 1
    n }
fn main() -> i64 {
    let mut n = 40u8
    assert(next(mut n) == next(mut n))
    0
}
""", b"5:5: differ: 41 vs 42"),
        ("wide", b"""fn main() -> i64 {
    assert(0xffffffffffffffffu64 < 0u64)
    0
}
""", b"2:5: left = 18446744073709551615, right = 0"),
        ("signed", b"""fn main() -> i64 {
    assert((-9223372036854775807i64 - 1) == -1i64)
    0
}
""", b"2:5: differ: -9223372036854775808 vs -1"),
        ("narrow", b"""fn main() -> i64 {
    assert(-9i8 != -9i8)
    0
}
""", b"2:5: left = -9, right = -9"),
        ("caught", b"""fn main() -> i64 {
    let Ok(Error(_)) = isolate(fn() -> i64 { assert(7u8 == 8)
        0 }) else { return 1 }
    assert(41u8 == 0u8)
    0
}
""", b"4:5: differ: 41 vs 0"),
    ]
    for label, src, suffix in cases:
        image = standalone(compiler, kit, [("app/tests/laws.hirsel", src)], [], work / label)
        result = subprocess.run([*runner, image], capture_output=True)
        expect(result, 101, b"", b'Fail("assert") at app/tests/laws.hirsel:' + suffix + b"\n")
    cleanup = b"""resource type Note { err: Stderr } drop(n) {
    let _ = stderr.write(n.err, "cleanup\\n")
}
pub fn main(err: Stderr) -> Result[(), Exit] waits {
    let Ok(note) = Note(err: err) else { fail("note") }
    assert(42u8 == 0)
    Ok(())
}
"""
    image = standalone(compiler, kit, [("app/tests/laws.hirsel", cleanup)],
                       [], work / "cleanup")
    expect(subprocess.run([*runner, image], capture_output=True), 101, b"",
           b'cleanup\nFail("assert") at app/tests/laws.hirsel:6:5: differ: 42 vs 0\n')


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
        assertions = work / ("assertions-" + arch)
        assertions.mkdir()
        check_integer_assertions(compiler, kit, assertions, runner)

    shell, pin = arm
    source = b"fn main(c: Clock) -> Result[(), Exit] { Ok(()) }\n"
    refused = subprocess.run([compiler, "standalone", "--shell", str(len(shell)), "--descriptor", pin,
                              "--grant", "Clock", f"main:{len(source)}"], input=shell + source, capture_output=True)
    expect(refused, 70, b"", b"unsupported AArch64 entry capability\n")
