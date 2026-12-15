use crate::runtime::env_record_runtime;
use crate::support::{native_options, source_request};
use hirsel_core_driver::prelude::*;
use hirsel_core_driver::{Driver, Meter, native::Backend, package};
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::PackageManifest;
use hirsel_driver_fixtures::recording::{
    frame_position, u4_blocks, u4_patched, u4_replay, u4_stream, unit_streams,
};
use hirsel_driver_fixtures::tape_run;
use hirsel_pkg::grant::kind as grant_kind;
use std::path::Path;

const U5_CLIENTS: &str = r#"
fn relay(take cs: (Client[u64], Client[u64], Client[u64], Client[Client[u64]])) -> Client[u64] waits {
    let (take kept, take dropped, take passed, take hello) = take cs
    result.unwrap(conn.send(kept, 7))
    drop(take dropped)
    result.unwrap(conn.send(hello, take passed))
    drop(take hello)
    kept
}

pub fn main(tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let (c, inbox): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(2, bytes 0))
    let other = conn.client(c)
    let third = conn.client(c)
    let (hello, hello_in): (Client[Client[u64]], Inbox[Client[u64]]) = result.unwrap(conn.new(1, bytes 0))
    let x = (take c, take other, take third, take hello)
    let h = result.unwrap(task.spawn_unit(tasks, bytes 65536, take x, relay))
    let back = result.unwrap(task.join(take h))
    result.unwrap(conn.send(back, 5))
    drop(take back)
    let passed = result.unwrap(conn.receive(hello_in))
    drop(take passed)
    let a = result.unwrap(conn.receive(inbox))
    let b = result.unwrap(conn.receive(inbox))
    if a * 10 + b != 75 { return Error(Exit(status: 3)) }
    result.unwrap(stdout.write(out, "clients"))
    Ok(())
}
"#;

#[test]
#[ignore = "explicit native integration target"]
fn u5_clients_cross_and_drop_in_another_unit() {
    hirsel_test_platform::openat2_required::require();

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    let build = |source: &str, name: &str, backend: Backend| {
        let mut request = source_request(source, dir.path());
        request.inputs.packages[1] =
            PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
        let product = Driver::new(hirsel_compiler_id::IDENTITY)
            .check(request, &mut Meter::new(false))
            .unwrap();
        assert!(product.accepted(), "{:?}", product.diagnostics);
        let mut options = native_options(backend, dir.path());
        options.runtime = env_record_runtime();
        options.recording = true;
        options.grant_mask = ["Tasks", "Stdout"]
            .iter()
            .fold(0, |m, g| m | 1 << grant_kind(g).unwrap());
        options.cas = dir.path().join(format!("{name}-store-{backend:?}"));
        options.output = dir.path().join(format!("{name}-{backend:?}"));
        product.build(&entry, &options).unwrap().executable
    };
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let program = build(U5_CLIENTS, "u5c", backend);
        let path = dir.path().join(format!("u5c-{backend:?}.tape"));
        let (code, out, err) = tape_run(&program, &[], Some(&path));
        assert_eq!(
            (code, out.as_str()),
            (Some(0), "clients"),
            "{backend:?}: {err}"
        );
        let frames = unit_streams(&path, &format!("{backend:?}"), &["root", "root.0"]);
        for unit in [None, Some("root"), Some("root.0")] {
            let (code, out, err) = u4_replay(&program, &path, unit);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (Some(0), "", ""),
                "{backend:?} {unit:?}: {frames:#?}"
            );
        }
        let tape = std::fs::read(&path).unwrap();
        let tape_id = hirsel_tape_format::Index::open(|at: u64, b: &mut [u8]| {
            std::os::unix::fs::FileExt::read_at(&std::fs::File::open(&path).unwrap(), b, at)
        })
        .unwrap()
        .1
        .tape_id;
        let one_line =
            |name: &str, stream: u32, after: &[u8], window: &[u8], at: usize, expected: &str| {
                let wrong = u4_patched(&tape, &tape_id, stream, |payload| {
                    let from = match after {
                        [] => 0,
                        _ => match payload.windows(after.len()).position(|w| w == after) {
                            Some(i) => i + after.len(),
                            None => return false,
                        },
                    };
                    let Some(i) = payload[from..]
                        .windows(window.len())
                        .position(|w| w == window)
                    else {
                        return false;
                    };
                    payload[from + i + at] = 99;
                    true
                });
                let corrupt = dir.path().join(format!("u5c-{backend:?}-{name}.tape"));
                std::fs::write(&corrupt, wrong).unwrap();
                let (code, out, err) = u4_replay(&program, &corrupt, None);
                assert_eq!(
                    (code, out.as_str()),
                    (Some(1), ""),
                    "{backend:?} {name}: {err}"
                );
                let lines: Vec<_> = err.lines().collect();
                assert!(
                    matches!(&lines[..], [l] if l.starts_with(expected)),
                    "{backend:?} {name}: {err} {frames:#?}"
                );
            };
        let mut snapshot = vec![1, 0, 1, 0, 0, 0, 0, 3, 2, 0, 0, 0, 0, 0, 0, 0];
        snapshot.extend([0; 8]);
        snapshot.push(8);
        one_line(
            "layout",
            1,
            &[],
            &snapshot,
            24,
            &format!(
                "replay: Diverged(Outcome) at {} in root.0 ",
                frame_position(&frames[1].1, 5)
            ),
        );
        let send = [165, 1, 10, 8, 7];
        one_line(
            "close",
            1,
            &send,
            &[3, 2, 0, 0, 0],
            1,
            &format!(
                "replay: Diverged(Object) at {} in root.0 ",
                frame_position(&frames[1].1, 3)
            ),
        );
        let five = [0, 3, 0, 0, 0, 0, 0, 8, 5, 0, 0, 0, 0, 0, 0, 0];
        one_line(
            "take",
            0,
            &five,
            &[1, 3],
            1,
            &format!(
                "replay: Diverged(Take) at {} in root ",
                frame_position(&frames[0].1, 12)
            ),
        );

        let other = build(
            &U5_CLIENTS.replace("status: 3", "status: 4"),
            "u5c-other",
            backend,
        );
        let argv = [
            "--hirsel-replay-recording",
            "diagnose",
            path.to_str().unwrap(),
        ];
        let (code, out, err) = tape_run(&other, &argv, None);
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                Some(2),
                "",
                "replay: build differs\nreplay: revision differs\n\
                 replay: refused: a client arriving in a replay of another revision\n"
            ),
            "{backend:?} across"
        );
    }
}

/// A peer's `try_send` accepted into the room just before the owner drops
/// the inbox: the item reaches the owner after the seal, and the seal answer
/// waits for it. A replay admits that item at its recorded `TAKE`.
const SEALED_AFTER_ACCEPT: &str = r#"
fn pinger(take c: Client[u64]) -> u64 waits {
    let mut n = 0u64
    while n < 64 {
        let _ = conn.try_send(c, n)
        n = n + 1
    }
    n
}

pub fn main(tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let (c, inbox): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(16, bytes 0))
    let _ = conn.try_send(c, 1)
    let _ = conn.try_send(c, 2)
    let h = result.unwrap(task.spawn_unit(tasks, bytes 65536, take c, pinger))
    drop(take inbox)
    if result.unwrap(task.join(take h)) != 64 { return Error(Exit(status: 3)) }
    result.unwrap(stdout.write(out, "sealed"))
    Ok(())
}
"#;

#[test]
#[ignore = "explicit native integration target"]
fn replay_admits_items_accepted_before_the_seal_and_taken_after_it() {
    hirsel_test_platform::openat2_required::require();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut request = source_request(SEALED_AFTER_ACCEPT, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let mut options = native_options(backend, dir.path());
        options.runtime = env_record_runtime();
        options.recording = true;
        options.workers = Some(1);
        options.grant_mask = ["Tasks", "Stdout"]
            .iter()
            .fold(0, |m, g| m | 1 << grant_kind(g).unwrap());
        options.output = dir.path().join(format!("sealed-{backend:?}"));
        let program = product.build(&entry, &options).unwrap().executable;
        let path = dir.path().join(format!("sealed-{backend:?}.tape"));
        let (code, out, err) = tape_run(&program, &[], Some(&path));
        assert_eq!(
            (code, out.as_str()),
            (Some(0), "sealed"),
            "{backend:?}: {err}"
        );
        let frames = unit_streams(&path, &format!("{backend:?}"), &["root", "root.0"]);
        for unit in [None, Some("root")] {
            let (code, out, err) = u4_replay(&program, &path, unit);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (Some(0), "", ""),
                "{backend:?} {unit:?}: {frames:#?}"
            );
        }
    }
}

/// Deterministic item arrival before `drop(take inbox)` so the tamper law can
/// move that item's `TAKE` past the root's `SealAnswer` `TAKE`.
const ITEM_BEFORE_SEAL: &str = r#"
fn sender(take c: Client[u64]) -> u64 waits {
    result.unwrap(conn.send(c, 42))
    drop(take c)
    1
}

pub fn main(tasks: Tasks, out: Stdout) -> Result[(), Exit] waits {
    let (c, inbox): (Client[u64], Inbox[u64]) = result.unwrap(conn.new(4, bytes 0))
    let h = result.unwrap(task.spawn_unit(tasks, bytes 65536, take c, sender))
    if result.unwrap(task.join(take h)) != 1 { return Error(Exit(status: 3)) }
    drop(take inbox)
    result.unwrap(stdout.write(out, "tamper"))
    Ok(())
}
"#;

#[test]
#[ignore = "explicit native integration target"]
fn replay_refuses_item_take_moved_past_seal_answer() {
    use hirsel_tape_format::{Arrival, Encoder, Frame};
    hirsel_test_platform::openat2_required::require();
    let root_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = tempfile::tempdir().unwrap();
    let mut request = source_request(ITEM_BEFORE_SEAL, dir.path());
    request.inputs.packages[1] =
        PackageManifest::directory(&root_dir.join("core/core"), package("core"), true).unwrap();
    let product = Driver::new(hirsel_compiler_id::IDENTITY)
        .check(request, &mut Meter::new(false))
        .unwrap();
    assert!(product.accepted(), "{:?}", product.diagnostics);
    let entry = DefPath::from_full("app@1/main/main").unwrap();
    for backend in [Backend::Cranelift, Backend::Llvm] {
        let mut options = native_options(backend, dir.path());
        options.runtime = env_record_runtime();
        options.recording = true;
        options.workers = Some(1);
        options.grant_mask = ["Tasks", "Stdout"]
            .iter()
            .fold(0, |m, g| m | 1 << grant_kind(g).unwrap());
        options.cas = dir.path().join(format!("seal-tamper-store-{backend:?}"));
        options.output = dir.path().join(format!("seal-tamper-{backend:?}"));
        let program = product.build(&entry, &options).unwrap().executable;
        let path = dir.path().join(format!("seal-tamper-{backend:?}.tape"));
        let (code, out, err) = tape_run(&program, &[], Some(&path));
        assert_eq!(
            (code, out.as_str()),
            (Some(0), "tamper"),
            "{backend:?}: {err}"
        );
        let (code, out, err) = u4_replay(&program, &path, Some("root"));
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""));

        let streams = unit_streams(&path, &format!("{backend:?}"), &["root", "root.0"]);
        let mut root = streams[0].1.clone();
        let item_idx = root
            .iter()
            .position(|f| {
                matches!(
                    f,
                    Frame::Take { body, .. } if matches!(body.arrival(), Arrival::Item(..))
                )
            })
            .unwrap_or_else(|| panic!("{backend:?}: no item TAKE in root: {root:#?}"));
        let seal_idx = root
            .iter()
            .position(|f| {
                matches!(
                    f,
                    Frame::Take { body, .. } if matches!(body.arrival(), Arrival::SealAnswer(..))
                )
            })
            .unwrap_or_else(|| panic!("{backend:?}: no seal-answer TAKE in root: {root:#?}"));
        assert!(
            item_idx < seal_idx,
            "{backend:?}: expected item TAKE before seal answer: {root:#?}"
        );

        let Frame::Take {
            point: seal_point,
            count: seal_count,
            ..
        } = root[seal_idx]
        else {
            unreachable!()
        };
        let mut moved = root.remove(item_idx);
        let Frame::Take {
            gap: moved_gap,
            point: moved_point,
            count: moved_count,
            ..
        } = &mut moved
        else {
            unreachable!()
        };
        let dropped_gap = std::mem::take(moved_gap);
        *moved_point = seal_point;
        *moved_count = seal_count;
        let mut folded = false;
        for frame in &mut root[item_idx..] {
            let g = match frame {
                Frame::Wait { gap, .. }
                | Frame::Done { gap, .. }
                | Frame::Wake { gap, .. }
                | Frame::Turn { gap, .. }
                | Frame::Cancel { gap, .. }
                | Frame::Retired { gap, .. }
                | Frame::Observe { gap, .. }
                | Frame::Choose { gap, .. }
                | Frame::Grant { gap, .. }
                | Frame::Take { gap, .. }
                | Frame::End { gap, .. }
                | Frame::HelperEnd { gap, .. } => gap,
                Frame::Issue { .. } | Frame::Op { .. } | Frame::Repeat { .. } => continue,
            };
            *g += dropped_gap;
            folded = true;
            break;
        }
        assert!(folded, "{backend:?}: no gap-bearing frame after moved item");
        // `item_idx < seal_idx`, so the seal-answer TAKE is now at `seal_idx - 1`;
        // inserting at `seal_idx` places the item TAKE directly after it.
        root.insert(seal_idx, moved);

        let mut encoder = Encoder::default();
        let mut payload = Vec::new();
        for frame in &root {
            let (head, data) = encoder.frame(frame).unwrap();
            assert!(data.is_empty(), "{backend:?}: unexpected continuation");
            payload.extend_from_slice(&head);
        }
        let tape = std::fs::read(&path).unwrap();
        let tape_id = hirsel_tape_format::Index::open(|at: u64, b: &mut [u8]| {
            std::os::unix::fs::FileExt::read_at(&std::fs::File::open(&path).unwrap(), b, at)
        })
        .unwrap()
        .1
        .tape_id;
        let mut rebuilt = Vec::new();
        for block in u4_blocks(&tape) {
            let seq = u64::from_le_bytes(block[8..16].try_into().unwrap());
            if u4_stream(block) == 0 && seq != 0 {
                continue;
            }
            rebuilt.extend_from_slice(block);
        }
        rebuilt.extend_from_slice(&hirsel_tape_format::block(
            &tape_id,
            hirsel_tape_format::END,
            1,
            &payload,
        ));
        let corrupt = dir
            .path()
            .join(format!("seal-tamper-{backend:?}-moved.tape"));
        std::fs::write(&corrupt, rebuilt).unwrap();
        let (code, out, err) = u4_replay(&program, &corrupt, Some("root"));
        assert_eq!(
            (code, out.as_str(), err.as_str()),
            (
                Some(2),
                "",
                "replay: refused: an item its connection cannot admit\n"
            ),
            "{backend:?}: {root:#?}"
        );
    }
}
