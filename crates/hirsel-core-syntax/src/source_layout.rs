//! Source identity for the edit loop. Ordinary comments and trailing space
//! preserve the identity when they move no token's line or column.
use hirsel_core_ids::ContentHash;

pub fn lexed_layout(bytes: &[u8], digest: ContentHash) -> ContentHash {
    use crate::{Symbols, TokenKind};
    let Ok(text) = std::str::from_utf8(bytes) else {
        return digest;
    };
    let lexed = crate::lex(text, &mut Symbols::default());
    if !lexed.diagnostics.is_empty() {
        return digest;
    }
    let mut out = b"hirsel.dev-source-layout.v1".to_vec();
    let (mut line, mut line_start, mut scanned) = (1u64, 0, 0);
    for token in &lexed.tokens {
        if matches!(token.kind, TokenKind::LineComment | TokenKind::Eof) {
            continue;
        }
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        for (at, &byte) in bytes[scanned..start].iter().enumerate() {
            if byte == b'\n' {
                line += 1;
                line_start = scanned + at + 1;
            }
        }
        scanned = start;
        let column = text[line_start..start].chars().count() as u64 + 1;
        for word in [line, column, (end - start) as u64] {
            out.extend_from_slice(&word.to_le_bytes());
        }
        out.extend_from_slice(&bytes[start..end]);
    }
    ContentHash::of_bytes(&out)
}
