//! A closed target layout built by the compiler. Only the compiler supplies this
//! input to FORM. The caller's document is always read separately by `decode`.
use super::{Descriptor, ReadFault};
mod wire;
use hirsel_core_layout::Tag;

/// The exact operation inventory whose bytes bind a hooked witness.
pub fn component_table() -> &'static str {
    static TABLE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
        let source = include_str!("../../../compiler/hirsel-guest-eval/witness.hirsel");
        let (_, literal) = source
            .split_once("pub const TABLE: String =")
            .expect("operation table");
        serde_json::from_str(literal.trim_start().lines().next().unwrap())
            .expect("operation table literal")
    });
    &TABLE
}

pub fn component_digest() -> [u8; 32] {
    use sha2::{Digest, Sha256};
    static DIGEST: std::sync::LazyLock<[u8; 32]> =
        std::sync::LazyLock::new(|| Sha256::digest(component_table().as_bytes()).into());
    *DIGEST
}

/// Borrow a compiler envelope. Neither the header nor the closed operations
/// contribute to the construction plan's logical admission.
pub struct Envelope<'a> {
    pub slot: (u64, u64),
    pub plan: &'a [u8],
    pub ops: &'a [u8],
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
        Ok(Self { slot, plan, ops })
    }

    pub fn construction(&self) -> Result<(Descriptor, Plan), ReadFault> {
        let (schema, plan) = Plan::from_compiler(self.plan)?;
        if plan.nodes.get(plan.result).map(|row| (row.size, row.align)) != Some(self.slot)
            || plan.hooks.is_empty() != self.ops.is_empty()
        {
            return Err(wire::malformed());
        }
        Ok((schema, plan))
    }
}

pub struct Plan {
    pub nodes: Vec<Node>,
    /// Root row of Result[T, Report] in the construction plan.
    pub result: usize,
    /// HCFG-VALIDATE-1: one row per hooked nominal, in descriptor order. The
    /// witness's rule image holds their code in the same order.
    pub hooks: Vec<Hook>,
}

/// A hooked nominal and the construction rows of its hook's two arguments.
pub struct Hook {
    /// The descriptor index of the annotated nominal.
    pub nominal: usize,
    /// The row of the occurrence `T`.
    pub value: usize,
    /// The row of the issue sink `data.Check[T]`.
    pub check: usize,
}

pub struct Node {
    pub size: u64,
    pub logical: u64,
    pub align: u64,
    pub body: Construction,
}

pub enum Construction {
    Unit,
    Scalar(super::Scalar),
    Text,
    List {
        item: usize,
        graph: bool,
    },
    Map {
        item: usize,
        stride: u64,
        align: u64,
        meta: u64,
        key: u64,
        value: u64,
    },
    Record(Vec<Field>),
    Sum {
        tag: Option<Tag>,
        cases: Vec<(String, Vec<Field>)>,
    },
}

pub struct Field {
    pub offset: u64,
    pub name: String,
    pub node: usize,
}

impl Plan {
    pub fn witness(&self, schema: &Descriptor) -> Vec<u8> {
        wire::encode(schema, self)
    }

    /// The caller funds this compiler-owned representation before opening it.
    pub fn from_compiler(bytes: &[u8]) -> Result<(Descriptor, Self), ReadFault> {
        wire::open(bytes)
    }
}

/// Logical temporary storage for opening the compiler witness, including list
/// rows and decoded scalar defaults. The price is independent of the engine.
pub fn witness_charge(bytes: usize) -> u64 {
    (bytes as u64).saturating_mul(16)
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
