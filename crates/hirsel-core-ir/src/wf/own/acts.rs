use super::*;

impl Own<'_> {
    pub(in crate::wf) fn acts(&self, m: &Module, i: &Inst, out: &mut Vec<Act>) {
        out.clear();
        match *i {
            Inst::Address { address, .. } => {
                if !self.deref_hits[address.index()].is_empty() {
                    out.push(Act::Use(address));
                }
            }
            Inst::Read {
                result,
                address,
                mode,
            } => {
                out.push(Act::Use(address));
                // A `take` moves the bytes out: the place is left as a drop leaves it.
                if mode == ReadMode::Take {
                    out.push(Act::Drop(address));
                }
                if let Some(&ri) = self.read_idx.get(&result.index()) {
                    out.push(Act::Fresh(ri));
                }
                out.push(Act::Define(result));
            }
            Inst::Simd {
                op: SimdOp::From | SimdOp::Lanes,
                first,
                ..
            } => out.push(Act::ReadPacket(first)),
            Inst::Case { address, .. } => out.push(Act::Use(address)),
            Inst::Drop { address, .. } => out.push(Act::Drop(address)),
            Inst::Store { address, value } => {
                // A holder word takes only an owner, which it consumes; a data word
                // or pointer slot takes an owned value; any other word borrows it.
                if self.modes.store_takes(self.b, address, value) {
                    out.push(Act::Consume(value));
                } else if self.modes.owned(value) {
                    out.push(Act::Live(value));
                }
                out.push(Act::Write(address));
                if let Some(f) = self.whole_flag(address) {
                    out.push(Act::Flag(
                        f,
                        self.consts.get(&value.index()).map(|&c| c != 0),
                    ));
                }
            }
            Inst::SetCase { address, .. }
            | Inst::PutLanes { to: address, .. }
            | Inst::Closure { to: address, .. } => out.push(Act::Write(address)),
            Inst::Carrier { to, kind } => {
                if let CarrierKind::Slice { from, .. }
                | CarrierKind::Column { from, .. }
                | CarrierKind::MapGroups { from }
                | CarrierKind::FrozenView { from } = kind
                {
                    out.push(Act::Use(from));
                }
                out.push(Act::Write(to));
            }
            Inst::Copy { to, from, .. } | Inst::Move { to, from, .. } => {
                out.push(Act::Use(from));
                if let Inst::Copy {
                    transfer: Transfer::Move,
                    ..
                } = *i
                    && self.modes.owning[from.index()]
                {
                    out.push(Act::Drop(from));
                }
                out.push(Act::Write(to));
                if self.has_dest
                    && self.n.addrs[to.index()]
                        .iter()
                        .any(|p| p.root == self.slots)
                {
                    out.push(Act::CopyToDest(from));
                }
                if self.cleans[to.index()] || self.cleans[from.index()] {
                    out.push(Act::Derive(to, from));
                }
            }
            Inst::Grow { carrier, .. } | Inst::PromoteFrame { carrier } => {
                out.push(Act::Use(carrier));
                out.push(Act::Invalidate(carrier));
            }
            Inst::StorageLive { slot } | Inst::StorageDead { slot } => {
                out.push(if matches!(i, Inst::StorageLive { .. }) {
                    Act::Begin(slot.index())
                } else {
                    Act::Dead(slot.index())
                });
                if self.guards.contains_key(&slot.index())
                    || self.reads_of_flag.contains_key(&slot.index())
                {
                    out.push(Act::Flag(slot.index(), None));
                }
            }
            Inst::Call { call } => {
                let site = &self.b.calls[call.index()];
                let sig = &m.signatures[site.signature.index()];
                if let Callee::Closure(a) = site.callee {
                    out.push(Act::Use(a));
                }
                let args = site.args.get(&self.b.pools.args).unwrap_or_default();
                let dest = usize::from(sig.dest.is_some());
                let skip = usize::from(matches!(site.callee, Callee::Closure(_)));
                for (k, arg) in args.iter().enumerate() {
                    let Arg::Address(a) = *arg else { continue };
                    match k.checked_sub(dest).map(|k| sig.params.get(k + skip)) {
                        None => out.push(Act::ResultWrite(a)),
                        Some(Some(Param::Address {
                            loan: Loan::Mut, ..
                        })) => out.push(Act::Write(a)),
                        _ => out.push(Act::Use(a)),
                    }
                }
                // An `own` argument is consumed, on the failure edge too (§3.9); a
                // `borrow` argument is used.
                for (k, arg) in args.iter().enumerate() {
                    let Arg::Value(v) = *arg else { continue };
                    match k.checked_sub(dest).and_then(|k| sig.params.get(k + skip)) {
                        Some(Param::Own(_)) => out.push(Act::Consume(v)),
                        Some(Param::Borrow { .. }) => out.push(Act::Live(v)),
                        _ => {}
                    }
                }
                if let Some(&k) = self.lends.get(&call.index()) {
                    out.push(Act::Lend(k, sig.dest.is_none()));
                }
                let results = site.results.get(&self.b.pools.values).unwrap_or_default();
                out.extend(results.iter().map(|&r| Act::Define(r)));
            }
            // Scalar and vector values: no place is read or written.
            Inst::Const { .. }
            | Inst::ReadStatic { .. }
            | Inst::FunctionRef { .. }
            | Inst::DescriptorRef { .. }
            | Inst::Unary { .. }
            | Inst::Binary { .. }
            | Inst::Compare { .. }
            | Inst::Convert { .. }
            | Inst::IntArith { .. }
            | Inst::MulAdd { .. }
            | Inst::ScalarUnary { .. }
            | Inst::UpdateMask { .. }
            | Inst::LayoutConst { .. }
            | Inst::CompactWidth { .. }
            | Inst::Simd { .. }
            | Inst::SimdTernary { .. }
            | Inst::SimdShuffle { .. }
            | Inst::SimdExtract { .. } => {}
            // A place's address as a value is no access: a later access through it is
            // an `address` whose base dereferences it (`deref_hits`).
            Inst::Pointer { .. } | Inst::Prefetch { .. } => {}
            // Blocks, regions and counted nodes are owned values (§2.4); their storage
            // is the memory checker's, not this pass's.
            Inst::Alloc { result, .. } | Inst::RegionOpen { result } => {
                out.push(Act::Define(result));
            }
            Inst::Free { block: v, .. }
            | Inst::RegionClose { region: v }
            | Inst::Release { node: v, .. } => out.push(Act::Consume(v)),
            Inst::Share { to, node, .. } => {
                out.push(Act::Live(node));
                out.push(Act::Define(to));
            }
            Inst::TryUnwrap { node, .. } => out.push(Act::Live(node)),
            Inst::Trim { block, region, .. } => {
                out.push(Act::Live(block));
                out.push(Act::Live(region));
            }
            Inst::LimitEnter { .. } | Inst::LimitExit => {}
            // A frame slot's charge record, not the value it holds.
            Inst::FrameAdmit { .. } | Inst::FrameActive { .. } | Inst::FrameRefund { .. } => {}
            // The closed length instructions: `from` is moved into storage and
            // `to` is filled from it; the carrier's storage changes under any view.
            Inst::SeqPush { carrier, from } => {
                out.push(Act::Use(carrier));
                out.push(Act::Drop(from));
                out.push(Act::Invalidate(carrier));
            }
            Inst::SeqPop { carrier, to } => {
                out.push(Act::Use(carrier));
                out.push(Act::Invalidate(carrier));
                out.push(Act::Write(to));
            }
            Inst::SeqTruncate { carrier, .. } => {
                out.push(Act::Use(carrier));
                out.push(Act::Invalidate(carrier));
            }
            Inst::Exchange { a, b } => {
                for x in [a, b] {
                    out.push(Act::Use(x));
                    out.push(Act::Invalidate(x));
                }
            }
            // Markers and budget checks: no place.
            Inst::Step { .. }
            | Inst::StackCheck { .. }
            | Inst::BuiltinUse { .. }
            | Inst::LoopIteration => {}
        }
        // A walk through an owned pointer uses it.
        let walked = match *i {
            Inst::Address { address, .. } | Inst::Pointer { address, .. } => Some(address),
            _ => None,
        };
        for k in 0..out.len() {
            let a = match out[k] {
                Act::Use(a)
                | Act::Drop(a)
                | Act::Write(a)
                | Act::ResultWrite(a)
                | Act::Invalidate(a) => a,
                _ => continue,
            };
            if let Some(v) = self.modes.base[a.index()].filter(|&v| self.modes.owned(v)) {
                out.push(Act::Live(v));
            }
        }
        if let Some(v) = walked
            .and_then(|a| self.modes.base[a.index()])
            .filter(|&v| self.modes.owned(v))
        {
            out.push(Act::Live(v));
        }
    }
}
