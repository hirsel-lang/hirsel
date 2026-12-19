//! A release's launch grants as bound to its entry parameters.
use hirsel_core_ids::{ContentHash, launch::GrantKind};

/// One launch grant bound to the entry parameter that receives it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EntryBinding {
    pub kind: GrantKind,
    pub slot: u32,
    pub param: String,
    pub values: Vec<String>,
    pub policy: Option<ContentHash>,
    pub hub: Option<hirsel_core_ir::normal::HubSchemas>,
}
