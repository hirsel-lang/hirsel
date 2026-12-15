//! Check candidate edits against the captured request without writing them.
use super::{Applicability, Diagnostic, Fix, apply, source_name};
use crate::checked::{CheckReuse, Checked, RejectedCheck};
use crate::parse_cache::ParseCache;
use crate::{CheckProduct, CheckRequest, Driver, Meter, working_sets};
use bytes::Bytes;
use hirsel_core_ids::{input_watch, published};
use hirsel_core_resolve::ModulePath;
use hirsel_pkg::package_dir::MANIFEST;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

pub struct Budget<'a> {
    pub probes: usize,
    pub obsolete: &'a dyn Fn() -> bool,
    pub pass: Pass,
}

#[derive(Clone, Copy)]
pub enum Pass {
    All,
    Candidates,
    Singles,
}

/// The fix command and editor compare the same diagnostic rows before and
/// after an edit. Authority refusal can retain a product on the error path.
pub fn product(checked: &io::Result<Checked>) -> Option<&CheckProduct> {
    match checked {
        Ok(Checked::Product(product, _)) => Some(product),
        Err(error) => rejected(error).map(|refusal| refusal.product.as_ref()),
        _ => None,
    }
}

fn rejected(error: &io::Error) -> Option<&RejectedCheck> {
    error.get_ref()?.downcast_ref()
}

pub fn rows(product: &CheckProduct) -> io::Result<Vec<Diagnostic>> {
    diagnostic_rows(product, true)
}

fn diagnostic_rows(product: &CheckProduct, fixes: bool) -> io::Result<Vec<Diagnostic>> {
    let mut rows = product.all_machine_diagnostics_with_fixes(fixes)?;
    rows.extend(
        product
            .authority_violations()
            .iter()
            .map(|row| row.to_diagnostic()),
    );
    Ok(rows)
}

impl Driver {
    pub fn verify(
        &mut self,
        base: &CheckRequest,
        product: &CheckProduct,
        rows: &mut [Diagnostic],
        parse: Option<&ParseCache>,
        budget: &mut Budget<'_>,
    ) -> io::Result<()> {
        if product.check_store.is_none() {
            return Ok(());
        }
        let mut candidates = rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                let single = row.fixes.len() == 1;
                let wanted = match budget.pass {
                    Pass::All => true,
                    Pass::Candidates => !single,
                    Pass::Singles => single,
                };
                wanted
                    && row
                        .fixes
                        .iter()
                        .any(|fix| fix.applicability == Applicability::Maybe)
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        candidates.sort_by(|&a, &b| {
            let (a, b) = (&rows[a], &rows[b]);
            (a.fixes.len() == 1)
                .cmp(&(b.fixes.len() == 1))
                .then_with(|| apply::compare_rows(a, b))
        });
        if candidates.is_empty() || budget.probes == 0 || (budget.obsolete)() {
            return Ok(());
        }
        let inputs = Inputs::of(base.clone(), product);
        let files = inputs.files()?;
        let mut verified = Vec::new();
        'rows: for row in candidates {
            for (index, fix) in rows[row].fixes.iter().enumerate() {
                if fix.applicability != Applicability::Maybe || fix.verified.is_some() {
                    continue;
                }
                if budget.probes == 0 || (budget.obsolete)() {
                    break 'rows;
                }
                let Ok(edited) = apply::resolve(fix, |module| files.locate(module)) else {
                    continue;
                };
                let Some(candidate) = inputs.edited(
                    edited
                        .into_iter()
                        .map(|(module, edits)| {
                            let text = apply::splice(files.text(&module), &edits);
                            (module, text)
                        })
                        .collect(),
                ) else {
                    continue;
                };
                budget.probes -= 1;
                let _probe = crate::meter::trace::span("fix probe");
                let Some(checked) = self.probe(&candidate, product, parse) else {
                    continue;
                };
                if (budget.obsolete)() {
                    continue;
                }
                let Some(after) = self::product(&checked)
                    .and_then(|product| diagnostic_rows(product, false).ok())
                else {
                    continue;
                };
                let verdict = apply::verdict(rows, &after, &rows[row], fix);
                verified.push((row, index, verdict));
            }
        }
        if !(budget.obsolete)() {
            for (row, index, verdict) in verified {
                rows[row].fixes[index].verified = Some(verdict);
            }
        }
        Ok(())
    }

    /// Check `inputs` against `product`'s store without touching it, the
    /// files on disk or the published state. `None` when the check cannot
    /// say what the candidate's diagnostics are.
    pub fn probe(
        &mut self,
        inputs: &Inputs,
        product: &CheckProduct,
        parse: Option<&ParseCache>,
    ) -> Option<io::Result<Checked>> {
        let overlay = product.check_store.as_ref()?.overlay();
        let checked = working_sets::probe(|| {
            input_watch::without(|| {
                published::catch_io(|| {
                    self.check_inner::<false>(
                        inputs.request.clone(),
                        &mut Meter::new(false),
                        None,
                        product.authority_report,
                        &[],
                        None,
                        CheckReuse::Probe {
                            store: overlay.clone(),
                            prepared: product.prepared_image,
                            parse,
                            manifest: inputs.manifest.clone(),
                        },
                    )
                })
            })
        });
        if overlay.overlay_damaged() {
            return None;
        }
        let checked = match checked {
            Ok(Checked::Product(product, key)) => Ok(Checked::Product(product, key)),
            Ok(_) => return None,
            Err(error) => match rejected(&error) {
                Some(refusal) if !refusal.product.authority_violations().is_empty() => Err(error),
                _ => return None,
            },
        };
        let product = self::product(&checked)?;
        if product.comptime_resource_stop
            || product
                .image
                .as_ref()
                .is_some_and(|image| image.probe_damaged())
        {
            return None;
        }
        Some(checked)
    }
}

/// The files one check read: the captured request and the manifest its
/// grants were checked against.
#[derive(Clone)]
pub struct Inputs {
    pub request: CheckRequest,
    pub manifest: Option<(PathBuf, Bytes)>,
}

impl Inputs {
    /// The inputs `product` was checked from, with `request` its captured request.
    pub fn of(request: CheckRequest, product: &CheckProduct) -> Self {
        Self {
            request,
            manifest: product.manifest_file.clone(),
        }
    }

    /// Each file by the module name a fix edit uses.
    pub fn files(&self) -> io::Result<Files<'_>> {
        let mut files = BTreeMap::new();
        for package in &self.request.inputs.packages {
            for source in &package.sources {
                let Some(capture) = &source.captured else {
                    return Err(io::Error::other(
                        "fix verification requires captured sources",
                    ));
                };
                let module = ModulePath {
                    package: package.package.clone(),
                    modules: source.modules.clone(),
                };
                let name = source_name(
                    source.name(self.request.manifest.as_deref())?.as_deref(),
                    &module,
                );
                let file = File {
                    path: &source.file,
                    on_disk: capture.on_disk,
                    text: &capture.bytes,
                };
                files
                    .entry(name)
                    .and_modify(|file| *file = None)
                    .or_insert(Some(file));
            }
        }
        if let Some((path, bytes)) = &self.manifest {
            files.insert(
                MANIFEST.to_owned(),
                Some(File {
                    path,
                    on_disk: true,
                    text: bytes,
                }),
            );
        }
        Ok(Files(files))
    }

    /// These inputs with each named file's text replaced. `None` when a name
    /// is not one file of the inputs.
    pub fn edited(&self, texts: BTreeMap<String, Vec<u8>>) -> Option<Self> {
        let mut names = BTreeMap::new();
        for (i, package) in self.request.inputs.packages.iter().enumerate() {
            for (j, source) in package.sources.iter().enumerate() {
                let module = ModulePath {
                    package: package.package.clone(),
                    modules: source.modules.clone(),
                };
                let name = source_name(
                    source
                        .name(self.request.manifest.as_deref())
                        .ok()?
                        .as_deref(),
                    &module,
                );
                names
                    .entry(name)
                    .and_modify(|file| *file = None)
                    .or_insert(Some((i, j)));
            }
        }
        let mut edited = self.clone();
        for (name, text) in texts {
            if name == MANIFEST {
                edited.manifest.as_mut()?.1 = text.into();
                continue;
            }
            let (package, file) = (*names.get(&name)?)?;
            edited.request.inputs.packages[package].sources[file]
                .captured
                .as_mut()?
                .bytes = text.into();
        }
        Some(edited)
    }
}

pub struct File<'a> {
    pub path: &'a Path,
    /// Whether the check read the file from disk, where a fix may write it.
    pub on_disk: bool,
    pub text: &'a [u8],
}

/// The files of [`Inputs`] by module name; a name two files share names neither.
pub struct Files<'a>(BTreeMap<String, Option<File<'a>>>);

impl<'a> Files<'a> {
    pub fn get(&self, module: &str) -> Option<&File<'a>> {
        self.0.get(module)?.as_ref()
    }

    /// The files the check read from disk.
    pub fn on_disk(&self) -> impl Iterator<Item = (&str, &File<'a>)> {
        self.0.iter().filter_map(|(module, file)| {
            file.as_ref()
                .filter(|file| file.on_disk)
                .map(|file| (module.as_str(), file))
        })
    }

    fn locate(&self, module: &str) -> apply::Located<'a, String> {
        let file = self.get(module).ok_or(apply::Reason::Unavailable)?;
        Ok((module.to_owned(), file.text))
    }

    fn text(&self, module: &str) -> &'a [u8] {
        self.get(module).map_or(&[], |file| file.text)
    }
}
