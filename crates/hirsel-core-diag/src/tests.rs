use super::*;
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};
use syn::visit::Visit;
#[path = "../tests/support/production.rs"]
mod production;
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}
#[test]
fn catalogue_is_current_spec_with_no_separate_guidance() {
    assert_eq!(inputs_sha256().len(), 64);
    assert!(!rules().is_empty());
    for actual in rules() {
        assert_eq!(rule(actual.id), Some(actual));
        assert!(!actual.statement.is_empty(), "{}", actual.id);
    }
    assert_eq!(rule("LANG-7").unwrap().title, "Names");
    assert_eq!(rule("LANG-7").unwrap().anchor, "lang-7-names");
    assert_eq!(rule("NOT-A-RULE"), None);
    let json = serde_json::to_value(rule("LANG-7").unwrap()).unwrap();
    assert_eq!(json["spec_file"], "docs/spec/language.md");
    assert!(
        rule_for("LANG-11", Some("call.arity"))
            .unwrap()
            .statement
            .starts_with("A call has exactly one argument")
    );
}

#[test]
fn bogus_catalogue_data_is_refused() {
    let hex = "0".repeat(64);
    let one_rule = "1\n6\nTEST-1\n1\nT\n1\nf\n1\na\n1\ns\n0\n";
    let empty_ex = "0\n0\n";
    let valid = format!(
        "hirsel-diag-v1\ninputs {hex}\n{}\n{one_rule}\n{}\n{empty_ex}\n",
        one_rule.len(),
        empty_ex.len()
    );
    let valid: &'static str = Box::leak(valid.into_boxed_str());
    assert_eq!(parse_catalogue(valid).unwrap().rules.len(), 1);
    for bad in [
        "bogus\n",
        "hirsel-diag-v1\ninputs not-hex\n0\n\n0\n\n",
        &format!("hirsel-diag-v1\ninputs {hex}\n999\nx\n0\n\n"),
        &format!("{valid}extra"),
        &format!("hirsel-diag-v1\ninputs {hex}\n4\n0\n0\n\n4\n0\n0\n\n"),
    ] {
        let leaked: &'static str = Box::leak(bad.to_owned().into_boxed_str());
        assert!(parse_catalogue(leaked).is_err(), "accepted bogus payload");
    }
    let unsorted = "2\n6\nTEST-2\n1\nT\n1\nf\n1\na\n1\ns\n6\nTEST-1\n1\nT\n1\nf\n1\na\n1\ns\n0\n";
    let bad_order = format!(
        "hirsel-diag-v1\ninputs {hex}\n{}\n{unsorted}\n{}\n{empty_ex}\n",
        unsorted.len(),
        empty_ex.len()
    );
    assert!(parse_catalogue(Box::leak(bad_order.into_boxed_str())).is_err());
    let bad_src = "0\n1\n6\nTEST-1\n0\n\n0\n1\np\n0\n";
    let bad_ex = format!(
        "hirsel-diag-v1\ninputs {hex}\n{}\n{one_rule}\n{}\n{bad_src}\n",
        one_rule.len(),
        bad_src.len()
    );
    assert!(parse_catalogue(Box::leak(bad_ex.into_boxed_str())).is_err());
}

#[test]
fn fail_15_lists_unit_socket() {
    let fail_15 = rule("FAIL-15").unwrap();
    let spec = fs::read_to_string(repo().join(fail_15.spec_file)).unwrap();
    let (_, chapter) = spec.split_once("### FAIL-15: Run stops\n").unwrap();
    let body = chapter.split("\n### ").next().unwrap();
    assert!(body.lines().any(|line| line.ends_with("| `UnitSocket` |")));
}

#[test]
fn examples_assert_the_requested_rule() {
    example("LANG-11").expect("checked LANG-11 example");
    for rule in rules() {
        let Some(example) = example(rule.id) else {
            continue;
        };
        let mut refused = false;
        for assertion in example.assertions {
            let mut words = assertion.split_whitespace();
            assert_eq!(words.next(), Some("//"));
            assert_eq!(words.next(), Some("expect:"));
            refused |= words.next() == Some("refuse");
            assert_eq!(words.next(), Some(rule.id), "{}", example.path);
        }
        assert!(refused, "{} has no refusal for {}", example.path, rule.id);
    }
}

#[test]
fn shaped_explanations_select_only_asserted_examples() {
    let mut_arg = example_for("OWN-7", "unmarked | mut").unwrap();
    let moved_view = example_for("OWN-7", "view | take").unwrap();
    assert_ne!(mut_arg.path, moved_view.path);
    for (example, needed) in [(mut_arg, "unmarked | mut"), (moved_view, "view | take")] {
        assert!(
            example.assertions.iter().any(
                |row| row.starts_with("// expect: compared OWN-7 at ") && row.ends_with(needed)
            )
        );
    }
    let missing = example_for("LANG-17", "missing_pattern").unwrap();
    assert!(
        missing
            .assertions
            .iter()
            .any(|row| row.starts_with("// expect: shape LANG-17 at ")
                && row.ends_with(" | missing_pattern"))
    );
    assert!(example_for("OWN-7", "view | mut").is_none());
}

#[test]
fn every_production_diagnostic_rule_is_catalogued_and_refused_by_a_case() {
    let references = production::rules(&repo());
    assert!(!references.is_empty());
    let uncatalogued = references
        .iter()
        .filter(|id| rule(id).is_none())
        .collect::<Vec<_>>();
    assert!(
        uncatalogued.is_empty(),
        "production rules absent from current spec: {uncatalogued:?}"
    );
    let unrefused = references
        .iter()
        .filter(|id| example(id).is_none())
        .collect::<Vec<_>>();
    assert!(
        unrefused.is_empty(),
        "production rules with no `// expect: refuse` case in core/front/cases: {unrefused:?}"
    );
    let mut vanished = BTreeSet::new();
    for entry in fs::read_dir(repo().join("docs/spec")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|extension| extension != "md") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for comment in text.split("// refused:").skip(1) {
            let id = comment
                .split_whitespace()
                .next()
                .unwrap_or("")
                .trim_end_matches(|c: char| !c.is_ascii_alphanumeric());
            if production::rule_id(id) && !references.contains(id) {
                vanished.insert(format!(
                    "{id} (docs/spec/{})",
                    path.file_name().unwrap().to_string_lossy()
                ));
            }
        }
    }
    assert!(
        vanished.is_empty(),
        "rules the spec shows refused that production source no longer emits: {vanished:?}"
    );
}
#[test]
fn production_walk_excludes_test_modules_and_includes_macro_literals() {
    let tree = syn::parse_file("fn f(){refuse(\"LANG-7\");} macro_rules! r {()=>{ refuse(\"OWN-5\") }} #[cfg(test)] mod tests { fn f(){refuse(\"FAKE-999\");} }").unwrap();
    let mut refs = production::References::default();
    refs.visit_file(&tree);
    assert_eq!(
        refs.ids.into_iter().collect::<Vec<_>>(),
        ["LANG-7", "OWN-5"]
    );
}
