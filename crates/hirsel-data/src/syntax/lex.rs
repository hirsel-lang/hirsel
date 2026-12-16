use super::{Token, TokenKind, byte_value, character_value, hex_bytes};
use crate::Span;
use std::collections::TryReserveError;

#[derive(Default)]
pub(super) struct LexOutput {
    pub tokens: Vec<Token>,
    pub significant: Vec<usize>,
}

pub(super) fn lex_data(text: &str) -> Result<Result<LexOutput, Span>, TryReserveError> {
    lex(text, true)
}

pub(super) fn lex_schema(text: &str) -> Result<Result<LexOutput, Span>, TryReserveError> {
    lex(text, false)
}

fn lex(text: &str, data_only: bool) -> Result<Result<LexOutput, Span>, TryReserveError> {
    let mut scanner = Scanner {
        text,
        bytes: text.as_bytes(),
        pos: 0,
        data_only,
        output: LexOutput::default(),
        first_error: None,
    };
    loop {
        scanner.output.tokens.try_reserve(1)?;
        scanner.output.significant.try_reserve(1)?;
        if scanner.pos == text.len() {
            let span = scanner.span(scanner.pos, scanner.pos);
            scanner.output.significant.push(scanner.output.tokens.len());
            scanner.output.tokens.push(Token {
                kind: TokenKind::Eof,
                span,
            });
            return Ok(Ok(scanner.output));
        }
        scanner.next();
        if let Some(span) = scanner.first_error {
            return Ok(Err(span));
        }
    }
}

struct Scanner<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    data_only: bool,
    output: LexOutput,
    first_error: Option<Span>,
}

impl Scanner<'_> {
    fn span(&self, start: usize, end: usize) -> Span {
        Span {
            start: start as u32,
            end: end as u32,
        }
    }

    fn starts(&self, prefix: &[u8]) -> bool {
        self.bytes[self.pos..].starts_with(prefix)
    }

    fn fail(&mut self, start: usize, end: usize) {
        if self.first_error.is_none() {
            self.first_error = Some(self.span(start, end));
        }
    }

    fn emit(&mut self, start: usize, kind: TokenKind) {
        let index = self.output.tokens.len();
        if !kind.is_trivia() {
            self.output.significant.push(index);
        }
        self.output.tokens.push(Token {
            kind,
            span: self.span(start, self.pos),
        });
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn next(&mut self) {
        self.skip_whitespace();
        if self.pos >= self.bytes.len() {
            return;
        }
        let start = self.pos;
        let byte = self.bytes[start];
        if letter(byte) {
            if byte == b'x' && self.bytes.get(start + 1) == Some(&b'"') {
                self.pos += 2;
                let body = self.pos;
                while self.pos < self.bytes.len()
                    && !matches!(self.bytes[self.pos], b'"' | b'\r' | b'\n')
                {
                    self.pos += 1;
                }
                let end = self.pos;
                let closed = self.bytes.get(end) == Some(&b'"');
                self.pos += usize::from(closed);
                let kind = if closed && hex_bytes(&self.bytes[body..end], |_| {}).is_some() {
                    TokenKind::Bytes
                } else {
                    self.fail(start, self.pos);
                    TokenKind::Invalid
                };
                self.emit(start, kind);
                return;
            }
            if byte == b'r'
                && start + 1 < self.bytes.len()
                && matches!(self.bytes[start + 1], b'"' | b'#')
                && self.raw_start(false).is_some()
            {
                let kind = self.raw_string(false);
                self.emit(start, kind);
                return;
            }
            if byte == b'b' && start + 1 < self.bytes.len() {
                let next = self.bytes[start + 1];
                if next == b'\'' || next == b'"' || (next == b'r' && self.raw_start(true).is_some())
                {
                    let kind = if next == b'\'' {
                        self.character_literal(true)
                    } else if next == b'"' {
                        self.string_literal(true)
                    } else {
                        self.raw_string(true)
                    };
                    self.emit(start, kind);
                    return;
                }
            }
            self.pos += 1;
            while self.pos < self.bytes.len() && name_byte(self.bytes[self.pos]) {
                self.pos += 1;
            }
            let word = &self.text[start..self.pos];
            let kind = match word {
                "true" => TokenKind::KwTrue,
                "false" => TokenKind::KwFalse,
                _ => TokenKind::Ident,
            };
            self.emit(start, kind);
            return;
        }
        let kind = match byte {
            b'(' => {
                self.pos += 1;
                TokenKind::LParen
            }
            b')' => {
                self.pos += 1;
                TokenKind::RParen
            }
            b'[' => {
                self.pos += 1;
                TokenKind::LBracket
            }
            b']' => {
                self.pos += 1;
                TokenKind::RBracket
            }
            b'{' => {
                self.pos += 1;
                TokenKind::LBrace
            }
            b'}' => {
                self.pos += 1;
                TokenKind::RBrace
            }
            b',' => {
                self.pos += 1;
                TokenKind::Comma
            }
            b':' => {
                self.pos += 1;
                TokenKind::Colon
            }
            b'.' => {
                self.pos += 1;
                TokenKind::Dot
            }
            b'-' => {
                self.pos += 1;
                TokenKind::Minus
            }
            b'=' => {
                self.pos += 1;
                TokenKind::Eq
            }
            b'|' => {
                self.pos += 1;
                TokenKind::Pipe
            }
            b'+' => {
                self.pos += 1;
                TokenKind::Plus
            }
            b'@' => {
                self.pos += 1;
                TokenKind::At
            }
            b';' => {
                self.pos += 1;
                TokenKind::Semicolon
            }
            b'/' if self.starts(b"//") => self.line_comment(),
            b'/' if self.starts(b"/*") => {
                self.pos += 2;
                self.skip_to_line_end();
                self.fail(start, self.pos);
                TokenKind::Invalid
            }
            b'"' => self.string_literal(false),
            b'\'' => self.character_literal(false),
            b'0'..=b'9' => self.number(),
            _ if !self.data_only => {
                let (_, slen) = scalar(&self.bytes[self.pos..]);
                self.pos += slen;
                TokenKind::Other
            }
            _ => {
                let (_, slen) = scalar(&self.bytes[self.pos..]);
                self.pos += slen;
                self.fail(start, self.pos);
                TokenKind::Invalid
            }
        };
        self.emit(start, kind);
    }

    fn line_comment(&mut self) -> TokenKind {
        let doc = self.starts(b"///");
        self.pos += 2;
        self.skip_to_line_end();
        if doc {
            TokenKind::DocLine
        } else {
            TokenKind::LineComment
        }
    }

    fn skip_to_line_end(&mut self) {
        while self.pos < self.bytes.len() && !matches!(self.bytes[self.pos], b'\r' | b'\n') {
            let start = self.pos;
            if self.bytes[start].is_ascii() {
                self.pos += 1;
                continue;
            }
            let (ch, len) = scalar(&self.bytes[start..]);
            self.pos += len;
            if ch.is_none_or(bidi) {
                self.fail(start, self.pos);
            }
        }
    }

    fn character_literal(&mut self, byte: bool) -> TokenKind {
        let start = self.pos;
        self.pos += 1 + usize::from(byte);
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b'\n' | b'\r') {
                break;
            }
            self.pos += 1;
            if b == b'\'' {
                break;
            }
            if b == b'\\'
                && self
                    .bytes
                    .get(self.pos)
                    .is_some_and(|n| !matches!(n, b'\n' | b'\r'))
            {
                self.pos += 1;
            }
        }
        let spelling = std::str::from_utf8(&self.bytes[start..self.pos]).ok();
        let valid = if byte {
            spelling.and_then(byte_value).is_some()
        } else {
            spelling.and_then(character_value).is_some()
        };
        if !valid {
            self.fail(start, self.pos);
            return TokenKind::Invalid;
        }
        if byte {
            TokenKind::Byte
        } else {
            TokenKind::Character
        }
    }

    fn raw_start(&self, bytes: bool) -> Option<usize> {
        let prefix: &[u8] = if bytes { b"br" } else { b"r" };
        let rest = self.bytes[self.pos..].strip_prefix(prefix)?;
        let hashes = rest.iter().take_while(|&&b| b == b'#').count();
        (rest.get(hashes) == Some(&b'"')).then_some(hashes)
    }

    fn raw_string(&mut self, bytes: bool) -> TokenKind {
        let start = self.pos;
        let hashes = self.raw_start(bytes).expect("checked raw prefix");
        self.pos += if bytes { 3 } else { 2 };
        self.pos += hashes;
        while self.pos < self.bytes.len() {
            if self.bytes[self.pos] == b'"'
                && self.bytes[self.pos + 1..].len() >= hashes
                && self.bytes[self.pos + 1..self.pos + 1 + hashes]
                    .iter()
                    .all(|&b| b == b'#')
            {
                self.pos += 1 + hashes;
                return if bytes {
                    TokenKind::Bytes
                } else {
                    TokenKind::String
                };
            }
            let at = self.pos;
            if matches!(self.bytes[at], b'\r' | b'\n') {
                self.fail(start, at);
                return TokenKind::Invalid;
            }
            if self.bytes[at].is_ascii() {
                self.pos += 1;
                continue;
            }
            let (ch, len) = scalar(&self.bytes[at..]);
            self.pos += len;
            if ch.is_none() || ch.is_some_and(|c| bidi(c) || (bytes && !c.is_ascii())) {
                self.fail(at, self.pos);
            }
        }
        self.fail(start, self.pos);
        TokenKind::Invalid
    }

    fn string_literal(&mut self, bytes: bool) -> TokenKind {
        let start = self.pos;
        self.pos += if bytes { 2 } else { 1 };
        let mut closed = false;
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b'"' => {
                    self.pos += 1;
                    closed = true;
                    break;
                }
                b'\\' if !self.data_only && !bytes && self.starts(b"\\(") => {
                    self.pos += 2;
                    let mut depth = 1usize;
                    while self.pos < self.bytes.len() && depth > 0 {
                        match self.bytes[self.pos] {
                            b'(' => {
                                depth += 1;
                                self.pos += 1;
                            }
                            b')' => {
                                depth -= 1;
                                self.pos += 1;
                            }
                            b'"' => {
                                self.string_literal(false);
                            }
                            b'\r' | b'\n' => break,
                            _ => self.pos += 1,
                        }
                    }
                }
                b'\r' | b'\n' => break,
                _ => self.literal_unit(bytes),
            }
        }
        if !closed {
            self.fail(start, self.pos);
            return TokenKind::Invalid;
        }
        if bytes {
            TokenKind::Bytes
        } else {
            TokenKind::String
        }
    }

    fn literal_unit(&mut self, bytes: bool) {
        let at = self.pos;
        let b = self.bytes[at];
        if b == b'\\' {
            self.pos += 1;
            match self.bytes.get(self.pos) {
                Some(b'n' | b't' | b'r' | b'0' | b'\\' | b'"' | b'\'') => self.pos += 1,
                Some(b'x') => {
                    self.pos += 1;
                    let ok = self
                        .bytes
                        .get(self.pos..self.pos + 2)
                        .and_then(|s| std::str::from_utf8(s).ok())
                        .and_then(|s| u8::from_str_radix(s, 16).ok())
                        .is_some_and(|n| bytes || n <= 127);
                    if ok {
                        self.pos += 2;
                    } else {
                        self.fail(at, (self.pos + 2).min(self.bytes.len()));
                    }
                }
                Some(b'u') if !bytes => {
                    self.pos += 1;
                    if self.bytes.get(self.pos) != Some(&b'{') {
                        self.fail(at, self.pos);
                        return;
                    }
                    self.pos += 1;
                    let hex_start = self.pos;
                    while self.pos < self.bytes.len()
                        && self.bytes[self.pos].is_ascii_hexdigit()
                        && self.pos - hex_start < 6
                    {
                        self.pos += 1;
                    }
                    let hex_end = self.pos;
                    let closed = self.bytes.get(self.pos) == Some(&b'}');
                    if closed {
                        self.pos += 1;
                    }
                    let ok = closed
                        && hex_end > hex_start
                        && std::str::from_utf8(&self.bytes[hex_start..hex_end])
                            .ok()
                            .and_then(|s| u32::from_str_radix(s, 16).ok())
                            .and_then(char::from_u32)
                            .is_some();
                    if !ok {
                        self.fail(at, self.pos);
                    }
                }
                _ => {
                    if self.pos < self.bytes.len() {
                        let (_, len) = scalar(&self.bytes[self.pos..]);
                        self.pos += len;
                    }
                    self.fail(at, self.pos);
                }
            }
            return;
        }
        if b < 0x20 || b == 0x7f {
            self.pos += 1;
            self.fail(at, self.pos);
            return;
        }
        if b.is_ascii() {
            self.pos += 1;
            return;
        }
        let (ch, len) = scalar(&self.bytes[at..]);
        self.pos += len;
        if ch.is_none() || ch.is_some_and(|c| bidi(c) || (bytes && !c.is_ascii())) {
            self.fail(at, self.pos);
        }
    }

    fn number(&mut self) -> TokenKind {
        let start = self.pos;
        let base = if self.starts(b"0x") {
            16
        } else if self.starts(b"0o") {
            8
        } else if self.starts(b"0b") {
            2
        } else {
            10
        };
        if base != 10 {
            self.pos += 2;
        }
        let mut valid = self.digits(base);
        let mut float = false;
        let projection = self
            .output
            .significant
            .last()
            .is_some_and(|&i| self.output.tokens[i].kind == TokenKind::Dot);
        if base == 10 && !projection {
            if self.bytes.get(self.pos) == Some(&b'.')
                && self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit)
            {
                float = true;
                self.pos += 1;
                valid &= self.digits(10);
            }
            if matches!(self.bytes.get(self.pos), Some(b'e' | b'E')) {
                float = true;
                self.pos += 1;
                if matches!(self.bytes.get(self.pos), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                valid &= self.digits(10);
            }
        }
        let suffix_start = self.pos;
        while self.bytes.get(self.pos).is_some_and(|b| name_byte(*b)) {
            self.pos += 1;
        }
        let suffix = &self.bytes[suffix_start..self.pos];
        if base == 10 && suffix.starts_with(b"f") {
            float = true;
        }
        valid &= if float {
            matches!(suffix, b"" | b"f32" | b"f64")
        } else {
            matches!(
                suffix,
                b"" | b"u8" | b"u16" | b"u32" | b"u64" | b"i8" | b"i16" | b"i32" | b"i64"
            )
        };
        if !valid {
            self.fail(start, self.pos);
            return TokenKind::Invalid;
        }
        if float {
            TokenKind::Float
        } else {
            TokenKind::Integer
        }
    }

    fn digits(&mut self, base: u32) -> bool {
        let start = self.pos;
        let mut previous_digit = false;
        let mut valid = true;
        while let Some(&byte) = self.bytes.get(self.pos) {
            if digit_value(byte).is_some_and(|d| d < base) {
                previous_digit = true;
            } else if byte == b'_' {
                valid &= previous_digit;
                previous_digit = false;
            } else {
                break;
            }
            self.pos += 1;
        }
        valid && previous_digit && self.pos > start
    }
}

fn letter(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn digit_value(b: u8) -> Option<u32> {
    match b {
        b'0'..=b'9' => Some(u32::from(b - b'0')),
        b'a'..=b'f' => Some(u32::from(b - b'a') + 10),
        b'A'..=b'F' => Some(u32::from(b - b'A') + 10),
        _ => None,
    }
}

fn bidi(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

fn scalar(bytes: &[u8]) -> (Option<char>, usize) {
    let text = std::str::from_utf8(bytes).expect("validated UTF-8 input");
    let ch = text.chars().next().expect("non-empty slice");
    (Some(ch), ch.len_utf8())
}
