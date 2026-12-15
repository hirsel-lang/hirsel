// A synthetic contained guest, assembled here byte by byte, exercises the
// lifecycle of FFI-13 through a typed host import (FFI-12): `_initialize`
// runs once per instance, an import's results become instance state, a stop
// or failure raised by the import discards the instance, and a rebuilt guest
// replaces the old one in the same build store. The guest writes its own
// state before every import call, so a call that fails leaves a value that
// tells a kept instance, a restored one and a fresh one apart. The refusal
// cases are the FFI-11 shape rules and FFI-12 import bindings that no other
// law reaches. Every expected value is the guest's own arithmetic, done by
// hand from the bytes below.

const GUEST: &str = "hirsel.ai/g1_guest@1";
const GUEST_MODULE: &str = "FFI-11: module g1.wasm of hirsel.ai/g1_guest@1/guest";

/// `g1.wasm`: one memory page, the mutable `i64` globals `acc` (0) and
/// `calls` (1, starting at 0), and the import `env.step: [i64 i64] -> [i64]`,
/// function 0. `_initialize` (function 1) sets `acc = seed`. `g1_push(x)` (2)
/// first sets `calls = calls + 1`, then sets `acc = step(acc, x)` and returns
/// it. `g1_read()` (3) returns `acc` and `g1_calls()` (4) returns `calls`.
/// `shape` edits the sections before they are framed, so a refusal case
/// differs from the admitted guest only in the rule it breaks.
fn guest_module(seed: u8, shape: impl FnOnce(&mut Vec<(u8, Vec<u8>)>)) -> Vec<u8> {
    const I64: u8 = 0x7e;
    assert!(seed < 0x40, "a one-byte signed LEB128 seed");
    let types = wasm_types(&[
        (&[I64, I64], &[I64]),
        (&[], &[]),
        (&[I64], &[I64]),
        (&[], &[I64]),
    ]);
    let mut imports = vec![1];
    imports.extend(wasm_name("env"));
    imports.extend(wasm_name("step"));
    imports.extend([0, 0]);
    let mut exports = vec![5];
    for (name, kind, index) in [
        ("memory", 2, 0),
        ("_initialize", 0, 1),
        ("g1_push", 0, 2),
        ("g1_read", 0, 3),
        ("g1_calls", 0, 4),
    ] {
        exports.extend(wasm_name(name));
        exports.extend([kind, index]);
    }
    let initialize = [0x42, seed, 0x24, 0, 0x0b];
    let push = [
        0x23, 1, 0x42, 1, 0x7c, 0x24, 1, // calls = calls + 1
        0x23, 0, 0x20, 0, 0x10, 0, 0x24, 0, // acc = step(acc, x)
        0x23, 0, 0x0b,
    ];
    let read = [0x23, 0, 0x0b];
    let calls = [0x23, 1, 0x0b];
    let mut abi = wasm_name("hirsel_abi");
    abi.extend_from_slice(
        b"g1_push contained (u64) -> u64\ng1_read contained () -> u64\ng1_calls contained () -> u64\n",
    );
    let mut sections = vec![
        types,
        (2, imports),
        (3, vec![4, 1, 2, 3, 3]),
        wasm_memory(),
        (6, vec![2, I64, 1, 0x42, 0, 0x0b, I64, 1, 0x42, 0, 0x0b]),
        (7, exports),
        wasm_code(&[&initialize, &push, &read, &calls]),
        (0, abi),
    ];
    shape(&mut sections);
    wasm_module(&sections)
}

/// Replaces the export section with the admitted guest's exports, with the
/// one at `at` renamed to `name` and pointed at function `index`.
fn guest_exports(sections: &mut [(u8, Vec<u8>)], at: usize, name: &'static str, index: u8) {
    let mut exports = [
        ("memory", 2, 0),
        ("_initialize", 0, 1),
        ("g1_push", 0, 2),
        ("g1_read", 0, 3),
        ("g1_calls", 0, 4),
    ];
    exports[at] = (name, 0, index);
    let mut body = vec![exports.len() as u8];
    for (name, kind, index) in exports {
        body.extend(wasm_name(name));
        body.extend([kind, index]);
    }
    let at = sections.iter().position(|(id, _)| *id == 7).unwrap();
    sections[at].1 = body;
}

/// The bound target of `env.step`.
const HOST: &str =
    "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> Result[u64, foreign.Request] {
    if x == 0 {
        Error(RequestTrap)
    } else {
        Ok(acc * 10 + x)
    }
}
";

const GUEST_SOURCES: [(&str, &str); 3] = [
    ("api.hirsel", "pub opaque type Acc {}\n"),
    (
        "guest.hirsel",
        "pub fn push(f: Foreign[api.Acc], x: u64) -> Result[u64, foreign.GuestStop]

pub fn read(f: Foreign[api.Acc]) -> Result[u64, foreign.GuestStop]

pub fn calls(f: Foreign[api.Acc]) -> Result[u64, foreign.GuestStop]
",
    ),
    (
        "main.hirsel",
        r#"fn say(out: Stdout, text: String) waits {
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
                    Overflow => string.from("Overflow"),
                    _ => string.from("other"),
                }
            }
            string.from("none")
        },
        Error(_) => string.from("capacity"),
    }
}

fn state(out: Stdout, f: Foreign[api.Acc]) waits {
    number(out, "read", result.unwrap(guest.read(f)))
    number(out, "calls", result.unwrap(guest.calls(f)))
}

fn child(take f: Foreign[api.Acc]) -> u64 {
    let seed = result.unwrap(guest.read(f))
    seed * 1000 + result.unwrap(guest.push(f, 5))
}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    state(out, f)
    number(out, "push", result.unwrap(guest.push(f, 1)))
    number(out, "push", result.unwrap(guest.push(f, 2)))
    number(out, "push", result.unwrap(guest.push(f, 3)))
    state(out, f)
    let Error(RequestedTrap) = guest.push(f, 0) else { fail("expected request") }
    say(out, "requested trap")
    state(out, f)
    number(out, "push", result.unwrap(guest.push(f, 1)))
    let huge: u64 = 18446744073709551615
    say(out, primary(isolate(fn() -> u64 { result.unwrap(guest.push(f, huge - 69)) })))
    state(out, f)
    let _ = result.unwrap(guest.push(f, 4))
    let spawned = task.spawn(tasks, bytes 1048576, f, child)
    number(out, "child", result.unwrap(task.join(take spawned)))
    state(out, f)
    Ok(())
}
"#,
    ),
];

fn stage_guest(law: &PackageLaw, module: &[u8], host: &str) {
    use sha2::{Digest, Sha256};
    let pin = hirsel_core_ids::hex::encode(&Sha256::digest(module));
    law.write("hirsel.hcfg", "pkg_v1.Workspace(members: [\"g1_guest\"])\n");
    law.write("g1_guest/g1.wasm", module);
    law.write(
        "g1_guest/hirsel.hcfg",
        format!(
            r#"pkg_v1.Package(
    name: "hirsel.ai/g1_guest",
    version: "1.0.0",
    min_hirsel: "0.6.0",
    charge: ChargeV1,
    sources: [
        ("api.hirsel", "api"),
        ("guest.hirsel", "guest"),
        ("host.hirsel", "host"),
        ("main.hirsel", "main"),
    ],
    dependencies: [("std", Toolchain(package: "std", major: 1, authority: []))],
    foreign: Some([
        (
            "guest",
            Contained(
                symbols: "g1_",
                file: "g1.wasm",
                sha256: "{pin}",
                imports: Some([("env", "host")]),
            ),
        ),
    ]),
)
"#
        ),
    );
    for (file, text) in GUEST_SOURCES {
        law.write(&format!("g1_guest/{file}"), text);
    }
    law.write("g1_guest/host.hirsel", host);
}

/// The lines the program prints for a guest whose `_initialize` stores
/// `seed`. `step(acc, x)` is `acc * 10 + x`, and `step(acc, 0)` stops the
/// guest with `RequestTrap`.
fn guest_lines(seed: u64) -> Vec<String> {
    let state = |acc: u64, calls: u64| [format!("read {acc}"), format!("calls {calls}")];
    let pushed = [seed * 10 + 1, seed * 100 + 12, seed * 1000 + 123];
    let mut lines = Vec::from(state(seed, 0));
    lines.extend(pushed.map(|n| format!("push {n}")));
    lines.extend(state(pushed[2], 3));
    // The guest had
    // already counted the call, so a kept instance would read `calls 4` and
    // one restored to its state before the call `calls 3`. The instance is
    // discarded instead, so the next call instantiates again and
    // `_initialize` stores the seed again (FFI-13).
    lines.push("requested trap".to_owned());
    lines.extend(state(seed, 0));
    lines.push(format!("push {}", seed * 10 + 1));
    // `(seed * 10 + 1) * 10 + (2^64 − 70)` overflows in the import's own
    // checked arithmetic for every seed ≥ 1. That Hirsel cause is the
    // primary one (FFI-14), and it too discards the instance: a kept one
    // would read `calls 2`, a restored one `calls 1`.
    lines.push("Overflow".to_owned());
    lines.extend(state(seed, 0));
    // A spawned task gets its own instance: it reads the seed, not the
    // parent's `seed * 10 + 4`, and its pushes never reach the parent.
    lines.push(format!("child {}", seed * 1000 + seed * 10 + 5));
    lines.extend(state(seed * 10 + 4, 1));
    lines
}

fn build_guest(
    law: &PackageLaw,
    execution: &ContainedExecution,
    engine: &str,
    image: &Path,
) -> (Option<i32>, String, String) {
    let request = [
        "build",
        "g1_guest",
        "--entry",
        &format!("{GUEST}/main/main"),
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
        &format!("Foreign={GUEST}/api/Acc"),
        "--grant",
        "Tasks",
        "--grant",
        "Stdout",
        "--set",
        "build.root_limit=268435456",
    ]
    .into_iter()
    .chain(execution.link_args(&execution.runtime))
    .map(str::to_owned)
    .collect::<Vec<_>>();
    hirsel_native_fixtures::process::tape_request(&request, law.dir.path())
}

fn run_guest(
    law: &PackageLaw,
    execution: &ContainedExecution,
    engine: &str,
    image: &Path,
) -> Vec<String> {
    let command = execution.runner.command(image).unwrap();
    let out = std::process::Command::new("timeout")
        .arg("120s")
        .arg(command.get_program())
        .args(command.get_args())
        .current_dir(law.dir.path())
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "{engine}: {:?}\n{stdout}\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    stdout.lines().map(str::to_owned).collect()
}

#[test]
fn a_synthetic_guest_keeps_import_state_per_instance_and_is_replaced() {
    let law = PackageLaw::new();
    let execution = ContainedExecution::new(&law);
    let build = |engine: &str, image: &Path| build_guest(&law, &execution, engine, image);
    let run = |engine: &str, image: &Path| run_guest(&law, &execution, engine, image);

    for &engine in ContainedExecution::engines() {
        // The same store builds both guests, so a compiled guest reused for
        // different module bytes runs the old seed.
        for seed in [7, 9] {
            stage_guest(&law, &guest_module(seed, |_| {}), HOST);
            let image = law.path(&format!("image-{engine}-{seed}"));
            let (status, output, error) = build(engine, &image);
            assert_eq!(status, Some(0), "{engine} seed {seed}\n{output}\n{error}");
            assert_eq!(
                run(engine, &image),
                guest_lines(seed.into()),
                "{engine} seed {seed}"
            );
            std::fs::remove_file(image).unwrap();
        }
    }

    // FFI-11 refuses each shape, and FFI-12 each import binding, before
    // anything compiles. Admission does not depend on the backend.
    use sha2::{Digest, Sha256};
    const I64: u8 = 0x7e;
    let imports = |extra: &[u8]| {
        let mut body = vec![2];
        body.extend(wasm_name("env"));
        body.extend(wasm_name("step"));
        body.extend([0, 0]);
        body.extend(wasm_name("env"));
        body.extend_from_slice(extra);
        body
    };
    let import = |name: &str, ty: &[u8]| [&wasm_name(name)[..], ty].concat();
    let imported_memory = imports(&import("memory", &[2, 0, 1]));
    let imported_table = imports(&import("table", &[1, 0x70, 0, 0]));
    let imported_twice = imports(&import("step", &[0, 0]));
    let field = |module: &[u8], name: &str, ordinal: u8, reason: &str| {
        let pin = hirsel_core_ids::hex::encode(&Sha256::digest(module));
        format!(
            "{GUEST_MODULE} imports (\"env\", {name:?}): {reason} (import {ordinal} of sha256 {pin})"
        )
    };
    let mut refusals: Vec<(Vec<u8>, &str, String)> = vec![
        (
            guest_module(7, |sections| sections.insert(6, (8, vec![1]))),
            HOST,
            format!("{GUEST_MODULE} has a start function"),
        ),
        (
            guest_module(7, |sections| guest_exports(sections, 1, "_start", 1)),
            HOST,
            format!("{GUEST_MODULE} exports _start"),
        ),
        (
            guest_module(7, |sections| guest_exports(sections, 1, "_initialize", 3)),
            HOST,
            format!("{GUEST_MODULE} exports _initialize with a type other than [] -> []"),
        ),
        (
            guest_module(7, |sections| guest_exports(sections, 1, "helper", 1)),
            HOST,
            format!("{GUEST_MODULE} exports helper, which does not start with the prefix g1_"),
        ),
        (
            guest_module(7, |sections| {
                sections[1].1 = imported_memory;
                sections.retain(|(id, _)| *id != 5);
            }),
            HOST,
            format!("{GUEST_MODULE}: an imported memory"),
        ),
    ];
    // An import that no code calls, of type 4, so the guest still validates.
    let two_results = imports(&import("pair", &[0, 4]));
    for (shape, name, reason) in [
        (imported_table, "table", "not a function"),
        (imported_twice, "step", "the pair is imported twice"),
        (two_results, "pair", "unsupported lanes in [] -> [i64 i64]"),
    ] {
        let module = guest_module(7, |sections| {
            sections[0] = wasm_types(&[
                (&[I64, I64], &[I64]),
                (&[], &[]),
                (&[I64], &[I64]),
                (&[], &[I64]),
                (&[], &[I64, I64]),
            ]);
            sections[1].1 = shape;
        });
        let expected = field(&module, name, 1, reason);
        refusals.push((module, HOST, expected));
    }
    // Each target shape FFI-12 refuses, bound by the admitted guest.
    let admitted = guest_module(7, |_| {});
    for (host, reason) in [
        (
            "fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc + x }\n",
            " is private",
        ),
        (
            "pub fn step(m: foreign.GuestMemory, acc: u64, x: u64) -> u64 { acc + x }\n",
            " takes its guest memory other than mut",
        ),
        (
            "pub fn step(acc: u64, x: u64) -> u64 { acc + x }\n",
            " does not take mut m: foreign.GuestMemory first",
        ),
        (
            "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: bool) -> u64 { acc }\n",
            " takes x, which is not a by-value i32, u32, i64, u64, f32 or f64",
        ),
        (
            "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> bool { x == acc }\n",
            " returns other than (), i32, u32, i64, u64, f32 or f64 or such a result in Result[R, foreign.Request]",
        ),
        (
            "pub type Request = Forged(u32) | Halt\n\npub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> Result[u64, Request] { Ok(acc + x) }\n",
            " returns other than (), i32, u32, i64, u64, f32 or f64 or such a result in Result[R, foreign.Request]",
        ),
    ] {
        let expected = field(&admitted, "step", 0, &format!("{GUEST}/host/step{reason}"));
        refusals.push((admitted.clone(), host, expected));
    }
    let engine = ContainedExecution::engines()[0];
    let image = law.path("refused");
    for (module, host, expected) in refusals {
        stage_guest(&law, &module, host);
        let (status, output, error) = build(engine, &image);
        assert_eq!(status, Some(2), "{expected}\n{output}\n{error}");
        assert!(
            error
                .lines()
                .any(|line| line.strip_prefix("hirsel: ").unwrap_or(line) == expected),
            "{expected}: {error}"
        );
        assert!(!image.exists(), "{expected}: an image was written");
    }
}

#[test]
fn check_and_pack_admit_a_guest_s_imports_before_any_build() {
    // FFI-11's import walk needs no reach, so `check` and `pack` refuse an
    // import that a build would, with its line, and admit the bound guest
    // whose target lends its host state (FFI-12).
    use sha2::{Digest, Sha256};
    let law = PackageLaw::new();
    let libraries = law.libraries.to_str().unwrap().to_owned();
    let stage = |module: &[u8], host: &str| {
        stage_sources(&law, module, host, TALLY_HEADERS, &program(TALLY_MAIN));
    };
    let pack = || {
        law.run(&[
            "pack",
            "g1_guest",
            "--output",
            "g1.hpkg",
            "--libraries",
            &libraries,
        ])
    };
    let import = |namespace: &str, name: &str| {
        guest_module(7, |sections| {
            let mut body = vec![1];
            body.extend(wasm_name(namespace));
            body.extend(wasm_name(name));
            body.extend([0, 0]);
            sections[1].1 = body;
        })
    };
    let refusal = |module: &[u8], namespace: &str, name: &str, reason: &str| {
        let pin = hirsel_core_ids::hex::encode(&Sha256::digest(module));
        format!(
            "{GUEST_MODULE} imports ({namespace:?}, {name:?}): {reason} (import 0 of sha256 {pin})"
        )
    };
    let refused = |(status, stdout, stderr): (Option<i32>, String, String), expected: &str| {
        assert_eq!(status, Some(2), "{expected}\n{stdout}\n{stderr}");
        assert!(
            (stderr.lines()).any(|line| line.strip_prefix("hirsel: ").unwrap_or(line) == expected),
            "{expected}: {stderr}"
        );
    };
    let unbound = import("wasi_snapshot_preview1", "fd_write");
    let missing = import("env", "seek");
    let admitted = guest_module(7, |_| {});
    let narrow = "pub type Tally { n: u64, hits: u64 }

pub fn step(mut s: Tally, mut m: foreign.GuestMemory, acc: u64, x: u32) -> Result[u64, foreign.Request] {
    s.hits = s.hits + 1
    Ok(acc)
}
";
    for (module, host, expected) in [
        (
            &unbound,
            TALLY_HOST,
            refusal(
                &unbound,
                "wasi_snapshot_preview1",
                "fd_write",
                "the namespace is not bound",
            ),
        ),
        (
            &missing,
            TALLY_HOST,
            refusal(&missing, "env", "seek", "host has no function \"seek\""),
        ),
        (
            &admitted,
            narrow,
            refusal(
                &admitted,
                "env",
                "step",
                "the binding expects (u64, u32) -> u64 as [i64 i32] -> [i64], \
                 but the import has type [i64 i64] -> [i64]",
            ),
        ),
    ] {
        stage(module, host);
        refused(law.run(&["check", "g1_guest"]), &expected);
        refused(pack(), &expected);
        assert!(
            !law.path("g1.hpkg").exists(),
            "{expected}: an archive was written"
        );
    }

    stage(&admitted, TALLY_HOST);
    PackageLaw::pass(law.run(&["check", "g1_guest"]));
    PackageLaw::pass(pack());
    assert!(
        law.path("g1.hpkg").exists(),
        "the admitted guest was not packed"
    );
}
