use super::{MemberBinding, text};
use crate::decode::DecodeResult;
use crate::normal::{
    uleb,
    wire::{Read, Wire, invalid},
};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::abi_layout::contained_v4::{self, Lane};

pub const CONTAINED_IMPORTS_VERSION: u64 = 4;
pub const CONTAINED_IMPORTS_ABI: u64 = contained_v4::VERSION as u64;
pub const CONTAINED_IMPORTS_METER: u64 = 1;

/// FFI-16: a contained module's import table. `state` is the PROG-9 type text
/// of the interface's host state `S`, which every bound target takes first,
/// or `None` for unit state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContainedImports {
    pub binding: hirsel_core_ids::WasmBinding,
    pub state: Option<String>,
    pub rows: Vec<ContainedImport>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainedImport {
    pub namespace: String,
    pub field: String,
    pub params: Vec<Lane>,
    pub result: Option<Lane>,
    pub requesting: bool,
    pub target: MemberBinding,
}

impl ContainedImports {
    pub(crate) fn encode(&self, bytes: &mut Vec<u8>) {
        uleb(bytes, CONTAINED_IMPORTS_VERSION);
        uleb(bytes, CONTAINED_IMPORTS_ABI);
        uleb(bytes, CONTAINED_IMPORTS_METER);
        match &self.state {
            None => bytes.push(0),
            Some(state) => {
                bytes.push(1);
                text(bytes, state);
            }
        }
        uleb(bytes, self.rows.len() as u64);
        for row in &self.rows {
            text(bytes, &row.namespace);
            text(bytes, &row.field);
            uleb(bytes, row.params.len() as u64);
            bytes.extend(row.params.iter().map(|lane| lane.tag()));
            bytes.push(row.result.map_or(contained_v4::RESULT_UNIT, Lane::tag));
            bytes.push(u8::from(row.requesting));
            row.target.encode(bytes);
        }
        let binding = &self.binding;
        bytes.push(binding.instances as u8);
        text(bytes, &binding.memory);
        text(bytes, &binding.initialize);
        text(bytes, &binding.loans);
        uleb(bytes, binding.exports.len() as u64);
        for (key, value) in &binding.exports {
            text(bytes, key);
            text(bytes, value);
        }
        uleb(bytes, binding.byte_results.len() as u64);
        for (key, result) in &binding.byte_results {
            text(bytes, key);
            bytes.push(result.layout as u8);
            bytes.extend_from_slice(&result.max_bytes.to_le_bytes());
        }
        bytes.push(u8::from(binding.imported_memory.is_some()));
        if let Some(m) = &binding.imported_memory {
            text(bytes, &m.namespace);
            text(bytes, &m.field);
            uleb(bytes, m.initial.into());
            uleb(bytes, m.maximum.into());
        }
        bytes.push(u8::from(binding.host_allocator.is_some()));
        if let Some(a) = &binding.host_allocator {
            uleb(bytes, a.slot.into());
            text(bytes, &a.heap_base);
            uleb(bytes, a.start.into());
            uleb(bytes, a.end);
            uleb(bytes, a.alignment.into());
            bytes.extend([u8::from(a.place_inputs), u8::from(a.grow)]);
        }
    }

    pub(super) fn decode(input: &mut Read<'_, '_>) -> DecodeResult<Self> {
        let revisions = [input.count()?, input.count()?, input.count()?].map(|n| n as u64);
        if (revisions[0], revisions[1], revisions[2])
            != (
                CONTAINED_IMPORTS_VERSION,
                CONTAINED_IMPORTS_ABI,
                CONTAINED_IMPORTS_METER,
            )
        {
            return Err(invalid("unsupported contained import table revision"));
        }
        let state = match input.take(1)?[0] {
            0 => None,
            1 => Some(Wire::read(input)?),
            _ => return Err(invalid("unsupported contained host state")),
        };
        let lane = |tag: u8| Lane::from_tag(tag).ok_or_else(|| invalid("invalid contained lane"));
        let count = input.count()?;
        let rows = input.read_vec(count, |input| {
            let namespace = Wire::read(input)?;
            let field = Wire::read(input)?;
            let count = input.count()?;
            let params = input
                .take(count)?
                .iter()
                .map(|&tag| lane(tag))
                .collect::<Result<_, _>>()?;
            let result = match input.take(1)?[0] {
                contained_v4::RESULT_UNIT => None,
                tag => Some(lane(tag)?),
            };
            Ok(ContainedImport {
                namespace,
                field,
                params,
                result,
                requesting: match input.take(1)?[0] {
                    0 => false,
                    1 => true,
                    _ => return Err(invalid("invalid contained request authority")),
                },
                target: MemberBinding::decode(input)?,
            })
        })?;
        if state.is_some() && rows.is_empty() {
            return Err(invalid("an import-free contained module has host state"));
        }
        use hirsel_core_ids::{Instances, WasmBinding};
        let instances = match input.take(1)?[0] {
            0 => Instances::Task,
            1 => Instances::PerCall,
            2 => Instances::Owned,
            _ => return Err(invalid("invalid contained instance mode")),
        };
        let memory = Wire::read(input)?;
        let initialize = Wire::read(input)?;
        let loans: String = Wire::read(input)?;
        let count = input.count()?;
        let exports = input.read_vec(count, |input| {
            let key: String = Wire::read(input)?;
            let value: String = Wire::read(input)?;
            if key.is_empty() || value.is_empty() {
                return Err(invalid("empty Wasm export binding"));
            }
            Ok((key, value))
        })?;
        if !exports.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Err(invalid("unordered Wasm export map"));
        }
        use hirsel_core_ids::{ByteResult, PackedLayout};
        let count = input.count()?;
        let byte_results = input.read_vec(count, |input| {
            let key: String = Wire::read(input)?;
            if key.is_empty() {
                return Err(invalid("empty Wasm byte result name"));
            }
            let layout = match input.take(1)?[0] {
                0 => PackedLayout::OffsetLow,
                1 => PackedLayout::LengthLow,
                _ => return Err(invalid("invalid Wasm byte result layout")),
            };
            let max_bytes = u32::from_le_bytes(input.take(4)?.try_into().unwrap());
            Ok((key, ByteResult { layout, max_bytes }))
        })?;
        if !byte_results.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Err(invalid("unordered Wasm byte results"));
        }
        use hirsel_core_ids::{Allocator, PrivateMemory};
        fn flag(input: &mut Read<'_, '_>) -> DecodeResult<bool> {
            match input.take(1)?[0] {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(invalid("invalid Wasm binding flag")),
            }
        }
        let imported_memory = if flag(input)? {
            Some(PrivateMemory {
                namespace: Wire::read(input)?,
                field: Wire::read(input)?,
                initial: input.index()?,
                maximum: input.index()?,
            })
        } else {
            None
        };
        let host_allocator = if flag(input)? {
            let a = Allocator {
                slot: input.index()?,
                heap_base: Wire::read(input)?,
                start: input.index()?,
                end: input.unsigned()?,
                alignment: input.index()?,
                place_inputs: flag(input)?,
                grow: flag(input)?,
            };
            if a.place_inputs && !loans.is_empty() {
                return Err(invalid("conflicting loan allocators"));
            }
            Some(a)
        } else {
            None
        };
        Ok(Self {
            binding: WasmBinding {
                imported_memory,
                host_allocator,
                byte_results,
                instances,
                memory,
                initialize,
                loans,
                exports,
            },
            state,
            rows,
        })
    }

    pub fn digest(&self, prefix: &str) -> ContentHash {
        let mut bytes = Vec::new();
        self.encode(&mut bytes);
        text(&mut bytes, prefix);
        ContentHash::of_parts("hirsel.contained-imports.v4", [&bytes[..]])
    }
}
