use super::diagnostics::uri;
use super::navigation::range;
use super::snapshot::EditorSnapshot;
use super::text::{Encoding, Position};
use hirsel_core_driver::analysis::Key;
use hirsel_core_driver::editor_cache::{Callable, Check};
use hirsel_core_driver::{CheckProduct, FileProduct};
use hirsel_core_resolve::{NameIndex, Resolution, ResolutionScratch};
use hirsel_core_syntax::{ParseMode, Span, Symbols, SyntaxFile, TokenKind, lex, parse_bytes};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) type Edits = BTreeMap<PathBuf, Vec<Edit>>;

#[derive(Clone)]
pub(super) struct Edit {
    pub(super) span: Span,
    pub(super) text: String,
}

pub(super) struct Graph {
    pub(super) index: Arc<NameIndex>,
    pub(super) base: Option<Arc<NameIndex>>,
    pub(super) files: Vec<Arc<FileProduct>>,
    pub(super) paths: BTreeMap<hirsel_core_resolve::SourceId, PathBuf>,
    pub(super) resolutions: Vec<Vec<Arc<Resolution>>>,
    pub(super) complete: bool,
    pub(super) callables: BTreeMap<hirsel_core_ids::DefPath, Callable>,
    pub(super) field_types: hirsel_core_driver::editor_cache::FieldTypes,
}

impl Graph {
    pub(super) fn complete(product: &CheckProduct, check: &Check) -> bool {
        product.index.diagnostics.is_empty()
            && product.resources.is_empty()
            && product.incomplete.is_empty()
            && product.files.len() == check.resolutions.len()
            && product
                .files
                .iter()
                .zip(&check.resolutions)
                .all(|(file, rows)| {
                    file.syntax.items.len() == rows.len()
                        && file.syntax.items.iter().all(|item| !item.has_errors)
                        && rows
                            .iter()
                            .all(|row| row.diagnostics.is_empty() && row.resource_refusal.is_none())
                })
    }

    fn validates(&self, changed: &BTreeMap<PathBuf, String>) -> bool {
        if !self.paths.values().any(|path| changed.contains_key(path)) {
            return true;
        }
        if !self.complete || (self.base.is_none() && self.index.definitions.base_len() != 0) {
            return false;
        }
        let mut symbols = self.index.symbols.as_ref().clone();
        let mut parsed = BTreeMap::<_, SyntaxFile>::new();
        for file in &self.files {
            let Some(source) = self
                .paths
                .get(&file.file)
                .and_then(|path| changed.get(path))
            else {
                continue;
            };
            // A rename would need to regenerate the source-derived declarations.
            if !file.syntax.generated_origins.is_empty() {
                return false;
            }
            let mode = if self.index.module_is_foreign(file.module) {
                ParseMode::Foreign
            } else {
                ParseMode::Source
            };
            let output = parse_bytes(source.as_bytes(), mode, &mut symbols);
            if output.resource_refusal.is_some()
                || !output.diagnostics.is_empty()
                || output.syntax.items.len() != file.syntax.items.len()
            {
                return false;
            }
            parsed.insert(file.file, output.syntax);
        }
        let files = self.files.iter().map(|file| {
            let syntax = parsed.get(&file.file).unwrap_or(&file.syntax);
            (file.module, file.file, syntax)
        });
        let mut index = if let Some(base) = &self.base {
            base.as_ref().clone()
        } else {
            let mut index = self.index.as_ref().clone();
            index.clear_editor_headers();
            index
        };
        index.symbols = Arc::new(symbols);
        for (module, source, syntax) in files.clone() {
            for (ordinal, item) in syntax.items().enumerate() {
                index.index_item(module, source, ordinal as u32, item);
            }
        }
        if let Some(core) = self.index.core {
            index.configure_core(core);
        }
        let identities = |def: &hirsel_core_resolve::Definition| {
            (def.site.module, def.site.source, def.site.item, def.kind)
        };
        if !index.diagnostics.is_empty()
            || !index.definitions.own_iter().map(identities).eq(self
                .index
                .definitions
                .own_iter()
                .map(identities))
        {
            return false;
        }
        let mut scratch = ResolutionScratch::default();
        files
            .zip(&self.resolutions)
            .all(|((module, source, syntax), before)| {
                syntax
                    .items()
                    .zip(before)
                    .enumerate()
                    .all(|(ordinal, (item, before))| {
                        let after = scratch.resolve(&index, module, source, ordinal as u32, item);
                        after.resource_refusal.is_none()
                            && after.diagnostics.is_empty()
                            && before
                                .binders
                                .iter()
                                .map(|b| (b.id, b.kind))
                                .eq(after.binders.iter().map(|b| (b.id, b.kind)))
                            && before
                                .names
                                .iter()
                                .map(|u| (u.node, u.target, u.projections))
                                .eq(after
                                    .names
                                    .iter()
                                    .map(|u| (u.node, u.target, u.projections)))
                    })
            })
    }
}

impl EditorSnapshot {
    pub(super) fn prepare_rename(
        &self,
        path: &Path,
        position: Position,
        encoding: Encoding,
    ) -> Option<Value> {
        let (_, span, name) = self.rename_target(path, position, encoding).ok()?;
        Some(json!({"range": range(self.origins.get(path)?, span, encoding)?, "placeholder": name}))
    }

    pub(super) fn rename(
        &self,
        path: &Path,
        position: Position,
        new_name: &str,
        encoding: Encoding,
    ) -> Result<Value, &'static str> {
        if !identifier(new_name) {
            return Err("The new name must be a Hirsel identifier");
        }
        let (key, _, original) = self.rename_target(path, position, encoding)?;
        let mut edits = Edits::new();
        for site in self.references.occurrences(key) {
            let source = self
                .origins
                .get(&site.path)
                .ok_or("Missing source for rename")?;
            if source.bytes.get(site.start as usize..site.end as usize) != Some(original.as_bytes())
            {
                return Err("Rename would edit a differently spelled occurrence");
            }
            edits.entry(site.path.clone()).or_default().push(Edit {
                span: site.span(),
                text: new_name.to_owned(),
            });
        }
        let mut changed = BTreeMap::new();
        for (path, edits) in &edits {
            let source = self
                .editable(path)
                .ok_or("Rename source changed or is read-only")?;
            let mut source = std::str::from_utf8(&source.bytes)
                .map_err(|_| "Rename source is invalid UTF-8")?
                .to_owned();
            let ordered = ordered_edits(edits).ok_or("Rename edits overlap")?;
            for edit in ordered.into_iter().rev() {
                source.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
            }
            changed.insert(path.clone(), source);
        }
        if !self.graphs.iter().all(|graph| graph.validates(&changed)) {
            return Err("Rename would change name resolution or shadow an active binding");
        }
        self.workspace_edit(&edits, encoding)
            .ok_or("Rename source changed")
    }

    fn has_generated_declarations(&self, path: &Path) -> bool {
        self.graphs.iter().any(|graph| {
            graph.files.iter().any(|file| {
                !file.syntax.generated_origins.is_empty()
                    && graph.paths.get(&file.file).is_some_and(|p| p == path)
            })
        })
    }

    fn rename_target(
        &self,
        path: &Path,
        position: Position,
        encoding: Encoding,
    ) -> Result<(&Key, Span, &str), &'static str> {
        let unsupported = "Rename requires a writable, unambiguous binding and complete scope";
        let (key, span) = self
            .offset(path, position, encoding)
            .and_then(|offset| self.references.at(path, offset))
            .ok_or(unsupported)?;
        let declaration = self
            .references
            .occurrences(key)
            .find(|site| site.declaration)
            .ok_or(unsupported)?;
        self.editable(&declaration.path).ok_or(unsupported)?;
        let supported = match key {
            Key::Definition(def, _) => !matches!(def.0.name.as_str(), "main" | "_"),
            Key::Binder(..) => true,
            _ => false,
        };
        if !supported
            || self.incomplete_member(&declaration.path).is_some()
            || self
                .references
                .occurrences(key)
                .any(|site| self.editable(&site.path).is_none())
            || self.graphs.iter().any(|graph| {
                graph.paths.values().any(|path| path == &declaration.path) && !graph.complete
            })
        {
            return Err(unsupported);
        }
        if self
            .references
            .occurrences(key)
            .any(|site| self.has_generated_declarations(&site.path))
        {
            return Err("Rename is not supported in files with generated declarations");
        }
        let written = self
            .origins
            .get(path)
            .and_then(|text| text.bytes.get(span.start as usize..span.end as usize))
            .and_then(|bytes| std::str::from_utf8(bytes).ok())
            .filter(|name| identifier(name))
            .ok_or(unsupported)?;
        Ok((key, span, written))
    }

    pub(super) fn workspace_edit(&self, edits: &Edits, encoding: Encoding) -> Option<Value> {
        let mut changes = Vec::new();
        for (path, edits) in edits {
            let text = self.editable(path)?;
            let version = self.inputs.overlay.get(path).map(|doc| doc.version);
            let ordered = ordered_edits(edits)?;
            let encoded = ordered
                .into_iter()
                .map(|edit| {
                    Some(json!({
                        "range": range(text, edit.span, encoding)?, "newText": edit.text,
                    }))
                })
                .collect::<Option<Vec<_>>>()?;
            changes.push(json!({
                "textDocument": {"uri": uri(path, &self.inputs.overlay), "version": version},
                "edits": encoded,
            }));
        }
        Some(json!({"documentChanges": changes}))
    }
}

fn ordered_edits(edits: &[Edit]) -> Option<Vec<&Edit>> {
    let mut ordered = edits.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|edit| (edit.span.start, edit.span.end));
    if ordered.windows(2).any(|pair| {
        pair[0].span.end > pair[1].span.start || pair[0].span.start == pair[1].span.start
    }) {
        return None;
    }
    Some(ordered)
}

fn identifier(name: &str) -> bool {
    if name == "_" {
        return false;
    }
    let lexed = lex(name, &mut Symbols::default());
    lexed.diagnostics.is_empty()
        && matches!(lexed.tokens.as_slice(), [token, eof]
            if token.kind == TokenKind::Ident && token.span.start == 0
                && token.span.end as usize == name.len() && eof.kind == TokenKind::Eof)
}
