use super::documents::{Encoding, Text};
use super::navigation::range;
use super::{QueryKind, QueryRange};
use hirsel_core_syntax::{
    Item, NodeId, NodeKind, ParseMode, Span, Symbols, format_anchored, format_group_anchored,
    parse_bytes, verify_format,
};
use serde_json::{Value, json};

pub(super) fn outline(text: &Text, mode: ParseMode, encoding: Encoding) -> Value {
    let parsed = parse_bytes(&text.bytes, mode, &mut Symbols::default());
    Value::Array(
        parsed
            .syntax
            .items()
            .filter(|item| !item.range.has_errors)
            .filter_map(|item| symbol(item, item.root, text, encoding))
            .collect(),
    )
}

fn symbol(item: Item<'_>, id: NodeId, text: &Text, encoding: Encoding) -> Option<Value> {
    let node = item.tree.node(id);
    let kind = match node.kind {
        NodeKind::Function | NodeKind::CloneHook => 12,
        NodeKind::Constant => 14,
        NodeKind::TypeDecl => {
            if item
                .tree
                .children(id)
                .iter()
                .any(|&child| item.tree.node(child).kind == NodeKind::Variants)
            {
                10
            } else {
                23
            }
        }
        NodeKind::ResourceType | NodeKind::ScopedType => 23,
        NodeKind::Field => 8,
        NodeKind::Variant => 22,
        _ => return None,
    };
    let token = node.token?;
    let name = item.tree.token_text(item.text, token);
    if name == "_" {
        return None;
    }
    let children = item
        .tree
        .children(id)
        .iter()
        .filter(|&&child| {
            matches!(
                item.tree.node(child).kind,
                NodeKind::Fields | NodeKind::Variants
            )
        })
        .flat_map(|&child| item.tree.children(child))
        .filter_map(|&child| symbol(item, child, text, encoding))
        .collect::<Vec<_>>();
    let mut row = json!({
        "name": name,
        "kind": kind,
        "range": range(text, super::navigation::absolute(item, node.origin.span), encoding)?,
        "selectionRange": range(text, super::navigation::absolute(item, item.token_span(token)), encoding)?,
    });
    if !children.is_empty() {
        row["children"] = json!(children);
    }
    Some(row)
}

pub(super) fn format_edits(
    text: &Text,
    mode: ParseMode,
    encoding: Encoding,
    kind: &QueryKind,
) -> Value {
    let range = match kind {
        QueryKind::RangeFormat(range) => Some(*range),
        _ => None,
    };
    publish_format_edits(text, mode, encoding, range).unwrap_or_else(|| json!([]))
}

fn publish_format_edits(
    text: &Text,
    mode: ParseMode,
    encoding: Encoding,
    range: Option<QueryRange>,
) -> Option<Value> {
    let mut symbols = Symbols::default();
    let parsed = parse_bytes(&text.bytes, mode, &mut symbols);
    let source = &parsed.syntax.source;
    let (worker_mode, sel_start, sel_end, formatted) = if let Some(range) = range {
        let start = u32::try_from(text.offset(range.start, encoding)?).ok()?;
        let end = u32::try_from(text.offset(range.end, encoding)?).ok()?;
        if start > end {
            return None;
        }
        let selection = Span { start, end };
        match format_group_anchored(&parsed, selection) {
            Some(formatted) => (1u8, 0u64, 0u64, formatted),
            None => (
                2u8,
                u64::from(start),
                u64::from(end),
                format_anchored(&parsed)?,
            ),
        }
    } else {
        (0u8, 0u64, 0u64, format_anchored(&parsed)?)
    };
    let mut input = Vec::new();
    let push_u64 = |buf: &mut Vec<u8>, v: u64| buf.extend_from_slice(&v.to_le_bytes());
    let push_bytes = |buf: &mut Vec<u8>, s: &[u8]| {
        push_u64(buf, s.len() as u64);
        buf.extend_from_slice(s);
    };
    input.push(worker_mode);
    push_u64(&mut input, sel_start);
    push_u64(&mut input, sel_end);
    push_bytes(&mut input, source.as_bytes());
    push_bytes(&mut input, formatted.text.as_bytes());
    push_u64(&mut input, formatted.anchors.len() as u64);
    for anchor in &formatted.anchors {
        push_u64(&mut input, u64::from(anchor.source.start));
        push_u64(&mut input, u64::from(anchor.source.end));
        push_u64(&mut input, anchor.output.start as u64);
        push_u64(&mut input, anchor.output.end as u64);
    }
    if worker_mode == 2 {
        push_u64(&mut input, (parsed.syntax.items.len() + 1) as u64);
        for item in &parsed.syntax.items {
            push_u64(&mut input, u64::from(item.owned.start));
            push_u64(&mut input, u64::from(item.owned.end));
        }
        push_u64(&mut input, u64::from(parsed.syntax.trailing_start));
        push_u64(&mut input, source.len() as u64);
    } else {
        push_u64(&mut input, 0);
    }
    let reply = hirsel_core_eval::validate::run_program(
        "hirsel.lsp-format.v1",
        include_bytes!(concat!("../../lsp-format.", "ir")),
        include_bytes!(concat!("../../lsp-format.", "digest")),
        input,
    )
    .ok()?;
    if *reply.first()? != 0 {
        return None;
    }
    let mut at = 1usize;
    let take_u64 = |at: &mut usize| -> Option<u64> {
        let v = u64::from_le_bytes(reply.get(*at..*at + 8)?.try_into().ok()?);
        *at += 8;
        Some(v)
    };
    let take_str = |at: &mut usize| -> Option<&str> {
        let len = usize::try_from(take_u64(at)?).ok()?;
        let s = std::str::from_utf8(reply.get(*at..*at + len)?).ok()?;
        *at += len;
        Some(s)
    };
    let changed = *reply.get(at)?;
    at += 1;
    if changed == 1 {
        let candidate = take_str(&mut at)?;
        if let Err(error) = verify_format(&parsed, candidate, mode, &mut symbols) {
            eprintln!("hirsel lsp: {error}");
            return None;
        }
    } else if changed != 0 {
        return None;
    }
    let count = usize::try_from(take_u64(&mut at)?).ok()?;
    let mut position = text.positions(encoding);
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let start = u32::try_from(take_u64(&mut at)?).ok()?;
        let end = u32::try_from(take_u64(&mut at)?).ok()?;
        let new_text = take_str(&mut at)?;
        out.push(json!({
            "range": {"start": position(start)?, "end": position(end)?},
            "newText": new_text,
        }));
    }
    (at == reply.len()).then_some(Value::Array(out))
}
