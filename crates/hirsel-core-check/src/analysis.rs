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

pub fn binder_span(item: Item<'_>, binder: &Binder) -> Span {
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

    pub fn entries(&self) -> impl Iterator<Item = (&Key, &Occurrence)> {
        self.by_key
            .iter()
            .flat_map(|(key, sites)| sites.iter().map(move |site| (key, site)))
    }

    pub fn occurrences(&self, key: &Key) -> impl Iterator<Item = &Occurrence> {
        self.by_key.get(key).into_iter().flatten()
    }
}
