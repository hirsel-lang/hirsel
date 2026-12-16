use super::diagnostics::{self, Diagnostic};
use super::documents::{Encoding, Position, Text};
use super::navigation::{Location, absolute, project, range};
use super::snapshot::EditorSnapshot;
use crate::data_check::{self, Sites, Verdict};
use hirsel_core_driver::CheckProduct;
use hirsel_core_syntax::{
    Item, NodeKind, ParseMode, Span, Symbols, TokenId, TokenKind, lex, parse_data_file,
};
use hirsel_data::{Body, Descriptor, Field, Fields, Limits, Outcome, Report, Shape};
use hirsel_pkg::{package_files::open_directory, package_workspace::Workspace};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub(super) fn is_config(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension == "hcfg")
}

pub(super) struct ConfigSchema {
    pub(super) schemas: Schemas,
    pub(super) sites: Option<Arc<Sites>>,
}

pub(super) enum Schemas {
    BuiltIn(Vec<&'static Descriptor>),
    Registered(Arc<Descriptor>),
}

impl Schemas {
    pub(super) fn list(&self) -> Vec<&Descriptor> {
        match self {
            Self::BuiltIn(schemas) => schemas.clone(),
            Self::Registered(schema) => vec![schema],
        }
    }
}

pub(super) fn check(
    path: &Path,
    text: &Text,
    schemas: &[&Descriptor],
    sites: Option<&Sites>,
) -> Vec<Diagnostic> {
    match data_check::read(&text.bytes, schemas) {
        Verdict::Report(report) => self::report(path, text, &report, sites),
        _ => Vec::new(),
    }
}

fn report(path: &Path, text: &Text, error: &Report, sites: Option<&Sites>) -> Vec<Diagnostic> {
    if error
        .issues
        .first()
        .is_some_and(|issue| issue.message == "data syntax")
    {
        let syntax = diagnostics::syntax(path, text, ParseMode::Data);
        if !syntax.is_empty() {
            return syntax;
        }
    }
    let mut diagnostics: Vec<_> = error
        .issues
        .iter()
        .map(|issue| {
            Diagnostic::document(
                path,
                data_check::syntax_span(issue.primary.span),
                Some(issue.code.clone()),
                data_check::message(issue),
                issue
                    .related
                    .iter()
                    .map(|origin| {
                        (
                            path.to_owned(),
                            data_check::syntax_span(origin.span),
                            data_check::role(origin.role),
                        )
                    })
                    .collect(),
            )
        })
        .collect();
    if let Some(message) = data_check::status(error) {
        let rule: Vec<(PathBuf, Span, &'static str)> = match &error.outcome {
            Outcome::ValidatorFault(site) => sites
                .and_then(|sites| {
                    let rule = sites.rule(&site.source)?;
                    Some((sites.files[rule.file].clone(), rule.name, "rule"))
                })
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        diagnostics.push(Diagnostic::document(
            path,
            Span::default(),
            None,
            message,
            rule,
        ));
    }
    diagnostics
}

pub(super) fn unresolved(
    path: &Path,
    root: &data_check::DocumentRoot,
    unresolved: &data_check::Unresolved,
) -> Diagnostic {
    Diagnostic::document(
        path,
        root.span,
        Some(unresolved.code().into()),
        unresolved.to_string(),
        Vec::new(),
    )
}

pub(super) fn unavailable(path: &Path, root: &data_check::DocumentRoot, why: &str) -> Diagnostic {
    Diagnostic::document(
        path,
        root.span,
        Some("data.unavailable".into()),
        format!("validation unavailable: {why}"),
        Vec::new(),
    )
}

impl EditorSnapshot {
    pub(super) fn configuration(&mut self, path: &Path, error: impl ToString) {
        if is_config(path)
            && self
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.path() == path)
        {
            return;
        }
        let diagnostic = if is_config(path) {
            let span = self
                .origins
                .get(path)
                .and_then(|text| data_check::document_root(&text.bytes))
                .map_or_else(Default::default, |root| root.span);
            Diagnostic::document(
                path,
                span,
                Some("config.workspace".into()),
                error.to_string(),
                Vec::new(),
            )
        } else {
            Diagnostic::configuration(path, error.to_string())
        };
        self.diagnostics.push(diagnostic);
    }

    pub(super) fn authority_problem(
        &mut self,
        workspace: &Workspace,
        path: &Path,
        product: &CheckProduct,
    ) {
        let violations = product.authority_violations();
        if violations.is_empty() {
            if let Some(refusal) = product.authority_refusal() {
                self.configuration(path, refusal);
            }
            return;
        }

        for violation in violations {
            let site =
                violation
                    .row
                    .rsplit_once(": dependencies.")
                    .and_then(|(manifest, alias)| {
                        let manifest = Path::new(manifest);
                        if !workspace
                            .members
                            .values()
                            .any(|member| member.manifest_path == manifest)
                        {
                            return None;
                        }
                        let directory = open_directory(manifest.parent()?).ok()?;
                        let captured = workspace.captured_manifest(&directory).ok()??;
                        let span = authority_span(&captured.bytes, alias)?;
                        self.origins.entry(manifest.to_owned()).or_insert_with(|| {
                            Text::new(bytes::Bytes::from_owner(captured.bytes.clone()))
                        });
                        Some((manifest, span))
                    });
            let (path, span) = site.unwrap_or((path, Default::default()));
            let diagnostic = Diagnostic::document(
                path,
                span,
                Some("CAP-10".into()),
                violation.render_message(),
                Vec::new(),
            );
            if !self.diagnostics.contains(&diagnostic) {
                self.diagnostics.push(diagnostic);
            }
        }
    }
}

fn authority_span(bytes: &[u8], alias: &str) -> Option<Span> {
    use hirsel_config_schema::{
        Config, Limits,
        PathPart::{Field, Index, Key},
        pkg_v1,
    };
    let document = hirsel_data::structure(
        bytes,
        &[pkg_v1::Package::schema(), pkg_v1::Workspace::schema()],
        Limits::default(),
    )
    .ok()?;
    let mut row = if document.schema.root() == "Workspace" {
        vec![Field("root_package".into()), Index(0)]
    } else {
        Vec::new()
    };
    row.extend([Field("dependencies".into()), Key(alias.into())]);
    let key = document.key_origin(&row)?.span;
    row.push(Field("authority".into()));
    Some(data_check::syntax_span(
        document.literal_span(&row).unwrap_or(key),
    ))
}

#[derive(serde::Serialize)]
struct Edge<'a>(&'a str, String, usize);

#[derive(Default, serde::Serialize)]
struct TypeRow<'a>(&'static str, &'a str, &'a str, Vec<Edge<'a>>);

#[derive(Default)]
struct Types<'a>(Vec<TypeRow<'a>>);

impl<'a> Types<'a> {
    fn push(&mut self, row: TypeRow<'a>) -> usize {
        let index = self.0.len();
        self.0.push(row);
        index
    }

    fn shape(&mut self, shape: &Shape) -> usize {
        let row = match shape {
            Shape::Named(index) => return *index,
            Shape::Unit => TypeRow("Unit", "", "", vec![]),
            Shape::Scalar(s) => TypeRow("Scalar", "", s.name(), vec![]),
            Shape::Tuple(types) => TypeRow("Tuple", "", "", self.positions(types)),
            Shape::Option(inner) | Shape::Map(inner) | Shape::List(inner) => {
                let tag = match shape {
                    Shape::Option(_) => "Option",
                    Shape::Map(_) => "Map",
                    _ => "List",
                };
                TypeRow(
                    tag,
                    "",
                    "",
                    self.positions(std::slice::from_ref(inner.as_ref())),
                )
            }
        };
        self.push(row)
    }

    fn positions(&mut self, types: &[Shape]) -> Vec<Edge<'a>> {
        types
            .iter()
            .map(|ty| Edge("", String::new(), self.shape(ty)))
            .collect()
    }

    fn fields(&mut self, fields: &'a [Field]) -> Vec<Edge<'a>> {
        fields
            .iter()
            .map(|f| {
                Edge(
                    &f.name,
                    f.default
                        .as_ref()
                        .map(ToString::to_string)
                        .unwrap_or_default(),
                    self.shape(&f.shape),
                )
            })
            .collect()
    }

    fn rows(schema: &'a Descriptor) -> Vec<TypeRow<'a>> {
        let mut rows = Self::default();
        rows.0.resize_with(schema.types().len(), TypeRow::default);
        for (i, ty) in schema.types().iter().enumerate() {
            let (kind, edges) = match &ty.body {
                Body::Record(fields) => ("Record", rows.fields(fields)),
                Body::Sum(cases) => (
                    "Sum",
                    cases
                        .iter()
                        .map(|case| {
                            let row = match &case.fields {
                                Fields::Labelled(fields) => {
                                    TypeRow("Labelled", "", "", rows.fields(fields))
                                }
                                Fields::Positional(types) => {
                                    TypeRow("Positional", "", "", rows.positions(types))
                                }
                            };
                            Edge(&case.name, String::new(), rows.push(row))
                        })
                        .collect(),
                ),
            };
            rows.0[i] = TypeRow(kind, &ty.module, &ty.name, edges);
        }
        rows.0
    }
}

fn query<T: serde::de::DeserializeOwned>(
    item: Item<'_>,
    schema: &ConfigSchema,
    offset: usize,
    prefix: Option<&str>,
    colon: bool,
) -> Option<T> {
    let tree = item.tree;
    let token_text = |t| tree.token_text(item.text, t);
    let head = tree.node(*tree.children(item.root).first()?);
    let mut tokens = head
        .origin
        .tokens
        .clone()
        .map(TokenId)
        .filter(|t| !tree.tokens[t.0 as usize].kind.is_trivia())
        .map(token_text);
    let (module, _, root) = (tokens.next()?, tokens.next()?, tokens.next()?);
    let descriptor = schema
        .schemas
        .list()
        .into_iter()
        .find(|s| s.module() == module && s.root() == root)?;
    let mut path = Vec::new();
    let mut id = item.root;
    loop {
        let node = tree.node(id);
        let children = tree.children(id);
        let child = children.iter().position(|&id| {
            let span = absolute(item, tree.node(id).origin.span);
            (span.start as usize..span.end as usize).contains(&offset)
        });
        let mut labels = Vec::new();
        let kind = match node.kind {
            NodeKind::Call => {
                for &arg in children.iter().skip(1) {
                    let arg = tree.node(arg);
                    if arg.kind == NodeKind::LabelledArgument {
                        labels.push(token_text(arg.token?));
                    }
                }
                "Call"
            }
            NodeKind::LabelledArgument => "Label",
            NodeKind::Path => "Path",
            NodeKind::Group => "Group",
            NodeKind::Array => "Array",
            NodeKind::Tuple => "Tuple",
            _ => "Other",
        };
        let token = match node.kind {
            NodeKind::Call => tree.node(*children.first()?).token,
            NodeKind::Path => node
                .origin
                .tokens
                .clone()
                .rev()
                .map(TokenId)
                .find(|t| tree.tokens[t.0 as usize].kind == TokenKind::Ident),
            _ => node.token,
        };
        let span = if id == item.root {
            absolute(item, head.origin.span)
        } else {
            token
                .map(|t| tree.tokens[t.0 as usize].span)
                .unwrap_or_default()
        };
        path.push((
            kind,
            child.unwrap_or(usize::MAX),
            token.map_or("", token_text),
            span.start as usize,
            span.end as usize,
            labels,
        ));
        let Some(index) = child else { break };
        id = children[index];
    }
    project((
        5u8,
        prefix.is_some(),
        prefix.unwrap_or(""),
        colon,
        offset,
        Types::rows(descriptor),
        path,
    ))
}

#[derive(serde::Deserialize)]
struct Occurrence {
    start: u64,
    end: u64,
    module: String,
    owner: String,
    case: String,
    field: String,
    markdown: String,
}

impl Occurrence {
    fn site<'a>(&self, sites: &'a Sites) -> Option<&'a data_check::Site> {
        let case = (!self.case.is_empty()).then_some(self.case.as_str());
        let field = (!self.field.is_empty()).then_some(self.field.as_str());
        if case.is_none() && field.is_none() {
            sites.declaration(&self.module, &self.owner)
        } else {
            sites.member(&self.module, &self.owner, case, field)
        }
    }
}

fn occurrence(
    text: &Text,
    schema: &ConfigSchema,
    position: Position,
    encoding: Encoding,
) -> Option<(Occurrence, Span)> {
    if text.bytes.len() > Limits::default().input_bytes {
        return None;
    }
    let syntax = parse_data_file(&text.bytes).ok()?;
    let found: Occurrence = query(
        syntax.item(0),
        schema,
        text.offset(position, encoding)?,
        None,
        false,
    )?;
    let span = Span {
        start: found.start.try_into().ok()?,
        end: found.end.try_into().ok()?,
    };
    Some((found, span))
}

pub(super) fn hover(
    text: &Text,
    schema: &ConfigSchema,
    position: Position,
    encoding: Encoding,
) -> Option<Value> {
    let (mut found, span) = occurrence(text, schema, position, encoding)?;
    if let Some(doc) = schema
        .sites
        .as_deref()
        .and_then(|sites| found.site(sites))
        .and_then(|site| site.doc.as_deref())
    {
        found.markdown.push_str("\n\n");
        found.markdown.push_str(doc);
    }
    Some(
        json!({"contents": {"kind": "markdown", "value": found.markdown}, "range": range(text, span, encoding)?}),
    )
}

pub(super) fn definition(
    text: &Text,
    schema: &ConfigSchema,
    position: Position,
    encoding: Encoding,
) -> Option<(Span, Location)> {
    let (found, span) = occurrence(text, schema, position, encoding)?;
    let sites = schema.sites.as_deref()?;
    let site = found.site(sites)?;
    Some((
        span,
        Location {
            path: sites.files[site.file].clone(),
            selection: site.name,
            declaration: site.span,
        },
    ))
}

pub(super) fn complete(
    text: &Text,
    schema: &ConfigSchema,
    position: Position,
    encoding: Encoding,
) -> Option<Value> {
    let limit = Limits::default().input_bytes;
    if text.bytes.len() > limit {
        return None;
    }
    let source = std::str::from_utf8(&text.bytes).ok()?;
    let offset = text.offset(position, encoding)?;
    let scanned = lex(source, &mut Symbols::default());
    let tokens = scanned
        .tokens
        .iter()
        .map(|t| {
            let kind = match t.kind {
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
        .collect::<Vec<_>>();
    let (start, end, colon, closing): (usize, usize, bool, Option<String>) =
        project((4u8, offset, tokens))?;
    let mut probe = format!("{}hirsel_editor_cursor", source.get(..start)?);
    let marker_end = probe.len();
    probe.push_str(source.get(end..)?);
    let parse = |s: &str| {
        (s.len() <= limit)
            .then(|| parse_data_file(s.as_bytes()).ok())
            .flatten()
    };
    let syntax = parse(&probe).or_else(|| {
        probe.truncate(marker_end);
        probe.push_str(closing.as_deref()?);
        parse(&probe)
    })?;
    let items: Vec<(String, u8, String, String)> = query(
        syntax.item(0),
        schema,
        start,
        Some(source.get(start..offset)?),
        colon,
    )?;
    let replace = range(
        text,
        Span {
            start: start as u32,
            end: end as u32,
        },
        encoding,
    )?;
    Some(items.into_iter().map(|(label, kind, detail, new_text)| json!({
        "label": label, "kind": kind, "detail": detail, "textEdit": {"range": replace, "newText": new_text},
    })).collect())
}
