"""Paired Linux x86-64 + Linux AArch64 (qemu-aarch64) registered-shell parity helpers.

Imported by `tools/self-hosting/registered_shell.py` (Buck `direct-source-shell` gate) to run
compiled ELF binaries on both native x86-64 and `qemu-aarch64` against the reference driver
oracle (exit codes, stderr assertion formatting, Stdout drop order, and live Tasks shells).
Single-arch x86-64 Direct cleanup/growth/isolate laws and AArch64 entry capability gating now
also run in parallel native `@test` in `compiler/hirsel-compiler/tests/direct_entry_laws.hirsel`.
"""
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


def check_cleanup(paired):
    paired("empty_lists", Path(__file__).with_name("empty_lists.hirsel").read_bytes(), "", [], [([], b"", 0, b"", b"")])
    paired("lent_bytes", br"""fn inspect(data: Bytes) -> u64 noalloc {
    list.capacity(data) * 1000 + list.len(data) * 100 + int.widen(data[2])
}

fn generic[T: integer](data: Bytes, n: T) -> u64 noalloc {
    inspect(data)
}

fn change(take data: Bytes) -> u64 {
    let Error(refused) = (bound bytes 1 { () }) else { fail("missing literal charge") }
    assert(refused.requested == 1 && refused.available == 0)
    data[2] = b'Z'
    int.widen(data[2])
}

pub fn main() -> Result[(), Exit] {
    let read: fn(Bytes) -> u64 = inspect
    let Ok(a) = (bound bytes 0 { inspect(br#"a"z"#) }) else { return Error(Exit(status: 1)) }
    let Ok(b) = (bound bytes 0 { generic(b"x\x00z", 1u8) }) else { return Error(Exit(status: 2)) }
    let Ok(c) = (bound bytes 0 { read((b"xyz" : Bytes)) }) else { return Error(Exit(status: 3)) }
    assert(a == 3422 && b == 3422 && c == 3422)
    let Ok(changed) = (bound bytes 8 { change(b"xyz") }) else { return Error(Exit(status: 4)) }
    assert(changed == 90 && inspect(b"xyz") == 3422)
    Ok(())
}
""", "", [], [([], b"", 0, b"", b"")])
    paired("generic_cleanup", b"""resource type Held[T] {
    item: T,
    check_item: fn(T) noalloc,
} drop(h) noalloc {
    (h.check_item)(h.item)
}

fn number(n: u64) noalloc { assert(n == 52) }
fn pair(p: (u64, u64)) noalloc { assert(p == (41, 77)) }

pub fn main() -> Result[(), Exit] {
    let Ok(take a) = Held(item: 52u64, check_item: number) else { fail("number") }
    let Ok(take b) = Held(item: (41u64, 77u64), check_item: pair) else { fail("pair") }
    let Ok(()) = (bound bytes 0 { drop(take b) }) else { fail("drop") }
    drop(take a)
    Ok(())
}
""", "", [], [([], b"", 0, b"", b"")])
    paired("callback_cleanup", b"""resource type Trace {
    out: Stdout,
    tag: String,
} drop(t) {
    let _ = stdout.write(t.out, t.tag)
}

fn trace(out: Stdout, tag: String) -> Trace {
    let Ok(take t) = Trace(out: out, tag: clone(tag)) else { fail("trace") }
    take t
}

fn wake(take pin: Trace, token: u64) {
    assert(token == 77)
}

fn post(out: Stdout, ready: scoped fn(take Trace, u64)) {
    let pin = trace(out, "a")
    ready(take pin, 77)
    let extra = trace(out, "b")
}

fn early(out: Stdout, ready: scoped fn(take Trace, u64), stop: bool) {
    let pin = trace(out, "e")
    ready(take pin, if stop { return } else { 77 })
}

pub fn main(out: Stdout) -> Result[(), Exit] waits {
    post(out, wake)
    post(out, scoped fn(take pin: Trace, token: u64) { assert(token == 77) })
    wake(trace(out, "d"), 77)
    early(out, wake, true)
    Ok(())
}
""", "Stdout", [], [([], b"", 0, b"ababde", b"")])


def check_task_owned_and_channels(paired):
    paired("task_owned", b"""fn identity(take s: String) -> String { take s }
fn grow_bytes(take b: Bytes) -> u64 {
    let mut buf = take b
    list.push(mut buf, 99u8)
    list.len(buf)
}
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let h = task.spawn(t, bytes 1024, string.from("owned"), identity)
    let Ok(got) = task.join(take h) else { fail("owned join") }
    assert(got == "owned")
    let h2 = task.spawn(t, bytes 4096, clone(b"abc"), grow_bytes)
    let Ok(n) = task.join(take h2) else { fail("bytes join") }
    assert(n == 4u64)
    let abandoned = task.spawn(t, bytes 1024, string.from("dropme"), identity)
    drop(take abandoned)
    Ok(())
}
""")
    paired("task_channels", b"""resource type Boxed: send {
    raw: Bytes,
    dropped: Sender[()],
} drop(b) {
    let _ = channel.try_send(b.dropped, ())
}
fn worker(take job: (Boxed, Sender[()])) -> bool waits {
    let (take input, take ready) = take job
    assert(list.len(input.raw) == 4u64)
    result.unwrap(channel.send(ready, ()))
    loop { task.check_cancel() }
}
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let (ready, started): (Sender[()], Receiver[()]) = channel.new(1)
    let (dropped, released): (Sender[()], Receiver[()]) = channel.new(1)
    let Ok(take inp) = Boxed(raw: clone(b"wasm"), dropped: take dropped) else { fail("boxed") }
    let mut h = task.spawn(t, bytes 4096, (take inp, take ready), worker)
    result.unwrap(channel.receive(started))
    task.cancel(mut h)
    let Error(Cancelled(_)) = task.join(take h) else { fail("cancel") }
    let Ok(()) = channel.try_receive(released) else { fail("finalizer before join") }
    Ok(())
}
""")
    paired("task_isolate_stack", b"""fn deep(n: u64) -> u64 {
    let mut pad: Inline[u64, 512] = [0u64; 512]
    pad[n % 512u64] = n
    if n == 0u64 { pad[0u64] } else { deep(n - 1u64) + pad[n % 512u64] - n + 1u64 }
}
fn count_stack(take r: Result[Result[u64, Causes], Capacity]) -> u64 {
    match take r {
        Ok(Error(causes)) => {
            let mut n = 0u64
            for cause in causes {
                if let Stack = cause.kind { n += 1u64 } else { n += 100u64 }
            }
            n
        },
        _ => 999u64,
    }
}
pub fn main(t: Tasks) -> Result[(), Exit] waits {
    let _ = t
    assert(count_stack(isolate(fn() -> u64 { deep(1000000u64) })) == 1u64)
    let cap_seen = bound bytes 256 {
        let r = isolate(fn() -> Bytes {
            let mut b: Bytes = list.new()
            list.fill(mut b, 4096u64, 1u8)
            take b
        })
        match take r {
            Ok(Error(causes)) => {
                let mut seen = false
                for cause in causes {
                    if let Capacity(c) = cause.kind {
                        if c.requested > c.available { seen = true }
                    }
                }
                seen
            },
            _ => false,
        }
    }
    let Ok(true) = cap_seen else { fail("cap") }
    Ok(())
}
""")
