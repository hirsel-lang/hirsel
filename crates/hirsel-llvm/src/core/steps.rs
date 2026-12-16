//! Pure runs can debit once. Effectful groups and regions must debit at each
//! step so the window stays exact on partial exits.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
mod neutral_runtime;
mod regions;
mod window;
use neutral_runtime::neutral_runtime;
pub(super) use regions::{Region, batch};

fn instructions(body: &Body) -> impl Iterator<Item = &Inst> {
    body.blocks
        .iter()
        .flat_map(|b| b.insts.get(&body.insts).unwrap())
}

pub(super) fn many_checks(body: &Body) -> bool {
    instructions(body).filter(|i| {
        matches!(i, Inst::Step { .. })
            || matches!(i, Inst::Call { call } if body.calls[call.index()].callee == Callee::Runtime(RtOp::WorkSteps))
    }).nth(1).is_some()
}

pub(super) fn heavy(body: &Body, inline: &[Option<Inline>]) -> bool {
    many_checks(body) && !tiny(body, inline)
}

fn tiny(body: &Body, inline: &[Option<Inline>]) -> bool {
    let mut steps = 0;
    expose::price(body) <= 40
        && !body
            .terminators
            .iter()
            .any(|t| matches!(t, Terminator::Switch { .. }))
        && instructions(body).all(|inst| match *inst {
            Inst::Step { .. } => {
                steps += 1;
                steps <= 3
            }
            Inst::Call { call } => match body.calls[call.index()].callee {
                Callee::Direct(f) => inline[f.index()] == Some(Inline::Always),
                Callee::Runtime(op) => neutral_runtime(op),
                Callee::Indirect(_) | Callee::Closure(_) | Callee::PackExport(_) => false,
            },
            _ => true,
        })
        && empty::loop_free(body)
}

fn next(body: &Body, block: usize) -> Option<Vec<usize>> {
    let edge = |e: EdgeId| body.edges[e.index()].target.index();
    Some(match &body.terminators[block] {
        Terminator::Jump(e) => vec![edge(*e)],
        Terminator::Branch { yes, no, .. } => vec![edge(*yes), edge(*no)],
        _ => return None,
    })
}
fn inert_field(
    module: &Module,
    field: &hirsel_core_layout::FieldTy,
    seen: &mut BTreeSet<usize>,
) -> bool {
    use hirsel_core_layout::FieldTy::*;
    match field {
        Inline(t) => inert_drop(module, t.index(), seen),
        Array(e, _) => inert_field(module, e, seen),
        Seq(_)
        | Columns(_)
        | Map(_, _)
        | Box(_)
        | Rc(_)
        | Arc(_)
        | FrozenBytes
        | Shared(_)
        | OwnFn(_)
        | Code(_)
        | CodeSlot(_)
        | Handle(_) => false,
        _ => true,
    }
}
fn inert_drop(module: &Module, ty: usize, seen: &mut BTreeSet<usize>) -> bool {
    if !seen.insert(ty) {
        return true;
    }
    let shape = &module.types[ty];
    if shape.finalizer.is_some() || shape.repr == hirsel_core_layout::Repr::Resource {
        return false;
    }
    match &shape.body {
        hirsel_core_layout::Body::Record(fs) => fs.iter().all(|f| inert_field(module, &f.ty, seen)),
        hirsel_core_layout::Body::Variant(cs) => cs
            .iter()
            .flat_map(|c| &c.fields)
            .all(|f| inert_field(module, &f.ty, seen)),
    }
}
pub(super) fn neutral_inst(module: &Module, body: &Body, inst: &Inst, neutral: &[bool]) -> bool {
    match *inst {
        Inst::Step { .. }
        | Inst::Grow { .. }
        | Inst::Free { .. }
        | Inst::FrameAdmit { .. }
        | Inst::LimitEnter { .. }
        | Inst::LimitExit
        | Inst::RegionClose { .. }
        | Inst::Trim { .. }
        | Inst::Release { .. }
        | Inst::Share {
            kind: Counted::Arc, ..
        }
        | Inst::TryUnwrap {
            kind: Counted::Arc, ..
        } => false,
        Inst::Alloc { place, .. } => matches!(place, AllocPlace::ConstantCharge),
        Inst::Drop { ty, .. } => inert_drop(module, ty.index(), &mut BTreeSet::new()),
        Inst::SeqTruncate { .. } => hirsel_core_ir::cut_row(inst)
            .is_none_or(|t| inert_drop(module, t.index(), &mut BTreeSet::new())),
        Inst::Call { call } => match body.calls[call.index()].callee {
            Callee::Direct(f) => !paired_work::cursor_call(module, f) && neutral[f.index()],
            Callee::Runtime(op) => neutral_runtime(op),
            Callee::Indirect(_) | Callee::Closure(_) | Callee::PackExport(_) => false,
        },
        _ => true,
    }
}
pub(super) fn neutral_functions(
    module: &Module,
    program: Option<&BTreeSet<hirsel_core_ids::ContentHash>>,
) -> Vec<bool> {
    let mut neutral = module
        .functions
        .iter()
        .enumerate()
        .map(|(i, _)| {
            program.is_some_and(|known| known.contains(&module.code_identity(FuncId(i as u32))))
        })
        .collect::<Vec<_>>();
    loop {
        let mut changed = false;
        for (i, f) in module.functions.iter().enumerate() {
            if !neutral[i]
                && f.body.as_ref().is_some_and(|b| {
                    b.insts
                        .iter()
                        .all(|inst| neutral_inst(module, b, inst, &neutral))
                })
            {
                neutral[i] = true;
                changed = true;
            }
        }
        if !changed {
            return neutral;
        }
    }
}
#[cfg(hirsel_lazy_core)]
pub(super) fn program_neutral(modules: &[&Module]) -> BTreeSet<hirsel_core_ids::ContentHash> {
    let mut known = BTreeSet::new();
    loop {
        let before = known.len();
        for module in modules {
            let neutral = neutral_functions(module, Some(&known));
            for (i, accepted) in neutral.iter().enumerate() {
                if *accepted {
                    known.insert(module.code_identity(FuncId(i as u32)));
                }
            }
        }
        if known.len() == before {
            return known;
        }
    }
}
fn region_inst(module: &Module, body: &Body, inst: &Inst, neutral: &[bool]) -> bool {
    matches!(inst, Inst::Step { .. }) || neutral_inst(module, body, inst, neutral)
}

impl FunctionEmitter<'_> {
    pub(super) fn step_label(&self, block: usize) -> Label {
        self.step_labels
            .get(&block)
            .copied()
            .unwrap_or_else(|| Label::block(block))
    }
}
#[derive(Clone, Copy)]
pub(super) struct Group {
    pub start: usize,
    pub end: usize,
    pub(in crate::core) cost: u64,
    pub pure: bool,
}

fn pure(body: &Body, inst: &Inst) -> bool {
    match inst {
        Inst::BuiltinUse { .. }
        | Inst::Const { .. }
        | Inst::Compare { .. }
        | Inst::IntArith { .. }
        | Inst::Convert { .. }
        | Inst::SimdExtract { .. }
        | Inst::SimdShuffle { .. }
        | Inst::SimdTernary { .. } => true,
        Inst::Simd {
            op: SimdOp::From | SimdOp::Lanes,
            ..
        } => false,
        Inst::Simd { .. } | Inst::Binary { .. } | Inst::Unary { .. } => !inst.can_fail(body),
        _ => false,
    }
}

// A shared failure edge cannot consume a value defined after the first step.
fn pure_runs(body: &Body, start: usize, end: usize, groups: &mut BTreeMap<usize, Group>) {
    let mut at = start;
    while at < end {
        let start = at;
        at += 1;
        let Inst::Step { fail } = body.insts[start] else {
            continue;
        };
        let mut group = Group {
            start,
            end: at,
            cost: 1,
            pure: true,
        };
        while at < end {
            match &body.insts[at] {
                Inst::Step { fail: next } if *next == fail => {
                    group.cost += 1;
                    group.end = at + 1;
                }
                inst if pure(body, inst) => {}
                _ => break,
            }
            at += 1;
        }
        if group.cost > 1 {
            groups.insert(start, group);
        }
    }
}

pub(super) fn groups(
    module: &Module,
    body: &Body,
    neutral: &[bool],
    range: PoolRange<Inst>,
    native: bool,
) -> BTreeMap<usize, Group> {
    let insts = range.get(&body.insts).unwrap();
    let mut groups = BTreeMap::new();
    let mut at = 0;
    while at < insts.len() {
        if !matches!(insts[at], Inst::Step { .. }) {
            at += 1;
            continue;
        }
        let start = at;
        let mut end = at + 1;
        let mut cost = 1;
        at += 1;
        while at < insts.len() && region_inst(module, body, &insts[at], neutral) {
            if matches!(insts[at], Inst::Step { .. }) {
                cost += 1;
                end = at + 1;
            }
            at += 1;
        }
        if cost < 2 {
            continue;
        }
        let start = range.start as usize + start;
        let end = range.start as usize + end;
        if end - start <= 3 * cost as usize {
            let fail = body.insts[start].fail(body);
            let pure = native
                && body.insts[start..end].iter().all(|i| match i {
                    Inst::Step { fail: next } => *next == fail,
                    _ => pure(body, i),
                });
            groups.insert(
                start,
                Group {
                    start,
                    end,
                    cost,
                    pure,
                },
            );
        } else if native {
            pure_runs(body, start, end, &mut groups);
        }
    }
    groups
}
impl FunctionEmitter<'_> {
    pub(super) fn step_effect_group(
        &mut self,
        group: Group,
        location: impl Fn(Option<Anchor>) -> Option<usize>,
    ) -> Result<()> {
        let enough = self.step_room(&int(group.cost));
        let n = self.counter();
        let fast = Label::new("step_effect_fast", n);
        let checked = Label::new("step_effect_checked", n);
        let ready = Label::new("step_effect_ready", n);
        self.likely(&enough, fast, checked);
        self.block(fast);
        if group.pure {
            self.step_paid(&int(group.cost));
            self.br(ready);
            self.block(checked);
            for index in group.start..group.end {
                if let Inst::Step { fail } = self.body.insts[index] {
                    self.anchor = self.body.inst_anchors[index];
                    self.row = index;
                    self.debug_location = location(self.anchor);
                    self.step(fail);
                }
            }
            self.br(ready);
            self.block(ready);
            for index in group.start..group.end {
                let inst = &self.body.insts[index];
                self.debug_location = location(self.body.inst_anchors[index]);
                match inst {
                    Inst::Step { .. } => self.ends_after(index),
                    Inst::Const { .. } => {}
                    _ => self.inst(inst, index)?,
                }
            }
            return Ok(());
        }
        let live = self.live.clone();
        for paid in [true, false] {
            self.live = live.clone();
            self.unchecked_steps = paid;
            for index in group.start..group.end {
                let inst = &self.body.insts[index];
                self.debug_location = location(self.body.inst_anchors[index]);
                if !matches!(inst, Inst::Const { .. }) {
                    self.inst(inst, index)?;
                }
            }
            self.unchecked_steps = false;
            self.br(ready);
            if paid {
                self.block(checked);
            }
        }
        self.block(ready);
        Ok(())
    }
}
