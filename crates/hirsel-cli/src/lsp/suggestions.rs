use super::documents::{Encoding, Position};
use super::navigation::{cursor_tokens, project, range};
use super::rename::Graph;
use super::scope::{expected, lexical_scope};
use super::snapshot::EditorSnapshot;
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{DefinitionId, DefinitionKind, ModuleId, Namespace};
use hirsel_core_syntax::{Span, Symbol, Token, TokenKind};
use serde_json::{Value, json};
use std::path::Path;

enum Info<'a> {
    Definition(DefinitionId),
    Type(Option<&'a str>),
}

#[derive(serde::Serialize)]
struct Candidate<'a>(&'a str, &'static str, bool, #[serde(skip)] Info<'a>);

struct Query<'a> {
    graph: &'a Graph,
    module: ModuleId,
    namespace: Namespace,
    rows: Vec<Candidate<'a>>,
}

impl EditorSnapshot {
    pub(super) fn complete(
        &self,
        path: &Path,
        position: Position,
        encoding: Encoding,
    ) -> Option<Value> {
        let text = self.origins.get(path)?;
        let offset = self.offset(path, position, encoding)?;
        let &(graph_id, file_id) = self.graph_sources.get(path)?;
        let graph = &self.graphs[graph_id];
        let index = &graph.index;
        let file = &graph.files[file_id];
        let source = std::str::from_utf8(&text.bytes).ok()?;
        let tokens = &file.syntax.tree.tokens;
        let split = tokens.partition_point(|token| token.span.start < offset);
        // Keep the receiver, dot and partial name, plus any preceding path.
        let first = tokens[..split.saturating_sub(3)]
            .iter()
            .rposition(|t| !matches!(t.kind, TokenKind::Ident | TokenKind::Dot))
            .map_or(0, |i| i + 1);
        let tokens = &tokens[first..tokens.len().min(split + 1)];
        type Cursor = (usize, usize, Option<(usize, usize)>);
        let (start, end, receiver): Cursor =
            project((7u8, offset as usize, cursor_tokens(tokens)))?;
        let prefix = source.get(start..offset as usize)?;
        let span = Span {
            start: start.try_into().ok()?,
            end: end.try_into().ok()?,
        };
        let owner = file
            .syntax
            .items()
            .enumerate()
            .find(|(_, item)| item.file_offset <= span.start && span.start <= item.range.end);
        let scope = owner.and_then(|(i, item)| lexical_scope(graph, file_id, i, item, span));
        let namespace = scope.as_ref().map_or(Namespace::Value, |s| s.namespace);
        let mut query = Query {
            graph,
            module: file.module,
            namespace,
            rows: Vec::new(),
        };
        let facts = self.completion_types.get(path);
        if let Some((head, dot)) = receiver {
            let path = tokens.get(head..dot)?;
            let receiver = path.last()?;
            let segments = path
                .iter()
                .step_by(2)
                .map(|t: &Token| source.get(t.span.start as usize..t.span.end as usize))
                .collect::<Option<Vec<_>>>()?;
            let name = *segments.first()?;
            let binder = scope
                .as_ref()
                .and_then(|s| s.binders.iter().find(|(n, _)| n == name));
            let exact = (path[0].span.start, receiver.span.end);
            let resolved = facts.and_then(|f| {
                f.nominal.get(&exact).or_else(|| {
                    if receiver.kind == TokenKind::Ident {
                        return None;
                    }
                    f.nominal
                        .iter()
                        .find(|&(&(start, end), _)| {
                            end == receiver.span.end && start <= receiver.span.start
                        })
                        .map(|(_, ty)| ty)
                })
            });
            if let Some(ty) = resolved {
                query.members(ty, false);
            } else if let Some((_, at)) = binder {
                let mut nominal = facts.and_then(|f| f.nominal.get(at));
                if nominal.is_none() {
                    let (ordinal, item) = owner?;
                    let id = index.item_definition(file.module, file.file, ordinal as u32, item)?;
                    nominal = graph
                        .callables
                        .get(&index.definition_path(id))
                        .and_then(|call| call.parameters.iter().find(|(p, _)| p == name))
                        .and_then(|(_, ty)| ty.as_ref());
                }
                for &field in &segments[1..] {
                    nominal = nominal.and_then(|ty| {
                        graph
                            .field_types
                            .get(&(ty.clone(), field.to_owned()))?
                            .1
                            .as_ref()
                    });
                }
                if let Some(ty) = nominal {
                    query.members(ty, false);
                }
            } else if receiver.kind == TokenKind::Ident {
                if let Some(module) = index.qualified_module(file.module, segments.iter().copied())
                {
                    query.module(module, true);
                } else if let Some(ty) = query.named_type(&segments) {
                    query.members(&ty, true);
                }
            }
        } else {
            query.module(file.module, false);
            for i in 0..index.symbols.len() {
                let symbol = Symbol(i as u32);
                let name = index.symbols.text(symbol);
                if namespace == Namespace::Type && hirsel_core_resolve::builtin(symbol) {
                    query
                        .rows
                        .push(Candidate(name, "type", true, Info::Type(None)));
                }
                if let Some(id) = index.prelude(symbol, namespace, false) {
                    query.definition(name, id);
                }
                if index.module_head(file.module, symbol).is_some() {
                    query
                        .rows
                        .push(Candidate(name, "module", false, Info::Type(None)));
                }
            }
            if let (Some(scope), Some((ordinal, item))) = (&scope, owner) {
                for (name, at) in &scope.binders {
                    let shown = facts.and_then(|f| f.shown.get(at)).map(AsRef::as_ref);
                    query
                        .rows
                        .push(Candidate(name, "local", false, Info::Type(shown)));
                }
                if namespace == Namespace::Value
                    && let Some(ty) = expected(graph, file_id, ordinal, item, span.start)
                {
                    query.members(ty, true);
                }
            }
        }
        let edit_range = range(text, span, encoding)?;
        let selected: Vec<(usize, u8, String)> = project((8u8, prefix, &query.rows))?;
        let mut items = Vec::with_capacity(selected.len());
        for (row, kind, sort) in selected {
            let Candidate(name, _, _, info) = query.rows.get(row)?;
            let mut item = json!({"label": name, "kind": kind, "sortText": sort,
                "textEdit": {"range": edit_range, "newText": name}});
            match info {
                Info::Type(Some(ty)) => item["detail"] = json!(ty),
                Info::Type(None) => (),
                Info::Definition(id) => query.describe(*id, &mut item),
            }
            items.push(item);
        }
        Some(Value::Array(items))
    }
}

impl<'a> Query<'a> {
    fn definition(&mut self, name: &'a str, id: DefinitionId) {
        let def = self.graph.index.get(id);
        let role = match def.kind {
            DefinitionKind::Function => "function",
            DefinitionKind::Constant => "constant",
            DefinitionKind::Type => "type",
            DefinitionKind::Clone => return,
        };
        self.rows.push(Candidate(
            name,
            role,
            def.site.module != self.module,
            Info::Definition(id),
        ));
    }

    fn describe(&self, id: DefinitionId, label: &mut Value) {
        let def = self.graph.index.get(id);
        if let Some(source) = def.site.source
            && let Some(file) = self.graph.files.iter().find(|file| file.file == source)
            && def.site.item < file.syntax.items.len() as u32
        {
            let item = file.syntax.item(def.site.item as usize);
            label["detail"] = json!(hirsel_core_driver::diagnostics::interface::signature(
                item, def.kind, def.opaque
            ));
            if let Some(doc) = hirsel_core_driver::diagnostics::interface::doc_comment(item) {
                label["documentation"] = json!({"kind": "markdown", "value": doc});
            }
        }
    }

    fn module(&mut self, target: ModuleId, qualified: bool) {
        let index = &self.graph.index;
        for name in index.member_names_in(target) {
            let id = if qualified {
                let mut candidates =
                    index.members_named(self.module, target, name, self.namespace, false);
                let one = candidates.next();
                if candidates.next().is_some() {
                    continue;
                }
                one
            } else {
                index.member(target, name, self.namespace, false)
            };
            if let Some(id) = id.filter(|id| index.visible_from(index.get(*id), self.module)) {
                self.definition(index.symbols.text(name), id);
            }
        }
        if qualified {
            for child in index.child_names(target) {
                let name = index.symbols.text(child);
                self.rows
                    .push(Candidate(name, "module", true, Info::Type(None)));
            }
        }
    }

    fn named_type(&self, segments: &[&str]) -> Option<DefPath> {
        let (last, qualifier) = segments.split_last()?;
        let index = &self.graph.index;
        let name = index.symbols.find(last)?;
        let id = if qualifier.is_empty() {
            index
                .member(self.module, name, Namespace::Type, false)
                .or_else(|| index.prelude(name, Namespace::Type, false))?
        } else {
            let module = index.qualified_module(self.module, qualifier.iter().copied())?;
            let mut defs = index.members_named(self.module, module, name, Namespace::Type, false);
            let first = defs.next()?;
            if defs.next().is_some() {
                return None;
            }
            first
        };
        index
            .visible_from(index.get(id), self.module)
            .then(|| index.definition_path(id))
    }

    fn members(&mut self, ty: &DefPath, variants: bool) {
        let index = &self.graph.index;
        let Some(id) = index
            .module_at(&ty.0.package, &ty.0.modules)
            .and_then(|module| index.definition(module, index.symbols.find(&ty.0.name)?))
        else {
            return;
        };
        let definition = index.get(id);
        let accessible = if variants {
            index.representation_visible_from(definition, self.module)
        } else {
            definition.visibility.fields_visible_from(
                index,
                definition.site.module,
                self.module,
                definition.opaque,
            )
        };
        if !accessible {
            return;
        }
        let names = if variants {
            index.variant_names(id)
        } else {
            index.field_names(id)
        };
        for &name in names {
            let name = index.symbols.text(name);
            let role = if variants { "variant" } else { "field" };
            let shown = self
                .graph
                .field_types
                .get(&(ty.clone(), name.to_owned()))
                .map(|(ty, _)| ty.as_ref());
            self.rows
                .push(Candidate(name, role, false, Info::Type(shown)));
        }
    }
}
