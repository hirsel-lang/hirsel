//! The closed sequence instructions and `exchange`. A sequence
//! carrier's header holds data, length and capacity at bytes 0, 8 and 16; a columns
//! carrier's scatters and gathers a row across its columns; a map carrier's holds
//! its entries, `slots` and capacity there, and its elements are entries, of which
//! only the Live ones (`meta` not 0) hold a key and value.
use super::*;
use hirsel_core_layout::{Body as RowBody, FieldTy, Layout, field_size, map_entry};

enum CarrierShape {
    Seq {
        stride: u64,
        meta: Option<u64>,
    },
    Columns {
        row_size: u64,
        parts: Vec<(u64, u64)>,
    },
}

impl FunctionEmitter<'_> {
    pub(super) fn closed(&mut self, inst: &Inst) {
        let i64 = Type::I64;
        match *inst {
            Inst::SeqPush { carrier, from } => {
                let shape = self.carrier_shape(carrier);
                let (at, from) = (self.address(carrier), self.address(from));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                match shape {
                    CarrierShape::Seq { stride, .. } => {
                        let slot = self.element_at(&at, &len, stride);
                        self.copy_bytes(&slot, &from, stride);
                    }
                    CarrierShape::Columns { parts, .. } => {
                        let data = self.load(&Type::Ptr, &at, 8);
                        let cap_at = self.offset(&at, 16);
                        let cap = self.load(&i64, &cap_at, 8);
                        let bases = self.column_bases(&data, &cap, &parts);
                        self.scatter_columns(&bases, &parts, &from, &len);
                    }
                }
                let len = self.bin(Binary::Add, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
            }
            Inst::SeqPop { carrier, to } => {
                let shape = self.carrier_shape(carrier);
                let (at, to) = (self.address(carrier), self.address(to));
                let len_at = self.offset(&at, 8);
                let len = self.load(&i64, &len_at, 8);
                let len = self.bin(Binary::Sub, &i64, &len, &int(1));
                self.store(&i64, &len, &len_at, 8);
                match shape {
                    CarrierShape::Seq { stride, .. } => {
                        let slot = self.element_at(&at, &len, stride);
                        self.copy_bytes(&to, &slot, stride);
                    }
                    CarrierShape::Columns { parts, .. } => {
                        let data = self.load(&Type::Ptr, &at, 8);
                        let cap_at = self.offset(&at, 16);
                        let cap = self.load(&i64, &cap_at, 8);
                        let bases = self.column_bases(&data, &cap, &parts);
                        self.gather_columns(&bases, &parts, &to, &len);
                    }
                }
            }
            Inst::SeqTruncate {
                carrier,
                to,
                ty,
                fail,
            } => {
                let shape = self.carrier_shape(carrier);
                let at = self.address(carrier);
                let to = self.numeric(to);
                let len_at = self.offset(&at, 8);
                let old = self.load(&i64, &len_at, 8);
                self.store(&i64, &to, &len_at, 8);
                if self.recipes[ty.index()].drop.is_some() {
                    self.cut(&at, &to, &old, &shape, ty, fail);
                }
            }
            Inst::Exchange { a, b } => {
                let size = place_size(self.module, self.recipes, self.body.addresses[a.index()].ty);
                let (a, b) = (self.address(a), self.address(b));
                let tmp = self.temp(Type::bytes(size));
                self.intrinsic_void("llvm.lifetime.start.p0", &[ptr(tmp.clone())]);
                self.copy_bytes(&tmp, &a, size);
                self.copy_bytes(&a, &b, size);
                self.copy_bytes(&b, &tmp, size);
                self.intrinsic_void("llvm.lifetime.end.p0", &[ptr(tmp)]);
            }
            _ => unreachable!("not a closed instruction"),
        }
    }

    // The slot owns the completed child until the final store to len. Copy
    // disjoint physical prefixes for successive logical offers, distributing
    // layout padding over the row. At x == logical this is exactly stride.
    pub(super) fn transfer_spans(
        &mut self,
        row: AddressId,
        base: ValueId,
        span: hirsel_core_ir::paired_work::TransferSpan,
        fail: Option<BlockId>,
    ) {
        let place = self.body.addresses[span.to.index()].ty;
        let (stride, logical) =
            span.widths(self.module, self.recipes, place, self.place_layout(place).0);
        let at = self.address(span.to);
        let from = self.address(span.from);
        let row = self.address(row);
        let base = self.numeric(base);
        let t = Type::I64;
        let (dst, publish) = if span.push {
            let len_at = self.offset(&at, 8);
            let len = self.load(&t, &len_at, 8);
            (self.element_at(&at, &len, stride), Some((len, len_at)))
        } else {
            (at, None)
        };
        if logical == 0
            || span.push
                && hirsel_core_ids::work_steps::table::COPY
                    .quantum()
                    .is_multiple_of(logical)
        {
            self.copy_bytes(&dst, &from, stride);
        } else {
            let progress = self.temp(t.clone());
            self.store(&t, &int(0), &progress, 8);
            let n = self.counter();
            let head = Label::new("transfer", n);
            let settle = Label::new("transfer_settle", n);
            let done = Label::new("transfer_done", n);
            self.br(head);
            self.block(head);
            let prev = self.load(&t, &progress, 8);
            let end = self.load(&t, &row, 8);
            let offered = self.bin(Binary::Sub, &t, &end, &base);
            let more = self.cmp(Predicate::Ult, &t, &offered, &int(logical));
            let x = self.select(&t, &more, &offered, &int(logical));
            let extra = int(stride % logical);
            let low = self.cmp(Predicate::Ult, &t, &x, &extra);
            let rem = self.select(&t, &low, &x, &extra);
            let scaled = self.bin(Binary::Mul, &t, &x, &int(stride / logical));
            let through = self.bin(Binary::Add, &t, &scaled, &rem);
            let size = self.bin(Binary::Sub, &t, &through, &prev);
            let dest = self.offset_by(&dst, &prev);
            let src = self.offset_by(&from, &prev);
            self.intrinsic_void(
                "llvm.memcpy.p0.p0.i64",
                &super::abi::memcpy(&dest, &src, size),
            );
            self.cond(&more, settle, done);
            self.block(settle);
            self.store(&t, &through, &progress, 8);
            let status = self.runtime_bool(
                hirsel_core_work_progress,
                &[ptr(CONTEXT), ptr(row), word(end), word(int(0))],
                &CallAttrs::default(),
            );
            let failed = self.cmp(Predicate::Ne, &Type::I8, &status, &int(0));
            self.branch_failure(&failed, fail, None);
            self.br(head);
            self.block(done);
        }
        if let Some((len, len_at)) = publish {
            let next = self.bin(Binary::Add, &t, &len, &int(1));
            self.store(&t, &next, &len_at, 8);
        }
    }

    fn carrier_shape(&self, carrier: AddressId) -> CarrierShape {
        let place = self.body.addresses[carrier.index()].ty;
        match hirsel_core_ir::closed_edge(&self.module.types, place) {
            Some(FieldTy::Seq(item)) => CarrierShape::Seq {
                stride: field_size(&self.module.types, self.recipes, item).0,
                meta: None,
            },
            Some(FieldTy::Columns(row)) => {
                let row_size = field_size(&self.module.types, self.recipes, row).0;
                let parts = if let FieldTy::Inline(t) = row.as_ref()
                    && let RowBody::Record(fields) = &self.module.types[t.index()].body
                    && !fields.is_empty()
                {
                    let Layout::Fixed(fixed) = &self.recipes[t.index()].layout else {
                        unreachable!("columns record row has fixed layout");
                    };
                    fields
                        .iter()
                        .enumerate()
                        .map(|(k, f)| {
                            (
                                fixed.offsets[0][k],
                                field_size(&self.module.types, self.recipes, &f.ty).0,
                            )
                        })
                        .collect()
                } else {
                    vec![(0, row_size)]
                };
                CarrierShape::Columns { row_size, parts }
            }
            Some(FieldTy::Map(k, v)) => {
                let e = map_entry(&self.module.types, self.recipes, k, v);
                CarrierShape::Seq {
                    stride: e.stride,
                    meta: Some(e.meta),
                }
            }
            _ => unreachable!("wf: a closed instruction names a sequence, columns or map carrier"),
        }
    }

    fn column_bases(&mut self, data: &Value, cap: &Value, parts: &[(u64, u64)]) -> Vec<Value> {
        let mut bases = Vec::with_capacity(parts.len());
        let mut base = data.clone();
        for (k, &(_, stride)) in parts.iter().enumerate() {
            bases.push(base.clone());
            if k + 1 < parts.len() && stride > 0 {
                let bytes = self.bin(Binary::Mul, &Type::I64, cap, &int(stride));
                let up = self.bin(Binary::Add, &Type::I64, &bytes, &int(7));
                let rounded = self.bin(Binary::And, &Type::I64, &up, &int(!7u64 as i64));
                base = self.offset_by(&base, &rounded);
            }
        }
        bases
    }

    fn scatter_columns(
        &mut self,
        bases: &[Value],
        parts: &[(u64, u64)],
        from: &Value,
        index: &Value,
    ) {
        for (base, &(field_off, stride)) in bases.iter().zip(parts) {
            if stride == 0 {
                continue;
            }
            let off = self.bin(Binary::Mul, &Type::I64, index, &int(stride));
            let dst = self.offset_by(base, &off);
            let src = if field_off == 0 {
                from.clone()
            } else {
                self.offset(from, field_off)
            };
            self.copy_bytes(&dst, &src, stride);
        }
    }

    fn gather_columns(&mut self, bases: &[Value], parts: &[(u64, u64)], to: &Value, index: &Value) {
        for (base, &(field_off, stride)) in bases.iter().zip(parts) {
            if stride == 0 {
                continue;
            }
            let off = self.bin(Binary::Mul, &Type::I64, index, &int(stride));
            let src = self.offset_by(base, &off);
            let dst = if field_off == 0 {
                to.clone()
            } else {
                self.offset(to, field_off)
            };
            self.copy_bytes(&dst, &src, stride);
        }
    }

    fn element_at(&mut self, at: &Value, index: &Value, stride: u64) -> Value {
        let data = self.load(&Type::Ptr, at, 8);
        let off = self.bin(Binary::Mul, &Type::I64, index, &int(stride));
        self.offset_by(&data, &off)
    }

    fn copy_bytes(&mut self, to: &Value, from: &Value, bytes: u64) {
        self.intrinsic_void(
            "llvm.memcpy.p0.p0.i64",
            &[
                ptr(to.clone()),
                ptr(from.clone()),
                word(int(bytes)),
                arg(Type::I1, FALSE),
            ],
        );
    }

    /// Drop the cut elements `[to, old)` of row type `t` in ascending order,
    /// skipping a map's Vacant entries (`meta` 0) and gathering each columns row
    /// into a stack temporary. A failed drop still cleans the rest, then the
    /// merged status takes `fail` (FAIL-12).
    fn cut(
        &mut self,
        at: &Value,
        to: &Value,
        old: &Value,
        shape: &CarrierShape,
        t: TypeId,
        fail: Option<BlockId>,
    ) {
        let (i64, i8) = (Type::I64, Type::I8);
        let data = self.load(&Type::Ptr, at, 8);
        let col_state = match shape {
            CarrierShape::Columns { row_size, parts } => {
                let cap_at = self.offset(at, 16);
                let cap = self.load(&i64, &cap_at, 8);
                let bases = self.column_bases(&data, &cap, parts);
                let tmp = self.temp(Type::bytes((*row_size).max(1)));
                Some((bases, tmp))
            }
            CarrierShape::Seq { .. } => None,
        };
        let index = self.temp(Type::I64);
        self.store(&i64, to, &index, 0);
        let failed = self.temp(Type::I8);
        self.store(&i8, &int(0), &failed, 0);
        let label = self.counter();
        let (head, body, live, step, done) = (
            Label::new("cut_head", label),
            Label::new("cut_body", label),
            Label::new("cut_live", label),
            Label::new("cut_step", label),
            Label::new("cut_done", label),
        );
        self.br(head);
        self.block(head);
        let i = self.load(&i64, &index, 0);
        let more = self.cmp(Predicate::Ult, &i64, &i, old);
        self.cond(&more, body, done);
        self.block(body);
        let element = match (shape, &col_state) {
            (CarrierShape::Seq { stride, meta }, None) => {
                let off = self.bin(Binary::Mul, &i64, &i, &int(*stride));
                let element = self.offset_by(&data, &off);
                match *meta {
                    Some(meta) => {
                        let m = self.offset(&element, meta);
                        let m = self.load(&i64, &m, 8);
                        let held = self.cmp(Predicate::Ne, &i64, &m, &int(0));
                        self.cond(&held, live, step);
                    }
                    None => self.br(live),
                }
                element
            }
            (CarrierShape::Columns { parts, .. }, Some((bases, tmp))) => {
                self.intrinsic_void("llvm.lifetime.start.p0", &[ptr(tmp.clone())]);
                self.gather_columns(bases, parts, tmp, &i);
                self.br(live);
                tmp.clone()
            }
            _ => unreachable!("col_state matches CarrierShape::Columns"),
        };
        self.block(live);
        let site = self.site_word();
        let status = self.call(
            &super::cleanup::drop_signature(),
            &Value::global(format!("core_drop_{}", t.0)),
            &[element, site],
            &CallAttrs::default(),
        );
        if let Some((_, tmp)) = &col_state {
            self.intrinsic_void("llvm.lifetime.end.p0", &[ptr(tmp.clone())]);
        }
        let before = self.load(&i8, &failed, 0);
        let after = self.bin(Binary::Or, &i8, &before, &status);
        self.store(&i8, &after, &failed, 0);
        self.br(step);
        self.block(step);
        let next = self.bin(Binary::Add, &i64, &i, &int(1));
        self.store(&i64, &next, &index, 0);
        self.br(head);
        self.block(done);
        if !self.failures.drop_is_mechanical(t) {
            let status = self.load(&i8, &failed, 0);
            let status = self.cmp(Predicate::Ne, &i8, &status, &int(0));
            self.branch_failure(&status, fail, None);
        }
    }
}
