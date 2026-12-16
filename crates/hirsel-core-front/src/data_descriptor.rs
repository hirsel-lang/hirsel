use super::*;
use hirsel_core_syntax::{NodeKind, TokenId, TokenKind};
use hirsel_data::{
    Body, Case, Descriptor, ErrorKind, Field, Fields, LiteralKind, Nominal, ReadFault, Scalar,
    SchemaLimits, Shape, Span as DataSpan, Value,
};
use std::collections::{BTreeMap, BTreeSet};

pub trait DataDeclarations: Sync {
    fn data_item(&self, at: ItemRef) -> Item<'_>;
    fn data_target(&self, at: ItemRef, node: NodeId) -> Option<Target>;
}

impl DataDeclarations for Program<'_> {
    fn data_item(&self, at: ItemRef) -> Item<'_> {
        self.item(at)
    }

    fn data_target(&self, at: ItemRef, node: NodeId) -> Option<Target> {
        self.target(at, node).copied()
    }
}

impl Program<'_> {
    pub fn data_descriptor(&self, root: &DefPath, alias: &str) -> Result<Descriptor, ReadFault> {
        self.data_schema(root, alias)
            .map(|(descriptor, _)| descriptor)
    }

    pub fn data_schema(
        &self,
        root: &DefPath,
        alias: &str,
    ) -> Result<(Descriptor, Vec<DeclId>), ReadFault> {
        let Some(Def::Type(root_id)) = self.def(root) else {
            return Err(ReadFault::resource(ErrorKind::Invalid(
                "data root declaration is unavailable",
            )));
        };
        let owner = |id: DeclId| -> &dyn DataDeclarations {
            if id.index() < self.decls.base_len() {
                self.library_data.expect("library declarations")
            } else {
                self
            }
        };
        let item = |id: DeclId| owner(id).data_item(self.decls[id.index()].at);
        lower_resolved(
            alias,
            root_id,
            self.schema_limits,
            item,
            |id, node| match owner(id).data_target(self.decls[id.index()].at, node)? {
                Target::Builtin(symbol) => {
                    Some(ResolvedType::Core(self.index.symbols.text(symbol)))
                }
                Target::Definition(def) => {
                    let Def::Type(d) = self.by_definition[def.0 as usize]? else {
                        return None;
                    };
                    let decl = &self.decls[d.index()];
                    if is_core_prelude(&decl.path, &[]) {
                        return Some(ResolvedType::Core(&decl.path.0.name));
                    }
                    let path = &decl.path.0;
                    let module = if path.package == root.0.package && path.modules == root.0.modules
                    {
                        alias.into()
                    } else {
                        format!(
                            "{}@{}/{}",
                            path.package.name,
                            path.package.version,
                            path.modules.join(".")
                        )
                    };
                    Some(ResolvedType::Nominal { module, item: d })
                }
                _ => None,
            },
        )
    }
}

enum ResolvedType<'a, D> {
    Core(&'a str),
    Nominal { module: String, item: D },
}

#[derive(Clone, Copy)]
struct Site<'a>(Item<'a>, NodeId);

impl<'a> Site<'a> {
    fn kids(self) -> impl ExactSizeIterator<Item = Site<'a>> + Clone {
        self.0
            .tree
            .children(self.1)
            .iter()
            .map(move |&id| Self(self.0, id))
    }
    fn kind(self) -> NodeKind {
        self.0.tree.node(self.1).kind
    }
    fn token(self) -> Option<&'a str> {
        self.0
            .tree
            .node(self.1)
            .token
            .map(|t| self.0.tree.token_text(self.0.text, t))
    }
    fn span(self) -> DataSpan {
        let relative = self.0.tree.node(self.1).origin.span;
        DataSpan {
            start: self.0.file_offset + relative.start,
            end: self.0.file_offset + relative.end,
        }
    }
    fn words(self) -> impl Iterator<Item = &'a str> {
        self.0
            .tree
            .node(self.1)
            .origin
            .tokens
            .clone()
            .filter(move |&i| !self.0.tree.tokens[i as usize].kind.is_trivia())
            .map(move |i| self.0.tree.token_text(self.0.text, TokenId(i)))
    }
    fn error(self, msg: &'static str) -> ReadFault {
        ReadFault {
            kind: ErrorKind::Invalid(msg),
            span: self.span(),
        }
    }
}

fn lower_resolved<'a, D: Copy>(
    module: &str,
    root: D,
    limits: SchemaLimits,
    item: impl Fn(D) -> Item<'a>,
    resolve: impl Fn(D, NodeId) -> Option<ResolvedType<'a, D>>,
) -> Result<(Descriptor, Vec<D>), ReadFault> {
    let mut cx = Lower {
        item: &item,
        resolve: &resolve,
        instances: BTreeMap::new(),
        types: Vec::new(),
        owners: Vec::new(),
        work: limits.nodes(),
        depth: limits.depth(),
    };
    cx.nominal(root, module, vec![], 0)?;
    if !matches!(cx.types[0].body, Body::Record(_)) {
        let root = item(root);
        return Err(Site(root, root.root).error("root must be a concrete record"));
    }
    let descriptor = Descriptor::from_parts(module.into(), cx.types)?;
    Ok((descriptor, cx.owners))
}

struct Lower<'a, 'm, D> {
    item: &'m dyn Fn(D) -> Item<'a>,
    resolve: &'m dyn Fn(D, NodeId) -> Option<ResolvedType<'a, D>>,
    instances: BTreeMap<(String, String, Vec<Shape>), usize>,
    types: Vec<Nominal>,
    owners: Vec<D>,
    work: usize,
    depth: usize,
}

type Params<'a> = BTreeMap<&'a str, Shape>;

impl<'a, D: Copy> Lower<'a, '_, D> {
    fn charge(&mut self, at: Site, depth: usize) -> Result<(), ReadFault> {
        if depth >= self.depth {
            return Err(ReadFault {
                kind: ErrorKind::Limit("host.data.schema_depth"),
                span: at.span(),
            });
        }
        if self.work == 0 {
            return Err(ReadFault {
                kind: ErrorKind::Limit("host.data.schema_nodes"),
                span: at.span(),
            });
        }
        self.work -= 1;
        Ok(())
    }

    fn nominal(
        &mut self,
        owner: D,
        module: &str,
        args: Vec<Shape>,
        depth: usize,
    ) -> Result<Shape, ReadFault> {
        let item = (self.item)(owner);
        let decl = Site(item, item.root);
        self.charge(decl, depth)?;
        let name = decl
            .token()
            .ok_or_else(|| decl.error("expected data type declaration"))?;
        let key = (module.to_owned(), name.to_owned(), args);
        if let Some(&idx) = self.instances.get(&key) {
            return Ok(Shape::Named(idx));
        }
        let args = &key.2;
        if decl.kind() != NodeKind::TypeDecl
            || decl.kids().any(|x| {
                !matches!(
                    x.kind(),
                    NodeKind::Public
                        | NodeKind::PackageVisibility
                        | NodeKind::Generics
                        | NodeKind::Bounds
                        | NodeKind::Fields
                        | NodeKind::Variants
                ) && !(x.kind() == NodeKind::Attribute && x.token() == Some("validate"))
            })
        {
            return Err(decl.error("type has no structural data representation"));
        }
        let formal: Vec<_> = decl
            .kids()
            .filter(|n| n.kind() == NodeKind::Generics)
            .flat_map(|n| n.kids())
            .collect();
        if formal.len() != args.len() || formal.iter().any(|f| f.kind() != NodeKind::Generic) {
            return Err(decl.error("type arguments"));
        }
        let codec = decl
            .kids()
            .filter(|k| k.kind() == NodeKind::Bounds)
            .flat_map(|k| k.kids())
            .any(|k| k.token() == Some("codec"));
        let args_size = args.iter().map(shape_nodes).sum::<usize>();
        self.work = self.work.checked_sub(args_size).ok_or_else(|| ReadFault {
            kind: ErrorKind::Limit("host.data.schema_nodes"),
            span: decl.span(),
        })?;
        let params = formal
            .iter()
            .map(|f| f.token().unwrap())
            .zip(args.iter().cloned())
            .collect();
        let index = self.types.len();
        self.instances.insert(key, index);
        self.owners.push(owner);
        self.types.push(Nominal {
            module: module.into(),
            name: name.to_owned(),
            body: Body::Record(vec![]),
            validate: decl
                .kids()
                .find(|x| x.kind() == NodeKind::Attribute)
                .and_then(|x| x.words().nth(3))
                .map(str::to_owned),
        });
        let mut seen = BTreeSet::new();
        let body = decl
            .kids()
            .find(|x| matches!(x.kind(), NodeKind::Fields | NodeKind::Variants))
            .ok_or_else(|| decl.error("expected data record or sum"))?;
        self.types[index].body = if body.kind() == NodeKind::Fields {
            Body::Record(self.fields(owner, body, &params, depth + 1, codec)?)
        } else {
            let mut cases = Vec::new();
            for case in body.kids() {
                if case.kind() != NodeKind::Variant || !seen.insert(case.token()) {
                    return Err(case.error("unsupported or duplicate data case"));
                }
                let fields = if case
                    .kids()
                    .find(|f| f.kind() == NodeKind::Payload)
                    .is_some_and(|f| f.token().is_some())
                {
                    Fields::Labelled(self.fields(owner, case, &params, depth + 1, false)?)
                } else {
                    Fields::Positional(
                        case.kids()
                            .filter(|f| f.kind() == NodeKind::Payload)
                            .map(|f| {
                                self.shape(owner, f.kids().next().unwrap(), &params, depth + 1)
                            })
                            .collect::<Result<_, _>>()?,
                    )
                };
                cases.push(Case {
                    name: case.token().unwrap().into(),
                    fields,
                });
            }
            Body::Sum(cases)
        };
        Ok(Shape::Named(index))
    }

    fn fields(
        &mut self,
        owner: D,
        node: Site<'a>,
        params: &Params<'a>,
        depth: usize,
        codec: bool,
    ) -> Result<Vec<Field>, ReadFault> {
        let mut fields = Vec::new();
        let mut seen = BTreeSet::new();
        for field in node
            .kids()
            .filter(|f| !matches!(f.kind(), NodeKind::Was | NodeKind::WireName))
        {
            if !matches!(field.kind(), NodeKind::Field | NodeKind::Payload)
                || !seen.insert(field.token())
            {
                return Err(field.error("unsupported or duplicate data field"));
            }
            let mut kids = field.kids().filter(|n| n.kind() != NodeKind::WireName);
            let shape = self.shape(owner, kids.next().unwrap(), params, depth)?;
            let default = match kids.find(|n| n.kind() != NodeKind::Was) {
                None => None,
                Some(n) if !codec => return Err(n.error("field default requires codec")),
                Some(n) if matches!(shape, Shape::Option(_)) && n.token() == Some("None") => None,
                Some(n) => {
                    let Shape::Scalar(s) = shape else {
                        return Err(n.error("non-scalar default"));
                    };
                    Some(
                        parse_scalar_default(s, n)?
                            .ok_or_else(|| n.error("invalid scalar default"))?,
                    )
                }
            };
            fields.push(Field {
                name: field.token().unwrap().into(),
                shape,
                default,
            });
        }
        Ok(fields)
    }

    fn shape(
        &mut self,
        owner: D,
        at: Site<'a>,
        params: &Params<'a>,
        depth: usize,
    ) -> Result<Shape, ReadFault> {
        self.charge(at, depth)?;
        let mut kids = at.kids();
        let head = match at.kind() {
            NodeKind::UnitType => return Ok(Shape::Unit),
            NodeKind::GroupType => {
                return self.shape(owner, kids.next().unwrap(), params, depth + 1);
            }
            NodeKind::TupleType => {
                return Ok(Shape::Tuple(
                    kids.map(|n| self.shape(owner, n, params, depth + 1))
                        .collect::<Result<_, _>>()?,
                ));
            }
            NodeKind::TypeArguments => kids.next().unwrap(),
            NodeKind::TypePath => at,
            _ => return Err(at.error("unsupported data type")),
        };
        let args = kids
            .map(|n| self.shape(owner, n, params, depth + 1))
            .collect::<Result<Vec<_>, _>>()?;
        if args.is_empty()
            && head.words().count() == 1
            && let Some(param) = head.token().and_then(|n| params.get(n))
        {
            self.work = self
                .work
                .checked_sub(shape_nodes(param))
                .ok_or_else(|| ReadFault {
                    kind: ErrorKind::Limit("host.data.schema_nodes"),
                    span: at.span(),
                })?;
            return Ok(param.clone());
        }
        let name = match (self.resolve)(owner, head.1)
            .ok_or_else(|| head.error("unresolved data type"))?
        {
            ResolvedType::Nominal { module, item } => {
                return self.nominal(item, &module, args, depth + 1);
            }
            ResolvedType::Core(name) => name,
        };
        if args.is_empty()
            && let Some(s) = Scalar::parse(name)
        {
            return Ok(Shape::Scalar(s));
        }
        let mut args = args.into_iter();
        Ok(match (name, args.len()) {
            ("Option", 1) => Shape::Option(Box::new(args.next().unwrap())),
            ("List", 1) => Shape::List(Box::new(args.next().unwrap())),
            ("Map", 2) if args.next() == Some(Shape::Scalar(Scalar::String)) => {
                Shape::Map(Box::new(args.next().unwrap()))
            }
            ("Map", _) => return Err(at.error("map requires String keys and one value type")),
            _ => return Err(at.error("unsupported data type")),
        })
    }
}

fn parse_scalar_default(scalar: Scalar, at: Site<'_>) -> Result<Option<Value>, ReadFault> {
    let negative = at.kind() == NodeKind::Unary && at.token() == Some("-");
    let leaf = if negative {
        at.kids().next().unwrap()
    } else {
        at
    };
    if leaf.kind() != NodeKind::Literal {
        return Ok(None);
    }
    let token = leaf.0.tree.node(leaf.1).token.unwrap();
    let kind = match leaf.0.tree.tokens[token.0 as usize].kind {
        TokenKind::KwTrue | TokenKind::KwFalse => LiteralKind::Bool,
        TokenKind::Character => LiteralKind::Char,
        TokenKind::Byte => LiteralKind::Byte,
        TokenKind::String => LiteralKind::String,
        TokenKind::Bytes => LiteralKind::Bytes,
        TokenKind::Integer => LiteralKind::Integer,
        TokenKind::Float => LiteralKind::Float,
        _ => return Ok(None),
    };
    let raw = leaf.token().unwrap();
    scalar.parse_literal(raw, kind, negative)
}

fn shape_nodes(shape: &Shape) -> usize {
    1 + match shape {
        Shape::List(s) | Shape::Map(s) | Shape::Option(s) => shape_nodes(s),
        Shape::Tuple(ts) => ts.iter().map(shape_nodes).sum(),
        _ => 0,
    }
}

#[cfg(test)]
#[path = "data_descriptor_tests.rs"]
mod tests;
