use super::*;

#[test]
fn cleared_scalar_carriers_do_not_drop_saved_storage_but_keep_finalizers() {
    let module = text::parse(include_str!(
        "../../../tests/core_runtime/cleared-carrier.core"
    ))
    .unwrap();
    wf::module(&module).unwrap();
    assert_eq!(
        eval::run(&module, FuncId(2), &[], 8).admissions,
        1,
        "dropping a capacity-0 carrier still runs its finalizer, which allocates once"
    );
    let mut cases = Vec::new();
    for value in [0, 7, 255] {
        for limit in [0, 8] {
            cases.push(Case {
                function: FuncId(1),
                args: vec![value],
                limit,
                injection: None,
            });
        }
    }
    cases.push(Case {
        function: FuncId(1),
        args: vec![7],
        limit: 8,
        injection: Some((1, false)),
    });
    cases.push(Case {
        function: FuncId(2),
        args: vec![],
        limit: 8,
        injection: None,
    });
    for optimization in [Optimization::None, Optimization::Speed] {
        let got = execute_optimized(&module, &cases, "", "", optimization);
        for (case, actual) in cases.iter().zip(got) {
            let expected = eval::run_injected(
                &module,
                case.function,
                &case.args,
                case.limit,
                case.injection,
            );
            assert_eq!(actual.outcome, expected.outcome);
            assert_eq!(actual.used, expected.used);
            assert_eq!(actual.admissions, expected.admissions);
        }
    }
}
