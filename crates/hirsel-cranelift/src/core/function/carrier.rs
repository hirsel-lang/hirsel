use super::*;

impl Function<'_, '_, '_> {
    fn carrier_source(&mut self, from: c::AddressId) -> std::result::Result<[Value; 3], Value> {
        if let Some(super::slots::PromotedAddress::CarrierSlot(slot)) =
            self.promoted_addresses[from.index()]
        {
            let super::place::SlotHome::CarrierVars(vars) = self.slots[slot.index()] else {
                unreachable!("promoted carrier slot");
            };
            return Ok([
                self.b.use_var(vars[0]),
                self.b.use_var(vars[1]),
                self.b.use_var(vars[2]),
            ]);
        }
        Err(self.addr(from))
    }

    pub(super) fn write_carrier(&mut self, to: c::AddressId, kind: c::CarrierKind) {
        let flags = Self::program_mem_flags();
        let promoted_to = match self.promoted_addresses[to.index()] {
            Some(super::slots::PromotedAddress::CarrierSlot(slot)) => {
                let super::place::SlotHome::CarrierVars(vars) = self.slots[slot.index()] else {
                    unreachable!("promoted carrier slot");
                };
                Some(vars)
            }
            _ => None,
        };
        let dst = if promoted_to.is_some() {
            None
        } else {
            Some(self.addr(to))
        };
        let zero = self.b.ins().iconst(types::I64, 0);
        let (data, len, cap) = match kind {
            c::CarrierKind::Empty => {
                let zst =
                    match c::carrier_edge(&self.input.types, self.body.addresses[to.index()].ty) {
                        Some(hirsel_core_layout::FieldTy::Seq(e)) => {
                            hirsel_core_layout::field_size(&self.input.types, self.layouts, e).0
                                == 0
                        }
                        _ => false,
                    };
                let cap = if zst {
                    self.b.ins().iconst(types::I64, -1)
                } else {
                    zero
                };
                (zero, zero, cap)
            }
            c::CarrierKind::MapStrongEmpty => {
                let one = self.b.ins().iconst(types::I64, 1);
                (one, zero, zero)
            }
            c::CarrierKind::Block {
                block,
                len,
                capacity,
            } => (self.get(block), self.get(len), self.get(capacity)),
            c::CarrierKind::Slice { from, lo, hi } => {
                let lo = self.get(lo);
                let hi = self.get(hi);
                let stride =
                    match c::carrier_edge(&self.input.types, self.body.addresses[to.index()].ty) {
                        Some(hirsel_core_layout::FieldTy::Seq(e)) => {
                            hirsel_core_layout::field_size(&self.input.types, self.layouts, e).0
                        }
                        _ => 0,
                    };
                let len = self.b.ins().isub(hi, lo);
                let off = self.b.ins().imul_imm(lo, stride as i64);
                let data = match self.carrier_source(from) {
                    Ok([src_data, _, _]) => {
                        let is_null = self.b.ins().icmp_imm(IntCC::Equal, src_data, 0);
                        let shifted = self.b.ins().iadd(src_data, off);
                        self.b.ins().select(is_null, zero, shifted)
                    }
                    Err(fp) => {
                        if c::carrier_edge(&self.input.types, self.body.addresses[from.index()].ty)
                            .is_some()
                        {
                            let src_data = self.b.ins().load(types::I64, flags, fp, 0);
                            let is_null = self.b.ins().icmp_imm(IntCC::Equal, src_data, 0);
                            let shifted = self.b.ins().iadd(src_data, off);
                            self.b.ins().select(is_null, zero, shifted)
                        } else {
                            self.b.ins().iadd(fp, off)
                        }
                    }
                };
                (data, len, len)
            }
            c::CarrierKind::Column { from, field } => {
                let (src_data, src_len, src_cap) = match self.carrier_source(from) {
                    Ok([d, l, c]) => (d, l, c),
                    Err(fp) => (
                        self.b.ins().load(types::I64, flags, fp, 0),
                        self.b.ins().load(types::I64, flags, fp, 8),
                        self.b.ins().load(types::I64, flags, fp, 16),
                    ),
                };
                let mut off = zero;
                if let Some(hirsel_core_layout::FieldTy::Columns(row)) =
                    c::carrier_edge(&self.input.types, self.body.addresses[from.index()].ty)
                {
                    let strides =
                        hirsel_core_layout::column_strides(&self.input.types, self.layouts, row);
                    for (_, stride) in strides.into_iter().take(field as usize) {
                        let bytes = self.b.ins().imul_imm(src_cap, stride as i64);
                        let rounded = self.b.ins().iadd_imm(bytes, 7);
                        let rounded = self.b.ins().band_imm(rounded, !7i64);
                        off = self.b.ins().iadd(off, rounded);
                    }
                }
                let is_null = self.b.ins().icmp_imm(IntCC::Equal, src_data, 0);
                let shifted = self.b.ins().iadd(src_data, off);
                let data = self.b.ins().select(is_null, zero, shifted);
                (data, src_len, src_len)
            }
            c::CarrierKind::StaticLocator { data, at } => {
                let (bytes, width) = self.input.statics[data.index()]
                    .compact_window()
                    .expect("checked frozen locator");
                let symbol = self
                    .object
                    .declare_data_in_func(self.statics[data.index()], self.b.func);
                let base = self.b.ins().symbol_value(types::I64, symbol);
                let window = self.b.ins().iadd_imm(base, 16);
                let len = self.b.ins().iconst(types::I64, bytes.len() as i64);
                let at = self.b.ins().iconst(types::I64, at as i64);
                let w = self.b.ins().iconst(types::I64, width.bytes() as i64);
                self.b.ins().store(flags, w, dst.unwrap(), 24);
                (window, len, at)
            }
            c::CarrierKind::Static { data, len } => {
                let global = self
                    .object
                    .declare_data_in_func(self.statics[data.index()], self.b.func);
                let ptr = self.b.ins().symbol_value(types::I64, global);
                let len = self.b.ins().iconst(types::I64, len as i64);
                (ptr, len, zero)
            }
            c::CarrierKind::StaticComputed { data } => {
                let global = self
                    .object
                    .declare_data_in_func(self.statics[data.index()], self.b.func);
                let base = self.b.ins().symbol_value(types::I64, global);
                let len = self.b.ins().load(types::I64, flags, base, 0);
                let empty = self.b.ins().icmp_imm(IntCC::Equal, len, 0);
                let payload = self.b.ins().iadd_imm(base, 8);
                let data = self.b.ins().select(empty, zero, payload);
                (data, len, zero)
            }
            c::CarrierKind::DescriptorIdentity { descriptor } => {
                let d = self.get(descriptor);
                let len = self.b.ins().load(types::I64, flags, d, 8);
                let empty = self.b.ins().icmp_imm(IntCC::Equal, len, 0);
                let payload = self.b.ins().iadd_imm(d, 24);
                let data = self.b.ins().select(empty, zero, payload);
                (data, len, zero)
            }
            c::CarrierKind::DescriptorRevision { descriptor } => {
                let d = self.get(descriptor);
                let rel = self.b.ins().load(types::I64, flags, d, 16);
                let rev = self.b.ins().iadd(d, rel);
                let len = self.b.ins().load(types::I64, flags, rev, 0);
                let empty = self.b.ins().icmp_imm(IntCC::Equal, len, 0);
                let payload = self.b.ins().iadd_imm(rev, 8);
                let data = self.b.ins().select(empty, zero, payload);
                (data, len, zero)
            }
            c::CarrierKind::Frame {
                storage,
                len,
                capacity,
            } => (self.addr(storage), self.get(len), self.get(capacity)),
            c::CarrierKind::MapGroups { from } => {
                let (src_data, src_cap) = match self.carrier_source(from) {
                    Ok([d, _, c]) => (d, c),
                    Err(fp) => (
                        self.b.ins().load(types::I64, flags, fp, 0),
                        self.b.ins().load(types::I64, flags, fp, 16),
                    ),
                };
                let map_ft =
                    c::carrier_edge(&self.input.types, self.body.addresses[from.index()].ty)
                        .expect("wf: map_groups source is map");
                let regions = hirsel_core_layout::storage::regions(
                    hirsel_core_layout::PhysicalLayout::Native64,
                    &self.input.types,
                    self.layouts,
                    map_ft,
                )
                .expect("map regions");
                let off =
                    regions[2].lower_offset(&mut super::storage::Steps::new(&mut self.b), &src_cap);
                let bytes =
                    regions[2].lower_count(&mut super::storage::Steps::new(&mut self.b), &src_cap);
                let cap_zero = self.b.ins().icmp_imm(IntCC::Equal, src_cap, 0);
                let data_zero = self.b.ins().icmp_imm(IntCC::Equal, src_data, 0);
                let empty = self.b.ins().bor(cap_zero, data_zero);
                let shifted = self.b.ins().iadd(src_data, off);
                let data = self.b.ins().select(empty, zero, shifted);
                let len = self.b.ins().select(empty, zero, bytes);
                (data, len, len)
            }
            c::CarrierKind::LocatorWindow { from } => {
                let (base, len) = match self.carrier_source(from) {
                    Ok([d, l, _]) => (d, l),
                    Err(fp) => (
                        self.b.ins().load(types::I64, flags, fp, 0),
                        self.b.ins().load(types::I64, flags, fp, 8),
                    ),
                };
                (base, len, len)
            }
            c::CarrierKind::FrozenView { from } => {
                let (src_data, meta, src_cap) = match self.carrier_source(from) {
                    Ok([d, m, c]) => (d, m, c),
                    Err(fp) => (
                        self.b.ins().load(types::I64, flags, fp, 0),
                        self.b.ins().load(types::I64, flags, fp, 8),
                        self.b.ins().load(types::I64, flags, fp, 16),
                    ),
                };
                let tag = self.b.ins().band_imm(meta, 1);
                let is_static = self.b.ins().icmp_imm(IntCC::NotEqual, tag, 0);
                let heap_len = self.b.ins().ushr_imm(meta, 1);
                let len = self.b.ins().select(is_static, src_cap, heap_len);
                let empty = self.b.ins().icmp_imm(IntCC::Equal, len, 0);
                let data = self.b.ins().select(empty, zero, src_data);
                (data, len, self.b.ins().select(empty, zero, src_cap))
            }
        };
        if let Some(vars) = promoted_to {
            self.b.def_var(vars[0], data);
            self.b.def_var(vars[1], len);
            self.b.def_var(vars[2], cap);
        } else {
            let dst = dst.unwrap();
            self.b.ins().store(flags, data, dst, 0);
            self.b.ins().store(flags, len, dst, 8);
            self.b.ins().store(flags, cap, dst, 16);
        }
    }
}
