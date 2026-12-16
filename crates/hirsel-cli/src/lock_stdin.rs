use crate::data_check::{message, role, status, syntax_span};
use hirsel_cli_args::{LockInspectOption, Request};
use hirsel_cli_output::{
    Diagnostic, DiagnosticKind, Envelope, ExitClass, Failure, Refusal, RefusalCode, RetryPolicy,
};
use hirsel_config_schema::{Config, pkg_v1};
use hirsel_core_driver::diagnostics::new_source_site;
use hirsel_data::{Limits, Outcome, Report, Role};
use hirsel_envelope::{Applicability, Edit, Fix, SecondaryRole, SecondarySpan};
use hirsel_pkg::package_lock::{LEGACY_TOML_REFUSAL, is_legacy_toml};
use serde::Serialize;
use serde_json::json;
use std::io::{self, Read};

const STDIN_LABEL: &str = "<stdin>";

#[derive(Serialize)]
enum Source<'a> {
    Via(&'a str),
    Registry(&'a str),
    Store,
    Archive(&'a str),
    Url(&'a str),
    Git(&'a str, &'a str, Option<&'a str>),
}

#[derive(Serialize)]
enum Kind<'a> {
    Toolchain,
    Member(&'a str, &'a str, Option<&'a str>),
    Published(&'a str, &'a str, Source<'a>, Vec<(&'a str, &'a str)>),
}

fn inspect(lock: &pkg_v1::Lock, json: bool) -> Result<i32, String> {
    use pkg_v1::{LockRowKind as Row, LockSource as Origin};

    let mut rows = Vec::with_capacity(lock.packages.len());
    for (id, row) in &lock.packages {
        let kind = match &row.kind {
            Row::Toolchain => Kind::Toolchain,
            Row::Member {
                version,
                dir,
                exact_root,
            } => Kind::Member(version, dir, exact_root.as_deref()),
            Row::Published {
                version,
                root,
                source,
                tested,
            } => {
                let origin = match source {
                    Origin::Via(id) => Source::Via(id),
                    Origin::Registry(url) => Source::Registry(url),
                    Origin::Store => Source::Store,
                    Origin::Archive(path) => Source::Archive(path),
                    Origin::Url(url) => Source::Url(url),
                    Origin::Git { url, rev, dir } => Source::Git(url, rev, dir.as_deref()),
                };
                let tests = tested
                    .iter()
                    .flatten()
                    .map(|t| (t.edge.as_str(), t.root.as_str()))
                    .collect();
                Kind::Published(version, root, origin, tests)
            }
        };
        rows.push((id, &row.edges, kind));
    }
    let input =
        hirsel_core_ids::encoding::encode_fixed(&(7u8, json, rows)).map_err(|e| e.to_string())?;
    let reply = crate::request::run_manifest(input)?;
    let (&tag, payload) = reply.split_first().ok_or("empty lock inspection reply")?;
    let text = std::str::from_utf8(payload).map_err(|e| e.to_string())?;
    Ok(match tag {
        0 if json => {
            let mut env = Envelope::read("lock inspect");
            env.set_result(serde_json::from_str(text).map_err(|e| e.to_string())?);
            env.render(true)
        }
        0 => {
            print!("{text}");
            0
        }
        1 => emit_graph_error("malformed_graph", text, json),
        2 => emit_graph_error("duplicate", text, json),
        3 => emit_graph_error("missing", text, json),
        _ => return Err("unknown lock inspection reply".to_owned()),
    })
}

fn read_bounded(reader: impl Read, limits: Limits) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limits.input_bytes as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn emit_document_error(report: &Report, bytes: &[u8], json: bool) -> i32 {
    if !json {
        eprint!(
            "{}",
            report.render(Some(std::path::Path::new(STDIN_LABEL)), bytes)
        );
        return match report.outcome {
            Outcome::Invalid => ExitClass::Negative.code(),
            _ => ExitClass::Refused.code(),
        };
    }

    let is_invalid = report.outcome == Outcome::Invalid;
    let (code, exit_class) = if is_invalid {
        (RefusalCode::DataInvalid, ExitClass::Negative)
    } else {
        (RefusalCode::DataIncomplete, ExitClass::Refused)
    };
    let make_site = |span| new_source_site(STDIN_LABEL.to_owned(), span, Some(bytes));
    let mut diags: Vec<Diagnostic> = report
        .issues
        .iter()
        .map(|issue| {
            let mut d = Diagnostic::error(
                DiagnosticKind::Input,
                RefusalCode::DataInvalid,
                message(issue),
            );
            d.rule = Some(issue.code.clone());
            d.primary = Some(make_site(syntax_span(issue.primary.span)));
            if let Some(fix) = &issue.fix {
                let site = make_site(syntax_span(fix.span));
                let old = &bytes[fix.span.start as usize..fix.span.end as usize];
                d.fixes.push(Fix {
                    verified: None,
                    applicability: Applicability::Maybe,
                    edits: vec![Edit {
                        module: site.module,
                        span: site.span,
                        line: site.line,
                        column: site.column,
                        end_line: site.end_line,
                        end_column: site.end_column,
                        old: String::from_utf8_lossy(old).into_owned(),
                        text: fix.replacement.clone(),
                    }],
                    signature: None,
                });
            }
            if let Some(related) = issue.related {
                let sec_role = match related.role {
                    Role::Value => SecondaryRole::RelatedValue,
                    Role::Label => SecondaryRole::RelatedField,
                    Role::MapKey => SecondaryRole::RelatedKey,
                    Role::Omitted => SecondaryRole::OmittedField,
                    Role::DeclaredDefault => SecondaryRole::DeclaredDefault,
                };
                d.secondary.push(SecondarySpan {
                    site: make_site(syntax_span(related.span)),
                    role: sec_role,
                    label: Some(role(related.role).to_owned()),
                });
            }
            d
        })
        .collect();
    if let Some(why) = status(report)
        && !is_invalid
    {
        let kind = match &report.outcome {
            Outcome::ValidatorFault(_) => DiagnosticKind::Runtime,
            _ => DiagnosticKind::Resource,
        };
        diags.push(Diagnostic::error(kind, RefusalCode::DataIncomplete, why));
    }
    let detail = status(report)
        .filter(|_| !is_invalid)
        .or_else(|| report.issues.first().map(message))
        .unwrap_or_else(|| "lock document invalid".to_owned());
    let refusal = Refusal::new(
        code,
        exit_class,
        detail,
        RetryPolicy::None,
        Some("stdin".to_owned()),
    );
    let mut env = Envelope::read("lock inspect");
    env.set_result(json!({
        "inert": true,
        "source": "stdin",
        "valid": false,
    }));
    env.fail(Failure::with_diagnostics(refusal, diags));
    env.render(true)
}

fn emit_graph_error(kind: &str, error: &str, json: bool) -> i32 {
    if !json {
        eprintln!("hirsel: {error}");
        return ExitClass::Negative.code();
    }
    let refusal = Refusal::new(
        RefusalCode::DataInvalid,
        ExitClass::Negative,
        error.to_string(),
        RetryPolicy::None,
        Some("stdin".to_owned()),
    );
    let mut env = Envelope::read("lock inspect");
    env.set_result(json!({
        "inert": true,
        "source": "stdin",
        "valid": false,
        "error": kind,
    }));
    env.fail(Failure::with_diagnostics(refusal, Vec::new()));
    env.render(true)
}

fn incomplete(message: String, json: bool) -> i32 {
    if !json {
        eprintln!("hirsel: {message}");
        return ExitClass::Refused.code();
    }
    let mut env = Envelope::read("lock inspect");
    env.fail(Failure::new(
        RefusalCode::DataIncomplete,
        ExitClass::Refused,
        message,
        RetryPolicy::None,
        Some("stdin".to_owned()),
    ));
    env.render(true)
}

fn run_with_reader(reader: impl Read, json: bool, limits: Limits) -> i32 {
    let bytes = match read_bounded(reader, limits) {
        Ok(bytes) => bytes,
        Err(error) => {
            return incomplete(
                format!("failed reading lock bytes from stdin: {error}"),
                json,
            );
        }
    };
    if is_legacy_toml(&bytes) {
        return emit_graph_error("legacy_toml", LEGACY_TOML_REFUSAL, json);
    }
    hirsel_core_eval::validate::install();
    match pkg_v1::Lock::read(&bytes, limits) {
        Ok(lock) => inspect(&lock, json).unwrap_or_else(|why| incomplete(why, json)),
        Err(report) => emit_document_error(&report, &bytes, json),
    }
}

pub(crate) fn run(request: Request<LockInspectOption>) -> i32 {
    let mut stdin = false;
    let mut json = false;
    for option in request.options {
        match option {
            LockInspectOption::LockStdin => stdin = true,
            LockInspectOption::Json => json = true,
        }
    }
    if !stdin {
        let failure = Failure::input(
            "stdin",
            "lock inspect requires --stdin; supply hirsel.lock bytes on standard input",
        );
        if json {
            let mut env = Envelope::read("lock inspect");
            env.fail(failure);
            return env.render(true);
        }
        eprintln!("hirsel: {failure}");
        return failure.exit_code();
    }
    run_with_reader(io::stdin().lock(), json, Limits::default())
}

#[cfg(test)]
mod tests;
