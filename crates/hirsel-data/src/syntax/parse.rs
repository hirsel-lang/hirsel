use super::lex::{LexOutput, lex_data};
use super::{
    DataParseError, NodeId, NodeKind, PARSER_NESTING_LIMIT, Syntax, SyntaxFile, Token, TokenId,
    TokenKind, Tree,
};
use crate::Span;

pub(crate) fn parse_data(bytes: &[u8]) -> Result<Syntax<&str>, DataParseError> {
    if bytes.len() > u32::MAX as usize {
        return Err(DataParseError::Nesting(Span::default()));
    }
    let text = std::str::from_utf8(bytes).map_err(|err| {
        let start = err.valid_up_to();
        let end = err.error_len().map_or(bytes.len(), |size| start + size);
        DataParseError::Syntax(Span {
            start: start as u32,
            end: end as u32,
        })
    })?;
    let output = lex_data(text)
        .map_err(|_| DataParseError::HostMemory)?
        .map_err(DataParseError::Syntax)?;
    let mut parser = Parser::new(text, output);
    let root = parser.data_document()?;
    parser.tree.tokens = parser.tokens;
    Ok(Syntax {
        source: text,
        tree: parser.tree,
        root,
    })
}

pub(crate) fn parse_data_file(bytes: &[u8]) -> Result<SyntaxFile, DataParseError> {
    let parsed = parse_data(bytes)?;
    Ok(SyntaxFile {
        source: parsed.source.to_owned(),
        root: parsed.root,
        tree: parsed.tree,
    })
}

struct Parser<'a> {
    text: &'a str,
    tokens: Vec<Token>,
    significant: Vec<usize>,
    pos: usize,
    depth: usize,
    tree: Tree,
}

type Parsed<T> = Result<T, DataParseError>;

impl<'a> Parser<'a> {
    fn new(text: &'a str, output: LexOutput) -> Self {
        Self {
            text,
            tokens: output.tokens,
            significant: output.significant,
            pos: 0,
            depth: 0,
            tree: Tree::default(),
        }
    }

    fn index(&self) -> usize {
        self.significant[self.pos]
    }

    fn token(&self, ahead: usize) -> Token {
        let idx = self
            .significant
            .get(self.pos + ahead)
            .copied()
            .unwrap_or(*self.significant.last().unwrap());
        self.tokens[idx]
    }

    fn word(&self, ahead: usize) -> &'a str {
        let span = self.token(ahead).span;
        &self.text[span.start as usize..span.end as usize]
    }

    fn eof(&self) -> bool {
        self.token(0).kind == TokenKind::Eof
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.token(0).kind == kind
    }

    fn bump(&mut self) -> TokenId {
        let id = TokenId(self.index() as u32);
        if self.pos + 1 < self.significant.len() {
            self.pos += 1;
        }
        id
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: TokenKind) -> Parsed<TokenId> {
        if self.at(kind) {
            Ok(self.bump())
        } else {
            Err(DataParseError::Syntax(self.token(0).span))
        }
    }

    fn name(&mut self) -> Parsed<TokenId> {
        let tok = self.token(0);
        if tok.kind == TokenKind::Ident && self.word(0) != "_" {
            Ok(self.bump())
        } else {
            Err(DataParseError::Syntax(tok.span))
        }
    }

    fn member_at(&self, ahead: usize) -> bool {
        let tok = self.token(ahead);
        (tok.kind == TokenKind::Ident && self.word(ahead) != "_") || tok.kind.is_keyword()
    }

    fn enter(&mut self) -> Parsed<()> {
        if self.depth >= PARSER_NESTING_LIMIT {
            return Err(DataParseError::Nesting(self.token(0).span));
        }
        self.depth += 1;
        Ok(())
    }

    fn node(
        &mut self,
        start_pos: usize,
        kind: NodeKind,
        token: Option<TokenId>,
        kids: &[NodeId],
    ) -> Parsed<NodeId> {
        let first_idx = self.significant[start_pos];
        let last_idx = self
            .significant
            .get(self.pos.saturating_sub(1))
            .copied()
            .unwrap_or(first_idx);
        let span = if self.pos > start_pos {
            Span {
                start: self.tokens[first_idx].span.start,
                end: self.tokens[last_idx].span.end,
            }
        } else {
            let at = self.tokens[first_idx].span.start;
            Span { start: at, end: at }
        };
        let tok_end = if self.pos > start_pos {
            last_idx as u32 + 1
        } else {
            first_idx as u32
        };
        self.tree
            .push_node(kind, token, span, first_idx as u32..tok_end, kids)
            .map_err(|_| DataParseError::HostMemory)
    }

    fn data_document(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        let module = self.name()?;
        self.expect(TokenKind::Dot)?;
        self.name()?;
        let head = self.node(start, NodeKind::Path, Some(module), &[])?;
        self.expect(TokenKind::LParen)?;
        let mut children = Vec::new();
        children
            .try_reserve(1)
            .map_err(|_| DataParseError::HostMemory)?;
        children.push(head);
        self.list_into(TokenKind::RParen, &mut children, Self::call_argument)?;
        if !self.eof() {
            return Err(DataParseError::Syntax(self.token(0).span));
        }
        self.node(start, NodeKind::Call, None, &children)
    }

    fn list_into(
        &mut self,
        close: TokenKind,
        out: &mut Vec<NodeId>,
        mut item: impl FnMut(&mut Self) -> Parsed<NodeId>,
    ) -> Parsed<()> {
        while !self.at(close) && !self.eof() {
            let entry = item(self)?;
            out.try_reserve(1).map_err(|_| DataParseError::HostMemory)?;
            out.push(entry);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.expect(close)?;
        Ok(())
    }

    fn call_argument(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        if self.member_at(0) && self.token(1).kind == TokenKind::Colon {
            let label = self.bump();
            self.bump();
            let value = self.data_expr()?;
            return self.node(start, NodeKind::LabelledArgument, Some(label), &[value]);
        }
        self.data_expr()
    }

    fn data_expr(&mut self) -> Parsed<NodeId> {
        self.enter()?;
        let result = self.data_expr_inner();
        self.depth -= 1;
        result
    }

    fn data_expr_inner(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        match self.token(0).kind {
            TokenKind::Minus => {
                let op = self.bump();
                let operand = self.data_expr()?;
                self.node(start, NodeKind::Unary, Some(op), &[operand])
            }
            TokenKind::KwTrue
            | TokenKind::KwFalse
            | TokenKind::Character
            | TokenKind::Byte
            | TokenKind::String
            | TokenKind::Bytes
            | TokenKind::Integer
            | TokenKind::Float => {
                let tok = self.bump();
                self.node(start, NodeKind::Literal, Some(tok), &[])
            }
            TokenKind::LBracket => {
                self.bump();
                let mut elements = Vec::new();
                self.list_into(TokenKind::RBracket, &mut elements, Self::data_expr)?;
                self.node(start, NodeKind::Array, None, &elements)
            }
            TokenKind::LParen => {
                self.bump();
                if self.eat(TokenKind::RParen) {
                    return self.node(start, NodeKind::Unit, None, &[]);
                }
                let first = self.data_expr()?;
                if self.eat(TokenKind::Comma) {
                    let mut elements = Vec::new();
                    elements
                        .try_reserve(1)
                        .map_err(|_| DataParseError::HostMemory)?;
                    elements.push(first);
                    self.list_into(TokenKind::RParen, &mut elements, Self::data_expr)?;
                    return self.node(start, NodeKind::Tuple, None, &elements);
                }
                self.expect(TokenKind::RParen)?;
                self.node(start, NodeKind::Group, None, &[first])
            }
            TokenKind::Ident => {
                let first = self.name()?;
                while self.eat(TokenKind::Dot) {
                    self.name()?;
                }
                let path = self.node(start, NodeKind::Path, Some(first), &[])?;
                if self.eat(TokenKind::LParen) {
                    let mut children = Vec::new();
                    children
                        .try_reserve(1)
                        .map_err(|_| DataParseError::HostMemory)?;
                    children.push(path);
                    self.list_into(TokenKind::RParen, &mut children, Self::call_argument)?;
                    return self.node(start, NodeKind::Call, None, &children);
                }
                Ok(path)
            }
            _ => Err(DataParseError::Syntax(self.token(0).span)),
        }
    }
}
