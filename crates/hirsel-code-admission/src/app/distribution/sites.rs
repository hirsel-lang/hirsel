use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum SiteKind {
    OneHost,
    Wildcard,
    Location,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SiteSlot {
    pub kind: SiteKind,
    pub consumers: BTreeSet<String>,
}
