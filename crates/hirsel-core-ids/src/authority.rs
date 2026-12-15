//! Package authority verdict shared by the audit card and the registry worker reply.
use crate::launch::GRANT_NAMES;
use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{borrow::Cow, fmt};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AuthorityVerdict {
    Pure,
    Conditional,
    Unknown,
    Kinds(ReachedKinds),
}

/// A nonempty set of grant names in wire order. Carried-only labels do not belong here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReachedKinds(Vec<&'static str>);

pub fn names(mask: u32) -> Vec<&'static str> {
    GRANT_NAMES
        .iter()
        .copied()
        .enumerate()
        .filter_map(|(i, name)| (mask & (1 << i) != 0).then_some(name))
        .collect()
}

impl ReachedKinds {
    pub fn from_mask(mask: u32) -> Option<Self> {
        let kinds = names(mask);
        (!kinds.is_empty() && kinds.len() == mask.count_ones() as usize).then_some(Self(kinds))
    }

    pub fn names(&self) -> &[&'static str] {
        &self.0
    }
}

impl AuthorityVerdict {
    pub fn label(&self) -> Cow<'static, str> {
        match self {
            Self::Pure => "pure".into(),
            Self::Conditional => "conditional".into(),
            Self::Unknown => "unknown".into(),
            Self::Kinds(kinds) => kinds.0.join(", ").into(),
        }
    }
}

impl Serialize for AuthorityVerdict {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Kinds(kinds) => kinds.0.serialize(serializer),
            _ => serializer.serialize_str(&self.label()),
        }
    }
}

impl<'de> Deserialize<'de> for AuthorityVerdict {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Verdict;
        impl<'de> Visitor<'de> for Verdict {
            type Value = AuthorityVerdict;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("pure, conditional, unknown or a nonempty list of reached kinds")
            }

            fn visit_str<E: Error>(self, value: &str) -> Result<Self::Value, E> {
                match value {
                    "pure" => Ok(AuthorityVerdict::Pure),
                    "conditional" => Ok(AuthorityVerdict::Conditional),
                    "unknown" => Ok(AuthorityVerdict::Unknown),
                    _ => Err(E::unknown_variant(
                        value,
                        &["pure", "conditional", "unknown"],
                    )),
                }
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut kinds = Vec::new();
                while let Some(name) = seq.next_element::<String>()? {
                    let Some(&kind) = GRANT_NAMES.iter().find(|&&kind| kind == name) else {
                        return Err(Error::custom("invalid reached kind"));
                    };
                    if kinds.contains(&kind) {
                        return Err(Error::custom("duplicate reached kind"));
                    }
                    kinds.push(kind);
                }
                if kinds.is_empty() {
                    return Err(Error::invalid_length(0, &self));
                }
                Ok(AuthorityVerdict::Kinds(ReachedKinds(kinds)))
            }
        }
        deserializer.deserialize_any(Verdict)
    }
}
