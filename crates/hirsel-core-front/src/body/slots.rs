//! Core-private uninhabited storage over the shared List admission/carrier.
//! Slots is the nominal single-field record { raw: List[T] }. Its header's
//! length counts live slots; locations of holes remain core's responsibility.
use super::*;

use hirsel_core_ir::{ArithMode, ArithOp};

impl<'c, 'a> Cx<'c, 'a, '_> {
    fn publish_slot(&mut self, header: ValueId, n: NodeId) -> Option<()> {
        let one = self.konst(Ty::Scalar(Scalar::U64), 1, n)?;
        self.slots_count(header, true, one, n)
    }

    pub(super) fn slots_value(
        &mut self,
        name: &str,
        item: TyId,
        vals: &[Option<ValueId>],
        result: TyId,
        n: NodeId,
    ) -> Option<Option<ValueId>> {
        match name {
            // list_with_capacity writes the payload's three carrier words by
            // byte offset. Slots' sole raw field has exactly those same words.
            "slots_new" => Some(self.slots_new(item, vals[0]?, result, n)),
            "slots_empty" => Some(self.empty_list(result, n)),
            // Slot liveness is the kernels' own count (slice 7 rewrites them):
            // these hand-offs emit nothing.
            "slots_finish_list" => Some(None),
            "slots_put" => {
                let header = vals[0]?;
                let index = vals[1]?;
                let (at, _) = self.slots_at(item, header, index, n)?;
                let rep = self.rep_at(item, n)?;
                self.install(at, rep, vals[2], n);
                self.consume(vals[2], n);
                self.publish_slot(header, n)?;
                Some(None)
            }
            "slots_take" => {
                let header = vals[0]?;
                let index = vals[1]?;
                let (at, _) = self.slots_at(item, header, index, n)?;
                let value = self.read_carried(at, item, n);
                let saved = self.slot(item, value, n)?;
                let one = self.konst(Ty::Scalar(Scalar::U64), 1, n)?;
                self.slots_count(header, false, one, n)?;
                let value = self.read_carried(saved, item, n);
                self.temp(result, value);
                Some(value)
            }
            "slots_view" | "slots_list_view" => {
                let (at, _) = self.slots_at(item, vals[0]?, vals[1]?, n)?;
                Some(self.read_carried(at, item, n))
            }
            "slots_move" | "slots_shift" | "slots_list_move" => {
                let source_header = vals[0]?;
                let (target_header, to) = if name == "slots_shift" {
                    (source_header, vals[2]?)
                } else {
                    (vals[2]?, vals[3]?)
                };
                // FORM #90: a move between distinct blocks is a run of `count`
                // slots, one copy; a shift is one slot.
                let count = if name == "slots_shift" {
                    self.konst(Ty::Scalar(Scalar::U64), 1, n)?
                } else {
                    vals[4]?
                };
                // A run of none may leave an empty ring, whose `data` is null: its
                // slots are formed only once the run holds one.
                let done = if name == "slots_shift" {
                    None
                } else {
                    let zero = self.konst(Ty::Scalar(Scalar::U64), 0, n)?;
                    let some = self.list_compare(CompareOp::Ne, count, zero, n);
                    let (run, done) = (self.new_block(&[]), self.new_block(&[]));
                    self.list_branch(some, run, done, n);
                    self.start(run);
                    Some(done)
                };
                let (_, ty) = self.slots_at(item, source_header, vals[1]?, n)?;
                self.slots_at(item, target_header, to, n)?;
                let src_cap =
                    self.read_sequence_word(source_header, 16, Ty::Scalar(Scalar::U64), n);
                let dst_cap =
                    self.read_sequence_word(target_header, 16, Ty::Scalar(Scalar::U64), n);
                let (src_end, src_over) =
                    self.list_arith(ArithOp::Add, ArithMode::Checked, vals[1]?, count, n);
                let (dst_end, dst_over) =
                    self.list_arith(ArithOp::Add, ArithMode::Checked, to, count, n);
                let src_no_over = self.emit_unary(UnaryOp::Not, BOOL, src_over, n)?;
                let dst_no_over = self.emit_unary(UnaryOp::Not, BOOL, dst_over, n)?;
                let src_fits = self.list_compare(CompareOp::Le, src_end, src_cap, n);
                let dst_fits = self.list_compare(CompareOp::Le, dst_end, dst_cap, n);
                let src_ok = self.list_bool(BinaryOp::BitAnd, src_no_over, src_fits, n);
                let dst_ok = self.list_bool(BinaryOp::BitAnd, dst_no_over, dst_fits, n);
                let both_ok = self.list_bool(BinaryOp::BitAnd, src_ok, dst_ok, n);
                self.require_invariant(both_ok, n);
                let carrier = self.list_carrier(item, n)?;
                let emit_copy = |cx: &mut Self| {
                    let source_copy =
                        cx.carrier_deref_index(source_header, carrier, vals[1].unwrap(), ty, n);
                    let target_copy = cx.carrier_deref_index(target_header, carrier, to, ty, n);
                    cx.inst(
                        Inst::Copy {
                            to: target_copy,
                            from: source_copy,
                            len: hirsel_core_ir::CopyLen::Elements(count),
                            transfer: Transfer::Move,
                        },
                        n,
                    );
                };
                if !matches!(ty, PlaceTy::Declared(_)) {
                    emit_copy(self);
                } else {
                    match self.list_storage(item, n)? {
                        lists::ListStorage::Empty => {}
                        lists::ListStorage::Stored => emit_copy(self),
                        lists::ListStorage::Dynamic(is_zst) => {
                            let do_copy = self.new_block(&[]);
                            let after_copy = self.new_block(&[]);
                            self.list_branch(is_zst, after_copy, do_copy, n);
                            self.start(do_copy);
                            emit_copy(self);
                            self.jump(after_copy, &[], n);
                            self.start(after_copy);
                        }
                    }
                }
                if let Some(done) = done {
                    self.jump(done, &[], n);
                    self.start(done);
                }
                // General transfers count both live sets. A shift keeps the
                // count and permits self-moves without two mutable borrows.
                // Sort's aliases leave both headers fixed: Hole tracks its exact live set and restores
                // xs before the zero-length scratch's structural free.
                if name == "slots_move" {
                    self.slots_count(source_header, false, count, n)?;
                    self.slots_count(target_header, true, count, n)?;
                }
                Some(None)
            }
            "slots_free" => {
                self.slots_free(item, vals[0]?, n)?;
                Some(None)
            }
            _ => None,
        }
    }

    fn slots_new(
        &mut self,
        item: TyId,
        count: ValueId,
        result: TyId,
        n: NodeId,
    ) -> Option<ValueId> {
        let list_id = match self.rep(result) {
            Ok(Rep::Place(id)) => id,
            Err(what) => {
                self.gap(n, what);
                return None;
            }
            _ => return None,
        };
        let carrier = self.list_carrier(item, n)?;
        let zero = self.konst(Ty::Scalar(Scalar::U64), 0, n)?;
        let emit_zst_slots = |cx: &mut Self, to: AddressId| -> Option<()> {
            // List uses MAX capacity for ZSTs. Form a Slice(0..count) from an Empty ZST
            // carrier so cap == count without any heap allocation or raw cap store, then
            // reset len to 0.
            let tmp = cx.new_slot(PlaceTy::Declared(carrier), n);
            cx.inst(
                Inst::Carrier {
                    to: tmp,
                    kind: hirsel_core_ir::CarrierKind::Empty,
                },
                n,
            );
            let tmp_ptr = cx.pointer(tmp, n);
            let tmp_cap = cx.carrier_word(tmp_ptr, carrier, SeqWord::Cap, n);
            let fits = cx.list_compare(CompareOp::Le, count, tmp_cap, n);
            cx.require_invariant(fits, n);
            cx.set_carrier_word(tmp_ptr, carrier, SeqWord::Len, count, n);
            cx.inst(
                Inst::Carrier {
                    to,
                    kind: hirsel_core_ir::CarrierKind::Slice {
                        from: tmp,
                        lo: zero,
                        hi: count,
                    },
                },
                n,
            );
            let out_ptr = cx.pointer(to, n);
            cx.sequence_word(out_ptr, 8, Ty::Scalar(Scalar::U64), zero, n);
            Some(())
        };
        match self.list_storage(item, n)? {
            lists::ListStorage::Stored => self.list_with_capacity(item, count, result, n),
            lists::ListStorage::Empty => {
                let to = self.result_slot(PlaceTy::Declared(list_id), n);
                emit_zst_slots(self, to)?;
                let value = self.pointer(to, n);
                self.temp(result, Some(value));
                Some(value)
            }
            lists::ListStorage::Dynamic(is_zst) => {
                let to = self.result_slot(PlaceTy::Declared(list_id), n);
                let zst_blk = self.new_block(&[]);
                let stored_blk = self.new_block(&[]);
                let done = self.new_block(&[]);
                self.list_branch(is_zst, zst_blk, stored_blk, n);
                self.start(zst_blk);
                emit_zst_slots(self, to)?;
                self.jump(done, &[], n);
                self.start(stored_blk);
                let built = self.list_with_capacity(item, count, result, n)?;
                self.consume(Some(built), n);
                let src = self.address(
                    AddressBase::Value(built),
                    &[],
                    PlaceTy::Declared(list_id),
                    n,
                );
                self.inst(
                    Inst::Copy {
                        to,
                        from: src,
                        len: hirsel_core_ir::CopyLen::Whole,
                        transfer: Transfer::Move,
                    },
                    n,
                );
                self.jump(done, &[], n);
                self.start(done);
                let value = self.pointer(to, n);
                self.temp(result, Some(value));
                Some(value)
            }
        }
    }

    fn slots_at(
        &mut self,
        item: TyId,
        header: ValueId,
        index: ValueId,
        n: NodeId,
    ) -> Option<(AddressId, PlaceTy)> {
        let carrier = self.list_carrier(item, n)?;
        let place = self.place_ty(item, n)?;
        if matches!(place, PlaceTy::Declared(_))
            && matches!(self.list_storage(item, n)?, lists::ListStorage::Empty)
        {
            return Some((self.new_slot(place, n), place));
        }
        let cap = self.read_sequence_word(header, 16, Ty::Scalar(Scalar::U64), n);
        let in_cap = self.list_compare(CompareOp::Lt, index, cap, n);
        self.require_invariant(in_cap, n);
        let at = self.element_address(item, header, carrier, index, place, n)?;
        Some((at, place))
    }

    fn slots_count(&mut self, header: ValueId, add: bool, by: ValueId, n: NodeId) -> Option<()> {
        let count = self.read_sequence_word(header, 8, Ty::Scalar(Scalar::U64), n);
        let next = if add {
            let cap = self.read_sequence_word(header, 16, Ty::Scalar(Scalar::U64), n);
            let (next, over) = self.list_arith(ArithOp::Add, ArithMode::Checked, count, by, n);
            let no_over = self.emit_unary(UnaryOp::Not, BOOL, over, n)?;
            let within = self.list_compare(CompareOp::Le, next, cap, n);
            let ok = self.list_bool(BinaryOp::BitAnd, no_over, within, n);
            self.require_invariant(ok, n);
            next
        } else {
            let (next, over) = self.list_arith(ArithOp::Sub, ArithMode::Checked, count, by, n);
            let no_over = self.emit_unary(UnaryOp::Not, BOOL, over, n)?;
            let within = self.list_compare(CompareOp::Le, next, count, n);
            let ok = self.list_bool(BinaryOp::BitAnd, no_over, within, n);
            self.require_invariant(ok, n);
            next
        };
        self.sequence_word(header, 8, Ty::Scalar(Scalar::U64), next, n);
        Some(())
    }

    fn slots_free(&mut self, item: TyId, header: ValueId, n: NodeId) -> Option<()> {
        let edge = self.edge_field(item, n)?;
        let storage_ty = self.e.storage_ptr(FieldTy::Seq(Box::new(edge)));
        let capacity = self.read_sequence_word(header, 16, Ty::Scalar(Scalar::U64), n);
        let data = self.take_sequence_data(header, storage_ty, n);
        let plan = self.list_plan(item, capacity, None, n)?;
        let null = self.konst(storage_ty, 0, n)?;
        let nonnull = self.value(Ty::Scalar(Scalar::Bool));
        self.inst(
            Inst::Compare {
                result: nonnull,
                op: CompareOp::Ne,
                left: data,
                right: null,
            },
            n,
        );
        let free = self.new_block(&[]);
        let done = self.new_block(&[]);
        let yes = self.edge(free, &[]);
        let no = self.edge(done, &[]);
        self.end(
            Terminator::Branch {
                condition: nonnull,
                yes,
                no,
            },
            Some(n),
        );
        self.start(free);
        self.inst(
            Inst::Free {
                block: data,
                charge: plan.charge,
            },
            n,
        );
        self.jump(done, &[], n);
        self.start(done);
        self.consume(Some(header), n);
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ModuleInput;
    use hirsel_core_resolve::{CorpusManifest, PackageManifest};
    use std::path::Path;

    #[test]
    fn own_finalizers_are_core_only() {
        let (index, modules) =
            crate::tests::program_inputs("type Hole { n: u64 } drop(h) {} fn go() {}");
        let p = Program::declare(&index, &modules);
        assert!(
            p.refusals
                .iter()
                .any(|r| r.rule == "FAIL-11" && r.message.contains("only core")),
            "{:?}",
            p.refusals
        );
    }

    /// MEM-17: a clone body replaces the structural copy, so outside core it would let
    /// any type mint copies that bypass its own fields' clones.
    #[test]
    fn clone_bodies_are_core_only() {
        let (index, modules) = crate::tests::program_inputs(
            "type Hole { n: u64 }\nclone(h: Hole) { Ok(Hole(n: 1)) }\nfn go() {}",
        );
        let p = Program::declare(&index, &modules);
        assert!(
            p.refusals
                .iter()
                .any(|r| r.rule == "MEM-17" && r.message.contains("only core")),
            "{:?}",
            p.refusals
        );
    }

    /// MEM-17 clone bodies add 100 to `n`, which no field walk does.
    /// `TestCopy` is declared in the prelude and its
    /// body in `list`, where the private kernel `test_bump` lives, as the Map's body sits
    /// beside its kernels; the body clones `List[T]` for an unbounded `T`, admitted only
    /// by the clone assumption. The derived clone calls each generic instance's body at
    /// depth and inside a generic body. When the second field's clone raises Capacity,
    /// cleanup drops the first field's copy and refunds its eight bytes.
    const CLONE_PRELUDE: &str =
        include_str!("../../../../core/front/fixtures/slots-clone-prelude.hirsel");
    const CLONE_LAWS: &str =
        include_str!("../../../../core/front/fixtures/slots-clone-laws.hirsel");

    /// The real core, with `prelude` appended to module `core` and `list` to `list`.
    fn core_inputs(
        prelude: &str,
        list: &str,
    ) -> (hirsel_core_resolve::NameIndex, Vec<ModuleInput>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let package = hirsel_core_ids::PackageId {
            name: "core".into(),
            version: "1".into(),
        };
        let mut corpus = CorpusManifest {
            core: package.clone(),
            packages: vec![
                PackageManifest::directory(&root.join("core/core"), package, true).unwrap(),
            ],
        }
        .load()
        .unwrap();
        for (module, text) in [("core", prelude), ("list", list)] {
            corpus
                .sources
                .iter_mut()
                .find(|s| s.module.modules == [module])
                .unwrap()
                .text
                .push_str(text);
        }
        let parsed = corpus.parse();
        let index = corpus.index(&parsed);
        let modules = corpus
            .sources
            .iter()
            .zip(parsed.files)
            .enumerate()
            .map(|(source_id, (s, p))| ModuleInput {
                source: hirsel_core_resolve::SourceId(source_id as u32),
                id: index.module(&s.module).unwrap(),
                syntax: p.syntax.into(),
            })
            .collect();
        (index, modules)
    }

    /// MEM-17: a clone body runs for every instance its type may be cloned at, so a
    /// second body for the type, or one assuming a bound the type does not declare (here
    /// `plain`, which `TestCopy[String]` lacks), is refused.
    #[test]
    fn clone_body_is_one_per_type_and_assumes_no_bound() {
        // The duplicate sits in another module than the first body: two in one module
        // are already one name declared twice in the index.
        for (prelude, extra, message) in [
            (
                "clone[T](t: TestCopy[T]) { Error(Capacity(requested: 1, available: 0)) }",
                "",
                "one clone body",
            ),
            (
                "",
                "type TestBound[T] { x: T }\nclone[T: plain](t: TestBound[T]) { Ok(TestBound(x: t.x)) }",
                "no stronger bounds",
            ),
            // No parameter names a type, yet the body is still an item to refuse.
            (
                "",
                "clone() { Error(Capacity(requested: 1, available: 0)) }",
                "one view of a core own type",
            ),
        ] {
            let (index, modules) = core_inputs(
                &format!("{CLONE_PRELUDE}\n{prelude}\n"),
                &format!("{CLONE_LAWS}\n{extra}\n"),
            );
            let p = Program::declare(&index, &modules);
            assert!(
                p.refusals
                    .iter()
                    .any(|r| r.rule == "MEM-17" && r.message.contains(message)),
                "{message}: {:?}",
                p.refusals
            );
        }
    }
}
