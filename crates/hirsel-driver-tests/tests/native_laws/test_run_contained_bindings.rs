// One page, a counter initialized to 10, and a handle at address 16.
// The entry names have no shared prefix and no custom section is present.
fn counter_module(trap: bool) -> Vec<u8> {
    let mut exports = vec![6];
    for (name, kind, index) in [
        ("heap", 2, 0),
        ("seed", 0, 0),
        ("advance", 0, 1),
        ("open", 0, 2),
        ("use", 0, 3),
        ("close", 0, 4),
    ] {
        exports.extend(wasm_name(name));
        exports.extend([kind, index]);
    }
    let seed: &[u8] = if trap {
        &[0, 0x0b]
    } else {
        &[0x42, 10, 0x24, 0, 0x0b]
    };
    let next = [0x23, 0, 0x42, 1, 0x7c, 0x24, 0, 0x23, 0, 0x0b];
    wasm_module(&[
        wasm_types(&[
            (&[], &[]),
            (&[], &[0x7e]),
            (&[], &[0x7f]),
            (&[0x7f], &[0x7e]),
            (&[0x7f], &[]),
        ]),
        (3, vec![5, 0, 1, 2, 3, 4]),
        wasm_memory(),
        (6, vec![1, 0x7e, 1, 0x42, 0, 0x0b]),
        (7, exports),
        wasm_code(&[seed, &next, &[0x41, 16, 0x0b], &next, &[0x0b]]),
    ])
}

const COUNTER_BINDING: &str = r#"symbols: "", memory: Some("heap"), initialize: Some("seed"),
    export: Some([("tick","advance"),("make","open"),("read","use"),("free","close")]),"#;

fn counter(law: &PackageLaw, mode: &str, headers: &str, main: &str, trap: bool) {
    stage_sources(
        law,
        &counter_module(trap),
        "pub type Empty {}\n",
        headers,
        &program(main),
    );
    law.write(
        "g1_guest/api.hirsel",
        "pub opaque type Acc {}\npub opaque type Cell {}\n",
    );
    let manifest = std::fs::read_to_string(law.path("g1_guest/hirsel.hcfg"))
        .unwrap()
        .replace("symbols: \"g1_\",", COUNTER_BINDING)
        .replace(
            "imports: Some([(\"env\", \"host\")]),",
            &format!("instances: Some({mode}),"),
        );
    law.write("g1_guest/hirsel.hcfg", manifest);
}

fn counter_run(law: &PackageLaw, engine: &str) -> Vec<String> {
    let execution = ContainedExecution::new(law);
    let image = law.path("counter");
    let (status, out, error) = build_guest(law, &execution, engine, &image);
    assert_eq!(status, Some(0), "{engine}\n{out}\n{error}");
    let lines = run_guest(law, &execution, engine, &image);
    std::fs::remove_file(image).unwrap();
    lines
}

const TICK: &str = "pub fn tick(f: Foreign[api.Acc]) -> Result[u64, foreign.GuestStop]\n";
const OWNED: &str = r#"pub fn instantiate(f: Foreign[api.Acc]) -> Result[foreign.Instance[api.Acc], foreign.GuestStop]

pub fn tick(f: Foreign[api.Acc], mut d: foreign.Instance[api.Acc]) -> Result[u64, foreign.GuestStop]
"#;

#[test]
fn contained_declared_names_meter_the_same_bytes_under_distinct_bindings() {
    let law = PackageLaw::new();
    let main = r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let (Ok(Ok(Ok(n))), left) = runtime.measured_steps(10000, scoped fn() -> u64 {
        let Ok(value) = (bound bytes 65536 {
            let Ok(a) = guest.tick(f) else { fail("first") }
            let Error(room) = (bound bytes 1 { 0u64 }) else { fail("uncharged") }
            assert(room.available == 0)
            let Ok(b) = guest.tick(f) else { fail("second") }
            a * 100 + b
        }) else { fail("limit") }
        value
    }) else { fail("steps") }
    number(out,"ticks",n)
    number(out,"steps",10000 - left)
    Ok(())
}
"#;
    let mut first = None;
    for &engine in ContainedExecution::engines() {
        for name in ["tick", "advance", "tick"] {
            counter(
                &law,
                "Task",
                &TICK.replace("tick", name),
                &main.replace("guest.tick", &format!("guest.{name}")),
                false,
            );
            if name == "advance" {
                let path = law.path("g1_guest/hirsel.hcfg");
                law.write(
                    "g1_guest/hirsel.hcfg",
                    std::fs::read_to_string(path)
                        .unwrap()
                        .replace("(\"tick\",\"advance\"),", ""),
                );
            }
            let lines = counter_run(&law, engine);
            assert_eq!(lines[0], "ticks 1112");
            assert!(
                lines[1]
                    .strip_prefix("steps ")
                    .unwrap()
                    .parse::<u64>()
                    .unwrap()
                    > 0
            );
            assert_eq!(&lines, first.get_or_insert_with(|| lines.clone()));
        }
    }
}

#[test]
fn contained_owned_interleaves_instances_and_refunds_each_page() {
    // Each live instance costs one 65,536-byte page and one ordinary resource
    // (16 bytes for its key and 32 for the prepaid finalizer cause cell).
    let law = PackageLaw::new();
    counter(
        &law,
        "Owned",
        OWNED,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let Ok(value) = (bound bytes 131168 {
        let mut a = result.unwrap(guest.instantiate(f))
        let mut b = result.unwrap(guest.instantiate(f))
        let Error(empty) = (bound bytes 1 { 0u64 }) else { fail("uncharged") }
        assert(empty.available == 0)
        let x = result.unwrap(guest.tick(f, mut a))
        let y = result.unwrap(guest.tick(f, mut b))
        let z = result.unwrap(guest.tick(f, mut a))
        drop(take a)
        let Error(one) = (bound bytes 65585 { 0u64 }) else { fail("double refund") }
        assert(one.available == 65584)
        let w = result.unwrap(guest.tick(f, mut b))
        drop(take b)
        let Ok(full) = (bound bytes 131168 { 1u64 }) else { fail("missing refund") }
        x * 1000000 + y * 10000 + z * 100 + w + full - 1
    }) else { fail("limit") }
    number(out,"ticks",value)
    Ok(())
}
"#,
        false,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["ticks 11111212"]);
    }
}

#[test]
fn contained_owned_initializer_stops_without_a_key_or_page() {
    let law = PackageLaw::new();
    counter(
        &law,
        "Owned",
        OWNED,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let Ok(()) = (bound bytes 65536 {
        let Error(Unreachable) = guest.instantiate(f) else { fail("expected typed stop") }
        let Ok(()) = (bound bytes 65536 {}) else { fail("missing refund") }
    }) else { fail("limit") }
    say(out,"stopped")
    Ok(())
}
"#,
        true,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["stopped"]);
    }
}

#[test]
fn contained_per_call_forgets_state_and_refunds_at_return() {
    let law = PackageLaw::new();
    counter(
        &law,
        "PerCall",
        TICK,
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let Ok(value) = (bound bytes 65536 {
        let x = result.unwrap(guest.tick(f))
        let y = result.unwrap(guest.tick(f))
        let Ok(()) = (bound bytes 65536 {}) else { fail("missing refund") }
        x * 100 + y
    }) else { fail("limit") }
    number(out,"ticks",value)
    Ok(())
}
"#,
        false,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["ticks 1111"]);
    }
}

#[test]
fn contained_owned_refuses_a_handle_of_another_instance() {
    let law = PackageLaw::new();
    let headers = format!(
        "{OWNED}{}",
        r#"
pub fn make(f: Foreign[api.Acc], mut d: foreign.Instance[api.Acc]) -> Result[Option[foreign.Ptr[api.Cell]], foreign.GuestStop]

pub fn read(f: Foreign[api.Acc], mut d: foreign.Instance[api.Acc], p: foreign.Ptr[api.Cell]) -> Result[u64, foreign.GuestStop]

pub fn free(f: Foreign[api.Acc], mut d: foreign.Instance[api.Acc], take p: foreign.Ptr[api.Cell]) -> Result[(), foreign.GuestStop]
"#
    );
    counter(
        &law,
        "Owned",
        &headers,
        r#"resource type Held {
    p: foreign.Ptr[api.Cell]
} drop(h) {}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let mut a = result.unwrap(guest.instantiate(f))
    let Ok(Some(p)) = guest.make(f, mut a) else { fail("make") }
    let Ok(take h) = Held(p: p) else { fail("holder") }
    let Ok(Error(causes)) = isolate(fn() -> u64 {
        let mut b = result.unwrap(guest.instantiate(f))
        return result.unwrap(guest.read(f, mut b, h.p))
    }) else { fail("accepted wrong key") }
    for c in causes {
        let Fail(message) = c.kind else { fail("unexpected cause") }
        say(out,message)
    }
    number(out,"right",result.unwrap(guest.read(f, mut a, h.p)))
    let _ = result.unwrap(guest.free(f, mut a, h.p))
    Ok(())
}
"#,
        false,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(
            counter_run(&law, engine),
            ["foreign handle of another instance", "right 11"]
        );
    }
}

#[test]
fn contained_waits_checks_each_header_and_still_refuses_suspension() {
    let law = PackageLaw::new();
    let execution = ContainedExecution::new(&law);
    let bytes = guest_module(7, |sections| sections.retain(|(id, _)| *id != 0));
    let host = HOST.replace("foreign.Request] {", "foreign.Request] waits {");
    let headers =
        "pub fn push(f: Foreign[api.Acc], x: u64) -> Result[u64, foreign.GuestStop] waits\n";
    let main = program(
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    number(out,"push",result.unwrap(guest.push(f, 1)))
    Ok(())
}
"#,
    );
    let mixed =
        format!("{headers}\npub fn read(f: Foreign[api.Acc]) -> Result[u64, foreign.GuestStop]\n");
    for &engine in ContainedExecution::engines() {
        let image = law.path("waiting");
        for (decl, reason) in [
            (&mixed[..], "but hirsel.ai/g1_guest@1/guest/read is not"),
            (headers, "and contained execution cannot suspend"),
        ] {
            stage_sources(&law, &bytes, &host, decl, &main);
            let (status, out, error) = build_guest(&law, &execution, engine, &image);
            assert_eq!(status, Some(2), "{out}\n{error}");
            let expected = format!("{GUEST}/host/step is waits {reason}");
            assert!(error.contains(&expected), "{expected}: {error}");
            assert!(!image.exists());
        }
        stage_sources(&law, &bytes, HOST, &mixed, &main);
        assert_eq!(counter_run(&law, engine), ["push 71"]);
    }
}

#[test]
fn contained_host_code_changes_the_binding_of_identical_guest_bytes() {
    let law = PackageLaw::new();
    let bytes = guest_module(7, |sections| sections.retain(|(id, _)| *id != 0));
    let main = program(
        r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    number(out,"push",result.unwrap(guest.push(f, 1)))
    Ok(())
}
"#,
    );
    for &engine in ContainedExecution::engines() {
        for (factor, expected) in [(10, "push 71"), (20, "push 141"), (10, "push 71")] {
            stage_sources(
                &law,
                &bytes,
                &HOST.replace("* 10", &format!("* {factor}")),
                GUEST_SOURCES[1].1,
                &main,
            );
            assert_eq!(counter_run(&law, engine), [expected]);
        }
    }
}

#[test]
fn contained_owned_resource_refusal_refunds_the_unpublished_instance() {
    let law = PackageLaw::new();
    counter(
        &law,
        "Owned",
        OWNED,
        r#"fn refused(f: Foreign[api.Acc]) -> u64 {
    let Ok(Error(causes)) = isolate(fn() -> u64 {
        let Ok(_) = (bound bytes 65583 {
            let d = result.unwrap(guest.instantiate(f))
            drop(take d)
        }) else { fail("limit") }
        0
    }) else { fail("accepted a short grant") }
    for c in causes {
        let Capacity(room) = c.kind else { fail("unexpected cause") }
        assert(room.available == 47)
        return room.requested
    }
    fail("no cause")
}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let Ok(n) = (bound bytes 65616 {
        let requested = refused(f)
        // FAIL-16 leaves the replacement 32-byte primary cell in this scope.
        let Error(room) = (bound bytes 65616 {}) else { fail("missing isolate cell") }
        assert(room.available == 65584)
        let Ok(()) = (bound bytes 65584 {}) else { fail("leaked page") }
        requested
    }) else { fail("limit") }
    number(out,"refused",n)
    Ok(())
}
"#,
        false,
    );
    for &engine in ContainedExecution::engines() {
        assert_eq!(counter_run(&law, engine), ["refused 48"]);
    }
}
