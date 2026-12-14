//! TLS-8's run-wide agreement exclusion. Ordinary agreements may share a value
//! with each other; a schedule excludes ordinary agreements and schedules on
//! its own side.
use crate::tls_kdf::Side;
use ring::digest;
use std::{
    collections::{BTreeSet, HashMap, VecDeque, hash_map::RandomState},
    hash::BuildHasher,
    sync::{Arc, Mutex},
};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

pub struct AgreementRegistry<Charge> {
    state: Mutex<State<Charge>>,
    /// Buckets fingerprints by a keyed hash, so a lookup's timing depends on
    /// no comparison of fingerprint bytes outside the constant-time ones.
    buckets: RandomState,
}

struct State<Charge> {
    next: u64,
    admitted: u64,
    /// Outstanding single-use shares, which can still request every use.
    shares: BTreeSet<u64>,
    /// Outstanding reusable keys, which can still request ordinary agreements.
    keys: BTreeSet<u64>,
    /// Both queues are in admission order, so their cuts never decrease and
    /// each retirement releases a prefix.
    ordinary: VecDeque<Entry<Charge>>,
    schedules: VecDeque<Entry<Charge>>,
    index: HashMap<u64, Vec<Holder>>,
    #[cfg(test)]
    visits: u64,
}

/// The charge lives until no ticket issued before this record's decision can
/// still request a use it excludes.
struct Entry<Charge> {
    admitted: u64,
    fingerprint: Option<Zeroizing<[u8; 32]>>,
    side: Option<Side>,
    cut: u64,
    charge: Charge,
}

/// The live records of one agreed value, by use.
struct Holder {
    fingerprint: Zeroizing<[u8; 32]>,
    live: [u64; 3],
}

const fn slot(side: Option<Side>) -> usize {
    match side {
        None => 0,
        Some(Side::Client) => 1,
        Some(Side::Server) => 2,
    }
}

impl Holder {
    fn excludes(&self, side: Option<Side>) -> bool {
        let [ordinary, client, server] = self.live;
        match side {
            None => client + server != 0,
            Some(Side::Client) => ordinary + client != 0,
            Some(Side::Server) => ordinary + server != 0,
        }
    }
}

/// Held by a single-use share and moved into its constructor at issue. The
/// charge of the share itself is separate and can be released at issue
/// without releasing the ticket's registry protection.
pub struct ShareTicket<Charge> {
    registry: Arc<AgreementRegistry<Charge>>,
    /// None for a share that arrived in a replaying unit: the sending unit's
    /// ticket counted it, so it takes no ordinal and holds no entry back.
    ordinal: Option<u64>,
}

/// Held by a reusable agreement key, which only ordinary agreements borrow.
pub struct KeyTicket<Charge> {
    registry: Arc<AgreementRegistry<Charge>>,
    ordinal: Option<u64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegistryVerdict {
    Accepted,
    Issued,
}

impl<Charge> Default for AgreementRegistry<Charge> {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                next: 0,
                admitted: 0,
                shares: BTreeSet::new(),
                keys: BTreeSet::new(),
                ordinary: VecDeque::new(),
                schedules: VecDeque::new(),
                index: HashMap::new(),
                #[cfg(test)]
                visits: 0,
            }),
            buckets: RandomState::new(),
        }
    }
}

impl<Charge> AgreementRegistry<Charge> {
    /// A share becomes visible only after key generation succeeds.
    pub fn new_share(self: &Arc<Self>) -> Option<ShareTicket<Charge>> {
        let ordinal = self.issue(|state| &mut state.shares)?;
        Some(ShareTicket {
            registry: self.clone(),
            ordinal: Some(ordinal),
        })
    }

    /// A reusable key is registered before its public key is disclosed.
    pub fn new_key(self: &Arc<Self>) -> Option<KeyTicket<Charge>> {
        let ordinal = self.issue(|state| &mut state.keys)?;
        Some(KeyTicket {
            registry: self.clone(),
            ordinal: Some(ordinal),
        })
    }

    /// The ticket of a share that arrives in a replaying unit.
    pub fn arrived_share(self: &Arc<Self>) -> ShareTicket<Charge> {
        ShareTicket {
            registry: self.clone(),
            ordinal: None,
        }
    }

    fn issue(&self, set: impl FnOnce(&mut State<Charge>) -> &mut BTreeSet<u64>) -> Option<u64> {
        let mut state = self.state.lock().unwrap();
        let ordinal = state.next;
        state.next = ordinal.checked_add(1)?;
        set(&mut state).insert(ordinal);
        Some(ordinal)
    }

    fn bucket(&self, fingerprint: &[u8; 32]) -> u64 {
        self.buckets.hash_one(fingerprint)
    }

    fn admit(
        &self,
        side: Option<Side>,
        shared: &[u8; 32],
        charge: &mut Option<Charge>,
    ) -> RegistryVerdict {
        let mut hash = digest::Context::new(&digest::SHA256);
        hash.update(b"hirsel agreement 1\0");
        hash.update(shared);
        let fingerprint: Zeroizing<[u8; 32]> =
            Zeroizing::new(hash.finish().as_ref().try_into().unwrap());
        let bucket = self.bucket(&fingerprint);
        let mut state = self.state.lock().unwrap();
        let state = &mut *state;
        let holders = state.index.entry(bucket).or_default();
        #[cfg(test)]
        {
            state.visits += holders.len() as u64;
        }
        let mut found = None;
        for (at, holder) in holders.iter().enumerate() {
            if bool::from(holder.fingerprint.ct_eq(&*fingerprint)) {
                found = Some(at);
            }
        }
        let holder = match found {
            Some(at) => &mut holders[at],
            None => {
                holders.push(Holder {
                    fingerprint: fingerprint.clone(),
                    live: [0; 3],
                });
                holders.last_mut().unwrap()
            }
        };
        if holder.excludes(side) {
            return RegistryVerdict::Issued;
        }
        holder.live[slot(side)] += 1;
        state.push(side, Some(fingerprint), charge);
        RegistryVerdict::Accepted
    }

    fn admit_replayed(
        &self,
        side: Option<Side>,
        verdict: RegistryVerdict,
        charge: &mut Option<Charge>,
    ) -> RegistryVerdict {
        if verdict == RegistryVerdict::Accepted {
            self.state.lock().unwrap().push(side, None, charge);
        }
        verdict
    }

    /// Ends a ticket, if it had one, and gives the charges of the records no
    /// remaining ticket is relevant to, in admission order: the caller
    /// releases them after the lock.
    fn retire(&self, ended: Option<(u64, bool)>) -> Vec<Charge> {
        let mut state = self.state.lock().unwrap();
        if let Some((ordinal, key)) = ended {
            if key {
                state.keys.remove(&ordinal);
            } else {
                state.shares.remove(&ordinal);
            }
        }
        let share = state.shares.first().copied();
        let any = match (share, state.keys.first().copied()) {
            (Some(share), Some(key)) => Some(share.min(key)),
            (share, key) => share.or(key),
        };
        let mut ordinary = state.prefix(true, share).into_iter().peekable();
        let mut schedules = state.prefix(false, any).into_iter().peekable();
        let mut released = Vec::new();
        loop {
            let next = match (ordinary.peek(), schedules.peek()) {
                (Some(a), Some(b)) if a.admitted < b.admitted => ordinary.next(),
                (_, Some(_)) => schedules.next(),
                (Some(_), None) => ordinary.next(),
                (None, None) => break,
            };
            let entry = next.unwrap();
            if let Some(fingerprint) = &entry.fingerprint {
                let bucket = self.bucket(fingerprint);
                state.forget(bucket, fingerprint, entry.side);
            }
            released.push(entry.charge);
        }
        released
    }
}

impl<Charge> State<Charge> {
    fn push(
        &mut self,
        side: Option<Side>,
        fingerprint: Option<Zeroizing<[u8; 32]>>,
        charge: &mut Option<Charge>,
    ) {
        let entry = Entry {
            admitted: self.admitted,
            fingerprint,
            side,
            cut: self.next,
            charge: charge.take().expect("a registry charge to admit"),
        };
        self.admitted += 1;
        match side {
            None => self.ordinary.push_back(entry),
            Some(_) => self.schedules.push_back(entry),
        }
    }

    /// A record retires once the oldest relevant ticket was issued at or
    /// after its decision.
    fn prefix(&mut self, ordinary: bool, oldest: Option<u64>) -> Vec<Entry<Charge>> {
        let queue = if ordinary {
            &mut self.ordinary
        } else {
            &mut self.schedules
        };
        let end = queue
            .iter()
            .take_while(|entry| oldest.is_none_or(|id| id >= entry.cut))
            .count();
        let retired = queue.drain(..end).collect();
        #[cfg(test)]
        {
            self.visits += end as u64 + 1;
        }
        retired
    }

    fn forget(&mut self, bucket: u64, fingerprint: &[u8; 32], side: Option<Side>) {
        let holders = self.index.get_mut(&bucket).expect("an indexed record");
        let at = holders
            .iter()
            .position(|holder| bool::from(holder.fingerprint.ct_eq(fingerprint)))
            .expect("an indexed record");
        holders[at].live[slot(side)] -= 1;
        if holders[at].live == [0; 3] {
            holders.swap_remove(at);
            if holders.is_empty() {
                self.index.remove(&bucket);
            }
        }
    }
}

impl<Charge> ShareTicket<Charge> {
    /// A `side` of None (`secret.agree`) is an ordinary agreement.
    pub fn resolve(self, side: Option<Side>, shared: &[u8; 32], charge: Charge) -> RegistryVerdict {
        self.admit(side, shared, &mut Some(charge))
    }

    /// `resolve`, keeping the ticket, which its holder retires later, and
    /// taking the charge only into an entry it admits.
    pub fn admit(
        &self,
        side: Option<Side>,
        shared: &[u8; 32],
        charge: &mut Option<Charge>,
    ) -> RegistryVerdict {
        self.registry.admit(side, shared, charge)
    }

    /// Replay has the recorded verdict. A replayed admission still lives
    /// until its last relevant ticket ends, even when the key is opaque.
    /// The holder keeps the ticket and retires it later; the charge goes
    /// only into an entry the verdict admits.
    pub fn admit_replayed(
        &self,
        side: Option<Side>,
        verdict: RegistryVerdict,
        charge: &mut Option<Charge>,
    ) -> RegistryVerdict {
        self.registry.admit_replayed(side, verdict, charge)
    }

    /// Drop the ticket, and give the charges of the entries its drop
    /// retires: the caller releases them.
    pub fn retire(mut self) -> Vec<Charge> {
        self.retired()
    }

    fn retired(&mut self) -> Vec<Charge> {
        match self.ordinal.take() {
            Some(ordinal) => self.registry.retire(Some((ordinal, false))),
            None => Vec::new(),
        }
    }
}

impl<Charge> KeyTicket<Charge> {
    /// A borrowed ordinary agreement. The key survives it, so its completion
    /// gives the charges it retires, including this agreement's own when no
    /// earlier single-use share is outstanding: the caller releases them.
    pub fn agree(
        &self,
        shared: &[u8; 32],
        charge: &mut Option<Charge>,
    ) -> (RegistryVerdict, Vec<Charge>) {
        let verdict = self.registry.admit(None, shared, charge);
        let released = match verdict {
            RegistryVerdict::Accepted => self.registry.retire(None),
            RegistryVerdict::Issued => Vec::new(),
        };
        (verdict, released)
    }

    /// Drop the key's ticket, and give the charges its drop retires.
    pub fn retire(mut self) -> Vec<Charge> {
        self.retired()
    }

    fn retired(&mut self) -> Vec<Charge> {
        match self.ordinal.take() {
            Some(ordinal) => self.registry.retire(Some((ordinal, true))),
            None => Vec::new(),
        }
    }
}

impl<Charge> Drop for ShareTicket<Charge> {
    fn drop(&mut self) {
        // A refund can notify another unit. Only the registry owns its lock.
        drop(self.retired());
    }
}

impl<Charge> Drop for KeyTicket<Charge> {
    fn drop(&mut self) {
        drop(self.retired());
    }
}

#[cfg(test)]
mod tests;
