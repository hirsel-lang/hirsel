use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum Bound {
    Signed(i128, i128),
    Unsigned(u128, u128),
}

impl Bound {
    fn full(signed: bool, width: u32) -> Self {
        if signed {
            let min = -(1i128 << (width - 1));
            let max = (1i128 << (width - 1)) - 1;
            Self::Signed(min, max)
        } else {
            let max = if width == 64 {
                u128::from(u64::MAX)
            } else {
                (1u128 << width) - 1
            };
            Self::Unsigned(0, max)
        }
    }

    fn refine_const(self, op: CompareOp, value: u64, width: u32, truth: bool) -> Self {
        let op = if truth { op } else { invert(op) };
        match self {
            Self::Signed(lo, hi) => {
                let c = decode_signed(value, width);
                match op {
                    CompareOp::Lt => Self::Signed(lo, hi.min(c - 1)),
                    CompareOp::Le => Self::Signed(lo, hi.min(c)),
                    CompareOp::Gt => Self::Signed(lo.max(c + 1), hi),
                    CompareOp::Ge => Self::Signed(lo.max(c), hi),
                    CompareOp::Eq => Self::Signed(lo.max(c), hi.min(c)),
                    CompareOp::Ne => {
                        if lo == c {
                            Self::Signed(lo + 1, hi)
                        } else if hi == c {
                            Self::Signed(lo, hi - 1)
                        } else {
                            Self::Signed(lo, hi)
                        }
                    }
                }
            }
            Self::Unsigned(lo, hi) => {
                let c = decode_unsigned(value, width);
                match op {
                    CompareOp::Lt => {
                        if c == 0 {
                            Self::Unsigned(1, 0)
                        } else {
                            Self::Unsigned(lo, hi.min(c - 1))
                        }
                    }
                    CompareOp::Le => Self::Unsigned(lo, hi.min(c)),
                    CompareOp::Gt => Self::Unsigned(lo.max(c + 1), hi),
                    CompareOp::Ge => Self::Unsigned(lo.max(c), hi),
                    CompareOp::Eq => Self::Unsigned(lo.max(c), hi.min(c)),
                    CompareOp::Ne => {
                        if lo == c {
                            Self::Unsigned(lo + 1, hi)
                        } else if hi == c && c > 0 {
                            Self::Unsigned(lo, hi - 1)
                        } else {
                            Self::Unsigned(lo, hi)
                        }
                    }
                }
            }
        }
    }

    fn refine_against_other(self, op: CompareOp, width: u32, truth: bool) -> Self {
        let op = if truth { op } else { invert(op) };
        match self {
            Self::Signed(lo, hi) => {
                let Self::Signed(min, max) = Self::full(true, width) else {
                    unreachable!("full(true, _) always returns Interval::Signed")
                };
                match op {
                    CompareOp::Lt => Self::Signed(lo, hi.min(max - 1)),
                    CompareOp::Gt => Self::Signed(lo.max(min + 1), hi),
                    _ => Self::Signed(lo, hi),
                }
            }
            Self::Unsigned(lo, hi) => {
                let Self::Unsigned(_, max) = Self::full(false, width) else {
                    unreachable!("full(false, _) always returns Interval::Unsigned")
                };
                match op {
                    CompareOp::Lt => Self::Unsigned(lo, hi.min(max - 1)),
                    CompareOp::Gt => Self::Unsigned(lo.max(1), hi),
                    _ => Self::Unsigned(lo, hi),
                }
            }
        }
    }

    fn add_const_safe(self, value: u64, width: u32) -> Option<Self> {
        match self {
            Self::Signed(lo, hi) if lo <= hi => {
                let Self::Signed(min, max) = Self::full(true, width) else {
                    unreachable!("full(true, _) always returns Interval::Signed")
                };
                let c = decode_signed(value, width);
                let nlo = lo + c;
                let nhi = hi + c;
                (nlo >= min && nhi <= max).then_some(Self::Signed(nlo, nhi))
            }
            Self::Unsigned(lo, hi) if lo <= hi => {
                let Self::Unsigned(_, max) = Self::full(false, width) else {
                    unreachable!("full(false, _) always returns Interval::Unsigned")
                };
                let c = decode_unsigned(value, width);
                let nhi = hi.checked_add(c)?;
                (nhi <= max).then_some(Self::Unsigned(lo + c, nhi))
            }
            _ => None,
        }
    }

    fn sub_const_safe(self, value: u64, width: u32) -> Option<Self> {
        match self {
            Self::Signed(lo, hi) if lo <= hi => {
                let Self::Signed(min, max) = Self::full(true, width) else {
                    unreachable!("full(true, _) always returns Interval::Signed")
                };
                let c = decode_signed(value, width);
                let nlo = lo - c;
                let nhi = hi - c;
                (nlo >= min && nhi <= max).then_some(Self::Signed(nlo, nhi))
            }
            Self::Unsigned(lo, hi) if lo <= hi => {
                let c = decode_unsigned(value, width);
                (lo >= c).then(|| Self::Unsigned(lo - c, hi - c))
            }
            _ => None,
        }
    }

    fn const_sub_safe(self, value: u64, width: u32) -> Option<Self> {
        match self {
            Self::Signed(lo, hi) if lo <= hi => {
                let Self::Signed(min, max) = Self::full(true, width) else {
                    unreachable!("full(true, _) always returns Interval::Signed")
                };
                let c = decode_signed(value, width);
                let nlo = c - hi;
                let nhi = c - lo;
                (nlo >= min && nhi <= max).then_some(Self::Signed(nlo, nhi))
            }
            Self::Unsigned(lo, hi) if lo <= hi => {
                let c = decode_unsigned(value, width);
                (c >= hi).then(|| Self::Unsigned(c - hi, c - lo))
            }
            _ => None,
        }
    }
}

fn invert(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Eq => CompareOp::Ne,
        CompareOp::Ne => CompareOp::Eq,
        CompareOp::Lt => CompareOp::Ge,
        CompareOp::Le => CompareOp::Gt,
        CompareOp::Gt => CompareOp::Le,
        CompareOp::Ge => CompareOp::Lt,
    }
}

fn swap(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Eq => CompareOp::Eq,
        CompareOp::Ne => CompareOp::Ne,
        CompareOp::Lt => CompareOp::Gt,
        CompareOp::Le => CompareOp::Ge,
        CompareOp::Gt => CompareOp::Lt,
        CompareOp::Ge => CompareOp::Le,
    }
}

fn decode_signed(bits: u64, width: u32) -> i128 {
    let shift = 64 - width;
    i128::from(((bits << shift) as i64) >> shift)
}

fn decode_unsigned(bits: u64, width: u32) -> u128 {
    let mask = if width == 64 {
        u64::MAX
    } else {
        (1u64 << width) - 1
    };
    u128::from(bits & mask)
}

#[derive(Clone, Copy)]
enum CondDef {
    Compare(CompareOp, ValueId, ValueId),
    Not(ValueId),
}

fn immediate_dominators(body: &Body, order: &[usize], preds: &[Vec<usize>]) -> Vec<usize> {
    let n = body.blocks.len();
    let mut rpo = vec![usize::MAX; n];
    for (pos, &b) in order.iter().enumerate() {
        rpo[b] = pos;
    }
    let mut idom = vec![usize::MAX; n];
    idom[0] = 0;
    let intersect = |mut a: usize, mut b: usize, idom: &[usize]| -> usize {
        while a != b {
            while rpo[a] > rpo[b] {
                a = idom[a];
            }
            while rpo[b] > rpo[a] {
                b = idom[b];
            }
        }
        a
    };
    loop {
        let mut changed = false;
        for &b in order.iter().skip(1) {
            let mut new = usize::MAX;
            for &p in &preds[b] {
                if idom[p] == usize::MAX {
                    continue;
                }
                new = if new == usize::MAX {
                    p
                } else {
                    intersect(p, new, &idom)
                };
            }
            if new != usize::MAX && idom[b] != new {
                idom[b] = new;
                changed = true;
            }
        }
        if !changed {
            return idom;
        }
    }
}

pub(super) fn safe_arithmetic(
    body: &Body,
    constants: &[Option<u64>],
    order: &[usize],
) -> Vec<bool> {
    let n = body.blocks.len();
    let mut preds = vec![Vec::new(); n];
    for &b in order {
        let block = &body.blocks[b];
        for inst in block.insts.get(&body.insts).unwrap() {
            if let Some(fail) = inst.fail(body) {
                preds[fail.index()].push(b);
            }
        }
        match &body.terminators[b] {
            Terminator::Jump(e) => preds[body.edges[e.index()].target.index()].push(b),
            Terminator::Branch { yes, no, .. } => {
                preds[body.edges[yes.index()].target.index()].push(b);
                preds[body.edges[no.index()].target.index()].push(b);
            }
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                preds[body.edges[otherwise.index()].target.index()].push(b);
                for arm in arms.get(&body.pools.arms).unwrap() {
                    preds[body.edges[arm.edge.index()].target.index()].push(b);
                }
            }
            Terminator::Raise {
                cleanup: Some(target),
                ..
            } => preds[target.index()].push(b),
            _ => {}
        }
    }

    let idom = immediate_dominators(body, order, &preds);
    let mut cond_defs: Vec<Option<CondDef>> = vec![None; body.values.len()];
    for inst in &body.insts {
        match *inst {
            Inst::Compare {
                result,
                op,
                left,
                right,
            } => {
                if body.values[left.index()].int().is_some() {
                    cond_defs[result.index()] = Some(CondDef::Compare(op, left, right));
                }
            }
            Inst::Unary {
                result,
                op: UnaryOp::Not,
                operand,
                ..
            } => {
                cond_defs[result.index()] = Some(CondDef::Not(operand));
            }
            _ => {}
        }
    }

    let mut safe = vec![false; body.insts.len()];
    let mut facts: Vec<HashMap<ValueId, Bound>> = vec![HashMap::new(); n];

    for &b in order {
        let mut map = if b == 0 || idom[b] == usize::MAX {
            HashMap::new()
        } else {
            facts[idom[b]].clone()
        };

        if b != 0 && preds[b].len() == 1 {
            let p = preds[b][0];
            if let Terminator::Branch { condition, yes, no } = body.terminators[p] {
                let yt = body.edges[yes.index()].target.index();
                let nt = body.edges[no.index()].target.index();
                if yt != nt && (yt == b || nt == b) {
                    let mut cond = condition;
                    let mut truth = yt == b;
                    let mut hops = 0;
                    while let Some(CondDef::Not(inner)) = cond_defs[cond.index()] {
                        cond = inner;
                        truth = !truth;
                        hops += 1;
                        if hops > 8 {
                            break;
                        }
                    }
                    if let Some(CondDef::Compare(op, left, right)) = cond_defs[cond.index()]
                        && let Some((signed, width)) = body.values[left.index()].int()
                    {
                        if let Some(c) = constants[right.index()] {
                            let cur = map
                                .get(&left)
                                .copied()
                                .unwrap_or_else(|| Bound::full(signed, width));
                            map.insert(left, cur.refine_const(op, c, width, truth));
                        } else if let Some(c) = constants[left.index()] {
                            let cur = map
                                .get(&right)
                                .copied()
                                .unwrap_or_else(|| Bound::full(signed, width));
                            map.insert(right, cur.refine_const(swap(op), c, width, truth));
                        } else {
                            let lcur = map
                                .get(&left)
                                .copied()
                                .unwrap_or_else(|| Bound::full(signed, width));
                            map.insert(left, lcur.refine_against_other(op, width, truth));
                            let rcur = map
                                .get(&right)
                                .copied()
                                .unwrap_or_else(|| Bound::full(signed, width));
                            map.insert(right, rcur.refine_against_other(swap(op), width, truth));
                        }
                    }
                }
            }
        }

        let range = body.blocks[b].insts;
        for offset in 0..range.len as usize {
            let index = range.start as usize + offset;
            let Inst::Binary {
                result,
                op: op @ (BinaryOp::Add | BinaryOp::Sub),
                left,
                right,
                ..
            } = body.insts[index]
            else {
                continue;
            };
            let Some((_, width)) = body.values[left.index()].int() else {
                continue;
            };
            let proven = match (op, constants[left.index()], constants[right.index()]) {
                (BinaryOp::Add, _, Some(c)) => map
                    .get(&left)
                    .copied()
                    .and_then(|bound| bound.add_const_safe(c, width)),
                (BinaryOp::Add, Some(c), None) => map
                    .get(&right)
                    .copied()
                    .and_then(|bound| bound.add_const_safe(c, width)),
                (BinaryOp::Sub, _, Some(c)) => map
                    .get(&left)
                    .copied()
                    .and_then(|bound| bound.sub_const_safe(c, width)),
                (BinaryOp::Sub, Some(c), None) => map
                    .get(&right)
                    .copied()
                    .and_then(|bound| bound.const_sub_safe(c, width)),
                _ => None,
            };
            if let Some(next_bound) = proven {
                safe[index] = true;
                map.insert(result, next_bound);
            }
        }
        facts[b] = map;
    }

    safe
}
