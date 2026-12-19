//! Self-contained 100-column formatter for generated Hirsel SDK packages.
//!
//! Keeps `hirsel-sdk` free of Rust compiler crates while matching `hirsel fmt --check`.

mod doc;
use doc::{Arena, Doc, Hug};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FormatMode {
    Data,
    Source,
}

pub(crate) fn format_hirsel(source: &str, mode: FormatMode) -> String {
    let tokens = tokenize(source);
    let mut arena = Arena::new();
    let root = match mode {
        FormatMode::Data => format_data(&mut arena, &tokens),
        FormatMode::Source => format_source(&mut arena, &tokens),
    };
    arena.render(root)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TokKind {
    Comment,
    Ident,
    Number,
    String,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Pipe,
    Arrow,
    FatArrow,
    TryMap,
    Eq,
    Question,
    Bang,
    Op,
}

#[derive(Clone, Copy, Debug)]
struct Tok<'a> {
    kind: TokKind,
    text: &'a str,
    line_before: bool,
    blank_before: bool,
}

fn tokenize(src: &str) -> Vec<Tok<'_>> {
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line_before = false;
    let mut blank_before = false;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            let mut newlines = 0usize;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                if bytes[i] == b'\n' {
                    newlines += 1;
                }
                i += 1;
            }
            if newlines >= 1 {
                line_before = true;
            }
            if newlines >= 2 {
                blank_before = true;
            }
            continue;
        }
        let start = i;
        let kind = if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            TokKind::Comment
        } else if b == b'"' || (b == b'b' && bytes.get(i + 1) == Some(&b'"')) {
            if b == b'b' {
                i += 1;
            }
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    i += 1;
                }
            }
            TokKind::String
        } else if b.is_ascii_alphabetic() || b == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            TokKind::Ident
        } else if b.is_ascii_digit() {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            TokKind::Number
        } else if src[i..].starts_with("?=>") {
            i += 3;
            TokKind::TryMap
        } else if src[i..].starts_with("->") {
            i += 2;
            TokKind::Arrow
        } else if src[i..].starts_with("=>") {
            i += 2;
            TokKind::FatArrow
        } else if matches!(
            bytes.get(i..i + 2),
            Some(b"==" | b"!=" | b"<=" | b">=" | b"+=" | b"-=" | b"&&" | b"||" | b".." | b"::")
        ) {
            i += 2;
            TokKind::Op
        } else {
            i += 1;
            match b {
                b'(' => TokKind::LParen,
                b')' => TokKind::RParen,
                b'[' => TokKind::LBracket,
                b']' => TokKind::RBracket,
                b'{' => TokKind::LBrace,
                b'}' => TokKind::RBrace,
                b',' => TokKind::Comma,
                b':' => TokKind::Colon,
                b'.' => TokKind::Dot,
                b'|' => TokKind::Pipe,
                b'=' => TokKind::Eq,
                b'?' => TokKind::Question,
                b'!' => TokKind::Bang,
                _ => TokKind::Op,
            }
        };
        out.push(Tok {
            kind,
            text: &src[start..i],
            line_before,
            blank_before,
        });
        line_before = false;
        blank_before = false;
    }
    out
}

#[derive(Clone, Copy)]
struct Piece<'a> {
    doc: Doc,
    first: Tok<'a>,
    last: Tok<'a>,
    delimited: Option<(Doc, Doc)>,
    tight_left: bool,
}

impl<'a> Piece<'a> {
    fn tok(arena: &mut Arena<'a>, t: Tok<'a>) -> Self {
        Self {
            doc: arena.text(t.text),
            first: t,
            last: t,
            delimited: None,
            tight_left: false,
        }
    }
}

fn is_keyword_before_paren(text: &str) -> bool {
    matches!(
        text,
        "if" | "else"
            | "match"
            | "return"
            | "let"
            | "mut"
            | "take"
            | "view"
            | "for"
            | "in"
            | "while"
            | "loop"
    )
}

fn space_between(left: Piece<'_>, right: Piece<'_>) -> &'static str {
    use TokKind::*;
    if right.tight_left {
        return "";
    }
    let a = left.last.kind;
    let b = right.first.kind;
    let spaced = if matches!(b, Comma | Colon | RParen | RBracket | Question | Dot)
        || right.first.text == "::"
    {
        false
    } else if matches!(a, LParen | LBracket | Dot | Bang)
        || (a == LBrace && b == RBrace)
        || left.last.text == "::"
    {
        false
    } else if b == LBracket {
        // Array literal after `:` / `=` / `,` / `(` / `[` has space; type args after ident are tight.
        a != Ident
    } else if b == LParen {
        !(a == Ident && !is_keyword_before_paren(left.last.text))
    } else {
        true
    };
    if spaced { " " } else { "" }
}

fn format_data<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Doc {
    let piece = lower_expr(arena, tokens, true);
    piece.doc
}

fn format_source<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Doc {
    let items = split_top_level(tokens);
    let mut docs = Vec::new();
    let mut prev_comment = false;
    for (idx, item) in items.iter().enumerate() {
        let is_comment = item.len() == 1 && item[0].kind == TokKind::Comment;
        if idx > 0 {
            let lines = if prev_comment {
                if item[0].blank_before { 2 } else { 1 }
            } else {
                2
            };
            docs.push(arena.hard(lines));
        }
        if is_comment {
            docs.push(arena.text(item[0].text));
        } else {
            docs.push(lower_item(arena, item));
        }
        prev_comment = is_comment;
    }
    arena.concat(docs)
}

fn split_top_level<'a, 'b>(tokens: &'b [Tok<'a>]) -> Vec<&'b [Tok<'a>]> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].kind == TokKind::Comment {
            items.push(&tokens[i..i + 1]);
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0usize;
        i += 1;
        while i < tokens.len() {
            match tokens[i - 1].kind {
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                    depth = depth.saturating_sub(1)
                }
                _ => {}
            }
            if depth == 0 && tokens[i].line_before {
                let starts_item = tokens[i].kind == TokKind::Comment
                    || matches!(tokens[i].text, "pub" | "fn" | "type" | "const");
                if starts_item {
                    break;
                }
            }
            i += 1;
        }
        items.push(&tokens[start..i]);
    }
    items
}

fn matching_close(tokens: &[Tok<'_>], open: usize) -> usize {
    let (up, down) = match tokens[open].kind {
        TokKind::LParen => (TokKind::LParen, TokKind::RParen),
        TokKind::LBracket => (TokKind::LBracket, TokKind::RBracket),
        TokKind::LBrace => (TokKind::LBrace, TokKind::RBrace),
        _ => return open,
    };
    let mut depth = 0usize;
    for (idx, tok) in tokens.iter().enumerate().skip(open) {
        if tok.kind == up {
            depth += 1;
        } else if tok.kind == down {
            depth -= 1;
            if depth == 0 {
                return idx;
            }
        }
    }
    tokens.len() - 1
}

fn lower_item<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Doc {
    // Check for `type ... = Variant | Variant` (variant enum without `{`).
    if let Some(eq) = find_top_level_kind(tokens, TokKind::Eq) {
        let is_type = tokens
            .iter()
            .take(eq)
            .any(|t| t.kind == TokKind::Ident && t.text == "type");
        if is_type {
            let rhs = &tokens[eq + 1..];
            if find_top_level_kind(rhs, TokKind::Pipe).is_some() {
                let lhs = lower_expr(arena, &tokens[..=eq], false);
                let alts = lower_variants(arena, rhs);
                return arena.concat([lhs.doc, alts]);
            }
        }
    }
    lower_expr(arena, tokens, false).doc
}

fn lower_variants<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Doc {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    for i in 0..tokens.len() {
        match tokens[i].kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                depth = depth.saturating_sub(1)
            }
            TokKind::Pipe if depth == 0 => {
                parts.push(&tokens[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&tokens[start..]);
    let mut docs = Vec::new();
    for (i, part) in parts.iter().enumerate() {
        docs.push(arena.soft(" "));
        if i > 0 {
            docs.push(arena.text("|"));
            docs.push(arena.text(" "));
        }
        docs.push(lower_expr(arena, part, false).doc);
    }
    let body = arena.concat(docs);
    let nested = arena.nest(body);
    arena.group(nested, None)
}

fn find_top_level_kind(tokens: &[Tok<'_>], kind: TokKind) -> Option<usize> {
    let mut depth = 0usize;
    for (i, tok) in tokens.iter().enumerate() {
        match tok.kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                depth = depth.saturating_sub(1)
            }
            k if k == kind && depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

fn lower_block<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Piece<'a> {
    let first = tokens[0];
    let last = tokens[tokens.len() - 1];
    let inner = &tokens[1..tokens.len() - 1];
    let open = arena.text("{");
    let close = arena.text("}");
    if inner.is_empty() {
        let doc = arena.concat([open, close]);
        return Piece {
            doc,
            first,
            last,
            delimited: Some((open, close)),
            tight_left: false,
        };
    }
    let stmts = split_block_lines(inner);
    let mut body = Vec::new();
    for stmt in stmts {
        body.push(arena.hard(1));
        if stmt.len() == 1 && stmt[0].kind == TokKind::Comment {
            body.push(arena.text(stmt[0].text));
        } else {
            body.push(lower_expr(arena, stmt, false).doc);
        }
    }
    let interior = arena.concat(body);
    let nested = arena.nest(interior);
    let close_nl = arena.hard(1);
    let doc = arena.concat([open, nested, close_nl, close]);
    Piece {
        doc,
        first,
        last,
        delimited: Some((open, close)),
        tight_left: false,
    }
}

fn split_block_lines<'a, 'b>(tokens: &'b [Tok<'a>]) -> Vec<&'b [Tok<'a>]> {
    let mut lines = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].kind == TokKind::Comment {
            lines.push(&tokens[i..i + 1]);
            i += 1;
            continue;
        }
        let start = i;
        let mut depth = 0usize;
        i += 1;
        while i < tokens.len() {
            let prev = tokens[i - 1];
            match prev.kind {
                TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
                TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                    depth = depth.saturating_sub(1)
                }
                _ => {}
            }
            if depth == 0 && tokens[i].line_before {
                let continuation = prev.kind == TokKind::Eq
                    || prev.kind == TokKind::FatArrow
                    || prev.kind == TokKind::Arrow
                    || prev.kind == TokKind::Dot
                    || tokens[i].kind == TokKind::Dot
                    || tokens[i].text == "else"
                    || tokens[i].kind == TokKind::TryMap
                    || tokens[i].kind == TokKind::Op
                    || (prev.kind == TokKind::Comma && tokens[i - 1].kind != TokKind::Comma);
                let after_comma_arm_or_field = prev.kind == TokKind::Comma;
                if after_comma_arm_or_field || !continuation {
                    break;
                }
            }
            i += 1;
        }
        lines.push(&tokens[start..i]);
    }
    lines
}

fn split_comma_items<'a, 'b>(tokens: &'b [Tok<'a>]) -> (Vec<&'b [Tok<'a>]>, bool) {
    let mut items = Vec::new();
    let mut start = 0;
    let mut depth = 0usize;
    let mut trailing_comma = false;
    for i in 0..tokens.len() {
        match tokens[i].kind {
            TokKind::LParen | TokKind::LBracket | TokKind::LBrace => depth += 1,
            TokKind::RParen | TokKind::RBracket | TokKind::RBrace => {
                depth = depth.saturating_sub(1)
            }
            TokKind::Comma if depth == 0 => {
                if start < i {
                    items.push(&tokens[start..i]);
                }
                start = i + 1;
                if i + 1 == tokens.len() {
                    trailing_comma = true;
                }
            }
            _ => {}
        }
    }
    if start < tokens.len() {
        items.push(&tokens[start..]);
    }
    (items, trailing_comma)
}

fn lower_delimited<'a>(
    arena: &mut Arena<'a>,
    prefix: Option<Piece<'a>>,
    tokens: &[Tok<'a>],
    root_data: bool,
    is_fn_params: bool,
) -> Piece<'a> {
    let open = tokens[0];
    let close = tokens[tokens.len() - 1];
    let inner = &tokens[1..tokens.len() - 1];
    let open_doc = arena.text(open.text);
    let close_doc = arena.text(close.text);
    let opening = match prefix {
        Some(p) => arena.concat([p.doc, open_doc]),
        None => open_doc,
    };
    let first_tok = prefix.map_or(open, |p| p.first);
    if inner.is_empty() {
        let doc = arena.concat([opening, close_doc]);
        return Piece {
            doc,
            first: first_tok,
            last: close,
            delimited: None,
            tight_left: is_fn_params,
        };
    }

    let (items, _had_trailing) = split_comma_items(inner);
    let is_paren = open.kind == TokKind::LParen;
    let is_call_or_params = prefix.is_some();
    let is_ascription = is_paren
        && !is_call_or_params
        && !is_fn_params
        && items.len() == 1
        && find_top_level_kind(items[0], TokKind::Colon).is_some();
    let is_group_paren = is_paren && !is_call_or_params && !is_fn_params && items.len() == 1;
    let is_type_args = open.kind == TokKind::LBracket && prefix.is_some();
    let optional_comma = if is_ascription || is_group_paren {
        false
    } else if is_paren {
        is_call_or_params || is_fn_params || items.len() > 1
    } else {
        true
    };
    let has_dot_dot = items
        .last()
        .is_some_and(|it| it.len() == 1 && it[0].text == "..");
    let emit_opt_comma = optional_comma && !has_dot_dot;

    let mut lowered_items = Vec::with_capacity(items.len());
    for item in &items {
        if is_ascription {
            lowered_items.push(lower_ascription(arena, item));
        } else {
            lowered_items.push(lower_expr(arena, item, false));
        }
    }

    let mut docs = Vec::new();
    for (i, item) in lowered_items.iter().enumerate() {
        if i == 0 {
            docs.push(if root_data {
                arena.hard(1)
            } else {
                arena.soft("")
            });
        } else {
            docs.push(arena.text(","));
            docs.push(if root_data {
                arena.hard(1)
            } else {
                arena.soft(" ")
            });
        }
        docs.push(item.doc);
    }
    if emit_opt_comma {
        let comma = arena.text(",");
        if root_data {
            docs.push(comma);
        } else {
            docs.push(arena.break_only(comma));
        }
    }
    docs.push(if root_data {
        arena.hard(1)
    } else {
        arena.soft("")
    });
    let interior = arena.concat(docs);
    let nested = arena.nest(interior);
    let body = arena.concat([opening, nested, close_doc]);

    let hug = if !root_data
        && is_paren
        && is_call_or_params
        && !is_fn_params
        && lowered_items.len() == 1
        && let Some((inner_open, inner_close)) = lowered_items[0].delimited
    {
        Some(Hug {
            body: arena.concat([opening, lowered_items[0].doc, close_doc]),
            opening: arena.concat([opening, inner_open]),
            closing: arena.concat([inner_close, close_doc]),
        })
    } else {
        None
    };

    let doc = if root_data {
        body
    } else {
        arena.group(body, hug)
    };
    let delimited = if is_type_args || is_fn_params || is_group_paren || is_ascription {
        None
    } else {
        Some((opening, close_doc))
    };
    Piece {
        doc,
        first: first_tok,
        last: close,
        delimited,
        tight_left: is_fn_params,
    }
}

fn lower_ascription<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>]) -> Piece<'a> {
    let colon = find_top_level_kind(tokens, TokKind::Colon).unwrap();
    let lhs = lower_expr(arena, &tokens[..colon], false);
    let rhs = lower_expr(arena, &tokens[colon + 1..], false);
    let sp = arena.text(" ");
    let col = arena.text(":");
    let doc = arena.concat([lhs.doc, sp, col, sp, rhs.doc]);
    Piece {
        doc,
        first: lhs.first,
        last: rhs.last,
        delimited: None,
        tight_left: false,
    }
}

fn lower_expr<'a>(arena: &mut Arena<'a>, tokens: &[Tok<'a>], root_data: bool) -> Piece<'a> {
    if tokens.is_empty() {
        unreachable!("empty expression")
    }

    // 1. Parse flat sequence of primary pieces (paths, delimited groups, blocks, terminals).
    let mut parts: Vec<Piece<'a>> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let tok = tokens[i];
        match tok.kind {
            TokKind::LBrace => {
                let end = matching_close(tokens, i);
                parts.push(lower_block(arena, &tokens[i..=end]));
                i = end + 1;
            }
            TokKind::LParen => {
                let end = matching_close(tokens, i);
                let prev_is_callable = parts.last().is_some_and(|p| {
                    p.last.kind == TokKind::Ident && !is_keyword_before_paren(p.last.text)
                });
                let is_fn_params = parts.len() >= 2 && parts[parts.len() - 2].last.text == "fn"
                    || parts.last().is_some_and(|p| p.last.text == "fn");
                let prefix = if prev_is_callable {
                    // For `fn name(...)`, don't absorb `name` into delimited call prefix when `fn` precedes it;
                    // `hirsel fmt` treats Parameters as its own node tight to `name`.
                    if is_fn_params { None } else { parts.pop() }
                } else {
                    None
                };
                let piece = lower_delimited(
                    arena,
                    prefix,
                    &tokens[i..=end],
                    root_data && prefix.is_some(),
                    is_fn_params,
                );
                parts.push(piece);
                i = end + 1;
            }
            TokKind::LBracket => {
                let end = matching_close(tokens, i);
                let prev_is_type = parts.last().is_some_and(|p| {
                    p.last.kind == TokKind::Ident && !is_keyword_before_paren(p.last.text)
                });
                let is_type_generics =
                    parts.len() >= 2 && parts[parts.len() - 2].last.text == "type" && prev_is_type;
                let prefix = if prev_is_type && !is_type_generics {
                    parts.pop()
                } else {
                    None
                };
                let mut piece = lower_delimited(arena, prefix, &tokens[i..=end], false, false);
                if is_type_generics {
                    piece.tight_left = true;
                }
                parts.push(piece);
                i = end + 1;
            }
            TokKind::Dot => {
                // Attach `.seg` to preceding piece as path or projection.
                if let Some(left) = parts.pop()
                    && i + 1 < tokens.len()
                    && matches!(tokens[i + 1].kind, TokKind::Ident | TokKind::Number)
                {
                    let dot = Piece::tok(arena, tok);
                    let seg = Piece::tok(arena, tokens[i + 1]);
                    let doc = arena.concat([left.doc, dot.doc, seg.doc]);
                    parts.push(Piece {
                        doc,
                        first: left.first,
                        last: seg.last,
                        delimited: None,
                        tight_left: left.tight_left,
                    });
                    i += 2;
                } else {
                    parts.push(Piece::tok(arena, tok));
                    i += 1;
                }
            }
            TokKind::Question => {
                if let Some(left) = parts.pop() {
                    let q = Piece::tok(arena, tok);
                    let doc = arena.concat([left.doc, q.doc]);
                    parts.push(Piece {
                        doc,
                        first: left.first,
                        last: q.last,
                        delimited: None,
                        tight_left: left.tight_left,
                    });
                } else {
                    parts.push(Piece::tok(arena, tok));
                }
                i += 1;
            }
            _ => {
                parts.push(Piece::tok(arena, tok));
                i += 1;
            }
        }
    }

    if parts.len() == 1 {
        return parts[0];
    }

    // Assemble sequence with soft continuation breaks matching `lower.rs`.
    let first = parts[0].first;
    let last = parts[parts.len() - 1].last;
    let mut docs = Vec::new();
    let mut idx = 0;
    while idx < parts.len() {
        let cur = parts[idx];
        if idx > 0 {
            let prev = parts[idx - 1];
            // `-> Ret` continuation when Ret is non-composite (single ident/path without `[`/`(`).
            if cur.first.kind == TokKind::Arrow
                && idx + 1 < parts.len()
                && parts[idx + 1].first.kind == TokKind::Ident
                && parts[idx + 1].last.kind != TokKind::RBracket
                && parts[idx + 1].last.kind != TokKind::RParen
            {
                let next = parts[idx + 1];
                let soft = arena.soft(" ");
                let sp = arena.text(" ");
                let cont = arena.concat([soft, cur.doc, sp, next.doc]);
                let nested = arena.nest(cont);
                docs.push(arena.group(nested, None));
                idx += 2;
                continue;
            }
            // `in <ident>` outlives continuation.
            if cur.first.text == "in"
                && idx + 1 < parts.len()
                && parts[idx + 1].first.kind == TokKind::Ident
                && !matches!(prev.last.kind, TokKind::Ident)
            {
                // Keep `for x in y` flat; only break `-> View[...] in api`.
                let next = parts[idx + 1];
                let soft = arena.soft(" ");
                let sp = arena.text(" ");
                let cont = arena.concat([soft, cur.doc, sp, next.doc]);
                let nested = arena.nest(cont);
                docs.push(arena.group(nested, None));
                idx += 2;
                continue;
            }
            // `?=> Variant` continuation wraps the preceding expression so `?=>` breaks
            // before the call arguments when the combined expression overflows.
            if cur.first.kind == TokKind::TryMap && idx + 1 < parts.len() {
                let next = parts[idx + 1];
                let lhs = docs.pop().unwrap_or_default();
                let soft = arena.soft(" ");
                let sp = arena.text(" ");
                let tail = arena.concat([soft, cur.doc, sp, next.doc]);
                let nested = arena.nest(tail);
                let combined = arena.concat([lhs, nested]);
                docs.push(arena.group(combined, None));
                idx += 2;
                continue;
            }
            // `=` or `=>` followed by simple ident/number/string (no call/bracket/try suffix).
            if matches!(prev.last.kind, TokKind::Eq | TokKind::FatArrow)
                && idx + 1 == parts.len()
                && matches!(
                    cur.first.kind,
                    TokKind::Ident | TokKind::Number | TokKind::String
                )
                && matches!(
                    cur.last.kind,
                    TokKind::Ident | TokKind::Number | TokKind::String
                )
            {
                let soft = arena.soft(" ");
                let cont = arena.concat([soft, cur.doc]);
                let nested = arena.nest(cont);
                docs.push(arena.group(nested, None));
                idx += 1;
                continue;
            }
            let sp = space_between(prev, cur);
            if !sp.is_empty() {
                docs.push(arena.text(sp));
            }
        }
        docs.push(cur.doc);
        idx += 1;
    }
    Piece {
        doc: arena.concat(docs),
        first,
        last,
        delimited: None,
        tight_left: parts[0].tight_left,
    }
}
