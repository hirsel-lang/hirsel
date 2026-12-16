use super::*;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use hirsel_core_ir::{CarrierKind, RaiseCause};
use hirsel_core_layout::{PtRef, RefVisit, SigRef, TypeRef};

type Program<'a> = dyn Fn(Vec<u8>) -> R<Vec<u8>> + 'a;

pub(super) fn prepare() -> R<impl Fn(Vec<u8>) -> R<Vec<u8>>> {
    hirsel_core_eval::validate::prepare_program(
        "hirsel.lean-audit.v1",
        include_bytes!(concat!("../../../lean-audit.", "ir")),
        include_bytes!(concat!("../../../lean-audit.", "digest")),
    )
}

fn run<T: serde::de::DeserializeOwned>(
    program: &Program<'_>,
    facts: impl serde::Serialize,
) -> R<T> {
    let output = program(encode_fixed(&facts).map_err(|e| e.to_string())?)?;
    read_fixed(&output).map_err(|e| e.to_string())
}

pub(super) fn declaration(program: &Program<'_>, m: &ModuleInfo, t: &TypeInfo) -> R<Vec<String>> {
    let nodes: Vec<_> = match &t.body {
        TypeBody::Record(fs) => fs.iter().map(|(_, n)| n).collect(),
        TypeBody::Variant(cs) => cs.iter().flat_map(|(_, ps)| ps).collect(),
    };
    let errors: Vec<_> = nodes
        .into_iter()
        .filter_map(|&n| m.ty(t.src, n, &t.generics).err())
        .collect();
    run(program, ("type", &t.name, errors))
}

pub(super) fn syntax(program: &Program<'_>, fx: &mut Fx<'_, '_>) -> R<Vec<String>> {
    let f = fx.f;
    let s = fx.s;
    let mut errors = Vec::new();
    let mut calls = Vec::new();
    let mut inspect = |n, role, first, second| {
        if let Err(e) = fx.m.ty(s, n, &f.generics) {
            errors.push((role, first, second, e));
        }
    };
    for p in &f.params {
        inspect(p.ty, "param", p.tx, false);
    }
    if let Some(r) = f.result {
        inspect(r, "result", false, false);
        if s.kind(r) == K::TypeArguments {
            for &arg in s.kids(r).iter().skip(1).take(2) {
                inspect(arg, "argument", false, false);
            }
        }
    }
    s.walk(f.root, &mut |n| match s.kind(n) {
        K::Let | K::LetMut => {
            if let [pat, ty, value] = s.kids(n) {
                inspect(
                    *ty,
                    "let",
                    s.kind(*pat) == K::ConstructorPattern,
                    s.kind(*value) == K::Block,
                );
            }
        }
        K::Call => calls.push(n),
        _ => {}
    });
    let calls: Vec<_> = calls
        .into_iter()
        .filter_map(|n| fx.resolve(n).err())
        .collect();
    run(
        program,
        ("syntax", &f.name, f.prog.is_some(), errors, calls),
    )
}

struct References<'a> {
    ir: &'a Module,
    stack: Vec<usize>,
}

impl RefVisit for References<'_> {
    fn ty(&mut self, r: TypeRef) {
        self.stack.push(r.index());
    }
    fn pointee(&mut self, p: PtRef) {
        self.ir.pointees[p.index()].for_each_ref(self);
    }
    fn sig(&mut self, s: SigRef) {
        let sig = &self.ir.signatures[s.index()];
        for p in &sig.params {
            if let IrParam::Address {
                place: hirsel_core_ir::PlaceTy::Declared(t),
                ..
            } = p
            {
                self.stack.push(t.index());
            }
        }
        if let Some(dest) = sig.dest {
            self.stack.push(dest.index());
        }
    }
}

fn shapes(ir: &Module, root: usize) -> Vec<(&str, bool, String, Option<String>)> {
    let mut refs = References {
        ir,
        stack: vec![root],
    };
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    while let Some(t) = refs.stack.pop() {
        if seen.insert(t) {
            let shape = &ir.types[t];
            rows.push((
                shape.name.as_str(),
                shape.repr == hirsel_core_layout::Repr::Resource,
                format!("{:?}", shape.repr),
                shape
                    .finalizer
                    .as_ref()
                    .map(|_| format!("{:?}", shape.finalizer)),
            ));
            shape.for_each_ref(&mut refs);
        }
    }
    rows
}

macro_rules! variant {
    ($value:expr, $ty:ident; $($name:ident)*) => {
        match $value { $($ty::$name { .. } => stringify!($name),)* }
    }
}

fn kind(inst: &Inst) -> &'static str {
    variant!(inst, Inst;
        Const ReadStatic FunctionRef DescriptorRef Unary Binary Compare Convert IntArith
        MulAdd ScalarUnary Address Read Store StorageLive StorageDead UpdateMask Call Pointer
        Alloc Free FrameAdmit FrameActive FrameRefund Copy Grow Case SetCase RegionOpen
        RegionClose Trim LimitEnter LimitExit Drop Share Release TryUnwrap Step PromoteFrame
        LayoutConst CompactWidth Simd SimdTernary SimdShuffle SimdExtract PutLanes BuiltinUse
        LoopIteration Move Prefetch StackCheck Closure Carrier SeqPush SeqPop SeqTruncate
        Exchange
    )
}

#[derive(serde::Deserialize)]
struct Report {
    params: usize,
    drops: usize,
    refused: Vec<String>,
    unresolved: Vec<String>,
}

pub(super) fn body(
    program: &Program<'_>,
    fx: &mut Fx<'_, '_>,
    sig: &hirsel_core_ir::Signature,
    emitted: bool,
) -> R<()> {
    let params: Vec<_> =
        fx.f.params
            .iter()
            .map(|p| (&p.name, format!("{:?}", p.mode)))
            .collect();
    let loans: Vec<_> = sig
        .params
        .iter()
        .map(|p| match p {
            IrParam::Address { loan, .. } => Some(format!("{loan:?}")),
            IrParam::Value(_) | IrParam::Own(_) | IrParam::Borrow { .. } => None,
        })
        .collect();
    let mut spans = BTreeSet::new();
    fx.s.walk(fx.f.root, &mut |n| {
        spans.insert(fx.s.span(n));
    });
    let site = |span: Option<(u32, u32)>| {
        (
            span,
            span.is_some_and(|s| spans.contains(&s)),
            span.is_some_and(|s| fx.joined_ir.contains(&s)),
            span.is_some_and(|s| fx.joined_failures.contains(&s)),
        )
    };
    let body = fx.join.body;
    let mut rows = Vec::new();
    let mut builtins = Vec::new();
    for (i, inst) in body.insts.iter().enumerate() {
        let span = body.inst_anchors[i].map(|a| (a.start, a.end));
        let mut drops = Vec::new();
        let mut detail = "";
        let mut runtime = None;
        match inst {
            Inst::Call { call } => match body.calls[call.index()].callee {
                Callee::Direct(_) => detail = "Direct",
                Callee::Indirect(_) => detail = "Indirect",
                Callee::Closure(_) => detail = "Closure",
                Callee::PackExport(_) => detail = "PackExport",
                Callee::Runtime(op) => {
                    detail = "Runtime";
                    runtime = Some(format!("{op:?}"));
                }
            },
            Inst::Carrier { kind, .. } => {
                detail = variant!(kind, CarrierKind;
                    Empty Block Slice Column Static StaticComputed DescriptorIdentity DescriptorRevision
                    Frame MapStrongEmpty MapGroups FrozenView LocatorWindow StaticLocator
                )
            }
            Inst::Drop { ty, .. } => drops = shapes(fx.join.ir, ty.index()),
            Inst::BuiltinUse { definition } => {
                if let Some(span) = span {
                    builtins.push((span, definition.to_string()));
                }
            }
            _ => {}
        }
        let name = kind(inst);
        let fails = inst.can_fail(body);
        let count = fx.stats.kinds.entry(name.into()).or_default();
        count.0 += 1;
        count.1 += usize::from(fails);
        rows.push((
            name,
            fails,
            site(span),
            detail,
            runtime,
            drops,
            fx.join.direct_path(inst),
        ));
    }
    let raises: Vec<_> = body
        .blocks
        .iter()
        .zip(&body.terminators)
        .filter_map(|(block, term)| {
            let hirsel_core_ir::Terminator::Raise { cause, .. } = term else {
                return None;
            };
            Some((
                variant!(cause, RaiseCause; Bounds Capacity Assert Unwrap Fail),
                format!("{cause:?}"),
                site(block.anchor.map(|a| (a.start, a.end))),
            ))
        })
        .collect();
    let report: Report = run(
        program,
        (
            "body", &fx.f.name, emitted, params, loans, builtins, rows, raises,
        ),
    )?;
    fx.stats.params_checked = report.params;
    fx.stats.drops_checked = report.drops;
    fx.stats.refused = report.refused;
    fx.stats.unresolved_ir = report.unresolved;
    Ok(())
}
