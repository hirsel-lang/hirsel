use super::{BTreeMap, Output};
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

pub fn encode(members: &Members, out: &mut Output) {
    out.sorted(members.iter().map(|(name, rows)| {
        let mut row = Output::default();
        row.text(name);
        row.number(rows.len() as u64);
        for offer in rows {
            row.text(&offer.key);
            row.text(&offer.member);
            row.text(&offer.interface);
            row.bytes(&offer.identity);
            row.number(offer.kind as u64);
            row.number(offer.recovery.is_some() as u64);
            if let Some(recovery) = offer.recovery {
                row.number(recovery as u64)
            }
            for n in [
                offer.args_fp,
                offer.result_fp,
                offer.args_max,
                offer.reply_max,
            ] {
                row.number(n);
            }
            row.text(&offer.review);
        }
        row.0
    }));
}
