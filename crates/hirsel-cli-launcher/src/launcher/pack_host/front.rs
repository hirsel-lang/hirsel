use super::{Child, Reader, Wire, Writer, malformed};
use crate::launcher::session::{Group, Role};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Write};
use std::net::Shutdown;
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;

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

impl Wire for Owner {
    fn put(&self, w: &mut Writer) {
        self.route.group().put(w);
        w.u64(self.route.publication);
        w.u64(self.grant_instance);
        w.u64(self.generation);
        w.u64(self.owner);
        w.bool(self.side == Side::Holder);
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        let group = Group::get(r)?;
        Ok(Self {
            route: Publication {
                birth: group.name,
                incarnation: group.incarnation,
                publication: r.u64()?,
            },
            grant_instance: r.u64()?,
            generation: r.u64()?,
            owner: r.u64()?,
            side: if r.bool()? {
                Side::Holder
            } else {
                Side::Origin
            },
        })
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

pub(in crate::launcher) enum Action {
    Hold,
    End(u64),
    Release,
}

impl Wire for Action {
    fn put(&self, w: &mut Writer) {
        match self {
            Self::Hold => w.u32(0),
            Self::End(id) => {
                w.u32(1);
                w.u64(*id);
            }
            Self::Release => w.u32(2),
        }
    }

    fn get(r: &mut Reader<'_>) -> io::Result<Self> {
        match r.u32()? {
            0 => Ok(Self::Hold),
            1 => Ok(Self::End(r.u64()?)),
            2 => Ok(Self::Release),
            _ => Err(malformed("packed Front action")),
        }
    }
}

#[derive(Default)]
pub(in crate::launcher) struct Legs(BTreeMap<Owner, UnixStream>);

impl Legs {
    pub(in crate::launcher) fn apply(
        &mut self,
        owner: Owner,
        action: Action,
        mut rights: Vec<OwnedFd>,
        serving: bool,
    ) {
        if owner.side != Side::Holder {
            return;
        }
        match action {
            Action::Hold if serving && rights.len() == 1 => {
                self.0
                    .entry(owner)
                    .or_insert_with(|| UnixStream::from(rights.pop().unwrap()));
            }
            Action::End(operation) if rights.len() == 1 => {
                let Some(stream) = self.0.get(&owner) else {
                    return;
                };
                if stream.shutdown(Shutdown::Both).is_err() {
                    return;
                }
                let mut sender = UnixStream::from(rights.pop().unwrap());
                let mut receipt = Writer::default();
                receipt.u64(operation);
                owner.put(&mut receipt);
                // Losing the return path must never stall the shared notice queue.
                if sender.set_nonblocking(true).is_ok() {
                    let _ = sender.write_all(&receipt.0);
                }
            }
            Action::Release => {
                self.0.remove(&owner);
            }
            _ => {}
        }
    }
}
