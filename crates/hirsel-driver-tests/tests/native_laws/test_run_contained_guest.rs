// A synthetic contained guest, assembled here byte by byte, exercises the
// lifecycle of FFI-13 through a typed host import (FFI-12): `_initialize`
// runs once per instance, an import's results become instance state, a stop
// or failure raised by the import discards the instance, and a rebuilt guest
// replaces the old one in the same build store. The refusal cases are the
// FFI-11 shape rules that no other law reaches. Every expected value is the
// guest's own arithmetic, done by hand from the bytes below.

const GUEST: &str = "hirsel.ai/g1_guest@1";
const GUEST_MODULE: &str = "FFI-11: module g1.wasm of hirsel.ai/g1_guest@1/guest";

/// `g1.wasm`: one memory page, one mutable `i64` global `acc`, and the import
/// `env.step: [i64 i64] -> [i64]`, function 0. `_initialize` (function 1)
/// sets `acc = seed`. `g1_push(x)` (2) sets `acc = step(acc, x)` and returns
/// it. `g1_read()` (3) returns `acc`. `shape` edits the sections before they
/// are framed, so a refusal case differs from the admitted guest only in the
/// rule it breaks.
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
    let mut exports = vec![4];
    for (name, kind, index) in [
        ("memory", 2, 0),
        ("_initialize", 0, 1),
        ("g1_push", 0, 2),
        ("g1_read", 0, 3),
    ] {
        exports.extend(wasm_name(name));
        exports.extend([kind, index]);
    }
    let initialize = [0x42, seed, 0x24, 0, 0x0b];
    let push = [0x23, 0, 0x20, 0, 0x10, 0, 0x24, 0, 0x23, 0, 0x0b];
    let read = [0x23, 0, 0x0b];
    let mut abi = wasm_name("hirsel_abi");
    abi.extend_from_slice(b"g1_push contained (u64) -> u64\ng1_read contained () -> u64\n");
    let mut sections = vec![
        types,
        (2, imports),
        (3, vec![3, 1, 2, 3]),
        wasm_memory(),
        (6, vec![1, I64, 1, 0x42, 0, 0x0b]),
        (7, exports),
        wasm_code(&[&initialize, &push, &read]),
        (0, abi),
    ];
    shape(&mut sections);
    wasm_module(&sections)
}

/// Replaces the export section with these exports of the admitted guest's
/// indices.
fn guest_exports(sections: &mut [(u8, Vec<u8>)], exports: &[(&str, u8, u8)]) {
    let mut body = vec![exports.len() as u8];
    for &(name, kind, index) in exports {
        body.extend(wasm_name(name));
        body.extend([kind, index]);
    }
    let at = sections.iter().position(|(id, _)| *id == 7).unwrap();
    sections[at].1 = body;
}

const GUEST_SOURCES: [(&str, &str); 4] = [
    ("api.hirsel", "pub opaque type Acc {}\n"),
    (
        "guest.hirsel",
        "pub fn push(f: Foreign[api.Acc], x: u64) -> u64

pub fn read(f: Foreign[api.Acc]) -> u64
",
    ),
    (
        "host.hirsel",
        "pub fn step(mut m: foreign.GuestMemory, acc: u64, x: u64) -> u64 {
    if x == 0 {
        foreign.guest_trap(mut m)
    } else {
        acc * 10 + x
    }
}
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

fn child(take f: Foreign[api.Acc]) -> u64 {
    let seed = guest.read(f)
    seed * 1000 + guest.push(f, 5)
}

pub fn main(f: Foreign[api.Acc], tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    number(out, "init", guest.read(f))
    number(out, "push", guest.push(f, 1))
    number(out, "push", guest.push(f, 2))
    number(out, "push", guest.push(f, 3))
    number(out, "read", guest.read(f))
    say(out, primary(isolate(fn() -> u64 { guest.push(f, 0) })))
    number(out, "read", guest.read(f))
    let huge: u64 = 18446744073709551615
    say(out, primary(isolate(fn() -> u64 { guest.push(f, huge - 69) })))
    number(out, "read", guest.read(f))
    let _ = guest.push(f, 4)
    let spawned = task.spawn(tasks, bytes 1048576, f, child)
    number(out, "child", result.unwrap(task.join(take spawned)))
    number(out, "read", guest.read(f))
    Ok(())
}
"#,
    ),
];

fn stage_guest(law: &PackageLaw, module: &[u8]) {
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
    min_hirsel: "0.4.4",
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
}

/// The lines the program prints for a guest whose `_initialize` stores
/// `seed`. `step(acc, x)` is `acc * 10 + x`, and `step(acc, 0)` stops the
/// guest with `foreign.guest_trap`.
fn guest_lines(seed: u64) -> Vec<String> {
    let pushed = [seed * 10 + 1, seed * 100 + 12, seed * 1000 + 123];
    let mut lines = vec![format!("init {seed}")];
    lines.extend(pushed.map(|n| format!("push {n}")));
    lines.extend([
        format!("read {}", pushed[2]),
        // FFI-14: the import's stop is the trap `unreachable`, and the
        // instance is discarded, so the next call instantiates again and
        // `_initialize` stores the seed again (FFI-13).
        "contained trap: unreachable".to_owned(),
        format!("read {seed}"),
        // `seed * 10 + (2^64 − 70)` overflows in the import's own checked
        // arithmetic for every seed ≥ 7. That Hirsel cause is the primary
        // one (FFI-14), and it too discards the instance.
        "Overflow".to_owned(),
        format!("read {seed}"),
        // A spawned task gets its own instance: it reads the seed, not the
        // parent's `seed * 10 + 4`, and its pushes never reach the parent.
        format!("child {}", seed * 1000 + seed * 10 + 5),
        format!("read {}", seed * 10 + 4),
    ]);
    lines
}

#[test]
fn a_synthetic_guest_keeps_import_state_per_instance_and_is_replaced() {
    use std::process::Command;

    let law = PackageLaw::new();
    let execution = ContainedExecution::new(&law);
    let build = |engine: &str, image: &Path| {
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
    };
    let run = |engine: &str, image: &Path| {
        let command = execution.runner.command(image).unwrap();
        let out = Command::new("timeout")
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
        stdout.lines().map(str::to_owned).collect::<Vec<_>>()
    };

    for &engine in ContainedExecution::engines() {
        // The same store builds both guests, so a compiled guest reused for
        // different module bytes runs the old seed.
        for seed in [7, 9] {
            stage_guest(&law, &guest_module(seed, |_| {}));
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

    // FFI-11 refuses each shape before anything compiles. Admission does not
    // depend on the backend.
    let mut imported_memory = vec![2];
    imported_memory.extend(wasm_name("env"));
    imported_memory.extend(wasm_name("step"));
    imported_memory.extend([0, 0]);
    imported_memory.extend(wasm_name("env"));
    imported_memory.extend(wasm_name("memory"));
    imported_memory.extend([2, 0, 1]);
    let refusals: [(Vec<u8>, String); 5] = [
        (
            guest_module(7, |sections| sections.insert(6, (8, vec![1]))),
            format!("{GUEST_MODULE} has a start function"),
        ),
        (
            guest_module(7, |sections| {
                guest_exports(
                    sections,
                    &[
                        ("memory", 2, 0),
                        ("_start", 0, 1),
                        ("g1_push", 0, 2),
                        ("g1_read", 0, 3),
                    ],
                );
            }),
            format!("{GUEST_MODULE} exports _start"),
        ),
        (
            guest_module(7, |sections| {
                guest_exports(
                    sections,
                    &[
                        ("memory", 2, 0),
                        ("_initialize", 0, 3),
                        ("g1_push", 0, 2),
                        ("g1_read", 0, 3),
                    ],
                );
            }),
            format!("{GUEST_MODULE} exports _initialize with a type other than [] -> []"),
        ),
        (
            guest_module(7, |sections| {
                guest_exports(
                    sections,
                    &[
                        ("memory", 2, 0),
                        ("helper", 0, 1),
                        ("g1_push", 0, 2),
                        ("g1_read", 0, 3),
                    ],
                );
            }),
            format!("{GUEST_MODULE} exports helper, which does not start with the prefix g1_"),
        ),
        (
            guest_module(7, |sections| {
                sections[1].1 = imported_memory;
                sections.retain(|(id, _)| *id != 5);
            }),
            format!("{GUEST_MODULE}: an imported memory"),
        ),
    ];
    let engine = ContainedExecution::engines()[0];
    let image = law.path("refused");
    for (module, expected) in refusals {
        stage_guest(&law, &module);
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
