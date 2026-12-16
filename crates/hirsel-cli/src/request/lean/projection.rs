use super::*;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy)]
pub(super) struct Src<'a> {
    pub(super) item: Item<'a>,
}

impl<'a> Src<'a> {
    pub(super) fn kind(&self, n: NodeId) -> K {
        self.item.tree.node(n).kind
    }
    pub(super) fn kids(&self, n: NodeId) -> &'a [NodeId] {
        self.item.tree.children(n)
    }
    pub(super) fn kid(&self, n: NodeId, i: usize) -> R<NodeId> {
        self.kids(n)
            .get(i)
            .copied()
            .ok_or_else(|| format!("missing child {i} of `{}`", self.text(n)))
    }
    pub(super) fn span(&self, n: NodeId) -> (u32, u32) {
        let s = self.item.tree.node(n).origin.span;
        (s.start, s.end)
    }
    pub(super) fn text(&self, n: NodeId) -> &'a str {
        let (a, b) = self.span(n);
        let o = self.item.file_offset as usize;
        &self.item.text[o + a as usize..o + b as usize]
    }
    pub(super) fn tok(&self, n: NodeId) -> &'a str {
        self.item
            .tree
            .node(n)
            .token
            .map(|t| self.item.tree.token_text(self.item.text, t))
            .unwrap_or("")
    }
    pub(super) fn header(&self, from: NodeId, upto: u32) -> String {
        let (a, _) = self.span(from);
        let o = self.item.file_offset as usize;
        self.item.text[o + a as usize..o + upto as usize]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    pub(super) fn walk(&self, n: NodeId, f: &mut impl FnMut(NodeId)) {
        f(n);
        for &c in self.kids(n) {
            self.walk(c, f);
        }
    }
}

pub(super) struct TypeInfo<'a> {
    pub(super) name: String,
    pub(super) src: Src<'a>,
    pub(super) root: NodeId,
    pub(super) generics: Vec<String>,
    pub(super) body: TypeBody,
    pub(super) dependencies: BTreeSet<String>,
    pub(super) plain: bool,
    pub(super) tables: bool,
    projections: BTreeMap<NodeId, usize>,
    pub(super) order: (usize, usize),
}

#[derive(Deserialize)]
pub(super) enum TypeBody {
    Record(Vec<(String, NodeId)>),
    Variant(Vec<(String, Vec<NodeId>)>),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
pub(super) enum Mode {
    View,
    Mut,
    Take,
}

#[derive(Deserialize)]
pub(super) struct ParamInfo {
    pub(super) name: String,
    pub(super) mode: Mode,
    pub(super) ty: NodeId,
    pub(super) tx: bool,
}

#[derive(Clone, PartialEq, Eq, Deserialize)]
pub(super) enum State {
    Tx,
    Param(String),
    Generic,
}

pub(super) struct FnInfo<'a> {
    pub(super) name: String,
    pub(super) path: DefPath,
    pub(super) src: Src<'a>,
    pub(super) root: NodeId,
    pub(super) generics: Vec<String>,
    pub(super) params: Vec<ParamInfo>,
    pub(super) result: Option<NodeId>,
    pub(super) prog: Option<State>,
    pub(super) order: usize,
    pub(super) refusals: Vec<String>,
}

#[derive(serde::Deserialize, PartialEq, Eq)]
pub(super) enum Effect {
    Pure,
    Result,
    State,
    Program,
}

#[derive(serde::Deserialize)]
pub(super) struct PreludeFn {
    pub(super) path: String,
    pub(super) lean: String,
    pub(super) effect: Effect,
    pub(super) tx_args: Vec<usize>,
    pub(super) mut_out: Option<usize>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Projection {
    owner: String,
    name: String,
    source: String,
    pub(super) value: String,
    lean: String,
}

#[derive(serde::Deserialize)]
pub(super) struct Bindings {
    pub(super) builtins: BTreeMap<String, String>,
    pub(super) constructors: Vec<(String, String, usize)>,
    pub(super) functions: Vec<PreludeFn>,
    pub(super) local: Vec<(Vec<String>, PreludeFn)>,
    fields: Vec<Projection>,
    pub(super) constructor: Option<(String, String, String, String)>,
    pub(super) parameter: Option<(String, String, String, String)>,
}

impl Bindings {
    pub(super) fn load(prefix: &str) -> R<Self> {
        let bytes = hirsel_core_eval::validate::run_program(
            "hirsel.lean-bindings.v1",
            include_bytes!(concat!("../../../lean-bindings.", "ir")),
            include_bytes!(concat!("../../../lean-bindings.", "digest")),
            prefix.as_bytes().to_vec(),
        )?;
        hirsel_core_ids::encoding::read_fixed(&bytes).map_err(|e| e.to_string())
    }

    pub(super) fn local(&self, caller: &str, name: &str) -> Option<&PreludeFn> {
        self.local
            .iter()
            .find(|(callers, f)| f.path == name && callers.iter().any(|c| c == caller))
            .map(|(_, f)| f)
    }
}

pub(super) struct ModuleInfo<'a> {
    pub(super) bindings: &'a Bindings,
    pub(super) prefix: String,
    pub(super) types: BTreeMap<String, TypeInfo<'a>>,
    pub(super) fns: BTreeMap<String, FnInfo<'a>>,
    pub(super) ctors: BTreeMap<String, (String, Option<usize>, String)>,
    pub(super) tables: Option<String>,
}

type Program = dyn Fn(Vec<u8>) -> R<Vec<u8>> + Send + Sync;

fn project<T: serde::de::DeserializeOwned>(input: impl Serialize) -> R<T> {
    static PROGRAM: std::sync::LazyLock<R<Box<Program>>> = std::sync::LazyLock::new(|| {
        Ok(Box::new(hirsel_core_eval::validate::prepare_program(
            "hirsel.lean-syntax.v1",
            include_bytes!(concat!("../../../lean-syntax.", "ir")),
            include_bytes!(concat!("../../../lean-syntax.", "digest")),
        )?))
    });
    let program = PROGRAM.as_ref().map_err(Clone::clone)?;
    let output = program(encode_fixed(&input).map_err(|e| e.to_string())?)?;
    read_fixed(&output).map_err(|e| e.to_string())?
}

#[derive(Serialize)]
struct Node<'a> {
    id: NodeId,
    kind: String,
    token: &'a str,
    text: &'a str,
    children: Vec<usize>,
}

// Child offsets point backwards so the guest can fold even deeply nested types
// without spending an activation per level. Function bodies stay with the emitter.
fn tree(src: Src<'_>, root: NodeId) -> Vec<Node<'_>> {
    fn push<'a>(s: Src<'a>, n: NodeId, nodes: &mut Vec<Node<'a>>) -> usize {
        let children = if s.kind(n) == K::Block {
            vec![]
        } else {
            s.kids(n).iter().map(|&c| push(s, c, nodes)).collect()
        };
        nodes.push(Node {
            id: n,
            kind: format!("{:?}", s.kind(n)),
            token: s.tok(n),
            text: if matches!(s.kind(n), K::Function | K::Block) {
                ""
            } else {
                s.text(n)
            },
            children,
        });
        nodes.len() - 1
    }
    let mut nodes = Vec::new();
    push(src, root, &mut nodes);
    nodes
}

pub(super) fn fn_info<'a>(
    src: Src<'a>,
    root: NodeId,
    path: DefPath,
    order: usize,
) -> R<FnInfo<'a>> {
    let (generics, params, result, prog, refusals) = project(("function", tree(src, root)))?;
    Ok(FnInfo {
        name: src.tok(root).into(),
        path,
        src,
        root,
        generics,
        params,
        result,
        prog,
        order,
        refusals,
    })
}

#[derive(Deserialize)]
struct Declaration {
    generics: Vec<String>,
    body: TypeBody,
    dependencies: BTreeSet<String>,
    plain: bool,
    tables: bool,
    projections: BTreeMap<NodeId, usize>,
}

impl<'a> ModuleInfo<'a> {
    pub(super) fn load_types(&mut self, items: &[(Src<'a>, (usize, usize))]) -> R<()> {
        let trees: Vec<_> = items.iter().map(|(s, _)| tree(*s, s.item.root)).collect();
        let types: Vec<Declaration> = project(("types", &self.bindings.fields, trees))?;
        if types.len() != items.len() {
            bail!("incomplete Lean declaration projection");
        }
        for (&(src, order), d) in items.iter().zip(types) {
            let root = src.item.root;
            let name = src.tok(root).to_owned();
            self.types.insert(
                name.clone(),
                TypeInfo {
                    name,
                    src,
                    root,
                    order,
                    generics: d.generics,
                    body: d.body,
                    dependencies: d.dependencies,
                    plain: d.plain,
                    tables: d.tables,
                    projections: d.projections,
                },
            );
        }
        Ok(())
    }

    pub(super) fn projected_field(&self, t: &TypeInfo, ty: NodeId) -> Option<&Projection> {
        self.tables.as_ref()?;
        t.projections.get(&ty).map(|&i| &self.bindings.fields[i])
    }

    pub(super) fn field_ty(&self, t: &TypeInfo, ty: NodeId) -> R<String> {
        match self.projected_field(t, ty) {
            Some(p) => Ok(p.lean.clone()),
            None => self.ty(t.src, ty, &t.generics),
        }
    }

    pub(super) fn ty(&self, src: Src, n: NodeId, generics: &[String]) -> R<String> {
        let arities: Vec<_> = self
            .types
            .iter()
            .map(|(name, t)| (name, t.generics.len()))
            .collect();
        project(("render", generics, arities, &self.tables, tree(src, n)))
    }
}
