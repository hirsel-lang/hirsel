use super::rename::Graph;
use hirsel_core_ids::DefPath;
use hirsel_core_resolve::{BinderKind, Namespace, ResolutionScratch, Target};
use hirsel_core_syntax::{Item, NodeId, NodeKind, Span, parse_bytes};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

#[derive(Default)]
pub(super) struct TypesAt {
    pub(super) nominal: BTreeMap<(u32, u32), DefPath>,
    pub(super) shown: BTreeMap<(u32, u32), Arc<str>>,
}

pub(super) struct Scope {
    pub(super) namespace: Namespace,
    pub(super) binders: Vec<(String, (u32, u32))>,
}

// A synthetic path makes the parser recover an incomplete cursor token. A
// second probe resolves the item's candidate binders at that exact use site,
// so lexical scopes remain owned by the normal resolver.
pub(super) fn lexical_scope(
    graph: &Graph,
    file: usize,
    ordinal: usize,
    item: Item<'_>,
    cursor: Span,
) -> Option<Scope> {
    let file = &graph.files[file];
    let mut probe = item.source_text().to_owned();
    let relative = cursor.start.checked_sub(item.file_offset)?;
    let end = cursor.end.checked_sub(item.file_offset)?;
    probe.get(relative as usize..end as usize)?;
    probe.replace_range(relative as usize..end as usize, "hirsel_editor_cursor");
    let mut index = graph.index.as_ref().clone();
    let mode = if index.module_is_foreign(file.module) {
        hirsel_core_syntax::ParseMode::Foreign
    } else {
        hirsel_core_syntax::ParseMode::Source
    };
    let parsed = parse_bytes(probe.as_bytes(), mode, Arc::make_mut(&mut index.symbols));
    let patched = parsed.syntax.items().next()?;
    let (span, namespace) = patched
        .range
        .nodes
        .clone()
        .map(NodeId)
        .filter_map(|id| {
            let node = patched.tree.node(id);
            let namespace = match node.kind {
                NodeKind::Path => Namespace::Value,
                NodeKind::TypePath => Namespace::Type,
                _ => return None,
            };
            let span = node.origin.span;
            (span.start <= relative && relative < span.end).then_some((span, namespace))
        })
        .min_by_key(|(span, _)| span.end - span.start)?;
    let mut scratch = ResolutionScratch::default();
    let resolution = scratch.resolve(&index, file.module, file.file, ordinal as u32, patched);
    let candidates = resolution
        .binders
        .iter()
        .filter(|binder| match namespace {
            Namespace::Type => binder.kind == BinderKind::TypeParameter,
            Namespace::Value => matches!(binder.kind, BinderKind::Local | BinderKind::Parameter),
        })
        .map(|binder| index.symbols.text(binder.name))
        .collect::<BTreeSet<_>>();
    if candidates.is_empty() {
        return Some(Scope {
            namespace,
            binders: Vec::new(),
        });
    }
    let candidates = format!(
        "({},)",
        candidates.into_iter().collect::<Vec<_>>().join(", ")
    );
    let start = span.start + patched.file_offset;
    let stop = span.end + patched.file_offset;
    probe.replace_range(start as usize..stop as usize, &candidates);
    let verified = parse_bytes(probe.as_bytes(), mode, Arc::make_mut(&mut index.symbols));
    let verified = verified.syntax.items().next()?;
    let actual = scratch.resolve(&index, file.module, file.file, ordinal as u32, verified);
    let binders = actual
        .names
        .iter()
        .filter_map(|usage| {
            let at = verified.tree.node(usage.node).origin.span.start + verified.file_offset;
            if at <= start || at as usize >= start as usize + candidates.len() {
                return None;
            }
            let Target::Binder(id) = usage.target else {
                return None;
            };
            let binder = actual.binders.get(id as usize)?;
            let original = resolution.binders.get(id as usize)?;
            if binder.name != original.name || binder.kind != original.kind {
                return None;
            }
            let span = super::navigation::absolute(item, original.site.span);
            Some((
                index.symbols.text(binder.name).to_owned(),
                (span.start, span.end),
            ))
        })
        .collect();
    Some(Scope { namespace, binders })
}

pub(super) fn expected<'a>(
    graph: &'a Graph,
    file: usize,
    ordinal: usize,
    item: Item<'_>,
    offset: u32,
) -> Option<&'a DefPath> {
    let relative = offset - item.file_offset;
    let resolutions = graph.resolutions.get(file)?.get(ordinal)?;
    let call = item
        .range
        .nodes
        .clone()
        .map(NodeId)
        .filter_map(|id| {
            let node = item.tree.node(id);
            if node.kind != NodeKind::Call {
                return None;
            }
            let (callee, args) = item.tree.children(id).split_first()?;
            let (callee, _) = item.tree.callee_parts(*callee);
            let parameter = args.iter().position(|arg| {
                let span = item.tree.node(*arg).origin.span;
                span.start <= relative && relative <= span.end
            })?;
            let target = resolutions
                .names
                .iter()
                .find(|usage| usage.node == callee)?
                .target;
            let Target::Definition(def) = target else {
                return None;
            };
            let path = graph.index.definition_path(def);
            Some((
                node.origin.span.end - node.origin.span.start,
                graph
                    .callables
                    .get(&path)?
                    .parameters
                    .get(parameter)?
                    .1
                    .as_ref()?,
            ))
        })
        .min_by_key(|(width, _)| *width);
    if let Some((_, ty)) = call {
        return Some(ty);
    }
    let body = item
        .tree
        .children(item.root)
        .iter()
        .find(|&&id| item.tree.node(id).kind == NodeKind::Block)?;
    let tail = item.tree.children(*body).last()?;
    let span = item.tree.node(*tail).origin.span;
    if relative < span.start || relative > span.end {
        return None;
    }
    let file = &graph.files[file];
    let definition = graph
        .index
        .item_definition(file.module, file.file, ordinal as u32, item)?;
    graph
        .callables
        .get(&graph.index.definition_path(definition))?
        .result
        .as_ref()
}
