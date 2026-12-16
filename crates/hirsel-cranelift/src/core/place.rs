//! Place lowering reads the producer's layout recipe. It never derives a second
//! layout, infers ownership, or checks its producer's field/type decisions.
use super::function::{Address, Function};
use super::*;
use cranelift_codegen::ir::Value;
use hirsel_core_layout::{FieldTy, Fixed, Layout, Recipe, RecipeRow, Repr};

#[derive(Clone, Copy)]
pub(super) enum ResultCold {
    None,
    Stack(ir::StackSlot),
    Addr(Value),
}

#[derive(Clone, Copy)]
pub(super) struct ResultHome {
    pub ok: hirsel_core_ir::native_layout::OkResult,
    pub tag: cranelift_frontend::Variable,
    pub fields: [Option<cranelift_frontend::Variable>; 2],
    pub cold: ResultCold,
}

pub(super) enum SlotHome {
    Stack(ir::StackSlot),
    Address(Value),
    ScalarVar(cranelift_frontend::Variable, ir::Type),
    CarrierVars([cranelift_frontend::Variable; 3]),
    ResultVars(ResultHome),
}

pub(super) fn local_home(b: &mut FunctionBuilder<'_>, size: u64, align: u64) -> Result<SlotHome> {
    // Empty values can still be borrowed. Use an aligned, non-null
    // address without rounding the slot up into the physical frame.
    if size == 0 {
        return Ok(SlotHome::Address(b.ins().iconst(types::I64, align as i64)));
    }
    let bytes = u32::try_from(size)
        .map_err(|_| error("native stack slot exceeds Cranelift's u32 representation"))?;
    Ok(SlotHome::Stack(b.create_sized_stack_slot(
        ir::StackSlotData::new(
            ir::StackSlotKind::ExplicitSlot,
            bytes,
            align.trailing_zeros() as u8,
        ),
    )))
}

pub(super) fn is_carrier_slot(input: &c::Module, p: PlaceTy) -> bool {
    matches!(unwrap_at(input, place_at(input, p)), At::Carrier(_))
}

#[derive(Clone, Copy)]
enum At<'a> {
    Other,
    Declared(TypeId),
    Box(TypeId),
    Pointer(TypeId),
    Counted(TypeId),
    Node(TypeId),
    Env(TypeId),
    PtrVal(c::PtId),
    Array(&'a FieldTy, u64),
    Carrier(&'a FieldTy),
    Storage(&'a FieldTy),
    StorageRegion(&'a FieldTy, u32),
    MapEntry(&'a FieldTy, &'a FieldTy),
    Words,
}

fn fixed(layouts: &[RecipeRow], id: TypeId) -> Result<&Fixed> {
    match &layouts[id.index()].layout {
        Layout::Fixed(f) => Ok(f),
        Layout::Compact(_) => Err(unsupported(
            "compact value projection requires its extent recipe",
        )),
    }
}
/// A resource or region value is held as a pointer to its block (MEM-5, MEM-24).
fn by_block(input: &c::Module, id: TypeId) -> bool {
    matches!(input.types[id.index()].repr, Repr::Resource | Repr::Region)
}
fn held<'a>(input: &c::Module, id: TypeId) -> At<'a> {
    if by_block(input, id) {
        At::Pointer(id)
    } else {
        At::Declared(id)
    }
}
fn field_at<'a>(input: &'a c::Module, t: &'a FieldTy) -> At<'a> {
    match t.projection_type(&input.types) {
        FieldTy::Inline(t) => held(input, TypeId(t.0)),
        FieldTy::Box(t) => At::Box(TypeId(t.0)),
        FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t) => At::Counted(TypeId(t.0)),
        FieldTy::Ptr(pt) | FieldTy::BorrowMut(pt) => At::PtrVal(*pt),
        FieldTy::Array(e, n) => At::Array(e, *n),
        ft @ (FieldTy::Seq(_) | FieldTy::Columns(_) | FieldTy::Map(..)) => At::Carrier(ft),
        FieldTy::Locator(_)
        | FieldTy::Text
        | FieldTy::FixedSpan(_)
        | FieldTy::SeqSpan(_)
        | FieldTy::IndexedSpan(_) => At::Other,
        FieldTy::FrozenBytes => At::Words,
        _ => At::Other,
    }
}
fn unwrap_at<'a>(input: &'a c::Module, mut at: At<'a>) -> At<'a> {
    for _ in 0..=input.types.len() {
        let At::Declared(t) = at else { break };
        let r = &input.types[t.index()];
        if matches!(r.repr, Repr::Own | Repr::Scoped)
            && let hirsel_core_layout::Body::Record(fs) = &r.body
            && fs.len() == 1
        {
            at = field_at(input, &fs[0].ty);
            continue;
        }
        break;
    }
    at
}
fn place_at<'a>(input: &c::Module, p: PlaceTy) -> At<'a> {
    match p {
        PlaceTy::Declared(t) => held(input, t),
        PlaceTy::Value(Ty::Ptr(pt)) => At::PtrVal(pt),
        PlaceTy::Value(_) => At::Other,
    }
}
fn pointee_at<'a>(input: &c::Module, pt: c::PtId) -> At<'a> {
    match &input.pointees[pt.index()] {
        c::Pointee::Place(p) => place_at(input, *p),
        c::Pointee::Node(FieldTy::Inline(t)) => At::Declared(TypeId(t.0)),
        c::Pointee::Node(FieldTy::Box(t)) => held(input, TypeId(t.0)),
        c::Pointee::Node(FieldTy::Rc(t) | FieldTy::Arc(t) | FieldTy::Shared(t)) => {
            At::Node(TypeId(t.0))
        }
        c::Pointee::Env(t) => At::Env(*t),
        c::Pointee::Static(d) => match &input.statics[d.index()] {
            c::Static::Aggregate { ty, .. } => held(input, *ty),
            c::Static::Computed {
                ty: FieldTy::Inline(t),
                ..
            } => held(input, TypeId(t.0)),
            _ => At::Other,
        },
        _ => At::Other,
    }
}
pub(super) fn storage(input: &c::Module, layouts: &[RecipeRow], p: PlaceTy) -> Result<(u64, u64)> {
    Ok(match p {
        PlaceTy::Value(Ty::Vector(v)) => (v.size(), 16),
        PlaceTy::Value(t) => {
            let n = u64::from(ty(t).bytes());
            (n, n)
        }
        PlaceTy::Declared(t) if by_block(input, t) => (8, 8),
        PlaceTy::Declared(t) => {
            let f = fixed(layouts, t)?;
            (f.size, f.align)
        }
    })
}
impl<'c> Function<'_, '_, 'c> {
    fn base_at(&self, a: &AddressInfo) -> Result<At<'c>> {
        Ok(match a.base {
            AddressBase::Slot(s) => place_at(self.input, self.body.slots[s.index()]),
            AddressBase::Address(a) => self.address_at(a)?,
            AddressBase::Value(v) => match self.body.values[v.index()] {
                Ty::Ptr(pt) => match self.input.pointees[pt.index()] {
                    c::Pointee::Storage(_) => match a.ty {
                        PlaceTy::Declared(t) if a.steps.len == 0 => held(self.input, t),
                        _ => At::Other,
                    },
                    _ => pointee_at(self.input, pt),
                },
                _ => At::Other,
            },
        })
    }
    fn next_at(&self, at: At<'c>, step: Step, ty: PlaceTy) -> Result<At<'c>> {
        Ok(match step {
            Step::Byte(_) => place_at(self.input, ty),
            Step::Index(_) => match at {
                At::Array(e, _) => field_at(self.input, e),
                At::Storage(FieldTy::Seq(e)) => field_at(self.input, e),
                At::StorageRegion(FieldTy::Columns(row), region) => {
                    let cols = hirsel_core_layout::columns(&self.input.types, row);
                    field_at(self.input, cols[region as usize])
                }
                At::StorageRegion(FieldTy::Map(k, v), 0) => At::MapEntry(k, v),
                At::StorageRegion(FieldTy::Map(..), _) => At::Other,
                _ => place_at(self.input, ty),
            },
            Step::Seq(_) => At::Other,
            Step::Deref => match unwrap_at(self.input, at) {
                At::Pointer(t) => At::Declared(t),
                At::Box(t) => held(self.input, t),
                At::Counted(t) => held(self.input, t),
                At::Carrier(ft) => At::Storage(ft),
                At::PtrVal(pt) => pointee_at(self.input, pt),
                _ => At::Other,
            },
            Step::Element(_) => {
                let At::Array(e, _) = at else {
                    unreachable!("array place")
                };
                field_at(self.input, e)
            }
            Step::Field(f) => match at {
                At::Storage(ft @ (FieldTy::Columns(_) | FieldTy::Map(..))) => {
                    At::StorageRegion(ft, f)
                }
                At::MapEntry(k, v) => match f {
                    0 => At::Other,
                    1 => field_at(self.input, k),
                    2 => field_at(self.input, v),
                    _ => unreachable!("map entry field"),
                },
                At::Node(t) => match f {
                    0 => At::Other,
                    1 => held(self.input, t),
                    _ => unreachable!("counted node field"),
                },
                At::Env(t) => match f {
                    1 => At::Declared(t),
                    _ => unreachable!("env payload field"),
                },
                At::Words => At::Other,
                At::Declared(t) => field_at(
                    self.input,
                    &self.input.types[t.index()].fields(None).unwrap()[f as usize].ty,
                ),
                _ => unreachable!("declared field place"),
            },
            Step::CaseField { case, field: f } => {
                let At::Declared(t) = at else {
                    unreachable!("declared field place")
                };
                field_at(
                    self.input,
                    &self.input.types[t.index()].fields(Some(case)).unwrap()[f as usize].ty,
                )
            }
        })
    }
    fn address_at(&self, id: AddressId) -> Result<At<'c>> {
        let a = &self.body.addresses[id.index()];
        let mut at = self.base_at(a)?;
        for &step in a.steps.get(&self.body.pools.steps).unwrap() {
            at = self.next_at(at, step, a.ty)?;
        }
        Ok(at)
    }
    pub fn address(&mut self, id: AddressId, fail: Option<BlockId>) -> Result<Address> {
        let a = &self.body.addresses[id.index()];
        let steps = a.steps.get(&self.body.pools.steps).unwrap();
        let mut at = self.base_at(a)?;
        let mut carrier_cap: Option<Value> = None;
        let (mut ptr, start_step) = if let Some(super::slots::PromotedAddress::CarrierDeref(slot)) =
            self.promoted_addresses[id.index()]
        {
            let SlotHome::CarrierVars(vars) = self.slots[slot.index()] else {
                unreachable!("promoted carrier slot");
            };
            let data = self.b.use_var(vars[0]);
            if matches!(steps.get(1), Some(Step::Field(_))) {
                carrier_cap = Some(self.b.use_var(vars[2]));
            }
            at = self.next_at(at, Step::Deref, a.ty)?;
            (Address::from(data), 1)
        } else {
            let ptr = match a.base {
                AddressBase::Slot(s) => match self.slots[s.index()] {
                    SlotHome::Stack(slot) => self.b.ins().stack_addr(types::I64, slot, 0).into(),
                    SlotHome::Address(value) => value.into(),
                    SlotHome::ResultVars(r) => self.result_cold_value(r.cold).into(),
                    SlotHome::ScalarVar(_, _) | SlotHome::CarrierVars(_) => {
                        unreachable!("promoted slot address materialized")
                    }
                },
                AddressBase::Value(v) => {
                    let p = self.get(v);
                    if self.null_guard.base(id) {
                        self.null_check(p);
                    }
                    p.into()
                }
                AddressBase::Address(parent) => {
                    if let Some(super::slots::PromotedAddress::ResultDirect(home)) =
                        self.promoted_addresses[parent.index()]
                    {
                        self.result_cold_addr(home).into()
                    } else {
                        self.addr_parts(parent)
                    }
                }
            };
            (ptr, 0)
        };
        let mut root_base = a.base;
        while let AddressBase::Address(parent) = root_base {
            let p = &self.body.addresses[parent.index()];
            let p_steps = p.steps.get(&self.body.pools.steps).unwrap();
            if p_steps.iter().all(|s| matches!(s, Step::Field(_))) {
                root_base = p.base;
            } else {
                break;
            }
        }
        let invariant_base =
            matches!(root_base, AddressBase::Value(v) if self.invariant_params[v.index()]);
        for (idx, &step) in steps.iter().enumerate().skip(start_step) {
            ptr = match step {
                Step::Byte(v) => {
                    let offset = self.get(v);
                    let offset = self.resize(offset, types::I64, false);
                    Address {
                        base: self.b.ins().iadd(ptr.base, offset),
                        offset: ptr.offset,
                    }
                }
                Step::Seq(w) => self.offset_address(ptr, w.offset()),
                Step::Deref => {
                    let uw = unwrap_at(self.input, at);
                    let load_flags = if invariant_base
                        && matches!(uw, At::Carrier(_))
                        && steps[..idx].iter().all(|s| matches!(s, Step::Field(_)))
                    {
                        Self::invariant_ctx_flags()
                    } else {
                        Self::program_mem_flags()
                    };
                    let p = self
                        .b
                        .ins()
                        .load(types::I64, load_flags, ptr.base, ptr.offset);
                    if let At::Carrier(ft) = uw {
                        if matches!(ft, FieldTy::Columns(_) | FieldTy::Map(..))
                            && matches!(steps.get(idx + 1), Some(Step::Field(_)))
                        {
                            let cap_ptr = self.offset_address(ptr, 16);
                            carrier_cap = Some(self.b.ins().load(
                                types::I64,
                                load_flags,
                                cap_ptr.base,
                                cap_ptr.offset,
                            ));
                        } else {
                            carrier_cap = None;
                        }
                        p.into()
                    } else {
                        carrier_cap = None;
                        self.null_check(p);
                        if matches!(uw, At::Counted(_)) {
                            Address { base: p, offset: 8 }
                        } else {
                            p.into()
                        }
                    }
                }
                Step::Field(f) => match at {
                    At::Storage(ft @ (FieldTy::Columns(_) | FieldTy::Map(..))) => {
                        let cap = carrier_cap.expect("multi-region storage deref loads cap");
                        let regions = hirsel_core_layout::storage::regions(
                            hirsel_core_layout::PhysicalLayout::Native64,
                            &self.input.types,
                            self.layouts,
                            ft,
                        )
                        .expect("carrier regions");
                        let off = regions[f as usize]
                            .lower_offset(&mut super::storage::Steps::new(&mut self.b), &cap);
                        Address {
                            base: self.b.ins().iadd(ptr.base, off),
                            offset: ptr.offset,
                        }
                    }
                    At::MapEntry(k, v) => {
                        let me =
                            hirsel_core_layout::map_entry(&self.input.types, self.layouts, k, v);
                        let off = match f {
                            0 => me.meta,
                            1 => me.key,
                            2 => me.value,
                            _ => unreachable!("map entry field"),
                        };
                        self.offset_address(ptr, off)
                    }
                    At::Node(_) => match f {
                        0 => ptr,
                        1 => self.offset_address(ptr, 8),
                        _ => unreachable!("counted node field"),
                    },
                    At::Env(_) => match f {
                        1 => self.offset_address(ptr, 8),
                        _ => unreachable!("env payload field"),
                    },
                    At::Words => self.offset_address(ptr, u64::from(f) * 8),
                    At::Declared(t) => {
                        let offset = fixed(self.layouts, t)?.offsets[0][f as usize];
                        self.offset_address(ptr, offset)
                    }
                    _ => unreachable!("declared field place"),
                },
                Step::CaseField { case, field: f } => {
                    let At::Declared(t) = at else {
                        unreachable!("declared field place")
                    };
                    let offset = fixed(self.layouts, t)?.offsets[case as usize][f as usize];
                    self.offset_address(ptr, offset)
                }
                Step::Index(v) => {
                    let stride = match at {
                        At::Array(e, _) => {
                            hirsel_core_layout::field_size(&self.input.types, self.layouts, e).0
                        }
                        At::Storage(FieldTy::Seq(e)) => {
                            hirsel_core_layout::field_size(&self.input.types, self.layouts, e).0
                        }
                        At::StorageRegion(ft, region) => {
                            let regions = hirsel_core_layout::storage::regions(
                                hirsel_core_layout::PhysicalLayout::Native64,
                                &self.input.types,
                                self.layouts,
                                ft,
                            )
                            .expect("carrier regions");
                            regions[region as usize].stride
                        }
                        _ => storage(self.input, self.layouts, a.ty)?.0,
                    };
                    let index = self.get(v);
                    let index = self.resize(index, types::I64, false);
                    let offset = self.b.ins().imul_imm_s(index, stride as i64);
                    Address {
                        base: self.b.ins().iadd(ptr.base, offset),
                        offset: ptr.offset,
                    }
                }
                Step::Element(v) => {
                    let At::Array(e, n) = at else {
                        unreachable!("inline array")
                    };
                    let stride =
                        hirsel_core_layout::field_size(&self.input.types, self.layouts, e).0;
                    let index = self.get(v);
                    let i = self.resize(index, types::I64, false);
                    if !self
                        .checks
                        .indices
                        .get(&index)
                        .is_some_and(|&bound| bound <= n)
                    {
                        let outside = self.b.ins().icmp_imm_s(
                            ir::condcodes::IntCC::UnsignedGreaterThanOrEqual,
                            i,
                            n as i64,
                        );
                        self.guard(outside, 1, fail)?;
                        self.checks.indices.insert(index, n);
                    }
                    let off = self.b.ins().imul_imm_s(i, stride as i64);
                    Address {
                        base: self.b.ins().iadd(ptr.base, off),
                        offset: ptr.offset,
                    }
                }
            };
            at = self.next_at(at, step, a.ty)?;
        }
        Ok(ptr)
    }
    pub fn case(&mut self, address: AddressId, value: Option<u32>) -> Result<Option<Value>> {
        if let Some(super::slots::PromotedAddress::ResultDirect(home)) =
            self.promoted_addresses[address.index()]
        {
            let r = self.result_home(home);
            return if let Some(case) = value {
                let c = self.b.ins().iconst(types::I32, i64::from(case));
                self.b.def_var(r.tag, c);
                if case != r.ok.case {
                    let cold = self.result_cold_addr(home);
                    super::case::set_case(
                        &mut self.b,
                        &r.ok.tag,
                        case,
                        cold,
                        Self::program_mem_flags(),
                    );
                }
                Ok(None)
            } else {
                Ok(Some(self.b.use_var(r.tag)))
            };
        }
        let At::Declared(t) = self.address_at(address)? else {
            unreachable!("variant place")
        };
        let tag = fixed(self.layouts, t)?.tag.unwrap();
        let address = self.addr(address);
        let flags = Self::program_mem_flags();
        if let Some(value) = value {
            super::case::set_case(&mut self.b, &tag, value, address, flags);
            Ok(None)
        } else {
            Ok(Some(super::case::case_value(
                &mut self.b,
                &tag,
                address,
                flags,
            )))
        }
    }
}
