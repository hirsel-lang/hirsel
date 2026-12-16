//! Storage block sizes and zeroing: an `alloc .. capacity` or a `grow` sized
//! by the carrier form's [`StorageBytes`] rule in the native layout, blocks
//! zeroed past what moved into them, and slots zeroed by [`zeroed_slot`].
use super::function::Function;
use super::*;
use cranelift_codegen::ir::{Value, condcodes::IntCC};
use cranelift_frontend::FunctionBuilder;
use hirsel_core_ids::native_import;
use hirsel_core_layout::storage::{Arith, StorageBytes, zeroed_slot};

const INLINE_FILL_MAX_BYTES: u64 = 64;

#[derive(Clone, Copy)]
pub(super) struct RepeatFill {
    pub index: ValueId,
    pub bound: ValueId,
    pub bound_val: u64,
    pub base: AddressBase,
    pub field_offset: u64,
    pub address: AddressId,
    pub byte: Option<ValueId>,
    pub byte_const: Option<u64>,
    pub stride: u64,
    pub starts_at_zero: bool,
}

fn address_used_elsewhere(body: &Body, target: AddressId, ignore_block: usize) -> bool {
    for (i, addr) in body.addresses.iter().enumerate() {
        if i != target.index() && matches!(addr.base, AddressBase::Address(a) if a == target) {
            return true;
        }
    }
    for (b_idx, block) in body.blocks.iter().enumerate() {
        if b_idx == ignore_block {
            continue;
        }
        for inst in block.insts.get(&body.insts).unwrap() {
            let mut found = false;
            match *inst {
                Inst::Address { address, .. }
                | Inst::Read { address, .. }
                | Inst::Store { address, .. }
                | Inst::PutLanes { to: address, .. }
                | Inst::Pointer { address, .. }
                | Inst::Case { address, .. }
                | Inst::SetCase { address, .. }
                | Inst::Drop { address, .. }
                | Inst::Closure { to: address, .. }
                | Inst::Grow {
                    carrier: address, ..
                }
                | Inst::Alloc {
                    place: AllocPlace::LentFrame(address),
                    ..
                } => found = address == target,
                Inst::Carrier { to, kind } => {
                    found = to == target
                        || match kind {
                            c::CarrierKind::Slice { from, .. }
                            | c::CarrierKind::Column { from, .. }
                            | c::CarrierKind::MapGroups { from }
                            | c::CarrierKind::LocatorWindow { from }
                            | c::CarrierKind::FrozenView { from } => from == target,
                            c::CarrierKind::Frame { storage, .. } => storage == target,
                            _ => false,
                        };
                }
                Inst::Copy { to, from, .. }
                | Inst::Move { to, from, .. }
                | Inst::SeqPush {
                    carrier: to, from, ..
                }
                | Inst::SeqPop {
                    carrier: to,
                    to: from,
                } => found = to == target || from == target,
                Inst::Call { call } => {
                    let call = &body.calls[call.index()];
                    if matches!(call.callee, Callee::Closure(a) if a == target) {
                        found = true;
                    }
                    for arg in call.args.get(&body.pools.args).unwrap() {
                        if matches!(*arg, Arg::Address(a) if a == target) {
                            found = true;
                        }
                    }
                }
                _ => {}
            }
            if found {
                return true;
            }
        }
    }
    false
}

pub(super) fn repeat_fills(
    input: &c::Module,
    layouts: &[hirsel_core_layout::RecipeRow],
    body: &Body,
    constants: &[Option<u64>],
) -> Vec<Option<RepeatFill>> {
    if !body.blocks.iter().any(|b| {
        matches!(
            b.insts.get(&body.insts),
            Some([Inst::Address { .. }, Inst::Store { value, .. }, Inst::IntArith { .. }])
                if matches!(body.values[value.index()], Ty::Scalar(_))
        )
    }) {
        return Vec::new();
    }
    let mut predecessors = vec![0usize; body.blocks.len()];
    for term in &body.terminators {
        match term {
            Terminator::Jump(e) => predecessors[body.edges[e.index()].target.index()] += 1,
            Terminator::Branch { yes, no, .. } => {
                predecessors[body.edges[yes.index()].target.index()] += 1;
                predecessors[body.edges[no.index()].target.index()] += 1;
            }
            Terminator::Switch {
                arms, otherwise, ..
            } => {
                predecessors[body.edges[otherwise.index()].target.index()] += 1;
                for arm in arms.get(&body.pools.arms).unwrap() {
                    predecessors[body.edges[arm.edge.index()].target.index()] += 1;
                }
            }
            _ => {}
        }
    }
    body.blocks
        .iter()
        .enumerate()
        .map(|(block, b)| {
            let [
                Inst::Address { address, .. },
                Inst::Store {
                    address: store,
                    value: byte,
                },
                Inst::IntArith {
                    result: next,
                    flag: None,
                    op: ArithOp::Add,
                    mode: ArithMode::Wrapping,
                    left: index,
                    right: one,
                },
            ] = b.insts.get(&body.insts)?
            else {
                return None;
            };
            let Ty::Scalar(scalar) = body.values[byte.index()] else {
                return None;
            };
            let stride = scalar.size();
            let byte_const = constants[byte.index()];
            let byte = if scalar == Scalar::U8 {
                Some(*byte)
            } else {
                (byte_const == Some(0)).then_some(())?;
                None
            };
            if block == 0
                || predecessors[block] != 1
                || b.params.len != 0
                || address != store
                || constants[one.index()] != Some(1)
                || body.values[index.index()] != Ty::Scalar(Scalar::U64)
            {
                return None;
            }
            let a = &body.addresses[address.index()];
            if a.ty != PlaceTy::Value(Ty::Scalar(scalar)) {
                return None;
            }
            let [Step::Field(0), Step::Element(at) | Step::Index(at)] =
                a.steps.get(&body.pools.steps)?
            else {
                return None;
            };
            if at != index {
                return None;
            }
            let base_ty = match a.base {
                AddressBase::Slot(s) => body.slots[s.index()],
                AddressBase::Address(parent) => body.addresses[parent.index()].ty,
                AddressBase::Value(v) => match body.values[v.index()] {
                    Ty::Ptr(pt) => match input.pointees[pt.index()] {
                        c::Pointee::Place(p) => p,
                        _ => return None,
                    },
                    _ => return None,
                },
            };
            let PlaceTy::Declared(row) = base_ty else {
                return None;
            };
            let fields = input.types[row.index()].fields(None)?;
            let field = fields.first()?;
            let hirsel_core_layout::FieldTy::Array(elem, array_len) = &field.ty else {
                return None;
            };
            if elem.as_ref() != &hirsel_core_layout::FieldTy::Scalar(scalar) {
                return None;
            }
            let field_offset = match &layouts[row.index()].layout {
                hirsel_core_layout::Layout::Fixed(f) => f.offsets[0][0],
                _ => return None,
            };
            let Terminator::Jump(back_edge) = body.terminators[block] else {
                return None;
            };
            let back = &body.edges[back_edge.index()];
            if back.args.get(&body.pools.values)? != [*next] {
                return None;
            }
            let header = back.target.index();
            if body.blocks[header].params.get(&body.pools.values)? != [*index] {
                return None;
            }
            let [
                Inst::Compare {
                    result: condition,
                    op: CompareOp::Lt,
                    left,
                    right: bound,
                },
            ] = body.blocks[header].insts.get(&body.insts)?
            else {
                return None;
            };
            if left != index {
                return None;
            }
            let bound_val = constants[bound.index()]?;
            if bound_val == 0 || bound_val > *array_len {
                return None;
            }
            let Terminator::Branch {
                condition: branch,
                yes,
                ..
            } = body.terminators[header]
            else {
                return None;
            };
            let yes = &body.edges[yes.index()];
            if branch != *condition || yes.target != BlockId(block as u32) || yes.args.len != 0 {
                return None;
            }
            if address_used_elsewhere(body, *address, block) {
                return None;
            }
            let mut starts_at_zero = false;
            if predecessors[header] == 2 {
                let mut zero_entries = 0usize;
                for (e_idx, edge) in body.edges.iter().enumerate() {
                    if edge.target.index() == header
                        && EdgeId(e_idx as u32) != back_edge
                        && let Some([init]) = edge.args.get(&body.pools.values)
                        && constants[init.index()] == Some(0)
                    {
                        zero_entries += 1;
                    }
                }
                starts_at_zero = zero_entries == 1;
            }
            Some(RepeatFill {
                index: *index,
                bound: *bound,
                bound_val,
                base: a.base,
                field_offset,
                address: *address,
                byte,
                byte_const,
                stride,
                starts_at_zero,
            })
        })
        .collect()
}

pub(super) struct Steps<'s, 'b> {
    b: &'s mut FunctionBuilder<'b>,
    consts: Vec<(Value, u64)>,
}

impl<'s, 'b> Steps<'s, 'b> {
    pub(super) fn new(b: &'s mut FunctionBuilder<'b>) -> Self {
        Self {
            b,
            consts: Vec::new(),
        }
    }

    fn const_of(&self, v: Value) -> Option<u64> {
        self.consts
            .iter()
            .rev()
            .find_map(|&(val, k)| (val == v).then_some(k))
    }
}

impl Arith for Steps<'_, '_> {
    type V = Value;
    fn konst(&mut self, k: u64) -> Value {
        let v = self.b.ins().iconst(types::I64, k as i64);
        self.consts.push((v, k));
        v
    }
    fn mul_sat(&mut self, a: &Value, b: &Value) -> Value {
        if let (Some(ca), Some(cb)) = (self.const_of(*a), self.const_of(*b)) {
            return self.konst(ca.saturating_mul(cb));
        }
        let const_pair = match (self.const_of(*a), self.const_of(*b)) {
            (_, Some(k)) => Some((*a, k)),
            (Some(k), _) => Some((*b, k)),
            (None, None) => None,
        };
        if let Some((x, k)) = const_pair {
            if k == 0 {
                return self.konst(0);
            }
            if k == 1 {
                return x;
            }
            let product = if k.is_power_of_two() {
                self.b.ins().ishl_imm_u(x, i64::from(k.trailing_zeros()))
            } else {
                self.b.ins().imul_imm(x, k as i64)
            };
            let limit = self.konst(u64::MAX / k);
            let over = self.b.ins().icmp(IntCC::UnsignedGreaterThan, x, limit);
            let max = self.konst(u64::MAX);
            return self.b.ins().select(over, max, product);
        }
        let product = self.b.ins().imul(*a, *b);
        let high = self.b.ins().umulhi(*a, *b);
        let over = self.b.ins().icmp_imm_u(IntCC::NotEqual, high, 0);
        let max = self.konst(u64::MAX);
        self.b.ins().select(over, max, product)
    }
    fn add_sat(&mut self, a: &Value, b: &Value) -> Value {
        if let (Some(ca), Some(cb)) = (self.const_of(*a), self.const_of(*b)) {
            return self.konst(ca.saturating_add(cb));
        }
        let sum = self.b.ins().iadd(*a, *b);
        let over = self.b.ins().icmp(IntCC::UnsignedLessThan, sum, *a);
        let max = self.konst(u64::MAX);
        self.b.ins().select(over, max, sum)
    }
    fn sub(&mut self, a: &Value, b: &Value) -> Value {
        self.b.ins().isub(*a, *b)
    }
    fn and(&mut self, a: &Value, b: &Value) -> Value {
        self.b.ins().band(*a, *b)
    }
    fn shl(&mut self, a: &Value, b: &Value) -> Value {
        self.b.ins().ishl(*a, *b)
    }
    fn leading_zeros(&mut self, a: &Value) -> Value {
        self.b.ins().clz(*a)
    }
    fn pick_gt(&mut self, a: &Value, b: &Value, yes: &Value, no: &Value) -> Value {
        let gt = self.b.ins().icmp(IntCC::UnsignedGreaterThan, *a, *b);
        self.b.ins().select(gt, *yes, *no)
    }
}

impl Function<'_, '_, '_> {
    fn inline_fill_const(
        &mut self,
        to: Value,
        byte: Option<Value>,
        byte_const: Option<u64>,
        bytes: u64,
    ) {
        let flags = Self::program_mem_flags();
        let word = match (byte_const, byte) {
            (Some(k), _) => {
                let b = (k as u8) as u64;
                self.b
                    .ins()
                    .iconst(types::I64, b.wrapping_mul(0x0101_0101_0101_0101) as i64)
            }
            (None, None) => self.b.ins().iconst(types::I64, 0),
            (None, Some(v)) => {
                let v64 = self.resize(v, types::I64, false);
                let splat = self.b.ins().iconst(types::I64, 0x0101_0101_0101_0101i64);
                self.b.ins().imul(v64, splat)
            }
        };
        let mut at = 0i32;
        let mut left = bytes;
        while left >= 8 {
            self.b.ins().store(flags, word, to, at);
            at += 8;
            left -= 8;
        }
        if left >= 4 {
            let v = self.b.ins().ireduce(types::I32, word);
            self.b.ins().store(flags, v, to, at);
            at += 4;
            left -= 4;
        }
        if left >= 2 {
            let v = self.b.ins().ireduce(types::I16, word);
            self.b.ins().store(flags, v, to, at);
            at += 2;
            left -= 2;
        }
        if left >= 1 {
            let v = self.b.ins().ireduce(types::I8, word);
            self.b.ins().store(flags, v, to, at);
        }
    }

    pub(super) fn bulk_repeat_fill(&mut self, fill: RepeatFill) -> Result<Value> {
        let index = self.get(fill.index);
        let bound = self.get(fill.bound);
        let base_addr = match fill.base {
            AddressBase::Slot(s) => match self.slots[s.index()] {
                super::place::SlotHome::Stack(slot) => {
                    self.b.ins().stack_addr(types::I64, slot, 0).into()
                }
                super::place::SlotHome::Address(value) => value.into(),
                super::place::SlotHome::ScalarVar(_, _)
                | super::place::SlotHome::CarrierVars(_)
                | super::place::SlotHome::ResultVars(_) => {
                    unreachable!("array repeat slot is not promoted")
                }
            },
            AddressBase::Address(a) => self.addr_parts(a),
            AddressBase::Value(v) => {
                let p = self.get(v);
                if self.null_guard.base(fill.address) {
                    self.null_check(p);
                }
                p.into()
            }
        };
        let base_addr = self.offset_address(base_addr, fill.field_offset);
        let base = self.materialize(base_addr);
        let total = fill.bound_val.saturating_mul(fill.stride);
        if fill.starts_at_zero && total <= INLINE_FILL_MAX_BYTES {
            let byte = fill.byte.map(|v| self.get(v));
            self.inline_fill_const(base, byte, fill.byte_const, total);
        } else {
            let offset = self.b.ins().imul_imm(index, fill.stride as i64);
            let to = self.b.ins().iadd(base, offset);
            let remaining = self.b.ins().isub(bound, index);
            let bytes = self.b.ins().imul_imm(remaining, fill.stride as i64);
            let byte = if let Some(value) = fill.byte {
                let byte = self.get(value);
                self.resize(byte, types::I32, false)
            } else {
                self.b.ins().iconst(types::I32, 0)
            };
            self.c_call(
                native_import::memset,
                &[RAW_PTR, Ty::Scalar(Scalar::U32), Ty::Scalar(Scalar::U64)],
                &[RAW_PTR],
                &[to, byte, bytes],
            )?;
        }
        let last = self.b.ins().iadd_imm_s(bound, -1);
        self.set(fill.index, last);
        Ok(index)
    }

    pub(super) fn bulk_fill(&mut self, fill: c::fills::Fill) -> Result<Value> {
        let index = self.get(fill.index);
        let bound = self.get(fill.bound);
        use c::fills::FillAccess;
        let base = match fill.access {
            FillAccess::Byte { base, .. } => self.get(base),
            FillAccess::Carrier { address } => {
                let carrier = self.address(address, None)?;
                self.b.ins().load(
                    types::I64,
                    Self::program_mem_flags(),
                    carrier.base,
                    carrier.offset,
                )
            }
        };
        let offset = self.b.ins().imul_imm(index, fill.stride as i64);
        let to = self.b.ins().iadd(base, offset);
        let remaining = self.b.ins().isub(bound, index);
        let bytes = self.b.ins().imul_imm(remaining, fill.stride as i64);
        let byte = if let Some(value) = fill.byte {
            let byte = self.get(value);
            self.resize(byte, types::I32, false)
        } else {
            self.b.ins().iconst(types::I32, 0)
        };
        self.c_call(
            native_import::memset,
            &[RAW_PTR, Ty::Scalar(Scalar::U32), Ty::Scalar(Scalar::U64)],
            &[RAW_PTR],
            &[to, byte, bytes],
        )?;
        // This block is entered only for index < bound. Preserve its
        // evaluated address snapshot and scalar definitions as the last
        // iteration; its existing backedge then carries bound to the test.
        let last = self.b.ins().iadd_imm_s(bound, -1);
        self.set(fill.index, last);
        Ok(index)
    }

    pub fn storage_bytes(&mut self, form: &hirsel_core_layout::FieldTy, capacity: Value) -> Value {
        StorageBytes::of(
            hirsel_core_layout::PhysicalLayout::Native64,
            &self.input.types,
            self.layouts,
            form,
        )
        .expect("wf: a capacity sizes only a carrier's storage")
        .lower(&mut Steps::new(&mut self.b), &capacity)
    }

    pub fn alloc_bytes(&mut self, kind: &AllocKind, size: AllocSize) -> Value {
        match (size, kind) {
            (AllocSize::Bytes(v), _) => self.get(v),
            (AllocSize::Capacity(v), AllocKind::Own { edge }) => {
                let capacity = self.get(v);
                self.storage_bytes(edge, capacity)
            }
            (AllocSize::Capacity(_), _) => unreachable!("wf: a capacity sizes an owned carrier"),
        }
    }

    /// Zero bytes `from..bytes` of the block at `at`, unless it is null: an
    /// `alloc` or `grow` block reads as zero wherever nothing was moved into
    /// it, so an unwritten holder word is null and an unwritten carrier empty.
    pub fn zero_block(
        &mut self,
        at: Value,
        from: Option<Value>,
        bytes: Value,
        sparse: bool,
    ) -> Result<()> {
        let fill = self.b.create_block();
        let done = self.b.create_block();
        self.b.ins().brif(at, fill, &[], done, &[]);
        self.b.switch_to_block(fill);
        let (to, bytes) = match from {
            Some(from) => (self.b.ins().iadd(at, from), self.b.ins().isub(bytes, from)),
            None => (at, bytes),
        };
        if sparse && !self.calls.component {
            let pages = self.b.create_block();
            let short = self.b.create_block();
            let large = self.b.ins().icmp_imm(
                IntCC::UnsignedGreaterThanOrEqual,
                bytes,
                memory_layout::SPARSE_ZERO_MIN_BYTES as i64,
            );
            self.b.ins().brif(large, pages, &[], short, &[]);
            self.b.switch_to_block(pages);
            self.c_call(
                native_import::hirsel_core_zero_bytes,
                &[
                    Ty::Ptr(hirsel_core_layout::PtRef(0)),
                    Ty::Ptr(hirsel_core_layout::PtRef(0)),
                    Ty::Scalar(Scalar::U64),
                ],
                &[],
                &[at, to, bytes],
            )?;
            self.b.ins().jump(done, &[]);
            self.b.switch_to_block(short);
        }
        self.zero(to, bytes)?;
        self.b.ins().jump(done, &[]);
        self.b.switch_to_block(done);
        Ok(())
    }

    pub fn zero_slot(&mut self, slot: SlotId) -> Result<()> {
        let PlaceTy::Declared(t) = self.body.slots[slot.index()] else {
            return Ok(());
        };
        let row = hirsel_core_layout::FieldTy::Inline(hirsel_core_layout::TypeRef(t.0));
        if !zeroed_slot(&self.input.types, &row) {
            return Ok(());
        }
        let (size, _) = super::place::storage(self.input, self.layouts, PlaceTy::Declared(t))?;
        let at = match self.slots[slot.index()] {
            super::place::SlotHome::Stack(s) => self.b.ins().stack_addr(types::I64, s, 0),
            super::place::SlotHome::Address(v) => v,
            super::place::SlotHome::CarrierVars(vars) => {
                let zero = self.b.ins().iconst(types::I64, 0);
                for var in vars {
                    self.b.def_var(var, zero);
                }
                return Ok(());
            }
            super::place::SlotHome::ScalarVar(_, _) | super::place::SlotHome::ResultVars(_) => {
                return Ok(());
            }
        };
        if size <= INLINE_FILL_MAX_BYTES {
            self.inline_fill_const(at, None, Some(0), size);
            return Ok(());
        }
        let bytes = self.b.ins().iconst(types::I64, size as i64);
        self.zero(at, bytes)
    }

    fn zero(&mut self, at: Value, bytes: Value) -> Result<()> {
        let byte = self.b.ins().iconst(types::I32, 0);
        self.c_call(
            native_import::memset,
            &[RAW_PTR, Ty::Scalar(Scalar::U32), Ty::Scalar(Scalar::U64)],
            &[RAW_PTR],
            &[at, byte, bytes],
        )?;
        Ok(())
    }
}
