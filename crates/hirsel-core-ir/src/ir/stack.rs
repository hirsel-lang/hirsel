use super::*;
use hirsel_core_layout::{Layout, RecipeRow, Repr};
use std::borrow::Cow;

pub const STACK_LEAF_SLOT_BYTES: u64 = 4096;

pub fn frame_slot_bytes(body: &Body, types: &[Row], recipes: &[RecipeRow]) -> u64 {
    body.slots.iter().fold(0u64, |sum, &slot| {
        sum.saturating_add(match slot {
            PlaceTy::Value(Ty::Ptr(_)) => 8,
            PlaceTy::Value(Ty::Scalar(s)) => s.size(),
            PlaceTy::Value(Ty::Vector(v)) => v.size(),
            PlaceTy::Declared(t) => match (types[t.index()].repr, &recipes[t.index()].layout) {
                (Repr::Resource | Repr::Region, _) => 8,
                (_, Layout::Fixed(f)) => f.size,
                _ => u64::MAX,
            },
        })
    })
}

/// Rows that open a lexical step scope on a native engine. Each passes one
/// [`hirsel_core_layout::steps::BOUND_SLOT_BYTES`] slot of its own frame to the
/// runtime, which keeps the scope's bound record there until the scope closes.
pub fn bound_rows(body: &Body) -> impl Iterator<Item = usize> + '_ {
    body.insts.iter().enumerate().filter_map(|(row, inst)| {
        let Inst::Call { call } = *inst else {
            return None;
        };
        matches!(
            body.calls.get(call.index())?.callee,
            Callee::Runtime(RtOp::StepEnter | RtOp::StepEnterClamped)
        )
        .then_some(row)
    })
}

/// A native frame's fixed storage: its slots plus one bound slot per row that
/// opens a lexical step scope. A function with bulk charges can use at
/// most one shared native cursor, including any scalar helper outputs.
pub fn native_frame_bytes(body: &Body, types: &[Row], recipes: &[RecipeRow]) -> u64 {
    let bounds = bound_rows(body).count() as u64;
    let cursor = body
        .calls
        .iter()
        .any(|c| c.callee == Callee::Runtime(RtOp::WorkSteps));
    frame_slot_bytes(body, types, recipes)
        .saturating_add(u64::from(cursor) * paired_work::CURSOR_WORDS * 8)
        .saturating_add(bounds.saturating_mul(hirsel_core_layout::steps::BOUND_SLOT_BYTES))
}

const STACK_LEAF_FRAMES: u8 = 4;

pub fn specialize_stack_leaves<'a>(
    mut module: Cow<'a, Module>,
    recipes: &[RecipeRow],
) -> Cow<'a, Module> {
    let mut chains: Vec<Option<(u64, u8)>> = vec![None; module.functions.len()];
    loop {
        let mut grew = false;
        for i in 0..module.functions.len() {
            let Some(body) = &module.functions[i].body else {
                continue;
            };
            if chains[i].is_some()
                || !body
                    .insts
                    .iter()
                    .any(|i| matches!(i, Inst::StackCheck { .. }))
                || body.insts.iter().any(|inst| {
                    let dropped = match *inst {
                        Inst::Drop { ty, .. } => Some(ty),
                        _ => super::cut_row(inst),
                    };
                    dropped.is_some_and(|ty| recipes[ty.index()].drop.is_some())
                })
            {
                continue;
            }
            // Flow, host operations and other runtime dispatch may reenter
            // user code. Only count runtime calls with known bounded work on
            // the current stack as leaf calls.
            let below = body.calls.iter().try_fold((0u64, 0u8), |deepest, c| {
                let chain = match c.callee {
                    Callee::Runtime(
                        RtOp::WorkSteps
                        | RtOp::ByteGrant { .. }
                        | RtOp::DestId
                        | RtOp::CompareBytes
                        | RtOp::ZeroBytes
                        | RtOp::ByteCapacity { .. }
                        | RtOp::MapHashWord
                        | RtOp::MapHashBytes
                        | RtOp::MapHashStart
                        | RtOp::MapHashAddWord
                        | RtOp::MapHashAddBytes
                        | RtOp::MapHashFinish,
                    ) => (0, 0),
                    Callee::Runtime(op) if !module.profiling && op.is_profile_marker() => (0, 0),
                    Callee::Direct(f) => chains[f.index()]?,
                    _ => return None,
                };
                Some((deepest.0.max(chain.0), deepest.1.max(chain.1)))
            });
            let Some((bytes, frames)) = below else {
                continue;
            };
            let bytes = bytes.saturating_add(native_frame_bytes(body, &module.types, recipes));
            if bytes > STACK_LEAF_SLOT_BYTES || frames >= STACK_LEAF_FRAMES {
                continue;
            }
            let covered = crate::coverage::in_scope(&module, FuncId(i as u32));
            module.to_mut().functions[i]
                .body
                .as_mut()
                .unwrap()
                .remove_stack_checks(|_| true, covered);
            chains[i] = Some((bytes, frames + 1));
            grew = true;
        }
        if !grew {
            return module;
        }
    }
}

impl Body {
    /// Discard only checks the caller proved redundant. A cleanup reachable by
    /// another failure edge still owns its arguments and must stay in the CFG.
    pub fn remove_stack_checks(&mut self, proven: impl Fn(usize) -> bool, covered: bool) {
        let remove =
            |index: usize| matches!(self.insts[index], Inst::StackCheck { .. }) && proven(index);
        let mut live = vec![true; self.blocks.len()];
        // Coverage enumerates source decisions even in unreachable blocks.
        if !covered
            && self
                .insts
                .iter()
                .enumerate()
                .any(|(i, inst)| matches!(inst, Inst::StackCheck { fail: Some(_) }) && proven(i))
        {
            live.fill(false);
            live[0] = true;
            let mut pending = vec![0];
            while let Some(b) = pending.pop() {
                let mut visit = |next: BlockId| {
                    if !std::mem::replace(&mut live[next.index()], true) {
                        pending.push(next.index());
                    }
                };
                let range = self.blocks[b].insts;
                for i in range.start..range.start + range.len {
                    if !remove(i as usize)
                        && let Some(fail) = self.insts[i as usize].fail(self)
                    {
                        visit(fail);
                    }
                }
                flow::terminator_successors(self, b, visit);
            }
        }
        let mut insts = Vec::with_capacity(self.insts.len());
        let mut anchors = Vec::with_capacity(self.inst_anchors.len());
        for (b, block) in self.blocks.iter_mut().enumerate() {
            let start = insts.len() as u32;
            if live[b] {
                for i in block.insts.start..block.insts.start + block.insts.len {
                    if !remove(i as usize) {
                        insts.push(self.insts[i as usize].clone());
                        anchors.push(self.inst_anchors[i as usize]);
                    }
                }
            } else {
                block.decision = false;
                self.terminators[b] = Terminator::Unreachable;
                self.parked_returns.remove(&BlockId(b as u32));
            }
            block.insts = PoolRange::new(start, insts.len() as u32 - start);
        }
        self.insts = insts;
        self.inst_anchors = anchors;
    }
}
