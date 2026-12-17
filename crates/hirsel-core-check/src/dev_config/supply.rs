use super::*;
use hirsel_core_ids::launch::GrantKind;
#[cfg(test)]
use hirsel_core_ir::StaticValue;
use hirsel_core_layout::{Handle, Layout};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SupplyInput {
    Word,
    Grant(GrantKind),
}

const SUPPLY_WORDS: usize = 8;

#[derive(Clone, Debug)]
pub struct Supply {
    words: [u64; SUPPLY_WORDS],
    handle: usize,
    arm: usize,
    bytes: usize,
    steps: usize,
    kinds: Vec<SupplyInput>,
    slots: Vec<usize>,
}

impl Supply {
    pub fn input_kinds(&self) -> &[SupplyInput] {
        &self.kinds
    }

    pub fn initialize(
        &self,
        handle: u64,
        arm: u64,
        bytes: u64,
        steps: u64,
        input: &[u64],
    ) -> Option<[u64; SUPPLY_WORDS]> {
        if handle == 0 || arm > 1 || bytes == 0 || steps == 0 || input.len() != self.kinds.len() {
            return None;
        }
        let mut words = self.words;
        words[self.handle] = handle;
        words[self.arm] = arm;
        words[self.bytes] = bytes;
        words[self.steps] = steps;
        for ((&slot, kind), &word) in self.slots.iter().zip(&self.kinds).zip(input) {
            if matches!(kind, SupplyInput::Grant(_)) && word == 0 {
                return None;
            }
            words[slot] = word;
        }
        Some(words)
    }

    pub fn checked(module: &Module, row: TypeId, plan: &StartupPlan) -> Option<Self> {
        let provider = plan.dev_provider()?;
        let shape = module.types.get(row.index())?;
        let LayoutBody::Record(fields) = &shape.body else {
            return None;
        };
        let [handle, arm, bytes, steps, inputs] = fields.as_slice() else {
            return None;
        };
        if ![handle, arm, bytes, steps]
            .iter()
            .zip(["handle", "arm", "bytes_max", "steps"])
            .all(|(f, name)| f.name == name && f.ty == FieldTy::Scalar(Scalar::U64))
            || inputs.name != "inputs"
            || shape.grant != 0
            || shape.finalizer.is_some()
            || !shape.send
        {
            return None;
        }
        let FieldTy::Inline(option) = inputs.ty else {
            return None;
        };
        let LayoutBody::Variant(cases) = &module.types[option.index()].body else {
            return None;
        };
        let [none, some] = cases.as_slice() else {
            return None;
        };
        let [payload] = some.fields.as_slice() else {
            return None;
        };
        if none.name != "None" || !none.fields.is_empty() || some.name != "Some" {
            return None;
        }
        if matches!(provider, DevProvider::Wire)
            && !matches!(payload.ty, FieldTy::Inline(id) if module.types[id.index()].name == "()"
                && matches!(&module.types[id.index()].body, LayoutBody::Record(fields) if fields.is_empty()))
        {
            return None;
        }
        let recipes = hirsel_core_layout::compute(&module.types).ok()?;
        let recipe = &recipes[row.index()];
        let Layout::Fixed(layout) = &recipe.layout else {
            return None;
        };
        let Layout::Fixed(choice) = &recipes[option.index()].layout else {
            return None;
        };
        if layout.size > (SUPPLY_WORDS * 8) as u64
            || !recipe.plain
            || recipe.drop.is_some()
            || layout.align > 8
        {
            return None;
        }
        let index = |offset: u64| {
            (offset % 8 == 0 && offset.checked_add(8)? <= layout.size)
                .then_some((offset / 8) as usize)
        };
        let offsets = &layout.offsets[0];
        let mut slots = Vec::new();
        let mut kinds = Vec::new();
        let mut pending = vec![(&payload.ty, offsets[4] + choice.offsets[1][0])];
        let mut remaining = hirsel_core_front::TYPE_NODES;
        while let Some((ty, offset)) = pending.pop() {
            remaining = remaining.checked_sub(1)?;
            match ty {
                FieldTy::Scalar(Scalar::U64) => kinds.push(SupplyInput::Word),
                FieldTy::Handle(Handle::Capability) => {
                    let DevProvider::Bind(closed) = provider else {
                        return None;
                    };
                    let need = closed.needs.get(kinds.len())?;
                    let kind = GrantKind::from_tag(hirsel_pkg::grant::kind(&need.kind)?)?;
                    kinds.push(SupplyInput::Grant(kind));
                }
                FieldTy::Inline(record) => {
                    let shape = &module.types[record.index()];
                    let LayoutBody::Record(fields) = &shape.body else {
                        return None;
                    };
                    let Layout::Fixed(record) = &recipes[record.index()].layout else {
                        return None;
                    };
                    if shape.finalizer.is_some()
                        || shape.grant != 0
                        || shape.held.is_some()
                        || shape.repr != Repr::Own
                    {
                        return None;
                    }
                    for (field, &at) in fields.iter().zip(&record.offsets[0]).rev() {
                        pending.push((&field.ty, offset.checked_add(at)?));
                    }
                    continue;
                }
                _ => return None,
            }
            slots.push(index(offset)?);
        }
        if let DevProvider::Bind(closed) = provider
            && (closed.needs.len() != kinds.len()
                || kinds.iter().any(|k| !matches!(k, SupplyInput::Grant(_))))
        {
            return None;
        }
        let mut raw = [0; SUPPLY_WORDS * 8];
        let tag = choice.tag?;
        if let Some(word) = hirsel_core_layout::case_word(&tag, 1) {
            let at = (offsets[4] + tag.offset) as usize;
            raw.get_mut(at..at + tag.width as usize)?
                .copy_from_slice(&word.to_le_bytes()[..tag.width as usize]);
        }
        Some(Self {
            words: std::array::from_fn(|i| u64::from_le_bytes(raw.as_chunks::<8>().0[i])),
            handle: index(offsets[0])?,
            arm: index(offsets[1])?,
            bytes: index(offsets[2])?,
            steps: index(offsets[3])?,
            kinds,
            slots,
        })
    }
}

#[test]
fn constructor_supply_uses_the_admitted_layout_and_requires_exact_input() {
    for (name, ty, seed) in [("()", "t0", None), ("u64", "u64", Some(72))] {
        let module = hirsel_core_ir::text::parse(&format!(r#"core v1
type t0 = own "()" send {{ }}
type t1 = own "Option[{name}]" send | None {{ }} | Some {{ 0: {ty} }}
type t2 = own "DevSupply[{name}]" send {{ handle: u64, arm: u64, bytes_max: u64, steps: u64, inputs: t1 }}
"#)).unwrap();
        let mut bytes = vec![0; 64];
        bytes[0] = 1;
        bytes[4..12].copy_from_slice(&4096u64.to_le_bytes());
        bytes[12] = 4;
        let supply =
            Supply::checked(&module, TypeId(2), &StartupPlan::decode(&bytes).unwrap()).unwrap();
        assert!(
            supply
                .initialize(5, 1, 4096, 23, if seed.is_some() { &[] } else { &[0] })
                .is_none()
        );
        let words = supply.initialize(5, 1, 4096, 23, seed.as_slice()).unwrap();
        let bytes = words
            .into_iter()
            .flat_map(u64::to_le_bytes)
            .collect::<Vec<_>>();
        let recipes = hirsel_core_layout::compute(&module.types).unwrap();
        let value = hirsel_core_ir::static_data::read_value(
            &FieldTy::Inline(TypeRef(2)),
            &bytes,
            &module.types,
            &recipes,
        );
        let input = seed
            .map(StaticValue::Bits)
            .unwrap_or_else(|| StaticValue::Fields {
                case: None,
                fields: vec![],
            });
        assert_eq!(
            value,
            StaticValue::Fields {
                case: None,
                fields: vec![
                    StaticValue::Bits(5),
                    StaticValue::Bits(1),
                    StaticValue::Bits(4096),
                    StaticValue::Bits(23),
                    StaticValue::Fields {
                        case: Some(1),
                        fields: vec![input]
                    }
                ]
            }
        );
    }
}
