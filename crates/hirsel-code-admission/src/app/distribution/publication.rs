use super::{Hash, PermissionOffer};
use crate::app::ClassPolicy;
use hirsel_core_ids::launch::ClassFront;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code")]
pub enum PublicationCeiling {
    Published {
        count: u64,
        package: String,
        policy: ClassPolicy,
        grants: Vec<String>,
        front: Option<ClassFront>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Publication {
    pub hub: String,
    pub param: String,
    /// Projected from the class and package already bound in the declaration.
    pub ceiling: PublicationCeiling,
    pub tree: Hash,
    pub assets: Option<Hash>,
    pub member_key: String,
    pub permissions: Vec<PermissionOffer>,
}
