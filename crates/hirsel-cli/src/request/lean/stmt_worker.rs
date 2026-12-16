use super::*;
use hirsel_core_ids::encoding::{encode_fixed, read_fixed};
use serde::Serialize;
use std::sync::LazyLock;

type Program = dyn Fn(Vec<u8>) -> Result<Vec<u8>, String> + Send + Sync;

fn call<T: serde::de::DeserializeOwned>(input: impl Serialize) -> R<T> {
    static PROGRAM: LazyLock<Box<Program>> = LazyLock::new(|| {
        Box::new(
            hirsel_core_eval::validate::prepare_program(
                "hirsel.lean-stmt-emit.v1",
                include_bytes!(concat!("../../../lean-stmt-emit.", "ir")),
                include_bytes!(concat!("../../../lean-stmt-emit.", "digest")),
            )
            .expect("sealed lean stmt emit worker"),
        )
    });
    let bytes = encode_fixed(&input).map_err(|e| e.to_string())?;
    read_fixed(&PROGRAM(bytes)?).map_err(|e| e.to_string())
}

type ListUpdate = (
    String,
    String,
    bool,
    bool,
    bool,
    Vec<String>,
    Vec<String>,
    Option<String>,
);
type MatchArm = (
    String,
    String,
    String,
    Option<String>,
    Vec<String>,
    bool,
    u64,
    String,
);

#[derive(Serialize)]
enum Node {
    Let(
        bool,
        String,
        String,
        Option<String>,
        u8,
        String,
        u64,
        Option<ListUpdate>,
        u8,
        String,
    ),
    Assign(
        String,
        Vec<String>,
        Vec<String>,
        String,
        String,
        bool,
        String,
    ),
    If(String, u64, Option<(bool, u64)>),
    MatchStmt(String, Vec<MatchArm>),
    MatchExpr(String, Vec<MatchArm>),
    While(
        Option<(String, String)>,
        Option<String>,
        Vec<(String, String)>,
        Option<String>,
        bool,
        u64,
    ),
    For(String, Option<(String, String)>, Option<String>, u64),
    Return(
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        String,
    ),
    ListUpdateStmt(ListUpdate),
    ResultCtorStmt(bool, String),
    PureExprStmt(String),
    ListPushStmt(Vec<String>, Vec<String>, String, String),
    CallStmt(String, String, bool),
    MapErrorStmt(String, String, String, String, String),
    TryStmt(String),
    Unsupported(String),
}

#[derive(Default)]
struct Lower {
    blocks: Vec<Vec<u64>>,
    nodes: Vec<Node>,
}

impl Lower {
    fn push(&mut self, node: Node) -> u64 {
        let idx = self.nodes.len() as u64;
        self.nodes.push(node);
        idx
    }
    fn push_block(&mut self, stmts: Vec<u64>) -> u64 {
        let idx = self.blocks.len() as u64;
        self.blocks.push(stmts);
        idx
    }
}

fn segs_pair(text: &str) -> (Vec<String>, Vec<String>) {
    let raw: Vec<String> = text.split('.').map(|s| s.trim().to_owned()).collect();
    let mangled = raw.iter().map(|s| mangle(s)).collect();
    (raw, mangled)
}

impl Fx<'_, '_> {
    fn run_worker<T: serde::de::DeserializeOwned>(
        &self,
        op: u8,
        ind: usize,
        tail: u8,
        root: u64,
        lower: Lower,
    ) -> R<T> {
        call((
            op,
            &self.f.name,
            self.f.prog.is_some(),
            self.has_causes,
            self.state_param(),
            self.muts.iter().cloned().collect::<Vec<_>>(),
            ind as u64,
            tail,
            root,
            lower.blocks,
            lower.nodes,
        ))
    }

    pub(super) fn block(&mut self, out: &mut String, n: NodeId, ind: usize, tail: Tail) -> R<()> {
        let mut lower = Lower::default();
        let root = self.lower_block(&mut lower, n, tail)?;
        let tag = match tail {
            Tail::Unit => 0,
            Tail::Pure => 1,
            Tail::Result => 2,
        };
        let emitted: Result<String, String> = self.run_worker(0, ind, tag, root, lower)?;
        out.push_str(&emitted?);
        Ok(())
    }

    pub(super) fn match_expr(&mut self, n: NodeId, arm_ind: usize) -> R<(String, bool)> {
        let mut lower = Lower::default();
        let root = self.lower_match_expr(&mut lower, n)?;
        self.run_worker::<Result<(String, bool), String>>(1, arm_ind, 0, root, lower)?
    }

    fn lower_block(&mut self, lower: &mut Lower, n: NodeId, tail: Tail) -> R<u64> {
        let kids = self.s.kids(n);
        let last = kids.len().saturating_sub(1);
        let stmts = kids
            .iter()
            .enumerate()
            .map(|(i, &st)| self.lower_stmt(lower, st, if i == last { tail } else { Tail::Unit }))
            .collect::<R<_>>()?;
        Ok(lower.push_block(stmts))
    }

    fn lower_stmt(&mut self, lower: &mut Lower, n: NodeId, tail: Tail) -> R<u64> {
        let s = self.s;
        match s.kind(n) {
            K::Let | K::LetMut => {
                let kids = s.kids(n);
                let pat = kids[0];
                let (ty, value, els) = match kids.len() {
                    2 => (None, kids[1], None),
                    3 if s.kind(kids[2]) == K::Block && s.kind(pat) == K::ConstructorPattern => {
                        (None, kids[1], Some(kids[2]))
                    }
                    3 => (Some(kids[1]), kids[2], None),
                    _ => bail!("{}: unsupported let `{}`", self.f.name, s.text(n)),
                };
                let pat_s = self.pattern(pat)?;
                let ty_s = ty.map(|t| self.m.ty(s, t, &self.f.generics)).transpose()?;
                let (rk, re, rm, rl) = if s.kind(value) == K::Call
                    && let Some(upd) = self.lower_list_update(value)?
                {
                    (2, String::new(), 0, Some(upd))
                } else if s.kind(value) == K::Match {
                    (1, String::new(), self.lower_match_expr(lower, value)?, None)
                } else {
                    (0, self.expr(value)?, 0, None)
                };
                let (ek, ev) = match els {
                    None => (0, String::new()),
                    Some(b) => self.lower_else_return(b)?,
                };
                Ok(lower.push(Node::Let(
                    s.kind(n) == K::LetMut,
                    s.tok(pat).to_owned(),
                    pat_s,
                    ty_s,
                    rk,
                    re,
                    rm,
                    rl,
                    ek,
                    ev,
                )))
            }
            K::Assign => {
                let place = s.kid(n, 0)?;
                let lhs = s.text(place);
                let rhs = self.expr(s.kid(n, 1)?)?;
                let (segs, mangled) = segs_pair(lhs);
                let valid = matches!(s.kind(place), K::Path | K::Projection);
                let rhs = if s.tok(n) == "+=" && valid {
                    let old = self.expr(place)?;
                    self.checked_add(n, old, rhs)?
                } else {
                    rhs
                };
                Ok(lower.push(Node::Assign(
                    lhs.to_owned(),
                    segs,
                    mangled,
                    s.tok(n).to_owned(),
                    rhs,
                    valid,
                    s.text(n).to_owned(),
                )))
            }
            K::ExpressionStatement => self.lower_expr_stmt(lower, s.kid(n, 0)?, tail),
            other => Ok(lower.push(Node::Unsupported(format!(
                "{}: unsupported statement {other:?} `{}`",
                self.f.name,
                s.text(n)
            )))),
        }
    }

    fn lower_else_return(&mut self, n: NodeId) -> R<(u8, String)> {
        let s = self.s;
        if let [st] = s.kids(n) {
            let e = s.kid(*st, 0)?;
            if s.kind(e) == K::Return {
                let v = s.kid(e, 0)?;
                if let Some(x) = self.result_ctor(v, "Error")? {
                    return Ok((2, x));
                }
                if let Some(x) = self.result_ctor(v, "Ok")? {
                    return Ok((1, x));
                }
            }
        }
        Ok((3, String::new()))
    }

    fn result_ctor(&mut self, n: NodeId, which: &str) -> R<Option<String>> {
        let s = self.s;
        if s.kind(n) == K::Call && s.text(s.kid(n, 0)?) == which && s.kids(n).len() == 2 {
            self.stats.ctors += 1;
            return Ok(Some(self.expr(s.kid(n, 1)?)?));
        }
        Ok(None)
    }

    fn lower_expr_stmt(&mut self, lower: &mut Lower, e: NodeId, tail: Tail) -> R<u64> {
        let s = self.s;
        match s.kind(e) {
            K::If => return self.lower_if(lower, e, tail),
            K::Match => return self.lower_match_stmt(lower, e, tail),
            K::While => return self.lower_while(lower, e),
            K::For => {
                let pat = self.pattern(s.kid(e, 0)?)?;
                let it = s.kid(e, 1)?;
                let (range, iter) = if s.kind(it) == K::Binary && s.tok(it) == ".." {
                    (
                        Some((self.expr(s.kid(it, 0)?)?, self.expr(s.kid(it, 1)?)?)),
                        None,
                    )
                } else {
                    (None, Some(self.expr(it)?))
                };
                let body = self.lower_block(lower, s.kid(e, 2)?, Tail::Unit)?;
                return Ok(lower.push(Node::For(pat, range, iter, body)));
            }
            K::Return => {
                let v = s.kid(e, 0)?;
                let (mut ok, mut err, mut prog, mut val) = (None, None, None, None);
                if self.f.prog.is_some() {
                    if let Some(x) = self.result_ctor(v, "Error")? {
                        err = Some(x);
                    } else if let Some(x) = self.result_ctor(v, "Ok")? {
                        ok = Some(x);
                    } else if s.kind(v) == K::Call && self.is_prog_call(v)? {
                        prog = Some(self.call(v, false)?);
                    }
                } else {
                    val = Some(self.expr(v)?);
                }
                return Ok(lower.push(Node::Return(ok, err, prog, val, s.text(v).to_owned())));
            }
            _ => {}
        }
        if s.kind(e) == K::Call
            && let Some(upd) = self.lower_list_update(e)?
        {
            return Ok(lower.push(Node::ListUpdateStmt(upd)));
        }
        if tail == Tail::Result {
            if let Some(x) = self.result_ctor(e, "Ok")? {
                return Ok(lower.push(Node::ResultCtorStmt(true, x)));
            }
            if let Some(x) = self.result_ctor(e, "Error")? {
                return Ok(lower.push(Node::ResultCtorStmt(false, x)));
            }
        }
        if tail == Tail::Pure {
            let val = self.expr(e)?;
            return Ok(lower.push(Node::PureExprStmt(val)));
        }
        match s.kind(e) {
            K::Call => {
                if let Resolved::Builtin("core@1/list/push", lean) = self.resolve(e)? {
                    let place = s.kid(s.kid(e, 1)?, 0)?;
                    let (segs, mangled) = segs_pair(s.text(place));
                    if Some(segs[0].as_str()) != self.state_param() {
                        let val = self.expr(s.kid(e, 2)?)?;
                        return Ok(lower.push(Node::ListPushStmt(
                            segs,
                            mangled,
                            lean.to_owned(),
                            val,
                        )));
                    }
                }
                let call = self.call(e, true)?;
                let is_prog = tail == Tail::Result && self.is_prog_call(e)?;
                Ok(lower.push(Node::CallStmt(s.text(e).to_owned(), call, is_prog)))
            }
            K::Try if s.kids(e).len() == 2 => self.lower_map_error(lower, e),
            K::Try => {
                let val = self.try_expr(e)?;
                Ok(lower.push(Node::TryStmt(val)))
            }
            other => Ok(lower.push(Node::Unsupported(format!(
                "{}: unsupported statement expression {other:?} `{}`",
                self.f.name,
                s.text(e)
            )))),
        }
    }

    fn lower_list_update(&mut self, call: NodeId) -> R<Option<ListUpdate>> {
        let s = self.s;
        let callee = s.text(s.kid(call, 0)?);
        if !matches!(callee.rsplit('.').next(), Some("clear" | "remove")) {
            return Ok(None);
        }
        let (lean, removes) = match self.resolve(call)? {
            Resolved::Builtin("core@1/list/clear", lean) => (lean.to_owned(), false),
            Resolved::Prelude(p) if p.path == "std@1/list/remove" => (p.lean.clone(), true),
            _ => return Ok(None),
        };
        let target = s.kid(call, 1)?;
        let place = s.kid(target, 0)?;
        let (segs, mangled) = segs_pair(s.text(place));
        let index = removes.then(|| self.expr(s.kid(call, 2)?)).transpose()?;
        Ok(Some((
            callee.to_owned(),
            lean,
            removes,
            s.kind(target) == K::Unary && s.tok(target) == "mut",
            matches!(s.kind(place), K::Path | K::Projection),
            segs,
            mangled,
            index,
        )))
    }

    fn is_prog_call(&mut self, call: NodeId) -> R<bool> {
        Ok(match self.resolve(call)? {
            Resolved::Extracted(name) => self.m.fns[&name].prog.is_some(),
            Resolved::Prelude(p) => p.effect == Effect::Program,
            _ => false,
        })
    }

    fn lower_if(&mut self, lower: &mut Lower, n: NodeId, tail: Tail) -> R<u64> {
        let kids = self.s.kids(n);
        let cond = self.cond(kids[0])?;
        let then_b = self.lower_block(lower, kids[1], tail)?;
        let else_b = match kids.get(2) {
            Some(&els) if self.s.kind(els) == K::If => {
                Some((true, self.lower_if(lower, els, tail)?))
            }
            Some(&els) => Some((false, self.lower_block(lower, els, tail)?)),
            None => None,
        };
        Ok(lower.push(Node::If(cond, then_b, else_b)))
    }

    fn scrutinee(&mut self, n: NodeId) -> R<String> {
        if self.s.kind(n) == K::Try {
            self.try_expr(n)
        } else {
            self.expr(n)
        }
    }

    fn lower_arms(&mut self, lower: &mut Lower, n: NodeId, tail: Option<Tail>) -> R<Vec<MatchArm>> {
        let s = self.s;
        let mut arms = Vec::new();
        for (i, &arm) in s.kids(n)[1..].iter().enumerate() {
            let kids = s.kids(arm);
            let pattern = kids[0];
            let guard = (kids.len() == 3).then(|| self.cond(kids[1])).transpose()?;
            let body_node = kids[kids.len() - 1];
            let pat = self.arm_pattern(pattern)?;
            let some_pat =
                self.map_arm_pattern(pattern, &|p| format!("_root_.Option.some ({p})"))?;
            let idx = guard
                .as_ref()
                .map_or_else(|| "_".to_owned(), |_| (i + 1).to_string());
            let guarded_pat = self.map_arm_pattern(pattern, &|p| format!("{idx}, {p}"))?;
            let mut pat_names = Vec::new();
            self.pattern_names(pattern, &mut pat_names);
            let (is_blk, body, val) = match tail {
                Some(t) if s.kind(body_node) == K::Block => {
                    (true, self.lower_block(lower, body_node, t)?, String::new())
                }
                Some(t) => (
                    false,
                    self.lower_expr_stmt(lower, body_node, t)?,
                    String::new(),
                ),
                None => (false, 0, self.block_value(body_node)?),
            };
            arms.push((
                pat,
                some_pat,
                guarded_pat,
                guard,
                pat_names,
                is_blk,
                body,
                val,
            ));
        }
        Ok(arms)
    }

    fn lower_match_stmt(&mut self, lower: &mut Lower, n: NodeId, tail: Tail) -> R<u64> {
        let sc = self.scrutinee(self.s.kid(n, 0)?)?;
        let arms = self.lower_arms(lower, n, Some(tail))?;
        Ok(lower.push(Node::MatchStmt(sc, arms)))
    }

    fn lower_match_expr(&mut self, lower: &mut Lower, n: NodeId) -> R<u64> {
        let sc = self.scrutinee(self.s.kid(n, 0)?)?;
        let arms = self.lower_arms(lower, n, None)?;
        Ok(lower.push(Node::MatchExpr(sc, arms)))
    }

    fn lower_while(&mut self, lower: &mut Lower, n: NodeId) -> R<u64> {
        let s = self.s;
        let (cond, body) = (s.kids(n)[0], s.kids(n)[1]);
        let (mut roots, mut bad_ctrl) = (BTreeSet::new(), None);
        s.walk(body, &mut |m| match s.kind(m) {
            K::Assign => {
                roots.insert(s.text(s.kids(m)[0]).split('.').next().unwrap().to_owned());
            }
            K::Break | K::Continue | K::Labelled => bad_ctrl = Some(s.text(m).to_owned()),
            _ => {}
        });
        let assigned = roots.into_iter().map(|r| (r.clone(), mangle(&r))).collect();
        let (cond_let, opt_cond) = if s.kind(cond) == K::ConditionLet {
            (
                Some((
                    self.arm_pattern(s.kid(cond, 0)?)?,
                    self.scrutinee(s.kid(cond, 1)?)?,
                )),
                None,
            )
        } else {
            (None, Some(self.cond(cond)?))
        };
        let (mut bad_ret, mut stmts) = (false, Vec::new());
        for &st in s.kids(body) {
            if s.kind(st) == K::ExpressionStatement && s.kind(s.kid(st, 0)?) == K::Return {
                let v = s.kid(s.kid(st, 0)?, 0)?;
                if self.result_ctor(v, "Error")?.is_none() {
                    bad_ret = true;
                }
            }
            stmts.push(self.lower_stmt(lower, st, Tail::Unit)?);
        }
        let body_block = lower.push_block(stmts);
        Ok(lower.push(Node::While(
            cond_let, opt_cond, assigned, bad_ctrl, bad_ret, body_block,
        )))
    }

    fn lower_map_error(&mut self, lower: &mut Lower, n: NodeId) -> R<u64> {
        let s = self.s;
        let (call, arm) = (s.kid(n, 0)?, s.kid(n, 1)?);
        let Resolved::Prelude(pf) = self.resolve(call)? else {
            bail!("{}: `?=>` on `{}`", self.f.name, s.text(call));
        };
        let Some(m) = pf.mut_out else {
            bail!("{}: `?=>` on `{}`", self.f.name, pf.path);
        };
        let args: Vec<NodeId> = s.kids(call)[1..].to_vec();
        let target = args.get(m).copied().ok_or("missing mut argument")?;
        if s.kind(target) != K::Unary || s.tok(target) != "mut" {
            bail!("{}: argument {m} of {} must be `mut`", self.f.name, pf.path);
        }
        let local = s.text(s.kid(target, 0)?).to_owned();
        let lean_args = format!("{}{}", pf.lean, self.arg_list(&args)?);
        let pat = self.pattern(s.kid(arm, 0)?)?;
        let expr = self.expr(s.kid(arm, 1)?)?;
        Ok(lower.push(Node::MapErrorStmt(
            local.clone(),
            mangle(&local),
            lean_args,
            pat,
            expr,
        )))
    }
}
