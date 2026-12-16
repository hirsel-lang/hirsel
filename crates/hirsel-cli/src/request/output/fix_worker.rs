use hirsel_core_driver::checked::Checked;
use hirsel_core_driver::diagnostics::apply::{Admit, Candidate, Reason, Report};
use hirsel_core_driver::diagnostics::verify::{self, Budget, Inputs, Pass};
use hirsel_core_driver::{CheckRequest, Diagnostic, Driver, Meter, SourceFiles, working_sets};
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_pkg::fs::WriteError;
use hirsel_pkg::package_dir::MANIFEST;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[cfg(test)]
#[path = "fix/tests.rs"]
mod tests;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> T {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.request-fix.v1",
                include_bytes!(concat!("../../../request-fix.", "ir")),
                include_bytes!(concat!("../../../request-fix.", "digest")),
            )
            .expect("sealed request fix"),
        )
    });
    let bytes = encode_fixed(&input).expect("request fix input");
    read_fixed(&PROGRAM(bytes).expect("request fix worker")).expect("sealed request fix reply")
}

fn diag_key(d: &Diagnostic) -> Vec<u8> {
    let fixes: Vec<_> = d
        .fixes
        .iter()
        .map(|f| (f.applicability, &f.edits))
        .collect();
    encode_fixed(&(
        &d.rule,
        d.code,
        &d.primary,
        &d.message,
        &d.declared,
        &d.required,
        fixes,
    ))
    .expect("request fix diagnostic key")
}

pub(in crate::request) fn warm_check(
    driver: &mut Driver,
    request: CheckRequest,
    meter: &mut Meter,
) -> io::Result<Checked> {
    working_sets::serve(|| driver.check_recorded(request, meter, None))
}

pub(crate) struct Run {
    pub(in crate::request) admit: Admit,
    pub(crate) dry_run: bool,
    pub(crate) report: Report,
    pub(in crate::request) again: bool,
    published: Option<Vec<Diagnostic>>,
    terminal: Vec<Diagnostic>,
}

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
        let rows: Vec<_> = diagnostics
            .iter()
            .map(|row| (!row.fixes.is_empty()).then(|| diag_key(row)))
            .collect();
        let terminal: Vec<_> = self.terminal.iter().map(diag_key).collect();
        let matches: Vec<Option<usize>> = call((1u8, rows, terminal));
        for (row, matched) in diagnostics.iter_mut().zip(matches) {
            if let Some(index) = matched {
                for (fix, verified) in row.fixes.iter_mut().zip(&self.terminal[index].fixes) {
                    fix.verified = verified.verified.clone();
                }
            }
        }
    }

    fn text(&self) -> String {
        let applied: Vec<_> = self
            .report
            .applied
            .iter()
            .map(|r| (r.round, r.rule.as_str(), r.module.as_str()))
            .collect();
        let grants: Vec<_> = self
            .report
            .grants
            .iter()
            .map(|g| {
                (
                    g.round,
                    g.change.declaration.as_str(),
                    g.change.variant.as_deref(),
                    g.change.before.as_slice(),
                    g.change.after.as_slice(),
                )
            })
            .collect();
        let rejected = self.report.rejected.as_ref().map(|r| {
            let intro = r.introduced.as_ref().map(|f| {
                (
                    f.module.as_deref(),
                    f.span.map(|s| (s.start, s.end)),
                    f.rule.as_deref(),
                    f.message.as_str(),
                )
            });
            let fixes: Vec<_> = r
                .fixes
                .iter()
                .map(|f| {
                    let edits: Vec<_> = f
                        .edits
                        .iter()
                        .map(|e| (e.module.as_str(), e.span.start, e.span.end))
                        .collect();
                    (f.rule.as_str(), f.module.as_str(), edits)
                })
                .collect();
            let cands: Vec<_> = r
                .candidates
                .iter()
                .map(|c| (c.module.as_str(), c.sha256.as_str()))
                .collect();
            (r.round, r.reason, intro, fixes, cands)
        });
        let refused: Vec<_> = self
            .report
            .refused
            .iter()
            .map(|r| (r.rule.as_str(), r.module.as_str(), r.reason))
            .collect();
        call((
            0u8,
            self.dry_run,
            MANIFEST,
            applied,
            grants,
            rejected,
            refused,
        ))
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
