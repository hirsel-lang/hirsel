use super::*;

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum RaiseCause {
    Unwrap(Option<AddressId>),
    Bounds,
    Fail(AddressId),
    Assert {
        text: AddressId,
        left: AddressId,
        right: AddressId,
        op: CompareOp,
    },
    Capacity {
        requested: ValueId,
        available: ValueId,
    },
}

impl RaiseCause {
    pub fn addresses(self) -> impl Iterator<Item = AddressId> {
        let (one, operands) = match self {
            Self::Fail(a) | Self::Unwrap(Some(a)) => (Some(a), None),
            Self::Assert {
                text, left, right, ..
            } => (Some(text), Some([left, right])),
            Self::Unwrap(None) | Self::Bounds | Self::Capacity { .. } => (None, None),
        };
        one.into_iter().chain(operands.into_iter().flatten())
    }
}
