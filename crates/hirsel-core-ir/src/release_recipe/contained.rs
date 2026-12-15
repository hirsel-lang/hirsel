use super::{MemberBinding, text};
use crate::decode::DecodeResult;
use crate::normal::{
    uleb,
    wire::{Read, Wire, invalid},
};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::abi_layout::contained_v4::{self, Lane};

pub const CONTAINED_IMPORTS_VERSION: u64 = 2;
pub const CONTAINED_IMPORTS_ABI: u64 = contained_v4::VERSION as u64;
pub const CONTAINED_IMPORTS_METER: u64 = 1;

/// FFI-16: a contained module's import table. `state` is the PROG-9 type text
/// of the interface's host state `S`, which every bound target takes first,
/// or `None` for unit state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ContainedImports {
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
        Ok(Self { state, rows })
    }

    pub fn digest(&self) -> ContentHash {
        let mut bytes = Vec::new();
        self.encode(&mut bytes);
        ContentHash::of_parts("hirsel.contained-imports.v2", [&bytes[..]])
    }
}
