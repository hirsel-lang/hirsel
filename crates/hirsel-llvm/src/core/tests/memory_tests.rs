use super::*;

#[test]
fn every_memory_sample_admission_refusal_matches_the_evaluator() {
    let mut executions = 0;
    // Each baseline contributes one run, plus a one-shot and persistent
    // refusal for every attempted admission. The two f5 index probes in
    // variants allocate nothing.
    for (source, runs, attempts) in [
        (
            include_str!("../../../../hirsel-core-ir/samples/admission.core"),
            11,
            27,
        ),
        (
            include_str!("../../../../hirsel-core-ir/samples/cleanup.core"),
            13,
            26,
        ),
        (
            include_str!("../../../../hirsel-core-ir/samples/counted.core"),
            3,
            6,
        ),
        (
            include_str!("../../../../hirsel-core-ir/samples/failure.core"),
            5,
            4,
        ),
        (
            include_str!("../../../../hirsel-core-ir/samples/variants.core"),
            9,
            10,
        ),
    ] {
        let module = text::parse(source).unwrap();
        wf::module(&module).unwrap();
        let mut cases = Vec::new();
        let baseline_cases = sample_cases(&module, source);
        assert_eq!(baseline_cases.len(), runs);
        for case in baseline_cases {
            let baseline = eval::run(&module, case.function, &case.args, case.limit);
            for nth in 1..=baseline.admissions {
                for later in [false, true] {
                    cases.push(Case {
                        function: case.function,
                        args: case.args.clone(),
                        limit: case.limit,
                        injection: Some((nth, later)),
                    });
                }
            }
            cases.push(case);
        }
        assert_eq!(cases.len(), runs + 2 * attempts);
        executions += cases.len();
        agree_cases(&module, &cases, true);
    }
    assert_eq!(executions, 187);
    println!("whole memory sample executions including every admission refusal: {executions}");
}

/// Bug: an engine that hands out a block or an inline-array slot without
/// zeroing it shows a dead value's words where nothing was written, so an
/// unwritten holder word reads as a wild pointer and its cleanup frees it.
#[test]
fn unwritten_holder_words_read_null_after_dirty_memory() {
    let source = include_str!("../../../../hirsel-core-ir/samples/zeroed.core");
    let module = text::parse(source).unwrap();
    wf::module(&module).unwrap();
    agree_cases(&module, &sample_cases(&module, source), true);
}

#[test]
fn shared_inline_variants_do_not_duplicate_counted_cleanup_code() {
    // Each level adds two paths to the same owned child. The cursor and frame
    // record distinguish those paths, but both perform the same leaf release.
    let mut source = String::from("core v1\ntype t0 = own \"Leaf\" { task: task }\n");
    let depth = 9;
    for i in 1..=depth {
        let child = i - 1;
        source.push_str(&format!(
            "type t{i} = own \"Choice{i}\" | L {{ x: t{child} }} | R {{ pad: u64, x: t{child} }}\n"
        ));
    }
    source.push_str(&format!(
        "sig g0 = (ptr p0) -> ()\npointee p0 = node rc t{depth}\ninst n0 = test@1/drop/last [] []\nfn f0 = n0 g0 {{\nb0(v0: ptr p0):\n  release v0 rc t{depth}\n  return\n}}\n"
    ));
    let module = text::parse(&source).unwrap();
    wf::module(&module).unwrap();
    let ir = emit_ir(&module).unwrap();
    let releases = ir
        .lines()
        .filter(|l| l.contains("call") && l.contains("@hirsel_core_task_release("))
        .count();
    assert_eq!(releases, 1, "one body releases the shared task field");
}
