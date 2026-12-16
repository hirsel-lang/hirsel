use super::*;
use hirsel_core_ir::StaticValue;
use hirsel_core_layout::{Layout, PhysicalLayout};

#[derive(Clone, Debug)]
pub struct Supply {
    words: [u64; 6],
    handle: usize,
    arm: usize,
    bytes: usize,
    steps: usize,
    seed: Option<usize>,
}

impl Supply {
    pub fn initialize(
        &self,
        handle: u64,
        arm: u64,
        bytes: u64,
        steps: u64,
        seed: Option<u64>,
    ) -> Option<[u64; 6]> {
        if handle == 0
            || arm > 1
            || bytes == 0
            || steps == 0
            || seed.is_some() != self.seed.is_some()
        {
            return None;
        }
        let mut words = self.words;
        words[self.handle] = handle;
        words[self.arm] = arm;
        words[self.bytes] = bytes;
        words[self.steps] = steps;
        if let Some(slot) = self.seed {
            words[slot] = seed?;
        }
        Some(words)
    }

    pub fn checked(module: &Module, row: TypeId) -> Option<Self> {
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
        let recipes = hirsel_core_layout::compute(&module.types).ok()?;
        let recipe = &recipes[row.index()];
        let Layout::Fixed(layout) = &recipe.layout else {
            return None;
        };
        let Layout::Fixed(choice) = &recipes[option.index()].layout else {
            return None;
        };
        if !recipe.plain || recipe.drop.is_some() || layout.size > 48 || layout.align > 8 {
            return None;
        }
        let index =
            |offset: u64| (offset % 8 == 0 && offset <= 40).then_some((offset / 8) as usize);
        let offsets = &layout.offsets[0];
        let (input, seed) = match payload.ty {
            FieldTy::Scalar(Scalar::U64) => (
                StaticValue::Bits(0),
                Some(index(offsets[4] + choice.offsets[1][0])?),
            ),
            FieldTy::Inline(unit)
                if module.types[unit.index()].name == "()"
                    && matches!(&module.types[unit.index()].body, LayoutBody::Record(fields) if fields.is_empty()) =>
            {
                (
                    StaticValue::Fields {
                        case: None,
                        fields: vec![],
                    },
                    None,
                )
            }
            _ => return None,
        };
        let value = StaticValue::Fields {
            case: None,
            fields: vec![
                StaticValue::Bits(0),
                StaticValue::Bits(0),
                StaticValue::Bits(0),
                StaticValue::Bits(0),
                StaticValue::Fields {
                    case: Some(1),
                    fields: vec![input],
                },
            ],
        };
        let mut raw = [0; 48];
        hirsel_core_ir::static_data::write(
            PhysicalLayout::Native64,
            &value,
            &FieldTy::Inline(TypeRef(row.0)),
            &mut raw,
            &module.types,
            &recipes,
        );
        Some(Self {
            words: std::array::from_fn(|i| {
                u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap())
            }),
            handle: index(offsets[0])?,
            arm: index(offsets[1])?,
            bytes: index(offsets[2])?,
            steps: index(offsets[3])?,
            seed,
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
        let supply = Supply::checked(&module, TypeId(2)).unwrap();
        assert!(
            supply
                .initialize(5, 1, 4096, 23, if seed.is_some() { None } else { Some(0) })
                .is_none()
        );
        let words = supply.initialize(5, 1, 4096, 23, seed).unwrap();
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
