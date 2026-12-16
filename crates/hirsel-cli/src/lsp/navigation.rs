use super::QueryKind;
use super::documents::{Encoding, Text, file_uri};
use hirsel_core_syntax::{
    Item, NodeId, NodeKind, ParseMode, Span, Symbols, SyntaxFile, Token, TokenKind,
    format_anchored, format_group_anchored, parse_bytes, verify_format,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

pub(super) use hirsel_core_driver::analysis::{Location, absolute};

pub(super) fn definition(
    from: &Text,
    span: Span,
    target: &Location,
    origins: &BTreeMap<PathBuf, Text>,
    immutable: &BTreeSet<PathBuf>,
    links: bool,
    encoding: Encoding,
) -> Option<Value> {
    let text = origins.get(&target.path)?;
    let selection = range(text, target.selection, encoding)?;
    let declaration = range(text, target.declaration, encoding)?;
    if immutable.contains(&target.path)
        && let Err(error) = materialize(&target.path, text)
    {
        eprintln!("hirsel lsp: {error}");
        return None;
    }
    let uri = file_uri(&target.path);
    Some(if links {
        json!([{
            "originSelectionRange": range(from, span, encoding)?,
            "targetUri": uri,
            "targetRange": declaration,
            "targetSelectionRange": selection,
        }])
    } else {
        json!([{"uri": uri, "range": selection}])
    })
}

pub(super) fn materialize(path: &Path, text: &Text) -> io::Result<()> {
    std::fs::create_dir_all(path.parent().unwrap())?;
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o400)
        .open(path)
    {
        Ok(mut file) => {
            if let Err(error) = file.write_all(&text.bytes) {
                let _ = std::fs::remove_file(path);
                return Err(error);
            }
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            if std::fs::read(path)? == text.bytes {
                Ok(())
            } else {
                Err(io::Error::other(
                    "editor source materialization was modified",
                ))
            }
        }
        Err(error) => Err(error),
    }
}

pub(super) fn range(text: &Text, span: Span, encoding: Encoding) -> Option<Value> {
    Some(json!({
        "start": text.position(span.start, encoding)?,
        "end": text.position(span.end, encoding)?,
    }))
}

pub(super) fn project<T: serde::de::DeserializeOwned>(input: impl serde::Serialize) -> Option<T> {
    use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.lsp-format.v1",
        include_bytes!(concat!("../../lsp-format.", "ir")),
        include_bytes!(concat!("../../lsp-format.", "digest")),
        encode_fixed(&input).ok()?,
    )
    .ok()?;
    read_fixed(reply.strip_prefix(&[0])?).ok()
}

#[derive(serde::Deserialize)]
struct Symbol(usize, u8, Vec<Symbol>);

fn outline(syntax: &SyntaxFile, text: &Text, encoding: Encoding) -> Option<Value> {
    use NodeKind::*;
    let mut nodes = Vec::new();
    let mut facts = Vec::new();
    for item in syntax.items() {
        let mut pending = vec![(item.root, 0usize)];
        while let Some((id, depth)) = pending.pop() {
            let node = item.tree.node(id);
            let tag = match node.kind {
                Function => "Function",
                CloneHook => "CloneHook",
                Constant => "Constant",
                TypeDecl => "TypeDecl",
                ResourceType => "ResourceType",
                ScopedType => "ScopedType",
                Fields => "Fields",
                Field => "Field",
                Variants => "Variants",
                Variant => "Variant",
                _ => continue,
            };
            let name = node
                .token
                .map_or("", |t| item.tree.token_text(item.text, t));
            nodes.push((item, id));
            facts.push((depth, tag, name, item.range.has_errors));
            let children = item.tree.children(id);
            pending.extend(children.iter().rev().map(|&child| (child, depth + 1)));
        }
    }
    let symbols = project((3u8, facts))?;
    Some(symbol_rows(symbols, &nodes, text, encoding))
}

fn symbol_rows(
    symbols: Vec<Symbol>,
    nodes: &[(Item<'_>, NodeId)],
    text: &Text,
    encoding: Encoding,
) -> Value {
    Value::Array(symbols.into_iter().filter_map(|Symbol(index, kind, children)| {
        let &(item, id) = nodes.get(index)?;
        let node = item.tree.node(id);
        let token = node.token?;
        let mut row = json!({
            "name": item.tree.token_text(item.text, token),
            "kind": kind,
            "range": range(text, absolute(item, node.origin.span), encoding)?,
            "selectionRange": range(text, absolute(item, item.token_span(token)), encoding)?,
        });
        if !children.is_empty() {
            row["children"] = symbol_rows(children, nodes, text, encoding);
        }
        Some(row)
    }).collect())
}

pub(super) fn document(
    text: &Text,
    mode: ParseMode,
    encoding: Encoding,
    kind: &QueryKind,
) -> Option<Value> {
    let mut symbols = Symbols::default();
    let parsed = parse_bytes(&text.bytes, mode, &mut symbols);
    let syntax = &parsed.syntax;
    if matches!(kind, QueryKind::Symbols) {
        return outline(syntax, text, encoding);
    }
    let source = &syntax.source;
    let mut groups = Vec::new();
    let (selection, formatted) = if let QueryKind::RangeFormat(r) = kind {
        let start = u32::try_from(text.offset(r.start, encoding)?).ok()?;
        let end = u32::try_from(text.offset(r.end, encoding)?).ok()?;
        if start > end {
            return None;
        }
        if let Some(group) = format_group_anchored(&parsed, Span { start, end }) {
            ((1u8, 0u64, 0u64), group)
        } else {
            for item in &syntax.items {
                groups.push((item.owned.start as u64, item.owned.end as u64));
            }
            groups.push((syntax.trailing_start as u64, source.len() as u64));
            (
                (2, u64::from(start), u64::from(end)),
                format_anchored(&parsed)?,
            )
        }
    } else {
        ((0, 0, 0), format_anchored(&parsed)?)
    };
    let anchors: Vec<_> = formatted
        .anchors
        .iter()
        .map(|a| {
            let span = (a.source.start as u64, a.source.end as u64);
            (span, a.output.start, a.output.end)
        })
        .collect();
    type Edits = (Option<String>, Vec<(u64, u64, String)>);
    let (candidate, edits): Edits = project((selection, source, formatted.text, anchors, groups))?;
    if let Some(candidate) = candidate
        && let Err(error) = verify_format(&parsed, &candidate, mode, &mut symbols)
    {
        eprintln!("hirsel lsp: {error}");
        return None;
    }
    let mut position = text.positions(encoding);
    let mut out = Vec::with_capacity(edits.len());
    for (start, end, new_text) in edits {
        out.push(json!({
            "range": {"start": position(start.try_into().ok()?)?, "end": position(end.try_into().ok()?)?},
            "newText": new_text,
        }));
    }
    Some(Value::Array(out))
}

pub(super) fn cursor_tokens(tokens: &[Token]) -> Vec<(u8, usize, usize)> {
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
