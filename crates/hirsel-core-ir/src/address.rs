use crate::decode::{Debit, DecodeResult};
use crate::normal::{
    uleb,
    wire::{Read, Wire, invalid},
};
use crate::release_recipe::{ContainedImports, ForeignFunction, text};
use hirsel_core_ids::ContentHash;
const GROUP_MAGIC: &[u8] = b"HIRGROUP\0\x02\x00";
pub const GROUP_HASH_DOMAIN: &str = "hirsel.code-group.v2";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Binding {
    Internal(u32),
    External(ContentHash),
    Builtin(u32),
    Value(ContentHash),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Member {
    pub body: ContentHash,
    pub slots: Vec<Binding>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Group {
    pub members: Vec<Member>,
}

impl Binding {
    pub(crate) fn encode(self, bytes: &mut Vec<u8>) {
        match self {
            Self::Internal(member) => {
                bytes.push(0);
                uleb(bytes, u64::from(member));
            }
            Self::External(address) => {
                bytes.push(1);
                bytes.extend_from_slice(&address.0);
            }
            Self::Builtin(number) => {
                bytes.push(2);
                bytes.extend_from_slice(&number.to_le_bytes());
            }
            Self::Value(hash) => {
                bytes.push(3);
                bytes.extend_from_slice(&hash.0);
            }
        }
    }

    pub(crate) fn decode(input: &mut Read<'_, '_>) -> DecodeResult<Self> {
        match u8::read(input)? {
            0 => Ok(Self::Internal(input.index()?)),
            1 => Ok(Self::External(Wire::read(input)?)),
            2 => Ok(Self::Builtin(Wire::read(input)?)),
            3 => Ok(Self::Value(Wire::read(input)?)),
            _ => Err(invalid("unknown group binding tag")),
        }
    }
}

impl Group {
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Self::header(self.members.len());
        for member in &self.members {
            Self::write_member_header(&mut bytes, member.body, member.slots.len());
            for &slot in &member.slots {
                slot.encode(&mut bytes);
            }
        }
        bytes
    }

    fn header(count: usize) -> Vec<u8> {
        let mut bytes = GROUP_MAGIC.to_vec();
        uleb(&mut bytes, count as u64);
        bytes
    }

    fn write_member_header(bytes: &mut Vec<u8>, body: ContentHash, slots: usize) {
        bytes.extend_from_slice(&body.0);
        uleb(bytes, slots as u64);
    }

    pub fn decode(bytes: &[u8], budget: &Debit<'_>) -> DecodeResult<Self> {
        let mut input = Read::new(bytes, GROUP_MAGIC, budget)?;
        let count = input.count()?;
        if count == 0 || u32::try_from(count - 1).is_err() {
            return Err(invalid("invalid group member count"));
        }
        input.charge_members(count)?;
        let members = input.read_vec(count, |input| {
            let body = Wire::read(input)?;
            let count = input.count()?;
            input.charge_slots(count)?;
            let slots = input.read_vec(count, Binding::decode)?;
            Ok(Member { body, slots })
        })?;
        input.end()?;
        Ok(Self { members })
    }

    pub fn hash(bytes: &[u8]) -> ContentHash {
        ContentHash::of_parts(GROUP_HASH_DOMAIN, [bytes])
    }

    pub(crate) fn inline_hash(member: &[u8]) -> ContentHash {
        let length = GROUP_MAGIC.len() + 1 + member.len();
        ContentHash::of_stream(GROUP_HASH_DOMAIN, length as u64, |out| {
            out.write_all(GROUP_MAGIC)?;
            out.write_all(&[1])?;
            out.write_all(member)
        })
        .expect("single-member group length")
    }

    pub fn member_address(hash: ContentHash, ordinal: u32) -> ContentHash {
        let mut bytes = [0; 36];
        bytes[..32].copy_from_slice(&hash.0);
        bytes[32..].copy_from_slice(&ordinal.to_le_bytes());
        ContentHash::of_parts("hirsel.code-address.v1", [&bytes[..]])
    }
}

mod builtin_semantics;

pub fn builtin_semantics_number(definition: &hirsel_core_ids::DefPath) -> Option<u32> {
    builtin_semantics::number(definition)
}

pub(crate) fn is_versioned_builtin(definition: &hirsel_core_ids::DefPath) -> bool {
    builtin_semantics::number(definition).is_some()
}

pub fn foreign_address(
    function: &ForeignFunction,
    prefix: &str,
    archives: ContentHash,
) -> ContentHash {
    foreign_code(
        "hirsel.code-foreign.v1",
        function,
        &format!("{prefix}{}", function.identity.definition.0.name),
        &archives.0,
    )
}

pub fn contained_address(
    function: &ForeignFunction,
    prefix: &str,
    pin: [u8; 32],
    imports: &ContainedImports,
) -> ContentHash {
    let mut code = [0; 64];
    code[..32].copy_from_slice(&pin);
    code[32..].copy_from_slice(&imports.digest(prefix).0);
    foreign_code(
        "hirsel.code-contained.v2",
        function,
        &imports
            .binding
            .symbol(prefix, &function.identity.definition.0.name),
        &code,
    )
}

fn foreign_code(
    domain: &str,
    function: &ForeignFunction,
    symbol: &str,
    code: &[u8],
) -> ContentHash {
    let mut bytes = crate::normal::encode_identity(&function.identity);
    text(&mut bytes, &function.header);
    text(&mut bytes, symbol);
    bytes.extend_from_slice(code);
    ContentHash::of_parts(domain, [&bytes[..]])
}
