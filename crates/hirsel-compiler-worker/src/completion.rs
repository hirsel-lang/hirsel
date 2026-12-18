//! Completion candidates at a byte offset, shared by the LSP and the workspace query.
use hirsel_core_check::FileProduct;
use hirsel_core_check::analysis::absolute;
use hirsel_core_check::diagnostics::interface;
use hirsel_core_check::editor_cache::{Callable, Check, FieldTypes};
use hirsel_core_ids::DefPath;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_resolve::{
    BinderKind, DefinitionId, DefinitionKind, ModuleId, NameIndex, Namespace, Resolution,
    ResolutionScratch, Target,
};
use hirsel_core_syntax::{Item, NodeId, NodeKind, Span, Symbol, Token, TokenKind, parse_bytes};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Runs the closed `hirsel.lsp-format.v1` program, returning its payload after the status byte.
pub type Format<'a> = &'a dyn Fn(Vec<u8>) -> Option<Vec<u8>>;

/// Run the program the worker executable pins.
pub fn run(program: crate::module::Program, input: Vec<u8>) -> Option<Vec<u8>> {
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.lsp-format.v1",
        program.code,
        program.digest,
        input,
    )
    .ok()?;
    reply.strip_prefix(&[0]).map(<[u8]>::to_vec)
}

pub fn project<T: serde::de::DeserializeOwned>(
    format: Format<'_>,
    input: impl serde::Serialize,
) -> Option<T> {
    read_fixed(&format(encode_fixed(&input).ok()?)?).ok()
}

pub struct Graph<'a> {
    pub index: &'a NameIndex,
    pub files: &'a [Arc<FileProduct>],
    pub resolutions: &'a [Vec<Arc<Resolution>>],
    pub callables: &'a BTreeMap<DefPath, Callable>,
    pub field_types: &'a FieldTypes,
}

pub type Types<'a> = BTreeMap<(u32, u32), (Arc<str>, Option<&'a DefPath>)>;

/// The checked types of one item, keyed by item-relative span.
pub fn item_types<'a>(check: &'a Check, file: &FileProduct, ordinal: u32) -> Types<'a> {
    check
        .types
        .get(&(file.file, ordinal))
        .map(AsRef::as_ref)
        .unwrap_or_default()
        .iter()
        .map(|(span, ty, nominal)| {
            (
                (span.start, span.end),
                (Arc::<str>::from(ty.as_str()), nominal.as_ref()),
            )
        })
        .collect()
}

#[derive(Default)]
pub struct TypesAt {
    pub nominal: BTreeMap<(u32, u32), DefPath>,
    pub shown: BTreeMap<(u32, u32), Arc<str>>,
}

impl TypesAt {
    pub fn item(&mut self, item: Item<'_>, types: &Types<'_>) {
        for (&(start, end), (ty, nominal)) in types {
            let at = (item.file_offset + start, item.file_offset + end);
            self.shown.insert(at, Arc::clone(ty));
            if let Some(nominal) = nominal {
                self.nominal.insert(at, (*nominal).clone());
            }
        }
    }

    /// Types of the items wholly inside the first `authored` bytes.
    pub fn file(check: &Check, file: &FileProduct, authored: usize) -> Self {
        let mut out = Self::default();
        for (ordinal, item) in file.syntax.items().enumerate() {
            if item.range.end as usize <= authored {
                out.item(item, &item_types(check, file, ordinal as u32));
            }
        }
        out
    }
}

pub struct Suggestion {
    pub label: String,
    pub role: &'static str,
    pub imported: bool,
    pub detail: Option<String>,
    pub documentation: Option<String>,
}

/// Candidates whose label starts with the typed prefix replace `span`, in candidate order.
pub struct Completion {
    pub span: Span,
    pub items: Vec<Suggestion>,
}

/// One shown candidate: its index, LSP kind and sort text, in presentation order.
pub fn select(items: &[Suggestion], format: Format<'_>) -> Option<Vec<(usize, u8, String)>> {
    let rows: Vec<(&str, &str, bool)> = items
        .iter()
        .map(|item| (item.label.as_str(), item.role, item.imported))
        .collect();
    project(format, (8u8, "", rows))
}

enum Info<'a> {
    Definition(DefinitionId),
    Type(Option<&'a str>),
}

struct Candidate<'a>(&'a str, &'static str, bool, Info<'a>);

struct Query<'g, 'a> {
    graph: &'g Graph<'a>,
    module: ModuleId,
    namespace: Namespace,
    rows: Vec<Candidate<'g>>,
}

pub fn complete(
    graph: &Graph<'_>,
    file_id: usize,
    source: &[u8],
    offset: u32,
    facts: Option<&TypesAt>,
    format: Format<'_>,
) -> Option<Completion> {
    let index = graph.index;
    let file = graph.files.get(file_id)?;
    let source = std::str::from_utf8(source).ok()?;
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
        project(format, (7u8, offset as usize, cursor_tokens(tokens)))?;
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
            if let Some(module) = index.qualified_module(file.module, segments.iter().copied()) {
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
    let mut items = Vec::new();
    for Candidate(name, role, imported, info) in &query.rows {
        if !name.as_bytes().starts_with(prefix.as_bytes()) {
            continue;
        }
        let (detail, documentation) = match *info {
            Info::Type(ty) => (ty.map(str::to_owned), None),
            Info::Definition(id) => query.describe(id),
        };
        items.push(Suggestion {
            label: (*name).to_owned(),
            role: *role,
            imported: *imported,
            detail,
            documentation,
        });
    }
    Some(Completion { span, items })
}

impl<'g> Query<'g, '_> {
    fn definition(&mut self, name: &'g str, id: DefinitionId) {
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

    fn describe(&self, id: DefinitionId) -> (Option<String>, Option<String>) {
        let def = self.graph.index.get(id);
        if let Some(source) = def.site.source
            && let Some(file) = self.graph.files.iter().find(|file| file.file == source)
            && def.site.item < file.syntax.items.len() as u32
        {
            let item = file.syntax.item(def.site.item as usize);
            return (
                Some(interface::signature(item, def.kind, def.opaque).to_owned()),
                interface::doc_comment(item),
            );
        }
        (None, None)
    }

    fn module(&mut self, target: ModuleId, qualified: bool) {
        let index = self.graph.index;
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
        let index = self.graph.index;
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
        let index = self.graph.index;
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

pub fn cursor_tokens(tokens: &[Token]) -> Vec<(u8, usize, usize)> {
    tokens
        .iter()
        .map(|t| {
            let kind = match t.kind {
                TokenKind::Dot => b'.',
                TokenKind::Ident => b'i',
                TokenKind::Colon => b':',
                TokenKind::LParen => b'(',
                TokenKind::RParen => b')',
                TokenKind::LBracket => b'[',
                TokenKind::RBracket => b']',
                k if k.is_trivia() => b'#',
                _ => b'_',
            };
            (kind, t.span.start as usize, t.span.end as usize)
        })
        .collect()
}

struct Scope {
    namespace: Namespace,
    binders: Vec<(String, (u32, u32))>,
}

// A synthetic path makes the parser recover an incomplete cursor token. A
// second probe resolves the item's candidate binders at that exact use site,
// so lexical scopes remain owned by the normal resolver.
fn lexical_scope(
    graph: &Graph<'_>,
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
    let mut index = graph.index.clone();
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
            let span = absolute(item, original.site.span);
            Some((
                index.symbols.text(binder.name).to_owned(),
                (span.start, span.end),
            ))
        })
        .collect();
    Some(Scope { namespace, binders })
}

fn expected<'a>(
    graph: &Graph<'a>,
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
