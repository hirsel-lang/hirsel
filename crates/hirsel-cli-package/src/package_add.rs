use hirsel_cli_output::Failure as EditFailure;
use hirsel_pkg::package_content::{ARCHIVE_LIMIT, PackageArchive};
use hirsel_pkg::package_files::walk;
use hirsel_pkg::package_manifest::SourceLocation;
use hirsel_pkg::package_store::fetch_https;
use hirsel_pkg::package_workspace::{Workspace, archive_path, identity};
use hirsel_pkg_registry::package_git::{Budget, pack_listed};
use hirsel_pkg_registry::package_sources::PackageSources;
use std::fs::File;
use std::path::Path;

pub(crate) mod consent {
    use hirsel_cli_output::Failure as EditFailure;
    use hirsel_core_driver::reachability::authority::AuthorityViolation;
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    use hirsel_pkg::package_content::Id;
    use std::path::Path;

    pub(crate) fn run<T: serde::de::DeserializeOwned>(
        input: impl serde::Serialize,
    ) -> Result<T, String> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.package-consent.v1",
            include_bytes!(concat!("../package-consent.", "ir")),
            include_bytes!(concat!("../package-consent.", "digest")),
            encode_fixed(&input).map_err(|e| e.to_string())?,
        )?;
        match bytes.split_first() {
            Some((0, payload)) => read_fixed(payload).map_err(|e| e.to_string()),
            Some((1, msg)) => Err(String::from_utf8_lossy(msg).into_owned()),
            _ => Err("invalid package consent result".into()),
        }
    }

    fn needs_allow(detail: String, allow_arg: String) -> EditFailure {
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
            values: allow_arg.split(',').map(str::to_owned).collect(),
        });
        EditFailure::with_diagnostics(refusal, vec![diag])
            .with_rerun(&["--allow"], vec!["--allow".to_owned(), allow_arg])
    }

    pub(crate) fn authority_denied(
        detail: &str,
        violations: &[AuthorityViolation],
        cwd: Option<&Path>,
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
                if let Some(fix) = cwd.and_then(|dir| super::edit::ceiling(dir, violation)) {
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

    pub(crate) fn refusal<'a>(
        checked: &crate::package_audit::Checked,
        bindings: impl IntoIterator<Item = (&'a Id, u32)>,
        cwd: Option<&Path>,
    ) -> super::Failure {
        let reach = bindings
            .into_iter()
            .filter_map(|(id, allow)| {
                let card = checked.cards.get(&id.compiler_id())?;
                Some((
                    id.to_string(),
                    card.reached.unresolved.is_some(),
                    u64::from(card.reached.kinds),
                    u64::from(allow),
                ))
            })
            .collect::<Vec<_>>();
        let names = hirsel_core_ids::launch::GRANT_NAMES.as_slice();
        let violations = &checked.authority_violations;
        match run::<Option<(String, String)>>((1u8, names, reach)) {
            Ok(Some((detail, allow))) => {
                let mut failure = needs_allow(detail, allow);
                failure
                    .diagnostics
                    .extend(violations.iter().map(|v| v.to_diagnostic()));
                failure.into()
            }
            Ok(None) => authority_denied(&checked.authority.join("\n"), violations, cwd).into(),
            Err(error) => error.into(),
        }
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
}

pub(crate) mod options {
    use super::{Failure, git};

    pub(crate) fn refused(first: &str) -> Failure {
        format!("{first}\n{}", hirsel_cli_args::ADD_SOURCES.trim_end()).into()
    }

    pub(crate) enum Source {
        Archive(String),
        Url(String),
        Git(git::Request),
    }
}

pub(crate) mod paths;

use options::Source;

type Failure = Box<dyn std::error::Error>;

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

#[derive(Clone, Copy, Eq, PartialEq)]
pub(crate) enum Checkpoint {
    IntentRecorded,
    TargetPublished,
}
