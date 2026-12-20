use super::*;
use hirsel_core_ids::work_steps::{Work, table};

#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) enum Bytes {
    Fixed(u64),
    Wrap(ValueId, u64),
    Sat(ValueId, u64),
    Exact(ValueId, u64),
}

impl Bytes {
    fn count(self) -> Option<ValueId> {
        match self {
            Self::Fixed(_) => None,
            Self::Wrap(v, _) | Self::Sat(v, _) | Self::Exact(v, _) => Some(v),
        }
    }

    pub(super) fn covers(self, need: Self) -> bool {
        match (self, need) {
            (Self::Fixed(a), Self::Fixed(b)) => a == b,
            (
                Self::Wrap(v, k) | Self::Sat(v, k) | Self::Exact(v, k),
                Self::Wrap(w, j) | Self::Sat(w, j) | Self::Exact(w, j),
            ) if v == w && k == j => {
                k == 1
                    || self == need
                    || matches!(self, Self::Sat(..)) && !matches!(need, Self::Sat(..))
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Incoming {
    count: usize,
    predecessor: Option<usize>,
}

impl Incoming {
    fn add(&mut self, from: Option<usize>) {
        self.count = self.count.saturating_add(1);
        self.predecessor = if self.count == 1 { from } else { None };
    }
}

pub(super) struct Facts<'a> {
    definitions: Vec<Option<&'a Inst>>,
    incoming: Vec<Incoming>,
}

impl<'a> Facts<'a> {
    pub(super) fn new(b: &'a Body, budget: &Debit<'_>) -> Result<Self, Error> {
        let mut definitions = Vec::new();
        budget.reserve(&mut definitions, b.values.len())?;
        definitions.resize(b.values.len(), None);
        let mut incoming = Vec::new();
        budget.reserve(&mut incoming, b.blocks.len())?;
        incoming.resize(b.blocks.len(), Incoming::default());
        incoming[0].add(None);
        for (bi, block) in b.blocks.iter().enumerate() {
            budget.check()?;
            for row in block.insts.get(&b.insts).unwrap_or_default() {
                budget.check()?;
                if let Some(f) = row.fail(b) {
                    incoming[f.index()].add(None);
                }
                match *row {
                    Inst::Const { result, .. }
                    | Inst::IntArith { result, .. }
                    | Inst::Read { result, .. }
                    | Inst::LayoutConst { result, .. } => definitions[result.index()] = Some(row),
                    _ => {}
                }
            }
            let mut edge = |edge: EdgeId| {
                incoming[b.edges[edge.index()].target.index()].add(Some(bi));
            };
            match b.terminators[bi] {
                Terminator::Jump(e) => edge(e),
                Terminator::Branch { yes, no, .. } => {
                    edge(yes);
                    edge(no);
                }
                Terminator::Switch {
                    arms, otherwise, ..
                } => {
                    for arm in arms.get(&b.pools.arms).unwrap_or_default() {
                        budget.check()?;
                        edge(arm.edge);
                    }
                    edge(otherwise);
                }
                Terminator::Raise {
                    cleanup: Some(to), ..
                } => incoming[to.index()].add(None),
                _ => {}
            }
        }
        Ok(Self {
            definitions,
            incoming,
        })
    }

    pub(super) fn incoming(&self, block: usize) -> usize {
        self.incoming[block].count
    }

    pub(super) fn definition(&self, v: ValueId) -> Option<&'a Inst> {
        self.definitions[v.index()]
    }

    pub(super) fn constant(&self, v: ValueId) -> Option<u64> {
        match self.definitions[v.index()] {
            Some(Inst::Const { bits, .. }) => Some(*bits),
            _ => None,
        }
    }

    fn stride(&self, v: ValueId) -> Option<u64> {
        match self.definition(v)? {
            Inst::IntArith {
                op: ArithOp::Add,
                mode: ArithMode::Saturating,
                left,
                right,
                ..
            } => Some(self.constant(*left)?.saturating_add(self.constant(*right)?)),
            _ => self.constant(v),
        }
    }

    pub(super) fn bytes(&self, v: ValueId) -> Bytes {
        if let Some(n) = self.constant(v) {
            return Bytes::Fixed(n);
        }
        if let Some(Inst::IntArith {
            op: ArithOp::Mul,
            mode: mode @ (ArithMode::Wrapping | ArithMode::Saturating),
            left,
            right,
            ..
        }) = self.definitions[v.index()]
            && let Some(stride) = self.stride(*right)
        {
            let saturating = *mode == ArithMode::Saturating;
            return match (self.constant(*left), saturating) {
                (Some(n), false) => Bytes::Fixed(n.wrapping_mul(stride)),
                (Some(n), true) => Bytes::Fixed(n.saturating_mul(stride)),
                (None, false) => Bytes::Wrap(*left, stride),
                (None, true) => Bytes::Sat(*left, stride),
            };
        }
        Bytes::Wrap(v, 1)
    }

    pub(super) fn prepaid(
        &self,
        b: &Body,
        mut bi: usize,
        mut before: usize,
        needed: Bytes,
        after: Option<ValueId>,
        work: Work,
        budget: &Debit<'_>,
    ) -> Result<bool, Error> {
        let mut defined = after.is_none();
        let mut paid = false;
        for _ in 0..=b.blocks.len() {
            budget.check()?;
            let block = &b.blocks[bi];
            let rows = block.insts.get(&b.insts).unwrap_or_default();
            for row in rows[..before].iter().rev() {
                budget.check()?;
                let defines_after =
                    matches!(row, Inst::IntArith { result, .. } if Some(*result) == after);
                if paid {
                    if defines_after {
                        return Ok(true);
                    }
                    continue;
                }
                if let Inst::Call { call } = row {
                    let call = &b.calls[call.index()];
                    let Some([Arg::Value(units), Arg::Value(shift), Arg::Value(weight)]) =
                        call.args.get(&b.pools.args)
                    else {
                        return Ok(false);
                    };
                    if !(call.callee == Callee::Runtime(RtOp::WorkSteps)
                        && self.bytes(*units).covers(needed)
                        && self.constant(*shift) == Some(u64::from(work.shift))
                        && self.constant(*weight) == Some(work.weight))
                    {
                        return Ok(false);
                    }
                    if defined {
                        return Ok(true);
                    }
                    paid = true;
                    continue;
                }
                if !matches!(
                    row,
                    Inst::Const { .. }
                        | Inst::Unary { .. }
                        | Inst::Binary { .. }
                        | Inst::IntArith { .. }
                        | Inst::Compare { .. }
                        | Inst::Pointer { .. }
                        | Inst::Address { .. }
                        | Inst::Read { .. }
                        | Inst::LayoutConst { .. }
                ) {
                    return Ok(false);
                }
                defined |= defines_after;
                if let Some(n) = needed.count() {
                    if matches!(row,
                        Inst::Const{result,..} | Inst::Unary{result,..} | Inst::Binary{result,..} | Inst::IntArith{result,..}
                        | Inst::Compare{result,..} | Inst::Read{result,..} | Inst::Pointer{result,..}
                        | Inst::LayoutConst{result,..} if *result == n)
                        || matches!(row, Inst::IntArith{flag:Some(v),..} if *v==n)
                    {
                        return Ok(false);
                    }
                }
            }
            if !paid && let Some(n) = needed.count() {
                for param in block.params.get(&b.pools.values).unwrap_or_default() {
                    budget.check()?;
                    if *param == n {
                        return Ok(false);
                    }
                }
            }
            let Some(pred) = self.incoming[bi].predecessor else {
                return Ok(false);
            };
            bi = pred;
            before = b.blocks[pred].insts.len as usize;
        }
        Ok(false)
    }

    pub(super) fn check_operations(&self, b: &Body, budget: &Debit<'_>) -> Result<(), Error> {
        for (bi, block) in b.blocks.iter().enumerate() {
            budget.check()?;
            for (k, row) in block
                .insts
                .get(&b.insts)
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                budget.check()?;
                let Inst::Call { call } = *row else { continue };
                let call = &b.calls[call.index()];
                if call.callee != Callee::Runtime(RtOp::ZeroBytes) {
                    continue;
                }
                let args = call.args.get(&b.pools.args).unwrap_or_default();
                let Some(Arg::Value(n)) = args.last() else {
                    return Err(Error::Invalid("missing bulk operation length".into()));
                };
                let needed = self.bytes(*n);
                if needed == Bytes::Fixed(0) {
                    continue;
                }
                if !self.prepaid(b, bi, k, needed, None, table::COPY, budget)? {
                    return Err(Error::Invalid(format!(
                        "b{bi}: bulk operation lacks matching MEM-30 precharge"
                    )));
                }
            }
        }
        Ok(())
    }
}
