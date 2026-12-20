use super::BTreeMap;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PermissionKind {
    Compute,
    Transact,
    Query,
    Granted,
    Room,
    Event,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum PermissionRecovery {
    Recovered,
    Unrecovered,
    Participating,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PermissionOffer {
    pub key: String,
    pub member: String,
    pub interface: String,
    pub identity: Vec<u8>,
    pub kind: PermissionKind,
    pub recovery: Option<PermissionRecovery>,
    pub args_fp: u64,
    pub result_fp: u64,
    pub args_max: u64,
    pub reply_max: u64,
    pub review: String,
}

pub type Members = BTreeMap<String, Vec<PermissionOffer>>;
