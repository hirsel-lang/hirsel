fn private_binding(law: &PackageLaw, fields: &str) {
    let path = "g1_guest/hirsel.hcfg";
    law.write(
        path,
        std::fs::read_to_string(law.path(path))
            .unwrap()
            .replace("imports: Some([(\"env\", \"host\")]),", fields),
    );
}

const PRIVATE_PAGE: &str = r#"imported_memory: Some(PrivateMemory(namespace: "env", field: "ram", initial: 1, maximum: 2)),"#;

fn private_page(law: &PackageLaw, fields: &str, main: &str) {
    let module = wasm_module(&[
        wasm_types(&[(&[0x7f], &[0x7e])]),
        (2, b"\x01\x03env\x03ram\x02\x01\x01\x03".to_vec()),
        (3, vec![1, 0]),
        (7, b"\x01\x07g1_mark\0\0".to_vec()),
        wasm_code(&[&[
            0x41, 0, 0x28, 2, 0, 0xad, 0x41, 0, 0x20, 0, 0x36, 2, 0, 0x3f, 0, 0xad, 0x42, 32, 0x86,
            0x84, 0x0b,
        ]]),
        (11, b"\x01\0\x41\0\x0b\x01\x07".to_vec()),
    ]);
    stage_sources(
        law,
        &module,
        "pub type Empty {}\n",
        r#"pub fn instantiate(f: Foreign[api.Acc]) -> Result[foreign.Instance[api.Acc], foreign.GuestStop]
pub fn mark(f: Foreign[api.Acc], mut d: foreign.Instance[api.Acc], value: u32) -> Result[u64, foreign.GuestStop]
"#,
        &program(main),
    );
    private_binding(law, &format!("instances: Some(Owned), {fields}"));
}

#[test]
fn contained_private_memory_binds_the_supplied_limits_and_isolates_instances() {
    let law = PackageLaw::new();
    let main = r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let mut a = result.unwrap(guest.instantiate(f))
    let mut b = result.unwrap(guest.instantiate(f))
    let pages = 0x100000000u64
    assert(result.unwrap(guest.mark(f, mut a, 11)) == pages + 7)
    assert(result.unwrap(guest.mark(f, mut b, 13)) == pages + 7)
    assert(result.unwrap(guest.mark(f, mut a, 17)) == pages + 11)
    assert(result.unwrap(guest.mark(f, mut b, 19)) == pages + 13)
    say(out,"private")
    Ok(())
}
"#;
    for pages in [1, 2] {
        private_page(
            &law,
            &PRIVATE_PAGE.replace("initial: 1", &format!("initial: {pages}")),
            &main.replace("0x100000000", &format!("0x{pages}00000000")),
        );
        for &engine in ContainedExecution::engines() {
            assert_eq!(counter_run(&law, engine), ["private"]);
        }
    }
    let execution = ContainedExecution::new(&law);
    for (fields, reason) in [
        (String::new(), "an imported memory"),
        (
            PRIVATE_PAGE.replace("ram", "heap"),
            "incompatible private memory import",
        ),
        (
            PRIVATE_PAGE.replace("initial: 1", "initial: 0"),
            "incompatible private memory import",
        ),
        (
            PRIVATE_PAGE.replace("maximum: 2", "maximum: 4"),
            "incompatible private memory import",
        ),
    ] {
        private_page(&law, &fields, main);
        let image = law.path("refused");
        let (status, out, error) = build_guest(&law, &execution, "cranelift", &image);
        assert_ne!(status, Some(0), "{out}");
        assert!(error.contains(reason), "{error}");
        assert!(!image.exists());
    }
}

const ALLOCATE_HOST: &str = r#"pub fn alloc(mut s: u64, mut m: foreign.GuestMemory, n: u32, alignment: u32, base: u32, input: u32, resume: u32, previous: u32) -> u64 {
    assert(n == 8 && alignment == 8 && base == 128)
    if resume == 1 {
        assert(s == 3 && previous == 1 && input == 0)
        assert(foreign.guest_size(m) == 131072)
        assert(foreign.load_u32(m, 128) == 23 && foreign.load_u32(m, 65536) == 0)
        return 65536
    }
    s = s + 1
    if s == 1 {
        assert(input == 0 && foreign.guest_size(m) == 65536)
        foreign.store_u32(mut m, 128, 23)
        return 128
    }
    if s == 2 {
        assert(input == 1)
        return 136
    }
    assert(s == 3 && input == 0)
    assert(foreign.load_u32(m, 136) == 0x04030201)
    0x100000001
}
"#;

fn allocator_guest(law: &PackageLaw, grow: bool, host: &str, main: &str) {
    let module=wasm_module(&[
        wasm_types(&[(&[0x7f],&[0x7f]),(&[],&[]),(&[0x7f,0x7f],&[0x7e]),(&[],&[0x7f])]),
        (2,b"\x02\x03env\x03ram\x02\0\x01\x03env\x05alloc\0\0".to_vec()),
        (3,vec![4,1,2,3,3]),
        (6,b"\x01\x7f\0\x41\x80\x01\x0b".to_vec()),
        (7,b"\x05\x04base\x03\0\x0b_initialize\0\x01\x06g1_get\0\x02\x07g1_trap\0\x03\x07g1_size\0\x04".to_vec()),
        wasm_code(&[
            &[0x41,8,0x10,0,0x1a,0x0b],
            &[0x41,8,0x10,0,0x41,57,0x3a,0,0,0x20,0,0xad,0x20,1,0xad,0x42,32,0x86,0x84,0x0b],
            &[0,0x0b],
            &[0x3f,0,0x0b],
        ]),
    ]);
    stage_sources(
        law,
        &module,
        host,
        r#"pub fn get(f: Foreign[api.Acc], b: Bytes) -> Result[Bytes, foreign.GuestStop]
pub fn trap(f: Foreign[api.Acc]) -> Result[u32, foreign.GuestStop]
pub fn size(f: Foreign[api.Acc]) -> Result[u32, foreign.GuestStop]
"#,
        &program(main),
    );
    private_binding(
        law,
        &format!(
            r#"{PRIVATE_PAGE}
        imports: Some([("env","host")]),
        allocator: Some(Allocator(slot: 0, heap_base: Some("base"), start: 128, end: 131072, alignment: 8, place_inputs: true, grow: {grow})),
        byte_results: Some([("get",ByteResult(layout: OffsetLow, max_bytes: 8))]),"#
        ),
    );
}

#[test]
fn contained_allocator_resumes_once_with_live_input_and_resets_after_trap() {
    let law = PackageLaw::new();
    allocator_guest(
        &law,
        true,
        ALLOCATE_HOST,
        r#"fn exchange(f: Foreign[api.Acc]) {
    let b: Bytes = [1u8,2u8,3u8,4u8]
    let got = result.unwrap(guest.get(f,b))
    assert(list.len(got) == 4 && got[0] == 1 && got[1] == 2 && got[2] == 3 && got[3] == 4)
    assert(result.unwrap(guest.size(f)) == 2)
}
pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    exchange(f)
    let Error(Unreachable) = guest.trap(f) else { fail("missing trap") }
    exchange(f)
    say(out,"fresh")
    Ok(())
}
"#,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["fresh"]);
    }
}

#[test]
fn contained_allocator_cannot_grow_from_guest_memory_access_alone() {
    let law = PackageLaw::new();
    allocator_guest(
        &law,
        false,
        ALLOCATE_HOST,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let Ok(Error(causes)) = isolate(fn() -> u64 {
        let b: Bytes = [1u8,2u8,3u8,4u8]
        list.len(result.unwrap(guest.get(f,b)))
    }) else { fail("unauthorized growth") }
    for c in causes {
        let Fail(message) = c.kind else { fail("unexpected cause") }
        say(out,message)
    }
    Ok(())
}
"#,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["invalid contained allocator"]);
    }
}

#[test]
fn contained_allocator_requires_its_checked_target_and_declared_region() {
    let law = PackageLaw::new();
    let execution = ContainedExecution::new(&law);
    let main = r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    assert(result.unwrap(guest.size(f)) == 1)
    Ok(())
}
"#;
    let path = "g1_guest/hirsel.hcfg";
    for (host, from, to, reason) in [
        (
            ALLOCATE_HOST.replace("mut s: u64", "mut s: u32"),
            "slot: 0",
            "slot: 0",
            "does not match the allocator signature",
        ),
        (
            ALLOCATE_HOST.into(),
            "Some(\"base\")",
            "Some(\"g1_size\")",
            "expected immutable i32 heap base",
        ),
        (
            ALLOCATE_HOST.into(),
            "alignment: 8",
            "alignment: 12",
            "invalid allocator region or placement",
        ),
        (
            ALLOCATE_HOST.into(),
            "end: 131072",
            "end: 131073",
            "invalid allocator region or placement",
        ),
        (
            ALLOCATE_HOST.into(),
            "slot: 0",
            "slot: 1",
            "the binding expects",
        ),
    ] {
        allocator_guest(&law, true, &host, main);
        law.write(
            path,
            std::fs::read_to_string(law.path(path))
                .unwrap()
                .replace(from, to),
        );
        let image = law.path("rejected");
        let (status, out, error) = build_guest(&law, &execution, "cranelift", &image);
        assert_ne!(status, Some(0), "{out}");
        assert!(error.contains(reason), "{reason}: {error}");
        assert!(!image.exists());
    }
}
