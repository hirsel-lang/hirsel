use super::case_source::{DiagnosticExpectation, expectations};
use super::{ModuleInput, NameIndex, line_col};
use hirsel_core_resolve::{ModuleId, Refusal};

pub(super) fn found(
    refusals: &[Refusal],
    modules: &[ModuleInput],
    index: &NameIndex,
    main: ModuleId,
) -> Vec<Found> {
    refusals
        .iter()
        .map(|r| Found {
            rule: r.rule.clone(),
            at: line_col(modules, &r.primary),
            message: r.message.clone(),
            causes: r
                .causal
                .iter()
                .map(|c| {
                    if c.site.module == main {
                        line_col(modules, &c.site)
                    } else {
                        let m = index.module_path(c.site.module);
                        format!("{}/{}", m.package.name, m.modules.join("/"))
                    }
                })
                .collect(),
            declared: r.declared.clone(),
            required: r.required.clone(),
            shape: hirsel_core_driver::diagnostics::example_shape(r),
        })
        .collect()
}

pub(super) struct Found {
    rule: String,
    /// Primary site as `LINE:COL`.
    at: String,
    message: String,
    /// Each causal site: `LINE:COL` in the case's own file, else the owning module.
    causes: Vec<String>,
    declared: Option<String>,
    required: Option<String>,
    shape: Option<String>,
}

pub(super) struct Compared<'a> {
    pub(super) failures: Vec<String>,
    pub(super) expectations: usize,
    pub(super) rest: Vec<&'a str>,
}

pub(super) fn machine(source: &str, product: &crate::CheckProduct) -> Vec<String> {
    use hirsel_core_driver::diagnostics::DiagnosticKind;
    let mut failures = Vec::new();
    let mut rows = product.machine_diagnostics().unwrap();
    if expectations(source).any(|e| e.starts_with("machine gap ")) {
        rows.extend(product.machine_incomplete().unwrap());
    }
    for e in expectations(source) {
        let mut parts = e.split(" | ");
        let words = parts.next().unwrap().split_whitespace().collect::<Vec<_>>();
        let ["machine", rule, "at", at] = words.as_slice() else {
            panic!("unexpected machine case assertion {e}");
        };
        let text = parts.next().expect("expected primary source text");
        let start = super::expected_site(source, at);
        let hit = rows.iter().position(|row| {
            let Some(site) = &row.primary else {
                return false;
            };
            let label = match row.kind {
                DiagnosticKind::Gap => "gap",
                DiagnosticKind::Refusal => row.rule.as_deref().unwrap(),
                _ => return false,
            };
            if label != *rule
                || !super::matches_site(Some(site), at)
                || site.span.start as usize != start
                || source.get(start..site.span.end as usize) != Some(text)
            {
                return false;
            }
            let json = serde_json::to_value(row).unwrap();
            parts.clone().all(|field| {
                if let Some(key) = field.strip_prefix('!') {
                    json.get(key).is_none()
                } else {
                    let (key, value) = field.split_once('=').expect("expected key=value");
                    json.get(key).and_then(|v| v.as_str()) == Some(value)
                }
            })
        });
        if let Some(i) = hit {
            rows.swap_remove(i);
        } else {
            failures.push(format!("missing {e}"));
        }
    }
    for row in rows {
        failures.push(format!(
            "unexpected {:?} at {:?}: {}",
            row.rule, row.primary, row.message
        ));
    }
    failures
}

pub(super) fn compare<'a>(source: &'a str, found: &[Found]) -> Compared<'a> {
    let mut want_refusals = vec![];
    let mut want_causes = vec![];
    let mut want_compared = vec![];
    let mut failures = vec![];
    let mut rest = vec![];
    let mut count = 0;
    for e in expectations(source) {
        count += 1;
        let words: Vec<&str> = e.split_whitespace().collect();
        match DiagnosticExpectation::parse(e, &words) {
            Some(DiagnosticExpectation::Refuse { rule, at }) => {
                want_refusals.push(format!("{rule} at {at}"));
            }
            Some(DiagnosticExpectation::Cause { rule, at, from }) => {
                want_causes.push(format!("{rule} at {at} from {from}"));
            }
            Some(DiagnosticExpectation::Compared {
                head,
                declared,
                required,
            }) => want_compared.push(format!("{head} | {declared} | {required}")),
            Some(DiagnosticExpectation::Shape { rule, at, shape }) => {
                if !found.iter().any(|row| {
                    row.rule == rule && row.at == at && row.shape.as_deref() == Some(shape)
                }) {
                    failures.push(format!("missing shape {rule} at {at}: {shape}"));
                }
            }
            Some(DiagnosticExpectation::Message { rule, at, text }) => {
                if !found
                    .iter()
                    .any(|r| r.rule == rule && r.at == at && r.message.contains(&text))
                {
                    failures.push(format!("missing message {rule} at {at}: {text}"));
                }
            }
            None => rest.push(e),
        }
    }
    let mut got_refusals: Vec<String> = found
        .iter()
        .map(|r| format!("{} at {}", r.rule, r.at))
        .collect();
    got_refusals.sort();
    want_refusals.sort();
    if got_refusals != want_refusals {
        let detail: Vec<_> = found
            .iter()
            .map(|r| format!("{} at {}: {}", r.rule, r.at, r.message))
            .collect();
        failures.push(format!("refusals: want {want_refusals:?}, got {detail:?}"));
    }
    let mut got_causes: Vec<String> = found
        .iter()
        .filter(|r| !r.causes.is_empty())
        .map(|r| format!("{} at {} from {}", r.rule, r.at, r.causes.join(" ")))
        .collect();
    got_causes.sort();
    want_causes.sort();
    if want_causes != got_causes {
        failures.push(format!("causes: want {want_causes:?}, got {got_causes:?}"));
    }
    let mut got_compared: Vec<String> = found
        .iter()
        .filter(|r| r.declared.is_some() || r.required.is_some())
        .map(|r| {
            format!(
                "{} at {} | {} | {}",
                r.rule,
                r.at,
                r.declared.as_deref().unwrap_or("-"),
                r.required.as_deref().unwrap_or("-")
            )
        })
        .collect();
    got_compared.sort();
    want_compared.sort();
    if want_compared != got_compared {
        failures.push(format!(
            "compared: want {want_compared:?}, got {got_compared:?}"
        ));
    }
    Compared {
        failures,
        expectations: count,
        rest,
    }
}

#[test]
fn derived_assertions_producer_cases() {
    for case in [
        "rules/OWN-4-derived-assertions",
        "rules/OWN-4-derived-assertions-refused",
        "decls/plain-declared",
        "body/inert-bound",
    ] {
        let failures = super::run_case(&super::root().join(format!("cases/{case}.hirsel")));
        assert!(failures.is_empty(), "{case}: {failures:?}");
    }
}

#[test]
fn lexical_value_shadowing_cases() {
    for case in ["lexical-value-shadowing", "lexical-value-shadowing-refused"] {
        let failures = super::run_case(&super::root().join(format!("cases/body/{case}.hirsel")));
        assert!(failures.is_empty(), "{case}: {failures:?}");
    }
}

#[test]
fn let_else_block_initializer_names_the_fix() {
    let source = "// expect: refuse LANG-5 at 6:17
// expect: message LANG-5 at 6:17 | let-else initializer cannot end in an unparenthesized block; wrap the let-else initializer in parentheses
// expect: shape LANG-5 at 6:17 | unparenthesized_subject

fn read() -> u64 {
    let Ok(n) = bound bytes 0 { 1u64 } else { return 0u64 }
    n
}
";
    let path = std::path::Path::new("let-else-block-initializer.hirsel");
    let failures = super::run_source_case(path, source.to_owned());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn shaped_example_refuses_with_its_asserted_detail() {
    let failures = super::run_case(&super::root().join("cases/body/diag-missing-arm.hirsel"));
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn call_comparison_examples_assert_their_shapes() {
    let path = super::root().join("cases/body/diag-machine-comparison.hirsel");
    let source = std::fs::read_to_string(&path).unwrap();
    let shifted = source.replace("at 3:35", "at 3:36");
    let errors = super::run_source_case(&path, shifted);
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("missing machine LANG-11 at 3:36")),
        "{errors:?}"
    );
    for case in [
        "diag-machine-comparison",
        "diag-codec-calls",
        "diag-codec-declarations",
        "diag-event-limits",
        "diag-call-comparison",
        "diag-call-signature",
        "diag-parameter-determined-twice",
        "indirect-refused",
        "arity",
    ] {
        let failures = super::run_case(&super::root().join(format!("cases/body/{case}.hirsel")));
        assert!(failures.is_empty(), "{case}: {failures:?}");
    }
}

#[test]
fn noalloc_growth_and_reach_cases() {
    let mut failures =
        super::run_case(&super::root().join("cases/rules/LANG-8-noalloc-growth.hirsel"));
    failures.extend(super::run_case(
        &super::root().join("cases/rules/LANG-8-noalloc-reach.hirsel"),
    ));
    assert!(failures.is_empty(), "{failures:#?}");
}
