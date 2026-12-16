//! Pair a debit with its immediately following leaf operation. The evaluator
//! keeps the original instructions. Native code uses the debit's site and
//! failure edge and publishes a scalar result only after the helper succeeds.
use crate::*;
mod repeats;
mod source_cursor;
use hirsel_core_ids::{native_import::*, work_steps::table};
use repeats::repeats;
pub use repeats::{Repeat, Repeats};
pub use source_cursor::{cursor_call, cursor_definition, uses_cursors};

#[derive(Clone, Copy)]
pub enum Operand {
    Span(TransferSpan),
    Pointer(ValueId),
    Address(AddressId),
    Word(ValueId),
    Immediate(u64),
    Output(ValueId),
    InOut(ValueId, ValueId),
}

#[derive(Clone, Copy)]
pub struct TransferSpan {
    pub to: AddressId,
    pub from: AddressId,
    pub push: bool,
    pub fail: BlockId,
}

impl TransferSpan {
    pub fn widths(
        self,
        module: &Module,
        recipes: &[hirsel_core_layout::RecipeRow],
        place: PlaceTy,
        stride: u64,
    ) -> (u64, u64) {
        if self.push {
            let Some(hirsel_core_layout::FieldTy::Seq(item)) =
                crate::closed_edge(&module.types, place)
            else {
                unreachable!("checked sequence transfer")
            };
            let (size, _, width) = hirsel_core_layout::field_size(&module.types, recipes, item);
            (size, width)
        } else {
            let width = match place {
                PlaceTy::Declared(t) => recipes[t.index()].logical_size.expect("fixed clone field"),
                PlaceTy::Value(_) => stride,
            };
            (stride, width)
        }
    }
}

pub struct Pair {
    pub symbol: Symbol,
    pub args: Vec<Operand>,
}

impl Pair {
    pub fn consumes_next(&self) -> bool {
        !matches!(
            self.symbol,
            hirsel_core_work_open | hirsel_core_work_progress
        )
    }
}

pub type Pairs = std::collections::BTreeMap<usize, Pair>;

/// Leaf helpers cannot contain another operation. All output slots and
/// cursors can therefore reuse one aligned area in the task frame.
pub const CURSOR_WORDS: u64 = 6;

pub fn plan(
    module: &Module,
    body: &Body,
    constants: &[Option<u64>],
    component: bool,
) -> Result<(Pairs, Repeats, u64), &'static str> {
    if component {
        return Ok(Default::default());
    }
    let mut calls = source_cursor::calls(module, body)?;
    if !body
        .calls
        .iter()
        .any(|c| c.callee == Callee::Runtime(RtOp::WorkSteps))
    {
        return Ok((calls, Repeats::default(), 0));
    }
    calls.extend(pairs(body, constants));
    let pairs = calls;
    let repeats = repeats(module, body, constants);
    let words = if !repeats.starts.is_empty() {
        CURSOR_WORDS
    } else if pairs.values().any(|pair| {
        pair.args
            .iter()
            .any(|op| matches!(op, Operand::Output(_) | Operand::InOut(..)))
    }) {
        1
    } else {
        0
    };
    Ok((pairs, repeats, words))
}

fn pairs(body: &Body, constants: &[Option<u64>]) -> Pairs {
    let mut pairs = Pairs::new();
    let mut defs = vec![None; body.values.len()];
    for block in &body.blocks {
        for inst in block.insts.get(&body.insts).unwrap() {
            if let Inst::IntArith { result, .. } = *inst {
                defs[result.index()] = Some(inst);
            }
        }
    }
    for block in &body.blocks {
        for (i, rows) in block.insts.get(&body.insts).unwrap().windows(2).enumerate() {
            if let Some(pair) = pair(body, constants, &defs, rows) {
                pairs.insert(block.insts.start as usize + i, pair);
            }
        }
    }
    pairs
}

fn pair(
    body: &Body,
    constants: &[Option<u64>],
    defs: &[Option<&Inst>],
    rows: &[Inst],
) -> Option<Pair> {
    use Arg::Value as V;
    use Operand::*;
    let [Inst::Call { call }, operation] = rows else {
        return None;
    };
    let charge = &body.calls[call.index()];
    if charge.callee != Callee::Runtime(RtOp::WorkSteps) {
        return None;
    }
    let [V(units), V(shift), V(weight)] = charge.args.get(&body.pools.args)? else {
        return None;
    };
    let units = *units;
    let constant = |v: ValueId| constants[v.index()];
    let shift = constant(*shift)?;
    if constant(*weight)? != 0 {
        return None;
    }
    let scaled = |count: ValueId, width: u64| {
        (width == 1 && count == units)
            || constant(count)
                .and_then(|n| n.checked_mul(width))
                .is_some_and(|n| constant(units) == Some(n))
            || matches!(defs[units.index()],Some(Inst::IntArith {
            left,right, op:ArithOp::Mul, mode:ArithMode::Checked|ArithMode::Saturating, ..
        }) if *left==count && constant(*right)==Some(width))
    };
    let (symbol, work, args) = match *operation {
        Inst::Copy {
            to,
            from,
            len,
            transfer: Transfer::Plain | Transfer::Move,
        }
        | Inst::Move { to, from, len } => {
            match len {
                CopyLen::Bytes(n)
                    if n == units
                        && matches!(
                            operation,
                            Inst::Copy {
                                transfer: Transfer::Plain,
                                ..
                            } | Inst::Move { .. }
                        ) => {}
                CopyLen::Elements(n) => {
                    let PlaceTy::Value(Ty::Scalar(s)) = body.addresses[to.index()].ty else {
                        return None;
                    };
                    if !scaled(n, s.size()) {
                        return None;
                    }
                }
                _ => return None,
            }
            (
                hirsel_core_copy_work,
                table::COPY,
                vec![Address(to), Address(from), Word(units)],
            )
        }
        Inst::Call { call } => {
            let op = &body.calls[call.index()];
            if op.fail.is_some() {
                return None;
            }
            let Callee::Runtime(opcode) = op.callee else {
                return None;
            };
            let args = op.args.get(&body.pools.args)?;
            let results = op.results.get(&body.pools.values)?;
            match (opcode, args, results) {
                (RtOp::CompareBytes, [V(a), V(n), V(b), V(m)], [out])
                    if matches!(defs[units.index()],
                        Some(Inst::IntArith {op:ArithOp::Add,mode:ArithMode::Wrapping,left,right,..}) if left==n && right==m
                    ) =>
                {
                    (
                        hirsel_core_compare_work,
                        table::COPY,
                        vec![Pointer(*a), Word(*n), Pointer(*b), Word(*m), Output(*out)],
                    )
                }
                (RtOp::Crc32 | RtOp::Crc32c | RtOp::Crc64Nvme, [V(seed), V(data), V(n)], [out])
                    if *n == units =>
                {
                    let (symbol, work) = match opcode {
                        RtOp::Crc32 => (hirsel_core_crc32_work, table::CRC32),
                        RtOp::Crc32c => (hirsel_core_crc32c_work, table::CRC32C),
                        _ => (hirsel_core_crc64nvme_work, table::CRC64),
                    };
                    (
                        symbol,
                        work,
                        vec![InOut(*seed, *out), Pointer(*data), Word(*n)],
                    )
                }
                (_, [V(state), V(data), V(n)], []) => {
                    let (symbol, work, width) = match opcode {
                        RtOp::Sha1Blocks => (hirsel_core_sha1_blocks_work, table::SHA1, 1),
                        RtOp::Sha1Compress => (hirsel_core_sha1_compress_work, table::SHA1, 64),
                        RtOp::Sha256Blocks => (hirsel_core_sha256_blocks_work, table::SHA256, 64),
                        RtOp::Sha512Blocks => (hirsel_core_sha512_blocks_work, table::SHA512, 128),
                        _ => return None,
                    };
                    if !scaled(*n, width) {
                        return None;
                    }
                    (
                        symbol,
                        work,
                        vec![Pointer(*state), Pointer(*data), Word(*n)],
                    )
                }
                (_, [V(acc), V(data), V(secret), V(n)], []) => {
                    let (symbol, width) = match opcode {
                        RtOp::Xxh3Blocks => (hirsel_core_xxh3_blocks_work, 1024),
                        RtOp::Xxh3Stripes => (hirsel_core_xxh3_stripes_work, 64),
                        _ => return None,
                    };
                    if !scaled(*n, width) {
                        return None;
                    }
                    (
                        symbol,
                        table::XXH3,
                        vec![Pointer(*acc), Pointer(*data), Pointer(*secret), Word(*n)],
                    )
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    (shift == u64::from(work.shift)).then_some(Pair { symbol, args })
}
