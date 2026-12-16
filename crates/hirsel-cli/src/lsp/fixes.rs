use super::diagnostics::{InputOrigins, uri};
use super::documents::{Encoding, file_path};
use super::navigation::project;
use super::rename::{Edit, Edits};
use super::snapshot::EditorSnapshot;
use hirsel_core_driver::diagnostics::{Applicability, apply, source_name, verify};
use hirsel_core_driver::editor_cache::Cache;
use hirsel_core_driver::{CheckProduct, CheckRequest, Driver};
use hirsel_core_syntax::Span;
use hirsel_envelope::Verified;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn preview(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let short: String = text.chars().take(40).collect();
    let suffix = if short.len() < text.len() { "…" } else { "" };
    format!("{short:?}{suffix}")
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct OfferId(pub usize, pub usize, pub usize);

pub(super) type Verdicts = BTreeMap<OfferId, (Verified, bool)>;

pub(super) struct Proposals {
    pub(super) graph: usize,
    pub(super) request: CheckRequest,
    pub(super) product: Arc<CheckProduct>,
}

pub(super) struct Offer {
    id: OfferId,
    primary: Span,
    code: String,
    message: String,
    preview: (String, String, usize, Option<String>),
    applicability: Applicability,
    edits: Edits,
}

impl EditorSnapshot {
    pub(super) fn collect_fixes(
        &mut self,
        product: &CheckProduct,
        origins: &InputOrigins,
        wanted: &BTreeSet<PathBuf>,
    ) -> bool {
        let mut has_maybe = false;
        let mut names = BTreeMap::new();
        let mut sources = BTreeMap::new();
        for file in &product.files {
            let module = product.index.module_path(file.module);
            let name = source_name(file.name.as_deref(), &module);
            let origin = origins.get(&(module.package, name.clone()));
            names
                .entry(name)
                .and_modify(|entry| *entry = None)
                .or_insert(origin);
            if let Some(origin) = origin {
                sources.insert(file.file, origin);
            }
        }
        for (row, refusal) in product.diagnostics.iter().enumerate() {
            let Some(origin) = refusal
                .primary
                .source
                .and_then(|source| sources.get(&source))
            else {
                continue;
            };
            if !wanted.contains(&origin.path) || self.immutable.contains(&origin.path) {
                continue;
            }
            let Ok(diagnostics) = product.diagnostics_for([refusal]) else {
                continue;
            };
            for diagnostic in diagnostics {
                let Some(primary) = diagnostic.primary.as_ref().map(|site| Span {
                    start: site.span.start,
                    end: site.span.end,
                }) else {
                    continue;
                };
                if !fits(origin.text.bytes.as_ref(), primary) {
                    continue;
                }
                for (index, fix) in diagnostic.fixes.into_iter().enumerate() {
                    let Some(first) = fix.edits.first() else {
                        continue;
                    };
                    let Ok(files) = apply::resolve(&fix, |module| {
                        let target = names
                            .get(module)
                            .copied()
                            .flatten()
                            .filter(|target| !self.immutable.contains(&target.path))
                            .ok_or(apply::Reason::Unavailable)?;
                        Ok((&target.path, target.text.bytes.as_ref()))
                    }) else {
                        continue;
                    };
                    let mut edits = Edits::new();
                    for (path, changes) in files {
                        let target = edits.entry(path.clone()).or_default();
                        for change in changes {
                            let span = Span {
                                start: change.span.start,
                                end: change.span.end,
                            };
                            target.push(Edit {
                                span,
                                text: change.text.clone(),
                            });
                        }
                    }
                    has_maybe |= fix.applicability == Applicability::Maybe;
                    self.fixes
                        .entry(origin.path.clone())
                        .or_default()
                        .push(Offer {
                            id: OfferId(self.graphs.len(), row, index),
                            primary,
                            code: diagnostic.rule.clone().unwrap_or_default(),
                            message: diagnostic.message.clone(),
                            preview: (
                                preview(&first.old),
                                preview(&first.text),
                                fix.edits.len(),
                                fix.signature,
                            ),
                            applicability: fix.applicability,
                            edits,
                        });
                }
            }
        }
        has_maybe
    }
}

pub(super) fn verify(
    proposals: Vec<Proposals>,
    driver: &mut Driver,
    cache: &Cache,
    obsolete: impl Fn() -> bool,
) -> Verdicts {
    let mut verdicts = Verdicts::new();
    let mut budget = verify::Budget {
        probes: 16,
        obsolete: &obsolete,
        pass: verify::Pass::Candidates,
    };
    let mut work = proposals
        .into_iter()
        .take_while(|_| !obsolete())
        .map(|proposal| {
            let rows = verify::rows(&proposal.product);
            (proposal, rows)
        })
        .collect::<Vec<_>>();
    for pass in [verify::Pass::Candidates, verify::Pass::Singles] {
        budget.pass = pass;
        for (proposal, rows) in &mut work {
            if budget.probes == 0 || obsolete() {
                break;
            }
            if let Ok(rows) = rows {
                let _ = driver.verify(
                    &proposal.request,
                    &proposal.product,
                    rows,
                    Some(cache.parse_cache()),
                    &mut budget,
                );
            }
        }
    }
    if obsolete() {
        return verdicts;
    }
    for (proposal, rows) in work {
        let Ok(rows) = rows else { continue };
        for (row, diagnostic) in rows.into_iter().enumerate() {
            let sole = apply::sole_clean(&diagnostic.fixes);
            for (index, fix) in diagnostic.fixes.iter().enumerate() {
                if let Some(verdict) = &fix.verified {
                    let preferred = sole.is_some_and(|chosen| std::ptr::eq(chosen, fix));
                    verdicts.insert(
                        OfferId(proposal.graph, row, index),
                        (verdict.clone(), preferred),
                    );
                }
            }
        }
    }
    verdicts
}

fn fits(bytes: &[u8], span: Span) -> bool {
    std::str::from_utf8(bytes)
        .is_ok_and(|text| text.get(span.start as usize..span.end as usize).is_some())
}

impl EditorSnapshot {
    pub(super) fn code_actions(
        &self,
        path: &Path,
        requested: Span,
        context: &Value,
        encoding: Encoding,
        defer_edits: bool,
    ) -> Vec<Value> {
        let Some(offers) = self.fixes.get(path) else {
            return Vec::new();
        };
        let only = context["only"]
            .as_array()
            .map(|kinds| kinds.iter().filter_map(Value::as_str).collect::<Vec<_>>());
        let requested_rows = context["diagnostics"]
            .as_array()
            .filter(|rows| !rows.is_empty());
        let mut files = BTreeMap::new();
        let mut diagnostics = Vec::new();
        let mut facts = Vec::new();
        for (index, offer) in offers.iter().enumerate() {
            let Some(diagnostic) = self
                .diagnostics
                .iter()
                .find(|d| d.matches_offer(path, offer.primary, &offer.code, &offer.message))
                .and_then(|d| d.lsp(self, encoding))
            else {
                continue;
            };
            let matches = requested_rows.is_none_or(|rows| {
                rows.iter().any(|row| {
                    ["data", "range", "code", "message"]
                        .iter()
                        .all(|key| row[key] == diagnostic[key])
                })
            });
            diagnostics.push((index, diagnostic));
            let verdict = self.verdicts.get(&offer.id).map(|(v, sole)| {
                (
                    v.clean(),
                    *sole,
                    v.introduced.first().map(|d| d.rule.as_deref()),
                )
            });
            let edits = offer
                .edits
                .iter()
                .map(|(target, changes)| {
                    let next = files.len();
                    let file = *files.entry(target).or_insert(next);
                    let spans = changes
                        .iter()
                        .map(|e| (u64::from(e.span.start), u64::from(e.span.end)))
                        .collect::<Vec<_>>();
                    (
                        file,
                        self.inputs.overlay.contains_key(target),
                        self.inputs.owns(target),
                        spans,
                    )
                })
                .collect::<Vec<_>>();
            facts.push((
                u64::from(offer.primary.start),
                u64::from(offer.primary.end),
                matches,
                offer.applicability == Applicability::Safe,
                &offer.code,
                &offer.preview,
                verdict,
                edits,
            ));
        }
        type Plan = (Vec<(usize, String, bool)>, Option<(String, Vec<usize>)>);
        let Some((quick, combined)): Option<Plan> = project((
            6u8,
            only,
            u64::from(requested.start),
            u64::from(requested.end),
            defer_edits,
            facts,
        )) else {
            return Vec::new();
        };
        let mut actions = quick
            .into_iter()
            .filter_map(|(row, title, preferred)| {
                let (index, diagnostic) = &diagnostics[row];
                let offer = &offers[*index];
                let mut action = json!({
                    "title": title, "kind": "quickfix", "diagnostics": [diagnostic],
                    "isPreferred": preferred, "data": {"applicability": offer.applicability},
                });
                if let Some((verdict, _)) = self.verdicts.get(&offer.id) {
                    action["data"]["verified"] = json!(verdict);
                }
                if defer_edits {
                    action["data"]["fix"] = json!({
                        "uri": uri(path, &self.inputs.overlay), "index": index,
                        "generation": self.inputs.generation,
                    });
                } else {
                    action["edit"] = self.workspace_edit(&offer.edits, encoding)?;
                }
                Some(action)
            })
            .collect::<Vec<_>>();
        if let Some((title, rows)) = combined {
            let mut edits = Edits::new();
            let mut selected = Vec::new();
            for row in rows {
                let (index, diagnostic) = &diagnostics[row];
                selected.push(diagnostic);
                for (target, changes) in &offers[*index].edits {
                    edits
                        .entry(target.clone())
                        .or_default()
                        .extend(changes.iter().cloned());
                }
            }
            if let Some(edit) = self.workspace_edit(&edits, encoding) {
                actions.push(json!({
                    "title": title, "kind": "source.fixAll", "diagnostics": selected, "edit": edit,
                }));
            }
        }
        actions
    }

    pub(super) fn resolve_code_action(&self, action: &Value, encoding: Encoding) -> Option<Value> {
        let data = action.pointer("/data/fix")?;
        if data["generation"].as_u64()? != self.inputs.generation {
            return None;
        }
        let path = file_path(data["uri"].as_str()?)?;
        let index = usize::try_from(data["index"].as_u64()?).ok()?;
        let offer = self.fixes.get(&path)?.get(index)?;
        let mut action = action.clone();
        action["edit"] = self.workspace_edit(&offer.edits, encoding)?;
        Some(action)
    }
}
