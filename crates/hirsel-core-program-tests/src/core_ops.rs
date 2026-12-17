use crate::cases::inputs_with_core;
use hirsel_core_eval as eval;
use hirsel_core_front::*;
use hirsel_core_resolve::NameIndex;
use std::path::Path;
fn canonical(source: &str) -> (NameIndex, Vec<ModuleInput>) {
    inputs_with_core(source, &crate::repo().join("core/core"))
}

const ISOLATE_CELL_BYTES: u64 = 32;

fn capacity_refusal(body: &str, requested: u64, available: u64) -> String {
    format!(
        r#"fn f() -> bool {{
    let attempt = isolate(fn() -> u64 {{ {body}; 0u64 }})
    match take attempt {{
        Ok(Error(take causes)) => {{
            for cause in causes {{
                return match cause.kind {{
                    Capacity(c) => c.requested == {requested}u64 && c.available == {available}u64,
                    _ => false
                }}
            }}
            false
        }},
        _ => false
    }}
}}"#
    )
}

#[test]
fn channel_rows_preserve_values_charges_and_closed_errors() {
    let prefix = "fn close(take rx: Receiver[u64]) {}\nfn close_tx(take tx: Sender[u64]) {}\n";
    let cases = [
        (
            "fn f() -> u64 waits { let (tx,rx): (Sender[u64], Receiver[u64]) = channel.new(2); let tx2 = channel.sender(tx); result.unwrap(channel.send(tx,7u64)); result.unwrap(channel.send(tx2,11u64)); let a = result.unwrap(channel.receive(rx)); let b = result.unwrap(channel.receive(rx)); close_tx(take tx); close_tx(take tx2); match channel.receive(rx) { Ok(_) => 0u64, Error(Closed(())) => a*100u64+b } }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![711]),
            0,
        ),
        (
            "fn f() -> u64 { let (tx,rx): (Sender[u64], Receiver[u64]) = channel.new(1); result.unwrap(channel.try_send(tx,7u64)); let a = match channel.try_send(tx,11u64) { Ok(()) => 0u64, Error(Full(x)) => x, Error(Closed(_)) => 1u64 }; close(take rx); let b = match channel.try_send(tx,13u64) { Ok(()) => 0u64, Error(Full(_)) => 1u64, Error(Closed(x)) => x }; a*100u64+b }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![1113]),
            0,
        ),
        (
            "type Note: send { back: Sender[Note] }\nfn close_note(take rx: Receiver[Note]) {}\nfn close_back(take tx: Sender[Note]) {}\nfn f() -> u64 { let (tx,rx): (Sender[Note], Receiver[Note]) = channel.new(1); let back = channel.sender(tx); result.unwrap(channel.try_send(tx, Note(back: take back))); close_back(take tx); close_note(take rx); 1u64 }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![1]),
            0,
        ),
        (
            "fn f() -> u64 waits { let (tx,rx): (Sender[u64], Receiver[u64]) = channel.new(1); close(take rx); match channel.send(tx,17u64) { Ok(()) => 0u64, Error(Closed(x)) => x } }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![17]),
            0,
        ),
        (
            capacity_refusal("let _: (Sender[u64], Receiver[u64]) = channel.new(2)", 80, 79),
            79 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
        (
            capacity_refusal(
                "let _: (Sender[u64], Receiver[u64]) = channel.new(18446744073709551615u64)",
                u64::MAX,
                1000,
            ),
            1000 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
        (
            "fn f() { let _: (Sender[u64], Receiver[u64]) = channel.new(0) }".to_owned(),
            1000,
            eval::Outcome::Failed(vec!["Bounds".into()]),
            0,
        ),
        (
            "fn f() -> u64 { task.check_cancel(); 42u64 }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![42]),
            0,
        ),
        (
            "fn f[T:send]() { let unsupported = int; let c: (Sender[T],Receiver[T]) = channel.new(1); let _ = take c; task.check_cancel() }".to_owned(),
            1000,
            eval::Outcome::Returned(vec![]),
            0,
        ),
    ];
    for (source, limit, expected, held) in cases {
        let text = format!("{prefix}{source}");
        let (index, modules) = canonical(&text);
        let p = Program::declare(&index, &modules);
        if source.contains("fn f[T") {
            let f = p
                .fns
                .iter()
                .position(|f| f.path.package_is("app", "1") && f.path.0.name == "f")
                .unwrap();
            let check = p.check_lower(f, &mut Emitter::new());
            assert!(check.refusals.is_empty());
            assert!(check.function.is_none());
            assert!(!check.gaps.is_empty());
            continue;
        }
        let (module, functions) =
            crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

        let run = eval::run(&module, functions["f"], &[], limit);
        assert_eq!(run.outcome, expected, "{source}");
        assert_eq!(run.used, held, "{source}: unrefunded channel storage");
    }
}

#[test]
fn spawn_adapts_scalar_place_and_unit_results_and_returns_refused_input() {
    let cases = [
        (
            "fn child(take x: u64) -> u64 { x+1u64 }\nfn f(tasks: Tasks) -> u64 waits { let mut h = task.spawn(tasks, bytes 64, 41u64, child); task.cancel(mut h); result.unwrap(task.join(take h)) }",
            1000,
            eval::Outcome::Returned(vec![42]),
        ),
        (
            "fn child(take x: u64) -> u64 { x }\nfn f(tasks: Tasks) -> u64 { let c = task.try_spawn(tasks, bytes 64, 41u64, child); match take c { Ok(_) => 0u64, Error((e,x)) => e.requested+e.available+x } }",
            359,
            eval::Outcome::Returned(vec![760]),
        ),
        (
            "fn child(take x: ()) {}\nfn f(tasks: Tasks) -> u64 waits { let h = task.spawn(tasks, bytes 0, (), child); result.unwrap(task.join(take h)); 7u64 }",
            1000,
            eval::Outcome::Returned(vec![7]),
        ),
        (
            "type Pair: send { a: u64, b: u64 }\nfn child(take x: Pair) -> Pair { Pair(a:x.b,b:x.a) }\nfn f(tasks: Tasks) -> u64 waits { let h = task.spawn(tasks, bytes 64, Pair(a:7u64,b:11u64), child); let p = result.unwrap(task.join(take h)); p.a*100u64+p.b }",
            1000,
            eval::Outcome::Returned(vec![1107]),
        ),
        (
            "fn child(take x: u64) -> u64 { x+1u64 }\nfn f(tasks: Tasks) -> u64 waits { let h = task.spawn(tasks, bytes 64, 18446744073709551615u64, child); match task.join(take h) { Ok(_) => 0u64, Error(Failed(take causes)) => { let _ = take causes; 9u64 }, Error(Cancelled(_)) => 1u64 } }",
            1000,
            eval::Outcome::Returned(vec![9]),
        ),
    ];
    for (source, limit, expected) in cases {
        let (index, modules) = canonical(source);
        let _p = Program::declare(&index, &modules);
        let (module, functions) =
            crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

        let run = eval::run(&module, functions["f"], &[1], limit);
        assert_eq!(run.outcome, expected, "{source}");
        assert_eq!(run.used, 0, "{source}: unrefunded task or cause storage");
    }
}

pub(crate) fn arc_share_refund_fold_source(share: bool) -> String {
    let polls = "task.check_cancel(); ".repeat(64);
    let share = if share {
        "let other = arc.share(a); "
    } else {
        ""
    };
    format!(
        "fn child(take x: u64) -> u64 {{ x }}\nfn room() -> u64 {{ let mut xs: List[u64] = list.new(); match list.try_reserve(mut xs, 18446744073709551615u64) {{ Ok(_) => 0u64, Error(e) => e.available }} }}\nfn folded(tasks: Tasks) -> u64 waits {{ let a = arc.new(7u64); let h = task.spawn(tasks, bytes 64, 41u64, child); {polls}{share}let first = room(); let second = room(); let _ = result.unwrap(task.join(take h)); second - first }}\n"
    )
}

#[test]
fn arc_share_folds_a_pending_refund_like_any_owner_event() {
    for (share, expected) in [(true, 0), (false, 64)] {
        let source = arc_share_refund_fold_source(share);
        let (index, modules) = canonical(&source);
        let _p = Program::declare(&index, &modules);
        let (module, functions) =
            crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));
        let run = eval::run(&module, functions["folded"], &[1], 100_000);
        assert_eq!(
            run.outcome,
            eval::Outcome::Returned(vec![expected]),
            "share {share}"
        );
    }
}

#[test]
fn counted_and_box_kernels_preserve_payloads_handback_and_exact_refunds() {
    let mut cases = vec![
        (
            "fn f() -> u64 { box.unbox(box.new(7u64)) }".to_owned(),
            8,
            eval::Outcome::Returned(vec![7]),
            0,
        ),
        (
            "fn f() -> u64 { box.unbox(box.new(())); 7u64 }".to_owned(),
            0,
            eval::Outcome::Returned(vec![7]),
            0,
        ),
        (
            capacity_refusal("let _ = box.new(7u64)", 8, 7),
            7 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
        (
            capacity_refusal("let _ = bound bytes 0 { box.new(7u64) }", 8, 0),
            1000,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
        (
            format!(
                "resource type R:send {{ a:u64,b:u64 }}\n{}",
                capacity_refusal("let _: (Sender[R],Receiver[R]) = channel.new(1)", 72, 71)
            ),
            71 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
        (
            format!(
                "resource type R:send {{ a:u64,b:u64 }}\n{}",
                capacity_refusal(
                    "let r = result.unwrap(R(a:7u64,b:11u64)); let _ = box.new(take r)",
                    8,
                    7
                )
            ),
            55 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ),
    ];
    for (module, ty) in [("rc", "Rc"), ("arc", "Arc")] {
        cases.push((format!("fn end(take h:{ty}[u64]) {{}}\nfn f() -> u64 {{ let h = {module}.new(7u64); let other = {module}.share(h); let last = match {module}.try_unwrap(take h) {{ Ok(_) => return 0u64, Error(take back) => back }}; end(take other); result.unwrap({module}.try_unwrap(take last)) }}"),16,eval::Outcome::Returned(vec![7]), 0));
        let refusal = capacity_refusal(
            &format!(
                "let b = box.new(41u64); let data = Data(a:7u8,b:take b); let _ = {module}.new(take data)"
            ),
            24,
            23,
        );
        cases.push((
            format!("type Data:shareable+send {{ a:u8,b:Box[u64] }}\n{refusal}"),
            31 + ISOLATE_CELL_BYTES,
            eval::Outcome::Returned(vec![1]),
            ISOLATE_CELL_BYTES,
        ));
    }
    for (source, limit, expected, held) in cases {
        let (index, modules) = canonical(&source);
        let p = Program::declare(&index, &modules);
        assert!(p.refusals.is_empty(), "{source}: {:?}", p.refusals);
        let (module, functions) =
            crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));
        let run = eval::run(&module, functions["f"], &[], limit);
        assert_eq!(run.outcome, expected, "{source}");
        assert_eq!(run.used, held, "{source}: leaked payload, holder or node");
    }
}

#[test]
fn args_rows_return_count_and_run_owned_optional_views() {
    let source = "fn count(a:Args) -> u64 { args.len(a) }\nfn first(a:Args) -> bool { match args.get(a,0) { None => false, Some(s) => s==\"alpha\" } }\nfn second(a:Args) -> bool { match args.get(a,1) { None => false, Some(s) => s==\"\" } }\nfn missing(a:Args) -> bool { match args.get(a,2) { None => true, Some(_) => false } }";
    let (index, modules) = canonical(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    for (argv, results) in [(vec![], [0, 0, 0, 1]), (vec!["alpha", ""], [2, 1, 1, 1])] {
        for (name, expected) in ["count", "first", "second", "missing"]
            .into_iter()
            .zip(results)
        {
            let result = eval::run_args(&module, functions[name], &[0], 0, &argv);
            assert_eq!(
                result.outcome,
                eval::Outcome::Returned(vec![expected]),
                "{name} {argv:?}"
            );
            assert_eq!(result.used, 0, "argument views admit no storage");
        }
    }
}

#[test]
fn stream_rows_write_literal_and_argument_views_without_admission() {
    let source = "fn f(a:Args,out:Stdout,err:Stderr) -> u64 waits { result.unwrap(stdout.write(out,\"out\")); let s = option.unwrap(args.get(a,0)); result.unwrap(stdout.write(out,s)); result.unwrap(stderr.write(err,\"err\")); 7u64 }";
    let (index, modules) = canonical(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run_args(&module, functions["f"], &[0, 0, 0], 0, &["alpha"]);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![7]));
    assert_eq!(run.stdout, b"outalpha");
    assert_eq!(run.stderr, b"err");
    assert_eq!(run.used, 0);
}

#[test]
fn host_rows_preserve_handles_result_tags_and_mutated_carriers() {
    let source = r#"fn f(d:Dir,c:Clock) -> u64 waits {
        match host.open(d,"missing",Read) { Error(NotFound) => {}, _ => return 1u64 }
        let mut file = result.unwrap(host.open(d,"file",CreateNew));
        match host.open(d,"file",CreateNew) { Error(Exists) => {}, _ => return 2u64 }
        result.unwrap(host.write(mut file,string.as_bytes("data")));
        if result.unwrap(host.try_lock(mut file)) == false { return 3u64 }
        let mut other = result.unwrap(host.open(d,"file",Append));
        if result.unwrap(host.try_lock(mut other)) { return 4u64 }
        result.unwrap(host.close(take other));
        result.unwrap(host.unlock(mut file));
        result.unwrap(host.close(take file));
        let mut reader = result.unwrap(host.open(d,"file",Read));
        let mut b:Bytes = list.with_capacity(4);
        if result.unwrap(host.read(mut reader,mut b)) != 4u64 || list.len(b)!=4u64 { return 5u64 }
        if b[0]!=b'd' || b[3]!=b'a' { return 6u64 }
        match host.read(mut reader,mut b) { Error(Other(22)) => {}, _ => return 7u64 }
        match host.read_at(mut reader,0,mut b) { Error(Other(22)) => {}, _ => return 7u64 }
        list.clear(mut b);
        if result.unwrap(host.read(mut reader,mut b)) != 0u64 { return 7u64 }
        result.unwrap(host.close(take reader));
        result.unwrap(host.remove(d,"file"));
        result.unwrap(host.mkdir(d,"dir"));
        result.unwrap(host.remove_tree(d,"dir"));
        let a = host.mono_ns(c); let _ = host.wall_ms(c);
        if host.mono_ns(c)<a { return 8u64 }
        42u64
    }"#;
    let (index, modules) = canonical(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[0, 0], 8);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![42]));
    assert_eq!(
        run.used, 0,
        "file handles admit nothing; the literal's storage and the four-byte buffer are refunded"
    );
}

#[test]
fn udp_bind_group_lowers_its_socket_list_and_constant_options_well_formed() {
    let source = r#"fn opts() -> UdpOptions noalloc {
        UdpOptions(slots: 32, slot_bytes: 1536, recv_bytes: 0, send_bytes: 0, busy_poll_us: 0, stamps: None)
    }
fn f(n: Net) -> u64 waits {
        let mut members: List[UdpSocket] = list.new();
        let at = Addr(ip: V4(127u8, 0u8, 0u8, 1u8), port: 4433u16);
        let _ = host.udp_bind_group(n, at, opts(), 2u16, Quic, mut members);
        list.len(members)
    }"#;
    let (index, modules) = canonical(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let (module, _) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));
    hirsel_core_ir::wf::module(&module).unwrap();
}

#[test]
fn exec_narrow_lowers_a_form_token_list_well_formed() {
    let source = r#"fn f(e: Exec) -> bool {
        let mut word: Bytes = list.new();
        list.push(mut word, 115u8);
        let mut form: List[ArgToken] = list.new();
        list.push(mut form, Lit(take word));
        list.push(mut form, Any);
        list.push(mut form, Rest);
        result.is_ok(exec.narrow(e, Form(program: "git", form: take form)))
    }"#;
    let (index, modules) = canonical(source);
    let p = Program::declare(&index, &modules);
    assert!(p.refusals.is_empty(), "{:?}", p.refusals);
    let (module, _) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));
    hirsel_core_ir::wf::module(&module).unwrap();
}

#[test]
fn string_views_empty_carriers_and_unique_ids_admit_nothing() {
    let source = r#"fn f() -> u64 {
        let s = string.new()
        if string.byte_len(s)!=0u64 { return 1u64 }
        let b = string.as_bytes("abc")
        if list.len(b)!=3u64 || b[1]!=b'b' { return 2u64 }
        let a = unique.new()
        let other = unique.new()
        if a==other { return 3u64 }
        7u64
    }"#;
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[], 0);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![7]));
    assert_eq!(run.used, 0);
}

#[test]
fn generic_box_resource_moves_use_held_width_and_refund_both_nodes() {
    let source = r#"resource type R:send {a:u64,b:u64}
fn boxed[T](take x:T)->Box[T] {box.new(take x)}
fn unboxed[T](take x:Box[T])->T {box.unbox(take x)}
fn f()->u64 {
    let r=result.unwrap(R(a:7u64,b:11u64))
    let boxed_r=boxed(take r)
    let back=unboxed(take boxed_r)
    back.a+back.b
}"#;
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[], 56);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![18]));
    assert_eq!(run.used, 0);
}

#[test]
fn generic_closure_environment_charges_and_refunds_the_closed_capture() {
    let source = r#"fn keep[T: plain + inert](x: T) -> own fn() -> T {
    fn() -> T { x }
}
fn f() -> u64 {
    let cb = keep((7u64, 11u64))
    let (a, b) = cb()
    a + b
}"#;
    let (module, functions) = crate::SourceProgram::lower(source, None);

    let run = eval::run(&module, functions["f"], &[], 32);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![18]));
    assert_eq!(run.peak_reserved, 16);
    assert_eq!(run.used, 0);
}

#[test]
fn host_rename_and_sleep_rows_are_replayable_in_evaluator() {
    let source = r#"fn f(d:Dir,c:Clock)->u64 waits {
        let mut file = result.unwrap(host.open(d, "old", Write))
        result.unwrap(host.write(mut file, string.as_bytes("ok")))
        result.unwrap(host.close(take file))
        result.unwrap(host.rename(d, "old", "new"))
        let mut read = result.unwrap(host.open(d, "new", Read))
        let mut b:Bytes = list.with_capacity(2)
        if result.unwrap(host.read(mut read, mut b)) != 2u64 { return 1u64 }
        result.unwrap(host.close(take read))
        let now = host.mono_ns(c)
        host.sleep_until(c, now)
        result.unwrap(host.remove(d, "new"))
        7u64
    }"#;
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[1, 1], 256);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![7]));
    assert_eq!(run.used, 0);
}

#[test]
fn host_rename_dir_invariants_in_evaluator() {
    directory_views();
    let source = r#"fn io(r: Result[(), IoError]) -> u64 {
        match r {
            Ok(()) => 0u64,
            Error(NotFound) => 1u64,
            Error(Denied) => 2u64,
            Error(Exists) => 3u64,
            Error(Closed) => 4u64,
            Error(Other(_)) => 5u64,
            Error(NoSpace) => 6u64,
        }
    }
    fn f(d: Dir) -> u64 waits {
        result.unwrap(host.mkdir(d, "src"))
        result.unwrap(host.mkdir(d, "src/nested"))
        let mut wf = result.unwrap(host.open(d, "src/nested/k", CreateNew))
        result.unwrap(host.write(mut wf, string.as_bytes("ok")))
        result.unwrap(host.close(take wf))
        result.unwrap(host.mkdir(d, "occupied"))
        result.unwrap(host.mkdir(d, "sub"))
        let mut ef = result.unwrap(host.open(d, "file", CreateNew))
        result.unwrap(host.close(take ef))
        if io(host.rename_dir(d, "src", "occupied")) != 3u64 { return 1u64 }
        if io(host.rename_dir(d, "src", "file")) != 3u64 { return 2u64 }
        if io(host.rename_dir(d, "src", "src")) != 3u64 { return 3u64 }
        if io(host.rename_dir(d, "file", "dst")) != 2u64 { return 4u64 }
        if io(host.rename_dir(d, "src", "src/child")) != 2u64 { return 5u64 }
        if io(host.rename_dir(d, "src", "src/nested/deep")) != 2u64 { return 6u64 }
        if io(host.rename_dir(d, ".", "dst")) != 2u64 { return 7u64 }
        if io(host.rename_dir(d, "src", "..")) != 2u64 { return 8u64 }
        if io(host.rename_dir(d, "src", "../escape")) != 2u64 { return 9u64 }
        if io(host.rename_dir(d, "missing", "dst")) != 1u64 { return 10u64 }
        let ro = host.read_only(d)
        if io(host.rename_dir(ro, "src", "dst")) != 2u64 { return 11u64 }
        result.unwrap(host.rename_dir(d, "src", "src_next"))
        result.unwrap(host.rename_dir(d, "src_next", "sub/pub"))
        match host.stat(d, "src") {
            Error(NotFound) => (),
            _ => return 12u64,
        }
        let mut rf = result.unwrap(host.open(d, "sub/pub/nested/k", Read))
        let mut buf: Bytes = list.with_capacity(4)
        let n = result.unwrap(host.read(mut rf, mut buf))
        result.unwrap(host.close(take rf))
        if n != 2u64 || buf[0] != b'o' || buf[1] != b'k' { return 13u64 }
        0u64
    }"#;
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[1], 512);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![0]));
    assert_eq!(run.used, 0);
}

#[test]
fn child_effects_before_its_sleep_reach_the_parent() {
    let cases = [
        (
            r#"
type In:send { clock: Clock, h: Latest[u64] }
fn number(x: u64) -> u64 { x }
fn child(take s: In) waits {
    let In(clock: clock, h: h) = take s
    latest.publish(h, arc.new(2u64))
    let now = host.mono_ns(clock)
    host.sleep_until(clock, now + 20_000_000u64)
}
fn f(tasks: Tasks, clock: Clock, out: Stdout) -> u64 waits {
    let h = latest.new(arc.new(1u64))
    let t = task.spawn(tasks, bytes 4096, In(clock: clock, h: latest.handle(h)), child)
    let now = host.mono_ns(clock)
    host.sleep_until(clock, now + 60_000_000u64)
    let seen = number(latest.read(h))
    result.unwrap(task.join(take t))
    seen
}
"#,
            2,
        ),
        (
            r#"
type In:send { clock: Clock, tx: Sender[u64] }
fn child(take s: In) waits {
    let In(clock: clock, tx: tx) = take s
    result.unwrap(channel.send(tx, 7u64))
    let now = host.mono_ns(clock)
    host.sleep_until(clock, now + 20_000_000u64)
}
fn f(tasks: Tasks, clock: Clock, out: Stdout) -> u64 waits {
    let (tx, rx): (Sender[u64], Receiver[u64]) = channel.new(1)
    let h = task.spawn(tasks, bytes 4096, In(clock: clock, tx: take tx), child)
    let v = result.unwrap(channel.receive(rx))
    result.unwrap(task.join(take h))
    v
}
"#,
            7,
        ),
    ];
    for (source, expected) in cases {
        let run = run_tasks(source, "f");
        assert_eq!(
            run.outcome,
            eval::Outcome::Returned(vec![expected]),
            "{source}"
        );
    }
}

#[test]
fn runtime_task_rows_run_on_the_evaluator() {
    for (name, stdout) in [
        ("sleep-peer", b"PS".as_slice()),
        ("sleep-cancel", b"C"),
        ("parent-failure", b"F"),
    ] {
        let source = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("../../core/front/runtime/{name}.hirsel")),
        )
        .unwrap();
        let source = source
            + "\nfn ok(tasks: Tasks, clock: Clock, out: Stdout) -> u64 waits { match main(tasks, clock, out) { Ok(()) => 1u64, Error(_) => 0u64 } }\n";
        let run = run_tasks(&source, "ok");
        assert_eq!(run.outcome, eval::Outcome::Returned(vec![1]), "{name}");
        assert_eq!(run.stdout, stdout, "{name}");
    }
}

fn run_tasks(source: &str, entry: &str) -> eval::Report {
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    eval::run(&module, functions[entry], &[1, 1, 1], 1 << 20)
}

#[test]
fn log_boxed_list_append_and_finish_in_evaluator() {
    let source = r#"fn f() -> u64 {
        let l:Log[u64] = log.new()
        log.append(l, 7u64)
        let xs = log.finish(take l)
        list.len(xs)
    }"#;
    let (index, modules) = canonical(source);
    let _p = Program::declare(&index, &modules);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));

    let run = eval::run(&module, functions["f"], &[], 64);
    assert_eq!(run.outcome, eval::Outcome::Returned(vec![1]));
    assert_eq!(run.used, 0);
}

#[test]
fn secret_mac_authority_is_an_intersection() {
    let source = include_str!("../../../core/core/tests/secret_hmac.hirsel");
    let (module, functions) = crate::SourceProgram::lower(source, None);
    let authority = eval::run(&module, functions["secret_mac_authority"], &[], 4096);
    assert_eq!(
        authority.outcome,
        eval::Outcome::Returned(vec![0]),
        "MAC authority case"
    );
    let sha1 = eval::run(&module, functions["secret_hmac_sha1_vectors"], &[], 4096);
    assert_eq!(
        sha1.outcome,
        eval::Outcome::Returned(vec![1]),
        "RFC 2202 SHA-1 cases"
    );
}

#[test]
fn net_permits_connect_uses_live_static_rules() {
    let source = r#"
fn permits(n: Net, ip: Ip, port: u16) -> bool noalloc {
    net.permits_connect(n, Addr(ip: ip, port: port))
}

fn query() -> bool {
    let (root, _port) = provide.net(bytes 64)
    let loopback = V4(127, 0, 0, 1)
    let public = V4(8, 8, 8, 8)
    let v6 = V6(0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1111)
    let mut rules: List[Rule] = list.new()
    list.push(mut rules, Rule(dir: Listen, prefix: loopback, bits: 32, ports: (80u16, 80u16), reach: Any))
    list.push(mut rules, Rule(dir: Connect, prefix: V4(0, 0, 0, 0), bits: 0, ports: (80u16, 81u16), reach: Public))
    list.push(mut rules, Rule(dir: Connect, prefix: v6, bits: 128, ports: (443u16, 443u16), reach: Any))
    let narrowed = result.unwrap(net.narrow(root, rules))
    let empty_rules: List[Rule] = list.new()
    let empty = result.unwrap(net.narrow(root, empty_rules))

    assert(permits(root, loopback, 80))
    assert(!permits(narrowed, loopback, 80))
    assert(permits(narrowed, public, 80))
    assert(permits(narrowed, public, 81))
    assert(!permits(narrowed, public, 82))
    assert(permits(narrowed, v6, 443))
    assert(!permits(narrowed, V6(0x2606, 0x4700, 0, 0, 0, 0, 0, 0x1112), 443))
    assert(!permits(root, V6(0, 0, 0, 0, 0, 0xffff, 0x0808, 0x0808), 80))
    assert(!permits(root, V6(0xfe80, 0, 0, 0, 0, 0, 0, 1), 80))
    assert(!permits(root, V4(0, 0, 0, 0), 80))
    assert(!permits(empty, public, 80))

    let counts = net.denials(root)
    counts.not_public == 0 && counts.own_address == 0 && counts.missing_rule == 0
}

fn retired() -> bool {
    let n = result.unwrap(bound bytes 1024 {
        let (root, _port) = provide.net(bytes 64)
        root
    })
    permits(n, V4(127, 0, 0, 1), 80)
}
"#;
    let (module, functions) = crate::SourceProgram::lower(source, None);
    let query = eval::run(&module, functions["query"], &[], 4096);
    assert_eq!(query.outcome, eval::Outcome::Returned(vec![1]));
    let retired = eval::run(&module, functions["retired"], &[], 4096);
    assert_eq!(
        retired.outcome,
        eval::Outcome::Failed(vec!["Bounds".into()])
    );
}

#[test]
fn selected_client_identity_and_profiles_execute_checked_source_in_the_evaluator() {
    let source = include_str!("../../../core/core/tests/tls_profiled.hirsel");
    let (module, functions) = crate::SourceProgram::lower(source, None);
    for case in ["profiled_served", "selected_client_identity_served"] {
        let report = eval::run(&module, functions[case], &[1], 1 << 20);
        assert_eq!(report.outcome, eval::Outcome::Returned(vec![1]), "{case}");
    }
}

#[test]
fn pq_exchange_guest_law() {
    let source = include_str!("../../../core/core/tests/pq_exchange.hirsel");
    let (module, functions) = crate::SourceProgram::lower(source, None);
    for (case, args) in [("pq_exchange_host", &[1][..]), ("pq_exchange_virtual", &[])] {
        let run = eval::run(&module, functions[case], args, 1 << 20);
        assert_eq!(run.outcome, eval::Outcome::Returned(vec![1]), "{case}");
        assert_eq!(run.used, 0);
    }
}

fn directory_views() {
    use hirsel_core_ids::launch::dir_view_slot;
    use std::fmt::Write;
    let names = [
        ("read_link_data", "host.ReadLinkData"),
        ("classify_executable", "host.ClassifyExecutable"),
        ("create_executable", "host.CreateExecutable"),
        ("create_link", "host.CreateLink"),
    ];
    let selected = |mask: u8| {
        names
            .into_iter()
            .enumerate()
            .filter_map(move |(i, n)| (mask & (1 << i) != 0).then_some(n))
    };
    let slot = |mask| {
        dir_view_slot(
            "root",
            false,
            &selected(mask).map(|p| p.0).collect::<Vec<_>>(),
        )
        .unwrap()
    };
    let mut source = String::from(
        r#"
    fn name(b: Bytes) -> host.Component { result.unwrap(host.component(clone(b))) }
    fn probe(d: Dir) -> u64 waits {
        let mut got = 0u64
        let mut out: Bytes = list.with_capacity(8)
        match host.read_link(d, name(b"link"), mut out) {
            Ok(3) => { if out != b"/xy" { return 64u64 }; got += 1 },
            Error(Denied) => (),
            _ => return 65u64
        }
        let mut f = result.unwrap(host.open_regular(d, name(b"program")))
        match host.classify_executable(mut f) {
            Ok(true) => { got += 2 },
            Error(Denied) => (),
            _ => return 66u64
        }
        result.unwrap(host.close(take f))
        match host.create_executable(d, name(b"new")) {
            Ok(take file) => { result.unwrap(host.close(take file)); got += 4 },
            Error(WriteError(written: 0, error: Denied)) => (),
            _ => return 67u64
        }
        match host.create_link(d, name(b"alias"), b"../absent") {
            Ok(()) => { got += 8 },
            Error(Denied) => (),
            _ => return 68u64
        }
        got
    }
    fn check(d: Dir, seed: Dir, ro: bool) -> u64 waits {
        result.unwrap(host.mkdir(seed, "sub"))
        let setup = result.unwrap(host.open_dir(seed, "sub"))
        result.unwrap(host.create_link(setup, name(b"link"), b"/xy"))
        let file = result.unwrap(host.create_executable(setup, name(b"program")))
        result.unwrap(host.close(take file))
        let parent = if ro { host.read_only(d) } else { d }
        let child = result.unwrap(host.open_dir(parent, "sub"))
        result.unwrap(host.rename_dir(seed, "sub", "saved"))
        probe(child)
    }
    fn alias(d: Dir, seed: Dir) -> u64 waits {
        for invalid in [b"", b".", b"..", b"a/b", b"a\x00b"] {
            if let Ok(take attempted) = host.component(clone(invalid)) {
                let _ = host.create_link(seed, attempted, b"x")
                return 19u64
            }
        }
        match host.create_link(d, name(b"link"), b"x") { Error(Denied) => (), _ => return 1u64 }
        match host.create_link(host.read_only(seed), name(b"link"), b"x") { Error(Denied) => (), _ => return 2u64 }
        match host.create_link(seed, name(b"link"), b"") { Error(Denied) => (), _ => return 3u64 }
        match host.create_link(seed, name(b"link"), [1u8, 0u8, 2u8]) { Error(Denied) => (), _ => return 4u64 }
        let mut too_long: Bytes = list.with_capacity(4096)
        list.fill(mut too_long, 4096, 65u8)
        match host.create_link(seed, name(b"link"), too_long) { Error(Denied) => (), _ => return 14u64 }
        let raw: Bytes = [47u8, 255u8, 120u8]
        result.unwrap(host.create_link(seed, name(b"link"), raw))
        let mut short: Bytes = list.with_capacity(3)
        list.push(mut short, 42u8)
        match host.read_link(d, name(b"link"), mut short) { Error(NoSpace) => (), _ => return 5u64 }
        if list.len(short) != 1 || short[0] != 42u8 { return 6u64 }
        let mut exact: Bytes = list.with_capacity(4)
        list.push(mut exact, 42u8)
        if result.unwrap(host.read_link(d, name(b"link"), mut exact)) != 3 { return 7u64 }
        if exact != [42u8, 47u8, 255u8, 120u8] { return 8u64 }
        match host.create_executable(seed, name(b"link")) { Error(WriteError(written: 0, error: Exists)) => (), _ => return 9u64 }
        match host.open_regular(seed, name(b"link")) { Error(Denied) => (), _ => return 10u64 }
        let mut f = result.unwrap(host.open(seed, "ordinary", CreateNew))
        match host.classify_executable(mut f) { Error(Denied) => (), _ => return 11u64 }
        result.unwrap(host.close(take f))
        let mut opened = result.unwrap(host.open_regular(seed, name(b"ordinary")))
        result.unwrap(host.rename(seed, "ordinary", "moved"))
        let mut fresh = result.unwrap(host.create_executable(seed, name(b"ordinary")))
        match host.read(mut fresh, mut short) { Error(Denied) => (), _ => return 15u64 }
        match host.write(mut opened, b"x") { Error(WriteError(written: 0, error: Denied)) => (), _ => return 16u64 }
        let narrowed = result.unwrap(host.restrict(seed, [host.ReadLinkData]))
        match host.restrict(narrowed, [host.CreateExecutable]) { Error(Denied) => (), _ => return 17u64 }
        match host.create_link(narrowed, name(b"also"), b"x") { Error(Denied) => (), _ => return 18u64 }
        result.unwrap(host.close(take fresh))
        if result.unwrap(host.classify_executable(mut opened)) { return 12u64 }
        result.unwrap(host.close(take opened))
        match host.restrict(seed, [host.ReadLinkData, host.ReadLinkData]) { Error(Denied) => (), _ => return 13u64 }
        0u64
    }
    "#,
    );
    for subset in 0..16 {
        let rights = selected(subset).map(|p| p.1).collect::<Vec<_>>().join(", ");
        writeln!(
            source,
            r#"fn subset{subset}(d: Dir, ro: bool) -> u64 waits {{
            let parent = if ro {{ host.read_only(d) }} else {{ d }}
            match host.restrict(parent, [{rights}]) {{
                Error(Denied) => 0u64,
                Ok(child) => {{
                    match host.restrict(child, [{rights}]) {{
                        Ok(_) => 1u64,
                        _ => 2u64
                    }}
                }},
                _ => 3u64
            }}
        }}"#
        )
        .unwrap();
    }
    let (index, modules) = canonical(&source);
    let (module, functions) =
        crate::SourceProgram::from_inputs(&index, &modules, |d| d.package_is("app", "1"));
    let seed = slot(15);
    let run = |entry: &str, roots: &[(u32, &str)], args: &[u64], expected: u64, deliveries: u64| {
        let (report, issued) =
            eval::run_directories(&module, functions[entry], roots, args, 65536).unwrap();
        assert_eq!(
            report.outcome,
            eval::Outcome::Returned(vec![expected]),
            "{entry} {roots:?} {args:?}"
        );
        assert_eq!(issued, deliveries, "{entry} {roots:?} {args:?}");
        assert_eq!(report.used, 0);
    };
    for mask in 0..16 {
        let view = slot(mask);
        for ro in [0, 1] {
            let effective = if ro == 1 { mask & 3 } else { mask };
            run(
                "check",
                &[(1, &view), (1, &seed)],
                &[ro],
                u64::from(effective),
                3 + u64::from(effective.count_ones()),
            );
            for subset in 0..16 {
                run(
                    &format!("subset{subset}"),
                    &[(1, &view)],
                    &[ro],
                    u64::from(subset & !effective == 0),
                    0,
                );
            }
        }
    }
    run("alias", &[(1, &slot(1)), (1, &seed)], &[], 0, 8);

    // Exercise the same std.dir laws as the native backends. In particular,
    // a read-only alias must refuse mkdtemp before inspecting spare capacity,
    // including when the original writable root has both creation rights.
    use crate::{Checked, core_dir, package, repo, std_manifest};
    use hirsel_core_ids::DefPath;
    use hirsel_core_ir::Identity;
    use hirsel_core_resolve::{CorpusManifest, ModuleSource, PackageManifest};
    let mut std = std_manifest();
    let cases = [
        ("dir", "read_only_dir_denies_writes"),
        ("served_dir", "sim_served_dir_every_op"),
    ];
    let roots = cases
        .map(|(file, entry)| {
            std.sources.push(ModuleSource::disk(
                repo().join(format!("core/std/tests/{file}.hirsel")),
                vec!["tests".into(), file.into()],
                false,
            ));
            Identity::plain(DefPath::from_full(&format!("std@1/tests/{file}/{entry}")).unwrap())
        })
        .to_vec();
    let checked = Checked::check(
        CorpusManifest {
            core: package("core"),
            packages: vec![
                PackageManifest::directory(&core_dir(), package("core"), true).unwrap(),
                std,
            ],
        },
        tempfile::tempdir().unwrap(),
        None,
    );
    if let Some(d) = checked.product.diagnostics.first() {
        panic!("{}", checked.product.render_refusal(d).unwrap());
    }
    let (module, functions) = crate::SourceProgram::checked(checked, roots);
    for mask in 0..16 {
        let view = slot(mask);
        let (report, issued) =
            eval::run_directories(&module, functions[cases[0].1], &[(1, &view)], &[], 1 << 20)
                .unwrap();
        assert_eq!(report.outcome, eval::Outcome::Returned(vec![1]), "{mask}");
        assert_eq!(issued, 0, "{mask}");
    }
    // A served root starts empty. Only the regular open reaches the provider.
    let (report, issued) =
        eval::run_directories(&module, functions[cases[1].1], &[], &[1], 1 << 20).unwrap();
    assert_eq!(report.outcome, eval::Outcome::Returned(vec![0]));
    assert_eq!(issued, 1);
}
