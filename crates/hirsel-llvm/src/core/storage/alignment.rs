//! The alignment an access may claim (facts on): what its address's frame slot,
//! fixed offsets and strides prove.
use super::*;

impl FunctionEmitter<'_> {
    pub(in crate::core) fn read_write_alignment(&self, address: AddressId, ty: Ty) -> u32 {
        if !self.facts {
            return 1;
        }
        self.address_alignment(address).min(size(ty)) as u32
    }

    /// The frame allocation proves a slot's alignment. Each fixed offset or
    /// stride preserves only the common power-of-two alignment. Byte
    /// projections, loaded pointers, and borrowed addresses do not carry an
    /// alignment guarantee in CoreIR.
    fn address_alignment(&self, address: AddressId) -> u64 {
        let info = &self.body.addresses[address.index()];
        let place_alignment = |place| match place {
            PlaceTy::Declared(row) if self.module.types[row.index()].repr == Repr::Region => 1,
            _ => self.place_layout(place).1,
        };
        let mut align = match info.base {
            AddressBase::Slot(slot) => place_alignment(self.body.slots[slot.index()]),
            AddressBase::Address(parent) => self.address_alignment(parent),
            AddressBase::Value(value) => {
                match self.pointer_origins.get(value.index()).copied().flatten() {
                    Some(PointerOrigin::Address(parent)) => self.address_alignment(parent),
                    _ => 1,
                }
            }
        };
        for (step_index, step) in info
            .steps
            .get(&self.body.pools.steps)
            .unwrap()
            .iter()
            .enumerate()
        {
            let displacement = match *step {
                Step::Byte(_) | Step::Deref => return 1,
                _ if align == 1 => return 1,
                Step::Seq(word) => word.offset(),
                Step::Index(_) => match self.walk(address, step_index) {
                    At::Array(item, _) => field_size(&self.module.types, self.recipes, &item).0,
                    _ => self.place_layout(info.ty).0,
                },
                Step::Element(_) => {
                    let At::Array(item, _) = self.walk(address, step_index) else {
                        unreachable!("producer array projection")
                    };
                    field_size(&self.module.types, self.recipes, &item).0
                }
                Step::Field(field) | Step::CaseField { field, .. } => {
                    let case = match *step {
                        Step::CaseField { case, .. } => case as usize,
                        _ => 0,
                    };
                    match self.walk(address, step_index) {
                        At::Declared(t) => self.fixed(t).offsets[case][field as usize],
                        At::Node(_) | At::Env(_) | At::Words => u64::from(field) * 8,
                        At::Locator => match field {
                            0 => 0,
                            1 => LOCATOR_AT,
                            _ => unreachable!("locator field"),
                        },
                        _ => unreachable!("producer declared projection"),
                    }
                }
            };
            align = align.min(1u64 << displacement.trailing_zeros().min(63));
        }
        align
    }
}
