//! A closed target layout built by the compiler. Only the compiler supplies this
//! input to FORM. The caller's document is always read separately by `decode`.
use super::{Descriptor, ReadFault};
mod wire;
use hirsel_core_layout::Tag;

fn component_digest() -> [u8; 32] {
    use sha2::{Digest, Sha256};
    static DIGEST: std::sync::LazyLock<[u8; 32]> = std::sync::LazyLock::new(|| {
        let source = include_str!("../../../compiler/hirsel-source/witness.hirsel");
        let (_, literal) = source
            .split_once("pub const TABLE: String =")
            .expect("operation table");
        let table: String = serde_json::from_str(literal.trim_start().lines().next().unwrap())
            .expect("operation table literal");
        Sha256::digest(table.as_bytes()).into()
    });
    *DIGEST
}

/// Borrow a compiler envelope. Neither the header nor the closed operations
/// contribute to the construction plan's logical admission.
pub struct Envelope<'a> {
    slot: (u64, u64),
    plan: &'a [u8],
    has_ops: bool,
}

impl<'a> Envelope<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, ReadFault> {
        let (header, body) = bytes.split_at_checked(64).ok_or_else(wire::malformed)?;
        if &header[..8] != b"HDW\x01\x01\0\0\0" {
            return Err(wire::malformed());
        }
        let word = |at| u64::from_le_bytes(header[at..at + 8].try_into().unwrap());
        let slot = (word(40), word(48));
        let n = usize::try_from(word(56)).map_err(|_| wire::malformed())?;
        let (plan, ops) = body.split_at_checked(n).ok_or_else(wire::malformed)?;
        let digest = if ops.is_empty() {
            [0; 32]
        } else {
            component_digest()
        };
        if slot.0 == 0 || !slot.1.is_power_of_two() || header[8..40] != digest {
            return Err(wire::malformed());
        }
        Ok(Self {
            slot,
            plan,
            has_ops: !ops.is_empty(),
        })
    }

    pub fn construction(&self) -> Result<(Descriptor, Plan), ReadFault> {
        let (schema, plan) = wire::open(self.plan)?;
        if plan.nodes.get(plan.result).map(|row| (row.size, row.align)) != Some(self.slot)
            || plan.hooks.is_empty() == self.has_ops
        {
            return Err(wire::malformed());
        }
        Ok((schema, plan))
    }
}

pub struct Plan {
    pub(crate) nodes: Vec<Node>,
    /// Root row of Result[T, Report] in the construction plan.
    pub(crate) result: usize,
    /// Descriptor indices in rule image order.
    pub hooks: Vec<usize>,
}

pub(crate) struct Node {
    pub(crate) size: u64,
    pub(crate) align: u64,
    pub(crate) body: Construction,
}

pub(crate) enum Construction {
    Leaf,
    List {
        item: usize,
    },
    Record(Vec<Field>),
    Sum {
        tag: Option<Tag>,
        cases: Vec<(String, Vec<Field>)>,
    },
}

pub(crate) struct Field {
    pub(crate) offset: u64,
    pub(crate) name: String,
    pub(crate) node: usize,
}

/// Work for opening the static descriptor and scanning an admitted source.
pub fn steps(witness: usize, input: usize, limits: super::Limits) -> u64 {
    let source = if input <= limits.input_bytes {
        input as u64
    } else {
        0
    };
    (witness as u64)
        .div_ceil(32)
        .saturating_add(source)
        .saturating_add(1)
}
