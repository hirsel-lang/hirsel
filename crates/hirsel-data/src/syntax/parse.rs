use super::lex::{LexOutput, lex_data, lex_schema};
use super::{
    DataParseError, DataSyntax, ItemRange, NodeId, NodeKind, PARSER_NESTING_LIMIT, SyntaxFile,
    Token, TokenId, TokenKind, Tree,
};
use crate::{ErrorKind, ReadFault, Span, error};

pub(crate) fn parse_data(bytes: &[u8]) -> Result<DataSyntax<'_>, DataParseError> {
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
    let range = ItemRange {
        file_offset: 0,
        nodes: 0..parser.tree.nodes.len() as u32,
        root,
    };
    parser.tree.tokens = parser.tokens;
    Ok(DataSyntax {
        text,
        tree: parser.tree,
        range,
    })
}

pub(crate) fn parse_data_file(bytes: &[u8]) -> Result<SyntaxFile, DataParseError> {
    let parsed = parse_data(bytes)?;
    Ok(SyntaxFile {
        source: parsed.text.to_owned(),
        items: vec![parsed.range],
        tree: parsed.tree,
    })
}

pub(crate) fn parse_schema(source: &str) -> Result<SyntaxFile, ReadFault> {
    let output = lex_schema(source)
        .map_err(|_| error(ErrorKind::HostMemory, Span::default()))?
        .map_err(|span| error(ErrorKind::Invalid("schema syntax"), span))?;
    let mut parser = Parser::new(source, output);
    let mut items = Vec::new();
    while !parser.eof() {
        if parser.eat(TokenKind::Semicolon) {
            continue;
        }
        let nodes_start = parser.tree.nodes.len() as u32;
        if let Some(root) = parser.schema_item().map_err(|e| match e {
            DataParseError::HostMemory => error(ErrorKind::HostMemory, Span::default()),
            DataParseError::Nesting(span) => error(ErrorKind::Limit("schema parser"), span),
            DataParseError::Syntax(span) => error(ErrorKind::Invalid("schema syntax"), span),
        })? {
            items.push(ItemRange {
                file_offset: 0,
                nodes: nodes_start..parser.tree.nodes.len() as u32,
                root,
            });
        }
    }
    parser.tree.tokens = parser.tokens;
    Ok(SyntaxFile {
        source: source.to_owned(),
        items,
        tree: parser.tree,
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

    fn at_word(&self, word: &str) -> bool {
        self.token(0).kind == TokenKind::Ident && self.word(0) == word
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

    // ---- Standalone schema declaration parser (used by Descriptor::lower) ----

    fn schema_item(&mut self) -> Parsed<Option<NodeId>> {
        let start = self.pos;
        let mut kids = Vec::new();
        while self.at(TokenKind::At) {
            kids.push(self.schema_attribute()?);
        }
        if self.at_word("pub") {
            let s = self.pos;
            self.bump();
            kids.push(self.node(s, NodeKind::Public, None, &[])?);
        } else if self.at_word("package") {
            let s = self.pos;
            self.bump();
            kids.push(self.node(s, NodeKind::PackageVisibility, None, &[])?);
        }
        if self.at_word("opaque") {
            let s = self.pos;
            self.bump();
            kids.push(self.node(s, NodeKind::Opaque, None, &[])?);
        }
        let decl_kind = if self.at_word("resource") && self.word(1) == "type" {
            self.bump();
            self.bump();
            Some(NodeKind::ResourceType)
        } else if self.at_word("scoped") && self.word(1) == "type" {
            self.bump();
            self.bump();
            Some(NodeKind::ScopedType)
        } else if self.at_word("type") {
            self.bump();
            Some(NodeKind::TypeDecl)
        } else {
            None
        };
        let Some(decl_kind) = decl_kind else {
            self.skip_non_type_item()?;
            return Ok(None);
        };
        let name = self.name()?;
        if self.at(TokenKind::LBracket) {
            let gs = self.pos;
            self.bump();
            let mut params = Vec::new();
            while !self.at(TokenKind::RBracket) && !self.eof() {
                let ps = self.pos;
                let param = self.name()?;
                params.push(self.node(ps, NodeKind::Generic, Some(param), &[])?);
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBracket)?;
            kids.push(self.node(gs, NodeKind::Generics, None, &params)?);
        }
        if self.eat(TokenKind::Colon) {
            let bs = self.pos;
            let mut bounds = Vec::new();
            loop {
                let s = self.pos;
                let bound = self.name()?;
                bounds.push(self.node(s, NodeKind::BoundName, Some(bound), &[])?);
                if !self.eat(TokenKind::Plus) {
                    break;
                }
            }
            kids.push(self.node(bs, NodeKind::Bounds, None, &bounds)?);
        }
        if self.at(TokenKind::LBrace) {
            kids.push(self.schema_fields()?);
        } else if self.eat(TokenKind::Eq) {
            kids.push(self.schema_variants()?);
        } else {
            return Err(DataParseError::Syntax(self.token(0).span));
        }
        Ok(Some(self.node(start, decl_kind, Some(name), &kids)?))
    }

    fn schema_attribute(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        self.expect(TokenKind::At)?;
        let name = self.name()?;
        if self.eat(TokenKind::LParen) {
            let mut depth = 1usize;
            while !self.eof() && depth > 0 {
                match self.token(0).kind {
                    TokenKind::LParen => depth += 1,
                    TokenKind::RParen => depth -= 1,
                    _ => {}
                }
                self.bump();
            }
        }
        self.node(start, NodeKind::Attribute, Some(name), &[])
    }

    fn schema_fields(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        self.expect(TokenKind::LBrace)?;
        let mut fields = Vec::new();
        while !self.at(TokenKind::RBrace) && !self.eof() {
            let fs = self.pos;
            let mut fkids = Vec::new();
            if self.at(TokenKind::At) {
                fkids.push(self.schema_wire_name()?);
            }
            let name = if self.member_at(0) {
                self.bump()
            } else {
                return Err(DataParseError::Syntax(self.token(0).span));
            };
            self.expect(TokenKind::Colon)?;
            fkids.push(self.schema_type()?);
            if self.at_word("was") {
                let ws = self.pos;
                self.bump();
                self.name()?;
                fkids.push(self.node(ws, NodeKind::Was, None, &[])?);
            }
            if self.eat(TokenKind::Eq) {
                fkids.push(self.data_expr()?);
            }
            fields.push(self.node(fs, NodeKind::Field, Some(name), &fkids)?);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.expect(TokenKind::RBrace)?;
        self.node(start, NodeKind::Fields, None, &fields)
    }

    fn schema_variants(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        self.eat(TokenKind::Pipe);
        let mut variants = Vec::new();
        loop {
            let vs = self.pos;
            let mut vkids = Vec::new();
            if self.at(TokenKind::At) {
                vkids.push(self.schema_wire_name()?);
            }
            let name = self.name()?;
            if self.eat(TokenKind::LParen) {
                while !self.at(TokenKind::RParen) && !self.eof() {
                    let ps = self.pos;
                    let mut pkids = Vec::new();
                    if self.at(TokenKind::At) {
                        pkids.push(self.schema_wire_name()?);
                    }
                    let label = if self.member_at(0) && self.token(1).kind == TokenKind::Colon {
                        let tok = self.bump();
                        self.bump();
                        Some(tok)
                    } else {
                        None
                    };
                    pkids.push(self.schema_type()?);
                    if self.at_word("was") {
                        let ws = self.pos;
                        self.bump();
                        self.name()?;
                        pkids.push(self.node(ws, NodeKind::Was, None, &[])?);
                    }
                    vkids.push(self.node(ps, NodeKind::Payload, label, &pkids)?);
                    if !self.eat(TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(TokenKind::RParen)?;
            }
            if self.at_word("was") {
                let ws = self.pos;
                self.bump();
                self.name()?;
                vkids.push(self.node(ws, NodeKind::Was, None, &[])?);
            }
            variants.push(self.node(vs, NodeKind::Variant, Some(name), &vkids)?);
            if !self.eat(TokenKind::Pipe) {
                break;
            }
        }
        self.node(start, NodeKind::Variants, None, &variants)
    }

    fn schema_wire_name(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        self.expect(TokenKind::At)?;
        let name = self.name()?;
        if &self.text[self.tokens[name.0 as usize].span.start as usize
            ..self.tokens[name.0 as usize].span.end as usize]
            != "wire"
        {
            return Err(DataParseError::Syntax(self.tokens[name.0 as usize].span));
        }
        self.expect(TokenKind::LParen)?;
        self.expect(TokenKind::String)?;
        self.expect(TokenKind::RParen)?;
        self.node(start, NodeKind::WireName, Some(name), &[])
    }

    fn schema_type(&mut self) -> Parsed<NodeId> {
        self.enter()?;
        let result = self.schema_type_inner();
        self.depth -= 1;
        result
    }

    fn schema_type_inner(&mut self) -> Parsed<NodeId> {
        let start = self.pos;
        if self.eat(TokenKind::LParen) {
            if self.eat(TokenKind::RParen) {
                return self.node(start, NodeKind::UnitType, None, &[]);
            }
            let first = self.schema_type()?;
            if self.eat(TokenKind::Comma) {
                let mut items = vec![first];
                while !self.at(TokenKind::RParen) && !self.eof() {
                    items.push(self.schema_type()?);
                    if !self.eat(TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(TokenKind::RParen)?;
                return self.node(start, NodeKind::TupleType, None, &items);
            }
            self.expect(TokenKind::RParen)?;
            return self.node(start, NodeKind::GroupType, None, &[first]);
        }
        let first = self.name()?;
        while self.eat(TokenKind::Dot) {
            self.name()?;
        }
        let head = self.node(start, NodeKind::TypePath, Some(first), &[])?;
        if self.eat(TokenKind::LBracket) {
            let mut kids = vec![head];
            while !self.at(TokenKind::RBracket) && !self.eof() {
                kids.push(self.schema_type()?);
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
            self.expect(TokenKind::RBracket)?;
            return self.node(start, NodeKind::TypeArguments, None, &kids);
        }
        Ok(head)
    }

    fn skip_non_type_item(&mut self) -> Parsed<()> {
        if self.at_word("const") {
            self.bump();
            self.name()?;
            self.expect(TokenKind::Colon)?;
            self.schema_type()?;
            self.expect(TokenKind::Eq)?;
            self.skip_balanced_until_top_level();
            return Ok(());
        }
        if self.at_word("fn") || self.at_word("import") || self.at_word("test") {
            self.bump();
            self.skip_balanced_until_top_level();
            return Ok(());
        }
        Err(DataParseError::Syntax(self.token(0).span))
    }

    fn skip_balanced_until_top_level(&mut self) {
        let mut depth = 0usize;
        let mut saw_brace = false;
        while !self.eof() {
            if depth == 0 && (saw_brace || self.starts_top_level_item()) {
                break;
            }
            match self.token(0).kind {
                TokenKind::LBrace => {
                    saw_brace = true;
                    depth += 1;
                    self.bump();
                }
                TokenKind::LParen | TokenKind::LBracket => {
                    depth += 1;
                    self.bump();
                }
                TokenKind::RBrace | TokenKind::RParen | TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    self.bump();
                    if depth == 0 && saw_brace {
                        break;
                    }
                }
                _ => {
                    self.bump();
                }
            }
        }
    }

    fn starts_top_level_item(&self) -> bool {
        if self.at(TokenKind::At) {
            return true;
        }
        self.token(0).kind == TokenKind::Ident
            && matches!(
                self.word(0),
                "pub"
                    | "package"
                    | "type"
                    | "opaque"
                    | "resource"
                    | "scoped"
                    | "fn"
                    | "const"
                    | "import"
                    | "test"
            )
    }
}
