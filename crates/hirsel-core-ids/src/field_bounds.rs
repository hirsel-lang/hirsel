/// One end of an inclusive unsigned interval.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum BoundEndpoint {
    Literal(u64),
    /// A same-package typed constant of the field's type.
    Constant {
        module: String,
        name: String,
    },
}

/// An inclusive interval declared on an unsigned field of a package record.
#[derive(
    Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum FieldBoundDecl {
    Unsigned {
        module: String,
        record: String,
        field: String,
        min: BoundEndpoint,
        max: BoundEndpoint,
    },
}

impl FieldBoundDecl {
    /// Canonical key of the bounded field.
    pub fn field_key(&self) -> (&str, &str, &str) {
        match self {
            Self::Unsigned {
                module,
                record,
                field,
                ..
            } => (module, record, field),
        }
    }
}
