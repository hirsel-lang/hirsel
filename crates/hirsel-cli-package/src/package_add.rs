use crate::package_update::plan::Plan;
use crate::receipt::EditReceipt;
use hirsel_cli_args::{AddOption, Request};
use hirsel_cli_output::Failure as EditFailure;
use hirsel_pkg::package_content::{ARCHIVE_LIMIT, Library, PackageArchive, Root, toolchain_major};
use hirsel_pkg::package_dir::MANIFEST;
use hirsel_pkg::package_files::{Captured, walk};
use hirsel_pkg::package_lock::parse_rows;
use hirsel_pkg::package_manifest::{Dependency, Manifest, SourceLocation};
use hirsel_pkg::package_store::{Entry, fetch_https};
use hirsel_pkg::package_workspace::{Edge, Workspace, archive_path, identity};
use hirsel_pkg_registry::package_git::Budget;
use hirsel_pkg_registry::package_git::pack_listed;
use hirsel_pkg_registry::package_lock::Lock;
use hirsel_pkg_registry::package_resolve::Resolution;
use hirsel_pkg_registry::package_sources::PackageSources;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::{Path, PathBuf};

mod batch;
pub(crate) mod consent {
    use hirsel_cli_output::Failure as EditFailure;
    use hirsel_core_driver::reachability::authority::{
        AuthorityViolation,
        card::{Card, names},
    };
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    use hirsel_pkg::package_content::{Id, Root};
    use hirsel_pkg::package_manifest::{Dependency, Workspace as SharedWorkspace};
    use hirsel_pkg::package_workspace::Workspace;
    use hirsel_pkg_registry::registry_select::ReleaseFacts;
    use hirsel_pkg_registry::registry_verify::Role;
    use std::path::Path;

    fn run(input: Vec<u8>) -> Result<Vec<u8>, String> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.package-consent.v1",
            include_bytes!(concat!("../package-consent.", "ir")),
            include_bytes!(concat!("../package-consent.", "digest")),
            input,
        )?;
        match bytes.split_first() {
            Some((0, payload)) => Ok(payload.to_vec()),
            Some((1, msg)) => Err(String::from_utf8_lossy(msg).into_owned()),
            _ => Err("invalid package consent result".into()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn card(
        id: &Id,
        version: &str,
        root: Root,
        facts: ReleaseFacts,
        card: Option<&Card>,
        workspace: &Workspace,
        shared: Option<&SharedWorkspace>,
        want_text: bool,
    ) -> Result<(serde_json::Value, String), super::Failure> {
        let roles: Vec<u8> = facts
            .binding
            .iter()
            .flat_map(|b| &b.grants)
            .map(|g| match g.role {
                Role::Owner => 0,
                Role::Publisher { .. } => 1,
            })
            .collect();
        let bound: Vec<&str> = workspace
            .members
            .values()
            .flat_map(|m| m.edges.keys())
            .chain(shared.into_iter().flat_map(|s| {
                s.dependencies.values().filter_map(|d| match d {
                    Dependency::Published(id, ..)
                    | Dependency::Member(id, ..)
                    | Dependency::Toolchain(id) => Some(id),
                    Dependency::Inherited => None,
                })
            }))
            .map(|id| id.name.as_str())
            .collect();
        let advisories: Vec<String> = facts.finding.advisories.into_keys().collect();
        let reach = card.map_or_else(Vec::new, |c| names(c.reached.kinds));
        let input = encode_fixed(&(
            (
                0u8,
                id.name.as_str(),
                version,
                root.to_string(),
                facts.release.to_string(),
                &facts.witnesses,
                facts.scope.as_str(),
                facts.binding.map(|b| b.generation.to_string()),
                roles,
            ),
            (
                reach,
                card.is_some_and(|c| c.reached.unresolved.is_some()),
                card.map_or(0u64, |c| c.exports.len() as u64),
                facts.age,
                facts.wait,
                facts.finding.status,
                advisories,
                bound,
                want_text,
            ),
        ))
        .map_err(|e| e.to_string())?;
        let (json, text): (String, String) = read_fixed(&run(input)?).map_err(|e| e.to_string())?;
        Ok((serde_json::from_str(&json)?, text))
    }

    pub(crate) fn needs_allow(id: &Id, reach: u32, allow: u32) -> Option<EditFailure> {
        if reach & !allow == 0 {
            return None;
        }
        let combined = names(reach | allow);
        let input = encode_fixed(&(
            1u8,
            id.to_string(),
            names(reach),
            names(reach & !allow),
            &combined,
        ))
        .ok()?;
        let (detail, allow_arg): (String, String) =
            read_fixed::<Option<(String, String)>>(&run(input).ok()?).ok()??;
        let refusal = hirsel_envelope::Refusal::new(
            hirsel_envelope::RefusalCode::NeedsAllow,
            hirsel_envelope::ExitClass::NeedsFlag,
            detail,
            hirsel_envelope::RetryPolicy::None,
            Some("allow".to_owned()),
        );
        let mut diag = hirsel_envelope::Diagnostic::from_refusal(&refusal);
        diag.kind = hirsel_envelope::DiagnosticKind::Authority;
        diag.repair = Some(hirsel_envelope::RepairFact::NeedsConsentFlag {
            flag: "--allow".to_owned(),
            values: combined.into_iter().map(str::to_owned).collect(),
        });
        Some(
            EditFailure::with_diagnostics(refusal, vec![diag])
                .with_rerun(&["--allow"], vec!["--allow".to_owned(), allow_arg]),
        )
    }

    pub(crate) fn authority_denied(
        detail: &str,
        violations: &[AuthorityViolation],
        cwd: &Path,
    ) -> EditFailure {
        if violations.is_empty() {
            return EditFailure::negative(hirsel_envelope::RefusalCode::AuthorityDenied, detail);
        }
        let refusal = hirsel_envelope::Refusal::new(
            hirsel_envelope::RefusalCode::AuthorityDenied,
            hirsel_envelope::ExitClass::Negative,
            detail,
            hirsel_envelope::RetryPolicy::None,
            None,
        );
        let mut edits = Vec::new();
        let diagnostics = violations
            .iter()
            .map(|violation| {
                let mut diag = violation.to_diagnostic();
                if let Some(fix) = super::edit::ceiling(cwd, violation) {
                    diag.fixes.push(fix.clone());
                    edits.push(hirsel_envelope::NextAction::Edit {
                        fix,
                        summary: Some(format!("widen the ceiling of {}", violation.row)),
                    });
                }
                diag
            })
            .collect();
        EditFailure::with_diagnostics(refusal, diagnostics).with_edits(edits)
    }

    pub(crate) fn refusal(
        id: &Id,
        card: Option<&Card>,
        allow: u32,
        authority: &[String],
        violations: &[AuthorityViolation],
        cwd: &Path,
    ) -> Box<dyn std::error::Error> {
        if let Some(mut failure) = card
            .filter(|c| c.reached.unresolved.is_none())
            .and_then(|c| needs_allow(id, c.reached.kinds, allow))
        {
            if !violations.is_empty() {
                failure
                    .diagnostics
                    .extend(violations.iter().map(|v| v.to_diagnostic()));
            }
            return failure.into();
        }
        authority_denied(&authority.join("\n"), violations, cwd).into()
    }
}
pub mod edit;
pub(crate) mod git {
    use super::Failure;
    use hirsel_core_ids::encoding;
    use hirsel_pkg::package_content::Root;
    use hirsel_pkg::package_manifest::GitSource;
    use hirsel_pkg_registry::package_git::{Budget, Remote, list_refs};
    use hirsel_pkg_registry::package_sources::PackageSources;

    pub(crate) struct Request {
        pub(crate) url: String,
        pub(crate) dir: Option<String>,
        pub(crate) reference: Option<String>,
    }

    fn run(facts: Vec<u8>) -> Result<Vec<u8>, Failure> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.git-source.v1",
            include_bytes!(concat!("../git-source.", "ir")),
            include_bytes!(concat!("../git-source.", "digest")),
            facts,
        )
        .map_err(|error| -> Failure { error.into() })?;
        match bytes.split_first() {
            Some((0, payload)) => Ok(payload.to_vec()),
            Some((1, message)) => Err(std::str::from_utf8(message)?.to_owned().into()),
            Some((2, message)) => Err(super::options::refused(std::str::from_utf8(message)?)),
            _ => Err("invalid git source result".into()),
        }
    }

    fn decode_request(payload: &[u8]) -> Result<Request, Failure> {
        let (url, dir, reference) = encoding::read_fixed(payload)?;
        Ok(Request {
            url,
            dir,
            reference,
        })
    }

    impl Request {
        pub(super) fn parse_git(text: &str) -> Result<Self, Failure> {
            decode_request(&run(encoding::encode_fixed(&(0u8, text))?)?)
        }

        pub(super) fn parse_path(text: &str) -> Result<Self, Failure> {
            decode_request(&run(encoding::encode_fixed(&(1u8, text))?)?)
        }

        pub(crate) fn parse_github(text: &str) -> Result<Self, Failure> {
            decode_request(&run(encoding::encode_fixed(&(2u8, text))?)?)
        }

        pub(super) fn located(&self, cwd: &std::path::Path) -> Result<Self, Failure> {
            let Some(path) = self.url.strip_prefix("file://") else {
                return Ok(Self {
                    url: self.url.clone(),
                    dir: self.dir.clone(),
                    reference: self.reference.clone(),
                });
            };
            let (top, below) = hirsel_pkg_registry::package_git::local::locate(&cwd.join(path))?;
            let top = top
                .to_str()
                .ok_or_else(|| format!("{} is not UTF-8", top.display()))?;
            decode_request(&run(encoding::encode_fixed(&(
                3u8,
                top,
                below,
                &self.dir,
                &self.reference,
            ))?)?)
        }

        pub(super) fn resolve(
            &self,
            store: &PackageSources,
            budget: &mut Budget,
        ) -> Result<(GitSource, Option<Remote>, Option<String>), Failure> {
            let plan = run(encoding::encode_fixed(&(4u8, &self.reference))?)?;
            let (rev, name, remote, chose) = match plan.split_first() {
                Some((0, payload)) => (encoding::read_fixed(payload)?, None, None, None),
                Some((1, payload)) => {
                    let candidates: Vec<String> = encoding::read_fixed(payload)?;
                    let (remote, listed) = list_refs(store, &self.url, &candidates, budget)
                        .map_err(|failure| failure.explain_after("", &self.url))?;
                    let rows: Vec<_> = listed
                        .iter()
                        .map(|e| {
                            (
                                e.name.as_str(),
                                e.peeled.unwrap_or(e.id).to_string(),
                                e.symref.as_deref(),
                            )
                        })
                        .collect();
                    let (rev, name, chose): (String, String, Option<String>) =
                        encoding::read_fixed(&run(encoding::encode_fixed(&(
                            5u8,
                            &self.url,
                            &self.reference,
                            &candidates,
                            &rows,
                        ))?)?)?;
                    (rev, Some(name), Some(remote), chose)
                }
                _ => return Err("invalid git resolve plan".into()),
            };
            Ok((
                GitSource {
                    url: self.url.clone(),
                    rev,
                    dir: self.dir.clone(),
                    reference: name,
                },
                remote,
                chose,
            ))
        }
    }

    pub(super) fn check_moved(
        alias: &str,
        bound: &GitSource,
        bound_root: Root,
        fetched: &GitSource,
        fetched_root: Root,
    ) -> Result<(), Failure> {
        run(encoding::encode_fixed(&(
            6u8,
            alias,
            &bound.url,
            &bound.dir,
            &bound.rev,
            &bound.reference,
            bound_root.to_string(),
            &fetched.url,
            &fetched.dir,
            &fetched.rev,
            &fetched.reference,
            fetched_root.to_string(),
        ))?)?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sealed_git_source_parses_and_checks_moved() {
            let req =
                Request::parse_github("github:hirsel-lang/pkg/sub@main").expect("valid github");
            assert_eq!(req.url, "https://github.com/hirsel-lang/pkg");
            assert_eq!(req.dir.as_deref(), Some("sub"));
            assert_eq!(req.reference.as_deref(), Some("main"));

            let err = Request::parse_git("git+ssh://example.com/repo")
                .err()
                .expect("ssh scheme must be refused");
            assert!(
                err.to_string()
                    .contains("the scheme \"ssh\" is not https or file")
            );

            let bound = GitSource {
                url: "https://example.com/repo".into(),
                rev: "0123456789abcdef0123456789abcdef01234567".into(),
                dir: None,
                reference: Some("refs/tags/v1".into()),
            };
            let fetched = GitSource {
                rev: "fedcba9876543210fedcba9876543210fedcba98".into(),
                ..bound.clone()
            };
            let moved = check_moved("dep", &bound, Root([0u8; 32]), &fetched, Root([1u8; 32]))
                .err()
                .expect("moved tag must fail");
            assert!(moved.to_string().contains("refs/tags/v1 moved:"));
        }
    }
}
#[cfg(test)]
mod laws_registry;
pub(crate) use prepare::options;
pub(crate) mod paths;
mod prepare;
use hirsel_pkg_registry::registry_select;

use options::{Options, Source};
use paths::{find_member, lock_scope_for, relative_to, root_relative};
use serde::Serialize;

type Failure = Box<dyn std::error::Error>;

#[derive(Serialize)]
struct ClosureRow {
    id: String,
    root: String,
    new: bool,
}

#[derive(Serialize)]
struct Report {
    #[serde(skip)]
    result: &'static str,
    alias: String,
    id: String,
    root: Option<String>,
    source: String,
    previous_root: Option<String>,
    cache: &'static str,
    fetched: BTreeSet<String>,
    closure: Vec<ClosureRow>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    registry: BTreeMap<String, registry_select::Finding>,
    chose: Option<String>,
}

impl Report {
    fn summaries(reports: &[&Self], options: &Options, manifest: &Path) -> Result<String, String> {
        let rows = reports
            .iter()
            .map(|r| {
                let root = r.root.as_ref().unwrap_or(&r.source);
                (r.result, &r.alias, &r.id, root, &r.previous_root, &r.chose)
            })
            .collect::<Vec<_>>();
        let flags = (options.plan, options.alias.is_some());
        crate::receipt::render("add", (flags, manifest.to_string_lossy(), rows))
    }

    fn with_fetches(&self, error: Failure) -> Failure {
        if self.fetched.is_empty() {
            error
        } else {
            match crate::receipt::render("fetches", (error.to_string(), &self.fetched)) {
                Ok(text) => text.into(),
                Err(why) => format!("{error} (package report failed: {why})").into(),
            }
        }
    }
}

struct Capture {
    archive: PackageArchive,
    locator: Option<SourceLocation>,
    len: usize,
    fetched: Vec<String>,
    chose: Option<String>,
}

fn acquire(
    source: &Source,
    options: &Options,
    workspace: &Workspace,
    cwd: &Path,
) -> Result<Capture, Failure> {
    let (archive, locator, len, fetched, chose) =
        acquire_any(source, &options.store, workspace, cwd)?;
    if let Some(expected) = options.expected
        && expected != archive.head
    {
        let spelling = match (&locator, source) {
            (Some(locator), _) => locator.to_string().split_once(':').unwrap().1.to_owned(),
            (None, Source::Archive(path)) => path.clone(),
            (None, _) => unreachable!("--root applies only to a fetched source"),
        };
        return Err(format!(
            "fetched root differs from --root\n  fetched: {}\n  expected: {expected}\n  source: {spelling}",
            archive.head,
        )
        .into());
    }
    Ok(Capture {
        archive,
        locator,
        len,
        fetched,
        chose,
    })
}

pub(crate) type Acquisition = (
    PackageArchive,
    Option<SourceLocation>,
    usize,
    Vec<String>,
    Option<String>,
);

pub(crate) fn acquire_any(
    source: &Source,
    store: &PackageSources,
    workspace: &Workspace,
    cwd: &Path,
) -> Result<Acquisition, Failure> {
    let (archive, len, locator) = match source {
        Source::Store(root) => {
            let library = match store.cache.read(*root).map_err(|error| -> Failure {
                if let Some(encoding) = error.get_ref().and_then(|error| {
                    error.downcast_ref::<hirsel_pkg::package_store::UnsupportedEncoding>()
                }) {
                    return format!("root {encoding}\n  {root}").into();
                }
                error.into()
            })? {
                Entry::Present(library) => library,
                Entry::Missing => {
                    return Err(format!("root is not in the package store\n  {root}").into());
                }
                Entry::Damaged => {
                    return Err(format!("root is damaged in the package store\n  {root}").into());
                }
            };
            return Ok((
                PackageArchive {
                    head: *root,
                    entries: BTreeMap::from([(*root, library)]),
                    docs: None,
                },
                None,
                0,
                Vec::new(),
                None,
            ));
        }
        Source::Url(url) => {
            let (archive, len) = fetch_https(&store.transport, url, &mut |_| Ok(()), "")?;
            (archive, len, SourceLocation::Url(url.clone()))
        }
        Source::Git(request) => {
            let mut budget = Budget::new(String::new());
            let request = request.located(cwd)?;
            let (git, remote, chose) = request.resolve(store, &mut budget)?;
            let acquired = pack_listed(store, workspace, &mut budget, &git, remote.as_ref())?;
            let len = acquired
                .archive
                .entries
                .values()
                .map(|library| library.encoded.len())
                .sum();
            return Ok((
                acquired.archive,
                Some(SourceLocation::Git(git)),
                len,
                acquired.fetched,
                chose,
            ));
        }
        Source::Archive(path) => {
            let absolute = cwd.join(path);
            let inside = absolute
                .strip_prefix(&workspace.directory)
                .ok()
                .and_then(Path::to_str)
                .and_then(|relative| archive_path(Path::new(""), relative));
            let (bytes, locator) = match inside {
                Some(normalized) => {
                    let (file, _) = walk(&workspace.root, Path::new(&normalized))
                        .and_then(|file| file.reader())
                        .map_err(|error| {
                            format!(
                                "archive {path:?} {}",
                                error.explain("workspace", "a regular file")
                            )
                        })?;
                    (
                        read_archive(file, path)?,
                        Some(SourceLocation::Archive(normalized)),
                    )
                }
                None => (read_outside(&absolute, path)?, None),
            };
            let len = bytes.len();
            let archive = PackageArchive::decode_as(bytes.into(), false)
                .map_err(|error| format!("{path} is not a package archive: {error}"))?;
            return Ok((archive, locator, len, Vec::new(), None));
        }
        Source::Toolchain(_) | Source::Member(_) | Source::Registry(_) => {
            unreachable!("run_at binds the forms that fetch nothing without acquiring")
        }
    };
    Ok((archive, Some(locator), len, Vec::new(), None))
}

fn read_outside(absolute: &Path, path: &str) -> Result<Vec<u8>, Failure> {
    let file = File::open(absolute).map_err(|error| format!("archive {path:?}: {error}"))?;
    if !file.metadata()?.is_file() {
        return Err(format!("archive {path:?} is not a regular file").into());
    }
    read_archive(file, path)
}

fn read_archive(file: File, path: &str) -> Result<Vec<u8>, Failure> {
    use std::io::Read;
    let limit = ARCHIVE_LIMIT as u64;
    let reported = file.metadata()?.len();
    let refusal = |amount| {
        EditFailure::budget(
            "archive",
            format!(
                "archive {path:?} exceeds the limit of {limit} bytes (observed {amount} bytes). Pack fewer files or smaller files"
            ),
            None,
            u128::from(amount),
            limit,
            "bytes",
        )
    };
    if reported > limit {
        return Err(refusal(reported).into());
    }
    let mut bytes = Vec::new();
    file.take(ARCHIVE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > ARCHIVE_LIMIT {
        return Err(refusal(bytes.len() as u64).into());
    }
    Ok(bytes)
}

pub(crate) fn current_scope(cwd: &Path, scope: &File, command: &str) -> Result<Workspace, Failure> {
    current_scope_for(cwd, scope, command, false)
}

pub(crate) fn current_scope_for(
    cwd: &Path,
    scope: &File,
    command: &str,
    tolerant: bool,
) -> Result<Workspace, Failure> {
    let workspace = if tolerant {
        Workspace::discover_for_workspace_add(cwd)?
    } else {
        Workspace::discover_for(cwd, false)?
    }
    .ok_or_else(|| format!("the workspace changed while hirsel {command} ran"))?;
    if identity(workspace.handle()?)? != identity(scope)? {
        return Err(format!("the workspace changed while hirsel {command} ran").into());
    }
    Ok(workspace)
}

struct ManifestWrite {
    directory: File,
    relative: PathBuf,
    before: Captured,
    proposed: Captured,
}

impl ManifestWrite {
    fn path(&self) -> PathBuf {
        self.relative.join(MANIFEST)
    }

    fn changes(&self) -> bool {
        self.before.bytes != self.proposed.bytes
    }
}

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Checkpoint {
    ArchiveCaptured,
    IntentRecorded,
    TargetPublished,
}

pub fn run(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<AddOption>,
) -> Result<i32, Failure> {
    let mut receipt = EditReceipt::new(
        "add",
        invocation.options.contains(&AddOption::PackagePlan),
        invocation.options.contains(&AddOption::Json),
    );
    let outcome = std::env::current_dir()
        .map_err(Failure::from)
        .and_then(|cwd| execute(compiler, invocation, &cwd, &mut |_| {}, &mut receipt));
    Ok(receipt.finish(outcome))
}

#[cfg(test)]
pub(crate) fn run_at(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<AddOption>,
    cwd: &Path,
    mut checkpoint: impl FnMut(Checkpoint),
) -> Result<i32, Failure> {
    let mut receipt = EditReceipt::new("add", false, false);
    let outcome = execute(compiler, invocation, cwd, &mut checkpoint, &mut receipt);
    if outcome.is_err() && !receipt.has_publication() {
        return outcome.map(|()| 0);
    }
    Ok(receipt.finish(outcome))
}

pub(crate) fn execute(
    compiler: hirsel_core_ids::CompilerIdentity,
    invocation: Request<AddOption>,
    cwd: &Path,
    checkpoint: &mut dyn FnMut(Checkpoint),
    receipt: &mut EditReceipt,
) -> Result<(), Failure> {
    receipt.add_intent(cwd, &invocation);
    let options = Options::read(invocation, receipt.machine())?;
    let scope = lock_scope_for(cwd, options.table == edit::Table::Workspace)?;
    let libraries = options.libraries.as_ref().map(|root| cwd.join(root));
    let workspace = options
        .table
        .with_edges(current_scope_for(
            cwd,
            &scope,
            "add",
            options.table == edit::Table::Workspace,
        )?)?
        .with_library_root(libraries.as_deref());
    receipt.target(
        &workspace.directory,
        workspace.member.as_ref().map(ToString::to_string),
    )?;
    let mut registry = registry_select::Registry::new(&options.store)?;
    let mut authority_refusal = None;
    loop {
        let run = if options.sources.len() > 1 {
            batch::add
        } else {
            add
        };
        match run(
            compiler,
            &options,
            cwd,
            &scope,
            &workspace,
            &mut registry,
            checkpoint,
            receipt,
        ) {
            Ok(Attempt::Complete) => return Ok(()),
            Ok(Attempt::Denied(root, error)) if registry.deny(root) => {
                if authority_refusal.is_none() {
                    authority_refusal = Some((error, receipt.take_consent()));
                }
            }
            Ok(Attempt::Denied(_, error)) => return Err(error),
            Err(e) => {
                return Err(match authority_refusal {
                    Some((refusal, consent))
                        if e.downcast_ref::<registry_select::NoEligible>().is_some() =>
                    {
                        receipt.restore_consent(consent);
                        refusal
                    }
                    _ => e,
                });
            }
        }
    }
}

enum Attempt {
    Complete,
    Denied(Root, Failure),
}

fn add(
    compiler: hirsel_core_ids::CompilerIdentity,
    options: &Options,
    cwd: &Path,
    scope: &File,
    workspace: &Workspace,
    registry: &mut registry_select::Registry,
    checkpoint: &mut dyn FnMut(Checkpoint),
    receipt: &mut EditReceipt,
) -> Result<Attempt, Failure> {
    let old_lock = options.table.lock().capture(workspace)?;
    let source = &options.sources[0];
    let prepare::Prepared {
        id,
        root,
        locator,
        ceiling,
        needs_package,
        entries,
        writes,
        mut report,
    } = prepare::binding(source, options, cwd, scope, workspace, registry, checkpoint)?;
    let alias = report.alias.as_str();
    let unchanged = writes.iter().all(|write| !write.changes());
    let edits: Vec<(&File, &Captured)> = writes
        .iter()
        .filter(|write| write.changes())
        .map(|write| (&write.directory, &write.proposed))
        .collect();
    let overlay = workspace
        .with_manifests_for(
            cwd,
            &edits,
            needs_package,
            options.table == edit::Table::Workspace,
        )?
        .ok_or("the workspace changed while hirsel add ran")?;
    let named_root = root.filter(|_| matches!(source, Source::Registry(_)));
    let trial = registry
        .resolve_add(
            entries,
            named_root,
            options.table.with_edges(overlay)?,
            &mut report.fetched,
        )
        .map_err(|error| report.with_fetches(error))?;
    let mut checked = None;
    if let (Source::Registry(_), Some(SourceLocation::Registry(origin)), Some(root)) =
        (source, &locator, root)
    {
        let (findings, audit) = crate::package_audit::registry::check_add(
            compiler,
            registry,
            &trial,
            &id,
            root,
            origin,
            (options.table == edit::Table::Workspace).then_some(options.allow),
            alias,
        )?;
        report.registry = findings;
        let card = audit.cards.get(&id.compiler_id());
        let facts = registry.release_facts(&id.name, origin, root)?;
        let version = trial.libraries[&root].content.version.to_string();
        let shared = if options.table == edit::Table::Workspace {
            let captured = workspace
                .captured_manifest(scope)?
                .ok_or("missing workspace manifest")?;
            Manifest::parse_tolerant(&captured.bytes, &workspace.directory.join(MANIFEST))?
                .workspace
        } else {
            None
        };
        let (card_json, text) = consent::card(
            &id,
            &version,
            root,
            facts,
            card,
            workspace,
            shared.as_ref(),
            !receipt.machine(),
        )?;
        receipt.consent(card_json, text);
        if !audit.authority.is_empty() {
            let error = consent::refusal(
                &id,
                card,
                options.allow,
                &audit.authority,
                &audit.authority_violations,
                cwd,
            );
            if matches!(source, Source::Registry(query) if query.exact.is_none()) {
                return Ok(Attempt::Denied(root, error));
            }
            return Err(error);
        }
        checked = Some(audit);
    }
    let lock = if trial.workspace.incomplete {
        Lock::unchanged(old_lock.as_ref())
    } else {
        options.table.lock().compare(&trial, old_lock.as_ref())?
    };
    let baseline = (!workspace.incomplete)
        .then(|| workspace.with_manifests(cwd, &[], false))
        .transpose()?
        .flatten()
        .and_then(|before| {
            Resolution::resolve_cached(
                options.table.with_edges(before).ok()?,
                trial.store.clone(),
                true,
                Default::default(),
                &mut BTreeSet::new(),
            )
            .ok()
        });
    let old_rows = old_lock
        .as_ref()
        .map(|lock| parse_rows(&lock.bytes))
        .transpose()?;
    let mut plan = Plan::new(
        workspace,
        &trial,
        writes
            .iter()
            .map(|write| (write.path(), &write.before, &write.proposed)),
        old_lock.as_ref().zip(old_rows.as_ref()),
        &lock,
        baseline.as_ref(),
    )?;
    if !trial.workspace.incomplete
        && checked.is_none()
        && (plan.checks_authority || (!unchanged && ceiling.is_some()))
    {
        checked = Some(
            crate::package_audit::check(compiler, &trial, None).map_err(|error| {
                match error.downcast::<crate::package_audit::PackageCheckError>() {
                    Ok(pkg_err) => {
                        let refusal = hirsel_envelope::Refusal::new(
                            hirsel_envelope::RefusalCode::PackageCheckFailed,
                            hirsel_envelope::ExitClass::Negative,
                            pkg_err.to_string(),
                            hirsel_envelope::RetryPolicy::None,
                            None,
                        );
                        EditFailure::with_diagnostics(refusal, pkg_err.diagnostics)
                    }
                    Err(error) => EditFailure::negative(
                        hirsel_envelope::RefusalCode::PackageCheckFailed,
                        &error.to_string(),
                    ),
                }
            })?,
        );
    }
    plan.registry = crate::package_update::plan::registry_heads(registry);
    plan.held = registry.held(&trial);
    let mut denial = None;
    if let Some(checked) = checked {
        let prior = baseline
            .as_ref()
            .and_then(|old| crate::package_audit::check(compiler, old, None).ok());
        plan.authority(prior.as_ref().map(|old| &old.cards), &checked.cards);
        if !checked.authority.is_empty() {
            let card = checked.cards.get(&id.compiler_id());
            let allow = ceiling.unwrap_or(0);
            denial = Some(consent::refusal(
                &id,
                card,
                allow,
                &checked.authority,
                &checked.authority_violations,
                cwd,
            ));
        }
    }
    receipt.describe(report.result, &plan, serde_json::to_value(&report)?)?;
    if !receipt.machine() {
        receipt.summary(Report::summaries(&[&report], options, &writes[0].path())?);
    }
    if let Some(denial) = denial {
        return Err(denial);
    }
    if options.plan {
        return Ok(Attempt::Complete);
    }
    crate::package_update::transaction::commit(
        "add",
        cwd,
        scope,
        workspace,
        writes
            .iter()
            .filter(|w| w.changes())
            .map(|w| (&w.directory, w.relative.as_path(), &w.proposed)),
        (old_lock.as_ref(), &lock),
        receipt,
        checkpoint,
    )
    .map_err(|error| {
        if error.is::<EditFailure>() {
            error
        } else {
            report.with_fetches(error)
        }
    })?;
    Ok(Attempt::Complete)
}
