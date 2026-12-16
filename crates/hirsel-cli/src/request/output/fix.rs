use hirsel_core_driver::checked::Checked;
use hirsel_core_driver::diagnostics::apply::{Admit, Candidate, Reason, Report};
use hirsel_core_driver::diagnostics::verify::{self, Budget, Inputs, Pass};
use hirsel_core_driver::{CheckRequest, Diagnostic, Driver, Meter, SourceFiles, working_sets};
use hirsel_pkg::fs::WriteError;
use hirsel_pkg::package_dir::MANIFEST;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "fix/tests.rs"]
mod tests;

/// Keep the base check's content-keyed parses and resolutions available to
/// the candidate checks, even when the fix command runs locally.
pub(in crate::request) fn warm_check(
    driver: &mut Driver,
    request: CheckRequest,
    meter: &mut Meter,
) -> io::Result<Checked> {
    working_sets::serve(|| driver.check_recorded(request, meter, None))
}

pub(crate) struct Run {
    pub(in crate::request) admit: Admit,
    /// Check each round's candidate files and write none of them.
    pub(crate) dry_run: bool,
    pub(crate) report: Report,
    pub(in crate::request) again: bool,
    /// The diagnostics of the last validated candidate, once the run wrote
    /// it and asked for the check of the files on disk.
    published: Option<Vec<Diagnostic>>,
    terminal: Vec<Diagnostic>,
}

/// A checked set of files: what the next candidate check starts from, its
/// diagnostics, and the path and text of each file a fix may edit.
struct Tree<S> {
    state: S,
    rows: Vec<Diagnostic>,
    files: BTreeMap<String, (PathBuf, Vec<u8>)>,
}

struct State {
    inputs: Inputs,
    checked: io::Result<Checked>,
}

impl Run {
    pub(in crate::request) fn new(admit: Admit, dry_run: bool) -> Self {
        Self {
            admit,
            dry_run,
            report: Report::default(),
            again: false,
            published: None,
            terminal: Vec::new(),
        }
    }

    /// Apply rounds of fixes to `tree` until one changes nothing. Each
    /// round's candidate files are checked together by `check` before any is
    /// written; a round whose check is inconclusive or introduces a diagnostic
    /// is refused whole and ends the run. A file whose bytes on disk are no
    /// longer the bytes the round was checked from is stale as a whole.
    fn settle<S>(
        &mut self,
        mut tree: Tree<S>,
        mut check: impl FnMut(&S, &BTreeMap<String, Vec<u8>>) -> Option<(S, Vec<Diagnostic>)>,
        mut write: impl FnMut(&Path, &[u8]) -> Result<(), WriteError>,
    ) -> io::Result<Tree<S>> {
        let mut disk = tree
            .files
            .values()
            .map(|(path, text)| (path.clone(), text.clone()))
            .collect::<BTreeMap<_, _>>();
        loop {
            let changed = {
                let fresh = RefCell::new(BTreeMap::<&Path, bool>::new());
                self.report
                    .round(&tree.rows, self.admit, |module| {
                        let (module, (path, text)) = tree
                            .files
                            .get_key_value(module)
                            .ok_or(Reason::Unavailable)?;
                        let on_disk = *fresh.borrow_mut().entry(path).or_insert_with(|| {
                            std::fs::read(path).is_ok_and(|bytes| bytes == disk[path.as_path()])
                        });
                        on_disk
                            .then_some((module, text.as_slice()))
                            .ok_or(Reason::Stale)
                    })
                    .into_iter()
                    .map(|(module, text)| (module.clone(), text))
                    .collect::<BTreeMap<_, _>>()
            };
            if changed.is_empty() {
                return Ok(tree);
            }
            let candidates = || {
                changed
                    .iter()
                    .map(|(module, text)| Candidate::of(module, text))
                    .collect()
            };
            let Some((state, rows)) = check(&tree.state, &changed) else {
                self.report.reject(Reason::Inconclusive, None, candidates());
                return Ok(tree);
            };
            if let Some(first) = self.report.introduced(&tree.rows, &rows) {
                self.report
                    .reject(Reason::Introduced, Some(first), candidates());
                return Ok(tree);
            }
            if !self.dry_run {
                let writes = changed
                    .iter()
                    .map(|(module, after)| {
                        let path = tree.files[module].0.as_path();
                        (path, disk[path].as_slice(), after.as_slice())
                    })
                    .collect::<Vec<_>>();
                if !publish(&writes, &mut write)? {
                    self.report.reject(Reason::Stale, None, candidates());
                    return Ok(tree);
                }
            }
            if let Some(after) = changed.get(MANIFEST) {
                self.report.declare(&tree.files[MANIFEST].1, after);
            }
            for (module, text) in changed {
                let (path, current) = tree.files.get_mut(&module).expect("the fix located it");
                if !self.dry_run {
                    disk.insert(path.clone(), text.clone());
                }
                *current = text;
            }
            tree.state = state;
            tree.rows = rows;
        }
    }

    pub(in crate::request) fn capture(
        &self,
        request: &io::Result<CheckRequest>,
    ) -> Option<CheckRequest> {
        request.as_ref().ok().cloned()
    }

    /// Run the fix rounds from the check of the files on disk. Returns true
    /// when the run wrote files and needs them checked again; otherwise
    /// `checked` and `sources` describe the files the run leaves, which for a
    /// dry run are the last validated candidate.
    pub(in crate::request) fn after(
        &mut self,
        checked: &mut io::Result<Checked>,
        sources: &mut SourceFiles,
        json: bool,
        (driver, request): (&mut Driver, Option<CheckRequest>),
    ) -> io::Result<bool> {
        self.again = false;
        let (Some(request), Some(product)) = (request, verify::product(checked)) else {
            return Ok(false);
        };
        let mut rows = verify::rows(product)?;
        verify_maybe(driver, self.admit, &request, product, &mut rows)?;
        if let Some(validated) = self.published.take() {
            if !same_rows(&validated, &rows) {
                self.report.converged = false;
            }
            return Ok(self.finish(rows, json));
        }
        let inputs = Inputs::of(request, product);
        let files = inputs
            .files()?
            .on_disk()
            .map(|(module, file)| {
                (
                    module.to_owned(),
                    (file.path.to_owned(), file.text.to_vec()),
                )
            })
            .collect();
        let taken = std::mem::replace(checked, Err(io::Error::other("the fix run took the check")));
        let tree = Tree {
            state: State {
                inputs,
                checked: taken,
            },
            rows,
            files,
        };
        let admit = self.admit;
        let tree = self.settle(
            tree,
            |state, texts| {
                let inputs = state.inputs.edited(texts.clone())?;
                let base = verify::product(&state.checked)?;
                let checked = driver.probe(&inputs, base, None)?;
                let product = verify::product(&checked)?;
                let mut rows = verify::rows(product).ok()?;
                verify_maybe(driver, admit, &inputs.request, product, &mut rows).ok()?;
                Some((State { inputs, checked }, rows))
            },
            hirsel_pkg::fs::atomic_write,
        )?;
        if !self.dry_run && self.report.rounds > 0 {
            self.published = Some(tree.rows);
            self.again = true;
            return Ok(true);
        }
        if self.report.rounds > 0 {
            for (module, (_, text)) in &tree.files {
                sources.overlay(module, text.clone().into());
            }
        }
        *checked = tree.state.checked;
        Ok(self.finish(tree.rows, json))
    }

    fn finish(&mut self, rows: Vec<Diagnostic>, json: bool) -> bool {
        self.terminal = rows;
        if !json {
            print!("{}", self.text());
        }
        false
    }

    pub(in crate::request) fn decorate(&self, diagnostics: &mut [Diagnostic]) {
        for row in diagnostics {
            if row.fixes.is_empty() {
                continue;
            }
            if let Some(verified) = self.terminal.iter().find(|candidate| {
                candidate.rule == row.rule
                    && candidate.code == row.code
                    && candidate.primary == row.primary
                    && candidate.message == row.message
                    && candidate.declared == row.declared
                    && candidate.required == row.required
                    && candidate.fixes.len() == row.fixes.len()
                    && candidate
                        .fixes
                        .iter()
                        .zip(&row.fixes)
                        .all(|(a, b)| a.applicability == b.applicability && a.edits == b.edits)
            }) {
                for (fix, verified) in row.fixes.iter_mut().zip(&verified.fixes) {
                    fix.verified = verified.verified.clone();
                }
            }
        }
    }

    fn text(&self) -> String {
        let mut out = String::new();
        if self.dry_run {
            out += "dry run: no file was written\n";
        }
        for row in &self.report.applied {
            out += &format!(
                "fixed {} in {} (round {})\n",
                row.rule, row.module, row.round
            );
        }
        for granted in &self.report.grants {
            let change = &granted.change;
            let variant = change
                .variant
                .as_ref()
                .map_or(String::new(), |variant| format!(" ({variant})"));
            out += &format!(
                "granted in {MANIFEST} {}{variant}: [{}] -> [{}] (round {})\n",
                change.declaration,
                change.before.join(", "),
                change.after.join(", "),
                granted.round
            );
        }
        if let Some(rejected) = &self.report.rejected {
            let why = match &rejected.introduced {
                Some(first) => {
                    let mut site = first.module.clone().unwrap_or_default();
                    if let Some(span) = first.span {
                        site += &format!(" {}..{}", span.start, span.end);
                    }
                    format!(
                        "its candidate check first introduced {} at {site}: {}",
                        first.rule.as_deref().unwrap_or("a diagnostic"),
                        first.message
                    )
                }
                None => reason(rejected.reason).to_owned(),
            };
            out += &format!("rejected round {} unwritten: {why}\n", rejected.round);
            for fix in &rejected.fixes {
                let edits = fix
                    .edits
                    .iter()
                    .map(|edit| format!("{} {}..{}", edit.module, edit.span.start, edit.span.end))
                    .collect::<Vec<_>>()
                    .join(", ");
                out += &format!("  tried {} in {}: {edits}\n", fix.rule, fix.module);
            }
            for candidate in &rejected.candidates {
                out += &format!(
                    "  candidate {} sha256 {}\n",
                    candidate.module, candidate.sha256
                );
            }
        }
        for row in &self.report.refused {
            out += &format!(
                "not fixed {} in {}: {}\n",
                row.rule,
                row.module,
                reason(row.reason)
            );
        }
        out
    }
}

fn reason(reason: Reason) -> &'static str {
    match reason {
        Reason::Applicability => "needs --maybe or --placeholder",
        Reason::Candidates => "several candidate fixes",
        Reason::Unavailable => "edits a file outside the workspace",
        Reason::Stale => "the file changed since it was checked",
        Reason::Overlap => "overlaps another edit",
        Reason::Introduced => "the round's candidate check introduced a diagnostic",
        Reason::Inconclusive => "the round's candidate check was inconclusive",
        Reason::Rounds => "the round cap was reached",
    }
}

fn verify_maybe(
    driver: &mut Driver,
    admit: Admit,
    request: &CheckRequest,
    product: &hirsel_core_driver::CheckProduct,
    rows: &mut [Diagnostic],
) -> io::Result<()> {
    if !admit.maybe {
        return Ok(());
    }
    driver.verify(
        request,
        product,
        rows,
        None,
        &mut Budget {
            probes: 64,
            obsolete: &|| false,
            pass: Pass::All,
        },
    )
}

fn same_rows(a: &[Diagnostic], b: &[Diagnostic]) -> bool {
    a.len() == b.len()
        && hirsel_core_driver::diagnostics::apply::introduced(a, b, std::iter::empty())
            .next()
            .is_none()
}

/// Write each file of a validated round as `(path, before, after)`, or none
/// of them when one no longer holds the bytes the round was checked from. A
/// failed write restores the files the round already wrote, including the
/// failed one when its rename had replaced it. When restoring fails too, the
/// error names the failed write's file and error as well.
fn publish(
    writes: &[(&Path, &[u8], &[u8])],
    write: &mut impl FnMut(&Path, &[u8]) -> Result<(), WriteError>,
) -> io::Result<bool> {
    if writes
        .iter()
        .any(|(path, before, _)| std::fs::read(path).ok().as_deref() != Some(*before))
    {
        return Ok(false);
    }
    for (done, (path, _, after)) in writes.iter().enumerate() {
        if let Err(WriteError { error, renamed }) = write(path, after) {
            return Err(match restore(&writes[..done + usize::from(renamed)]) {
                Ok(()) => error,
                Err(restoring) => io::Error::new(
                    error.kind(),
                    format!("{}: {error}; then {restoring}", path.display()),
                ),
            });
        }
    }
    Ok(true)
}

fn restore(written: &[(&Path, &[u8], &[u8])]) -> io::Result<()> {
    let mut failure = None;
    for (path, before, after) in written.iter().rev() {
        let result = std::fs::read(path).and_then(|current| {
            if current == *before {
                return Ok(());
            }
            if current != *after {
                return Err(io::Error::other(format!(
                    "{} changed after hirsel fix wrote it",
                    path.display()
                )));
            }
            Ok(hirsel_pkg::fs::atomic_write(path, before)?)
        });
        if let Err(error) = result {
            failure.get_or_insert(error);
        }
    }
    failure.map_or(Ok(()), Err)
}
