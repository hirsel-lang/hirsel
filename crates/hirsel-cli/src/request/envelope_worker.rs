use crate::request::{Outcome, conclude, launch};
use hirsel_cli_output::{
    ContractMode, Diagnostic, Envelope, ExitClass, Failure, Refusal, RefusalCode, RetryPolicy,
};
use hirsel_core_ids::encoding::encode_fixed;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

type Error = Box<dyn std::error::Error>;
type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn plan<T: serde::de::DeserializeOwned>(facts: impl Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.request-envelope.v1",
                include_bytes!(concat!("../../request-envelope.", "ir")),
                include_bytes!(concat!("../../request-envelope.", "digest")),
            )
            .expect("sealed request envelope"),
        )
    });
    let input = encode_fixed(&facts).expect("request facts");
    serde_json::from_slice(&PROGRAM(input).expect("request envelope"))
        .expect("sealed envelope plan")
}

pub(super) fn structured_execution(args: &[String]) -> bool {
    plan(("structured", args))
}

type Classification = (RefusalCode, ExitClass, Option<String>);

pub(crate) fn error_to_envelope(command: String, args: &[String], error: Error) -> Envelope {
    use hirsel_cli_package::package_audit::PackageCheckError;
    use hirsel_core_driver::{
        checked::RejectedCheck, reachability::authority::AuthorityViolations,
    };

    let default = hirsel_cli_args::default_contract(&command).as_str();
    let mut env = Envelope::read(command.clone());
    let mut classify = |kind: &str, check: Option<(bool, bool, bool)>| {
        let facts = ("error", &command, default, args, kind);
        let (mode, refusal): (_, Option<Classification>) = match check {
            Some(flags) => plan((facts, flags)),
            None => plan(facts),
        };
        env.contract = mode;
        refusal
    };
    let inner = error
        .downcast_ref::<std::io::Error>()
        .and_then(|e| e.get_ref());
    let failure = if error.is::<Failure>() {
        classify("failure", None);
        *error.downcast::<Failure>().unwrap()
    } else if let Some(e) = error.downcast_ref::<hirsel_distribution::Failure>() {
        classify("failure", None);
        hirsel_cli_package::receipt::distribution_failure(e)
    } else {
        let (kind, flags, message, diagnostics) = if error.is::<PackageCheckError>() {
            let e = error.downcast::<PackageCheckError>().unwrap();
            ("package", None, e.to_string(), e.diagnostics)
        } else if let Some(e) = inner.and_then(|e| e.downcast_ref::<RejectedCheck>()) {
            let product = &e.product;
            let mut rows = product.all_machine_diagnostics().unwrap_or_default();
            let violations = product.authority_violations();
            rows.extend(violations.iter().map(|v| v.to_diagnostic()));
            let facts = (
                !violations.is_empty(),
                !product.resources.is_empty(),
                !product.incomplete.is_empty(),
            );
            (
                "rejected",
                Some(facts),
                crate::toolchain::diagnostic(error.as_ref()),
                rows,
            )
        } else if let Some(e) = inner.and_then(|e| e.downcast_ref::<AuthorityViolations>()) {
            ("authority", None, e.to_string(), e.to_diagnostics())
        } else {
            (
                "other",
                None,
                crate::toolchain::diagnostic(error.as_ref()),
                vec![],
            )
        };
        let (code, exit, field) = classify(kind, flags).expect("classified request error");
        Failure::with_diagnostics(
            Refusal::new(code, exit, message, RetryPolicy::None, field),
            diagnostics,
        )
    };
    env.fail(failure);
    env
}

fn data_envelope(checked: &crate::data_check::Checked) -> Envelope {
    use crate::data_check::{Verdict, message, role, status, syntax_span};
    use hirsel_core_driver::diagnostics::new_source_site;
    use hirsel_data::Outcome;
    use hirsel_envelope::Edit;

    let file = checked.path.display().to_string();
    let site = |span| new_source_site(file.clone(), span, Some(&checked.text));
    let location = |span| serde_json::to_string(&site(span)).unwrap();
    type Report = (RefusalCode, ExitClass, String, Vec<Diagnostic>);
    let report: Option<Report> = match &checked.verdict {
        Verdict::Valid => plan(("data", "valid")),
        Verdict::Report(r) => {
            let issues: Vec<_> = r
                .issues
                .iter()
                .map(|i| {
                    let edit = i.fix.as_ref().map(|fix| {
                        let s = site(syntax_span(fix.span));
                        let old = &checked.text[fix.span.start as usize..fix.span.end as usize];
                        serde_json::to_string(&Edit {
                            module: s.module,
                            span: s.span,
                            line: s.line,
                            column: s.column,
                            end_line: s.end_line,
                            end_column: s.end_column,
                            old: String::from_utf8_lossy(old).into_owned(),
                            text: fix.replacement.clone(),
                        })
                        .unwrap()
                    });
                    let related = i.related.map(|s| {
                        (
                            format!("{:?}", s.role),
                            role(s.role),
                            location(syntax_span(s.span)),
                        )
                    });
                    (
                        message(i),
                        &i.code,
                        location(syntax_span(i.primary.span)),
                        edit,
                        related,
                    )
                })
                .collect();
            plan((
                "data",
                "report",
                r.outcome == Outcome::Invalid,
                matches!(r.outcome, Outcome::ValidatorFault(_)),
                status(r),
                issues,
            ))
        }
        Verdict::Unresolved(e) => plan((
            "data",
            "unresolved",
            e.to_string(),
            e.code(),
            checked.root.as_ref().map(|r| location(r.span)),
        )),
        Verdict::Unavailable(why) => plan(("data", "unavailable", why)),
    };
    let mut env = Envelope::read("data check");
    env.set_result(checked.json());
    if let Some((code, exit, summary, rows)) = report {
        env.fail(Failure::with_diagnostics(
            Refusal::new(code, exit, summary, RetryPolicy::None, None),
            rows,
        ));
    }
    env
}

pub(super) fn emit_data_check(checked: &crate::data_check::Checked) -> i32 {
    data_envelope(checked).render(true)
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Propagate,
    Failure,
    Input(ContractMode, Classification),
}

pub(super) fn compiler_result(
    name: &'static str,
    json: bool,
    result: Result<Outcome, Error>,
) -> Result<Outcome, Error> {
    let error = match result {
        Err(e) if json => e,
        other => return other,
    };
    let workspace = error.downcast_ref::<hirsel_pkg::package_workspace::WorkspaceRootRefusal>();
    let action = plan((
        "compiler",
        name,
        error.is::<Failure>(),
        workspace.is_some(),
        launch::repairing_damaged_body(),
        hirsel_core_driver::is_recoverable_damaged_body(error.as_ref()),
    ));
    let mut env = Envelope::read(name);
    match action {
        Action::Propagate => return Err(error),
        Action::Failure => {
            env = error_to_envelope(name.into(), &[name.into(), "--json".into()], error)
        }
        Action::Input(mode, (code, exit, field)) => {
            env.contract = mode;
            let detail = if let Some(refusal) = workspace {
                env.set_result(serde_json::to_value(refusal)?);
                refusal.to_string()
            } else {
                launch::check_memory_limit(error.as_ref());
                crate::toolchain::diagnostic(error.as_ref())
            };
            env.fail(Failure::new(code, exit, detail, RetryPolicy::None, field));
        }
    }
    conclude(Outcome::Exit(env.render(true)))
}

#[cfg(test)]
#[path = "envelope_tests.rs"]
mod tests;
