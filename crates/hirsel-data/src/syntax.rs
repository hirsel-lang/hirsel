//! Self-contained bounded lexer, parser and literal decoder for HCFG data
//! documents and standalone schema declarations.

mod lex;
mod parse;

use crate::Span;
use std::ops::Range;

pub(crate) use parse::{parse_data, parse_data_file, parse_schema};

/// The significant tokens of an HCFG data document as written, or `None` when it does not lex.
pub fn data_tokens(text: &str) -> Option<Vec<(&str, Span)>> {
    let lexed = lex::lex_data(text).ok()?.ok()?;
    Some(
        lexed
            .significant
            .iter()
            .map(|&i| lexed.tokens[i])
            .filter(|t| t.kind != TokenKind::Eof)
            .map(|t| (&text[t.span.start as usize..t.span.end as usize], t.span))
            .collect(),
    )
}

pub(crate) const PARSER_NESTING_LIMIT: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TokenId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TokenKind {
    Ident,
    KwTrue,
    KwFalse,
    Character,
    Byte,
    String,
    Bytes,
    Integer,
    Float,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Comma,
    Colon,
    Dot,
    Minus,
    Eq,
    Pipe,
    Plus,
    At,
    Semicolon,
    LineComment,
    DocLine,
    Other,
    Eof,
    Invalid,
}

impl TokenKind {
    pub(crate) fn is_trivia(self) -> bool {
        matches!(self, Self::LineComment | Self::DocLine)
    }

    pub(crate) fn is_keyword(self) -> bool {
        matches!(self, Self::KwTrue | Self::KwFalse)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NodeKind {
    // Data document nodes
    Path,
    Call,
    LabelledArgument,
    Array,
    Tuple,
    Group,
    Unit,
    Unary,
    Literal,
    // Schema declaration nodes
    TypeDecl,
    ResourceType,
    ScopedType,
    Public,
    PackageVisibility,
    Opaque,
    Generics,
    Generic,
    Bounds,
    BoundName,
    Fields,
    Field,
    Variants,
    Variant,
    Payload,
    Attribute,
    Was,
    WireName,
    UnitType,
    GroupType,
    TupleType,
    TypeArguments,
    TypePath,
}

#[derive(Clone, Debug)]
pub(crate) struct NodeOrigin {
    pub span: Span,
    pub tokens: Range<u32>,
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub kind: NodeKind,
    pub token: Option<TokenId>,
    pub origin: NodeOrigin,
    children: Range<u32>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Tree {
    pub tokens: Vec<Token>,
    pub nodes: Vec<Node>,
    children: Vec<NodeId>,
}

impl Tree {
    pub(crate) fn node(&self, id: NodeId) -> &Node {
        &self.nodes[id.0 as usize]
    }

    pub(crate) fn children(&self, id: NodeId) -> &[NodeId] {
        let range = &self.nodes[id.0 as usize].children;
        &self.children[range.start as usize..range.end as usize]
    }

    pub(crate) fn token_text<'a>(&self, source: &'a str, id: TokenId) -> &'a str {
        let span = self.tokens[id.0 as usize].span;
        &source[span.start as usize..span.end as usize]
    }

    pub(crate) fn push_node(
        &mut self,
        kind: NodeKind,
        token: Option<TokenId>,
        span: Span,
        tokens: Range<u32>,
        kids: &[NodeId],
    ) -> Result<NodeId, std::collections::TryReserveError> {
        self.children.try_reserve(kids.len())?;
        let start = self.children.len() as u32;
        self.children.extend_from_slice(kids);
        let end = self.children.len() as u32;
        self.nodes.try_reserve(1)?;
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node {
            kind,
            token,
            origin: NodeOrigin { span, tokens },
            children: start..end,
        });
        Ok(id)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct ItemRange {
    pub file_offset: u32,
    pub nodes: Range<u32>,
    pub root: NodeId,
}

#[derive(Clone, Copy)]
pub(crate) struct Item<'a> {
    pub text: &'a str,
    pub tree: &'a Tree,
    pub range: &'a ItemRange,
    pub file_offset: u32,
    pub root: NodeId,
}

#[derive(Debug)]
pub(crate) struct SyntaxFile {
    pub source: String,
    pub items: Vec<ItemRange>,
    pub tree: Tree,
}

impl SyntaxFile {
    pub(crate) fn item(&self, index: usize) -> Item<'_> {
        let range = &self.items[index];
        Item {
            text: &self.source,
            tree: &self.tree,
            range,
            file_offset: range.file_offset,
            root: range.root,
        }
    }

    pub(crate) fn items(&self) -> impl Iterator<Item = Item<'_>> {
        (0..self.items.len()).map(move |i| self.item(i))
    }
}

pub(crate) struct DataSyntax<'a> {
    text: &'a str,
    tree: Tree,
    range: ItemRange,
}

impl DataSyntax<'_> {
    pub(crate) fn item(&self) -> Item<'_> {
        Item {
            text: self.text,
            tree: &self.tree,
            range: &self.range,
            file_offset: self.range.file_offset,
            root: self.range.root,
        }
    }
}

pub(crate) enum DataParseError {
    Syntax(Span),
    Nesting(Span),
    HostMemory,
}

pub(crate) fn character_value(spelling: &str) -> Option<char> {
    quoted_scalar(spelling.strip_prefix('\'')?.strip_suffix('\'')?, false)
}

pub(crate) fn byte_value(spelling: &str) -> Option<u8> {
    let body = spelling.strip_prefix("b'")?.strip_suffix('\'')?;
    u8::try_from(quoted_scalar(body, true)?).ok()
}

fn quoted_scalar(body: &str, hex: bool) -> Option<char> {
    let mut chars = body.chars();
    let first = chars.next()?;
    let value = if first == '\\' {
        match chars.next()? {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '0' => '\0',
            '\\' => '\\',
            '"' => '"',
            '\'' => '\'',
            'x' => {
                let high = chars.next()?.to_digit(16)?;
                let low = chars.next()?.to_digit(16)?;
                let n = high * 16 + low;
                if !hex && n > 127 {
                    return None;
                }
                char::from_u32(n)?
            }
            'u' if !hex => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut value = 0u32;
                let mut count = 0;
                loop {
                    let c = chars.next()?;
                    if c == '}' {
                        break;
                    }
                    count += 1;
                    if count > 6 || !c.is_ascii_hexdigit() {
                        return None;
                    }
                    value = value.checked_mul(16)?.checked_add(c.to_digit(16)?)?;
                }
                if count == 0 {
                    return None;
                }
                char::from_u32(value)?
            }
            _ => return None,
        }
    } else {
        if first <= '\u{1f}'
            || first == '\u{7f}'
            || matches!(
                first,
                '\'' | '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            )
        {
            return None;
        }
        if hex && !first.is_ascii() {
            return None;
        }
        first
    };
    chars.next().is_none().then_some(value)
}

/// Caller must reserve at least `spelling.len()` bytes; decoded output never exceeds input length.
pub(crate) fn quoted_into(spelling: &str, bytes: bool, out: &mut Vec<u8>) -> Option<()> {
    if bytes && let Some(hex) = spelling.strip_prefix("x\"") {
        return hex_bytes(hex.strip_suffix('"')?.as_bytes(), |byte| out.push(byte));
    }
    let spelling = if bytes {
        spelling.strip_prefix('b')?
    } else {
        spelling
    };
    if let Some(raw) = spelling.strip_prefix('r') {
        let hashes = raw.len() - raw.trim_start_matches('#').len();
        let body = raw[hashes..].strip_prefix('"')?;
        let body = body.strip_suffix(&raw[..hashes])?.strip_suffix('"')?;
        out.extend_from_slice(body.as_bytes());
        return Some(());
    }
    cooked_into(spelling.strip_prefix('"')?.strip_suffix('"')?, bytes, out)
}

pub(crate) fn hex_bytes(mut body: &[u8], mut emit: impl FnMut(u8)) -> Option<()> {
    while let Some((&first, rest)) = body.split_first() {
        body = rest;
        if matches!(first, b' ' | b'\t') {
            continue;
        }
        let (&second, rest) = body.split_first()?;
        let high = char::from(first).to_digit(16)?;
        let low = char::from(second).to_digit(16)?;
        emit((high * 16 + low) as u8);
        body = rest;
    }
    Some(())
}

pub(crate) fn cooked_into(body: &str, bytes: bool, out: &mut Vec<u8>) -> Option<()> {
    let body = body.as_bytes();
    let mut i = 0;
    while i < body.len() {
        if body[i] != b'\\' {
            out.push(body[i]);
            i += 1;
            continue;
        }
        let b = match *body.get(i + 1)? {
            b'n' => b'\n',
            b't' => b'\t',
            b'r' => b'\r',
            b'0' => 0,
            c @ (b'\\' | b'"' | b'\'') => c,
            b'x' => {
                let hex = std::str::from_utf8(body.get(i + 2..i + 4)?).ok()?;
                i += 2;
                u8::from_str_radix(hex, 16).ok()?
            }
            b'u' if !bytes => {
                let close = i + body[i..].iter().position(|&c| c == b'}')?;
                let hex = std::str::from_utf8(body.get(i + 3..close)?).ok()?;
                let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                i = close + 1;
                continue;
            }
            _ => return None,
        };
        out.push(b);
        i += 2;
    }
    Some(())
}
