use super::*;
use crate::data_check::{Checked, Unresolved, Verdict};
use hirsel_data::{Issue, Origin, Report, Role, Span};
use hirsel_envelope::{Applicability, DiagnosticKind, SecondaryRole};

#[test]
fn execution_routing_and_input_refusals_agree() {
    for (args, execution) in [
        (vec!["run", "--json"], true),
        (vec!["run", "--", "--json"], false),
        (vec!["--json", "prof", "run"], true),
        (vec!["tape", "replay", "--json"], true),
        (vec!["build", "--emit", "recipe", "--json"], true),
        (vec!["build", "--json"], false),
    ] {
        let args: Vec<_> = args.into_iter().map(str::to_owned).collect();
        assert_eq!(structured_execution(&args), execution);
        let env = error_to_envelope("build".into(), &args, "bad input".into());
        assert_eq!(env.contract, ContractMode::Execute);
        assert_eq!(env.exit, 2);
        let refusal = env.error.as_ref().unwrap();
        assert_eq!(refusal.code, RefusalCode::InvalidInput);
        assert_eq!(
            refusal.field.as_deref(),
            Some(if execution { "execution" } else { "arguments" })
        );
    }
}

#[test]
fn typed_failures_keep_their_exit_and_package_diagnostics() {
    let failure = Failure::input("field", "original").with_exit(65);
    let env = error_to_envelope("fix".into(), &[], failure.into());
    assert_eq!(env.contract, ContractMode::Execute);
    assert_eq!(env.exit, 65);
    assert_eq!(env.diagnostics[0].message, "original");

    let failure = hirsel_cli_package::package_audit::PackageCheckError {
        id: hirsel_pkg::package_content::Id {
            name: "example".into(),
            major: 1,
        },
        diagnostics: vec![Diagnostic::error(
            DiagnosticKind::Gap,
            RefusalCode::CompilerGap,
            "missing",
        )],
    };
    let env = error_to_envelope("check".into(), &[], failure.into());
    assert_eq!(env.contract, ContractMode::Read);
    assert_eq!(env.exit, 1);
    assert_eq!(
        env.error.as_ref().unwrap().code,
        RefusalCode::PackageCheckFailed
    );
    assert_eq!(env.diagnostics[0].code, RefusalCode::CompilerGap);
}

#[test]
fn recoverable_errors_leave_the_first_compiler_attempt_intact() {
    let damaged = hirsel_core_driver::DamagedBody::recoverable("retired".into());
    let (result, captured) =
        hirsel_guard::output::capture(|| compiler_result("build", true, Err(damaged.into())));
    assert!(
        matches!(result.unwrap(), Err(e) if hirsel_core_driver::is_recoverable_damaged_body(e.as_ref()))
    );
    assert!(captured.out.is_empty());
    let (result, captured) =
        hirsel_guard::output::capture(|| compiler_result("check", true, Err("bad request".into())));
    assert!(matches!(result.unwrap(), Ok(Outcome::Exit(2))));
    let response: serde_json::Value = serde_json::from_slice(&captured.out).unwrap();
    assert_eq!(response["error"]["field"], "request");
    assert_eq!(response["contract"], "read");
}

fn checked(verdict: Verdict) -> Checked {
    let text = b"demo.Config(naem: 1)".to_vec();
    Checked {
        path: "demo.hcfg".into(),
        root: crate::data_check::document_root(&text),
        text,
        schema: None,
        verdict,
        sites: None,
    }
}

#[test]
fn data_errors_keep_source_coordinates_edits_and_related_sites() {
    let span = Span { start: 12, end: 16 };
    let issue = Issue {
        code: "field.unknown".into(),
        path: vec!["config".into()],
        message: "unknown \"naem\"\nλ".into(),
        hint: None,
        primary: Origin {
            role: Role::Label,
            span,
        },
        related: Some(Origin {
            role: Role::MapKey,
            span: Span { start: 18, end: 19 },
        }),
        fix: Some(hirsel_data::Edit {
            span,
            replacement: "name".into(),
        }),
    };
    let env = data_envelope(&checked(Verdict::Report(Report {
        outcome: hirsel_data::Outcome::Invalid,
        truncated: false,
        issues: vec![issue],
    })));
    assert_eq!(env.exit, 1);
    let row = &env.diagnostics[0];
    assert_eq!(row.message, "config: unknown \"naem\"\nλ");
    assert_eq!(env.error.as_ref().unwrap().message, row.message);
    assert_eq!(row.primary.as_ref().unwrap().column, Some(13));
    assert_eq!(row.secondary[0].role, SecondaryRole::RelatedKey);
    assert_eq!(row.secondary[0].site.column, Some(19));
    assert_eq!(row.secondary[0].label.as_deref(), Some("related key"));
    assert_eq!(row.fixes[0].applicability, Applicability::Maybe);
    let edit = &row.fixes[0].edits[0];
    assert_eq!((&*edit.old, &*edit.text), ("naem", "name"));
    assert_eq!((edit.column, edit.end_column), (Some(13), Some(17)));
}

#[test]
fn data_verdicts_distinguish_missing_roots_from_incomplete_validation() {
    let env = data_envelope(&checked(Verdict::Valid));
    assert_eq!(env.exit, 0);
    assert!(env.error.is_none());
    let env = data_envelope(&checked(Verdict::Unresolved(Unresolved::Unknown(
        "demo.Config".into(),
    ))));
    assert_eq!(env.exit, 4);
    assert_eq!(
        env.diagnostics[0].rule.as_deref(),
        Some("data.root.unknown")
    );
    assert_eq!(env.diagnostics[0].primary.as_ref().unwrap().span.end, 11);
    let env = data_envelope(&checked(Verdict::Unavailable("offline".into())));
    assert_eq!(env.exit, 5);
    assert_eq!(env.diagnostics[0].kind, DiagnosticKind::Internal);
    for (outcome, kind) in [
        (hirsel_data::Outcome::HostMemory, DiagnosticKind::Resource),
        (
            hirsel_data::Outcome::ValidatorFault(hirsel_data::RuleSite {
                source: "rule".into(),
                span: Span { start: 0, end: 1 },
            }),
            DiagnosticKind::Runtime,
        ),
    ] {
        let env = data_envelope(&checked(Verdict::Report(Report {
            outcome,
            issues: vec![],
            truncated: false,
        })));
        assert_eq!(env.exit, 3);
        assert_eq!(env.diagnostics[0].kind, kind);
        assert_eq!(env.diagnostics[0].code, RefusalCode::DataIncomplete);
    }
}
