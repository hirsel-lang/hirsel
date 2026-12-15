// FFI-12 host state, end to end through the synthetic guest: an interface
// whose import targets take `mut s: S` lends each call's own `S` to them, and
// their writes reach the caller directly. Its headers take `mut s: S` after
// `Foreign`, which never crosses into Wasm, so one guest serves a stateless
// and a stateful interface alike. FAIL-16 keeps a caller's `mut` place out of
// an `isolate` body, so a trapped call's state is the body's own and the
// caller sees only that the instance was replaced. Every expected value is the
// guest's and the targets' arithmetic, done by hand.

/// `step` with a `Tally`: it counts each crossing before the guest can stop.
const TALLY_HOST: &str = "pub type Tally { n: u64, hits: u64 }

pub fn step(mut s: Tally, mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    s.n = s.n + x
    s.hits = s.hits + 1
    if x >= 1000 {
        foreign.guest_trap(mut m)
    } else {
        acc * 10 + x
    }
}
";

/// `TALLY_HOST`'s arithmetic through core primitives that have no body of
/// their own: `list.push` on an empty list holds the one `x`, `map.insert`
/// into a fresh map holds one entry, and `int.truncate` keeps `x` below 256.
const PRIMITIVE_HOST: &str = "pub type Tally { n: u64, hits: u64 }

pub fn step(mut s: Tally, mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    let mut xs: List[u64] = list.new()
    list.push(mut xs, x)
    let mut seen: Map[u64, u64] = map.new()
    map.insert(mut seen, x, x)
    s.n = s.n + list.len(xs) * x
    s.hits = s.hits + map.len(seen)
    if x >= 1000 {
        foreign.guest_trap(mut m)
    } else {
        let low: u8 = int.truncate(x)
        acc * 10 + int.widen(low)
    }
}
";

const TALLY_HEADERS: &str = "pub fn push(f: Foreign[api.Acc], mut s: host.Tally, x: u64) -> u64

pub fn read(f: Foreign[api.Acc], mut s: host.Tally) -> u64

pub fn calls(f: Foreign[api.Acc], mut s: host.Tally) -> u64
";

const PRELUDE: &str = r#"fn say(out: Stdout, text: String) waits {
    result.unwrap(stdout.write_line(out, text))
}

fn number(out: Stdout, label: String, n: u64) waits {
    let mut s = string.from(label)
    string.push_char(mut s, ' ')
    string.push(mut s, "\(n)")
    say(out, s)
}

fn primary(take outcome: Result[Result[u64, Causes], Capacity]) -> String {
    match take outcome {
        Ok(Ok(n)) => string.from("ok \(n)"),
        Ok(Error(causes)) => {
            for c in causes {
                return match c.kind {
                    Fail(message) => string.from(message),
                    _ => string.from("other"),
                }
            }
            string.from("none")
        },
        Error(_) => string.from("capacity"),
    }
}
"#;

const TALLY_MAIN: &str = r#"fn tally(out: Stdout, t: host.Tally) waits {
    number(out, "n", t.n)
    number(out, "hits", t.hits)
}

fn state(out: Stdout, f: Foreign[api.Acc], mut t: host.Tally) waits {
    number(out, "read", guest.read(f, mut t))
    number(out, "calls", guest.calls(f, mut t))
}

fn child(take f: Foreign[api.Acc]) -> u64 {
    let mut c = host.Tally(n: 50, hits: 0)
    let _ = guest.push(f, mut c, 5)
    c.n * 10 + c.hits
}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let mut t = host.Tally(n: 0, hits: 0)
    number(out, "push", guest.push(f, mut t, 1))
    number(out, "push", guest.push(f, mut t, 2))
    number(out, "push", guest.push(f, mut t, 3))
    tally(out, t)
    state(out, f, mut t)
    say(out, primary(isolate(fn() -> u64 {
        let mut w = host.Tally(n: 0, hits: 0)
        guest.push(f, mut w, 1000)
    })))
    state(out, f, mut t)
    tally(out, t)
    let mut u = host.Tally(n: 100, hits: 0)
    number(out, "push", guest.push(f, mut u, 5))
    tally(out, u)
    tally(out, t)
    let spawned = task.spawn(tasks, bytes 1048576, f, child)
    number(out, "child", result.unwrap(task.join(take spawned)))
    tally(out, t)
    Ok(())
}
"#;

fn tally_lines(seed: u64) -> Vec<String> {
    let pair = |a: &str, x: u64, b: &str, y: u64| [format!("{a} {x}"), format!("{b} {y}")];
    let mut lines = Vec::new();
    for n in [seed * 10 + 1, seed * 100 + 12, seed * 1000 + 123] {
        lines.push(format!("push {n}"));
    }
    // Each push lent `t`, so the target's writes are there: 1 + 2 + 3.
    lines.extend(pair("n", 6, "hits", 3));
    lines.extend(pair("read", seed * 1000 + 123, "calls", 3));
    // The stop discards the instance (FFI-13); `t` was not lent to it.
    lines.push("contained trap: unreachable".to_owned());
    lines.extend(pair("read", seed, "calls", 0));
    lines.extend(pair("n", 6, "hits", 3));
    // `u` is that call's state: 100 + 5, and `t` is not touched.
    lines.push(format!("push {}", seed * 10 + 5));
    lines.extend(pair("n", 105, "hits", 1));
    lines.extend(pair("n", 6, "hits", 3));
    // The child lends its own `c`: (50 + 5) * 10 + 1.
    lines.push("child 551".to_owned());
    lines.extend(pair("n", 6, "hits", 3));
    lines
}

/// `g1.wasm` with a loan: `g1_mark(ptr, len, x)` counts the call, writes 42
/// to the loan's first byte, then sets `acc = step(acc, x)` and returns it.
/// `g1_loan_area` places loans at 1024. The rest is `guest_module`'s.
fn loan_module(seed: u8) -> Vec<u8> {
    const I32: u8 = 0x7f;
    const I64: u8 = 0x7e;
    assert!(seed < 0x40, "a one-byte signed LEB128 seed");
    let types = wasm_types(&[
        (&[I64, I64], &[I64]),
        (&[], &[]),
        (&[I32], &[I32]),
        (&[I32, I32, I64], &[I64]),
        (&[], &[I64]),
    ]);
    let mut imports = vec![1];
    imports.extend(wasm_name("env"));
    imports.extend(wasm_name("step"));
    imports.extend([0, 0]);
    let mut exports = vec![6];
    for (name, kind, index) in [
        ("memory", 2, 0),
        ("_initialize", 0, 1),
        ("g1_loan_area", 0, 2),
        ("g1_mark", 0, 3),
        ("g1_read", 0, 4),
        ("g1_calls", 0, 5),
    ] {
        exports.extend(wasm_name(name));
        exports.extend([kind, index]);
    }
    let initialize = [0x42, seed, 0x24, 0, 0x0b];
    let area = [0x41, 0x80, 0x08, 0x0b];
    let mark = [
        0x23, 1, 0x42, 1, 0x7c, 0x24, 1, // calls = calls + 1
        0x20, 0, 0x41, 42, 0x3a, 0, 0, // store8(ptr, 42)
        0x23, 0, 0x20, 2, 0x10, 0, 0x24, 0, // acc = step(acc, x)
        0x23, 0, 0x0b,
    ];
    let read = [0x23, 0, 0x0b];
    let calls = [0x23, 1, 0x0b];
    let mut abi = wasm_name("hirsel_abi");
    abi.extend_from_slice(
        b"g1_mark contained (mut list u8, u64) -> u64\ng1_read contained () -> u64\ng1_calls contained () -> u64\n",
    );
    wasm_module(&[
        types,
        (2, imports),
        (3, vec![5, 1, 2, 3, 4, 4]),
        wasm_memory(),
        (6, vec![2, I64, 1, 0x42, 0, 0x0b, I64, 1, 0x42, 0, 0x0b]),
        (7, exports),
        wasm_code(&[&initialize, &area, &mark, &read, &calls]),
        (0, abi),
    ])
}

/// The interface's state when `state` is a lent `Bytes`, else none: the
/// headers and program differ only in that leading `mut s: Bytes`.
fn bytes_sources(state: bool) -> (String, String, &'static str) {
    let (param, pass, report, working, host) = if state {
        (
            ", mut s: Bytes",
            ", mut s",
            "    number(out, \"state\", total(s))\n    number(out, \"len\", list.len(s))\n",
            "        let mut s: Bytes = list.with_capacity(1)\n        list.push(mut s, 0u8)\n",
            "pub fn step(mut s: Bytes, mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    s[0] = 7u8
    if x >= 1000 {
        foreign.guest_trap(mut m)
    } else {
        acc * 10 + x
    }
}
",
        )
    } else {
        (
            "",
            "",
            "",
            "",
            "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    if x >= 1000 {
        foreign.guest_trap(mut m)
    } else {
        acc * 10 + x
    }
}
",
        )
    };
    let headers = format!(
        "pub fn mark(f: Foreign[api.Acc]{param}, mut b: Bytes, x: u64) -> u64

pub fn read(f: Foreign[api.Acc]{param}) -> u64

pub fn calls(f: Foreign[api.Acc]{param}) -> u64
"
    );
    let main = format!(
        r#"fn total(b: Bytes) -> u64 {{
    let mut n: u64 = 0
    for x in b {{
        n = n + int.widen(x)
    }}
    n
}}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {{
{working}    let mut b: Bytes = list.with_capacity(3)
    list.push(mut b, 1u8)
    list.push(mut b, 2u8)
    list.push(mut b, 3u8)
    number(out, "mark", guest.mark(f{pass}, mut b, 4))
    number(out, "loan", total(b))
{report}    say(out, primary(isolate(fn() -> u64 {{
{working}        let mut c: Bytes = list.with_capacity(1)
        list.push(mut c, 1u8)
        guest.mark(f{pass}, mut c, 1000)
    }})))
    number(out, "read", guest.read(f{pass}))
    number(out, "calls", guest.calls(f{pass}))
    number(out, "loan", total(b))
{report}    Ok(())
}}
"#
    );
    (headers, main, host)
}

fn bytes_lines(seed: u64, state: bool) -> Vec<String> {
    // The guest wrote 42 over the loan's 1, and the copy came back: 42 + 2 + 3.
    // A stateful target wrote 7 over the 0 in `s` itself.
    let report = |lines: &mut Vec<String>| {
        lines.push("loan 47".to_owned());
        if state {
            lines.extend(["state 7".to_owned(), "len 1".to_owned()]);
        }
    };
    let mut lines = vec![format!("mark {}", seed * 10 + 4)];
    report(&mut lines);
    lines.push("contained trap: unreachable".to_owned());
    lines.extend([format!("read {seed}"), "calls 0".to_owned()]);
    report(&mut lines);
    lines
}

fn program(main: &str) -> String {
    format!("{PRELUDE}\n{main}")
}

fn stage_sources(law: &PackageLaw, module: &[u8], host: &str, headers: &str, main: &str) {
    stage_guest(law, module, host);
    law.write("g1_guest/guest.hirsel", headers);
    law.write("g1_guest/main.hirsel", main);
}

#[test]
fn a_contained_interface_lends_each_call_its_own_host_state() {
    let law = PackageLaw::new();
    let execution = ContainedExecution::new(&law);
    let seed = 7;
    for &engine in ContainedExecution::engines() {
        let image = law.path(&format!("image-{engine}"));
        let mut built = |module: &[u8], host: &str, headers: &str, main: &str| {
            stage_sources(&law, module, host, headers, main);
            let (status, output, error) = build_guest(&law, &execution, engine, &image);
            assert_eq!(status, Some(0), "{engine}\n{headers}\n{output}\n{error}");
            let lines = run_guest(&law, &execution, engine, &image);
            std::fs::remove_file(&image).unwrap();
            lines
        };
        for (host, what) in [(TALLY_HOST, "Tally"), (PRIMITIVE_HOST, "core primitives")] {
            assert_eq!(
                built(
                    &guest_module(seed, |_| {}),
                    host,
                    TALLY_HEADERS,
                    &program(TALLY_MAIN)
                ),
                tally_lines(seed.into()),
                "{engine} {what}"
            );
        }
        // The same guest bytes for both: the first `mut Bytes` is a loan
        // when the targets take no state and the state when they take it.
        for state in [false, true] {
            let (headers, main, host) = bytes_sources(state);
            assert_eq!(
                built(&loan_module(seed), host, &headers, &program(&main)),
                bytes_lines(seed.into(), state),
                "{engine} Bytes state {state}"
            );
        }
    }

    let tally = hirsel_core_ids::DefPath::from_full(&format!("{GUEST}/host/Tally"))
        .unwrap()
        .definition_identity();
    let other = hirsel_core_ids::DefPath::from_full(&format!("{GUEST}/host/Other"))
        .unwrap()
        .definition_identity();
    let stateless =
        "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc + x }\n";
    let second = |target: &str| format!("{TALLY_HOST}pub type Other {{ n: u64 }}\n\n{target}");
    let two_imports = guest_module(seed, |sections| {
        let mut body = vec![2];
        for name in ["step", "other"] {
            body.extend(wasm_name("env"));
            body.extend(wasm_name(name));
            body.extend([0, 0]);
        }
        sections[1].1 = body;
    });
    let pin = |module: &[u8]| {
        use sha2::{Digest, Sha256};
        hirsel_core_ids::hex::encode(&Sha256::digest(module))
    };
    let field = |module: &[u8], name: &str, ordinal: u8, reason: &str| {
        let pin = pin(module);
        format!(
            "{GUEST_MODULE} imports (\"env\", {name:?}): {reason} (import {ordinal} of sha256 {pin})"
        )
    };
    let admitted = guest_module(seed, |_| {});
    let header = |name: &str, reason: String| format!("FFI-12: {GUEST}/guest/{name} {reason}");
    let other_main = r#"pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let mut o = host.Other(n: 0)
    number(out, "push", guest.push(f, mut o, 1))
    number(out, "read", guest.read(f, mut o))
    number(out, "calls", guest.calls(f, mut o))
    Ok(())
}
"#;
    let original_main = GUEST_SOURCES[2].1;
    let other_headers = TALLY_HEADERS.replace("host.Tally", "host.Other");
    let refusals: Vec<(Vec<u8>, String, &str, String, String)> = vec![
        (
            two_imports.clone(),
            second("pub fn other(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc }\n"),
            TALLY_HEADERS,
            program(TALLY_MAIN),
            field(
                &two_imports,
                "other",
                1,
                &format!(
                    "its target takes no host state, but the target of (\"env\", \"step\") takes host state {tally}"
                ),
            ),
        ),
        (
            two_imports.clone(),
            second(
                "pub fn other(mut s: Other, mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc }\n",
            ),
            TALLY_HEADERS,
            program(TALLY_MAIN),
            field(
                &two_imports,
                "other",
                1,
                &format!(
                    "its target takes host state {other}, but the target of (\"env\", \"step\") takes host state {tally}"
                ),
            ),
        ),
        (
            admitted.clone(),
            "pub fn step(mut s: Tasks, mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc }\n"
                .to_owned(),
            GUEST_SOURCES[1].1,
            original_main.to_owned(),
            field(
                &admitted,
                "step",
                0,
                &format!("{GUEST}/host/step takes host state s, which is not closed owned data"),
            ),
        ),
        (
            admitted.clone(),
            TALLY_HOST.to_owned(),
            GUEST_SOURCES[1].1,
            original_main.to_owned(),
            header(
                "calls",
                format!(
                    "does not take mut s: {tally} immediately after Foreign, the host state its interface's import targets take"
                ),
            ),
        ),
        (
            admitted.clone(),
            second(""),
            &other_headers,
            program(other_main),
            header(
                "calls",
                format!(
                    "does not take mut s: {tally} immediately after Foreign, the host state its interface's import targets take"
                ),
            ),
        ),
        (
            admitted.clone(),
            format!("pub type Tally {{ n: u64, hits: u64 }}\n\n{stateless}"),
            TALLY_HEADERS,
            program(TALLY_MAIN),
            header(
                "calls",
                format!("takes host state {tally}, which no import target of its interface takes"),
            ),
        ),
    ];
    let engine = ContainedExecution::engines()[0];
    let image = law.path("refused");
    for (module, host, headers, main, expected) in refusals {
        stage_sources(&law, &module, &host, headers, &main);
        let (status, output, error) = build_guest(&law, &execution, engine, &image);
        assert_eq!(status, Some(2), "{expected}\n{output}\n{error}");
        assert!(
            error
                .lines()
                .any(|line| line.strip_prefix("hirsel: ").unwrap_or(line) == expected),
            "{expected}: {error}"
        );
        assert!(!image.exists(), "{expected}: an image was written");
    }
    // A header's host state is checked where it is declared.
    let headers = TALLY_HEADERS.replace("host.Tally", "Tasks");
    stage_sources(&law, &admitted, TALLY_HOST, &headers, &program(TALLY_MAIN));
    let (status, output, error) = build_guest(&law, &execution, engine, &image);
    assert_eq!(status, Some(1), "{output}\n{error}");
    assert!(
        error
            .lines()
            .any(|line| line.starts_with("./g1_guest/guest.hirsel:1:")
                && line.ends_with("FFI-12 host state is closed owned data")),
        "{error}"
    );
    assert!(!image.exists());
}

// `inspect --foreign-header` reads a contained header's host state from the
// import targets its bound namespaces name, as admission does, so a stateful
// `mut s: Bytes` is no loan. The expected ABI text is `loan_module`'s own
// section, which the build above admits for both interfaces.
#[test]
fn inspect_foreign_header_takes_host_state_from_the_bound_targets() {
    let law = PackageLaw::new();
    let module = format!("{GUEST}/guest");
    let inspect = |print: &str| {
        law.run(&[
            "inspect",
            law.path("g1_guest").to_str().unwrap(),
            print,
            &module,
        ])
    };
    let abi = "g1_calls contained () -> u64\n\
               g1_mark contained (mut list u8, u64) -> u64\n\
               g1_read contained () -> u64\n";
    for state in [false, true] {
        let (headers, main, host) = bytes_sources(state);
        stage_sources(&law, &loan_module(7), host, &headers, &program(&main));
        assert_eq!(
            PackageLaw::pass(inspect("--foreign-abi")),
            abi,
            "state {state}"
        );
        let header = PackageLaw::pass(inspect("--foreign-header"));
        assert!(
            header
                .lines()
                .any(|line| line == "uint64_t g1_mark(uint8_t *b_ptr, uint32_t b_len, uint64_t);"),
            "state {state}: {header}"
        );
    }
    // No header settles a state that rests on which targets the guest
    // imports, so inspect names the targets instead of printing a loan.
    let (headers, main, host) = bytes_sources(true);
    let stateless = "pub fn other(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc }\n";
    for (host, reason) in [
        (
            format!("{host}\n{stateless}"),
            format!(
                "FFI-12: the import targets of {module} take no host state and host state \
                 core@1/core/List[u8], so its host state depends on which of them its module imports"
            ),
        ),
        (
            "pub type Unused { n: u64 }\n".to_owned(),
            format!(
                "FFI-12: {module} has no import target in its bound modules, so no header \
                 can say whether it takes host state"
            ),
        ),
    ] {
        stage_sources(&law, &loan_module(7), &host, &headers, &program(&main));
        for print in ["--foreign-abi", "--foreign-header"] {
            PackageLaw::refuse(inspect(print), &reason);
        }
    }
}
