use super::{BTreeMap, Hash, Output, PermissionOffer};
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

impl Publication {
    pub fn record(&self) -> Vec<u8> {
        let mut row = Output::default();
        row.text(&self.hub);
        row.text(&self.param);
        row.fixed(&self.tree);
        row.number(self.assets.is_some() as u64);
        if let Some(generation) = self.assets {
            row.fixed(&generation)
        }
        // The member key references the complete checked offers in the same D.
        row.text(&self.member_key);
        row.0
    }
}

pub fn encode(rows: &[Publication], out: &mut Output) {
    out.sorted(rows.iter().map(Publication::record));
}

/// Exact input to the manager's existing Places interface. Paths are relative
/// to their named asset roots. A declared empty root is preserved.
pub struct PublicationInput<'a> {
    pub payload: Vec<u8>,
    pub assets: BTreeMap<String, BTreeMap<String, &'a [u8]>>,
}
