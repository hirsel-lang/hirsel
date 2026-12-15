fn guest_outcomes_wasm() -> Vec<u8> {
    const I32: u8 = 0x7f;
    const I64: u8 = 0x7e;
    let types = wasm_types(&[
        (&[I32], &[I32]),                // 0: bare_add, hgo_make, hgo_loan_area
        (&[], &[I32]),                   // 1: bare_fail
        (&[I32, I32], &[I32]),           // 2: req_op, hgo_run
        (&[], &[I64]),                   // 3: hgo_count
        (&[I32], &[]),                   // 4: hgo_unit, hgo_free
        (&[I32, I32, I32, I32], &[I32]), // 5: hgo_write_then_stop
    ]);
    let mut imports = vec![3];
    for (name, ty) in [("bare_add", 0u8), ("bare_fail", 1), ("req_op", 2)] {
        imports.extend(wasm_name("cb"));
        imports.extend(wasm_name(name));
        imports.extend([0, ty]);
    }
    // Defined functions start at func index 3 (after the 3 imports).
    let functions = (3, vec![7, 3, 2, 4, 0, 4, 0, 5]);
    let globals = (6, vec![1, I64, 1, 0x42, 0x00, 0x0b]);
    let exported = [
        "hgo_count",
        "hgo_run",
        "hgo_unit",
        "hgo_make",
        "hgo_free",
        "hgo_loan_area",
        "hgo_write_then_stop",
    ];
    let mut exports = vec![exported.len() as u8 + 1];
    exports.extend(wasm_name("memory"));
    exports.extend([2, 0]);
    for (offset, name) in exported.iter().enumerate() {
        exports.extend(wasm_name(name));
        exports.extend([0, (offset + 3) as u8]);
    }

    // func 3: hgo_count () -> i64
    let count_body: &[u8] = &[0x23, 0, 0x42, 1, 0x7c, 0x24, 0, 0x23, 0, 0x0b];
    // func 4: hgo_run (mode: i32, code: i32) -> i32
    let mut run_body = vec![0x10, 3, 0x1a]; // call hgo_count; drop
    // mode == 10 -> bare_add(11)
    run_body.extend([
        0x20, 0, 0x41, 10, 0x46, 0x04, 0x40, 0x41, 11, 0x10, 0, 0x0f, 0x0b,
    ]);
    // mode == 11 -> bare_fail()
    run_body.extend([0x20, 0, 0x41, 11, 0x46, 0x04, 0x40, 0x10, 1, 0x0f, 0x0b]);
    // mode == 0 -> req_op(0, code) + code
    run_body.extend([
        0x20, 0, 0x41, 0, 0x46, 0x04, 0x40, 0x20, 0, 0x20, 1, 0x10, 2, 0x20, 1, 0x6a, 0x0f, 0x0b,
    ]);
    // mode == 1 -> req_op(1, code); drop; unreachable (unreachable must never run)
    run_body.extend([
        0x20, 0, 0x41, 1, 0x46, 0x04, 0x40, 0x20, 0, 0x20, 1, 0x10, 2, 0x1a, 0x00, 0x0b,
    ]);
    // mode == 2 -> req_op(2, code); drop; return 63 (63 must never be returned)
    run_body.extend([
        0x20, 0, 0x41, 2, 0x46, 0x04, 0x40, 0x20, 0, 0x20, 1, 0x10, 2, 0x1a, 0x41, 63, 0x0f, 0x0b,
    ]);
    // mode == 5 -> req_op(0, 0); drop; unreachable (callback succeeds, then Wasm traps)
    run_body.extend([
        0x20, 0, 0x41, 5, 0x46, 0x04, 0x40, 0x41, 0, 0x41, 0, 0x10, 2, 0x1a, 0x00, 0x0b,
    ]);
    // default (modes 3, 4, 6) -> req_op(mode, code)
    run_body.extend([0x20, 0, 0x20, 1, 0x10, 2, 0x0b]);

    // func 5: hgo_unit (mode: i32) -> ()
    let unit_body: &[u8] = &[
        0x10, 3, 0x1a, // call hgo_count; drop
        0x20, 0, 0x41, 1, 0x46, 0x04, 0x40, 0x00, 0x0b, // mode == 1 -> unreachable
        0x20, 0, 0x41, 2, 0x46, 0x04, 0x40, 0x41, 2, 0x41, 0, 0x10, 2, 0x1a,
        0x0b, // mode == 2 -> RequestTrap
        0x0b,
    ];
    // func 6: hgo_make (mode: i32) -> i32
    let make_body: &[u8] = &[
        0x10, 3, 0x1a, // call hgo_count; drop
        0x20, 0, 0x41, 0, 0x46, 0x04, 0x40, 0x41, 16, 0x0f, 0x0b, // mode == 0 -> Some(16)
        0x20, 0, 0x41, 1, 0x46, 0x04, 0x40, 0x41, 0, 0x0f, 0x0b, // mode == 1 -> None
        0x20, 0, 0x41, 2, 0x46, 0x04, 0x40, 0x00, 0x0b, // mode == 2 -> Unreachable
        // mode == 3 -> req_op(1, 257) -> RequestedExit(257)
        0x20, 0, 0x41, 3, 0x46, 0x04, 0x40, 0x41, 1, 0x41, 0x81, 0x02, 0x10, 2, 0x0f, 0x0b, 0x20, 0,
        0x41, 4, 0x46, 0x04, 0x40, 0x41, 32, 0x0f, 0x0b, // mode == 4 -> Some(32)
        0x41, 0, 0x0b,
    ];
    // func 7: hgo_free (p: i32) -> ()
    let free_body: &[u8] = &[
        0x10, 3, 0x1a, // call hgo_count; drop
        0x20, 0, 0x41, 32, 0x46, 0x04, 0x40, 0x00, 0x0b, // p == 32 -> unreachable
        0x0b,
    ];
    // func 8: hgo_loan_area (n: i32) -> i32 (1024)
    let area_body: &[u8] = &[0x41, 0x80, 0x08, 0x0b];
    // func 9: hgo_write_then_stop (ptr: i32, len: i32, mode: i32, code: i32) -> i32
    let write_body: &[u8] = &[
        0x10, 3, 0x1a, // call hgo_count; drop
        0x20, 0, 0x41, 0xaa, 0x01, 0x3a, 0, 0, // ptr[0] = 170
        // mode == 5 -> req_op(0, 0); drop; unreachable
        0x20, 2, 0x41, 5, 0x46, 0x04, 0x40, 0x41, 0, 0x41, 0, 0x10, 2, 0x1a, 0x00, 0x0b, 0x20, 2,
        0x20, 3, 0x10, 2, 0x0b, // req_op(mode, code)
    ];

    let abi_text = "\
hgo_count contained () -> u64\n\
hgo_run contained (u32, u32) -> i32\n\
hgo_unit contained (u32) -> ()\n\
hgo_make contained (u32) -> new local%2Fguest_outcomes@1/laws/Cell\n\
hgo_free contained (take local%2Fguest_outcomes@1/laws/Cell) -> ()\n\
hgo_write_then_stop contained (mut list u8, u32, u32) -> i32\n";
    let mut abi = wasm_name("hirsel_abi");
    abi.extend_from_slice(abi_text.as_bytes());

    wasm_module(&[
        types,
        (2, imports),
        functions,
        wasm_memory(),
        globals,
        (7, exports),
        wasm_code(&[
            count_body, &run_body, unit_body, make_body, free_body, area_body, write_body,
        ]),
        (0, abi),
    ])
}

#[test]
fn contained_guest_outcomes_cover_requests_traps_makers_and_host_failures() {
    use sha2::{Digest, Sha256};

    let law = PackageLaw::new();
    law.write(
        "hirsel.hcfg",
        r#"pkg_v1.Workspace(members: ["guest_outcomes"])"#,
    );
    let wasm = guest_outcomes_wasm();
    let pin = hirsel_core_ids::hex::encode(&Sha256::digest(&wasm));
    law.write("guest_outcomes/outcomes.wasm", &wasm);
    law.manifest(
        "guest_outcomes",
        "local/guest_outcomes",
        "1.0.0",
        &format!(
            r#"
            sources: [
                ("laws.hirsel", "laws"),
                ("cb.hirsel", "cb"),
                ("native.hirsel", "native"),
                ("main.hirsel", "main"),
            ],
            dependencies: [],
            foreign: Some([(
                "native",
                Contained(
                    symbols: "hgo_",
                    file: "outcomes.wasm",
                    sha256: "{pin}",
                    imports: Some([("cb", "cb")]),
                ),
            )]),
        "#
        ),
    );
    law.write(
        "guest_outcomes/laws.hirsel",
        "pub opaque type Box {}\npub opaque type Cell {}\n",
    );
    law.write("guest_outcomes/cb.hirsel", CONTAINED_OUTCOMES_CB);
    law.write("guest_outcomes/native.hirsel", CONTAINED_OUTCOMES_NATIVE);
    law.write("guest_outcomes/main.hirsel", CONTAINED_OUTCOMES_MAIN);

    let execution = ContainedExecution::new(&law);
    let expected = [
        "bare ok 21",
        "req ok 49",
        "count preserved 3",
        "exit 0 1",
        "exit 1 1",
        "exit 254 1",
        "exit 255 1",
        "exit 256 1",
        "exit 257 1",
        "exit 65535 1",
        "exit 2147483648 1",
        "exit 4294967295 1",
        "req trap 1",
        "wasm unreachable 1",
        "unit ok",
        "unit unreachable 1",
        "unit req trap 1",
        "make some ok",
        "make none",
        "make unreachable 1",
        "make exit 257 1",
        "free direct unreachable 1",
        "explicit drop ok",
        "explicit drop primary explicit release stopped",
        "explicit drop secondary primary body failure;explicit release stopped",
        "quiet orphan ok 1",
        "loan ok 42 170 2",
        "loan exit 7 1 1",
        "loan req trap 1 1",
        "loan unreachable 1 1",
        "host bare fail bare host failure",
        "host req fail requesting host failure",
        "host req div Division",
        "host req overflow Overflow",
    ];
    for &engine in ContainedExecution::engines() {
        let image = law.path(&format!("outcomes-{engine}"));
        let request = [
            "build",
            "guest_outcomes",
            "--entry",
            "local/guest_outcomes@1/main/main",
            "--backend",
            engine,
            "--target",
            execution.target,
            "--libraries",
            law.libraries.to_str().unwrap(),
            "--store",
            law.path("build").to_str().unwrap(),
            "--package-store",
            law.path("packages").to_str().unwrap(),
            "-o",
            image.to_str().unwrap(),
            "--grant",
            "Foreign=local/guest_outcomes@1/laws/Box",
            "--grant",
            "Stdout",
            "--set",
            "build.root_limit=67108864",
        ]
        .into_iter()
        .chain(execution.link_args(&execution.runtime))
        .map(str::to_owned)
        .collect::<Vec<_>>();
        let (status, output, error) =
            hirsel_native_fixtures::process::tape_request(&request, law.dir.path());
        assert_eq!(status, Some(0), "{engine}: build\n{output}\n{error}");
        let out = execution
            .runner
            .command(&image)
            .unwrap()
            .current_dir(law.dir.path())
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "{engine}: {:?}\n{stdout}\n{stderr}",
            out.status
        );
        let seen: Vec<&str> = stdout.lines().collect();
        assert_eq!(seen, expected, "{engine}");

        // A requesting target still cannot create a resource, even when
        // it would return a request immediately after construction.
        if engine == ContainedExecution::engines()[0] {
            let denied = r#"resource type CleanupFail {
    code: u32
} drop(o) {
    fail("callback cleanup failure")
}

"#
            .to_owned()
                + &CONTAINED_OUTCOMES_CB.replace(
                    "        return Error(RequestExit(code + 1u32))",
                    r#"        let guard = match CleanupFail(code: code) {
            Ok(take g) => take g,
            Error(_) => fail("no room"),
        }
        return Error(RequestExit(guard.code))"#,
                );
            law.write("guest_outcomes/cb.hirsel", denied);
            std::fs::remove_file(&image).unwrap();
            let (status, output, error) =
                hirsel_native_fixtures::process::tape_request(&request, law.dir.path());
            assert_eq!(status, Some(2), "{output}\n{error}");
            assert!(
                error.contains("the engine operation rt.resource_origin is forbidden: local/guest_outcomes@1/cb/req_op (import 2 of sha256 "),
                "{error}"
            );
            assert!(!image.exists());
            law.write("guest_outcomes/cb.hirsel", CONTAINED_OUTCOMES_CB);
        }
    }
}

const CONTAINED_OUTCOMES_CB: &str = r#"
pub fn bare_add(mut m: foreign.GuestMemory, x: i32) -> i32 {
    x + 10i32
}

pub fn bare_fail(mut m: foreign.GuestMemory) -> i32 {
    fail("bare host failure")
}

pub fn req_op(mut m: foreign.GuestMemory, mode: u32, code: u32) -> Result[i32, foreign.Request] {
    if mode == 0 {
        return Ok(42i32)
    }
    if mode == 1 {
        return Error(RequestExit(code))
    }
    if mode == 2 {
        return Error(RequestTrap)
    }
    if mode == 3 {
        fail("requesting host failure")
    }
    if mode == 4 {
        let zero = 0u64
        let _ = 1u64 / zero
        return Ok(0i32)
    }
    if mode == 6 {
        return Error(RequestExit(code + 1u32))
    }
    Ok(0i32)
}
"#;

const CONTAINED_OUTCOMES_NATIVE: &str = r#"
pub fn count(f: Foreign[laws.Box]) -> Result[u64, foreign.GuestStop]

pub fn run(f: Foreign[laws.Box], mode: u32, code: u32) -> Result[i32, foreign.GuestStop]

pub fn unit(f: Foreign[laws.Box], mode: u32) -> Result[(), foreign.GuestStop]

pub fn make(
    f: Foreign[laws.Box],
    mode: u32,
) -> Result[Option[foreign.Ptr[laws.Cell]], foreign.GuestStop]

pub fn free(f: Foreign[laws.Box], take p: foreign.Ptr[laws.Cell]) -> Result[(), foreign.GuestStop]

pub fn write_then_stop(
    f: Foreign[laws.Box],
    mut data: Bytes,
    mode: u32,
    code: u32,
) -> Result[i32, foreign.GuestStop]
"#;

const CONTAINED_OUTCOMES_MAIN: &str = r#"
fn say(out: Stdout, text: String) waits {
    result.unwrap(stdout.write_line(out, text))
}

fn isolate_causes[R](take outcome: Result[Result[R, Causes], Capacity]) -> String {
    match take outcome {
        Ok(Ok(_)) => string.from("ok"),
        Ok(Error(causes)) => {
            let mut out = string.from("")
            let mut first = true
            for c in causes {
                if !first {
                    string.push(mut out, ";")
                }
                first = false
                match c.kind {
                    Fail(message) => string.push(mut out, message),
                    Division => string.push(mut out, "Division"),
                    Overflow => string.push(mut out, "Overflow"),
                    _ => string.push(mut out, "Other"),
                }
            }
            out
        },
        Error(_) => string.from("capacity"),
    }
}

fn ok_u64(take r: Result[u64, foreign.GuestStop]) -> u64 {
    match take r {
        Ok(n) => n,
        Error(_) => fail("unexpected stop"),
    }
}

fn loan_bytes() -> Bytes {
    let mut b: Bytes = list.with_capacity(4)
    list.append(mut b, b"\x01\x02\x03\x04")
    take b
}

resource type ExplicitBox {
    f: Foreign[laws.Box],
    p: foreign.Ptr[laws.Cell]
} drop(o) {
    let Ok(()) = native.free(o.f, o.p) else {
        fail("explicit release stopped")
    }
}

resource type QuietBox {
    f: Foreign[laws.Box],
    p: foreign.Ptr[laws.Cell]
} drop(o) {}

pub fn main(f: Foreign[laws.Box], out: Stdout) -> Result[(), Exit] waits {
    // Bare vs requesting callbacks succeeding on the same instance.
    let Ok(bare_val) = native.run(f, 10, 0) else {
        return Error(Exit(status: 2u8))
    }
    say(out, "bare ok \(bare_val)")
    let Ok(req_val) = native.run(f, 0, 7) else {
        return Error(Exit(status: 3u8))
    }
    say(out, "req ok \(req_val)")
    say(out, "count preserved \(ok_u64(native.count(f)))")

    // Full u32 RequestedExit range, each discarding the instance.
    for code in [
        0u32,
        1u32,
        254u32,
        255u32,
        256u32,
        257u32,
        65535u32,
        2147483648u32,
        4294967295u32,
    ] {
        let Error(RequestedExit(got)) = native.run(f, 1, code) else {
            return Error(Exit(status: 4u8))
        }
        say(out, "exit \(got) \(ok_u64(native.count(f)))")
    }

    // RequestedTrap vs Wasm Unreachable after a succeeding callback.
    let Error(RequestedTrap) = native.run(f, 2, 0) else {
        return Error(Exit(status: 5u8))
    }
    say(out, "req trap \(ok_u64(native.count(f)))")
    let Error(Unreachable) = native.run(f, 5, 0) else {
        return Error(Exit(status: 6u8))
    }
    say(out, "wasm unreachable \(ok_u64(native.count(f)))")

    // Unit export returning Result[(), foreign.GuestStop].
    let Ok(()) = native.unit(f, 0) else {
        return Error(Exit(status: 7u8))
    }
    say(out, "unit ok")
    let Error(Unreachable) = native.unit(f, 1) else {
        return Error(Exit(status: 8u8))
    }
    say(out, "unit unreachable \(ok_u64(native.count(f)))")
    let Error(RequestedTrap) = native.unit(f, 2) else {
        return Error(Exit(status: 9u8))
    }
    say(out, "unit req trap \(ok_u64(native.count(f)))")

    // Nested Result[Option[foreign.Ptr[Cell]], foreign.GuestStop] maker & release.
    let Ok(Some(p0)) = native.make(f, 0) else {
        return Error(Exit(status: 10u8))
    }
    let Ok(()) = native.free(f, p0) else {
        return Error(Exit(status: 11u8))
    }
    say(out, "make some ok")
    let Ok(None) = native.make(f, 1) else {
        return Error(Exit(status: 12u8))
    }
    say(out, "make none")
    let Error(Unreachable) = native.make(f, 2) else {
        return Error(Exit(status: 13u8))
    }
    say(out, "make unreachable \(ok_u64(native.count(f)))")
    let Error(RequestedExit(257u32)) = native.make(f, 3) else {
        return Error(Exit(status: 14u8))
    }
    say(out, "make exit 257 \(ok_u64(native.count(f)))")

    // Direct explicit release trapping returns Error(Unreachable).
    let Ok(Some(p_trap)) = native.make(f, 4) else {
        return Error(Exit(status: 15u8))
    }
    let Error(Unreachable) = native.free(f, p_trap) else {
        return Error(Exit(status: 16u8))
    }
    say(out, "free direct unreachable \(ok_u64(native.count(f)))")

    // Explicit release in a resource finalizer vs quiet mechanical release.
    let Ok(Some(p_ok)) = native.make(f, 0) else {
        return Error(Exit(status: 17u8))
    }
    let Ok(take box_ok) = ExplicitBox(f: f, p: p_ok) else {
        return Error(Exit(status: 18u8))
    }
    let _ = take box_ok
    say(out, "explicit drop ok")

    let primary_drop = isolate_causes(isolate(
        fn() -> u64 {
            let Ok(Some(p_bad)) = native.make(f, 4) else {
                fail("make failed")
            }
            let Ok(take box_bad) = ExplicitBox(f: f, p: p_bad) else {
                fail("box failed")
            }
            let _ = take box_bad
            0
        },
    ))
    say(out, "explicit drop primary \(primary_drop)")

    let secondary_drop = isolate_causes(isolate(
        fn() -> u64 {
            let Ok(Some(p_bad)) = native.make(f, 4) else {
                fail("make failed")
            }
            let Ok(take box_bad) = ExplicitBox(f: f, p: p_bad) else {
                fail("box failed")
            }
            let _ = box_bad.f
            fail("primary body failure")
        },
    ))
    say(out, "explicit drop secondary \(secondary_drop)")

    // Quiet mechanical release consumes orphan without invoking trapping free.
    let Ok(Some(p_quiet)) = native.make(f, 4) else {
        return Error(Exit(status: 19u8))
    }
    let Ok(take box_quiet) = QuietBox(f: f, p: p_quiet) else {
        return Error(Exit(status: 20u8))
    }
    let Error(Unreachable) = native.unit(f, 1) else {
        return Error(Exit(status: 20u8))
    }
    let _ = take box_quiet
    say(out, "quiet orphan ok \(ok_u64(native.count(f)))")

    // Mutable Bytes loan copy-back on Ok vs suppressed on every stop.
    let Error(Unreachable) = native.unit(f, 1) else {
        return Error(Exit(status: 21u8))
    }
    let mut b_ok = loan_bytes()
    let Ok(v_ok) = native.write_then_stop(f, mut b_ok, 0, 0) else {
        return Error(Exit(status: 22u8))
    }
    say(out, "loan ok \(v_ok) \(b_ok[0]) \(ok_u64(native.count(f)))")

    let mut b_exit = loan_bytes()
    let Error(RequestedExit(7u32)) = native.write_then_stop(f, mut b_exit, 1, 7) else {
        return Error(Exit(status: 23u8))
    }
    say(out, "loan exit 7 \(b_exit[0]) \(ok_u64(native.count(f)))")

    let mut b_trap = loan_bytes()
    let Error(RequestedTrap) = native.write_then_stop(f, mut b_trap, 2, 0) else {
        return Error(Exit(status: 24u8))
    }
    say(out, "loan req trap \(b_trap[0]) \(ok_u64(native.count(f)))")

    let mut b_unreach = loan_bytes()
    let Error(Unreachable) = native.write_then_stop(f, mut b_unreach, 5, 0) else {
        return Error(Exit(status: 25u8))
    }
    say(out, "loan unreachable \(b_unreach[0]) \(ok_u64(native.count(f)))")

    // Unchanged real host failures inside bare and requesting callbacks.
    say(
        out,
        "host bare fail \(isolate_causes(isolate(fn() -> Result[i32, foreign.GuestStop] { native.run(f, 11, 0) })))",
    )
    say(
        out,
        "host req fail \(isolate_causes(isolate(fn() -> Result[i32, foreign.GuestStop] { native.run(f, 3, 0) })))",
    )
    say(
        out,
        "host req div \(isolate_causes(isolate(fn() -> Result[i32, foreign.GuestStop] { native.run(f, 4, 0) })))",
    )
    say(
        out,
        "host req overflow \(isolate_causes(isolate(fn() -> Result[i32, foreign.GuestStop] { native.run(f, 6, 4294967295u32) })))",
    )
    Ok(())
}
"#;
