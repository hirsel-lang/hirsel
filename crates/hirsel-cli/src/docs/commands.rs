use super::library::LocalModule;
use super::overlay::{DependencyOverlay, DocOrigin, OverlayWarning, load_docs_overlay};
use super::store::{DocsError, VerifiedSidecar};
use super::{DocHeading, IndexRecord, extract_anchor_text, project, valid_dump_path};
use hirsel_cli_args::{DocsOption, Request};
use hirsel_cli_output::{
    ContractMode, Diagnostic, DiagnosticKind, Effect, Envelope, Failure, NextAction, RefusalCode,
    RetryPolicy,
};
use hirsel_pkg::grant::GRANT_NAMES;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

const DEFAULT_SEARCH_LIMIT: usize = 20;
const MAX_SEARCH_LIMIT: usize = 100;
const MAX_SUGGESTIONS: usize = 5;

#[derive(Clone, Debug, Serialize)]
pub struct SearchHit {
    pub id: String,
    pub section: String,
    pub kind: &'static str,
    pub title: String,
    pub summary: String,
    pub source_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub package: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matched_anchor: Option<String>,
    pub origin: DocOrigin,
    pub score: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct SearchOutput {
    pub query: String,
    pub release: String,
    pub commit: String,
    pub total_matches: usize,
    pub hits: Vec<SearchHit>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ShowOutput {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    pub title: String,
    pub kind: &'static str,
    pub source_path: String,
    pub release: String,
    pub origin: DocOrigin,
    pub headings: Vec<DocHeading>,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct DumpOutput {
    pub destination: String,
    pub release: String,
    pub commit: String,
    pub files_written: usize,
    pub bytes_written: u64,
    pub sections: Vec<String>,
}

type RecordFacts<'a> = (
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    Option<&'a str>,
    &'a [String],
    Vec<(&'a str, &'a str)>,
);

fn record_facts(rec: &IndexRecord) -> RecordFacts<'_> {
    (
        &rec.id,
        &rec.section,
        &rec.title,
        &rec.summary,
        rec.signature.as_deref(),
        &rec.keywords,
        rec.headings
            .iter()
            .map(|h| (h.anchor.as_str(), h.title.as_str()))
            .collect(),
    )
}

pub(crate) fn run(request: Request<DocsOption>) -> i32 {
    let machine = request.options.contains(&DocsOption::Json);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let (mut env, human) = execute(&request, &cwd, VerifiedSidecar::open_current);
    render(&mut env, machine, &human)
}

pub(crate) fn execute(
    request: &Request<DocsOption>,
    cwd: &Path,
    sidecar: impl FnOnce() -> Result<VerifiedSidecar, DocsError>,
) -> (Envelope, String) {
    let command = request.command.name;
    let refuse = |err: DocsError, field: Option<&str>| {
        (
            build_error_envelope(command, &err, field, &[], &[]),
            String::new(),
        )
    };

    let mut limit = DEFAULT_SEARCH_LIMIT;
    let mut section_filter: Option<String> = None;
    let mut package_store: Option<PathBuf> = None;
    for opt in &request.options {
        match opt {
            DocsOption::Json => {}
            DocsOption::DocsLimit(raw) => match raw.parse::<usize>() {
                Ok(n) if (1..=MAX_SEARCH_LIMIT).contains(&n) => limit = n,
                _ => {
                    return refuse(
                        DocsError::Invalid(format!(
                            "--limit must be an integer between 1 and {MAX_SEARCH_LIMIT}, got `{raw}`"
                        )),
                        Some("limit"),
                    );
                }
            },
            DocsOption::DocsSection(sec) => section_filter = Some(sec.clone()),
            DocsOption::PackageStore(dir) => package_store = Some(PathBuf::from(dir)),
        }
    }

    let Some(positional) = request.positional.as_deref() else {
        let missing = match command {
            "docs search" => "docs search requires QUERY",
            "docs show" => "docs show requires ID",
            "docs dump" => "docs dump requires DIR",
            _ => "missing required operand",
        };
        return refuse(DocsError::Invalid(missing.to_owned()), Some("arguments"));
    };

    let sidecar = match sidecar() {
        Ok(sidecar) => sidecar,
        Err(DocsError::Missing(message)) => {
            return refuse(
                DocsError::Missing(format!(
                    "{message}; without it, `hirsel explain index` prints the task map, \
                     `hirsel explain primer` the primer, and `hirsel inspect --std --filter TEXT` \
                     library signatures"
                )),
                None,
            );
        }
        Err(err) => return refuse(err, None),
    };

    match command {
        "docs search" => {
            let overlay = load_docs_overlay(cwd, package_store.as_deref());
            match execute_search(
                &sidecar,
                &overlay,
                positional,
                section_filter.as_deref(),
                limit,
            ) {
                Ok(output) => {
                    let suggestions = if output.hits.is_empty() {
                        suggest(&sidecar, &overlay, positional)
                    } else {
                        Vec::new()
                    };
                    let human = human_search(&output);
                    (
                        build_search_envelope(&output, &overlay.warnings, &suggestions),
                        human,
                    )
                }
                Err(err) => refuse(err, None),
            }
        }
        "docs show" => {
            let overlay = load_docs_overlay(cwd, package_store.as_deref());
            match execute_show(&sidecar, &overlay, positional) {
                Ok(output) => {
                    let human = human_show(&output);
                    (build_show_envelope(&output, &overlay.warnings), human)
                }
                Err(err @ DocsError::NotFound(_)) => {
                    let suggestions = suggest(&sidecar, &overlay, positional);
                    (
                        build_error_envelope(command, &err, None, &overlay.warnings, &suggestions),
                        String::new(),
                    )
                }
                Err(err) => refuse(err, None),
            }
        }
        "docs dump" => match execute_dump(&sidecar, Path::new(positional)) {
            Ok(output) => {
                let human = format!(
                    "dumped {} files ({} bytes) for {} to {}\n",
                    output.files_written, output.bytes_written, output.release, output.destination
                );
                (build_dump_envelope(&output), human)
            }
            Err(err) => refuse(err, None),
        },
        other => refuse(
            DocsError::Invalid(format!("unsupported docs command `{other}`")),
            None,
        ),
    }
}

pub(crate) fn execute_search(
    sidecar: &VerifiedSidecar,
    overlay: &DependencyOverlay,
    query: &str,
    section_filter: Option<&str>,
    limit: usize,
) -> Result<SearchOutput, DocsError> {
    let index = sidecar.load_index()?;
    let builtin_origin = DocOrigin::builtin(&index.release);
    let mut records: Vec<(&IndexRecord, &DocOrigin)> =
        Vec::with_capacity(index.records.len() + overlay.items.len());
    for rec in &index.records {
        records.push((rec, &builtin_origin));
    }
    for item in &overlay.items {
        records.push((&item.record, &item.origin));
    }
    let facts: Vec<_> = records.iter().map(|(rec, _)| record_facts(rec)).collect();
    type SearchReply = Option<(String, usize, Vec<(usize, u32, Option<String>)>)>;
    let Some((trimmed, total_matches, ranked)): SearchReply =
        project((12u8, query, section_filter, limit, facts))
    else {
        return Err(DocsError::Invalid("search query must not be empty".into()));
    };
    let hits = ranked
        .into_iter()
        .map(|(idx, score, matched_anchor)| {
            let (rec, origin) = records[idx];
            SearchHit {
                id: rec.id.clone(),
                section: rec.section.clone(),
                kind: rec.kind.as_str(),
                title: rec.title.clone(),
                summary: rec.summary.clone(),
                source_path: rec.source_path.clone(),
                package: rec.package.clone(),
                signature: rec.signature.clone(),
                matched_anchor,
                origin: origin.clone(),
                score,
            }
        })
        .collect();
    Ok(SearchOutput {
        query: trimmed,
        release: index.release,
        commit: index.commit,
        total_matches,
        hits,
    })
}

pub(crate) fn rank_local(
    query: &str,
    symbols: bool,
    limit: usize,
    filters: impl Serialize,
    modules: &[LocalModule<'_>],
) -> Vec<(usize, usize, u8, Vec<String>, Vec<String>)> {
    let modules: Vec<_> = modules
        .iter()
        .map(|module| {
            let symbols: Vec<_> = module
                .symbols
                .iter()
                .map(|record| {
                    let authority = module.symbol_authority(record);
                    let verdict = authority.verdict as u8;
                    let signed = record.signature.is_some();
                    (record_facts(record), signed, verdict, &authority.kinds)
                })
                .collect();
            let packaged = module.package.is_some();
            let facts = record_facts(module.record);
            (facts, module.identity, module.name, packaged, symbols)
        })
        .collect();
    let grants = &GRANT_NAMES[..];
    project((11u8, query, symbols, limit, grants, filters, modules))
}

pub(crate) fn execute_show(
    sidecar: &VerifiedSidecar,
    overlay: &DependencyOverlay,
    selector: &str,
) -> Result<ShowOutput, DocsError> {
    let Some((id, anchor)): Option<(String, Option<String>)> = project((14u8, selector)) else {
        return Err(DocsError::Invalid("document ID must not be empty".into()));
    };
    let index = sidecar.load_index()?;
    let Some(record) = index.records.iter().find(|r| r.id == id) else {
        let item = overlay
            .items
            .iter()
            .find(|item| item.document.id == id)
            .ok_or_else(|| DocsError::NotFound(format!("unknown documentation ID `{id}`")))?;
        let (title, text) = slice_optional_anchor(&item.document, anchor.as_deref())?;
        return Ok(ShowOutput {
            id: item.document.id.clone(),
            anchor,
            title,
            kind: item.document.kind.as_str(),
            source_path: item.document.source_path.clone(),
            release: index.release,
            origin: item.origin.clone(),
            headings: item.document.headings.clone(),
            text,
        });
    };

    let section = sidecar.load_section(&record.section)?;
    let doc = section
        .documents
        .iter()
        .find(|d| d.id == id)
        .ok_or_else(|| {
            DocsError::Integrity(format!(
                "document `{id}` present in index.zst but missing from section `{}`",
                record.section
            ))
        })?;
    let (title, text) = slice_optional_anchor(doc, anchor.as_deref())?;
    Ok(ShowOutput {
        id: doc.id.clone(),
        anchor,
        title,
        kind: doc.kind.as_str(),
        source_path: doc.source_path.clone(),
        release: index.release.clone(),
        origin: DocOrigin::builtin(&index.release),
        headings: doc.headings.clone(),
        text,
    })
}

fn slice_optional_anchor(
    doc: &super::DocDocument,
    anchor: Option<&str>,
) -> Result<(String, String), DocsError> {
    match anchor {
        None => Ok((doc.title.clone(), doc.text.clone())),
        Some(anchor) => {
            let (heading, slice) = extract_anchor_text(&doc.text, &doc.headings, anchor)
                .ok_or_else(|| {
                    DocsError::NotFound(format!("unknown anchor `#{anchor}` in `{}`", doc.id))
                })?;
            Ok((heading.title.clone(), slice))
        }
    }
}

pub(crate) fn suggest(
    sidecar: &VerifiedSidecar,
    overlay: &DependencyOverlay,
    written: &str,
) -> Vec<String> {
    let Ok(index) = sidecar.load_index() else {
        return Vec::new();
    };
    let facts: Vec<_> = index
        .records
        .iter()
        .chain(overlay.items.iter().map(|item| &item.record))
        .map(record_facts)
        .collect();
    project((13u8, written, MAX_SUGGESTIONS, facts))
}

fn suggestion_actions(suggestions: &[String]) -> Vec<NextAction> {
    suggestions
        .iter()
        .map(|id| NextAction::Argv {
            argv: vec!["hirsel".into(), "docs".into(), "show".into(), id.clone()],
            method: None,
            summary: Some("did you mean".into()),
        })
        .collect()
}

pub(crate) fn execute_dump(
    sidecar: &VerifiedSidecar,
    destination: &Path,
) -> Result<DumpOutput, DocsError> {
    if destination.as_os_str().is_empty() {
        return Err(DocsError::Invalid(
            "dump destination must not be empty".into(),
        ));
    }
    if fs::symlink_metadata(destination).is_ok() {
        return Err(DocsError::Invalid(format!(
            "refusing to overwrite existing destination `{}`: pass a fresh directory path",
            destination.display()
        )));
    }
    let parent = match destination.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    if !parent.is_dir() {
        return Err(DocsError::Invalid(format!(
            "destination parent directory does not exist: {}",
            parent.display()
        )));
    }

    let staging = tempfile::Builder::new()
        .prefix(".hirsel-docs-dump-")
        .tempdir_in(parent)
        .map_err(|e| DocsError::Io(format!("create staging directory: {e}")))?;

    let mut written_paths: BTreeSet<String> = BTreeSet::new();
    let mut files_written = 0usize;
    let mut bytes_written = 0u64;
    let mut sections_dumped = Vec::new();

    for section_meta in &sidecar.manifest.sections {
        let section = sidecar.load_section(&section_meta.id)?;
        sections_dumped.push(section.section.clone());
        for doc in &section.documents {
            if !valid_dump_path(&doc.dump_path) {
                return Err(DocsError::Integrity(format!(
                    "refusing unsafe dump path `{}` for `{}`",
                    doc.dump_path, doc.id
                )));
            }
            if !written_paths.insert(doc.dump_path.clone()) {
                return Err(DocsError::Integrity(format!(
                    "duplicate dump path `{}` in verified sidecar",
                    doc.dump_path
                )));
            }
            let target = staging.path().join(&doc.dump_path);
            if let Some(dir) = target.parent() {
                fs::create_dir_all(dir)
                    .map_err(|e| DocsError::Io(format!("create {}: {e}", dir.display())))?;
            }
            let mut file = File::create(&target)
                .map_err(|e| DocsError::Io(format!("create {}: {e}", target.display())))?;
            file.write_all(doc.text.as_bytes())
                .map_err(|e| DocsError::Io(format!("write {}: {e}", target.display())))?;
            bytes_written += doc.text.len() as u64;
            files_written += 1;
        }
    }

    let summary_json = serde_json::to_vec_pretty(&json!({
        "schema": 1,
        "release": sidecar.manifest.tag.canonical(),
        "commit": sidecar.manifest.commit,
        "manifest_sha256": sidecar.manifest_digest.to_string(),
        "sections": sections_dumped,
        "files_written": files_written,
    }))
    .map_err(|e| DocsError::Io(format!("encode dump summary: {e}")))?;
    let mut manifest_file = File::create(staging.path().join("MANIFEST.json"))
        .map_err(|e| DocsError::Io(format!("create MANIFEST.json: {e}")))?;
    manifest_file
        .write_all(&summary_json)
        .map_err(|e| DocsError::Io(format!("write MANIFEST.json: {e}")))?;
    bytes_written += summary_json.len() as u64;
    files_written += 1;

    hirsel_durable_publish::durable_publish_new(staging.path(), destination).map_err(|err| {
        DocsError::Io(format!(
            "publish staged docs dump to {}: {err}",
            destination.display()
        ))
    })?;

    Ok(DumpOutput {
        destination: destination.display().to_string(),
        release: sidecar.manifest.tag.canonical().to_owned(),
        commit: sidecar.manifest.commit.clone(),
        files_written,
        bytes_written,
        sections: sections_dumped,
    })
}

pub(crate) fn build_search_envelope(
    output: &SearchOutput,
    warnings: &[OverlayWarning],
    suggestions: &[String],
) -> Envelope {
    let mut env = Envelope::read("docs search");
    attach_overlay_warnings(&mut env, warnings);
    env.next.extend(suggestion_actions(suggestions));
    env.set_result(json!(output));
    env.inner.normalize();
    env
}

pub(crate) fn build_show_envelope(output: &ShowOutput, warnings: &[OverlayWarning]) -> Envelope {
    let mut env = Envelope::read("docs show");
    attach_overlay_warnings(&mut env, warnings);
    env.set_result(json!(output));
    env.inner.normalize();
    env
}

pub(crate) fn build_dump_envelope(output: &DumpOutput) -> Envelope {
    let mut env = Envelope::read("docs dump");
    env.contract = ContractMode::Execute;
    env.set_outcome("Dumped", Effect::Committed);
    env.set_result(json!(output));
    env.inner.normalize();
    env
}

pub(crate) fn build_error_envelope(
    command: &'static str,
    err: &DocsError,
    field: Option<&str>,
    warnings: &[OverlayWarning],
    suggestions: &[String],
) -> Envelope {
    let mut env = Envelope::read(command);
    if command == "docs dump" {
        env.contract = ContractMode::Execute;
    }
    attach_overlay_warnings(&mut env, warnings);
    env.fail(
        Failure::new(
            err.refusal_code(),
            err.exit_class(),
            err,
            RetryPolicy::None,
            field.map(str::to_owned),
        )
        .with_next(suggestion_actions(suggestions)),
    );
    env.inner.normalize();
    env
}

pub(crate) fn attach_overlay_warnings(env: &mut Envelope, warnings: &[OverlayWarning]) {
    for warn in warnings {
        let mut diag = Diagnostic::warning(
            DiagnosticKind::Runtime,
            RefusalCode::MissingFile,
            warn.message.clone(),
        );
        diag.field = warn.field.clone();
        env.inner.diagnostics.push(diag);
    }
}

fn human_search(output: &SearchOutput) -> String {
    let rows: Vec<_> = output
        .hits
        .iter()
        .map(|h| {
            (
                h.id.as_str(),
                h.matched_anchor.as_deref(),
                h.kind,
                h.origin.human_label(),
                h.title.as_str(),
                h.summary.as_str(),
            )
        })
        .collect();
    project((15u8, 0u8, output.query.as_str(), rows))
}

pub(crate) fn render_human(sub: u8, input: impl Serialize) -> String {
    project((15u8, sub, input))
}

fn human_show(output: &ShowOutput) -> String {
    project((15u8, 1u8, output.origin.banner(), output.text.as_str()))
}

fn render(env: &mut Envelope, machine: bool, human: &str) -> i32 {
    if machine {
        return env.render(true);
    }
    hirsel_cli_args::exits::admit(&env.command, env.exit);
    for diagnostic in &env.diagnostics {
        if diagnostic.severity == hirsel_cli_output::DiagnosticSeverity::Warning {
            eprintln!("warning: {}", diagnostic.message);
        }
    }
    if let Some(error) = &env.error {
        eprintln!("hirsel: {}: {}", error.code, error.message);
    }
    print!("{human}");
    eprint!("{}", human_suggestions(env));
    env.exit
}

pub(crate) fn human_suggestions(env: &Envelope) -> String {
    let argvs: Vec<&[String]> = env
        .next
        .iter()
        .filter_map(|next| match next {
            NextAction::Argv { argv, .. } => Some(argv.as_slice()),
            _ => None,
        })
        .collect();
    project((15u8, 2u8, argvs))
}
