use crate::{CheckProduct, editor_cache::Check};
use hirsel_core_ids::{DefPath, PackageId};
use hirsel_core_resolve::{Binder, ResolvedUse};
use hirsel_core_syntax::{Item, Span, TokenId, TokenKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub fn complete(product: &CheckProduct, check: &Check) -> bool {
    product.accepted()
        && product.index.diagnostics.is_empty()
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

pub fn name_tokens(item: Item<'_>, usage: ResolvedUse) -> Vec<TokenId> {
    item.tree
        .node(usage.node)
        .origin
        .tokens
        .clone()
        .take_while(|&token| usage.projections.start == 0 || token < usage.projections.start)
        .filter(|&i| {
            matches!(
                item.tree.tokens[i as usize].kind,
                TokenKind::Ident | TokenKind::Label
            )
        })
        .map(TokenId)
        .collect::<Vec<_>>()
}

fn binder_span(item: Item<'_>, binder: &Binder) -> Span {
    let site = absolute(item, binder.site.span);
    let tokens = &item.tree.tokens;
    let at = tokens.partition_point(|token| token.span.start < site.start);
    tokens[at..]
        .iter()
        .take_while(|token| token.span.start < site.end)
        .find(|token| token.symbol == binder.name && token.span.end <= site.end)
        .map_or(site, |token| token.span)
}

pub fn absolute(item: Item<'_>, span: Span) -> Span {
    Span {
        start: item.file_offset + span.start,
        end: item.file_offset + span.end,
    }
}
pub struct Location {
    pub path: PathBuf,
    pub selection: Span,
    pub declaration: Span,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Key {
    Definition(DefPath, Option<PathBuf>),
    Binder(PathBuf, u32, u32),
    Member(DefPath, PathBuf, String),
    Alias(PathBuf, PackageId, String),
    Module(PathBuf, PackageId, Vec<String>),
    Builtin(String),
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Occurrence {
    pub path: PathBuf,
    pub start: u32,
    pub end: u32,
    pub declaration: bool,
}

impl Occurrence {
    pub fn span(&self) -> Span {
        Span {
            start: self.start,
            end: self.end,
        }
    }
}

#[derive(Default)]
pub struct References {
    by_key: BTreeMap<Key, BTreeSet<Occurrence>>,
    by_path: BTreeMap<PathBuf, BTreeMap<(u32, u32), BTreeSet<Key>>>,
}

impl References {
    pub fn use_site(&mut self, key: Key, path: &Path, span: Span) {
        self.record(key, path, span, false);
    }

    pub fn declaration(&mut self, key: Key, location: &Location) {
        self.record(key, &location.path, location.selection, true);
    }

    fn record(&mut self, key: Key, path: &Path, span: Span, declaration: bool) {
        if span.is_empty() {
            return;
        }
        self.by_path
            .entry(path.to_owned())
            .or_default()
            .entry((span.start, span.end))
            .or_default()
            .insert(key.clone());
        self.by_key.entry(key).or_default().insert(Occurrence {
            path: path.to_owned(),
            start: span.start,
            end: span.end,
            declaration,
        });
    }

    pub fn at(&self, path: &Path, offset: u32) -> Option<(&Key, Span)> {
        let ((start, end), keys) = self
            .by_path
            .get(path)?
            .range(..=(offset, u32::MAX))
            .rev()
            .find(|((_, end), _)| offset < *end)?;
        if keys.len() != 1 {
            return None;
        }
        Some((
            keys.first()?,
            Span {
                start: *start,
                end: *end,
            },
        ))
    }

    pub fn occurrences(&self, key: &Key) -> impl Iterator<Item = &Occurrence> {
        self.by_key.get(key).into_iter().flatten()
    }
}

/// Filter definitions by package before allocating their full module and
/// item paths. Match both components of the same identity as definition_path.
pub(crate) fn in_packages<'a>(
    index: &'a hirsel_core_resolve::NameIndex,
    packages: impl Iterator<Item = &'a PackageId>,
) -> impl Fn(hirsel_core_resolve::ModuleId) -> bool + 'a {
    let names: BTreeSet<_> = packages
        .map(|p| (p.name.as_str(), p.version.as_str()))
        .collect();
    move |module| {
        let p = &index.packages[index.module_package(module).0 as usize];
        names.contains(&(index.symbols.text(p.name), index.symbols.text(p.version)))
    }
}

pub fn reads<'a>(
    product: &'a CheckProduct,
    owner: &'a PackageId,
) -> impl Iterator<Item = (DefPath, DefPath)> + 'a {
    let selected = in_packages(&product.index, std::iter::once(owner));
    product
        .index
        .definitions()
        .filter(move |(_, def)| selected(def.site.module))
        .map(move |(id, _)| (id, product.index.definition_path(id)))
        .flat_map(move |(id, path)| {
            product
                .definition_reads(id)
                .map(move |read| (path.clone(), product.index.definition_path(read)))
        })
}

/// The checked declaration belongs to this item, even in a product
/// with duplicate definitions or recovery items.
pub fn declared_definition(
    product: &CheckProduct,
    file: &crate::FileProduct,
    item: Item<'_>,
    ordinal: u32,
) -> Option<hirsel_core_resolve::DefinitionId> {
    let index = &product.index;
    let id = index.item_definition(file.module, file.file, ordinal, item)?;
    let site = &index.get(id).site;
    (site.source == Some(file.file) && site.item == ordinal).then_some(id)
}

pub fn binder_declaration(
    path: &Path,
    ordinal: u32,
    item: Item<'_>,
    binder: &Binder,
) -> (Key, Location) {
    let selection = binder_span(item, binder);
    (
        Key::Binder(path.to_owned(), ordinal, binder.id),
        Location {
            path: path.to_owned(),
            selection,
            declaration: selection,
        },
    )
}

pub fn member_references(
    product: &CheckProduct,
    check: &Check,
    owner: &PackageId,
) -> Vec<(Key, Occurrence)> {
    use hirsel_core_resolve::Target;
    // Workspace snapshots serialize by key once. Avoid building the editor's
    // reverse index (a separate set of keys for every source span).
    let mut references = Vec::new();
    let mut record = |key, path: &Path, span: Span, declaration| {
        if !span.is_empty() {
            references.push((
                key,
                Occurrence {
                    path: path.to_owned(),
                    start: span.start,
                    end: span.end,
                    declaration,
                },
            ));
        }
    };
    let index = &product.index;
    for (file, rows) in product.files.iter().zip(&check.resolutions) {
        if index.module_path(file.module).package != *owner {
            continue;
        }
        let Some(name) = file.name.as_deref() else {
            continue;
        };
        let path = Path::new(name);
        for (ordinal, (item, resolution)) in file.syntax.items().zip(rows).enumerate() {
            let ordinal = ordinal as u32;
            for binder in &resolution.binders {
                let (key, location) = binder_declaration(path, ordinal, item, binder);
                record(key, path, location.selection, true);
            }
            if let Some(id) = declared_definition(product, file, item, ordinal) {
                let selection = absolute(item, index.get(id).site.span);
                record(
                    Key::Definition(index.definition_path(id), None),
                    path,
                    selection,
                    true,
                );
            }
            for &usage in &resolution.names {
                let key = match usage.target {
                    Target::Definition(id) => Key::Definition(index.definition_path(id), None),
                    Target::Binder(id) => Key::Binder(path.to_owned(), ordinal, id),
                    _ => continue,
                };
                if let Some(token) = name_tokens(item, usage)
                    .last()
                    .copied()
                    .or(item.tree.node(usage.node).token)
                {
                    record(key, path, absolute(item, item.token_span(token)), false);
                }
            }
        }
    }
    references.sort_unstable();
    references.dedup();
    references
}
