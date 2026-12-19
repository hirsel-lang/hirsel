use super::*;
use hirsel_cli_output::Diagnostic;
use hirsel_envelope::DiagnosticKind;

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
