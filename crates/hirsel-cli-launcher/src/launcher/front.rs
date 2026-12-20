use super::session::{Child, Group, Role};
use serde::{Deserialize, Serialize};
use std::io;

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Publication {
    pub birth: String,
    pub incarnation: u64,
    pub publication: u64,
}

impl Publication {
    pub(in crate::launcher) fn group(&self) -> Group {
        Group {
            name: self.birth.clone(),
            incarnation: self.incarnation,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub enum Side {
    Origin,
    Holder,
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
pub struct Owner {
    pub side: Side,
    pub route: Publication,
    pub grant_instance: u64,
    pub generation: u64,
    pub owner: u64,
}

impl Owner {
    pub(in crate::launcher) fn exchange(&self) -> Exchange {
        Exchange(self.route.clone(), self.owner)
    }

    pub(in crate::launcher) fn child(&self) -> Child {
        Child {
            group: self.route.group(),
            role: Role::Serving(self.generation),
        }
    }
}

/// A single logical exchange at the trusted origin. Abort must discard buffered
/// output and cancel callbacks before success, leaving other exchanges intact.
pub trait Origin: Send + Sync {
    fn try_release(&mut self, bytes: &[u8]) -> io::Result<usize>;
    fn abort(&mut self) -> io::Result<()>;
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Receipt {
    pub(in crate::launcher) operation_id: u64,
    pub(in crate::launcher) owner: Owner,
}

impl Receipt {
    pub fn operation_id(&self) -> u64 {
        self.operation_id
    }
    pub fn owner(&self) -> &Owner {
        &self.owner
    }
}

#[derive(Debug)]
pub struct EndStatus {
    pub policy_committed: bool,
    pub pending: Vec<Owner>,
    pub receipts: Vec<Receipt>,
}

impl EndStatus {
    /// Emit one Catalog WriterStopped only after every physical part of that
    /// exchange has returned its independent receipt.
    pub fn stopped(&self) -> impl Iterator<Item = &Receipt> {
        self.receipts.iter().filter(|r| {
            r.owner.side == Side::Origin && !self.pending.iter().any(|o| o.owner == r.owner.owner)
        })
    }

    pub fn confirmed(&self) -> bool {
        self.policy_committed && self.pending.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Exchange(
    pub(in crate::launcher) Publication,
    pub(in crate::launcher) u64,
);
