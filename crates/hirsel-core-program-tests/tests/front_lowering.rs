use hirsel_core_program_tests::SourceProgram;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

hirsel_guard::install!();
include!("support/front_cases.rs");

#[test]
fn lazy_failure_expressions() {
    let source = include_str!("../../../core/front/cases/body/lazy-failure-expressions.hirsel");
    let (program, names) = SourceProgram::lower(source, None);
    for (name, arg, value) in [
        ("asserted", 2, 2),
        ("owned_message", 0, 3),
        ("result_value", 0, 501),
        ("result_value", 1, 17),
        ("option_value", 0, 501),
        ("option_value", 1, 19),
        ("option_nullary", 1, 29),
        ("owned_variant", 0, 5),
        ("owned_variant", 1, 23),
    ] {
        let report = hirsel_core_eval::run(&program, names[name], &[arg], 1_000_000);
        assert_eq!(
            report.outcome,
            hirsel_core_eval::Outcome::Returned(vec![value]),
            "{name}({arg})"
        );
        assert_eq!(report.used, 0, "{name}({arg})");
    }
}

#[test]
fn tuple_of_view_call_results_lowers_checked() {
    let (program, names) = SourceProgram::lower(
        r#"
fn part(input: Bytes, lo: u64, hi: u64) -> View[Bytes] in input noalloc {
    list.slice(input, lo, hi)
}

fn headers(input: Bytes, found: bool) -> Option[(View[Bytes], View[Bytes])] in input noalloc {
    if !found {
        return None
    }
    Some((part(input, 0, 1), part(input, 1, 3)))
}

fn observed() -> u64 {
    let input: Bytes = b"abc"
    let (name, value) = option.unwrap(headers(input, true))
    if name[0] == 97u8 && value[0] == 98u8 && value[1] == 99u8 { 1 } else { 0 }
}
"#,
        None,
    );
    let report = hirsel_core_eval::run(&program, names["observed"], &[], 1_000_000);
    assert_eq!(report.outcome, hirsel_core_eval::Outcome::Returned(vec![1]));
}

#[test]
fn scoped_closure_capturing_cell_lowers_checked() {
    let (program, names) = SourceProgram::lower(
        r#"
fn run_callback(f: scoped fn(u64) -> ()) {
    f(10)
    f(32)
}

fn observed() -> u64 {
    let items: core.Cell[List[u64]] = cell.new(list.new())
    let slot: core.Cell[Option[List[u64]]] = cell.new(Some(list.new()))
    run_callback(scoped fn(n: u64) -> () {
        cell.with(items, n, fn(mut xs: List[u64], take x: u64) {
            list.push(mut xs, x)
        })
        match cell.replace(slot, None) {
            Some(take xs) => {
                cell.with(items, list.len(xs), fn(mut all: List[u64], take extra: u64) {
                    list.push(mut all, extra)
                })
            },
            None => (),
        }
    })
    let final_items = cell.into_inner(take items)
    final_items[0] + final_items[1] + final_items[2]
}
"#,
        None,
    );
    let report = hirsel_core_eval::run(&program, names["observed"], &[], 1_000_000);
    assert_eq!(
        report.outcome,
        hirsel_core_eval::Outcome::Returned(vec![42])
    );
    assert_eq!(report.used, 0);
}

#[test]
fn every_front_run_case_lowers_checked() {
    let repo = hirsel_core_program_tests::repo();
    let paths = front_run_paths();
    let next = AtomicUsize::new(0);
    let cases = AtomicUsize::new(0);
    let failures = Mutex::new(Vec::new());
    // Each case re-checks the core packages, so the cases lower on parallel workers.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(path) = paths.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let case = path
                        .strip_prefix(&repo)
                        .unwrap_or(path)
                        .display()
                        .to_string();
                    let source = match std::fs::read_to_string(path) {
                        Ok(source) => source,
                        Err(error) => {
                            failures.lock().unwrap().push(format!("{case}: {error}"));
                            continue;
                        }
                    };
                    if !source
                        .lines()
                        .any(|line| line.trim_start().starts_with("// expect: run "))
                    {
                        continue;
                    }
                    cases.fetch_add(1, Ordering::Relaxed);
                    if let Err(panic) =
                        std::panic::catch_unwind(|| SourceProgram::lower(&source, Some("main")))
                    {
                        let error = panic
                            .downcast_ref::<String>()
                            .map(String::as_str)
                            .or_else(|| panic.downcast_ref::<&str>().copied())
                            .unwrap_or("non-string lowering panic");
                        failures.lock().unwrap().push(format!("{case}: {error}"));
                    }
                }
            });
        }
    });
    let mut failures = failures.into_inner().unwrap();
    failures.sort();
    assert!(
        failures.is_empty(),
        "{} Front run case(s) failed to lower:\n{}",
        failures.len(),
        failures.join("\n")
    );
    assert!(cases.into_inner() > 0, "no Front run cases found");
}

#[test]
fn explicit_region_of_a_finished_value() {
    use hirsel_core_ir::{Held, Kept, KeptFrom, Loan, Param, Pointee, TokenKind, wf};
    let path =
        hirsel_core_program_tests::repo().join("core/front/cases/body/instance-anchored.hirsel");
    let (program, names) =
        SourceProgram::lower(&std::fs::read_to_string(path).unwrap(), Some("main"));
    let mut module = (*program).clone();
    let sig = module.functions[names["make_text"].index()].signature;
    let signature = &mut module.signatures[sig.index()];
    let Param::Borrow {
        pt,
        loan: Loan::View,
    } = signature.params[0]
    else {
        panic!("region parameter: {:?}", signature.params);
    };
    assert_eq!(
        module.pointees[pt.index()],
        Pointee::Token(TokenKind::Region)
    );
    assert!(signature.dest.is_some());
    assert_eq!(
        signature.anchors,
        [Kept {
            fields: vec![],
            into: Held::Result,
            from: KeptFrom::Region(0)
        }]
    );
    signature.anchors[0].from = KeptFrom::Place(0);
    match wf::module_with_budget(
        &module,
        &hirsel_core_ir::decode::DecodeBudget::listed(1 << 20).debit(),
    ) {
        Err(wf::Error::Own(r)) => assert_eq!(r.kind, wf::RefusalKind::AnchorNotAddress),
        other => panic!("place anchor on make_text's region: {other:?}"),
    }
}

#[test]
fn explicit_region_of_a_completed_writer_element() {
    use hirsel_core_ir::{Held, Kept, KeptFrom};
    let (program, names) = SourceProgram::lower(
        r#"
@compact(u16)
type J = Null | Num(u64) | Str(Text) | Arr(IndexedSpan[J])

fn last_j(r: Region, mut w: Writer[IndexedSpan[J], in r]) -> Option[View[J]] in r {
    writer.last_completed(w)
}
"#,
        None,
    );
    let signature = program.functions[names["last_j"].index()].signature;
    assert_eq!(
        program.signatures[signature.index()].anchors,
        [
            Kept {
                fields: vec![],
                into: Held::Result,
                from: KeptFrom::Region(0)
            },
            Kept {
                into: Held::Input(1),
                from: KeptFrom::Region(0),
                fields: vec![],
            }
        ]
    );
    let mut unbound = (*program).clone();
    unbound.signatures[signature.index()]
        .anchors
        .retain(|a| a.into != Held::Input(1));
    let err = hirsel_core_ir::wf::module_with_budget(
        &unbound,
        &hirsel_core_ir::decode::DecodeBudget::listed(1 << 20).debit(),
    )
    .unwrap_err();
    assert!(
        matches!(err, hirsel_core_ir::wf::Error::Own(r) if r.kind == hirsel_core_ir::wf::RefusalKind::BorrowEscape)
    );
}

#[test]
fn implicit_writer_results_keep_their_region_witness() {
    use hirsel_core_ir::{Held, Kept, KeptFrom, Loan, Param, Pointee, TokenKind};
    let path = hirsel_core_program_tests::repo().join("core/front/cases/stream-completed.hirsel");
    let (program, _) = SourceProgram::lower(&std::fs::read_to_string(path).unwrap(), Some("main"));
    for name in ["first_j", "last_j"] {
        let f = program
            .functions
            .iter()
            .find(|f| {
                f.body.is_some() && program.instances[f.instance.index()].definition.0.name == name
            })
            .expect(name);
        let sig = &program.signatures[f.signature.index()];
        assert!(sig.dest.is_some());
        let Some(Param::Borrow {
            pt,
            loan: Loan::View,
        }) = sig.params.get(1)
        else {
            panic!("{name} has no hidden witness: {sig:?}");
        };
        assert_eq!(
            program.pointees[pt.index()],
            Pointee::Token(TokenKind::Region)
        );
        assert_eq!(
            sig.anchors,
            [
                Kept {
                    into: Held::Result,
                    from: KeptFrom::Region(1),
                    fields: vec![]
                },
                Kept {
                    into: Held::Input(0),
                    from: KeptFrom::Region(1),
                    fields: vec![]
                }
            ]
        );
    }
}

#[test]
fn loop_joined_slice_views_and_captured_cells_lower_checked() {
    let source = r#"
fn use_bytes(b: Bytes) -> u64 {
    list.len(b)
}

fn next_bytes(i: u64) -> Bytes {
    if i == 0u64 { b"abcdef" } else { b"xyz" }
}

fn loop_slice_join(flag: bool) -> u64 {
    let mut total = 0u64
    let mut i = 0u64
    while i < 3u64 limit 4 {
        let row = next_bytes(i)
        let piece = if flag && list.len(row) > 2u64 {
            list.slice(row, 1u64, list.len(row) - 1u64)
        } else {
            view row
        }
        total += use_bytes(piece)
        i += 1u64
    }
    total
}

fn apply(body: scoped[view] fn() -> u64) -> u64 {
    body()
}

fn captured_cell_replace() -> u64 {
    let held: Cell[Option[Bytes]] = cell.new(Some(b"hello"))
    apply(scoped fn() -> u64 {
        match cell.replace(held, None) {
            Some(take b) => list.len(b),
            None => 0u64,
        }
    })
}
"#;
    let (program, _) = SourceProgram::lower(source, Some("main"));
    hirsel_core_ir::wf::module(&program)
        .expect("loop-joined slice views and captured cells must verify");
}
