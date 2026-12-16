use crate::launcher::pack_host::front::{EndStatus, Owner, Publication, Receipt, Side};
use crate::launcher::session::{Wire, malformed};
use hirsel_core_ids::hex;
use hirsel_durable_publish::{durable_publish, durable_publish_new};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize)]
struct End {
    grants: BTreeSet<u64>,
    owed: BTreeSet<Owner>,
    issued: BTreeSet<Owner>,
    received: BTreeSet<Owner>,
    committed: bool,
}

impl End {
    fn covers(&self, instance: u64) -> bool {
        self.grants.is_empty() || self.grants.contains(&instance)
    }
}

#[derive(Serialize, Deserialize)]
pub(super) struct Inventory {
    route: Publication,
    capacity: u64,
    last_owner: u64,
    open: BTreeSet<Owner>,
    ends: BTreeMap<u64, End>,
}

pub(super) fn denied() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "Front authority no longer applies",
    )
}

fn file(state: &Path, route: &Publication) -> PathBuf {
    let mut key = route.group().encode();
    key.extend_from_slice(&route.publication.to_le_bytes());
    state.join(format!("front-{}", hex::encode(&Sha256::digest(key))))
}

impl Inventory {
    pub(super) fn create(state: &Path, route: Publication, capacity: u64) -> io::Result<()> {
        if route.publication == 0
            || capacity == 0
            || crate::launcher::place_key(&route.birth).is_none()
        {
            return Err(denied());
        }
        let inventory = Self {
            route,
            capacity,
            last_owner: 0,
            open: BTreeSet::new(),
            ends: BTreeMap::new(),
        };
        inventory.publish(state, true)
    }

    pub(super) fn load(state: &Path, route: &Publication) -> io::Result<Self> {
        let bytes = std::fs::read(file(state, route))?;
        let invalid = || malformed("Front owner inventory");
        let (checksum, body) = bytes.split_at_checked(32).ok_or_else(invalid)?;
        if checksum != &Sha256::digest(body)[..] {
            return Err(invalid());
        }
        let inventory: Self = serde_json::from_slice(body)?;
        if &inventory.route != route {
            return Err(invalid());
        }
        Ok(inventory)
    }

    fn publish(&self, state: &Path, create: bool) -> io::Result<()> {
        let mut staged = tempfile::NamedTempFile::new_in(state)?;
        let body = serde_json::to_vec(self)?;
        staged.write_all(&Sha256::digest(&body))?;
        staged.write_all(&body)?;
        let path = file(state, &self.route);
        if create {
            durable_publish_new(staged.path(), &path)
        } else {
            durable_publish(staged.path(), &path)
        }
    }

    pub(super) fn save(&self, state: &Path) -> io::Result<()> {
        self.publish(state, false)
    }

    pub(super) fn reserve(&mut self, serial: u64) -> io::Result<Owner> {
        if self.ends.values().any(|e| e.grants.is_empty()) || serial <= self.last_owner {
            return Err(denied());
        }
        let held = self
            .open
            .iter()
            .chain(self.ends.values().flat_map(|end| &end.owed))
            .map(Owner::exchange)
            .collect::<BTreeSet<_>>()
            .len();
        if held as u64 >= self.capacity {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let owner = Owner {
            route: self.route.clone(),
            grant_instance: 0,
            generation: 0,
            side: Side::Origin,
            owner: serial,
        };
        self.last_owner = serial;
        self.open.insert(owner.clone());
        Ok(owner)
    }

    pub(super) fn classify(
        &mut self,
        origin: &Owner,
        instance: u64,
        generation: u64,
    ) -> io::Result<Owner> {
        if instance == 0
            || self.ends.values().any(|e| e.covers(instance))
            || !self.open.remove(origin)
            || origin.grant_instance != 0 && origin.grant_instance != instance
        {
            return Err(denied());
        }
        let mut owner = origin.clone();
        owner.grant_instance = instance;
        owner.generation = generation;
        self.open.insert(owner.clone());
        Ok(owner)
    }

    pub(super) fn attach(&mut self, origin: &Owner) -> io::Result<Owner> {
        let mut holder = origin.clone();
        holder.side = Side::Holder;
        if !self.open.contains(origin) || !self.open.insert(holder.clone()) {
            return Err(denied());
        }
        Ok(holder)
    }

    pub(super) fn finish(&mut self, origin: &Owner, holder: Option<&Owner>) -> io::Result<()> {
        if !self.open.remove(origin) || holder.is_some_and(|h| !self.open.remove(h)) {
            return Err(denied());
        }
        Ok(())
    }

    pub(super) fn begin(&mut self, id: u64, selection: &[u64]) -> io::Result<bool> {
        let grants = selection.iter().copied().collect::<BTreeSet<_>>();
        if id == 0 || grants.contains(&0) || selection.windows(2).any(|p| p[0] >= p[1]) {
            return Err(denied());
        }
        if let Some(old) = self.ends.get(&id) {
            return if old.grants == grants {
                Ok(false)
            } else {
                Err(denied())
            };
        }
        let mut end = End {
            grants,
            committed: false,
            owed: BTreeSet::new(),
            issued: BTreeSet::new(),
            received: BTreeSet::new(),
        };
        let affected =
            |owner: &Owner| owner.grant_instance == 0 || end.covers(owner.grant_instance);
        if self
            .ends
            .values()
            .any(|other| other.owed.iter().any(affected))
        {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        end.owed = self.open.extract_if(.., affected).collect();
        self.ends.insert(id, end);
        Ok(true)
    }

    pub(super) fn outstanding(&self, id: u64) -> Vec<Owner> {
        let end = &self.ends[&id];
        end.owed.difference(&end.issued).cloned().collect()
    }

    pub(super) fn issue(&mut self, operation_id: u64, owner: Owner) {
        let end = self
            .ends
            .get_mut(&operation_id)
            .expect("known end operation");
        end.issued.insert(owner);
    }

    pub(super) fn issued(&self, operation_id: u64) -> impl Iterator<Item = Receipt> + '_ {
        self.ends[&operation_id]
            .issued
            .iter()
            .cloned()
            .map(move |owner| Receipt {
                operation_id,
                owner,
            })
    }

    pub(super) fn receive(&mut self, receipt: &Receipt) -> io::Result<()> {
        let end = self
            .ends
            .get_mut(&receipt.operation_id)
            .ok_or_else(denied)?;
        if end.issued.remove(&receipt.owner) && end.owed.remove(&receipt.owner) {
            end.received.insert(receipt.owner.clone());
        } else if !end.received.contains(&receipt.owner) {
            return Err(denied());
        }
        Ok(())
    }

    pub(super) fn awaiting_policy(&self, id: u64, instances: &[u64]) -> bool {
        self.ends.get(&id).is_some_and(|end| {
            !end.committed && end.owed.is_empty() && end.grants.iter().eq(instances.iter())
        })
    }

    pub(super) fn commit(&mut self, id: u64) -> io::Result<()> {
        self.ends.get_mut(&id).ok_or_else(denied)?.committed = true;
        Ok(())
    }

    pub(super) fn status(&self, operation_id: u64) -> io::Result<EndStatus> {
        let end = self.ends.get(&operation_id).ok_or_else(denied)?;
        Ok(EndStatus {
            policy_committed: end.committed,
            pending: end.owed.iter().cloned().collect(),
            receipts: end
                .received
                .iter()
                .cloned()
                .map(|owner| Receipt {
                    operation_id,
                    owner,
                })
                .collect(),
        })
    }
}
