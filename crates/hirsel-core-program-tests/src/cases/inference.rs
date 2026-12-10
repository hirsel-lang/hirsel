use super::{root, run_case};

#[test]
fn expected_call_arguments() {
    let mut failures = vec![];
    for case in [
        "own-19-txrows-result-mapping",
        "inference-cross-argument",
        "inference-cross-argument-refused",
        "inference-cross-argument-codec",
        "call-order",
        "inference-assignment",
    ] {
        let path = root().join(format!("cases/body/{case}.hirsel"));
        failures.extend(
            run_case(&path)
                .into_iter()
                .map(|error| format!("{case}: {error}")),
        );
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn explicit_generic_calls_evaluate_and_refuse() {
    let mut failures = run_case(&root().join("cases/body/explicit-generic-calls.hirsel"));
    failures.extend(run_case(
        &root().join("cases/body/diag-call-type-arguments.hirsel"),
    ));
    assert!(failures.is_empty(), "{failures:?}");
}

#[test]
fn literal_aggregate_call_inference() {
    let failures: Vec<_> = [
        "generic-instances",
        "call-undetermined",
        "inference-callee-path",
        "inference-aggregate-tuple",
        "inference-aggregate-record",
        "inference-aggregate-array",
        "list-literal-refused",
        "clone-scalar",
    ]
    .into_iter()
    .flat_map(|case| {
        run_case(&root().join(format!("cases/body/{case}.hirsel")))
            .into_iter()
            .map(move |failure| format!("{case}: {failure}"))
    })
    .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn option_view_presence() {
    let failures = run_case(&root().join("cases/body/option-view-presence.hirsel"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn match_result_inference_preserves_pattern_loans() {
    let failures = run_case(&root().join("cases/body/match-probe-pattern-loan.hirsel"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn diagnostic_open_let() {
    let failures: Vec<_> = [
        "diag-open-let-store",
        "diag-open-let-direct",
        "diag-open-let-try",
        "diag-open-let-non-result",
        "inference-no-extra-sources",
        "arm-join-refused",
        "call-order",
        "variant-unexpected",
        "numeric-rigid-refused",
        "scoped-element-call",
    ]
    .into_iter()
    .flat_map(|case| {
        run_case(&root().join(format!("cases/body/{case}.hirsel")))
            .into_iter()
            .map(move |failure| format!("{case}: {failure}"))
    })
    .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
