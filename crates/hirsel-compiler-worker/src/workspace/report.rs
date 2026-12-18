use super::*;
use hirsel_core_check::CheckProduct;
use hirsel_core_check::diagnostics::{Diagnostic, Fix, SecondaryRole, apply, verify};
use hirsel_core_resolve::Site;

fn span(out: &mut Reply, file: &str, positions: [usize; 4]) -> Result<(), Refusal> {
    out.text(file)?;
    for value in positions {
        out.write(&(value as u64).to_le_bytes())?;
    }
    Ok(())
}

pub(super) fn unavailable(out: &mut Reply, dir: &str, error: &str) -> Result<(), Refusal> {
    out.write(&[2])?;
    out.text(error)?;
    let mut report = empty(out.limit);
    report.write(&0u64.to_le_bytes())?;
    report.count(1)?;
    report.text("workspace")?;
    span(&mut report, &format!("{dir}/{MANIFEST}"), [1; 4])?;
    report.text(error)?;
    report.optional(None)?;
    report.optional(None)?;
    report.count(0)?;
    report.count(0)?;
    report.count(1)?;
    report.write(&[0, 1])?;
    origin(&mut report, &format!("{dir}/{MANIFEST}"), 0, 0)?;
    report.count(0)?;
    report.optional(None)?;
    report.count(0)?;
    report.write(&[0])?;
    report.count(0)?;
    out.count(report.bytes.len())?;
    out.write(&report.bytes)?;
    out.write(&[0; 12])
}

fn origin(out: &mut Reply, path: &str, start: u32, end: u32) -> Result<(), Refusal> {
    out.text(path)?;
    out.write(&u64::from(start).to_le_bytes())?;
    out.write(&u64::from(end).to_le_bytes())
}

/// Sites as snapshot paths and byte spans. A site outside the supplied member
/// files carries its text, as the LSP materializes installed sources.
struct Origins<'a> {
    product: &'a hirsel_core_check::CheckProduct,
    rename: &'a dyn Fn(&str) -> String,
    snapshot: &'a BTreeSet<String>,
    sources: BTreeMap<String, (String, Vec<u8>)>,
}

impl Origins<'_> {
    fn locate(&mut self, site: &Site) -> Result<Option<(String, u32, u32)>, Refusal> {
        let product = self.product;
        let Some(id) = site.source else {
            return Ok(None);
        };
        let own = product.files.iter().find(|f| f.file == id);
        if own.is_none() && product.image.is_none() {
            return Ok(None);
        }
        let located = product.source_site(site).map_err(internal)?;
        let path = (self.rename)(&located.module);
        if (!self.snapshot.contains(&path) || path.starts_with('@'))
            && !self.sources.contains_key(&path)
        {
            let text = match own {
                Some(file) => product.source_bytes(file).to_vec(),
                None => {
                    let image = product.image.as_ref().unwrap();
                    image.source_file(id).map_err(internal)?.1.into_bytes()
                }
            };
            let package = &product.index.module_path(site.module).package;
            let package = format!("{}@{}", package.name, package.version);
            self.sources.insert(path.clone(), (package, text));
        }
        Ok(Some((path, located.span.start, located.span.end)))
    }

    fn write(&mut self, out: &mut Reply, site: &Site) -> Result<(), Refusal> {
        match self.locate(site)? {
            Some((path, start, end)) => {
                out.write(&[1])?;
                origin(out, &path, start, end)
            }
            None => out.write(&[0]),
        }
    }

    fn cause(
        &mut self,
        causes: &mut Reply,
        site: &Site,
        role: SecondaryRole,
        label: &str,
    ) -> Result<usize, Refusal> {
        let Some((path, start, end)) = self.locate(site)? else {
            return Ok(0);
        };
        origin(causes, &path, start, end)?;
        causes.write(&[match role {
            SecondaryRole::ConflictsHere => 0,
            SecondaryRole::DeclaredHere => 1,
            _ => 2,
        }])?;
        causes.text(label)?;
        Ok(1)
    }
}

/// One fact row for each report row, then the sources the facts name.
fn facts(
    product: &hirsel_core_check::CheckProduct,
    out: &mut Reply,
    rename: &dyn Fn(&str) -> String,
    snapshot: &BTreeSet<String>,
    rows: &[Diagnostic],
) -> Result<(), Refusal> {
    let mut origins = Origins {
        product,
        rename,
        snapshot,
        sources: BTreeMap::new(),
    };
    out.count(rows.len())?;
    let mut fixes = rows.iter().map(|row| row.fixes.as_slice());
    for row in &product.diagnostics {
        let (sites, comparison) = product.diagnostic_sites(row).map_err(internal)?;
        out.write(&[0])?;
        origins.write(out, &row.primary)?;
        let mut causes = empty(out.limit);
        let mut located = 0;
        let mut secondary = Vec::with_capacity(sites.len());
        for (site, role, label) in sites {
            let shown = label.clone().unwrap_or_else(|| role.label().into());
            located += origins.cause(&mut causes, &site, role, &shown)?;
            let at = product.source_site(&site).map_err(internal)?;
            secondary.push(serde_json::json!({"site": at, "role": role, "label": label}));
        }
        out.count(located)?;
        out.write(&causes.bytes)?;
        let primary = product.source_site(&row.primary).map_err(internal)?;
        let data = serde_json::json!({"primary": primary, "rule": row.rule, "secondary": secondary,
            "comparison": comparison, "declared": row.declared, "required": row.required});
        out.optional(Some(&data.to_string()))?;
        offers(out, rename, fixes.next().unwrap_or_default())?;
    }
    for row in &product.resources {
        out.write(&[2])?;
        origins.write(out, &row.primary)?;
        out.count(0)?;
        out.optional(None)?;
        offers(out, rename, fixes.next().unwrap_or_default())?;
    }
    for gap in &product.incomplete {
        out.write(&[1])?;
        origins.write(out, &gap.primary)?;
        let mut causes = empty(out.limit);
        let mut located = 0;
        let role = SecondaryRole::DerivedHere;
        for site in &gap.causal {
            located += origins.cause(&mut causes, site, role, role.label())?;
        }
        out.count(located)?;
        out.write(&causes.bytes)?;
        out.optional(None)?;
        offers(out, rename, fixes.next().unwrap_or_default())?;
    }
    out.count(origins.sources.len())?;
    for (path, (package, text)) in &origins.sources {
        out.text(path)?;
        out.text(package)?;
        out.text(&hirsel_core_ids::ContentHash::of_bytes(text).to_string())?;
        out.count(text.len())?;
        out.write(text)?;
    }
    Ok(())
}

/// Each fix's edits as origins, its signature and probe verdict, then the
/// sole clean fix of the row.
fn offers(out: &mut Reply, rename: &dyn Fn(&str) -> String, fixes: &[Fix]) -> Result<(), Refusal> {
    out.count(fixes.len())?;
    for fix in fixes {
        out.count(fix.edits.len())?;
        for edit in &fix.edits {
            origin(out, &rename(&edit.module), edit.span.start, edit.span.end)?;
        }
        out.optional(fix.signature.as_deref())?;
        let Some(verdict) = &fix.verified else {
            out.write(&[0])?;
            continue;
        };
        out.write(&[1, u8::from(verdict.answered)])?;
        out.count(verdict.introduced.len())?;
        for row in &verdict.introduced {
            out.text(row.rule.as_deref().unwrap_or_default())?;
            out.text(&row.message)?;
        }
    }
    let sole = apply::sole_clean(fixes);
    match fixes
        .iter()
        .position(|fix| sole.is_some_and(|sole| std::ptr::eq(sole, fix)))
    {
        None => out.write(&[0]),
        Some(index) => {
            out.write(&[1])?;
            out.write(&(index as u64).to_le_bytes())
        }
    }
}

/// Probes a member's rows in the editor's verification order.
pub(super) type Probe<'a> = dyn FnMut(&CheckProduct, &mut [Diagnostic]) + 'a;

pub(super) fn report(
    product: &CheckProduct,
    out: &mut Reply,
    rename: &dyn Fn(&str) -> String,
    snapshot: &BTreeSet<String>,
    probe: &mut Probe<'_>,
) -> Result<(), Refusal> {
    use hirsel_core_check::Applicability;
    let mut diagnostics = verify::rows(product).map_err(internal)?;
    probe(product, &mut diagnostics);
    let refusals = product.diagnostics.len();
    let gaps = refusals + product.incomplete.len();
    diagnostics.truncate(gaps + product.resources.len());
    let resources = diagnostics.split_off(gaps);
    let incomplete = diagnostics.split_off(refusals);
    diagnostics.extend(resources);
    diagnostics.extend(incomplete);
    out.write(&0u64.to_le_bytes())?;
    out.count(diagnostics.len())?;
    for row in &diagnostics {
        out.text(row.rule.as_deref().unwrap_or("workspace"))?;
        if let Some(primary) = &row.primary {
            let (path, positions) = crate::module::span(product, primary);
            span(out, path, positions)?;
        } else {
            span(out, MANIFEST, [1; 4])?;
        }
        out.text(&row.message)?;
        out.optional(row.declared.as_deref())?;
        out.optional(row.required.as_deref())?;
        out.count(row.secondary.len())?;
        for related in &row.secondary {
            let (path, positions) = crate::module::span(product, &related.site);
            span(out, path, positions)?;
            out.text(related.role.label())?;
        }
        out.count(row.fixes.len())?;
        for fix in &row.fixes {
            out.write(&[match fix.applicability {
                Applicability::Safe => 0,
                Applicability::Maybe => 1,
                Applicability::Placeholder => 2,
            }])?;
            out.count(fix.edits.len())?;
            for edit in &fix.edits {
                span(
                    out,
                    &edit.module,
                    product
                        .span_positions(&edit.module, edit.span)
                        .unwrap_or_default(),
                )?;
                out.text(&edit.text)?;
            }
        }
    }
    facts(product, out, rename, snapshot, &diagnostics)
}
