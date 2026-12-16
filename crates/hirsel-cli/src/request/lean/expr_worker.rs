use super::*;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn run_program<T: serde::de::DeserializeOwned>(
    input: impl Serialize,
) -> R<(Effects, Result<T, String>)> {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.lean-expr-emit.v1",
                include_bytes!(concat!("../../../lean-expr-emit.", "ir")),
                include_bytes!(concat!("../../../lean-expr-emit.", "digest")),
            )
            .expect("sealed lean expr emit worker"),
        )
    });
    let bytes = encode_fixed(&input).map_err(|e| e.to_string())?;
    read_fixed(&PROGRAM(bytes)?).map_err(|e| e.to_string())
}

#[derive(Deserialize)]
struct Effects {
    calls_joined: u64,
    builtins_joined: u64,
    helpers: u64,
    ctors: u64,
    compares_joined: u64,
    literals_joined: u64,
    literals_unanchored: u64,
    unresolved_syntax: Vec<String>,
    joined_ir: Vec<(u32, u32)>,
    joined_failures: Vec<(u32, u32)>,
}

#[derive(Deserialize)]
enum ResolvedOut {
    Ctor(String, Option<u64>),
    Extracted(String),
    Prelude(bool, u64),
    Builtin(String),
}

#[derive(Serialize)]
struct SynNode<'a> {
    kind: u8,
    kind_debug: String,
    tok: &'a str,
    text: &'a str,
    span: (u32, u32),
    kids: Vec<u64>,
    ir_has_call_or_builtin: bool,
    ir_builtins: Vec<String>,
    ir_directs: Vec<String>,
    ir_consts: Vec<(u64, Option<(bool, u8)>)>,
    ir_is_compare: bool,
    ir_has_unsigned_add: bool,
    ir_single_unsigned_const: Option<(u64, u8)>,
}

fn kind_tag(k: K) -> (u8, String) {
    let tag = match k {
        K::Path => 0,
        K::Literal => 1,
        K::Unit => 2,
        K::Tuple => 3,
        K::Index => 4,
        K::Group => 5,
        K::Unary => 6,
        K::Binary => 7,
        K::Projection => 8,
        K::Call => 9,
        K::Try => 10,
        K::If => 11,
        K::Block => 12,
        K::ExpressionStatement => 13,
        K::ConditionLet => 14,
        K::OrPattern => 15,
        K::LabelledArgument => 16,
        K::BindPattern => 17,
        K::TakePattern => 18,
        K::TakeMutPattern => 19,
        K::MutPattern => 20,
        K::Wildcard => 21,
        K::LiteralPattern => 22,
        K::TuplePattern => 23,
        K::ConstructorPattern => 24,
        K::PatternField => 25,
        other => return (255, format!("{other:?}")),
    };
    (tag, String::new())
}

fn empty_node<'b>(text: &'b str) -> SynNode<'b> {
    SynNode {
        kind: 255,
        kind_debug: String::new(),
        tok: "",
        text,
        span: (0, 0),
        kids: Vec::new(),
        ir_has_call_or_builtin: false,
        ir_builtins: Vec::new(),
        ir_directs: Vec::new(),
        ir_consts: Vec::new(),
        ir_is_compare: false,
        ir_has_unsigned_add: false,
        ir_single_unsigned_const: None,
    }
}

fn effect_tag(e: &Effect) -> u8 {
    match e {
        Effect::Pure => 0,
        Effect::Result => 1,
        Effect::State => 2,
        Effect::Program => 3,
    }
}

impl<'a, 'm> Fx<'a, 'm> {
    pub(super) fn state_param(&self) -> Option<&str> {
        match &self.f.prog {
            Some(State::Param(p)) => Some(p),
            _ => None,
        }
    }

    pub(super) fn is_tx(&self, name: &str) -> bool {
        self.f.params.iter().any(|p| p.tx && p.name == name)
    }

    fn lower_node(&self, nodes: &mut Vec<SynNode<'a>>, n: NodeId) -> u64 {
        let idx = nodes.len() as u64;
        let span = self.s.span(n);
        let (kind, kind_debug) = kind_tag(self.s.kind(n));
        let insts: Vec<&Inst> = self.join.at(span).collect();
        let ir_has_call_or_builtin = insts
            .iter()
            .any(|i| matches!(i, Inst::Call { .. } | Inst::BuiltinUse { .. }));
        let ir_builtins = insts
            .iter()
            .filter_map(|i| match i {
                Inst::BuiltinUse { definition } => Some(definition.to_string()),
                _ => None,
            })
            .collect();
        let ir_directs = insts
            .iter()
            .filter_map(|i| self.join.direct_path(i))
            .collect();
        let ir_consts = insts
            .iter()
            .filter_map(|i| match i {
                Inst::Const { result, bits } => Some((
                    *bits,
                    self.join.body.values[result.index()]
                        .int()
                        .map(|(s, w)| (s, w as u8)),
                )),
                _ => None,
            })
            .collect();
        let ir_is_compare = insts.iter().any(|i| matches!(i, Inst::Compare { .. }))
            || insts.iter().any(|i| {
                matches!(
                    i,
                    Inst::Call { call }
                        if matches!(
                            self.join.body.calls[call.index()].callee,
                            Callee::Runtime(RtOp::CompareBytes)
                        )
                )
            });
        let ir_has_unsigned_add = insts.iter().any(|i| {
            matches!(
                i,
                Inst::Binary {
                    op: hirsel_core_ir::BinaryOp::Add,
                    left,
                    ..
                } if self.join.body.values[left.index()]
                    .int()
                    .is_some_and(|(signed, _)| !signed)
            )
        });
        let ir_single_unsigned_const = match insts.as_slice() {
            [Inst::Const { result, bits }] => match self.join.body.values[result.index()].int() {
                Some((false, width)) => Some((*bits, width as u8)),
                _ => None,
            },
            _ => None,
        };
        nodes.push(SynNode {
            kind,
            kind_debug,
            tok: self.s.tok(n),
            text: self.s.text(n),
            span,
            kids: Vec::new(),
            ir_has_call_or_builtin,
            ir_builtins,
            ir_directs,
            ir_consts,
            ir_is_compare,
            ir_has_unsigned_add,
            ir_single_unsigned_const,
        });
        let kids: Vec<u64> = self
            .s
            .kids(n)
            .iter()
            .map(|&c| self.lower_node(nodes, c))
            .collect();
        nodes[idx as usize].kids = kids;
        idx
    }

    fn run_nodes<'b, T: serde::de::DeserializeOwned>(
        &self,
        op: u8,
        tx_args: &[usize],
        nodes: Vec<SynNode<'b>>,
    ) -> R<(Effects, Result<T, String>)> {
        let tx_args: Vec<u64> = tx_args.iter().map(|&i| i as u64).collect();
        let tx_params: Vec<&str> = self
            .f
            .params
            .iter()
            .filter(|p| p.tx)
            .map(|p| p.name.as_str())
            .collect();
        let ctors: Vec<(&str, &str, Option<u64>, &str, u64)> = self
            .m
            .ctors
            .iter()
            .map(|(name, (lean, arity, owner))| {
                let generics = self
                    .m
                    .types
                    .get(owner)
                    .map_or(0, |t| t.generics.len() as u64);
                (
                    name.as_str(),
                    lean.as_str(),
                    arity.map(|a| a as u64),
                    owner.as_str(),
                    generics,
                )
            })
            .collect();
        let builtins: Vec<(&str, &str)> = self
            .m
            .bindings
            .builtins
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let fns: Vec<(&str, Vec<u64>, bool, bool)> = self
            .m
            .fns
            .iter()
            .map(|(name, callee)| {
                let tx = callee
                    .params
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.tx)
                    .map(|(i, _)| i as u64)
                    .collect();
                (
                    name.as_str(),
                    tx,
                    callee.prog.is_some(),
                    matches!(callee.prog, Some(State::Param(_))),
                )
            })
            .collect();
        let prelude_fns: Vec<(u64, &str, &str, u8, Vec<u64>, bool)> = self
            .m
            .bindings
            .functions
            .iter()
            .enumerate()
            .map(|(i, p)| {
                (
                    i as u64,
                    p.path.as_str(),
                    p.lean.as_str(),
                    effect_tag(&p.effect),
                    p.tx_args.iter().map(|&a| a as u64).collect(),
                    p.mut_out.is_some(),
                )
            })
            .collect();
        let local_prelude_fns: Vec<(u64, &str, &str, u8, Vec<u64>, bool)> = self
            .m
            .bindings
            .local
            .iter()
            .enumerate()
            .filter(|(_, (callers, _))| callers.iter().any(|c| c == &self.f.name))
            .map(|(i, (_, p))| {
                (
                    i as u64,
                    p.path.as_str(),
                    p.lean.as_str(),
                    effect_tag(&p.effect),
                    p.tx_args.iter().map(|&a| a as u64).collect(),
                    p.mut_out.is_some(),
                )
            })
            .collect();
        run_program((
            op,
            tx_args,
            &self.f.name,
            self.f.prog.is_some(),
            self.has_causes,
            self.state_param(),
            tx_params,
            &self.m.prefix,
            ctors,
            builtins,
            fns,
            prelude_fns,
            local_prelude_fns,
            nodes,
        ))
    }

    fn apply_effects(&mut self, eff: Effects) {
        self.stats.calls_joined += eff.calls_joined as usize;
        self.stats.builtins_joined += eff.builtins_joined as usize;
        self.stats.helpers += eff.helpers as usize;
        self.stats.ctors += eff.ctors as usize;
        self.stats.compares_joined += eff.compares_joined as usize;
        self.stats.literals_joined += eff.literals_joined as usize;
        self.stats.literals_unanchored += eff.literals_unanchored as usize;
        self.stats.unresolved_syntax.extend(eff.unresolved_syntax);
        self.joined_ir.extend(eff.joined_ir);
        self.joined_failures.extend(eff.joined_failures);
    }

    fn exec<T: serde::de::DeserializeOwned>(
        &mut self,
        op: u8,
        n: NodeId,
        tx_args: &[usize],
    ) -> R<T> {
        let mut nodes = Vec::new();
        self.lower_node(&mut nodes, n);
        let (eff, res) = self.run_nodes(op, tx_args, nodes)?;
        self.apply_effects(eff);
        res
    }

    pub(super) fn resolve(&mut self, call: NodeId) -> R<Resolved<'m>> {
        match self.exec::<ResolvedOut>(0, call, &[])? {
            ResolvedOut::Ctor(lean, arity) => Ok(Resolved::Ctor(lean, arity.map(|a| a as usize))),
            ResolvedOut::Extracted(name) => Ok(Resolved::Extracted(name)),
            ResolvedOut::Prelude(is_local, idx) => Ok(Resolved::Prelude(if is_local {
                &self.m.bindings.local[idx as usize].1
            } else {
                &self.m.bindings.functions[idx as usize]
            })),
            ResolvedOut::Builtin(path) => {
                let (k, v) = self
                    .m
                    .bindings
                    .builtins
                    .get_key_value(&path)
                    .ok_or_else(|| format!("missing builtin {path}"))?;
                Ok(Resolved::Builtin(k.as_str(), v.as_str()))
            }
        }
    }

    pub(super) fn expr(&mut self, n: NodeId) -> R<String> {
        self.exec(1, n, &[])
    }

    pub(super) fn block_value(&mut self, n: NodeId) -> R<String> {
        self.exec(2, n, &[])
    }

    pub(super) fn cond(&mut self, n: NodeId) -> R<String> {
        self.exec(3, n, &[])
    }

    pub(super) fn call(&mut self, n: NodeId, action: bool) -> R<String> {
        self.exec(if action { 11 } else { 4 }, n, &[])
    }

    pub(super) fn try_expr(&mut self, n: NodeId) -> R<String> {
        self.exec(5, n, &[])
    }

    pub(super) fn pattern(&mut self, n: NodeId) -> R<String> {
        self.exec(6, n, &[])
    }

    pub(super) fn arm_pattern(&mut self, n: NodeId) -> R<String> {
        Ok(self.exec::<Vec<String>>(7, n, &[])?.join(" | "))
    }

    pub(super) fn map_arm_pattern(
        &mut self,
        n: NodeId,
        wrap: &impl Fn(String) -> String,
    ) -> R<String> {
        Ok(self
            .exec::<Vec<String>>(7, n, &[])?
            .into_iter()
            .map(wrap)
            .collect::<Vec<_>>()
            .join(" | "))
    }

    pub(super) fn pattern_names(&self, n: NodeId, names: &mut Vec<String>) {
        let mut nodes = Vec::new();
        self.lower_node(&mut nodes, n);
        if let Ok((_, Ok(found))) = self.run_nodes::<Vec<String>>(8, &[], nodes) {
            names.extend(found);
        }
    }

    pub(super) fn args(&mut self, call: NodeId, tx_args: &[usize]) -> R<Vec<NodeId>> {
        let kept: Vec<u64> = self.exec(9, call, tx_args)?;
        let kids = self.s.kids(call);
        Ok(kept.into_iter().map(|i| kids[1 + i as usize]).collect())
    }

    pub(super) fn checked_add(&mut self, n: NodeId, l: String, r: String) -> R<String> {
        let span = self.s.span(n);
        let mut root = empty_node(self.s.text(n));
        root.kind = 7;
        root.tok = "+";
        root.span = span;
        root.ir_has_unsigned_add = self.join.at(span).any(|i| {
            matches!(
                i,
                Inst::Binary {
                    op: hirsel_core_ir::BinaryOp::Add,
                    left,
                    ..
                } if self.join.body.values[left.index()]
                    .int()
                    .is_some_and(|(signed, _)| !signed)
            )
        });
        let nodes = vec![root, empty_node(&l), empty_node(&r)];
        let (eff, res) = self.run_nodes(12, &[], nodes)?;
        self.apply_effects(eff);
        res
    }

    pub(super) fn arg_list(&mut self, args: &[NodeId]) -> R<String> {
        let mut nodes = vec![empty_node("")];
        let kids: Vec<u64> = args
            .iter()
            .map(|&a| self.lower_node(&mut nodes, a))
            .collect();
        nodes[0].kids = kids;
        let (eff, res) = self.run_nodes(10, &[], nodes)?;
        self.apply_effects(eff);
        res
    }
}
