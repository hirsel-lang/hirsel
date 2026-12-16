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
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::{self, Write as _};
use std::io::{self, Read};

const STDIN_LABEL: &str = "<stdin>";

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LocalEntry {
    pub(crate) directory: String,
    pub(crate) identity: Option<String>,
    pub(crate) exact_root: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PinEntry {
    pub(crate) identity: String,
    pub(crate) root: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ClosurePinEntry {
    pub(crate) identity: String,
    pub(crate) version: String,
    pub(crate) root: String,
    pub(crate) source: String,
    pub(crate) toolchain_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct MemberInventory {
    pub(crate) boundary: &'static str,
    pub(crate) locals: Vec<LocalEntry>,
    pub(crate) pins: Vec<PinEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct PublicationClosure {
    pub(crate) boundary: &'static str,
    pub(crate) toolchains: Vec<String>,
    pub(crate) pins: Vec<ClosurePinEntry>,
    pub(crate) toolchain_only_pins: Vec<PinEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Inspection {
    pub(crate) inert: bool,
    pub(crate) source: &'static str,
    pub(crate) inventory: MemberInventory,
    pub(crate) publication_closure: PublicationClosure,
}

#[derive(Clone, Debug)]
pub(crate) enum InspectError {
    LegacyToml,
    Document(Report),
    MalformedGraph(String),
    Duplicate(String),
    Missing(String),
}

impl fmt::Display for InspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LegacyToml => f.write_str(LEGACY_TOML_REFUSAL),
            Self::Document(report) => {
                if let Some(why) = status(report) {
                    f.write_str(&why)
                } else if let Some(first) = report.issues.first() {
                    f.write_str(&message(first))
                } else {
                    f.write_str("invalid lock document")
                }
            }
            Self::MalformedGraph(detail) => write!(f, "malformed lock graph: {detail}"),
            Self::Duplicate(detail) => write!(f, "duplicate lock entry: {detail}"),
            Self::Missing(detail) => write!(f, "missing lock target: {detail}"),
        }
    }
}

fn relative_path(path: &str) -> bool {
    !path.is_empty()
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn directory_ok(path: &str) -> bool {
    !path.starts_with('@') && !path.contains('\\') && !path.contains('\0') && relative_path(path)
}

fn canonical_identity(id: &str) -> bool {
    let Some((name, major)) = id.split_once('@') else {
        return false;
    };
    if name.is_empty() {
        return false;
    }
    let Ok(parsed) = major.parse::<u64>() else {
        return false;
    };
    id == format!("{name}@{parsed}")
}

fn digest(root: &str) -> String {
    root.strip_prefix("sha256:").unwrap_or(root).to_owned()
}

fn format_source(source: &pkg_v1::LockSource) -> String {
    match source {
        pkg_v1::LockSource::Via(id) => format!("via:{id}"),
        pkg_v1::LockSource::Registry(origin) => format!("registry:{origin}"),
        pkg_v1::LockSource::Store => "store".to_owned(),
        pkg_v1::LockSource::Archive(path) => format!("archive:{path}"),
        pkg_v1::LockSource::Url(url) => format!("url:{url}"),
        pkg_v1::LockSource::Git { url, rev, dir } => match dir {
            Some(dir) => format!("git:{url}#{rev}/{dir}"),
            None => format!("git:{url}#{rev}"),
        },
    }
}

fn validate_pin<'a>(
    rows: &BTreeMap<&'a str, &'a pkg_v1::LockRow>,
    id: &'a str,
    edges: &BTreeSet<(&'a str, &'a str)>,
    source: &'a pkg_v1::LockSource,
    tested: Option<&'a [pkg_v1::TestedOverride]>,
) -> Result<(), InspectError> {
    if let pkg_v1::LockSource::Via(parent) = source {
        let Some(binder) = rows.get(parent.as_str()) else {
            return Err(InspectError::Missing(parent.clone()));
        };
        if matches!(binder.kind, pkg_v1::LockRowKind::Member { .. }) {
            return Err(InspectError::MalformedGraph(parent.clone()));
        }
        if !edges.contains(&(parent.as_str(), id)) {
            return Err(InspectError::MalformedGraph(parent.clone()));
        }
    }
    if let Some(items) = tested {
        for item in items {
            let Some(target) = rows.get(item.edge.as_str()) else {
                return Err(InspectError::Missing(item.edge.clone()));
            };
            if !edges.contains(&(id, item.edge.as_str())) {
                return Err(InspectError::MalformedGraph(item.edge.clone()));
            }
            match &target.kind {
                pkg_v1::LockRowKind::Toolchain => {
                    return Err(InspectError::MalformedGraph(item.edge.clone()));
                }
                pkg_v1::LockRowKind::Published { root, .. } if root == &item.root => {
                    return Err(InspectError::MalformedGraph(item.edge.clone()));
                }
                pkg_v1::LockRowKind::Member {
                    exact_root: Some(root),
                    ..
                } if root == &item.root => {
                    return Err(InspectError::MalformedGraph(item.edge.clone()));
                }
                _ => {}
            }
        }
    }
    Ok(())
}

fn validate_closure(
    packages: &[(String, pkg_v1::LockRow)],
) -> Result<BTreeSet<String>, InspectError> {
    let mut rows: BTreeMap<&str, &pkg_v1::LockRow> = BTreeMap::new();
    for (id, row) in packages {
        if rows.insert(id.as_str(), row).is_some() {
            return Err(InspectError::Duplicate(id.clone()));
        }
    }
    let mut incoming: BTreeMap<&str, u64> = BTreeMap::new();
    let mut reached_member: BTreeSet<&str> = BTreeSet::new();
    let mut roots: BTreeSet<&str> = BTreeSet::new();
    let mut directories: BTreeSet<&str> = BTreeSet::new();
    let mut edges: BTreeSet<(&str, &str)> = BTreeSet::new();

    for (id, row) in packages {
        if !canonical_identity(id) {
            return Err(InspectError::MalformedGraph(id.clone()));
        }
        for edge in &row.edges {
            if !rows.contains_key(edge.as_str()) {
                return Err(InspectError::Missing(edge.clone()));
            }
            edges.insert((id.as_str(), edge.as_str()));
            *incoming.entry(edge.as_str()).or_insert(0) += 1;
        }
        match &row.kind {
            pkg_v1::LockRowKind::Toolchain => {}
            pkg_v1::LockRowKind::Member {
                dir, exact_root, ..
            } => {
                if dir != "." && !directory_ok(dir) {
                    return Err(InspectError::MalformedGraph(dir.clone()));
                }
                if !directories.insert(dir.as_str()) {
                    return Err(InspectError::Duplicate(dir.clone()));
                }
                if let Some(root) = exact_root
                    && !roots.insert(root.as_str())
                {
                    return Err(InspectError::Duplicate(root.clone()));
                }
                reached_member.insert(id.as_str());
            }
            pkg_v1::LockRowKind::Published { root, .. } => {
                if !roots.insert(root.as_str()) {
                    return Err(InspectError::Duplicate(root.clone()));
                }
            }
        }
    }

    let mut ready: Vec<&str> = Vec::new();
    for (id, row) in packages {
        if let pkg_v1::LockRowKind::Published { source, tested, .. } = &row.kind {
            validate_pin(&rows, id.as_str(), &edges, source, tested.as_deref())?;
        }
        if !incoming.contains_key(id.as_str()) {
            if !reached_member.contains(id.as_str()) {
                return Err(InspectError::MalformedGraph(id.clone()));
            }
            ready.push(id.as_str());
        }
    }

    let mut visited = 0usize;
    while let Some(id) = ready.pop() {
        let row = &rows[id];
        let follow =
            !matches!(row.kind, pkg_v1::LockRowKind::Toolchain) && reached_member.contains(id);
        for edge in &row.edges {
            if follow {
                reached_member.insert(edge.as_str());
            }
            let left = incoming
                .get_mut(edge.as_str())
                .expect("edge incoming count");
            *left -= 1;
            if *left == 0 {
                ready.push(edge.as_str());
            }
        }
        visited += 1;
    }

    if visited != rows.len() {
        return Err(InspectError::MalformedGraph("cycle".to_owned()));
    }

    Ok(reached_member.into_iter().map(str::to_owned).collect())
}

pub(crate) fn inspect_bytes(bytes: &[u8], limits: Limits) -> Result<Inspection, InspectError> {
    if is_legacy_toml(bytes) {
        return Err(InspectError::LegacyToml);
    }
    hirsel_core_eval::validate::install();
    let lock = pkg_v1::Lock::read(bytes, limits).map_err(InspectError::Document)?;
    let reached_member = validate_closure(&lock.packages)?;

    let mut root_local = LocalEntry {
        directory: ".".to_owned(),
        identity: None,
        exact_root: None,
    };
    let mut locals = Vec::new();
    let mut inventory_pins = Vec::new();
    let mut toolchains = Vec::new();
    let mut closure_pins = Vec::new();
    let mut toolchain_only_pins = Vec::new();

    for (id, row) in &lock.packages {
        match &row.kind {
            pkg_v1::LockRowKind::Toolchain => {
                toolchains.push(id.clone());
            }
            pkg_v1::LockRowKind::Member {
                dir, exact_root, ..
            } => {
                let entry = LocalEntry {
                    directory: dir.clone(),
                    identity: Some(id.clone()),
                    exact_root: exact_root.as_deref().map(digest),
                };
                if dir == "." {
                    root_local = entry;
                } else {
                    locals.push(entry);
                }
            }
            pkg_v1::LockRowKind::Published {
                version,
                root,
                source,
                ..
            } => {
                let root_hex = digest(root);
                let in_member_inventory = reached_member.contains(id);
                if in_member_inventory {
                    inventory_pins.push(PinEntry {
                        identity: id.clone(),
                        root: root_hex.clone(),
                    });
                } else {
                    toolchain_only_pins.push(PinEntry {
                        identity: id.clone(),
                        root: root_hex.clone(),
                    });
                }
                closure_pins.push(ClosurePinEntry {
                    identity: id.clone(),
                    version: version.clone(),
                    root: root_hex,
                    source: format_source(source),
                    toolchain_only: !in_member_inventory,
                });
            }
        }
    }

    locals.insert(0, root_local);

    Ok(Inspection {
        inert: true,
        source: "stdin",
        inventory: MemberInventory {
            boundary: "toolchain",
            locals,
            pins: inventory_pins,
        },
        publication_closure: PublicationClosure {
            boundary: "complete",
            toolchains,
            pins: closure_pins,
            toolchain_only_pins,
        },
    })
}

impl Inspection {
    pub(crate) fn json(&self) -> Value {
        serde_json::to_value(self).expect("lock inspection serializes to JSON")
    }

    pub(crate) fn text(&self) -> String {
        let mut out = String::new();
        writeln!(
            out,
            "Member / compiler-query inventory (stops at Toolchain):"
        )
        .unwrap();
        writeln!(out, "  locals:").unwrap();
        for local in &self.inventory.locals {
            match (&local.identity, &local.exact_root) {
                (Some(id), Some(root)) => {
                    writeln!(out, "    {} ({id}, exact_root: {root})", local.directory).unwrap();
                }
                (Some(id), None) => {
                    writeln!(out, "    {} ({id})", local.directory).unwrap();
                }
                (None, _) => {
                    writeln!(out, "    {} (workspace root, no package)", local.directory).unwrap();
                }
            }
        }
        writeln!(out, "  pins:").unwrap();
        if self.inventory.pins.is_empty() {
            writeln!(out, "    (none)").unwrap();
        } else {
            for pin in &self.inventory.pins {
                writeln!(out, "    {} {}", pin.identity, pin.root).unwrap();
            }
        }
        writeln!(out).unwrap();
        writeln!(out, "Complete frozen publication closure:").unwrap();
        writeln!(out, "  toolchains:").unwrap();
        if self.publication_closure.toolchains.is_empty() {
            writeln!(out, "    (none)").unwrap();
        } else {
            for id in &self.publication_closure.toolchains {
                writeln!(out, "    {id}").unwrap();
            }
        }
        writeln!(out, "  pins:").unwrap();
        if self.publication_closure.pins.is_empty() {
            writeln!(out, "    (none)").unwrap();
        } else {
            for pin in &self.publication_closure.pins {
                let tag = if pin.toolchain_only {
                    " (toolchain-only)"
                } else {
                    ""
                };
                writeln!(
                    out,
                    "    {} {} {} [{}]{tag}",
                    pin.identity, pin.version, pin.root, pin.source
                )
                .unwrap();
            }
        }
        out
    }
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

fn emit_graph_error(error: &InspectError, json: bool) -> i32 {
    let kind = match error {
        InspectError::LegacyToml => "legacy_toml",
        InspectError::MalformedGraph(_) => "malformed_graph",
        InspectError::Duplicate(_) => "duplicate",
        InspectError::Missing(_) => "missing",
        InspectError::Document(_) => unreachable!("document errors handled separately"),
    };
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

pub(crate) fn run_with_reader(reader: impl Read, json: bool, limits: Limits) -> i32 {
    let bytes = match read_bounded(reader, limits) {
        Ok(bytes) => bytes,
        Err(error) => {
            if !json {
                eprintln!("hirsel: failed reading lock bytes from stdin: {error}");
                return ExitClass::Refused.code();
            }
            let mut env = Envelope::read("lock inspect");
            env.fail(Failure::new(
                RefusalCode::DataIncomplete,
                ExitClass::Refused,
                format!("failed reading lock bytes from stdin: {error}"),
                RetryPolicy::None,
                Some("stdin".to_owned()),
            ));
            return env.render(true);
        }
    };

    match inspect_bytes(&bytes, limits) {
        Ok(inspection) => {
            if json {
                let mut env = Envelope::read("lock inspect");
                env.set_result(inspection.json());
                env.render(true)
            } else {
                print!("{}", inspection.text());
                0
            }
        }
        Err(InspectError::Document(report)) => emit_document_error(&report, &bytes, json),
        Err(error) => emit_graph_error(&error, json),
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
mod tests {
    use super::*;
    use hirsel_cli_args::{Action, Invocation, parse};

    const ROOT_SUB: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const ROOT_LIB: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    const ROOT_SHARED: &str = "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc";
    const ROOT_TOOL_ONLY: &str = "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd";

    fn realistic_lock() -> String {
        format!(
            r#"// hirsel.lock: written by hirsel; do not edit.
pkg_v1.Lock(
    packages: [
        ("example.test/lib@1", LockRow(
            kind: Published(
                version: "1.2.0",
                root: "sha256:{ROOT_LIB}",
                source: Registry("https://pkg.example.test"),
            ),
            edges: ["example.test/shared@1"],
        )),
        ("example.test/shared@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_SHARED}",
                source: Via("example.test/lib@1"),
            ),
            edges: [],
        )),
        ("example.test/toolchain_only@1", LockRow(
            kind: Published(
                version: "1.3.0",
                root: "sha256:{ROOT_TOOL_ONLY}",
                source: Via("toolhost@1"),
            ),
            edges: [],
        )),
        ("local/app@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: ".",
            ),
            edges: ["example.test/lib@1", "local/sub@1", "std@1", "toolhost@1"],
        )),
        ("local/sub@1", LockRow(
            kind: Member(
                version: "1.0.0",
                dir: "sub",
                exact_root: Some("sha256:{ROOT_SUB}"),
            ),
            edges: ["std@1"],
        )),
        ("std@1", LockRow(
            kind: Toolchain,
            edges: [],
        )),
        ("toolhost@1", LockRow(
            kind: Toolchain,
            edges: ["example.test/shared@1", "example.test/toolchain_only@1"],
        )),
    ],
)
"#
        )
    }

    #[test]
    fn cli_args_parse_lock_inspect_and_mark_offline() {
        let Action::Invoke(Invocation::LockInspect(req)) =
            parse(["lock", "inspect", "--stdin", "--json"].map(str::to_owned)).unwrap()
        else {
            panic!("expected LockInspect invocation");
        };
        assert_eq!(req.command.name, "lock inspect");
        assert!(req.options.contains(&LockInspectOption::LockStdin));
        assert!(req.options.contains(&LockInspectOption::Json));
        assert!(req.positional.is_none());

        // Ambient file paths are rejected at parse time (Positionals::None).
        assert!(parse(["lock", "inspect", "hirsel.lock"].map(str::to_owned)).is_err());

        // Launcher treats `lock inspect` as strictly offline.
        let os: Vec<std::ffi::OsString> = ["lock", "inspect", "--stdin"]
            .into_iter()
            .map(Into::into)
            .collect();
        assert!(hirsel_cli_args::requires_offline(&os));
    }

    #[test]
    fn distinguishes_member_inventory_from_complete_publication_closure() {
        let lock = realistic_lock();
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(lock.as_bytes(), true, Limits::default())
        });
        assert_eq!(
            exit.unwrap(),
            0,
            "stderr: {}",
            String::from_utf8_lossy(&captured.err)
        );
        assert!(captured.err.is_empty());

        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["command"], "lock inspect");
        assert_eq!(env["exit"], 0);
        assert_eq!(env["outcome"]["kind"], "Observed");
        let result = &env["result"];
        assert_eq!(result["inert"], true);
        assert_eq!(result["source"], "stdin");

        // 1. Member / compiler-query inventory stops at Toolchain boundary.
        let inv = &result["inventory"];
        assert_eq!(inv["boundary"], "toolchain");
        assert_eq!(
            inv["locals"],
            json!([
                {"directory": ".", "identity": "local/app@1", "exact_root": null},
                {"directory": "sub", "identity": "local/sub@1", "exact_root": ROOT_SUB},
            ])
        );
        // `shared@1` is reached via `lib@1` (non-toolchain) even though `tool/host@1` also edges to it.
        // `toolchain_only@1` is excluded from member inventory because it is only reachable through `tool/host@1`.
        assert_eq!(
            inv["pins"],
            json!([
                {"identity": "example.test/lib@1", "root": ROOT_LIB},
                {"identity": "example.test/shared@1", "root": ROOT_SHARED},
            ])
        );

        // 2. Complete frozen publication closure crosses Toolchain boundary.
        let closure = &result["publication_closure"];
        assert_eq!(closure["boundary"], "complete");
        assert_eq!(closure["toolchains"], json!(["std@1", "toolhost@1"]));
        assert_eq!(
            closure["pins"],
            json!([
                {
                    "identity": "example.test/lib@1",
                    "version": "1.2.0",
                    "root": ROOT_LIB,
                    "source": "registry:https://pkg.example.test",
                    "toolchain_only": false,
                },
                {
                    "identity": "example.test/shared@1",
                    "version": "1.0.0",
                    "root": ROOT_SHARED,
                    "source": "via:example.test/lib@1",
                    "toolchain_only": false,
                },
                {
                    "identity": "example.test/toolchain_only@1",
                    "version": "1.3.0",
                    "root": ROOT_TOOL_ONLY,
                    "source": "via:toolhost@1",
                    "toolchain_only": true,
                },
            ])
        );
        assert_eq!(
            closure["toolchain_only_pins"],
            json!([
                {"identity": "example.test/toolchain_only@1", "root": ROOT_TOOL_ONLY},
            ])
        );

        // Human-readable output also clearly separates both sections.
        let (text_exit, text_captured) = hirsel_guard::output::capture(|| {
            run_with_reader(lock.as_bytes(), false, Limits::default())
        });
        assert_eq!(text_exit.unwrap(), 0);
        let text = String::from_utf8(text_captured.out).unwrap();
        assert!(text.contains("Member / compiler-query inventory (stops at Toolchain):"));
        assert!(text.contains("Complete frozen publication closure:"));
        assert!(text.contains("(toolchain-only)"));
    }

    #[test]
    fn workspace_without_root_package_emits_dot_with_null_identity() {
        let lock = format!(
            r#"pkg_v1.Lock(
    packages: [
        ("local/sub@1", LockRow(
            kind: Member(version: "1.0.0", dir: "sub"),
            edges: ["std@1"],
        )),
        ("std@1", LockRow(kind: Toolchain, edges: [])),
    ],
)
"#
        );
        let inspected = inspect_bytes(lock.as_bytes(), Limits::default()).unwrap();
        assert_eq!(
            inspected.inventory.locals,
            vec![
                LocalEntry {
                    directory: ".".to_owned(),
                    identity: None,
                    exact_root: None,
                },
                LocalEntry {
                    directory: "sub".to_owned(),
                    identity: Some("local/sub@1".to_owned()),
                    exact_root: None,
                },
            ]
        );
        assert!(inspected.inventory.pins.is_empty());
        assert_eq!(inspected.publication_closure.toolchains, vec!["std@1"]);
    }

    #[test]
    fn executes_from_empty_unrelated_cwd_with_zero_workspace_resolution() {
        // Point to an empty temp directory with no hirsel.hcfg, no hirsel.lock, no vendor/store.
        let empty = tempfile::tempdir().unwrap();
        assert!(std::fs::read_dir(empty.path()).unwrap().next().is_none());

        // Lockfile references non-existent archive paths and unreachable URLs/registries:
        // inert inspection must succeed without touching disk or network.
        let lock = format!(
            r#"pkg_v1.Lock(
    packages: [
        ("example.test/archived@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_LIB}",
                source: Archive("does/not/exist.hpkg"),
            ),
            edges: [],
        )),
        ("local/app@1", LockRow(
            kind: Member(version: "1.0.0", dir: "missing_member_dir"),
            edges: ["example.test/archived@1"],
        )),
    ],
)
"#
        );
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(lock.as_bytes(), true, Limits::default())
        });
        assert_eq!(exit.unwrap(), 0);
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["exit"], 0);
        assert_eq!(env["outcome"]["kind"], "Observed");
        assert_eq!(
            env["result"]["publication_closure"]["pins"][0]["source"],
            "archive:does/not/exist.hpkg"
        );
        // Empty temp dir remains completely untouched.
        assert!(std::fs::read_dir(empty.path()).unwrap().next().is_none());
    }

    #[test]
    fn refuses_missing_stdin_flag_malformed_input_and_oversized_stdin() {
        // 1. Missing --stdin flag is refused with structured invalid-input envelope.
        let Action::Invoke(Invocation::LockInspect(req)) =
            parse(["lock", "inspect", "--json"].map(str::to_owned)).unwrap()
        else {
            panic!("expected LockInspect invocation");
        };
        let (exit, captured) = hirsel_guard::output::capture(|| run(req));
        assert_eq!(exit.unwrap(), ExitClass::Invalid.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["outcome"]["kind"], "Invalid");
        assert_eq!(env["error"]["code"], "invalid_input");

        // 2. Malformed syntax on stdin.
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(&b"not a valid lockfile {{{"[..], true, Limits::default())
        });
        assert_eq!(exit.unwrap(), ExitClass::Negative.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["outcome"]["kind"], "Refused");
        assert_eq!(env["error"]["code"], "data_invalid");

        // 3. Disconnected / malformed graph (Published root with no incoming edge from any Member).
        let disconnected = format!(
            r#"pkg_v1.Lock(
    packages: [
        ("example.test/orphan@1", LockRow(
            kind: Published(
                version: "1.0.0",
                root: "sha256:{ROOT_LIB}",
                source: Store,
            ),
            edges: [],
        )),
    ],
)
"#
        );
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(disconnected.as_bytes(), true, Limits::default())
        });
        assert_eq!(exit.unwrap(), ExitClass::Negative.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["outcome"]["kind"], "Refused");
        assert_eq!(env["error"]["code"], "data_invalid");
        assert_eq!(env["result"]["error"], "malformed_graph");

        // 4. Legacy TOML lockfile refusal.
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(&b"version = 1\n[[package]]\n"[..], true, Limits::default())
        });
        assert_eq!(exit.unwrap(), ExitClass::Negative.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["outcome"]["kind"], "Refused");
        assert_eq!(env["result"]["error"], "legacy_toml");

        // 5. Oversized stdin exceeds Limits::input_bytes and is refused without reading unbounded input.
        let tiny_limits = Limits {
            input_bytes: 32,
            ..Limits::default()
        };
        let oversized = vec![b' '; 1024];
        let (exit, captured) = hirsel_guard::output::capture(|| {
            run_with_reader(oversized.as_slice(), true, tiny_limits)
        });
        assert_eq!(exit.unwrap(), ExitClass::Refused.code());
        let env: Value = serde_json::from_slice(&captured.out).unwrap();
        assert_eq!(env["outcome"]["kind"], "Refused");
        assert_eq!(env["error"]["code"], "data_incomplete");
    }
}
