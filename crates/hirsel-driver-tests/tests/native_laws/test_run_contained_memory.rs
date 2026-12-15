// The guest calls step once per push, with a single page and no imported
// memory. Only the public Hirsel operations can observe or change that page.
fn memory_example(host: &str, main: &str, expected: &[&str]) {
    let law = PackageLaw::new();
    stage_sources(
        &law,
        &guest_module(7, |s| s.retain(|(id, _)| *id != 0)),
        host,
        GUEST_SOURCES[1].1,
        &program(main),
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), expected, "{engine}");
    }
}

#[test]
fn contained_guest_memory_reborrows_and_copies_unaligned_words() {
    memory_example(
        r#"fn words(mut m: foreign.GuestMemory) {
    foreign.store_u64(mut m, 3, 0x0807060504030201u64)
    foreign.store_u32(mut m, 5, 0xAABBCCDDu32)
}

fn inspect(m: foreign.GuestMemory) -> u64 {
    assert(foreign.load_u32(m, 5) == 0xAABBCCDDu32)
    assert(foreign.load_u64(m, 3) == 0x0807AABBCCDD0201u64)
    let mut dst = foreign.guest_read(m, 0, 8)
    foreign.guest_read_into(m, 3, mut dst)
    assert(dst[0] == 1 && dst[2] == 221 && dst[5] == 170 && dst[7] == 8)
    foreign.guest_size(m)
}

pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    if x == 0 {
        return foreign.load_u64(m, 65528)
    }
    words(mut m)
    let size = inspect(m)
    let mut snapshot = foreign.guest_read(m, 3, 8)
    foreign.store_u64(mut m, 3, 0)
    assert(snapshot[2] == 221)
    foreign.guest_write(mut m, 65528, snapshot)
    snapshot[0] = 0
    assert(foreign.load_u64(m, 65528) == 0x0807AABBCCDD0201u64)
    let mut empty = foreign.guest_read(m, 65536, 0)
    foreign.guest_read_into(m, 65536, mut empty)
    foreign.guest_write(mut m, 65536, empty)
    size
}
"#,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    number(out, "size", result.unwrap(guest.push(f, 1)))
    assert(result.unwrap(guest.push(f, 0)) == 0x0807AABBCCDD0201u64)
    say(out, "independent copies")
    Ok(())
}
"#,
        &["size 65536", "independent copies"],
    );
}

#[test]
fn contained_guest_memory_bad_ranges_discard_before_reply() {
    memory_example(
        r#"pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    if x == 0 {
        let _ = foreign.guest_read(m, 4294967295, 4294967295)
    } else if x == 1 {
        let _ = foreign.guest_read(m, 65537, 0)
    } else if x == 2 {
        let _ = foreign.load_u32(m, 65533)
    } else if x == 3 {
        let _ = foreign.load_u64(m, 65529)
    } else if x == 4 {
        foreign.store_u32(mut m, 4294967295, 9)
    } else if x == 5 {
        foreign.store_u64(mut m, 65529, 9)
    } else {
        let mut b = foreign.guest_read(m, 0, 3)
        if x == 6 {
            foreign.guest_read_into(m, 65534, mut b)
        } else {
            foreign.guest_write(mut m, 65534, b)
        }
    }
    99
}
"#,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    for x in 0u64 .. 8 {
        let Error(MemoryOutOfBounds) = guest.push(f, x) else { fail("missing typed memory stop") }
        assert(result.unwrap(guest.calls(f)) == 0)
        assert(result.unwrap(guest.read(f)) == 7)
    }
    say(out, "eight rejected ranges")
    Ok(())
}
"#,
        &["eight rejected ranges"],
    );
}

#[test]
fn contained_guest_memory_charges_full_transfers_and_only_the_owned_copy() {
    memory_example(
        r#"pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    let n: u32 = int.narrow(x)
    let mut b = foreign.guest_read(m, 0, n)
    foreign.guest_read_into(m, 0, mut b)
    foreign.guest_write(mut m, 0, b)
    list.len(b)
}
"#,
        r#"fn measured(f: Foreign[api.Acc], n: u64) -> u64 {
    let (Ok(Ok(Ok(value))), left) = runtime.measured_steps(10000, scoped fn() -> u64 {
        result.unwrap(guest.push(f, n))
    }) else { fail("steps") }
    assert(value == n)
    10000 - left
}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let _ = result.unwrap(guest.read(f))
    let base = measured(f, 0)
    assert(measured(f, 1) == base + 3)
    assert(measured(f, 16384) == base + 3)
    assert(measured(f, 16385) == base + 6)
    let Ok(value) = (bound bytes 16392 {
        let got = result.unwrap(guest.push(f, 16385))
        let Ok(()) = (bound bytes 16392 {}) else { fail("copy leaked") }
        got
    }) else { fail("grant") }
    number(out, "charged", value)
    let Ok(Error(causes)) = isolate(fn() -> u64 {
        let Ok(got) = (bound bytes 16391 { result.unwrap(guest.push(f, 16385)) }) else { fail("limit") }
        got
    }) else { fail("expected capacity") }
    for c in causes {
        let Capacity(room) = c.kind else { fail("expected capacity cause") }
        assert(room.available == 16391)
        number(out, "requested", room.requested)
    }
    Ok(())
}
"#,
        &["charged 16385", "requested 16392"],
    );
}
