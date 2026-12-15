//! Loader-owned references carried by guest words. Host RawCode and CauseDataRef
//! own their own counts. A normal guest drop or transfer removes its count here.
//!
//! Loaded literals, which a failure diagnostic carries, are counted in a fixed
//! lock-free ledger: materializing one and recording it as a `Fail` message
//! neither locks, allocates nor frees. Only more distinct literal owners live
//! at once than the ledger holds fall back to the generation's map.
use crate::cause_data::CauseData;
use crate::code::ops;

use std::{
    collections::BTreeMap,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub enum Owner {
    Code,
    Slot,
    Literal,
}

type Owners = Mutex<BTreeMap<(Owner, usize), usize>>;

trait References: Send + Sync {
    fn acquire(&self, key: (Owner, usize));
    fn transfer(&self, key: (Owner, usize));
    fn park(&mut self);
    fn release_stopped(&mut self);
}

/// Distinct literal owners a generation counts without its map.
const LITERAL_SLOTS: usize = 64;
/// A ledger word is `owner >> 3` above these bits and its live count below;
/// zero is a free slot.
const COUNT_BITS: u32 = 19;
const COUNT_MAX: u64 = (1 << COUNT_BITS) - 1;

/// One literal owner's ledger key: its eight-byte-aligned address, when it fits.
fn literal_key(address: usize) -> Option<u64> {
    let key = (address as u64) >> 3;
    (address % 8 == 0 && key != 0 && key < 1 << (64 - COUNT_BITS)).then_some(key)
}

pub(crate) struct GuestOwners {
    map: OnceLock<Box<dyn References>>,
    literals: [AtomicU64; LITERAL_SLOTS],
}

impl GuestOwners {
    pub const fn new() -> Self {
        Self {
            map: OnceLock::new(),
            literals: [const { AtomicU64::new(0) }; LITERAL_SLOTS],
        }
    }

    pub fn park(&mut self) {
        if let Some(owners) = self.map.get_mut() {
            owners.park();
        }
    }

    pub fn release_stopped(&mut self) {
        for slot in &mut self.literals {
            let word = std::mem::take(slot.get_mut());
            let owner = std::ptr::with_exposed_provenance::<CauseData>(
                ((word >> COUNT_BITS) << 3) as usize,
            );
            for _ in 0..word & COUNT_MAX {
                // SAFETY: each count is a reference retained by a stopped guest
                // word; the generation has no worker or admitted ABI call left.
                unsafe { CauseData::release(owner) };
            }
        }
        if let Some(owners) = self.map.get_mut() {
            owners.release_stopped();
        }
    }

    /// Count one more guest reference to a literal owner in the ledger.
    fn acquire_literal(&self, address: usize) -> bool {
        let Some(key) = literal_key(address) else {
            return false;
        };
        let more = |word: u64| (word >> COUNT_BITS == key && word & COUNT_MAX < COUNT_MAX);
        let counted = self.literals.iter().any(|slot| {
            slot.fetch_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                more(word).then_some(word + 1)
            })
            .is_ok()
        });
        counted
            || self.literals.iter().any(|slot| {
                slot.compare_exchange(
                    0,
                    key << COUNT_BITS | 1,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                )
                .is_ok()
            })
    }

    /// Remove one guest reference to a literal owner the ledger counts.
    fn transfer_literal(&self, address: usize) -> bool {
        let Some(key) = literal_key(address) else {
            return false;
        };
        self.literals.iter().any(|slot| {
            slot.fetch_update(Ordering::AcqRel, Ordering::Acquire, |word| {
                (word >> COUNT_BITS == key && word & COUNT_MAX != 0)
                    .then(|| if word & COUNT_MAX == 1 { 0 } else { word - 1 })
            })
            .is_ok()
        })
    }
}

impl References for Owners {
    fn acquire(&self, key: (Owner, usize)) {
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        *self
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .entry(key)
            .or_default() += 1;
    }

    fn transfer(&self, key: (Owner, usize)) {
        #[cfg(feature = "unit-check")]
        crate::lock_count::note();
        let mut owners = self
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(count) = owners.get_mut(&key) {
            *count -= 1;
            if *count == 0 {
                owners.remove(&key);
            }
        }
    }

    fn park(&mut self) {
        let owners = self
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if owners.is_empty() {
            *owners = BTreeMap::new();
        }
    }

    fn release_stopped(&mut self) {
        for ((owner, address), count) in std::mem::take(
            self.get_mut()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        ) {
            let pointer = std::ptr::with_exposed_provenance_mut(address);
            for _ in 0..count {
                // SAFETY: each entry owns a reference retained by the guest.
                // The generation has no worker or admitted ABI call left.
                unsafe {
                    match owner {
                        #[expect(clippy::unwrap_used, reason = "entries follow ops installation")]
                        Owner::Code => (ops().unwrap().code_drop)(pointer),
                        #[expect(clippy::unwrap_used, reason = "entries follow ops installation")]
                        Owner::Slot => (ops().unwrap().slot_drop)(pointer),
                        Owner::Literal => CauseData::release(pointer.cast()),
                    }
                }
            }
        }
    }
}

impl Owner {
    /// # Safety
    /// A non-null pointer transfers a live guest reference of the indicated kind.
    pub unsafe fn acquire<T>(self, p: *const T) {
        if !p.is_null()
            && let Some(generation) = crate::execution::Generation::current()
        {
            let guests = &generation.guest_owners;
            let address = p.expose_provenance();
            if self == Self::Literal && guests.acquire_literal(address) {
                return;
            }
            let owners = guests.map.get_or_init(|| Box::<Owners>::default());
            owners.acquire((self, address));
        }
    }

    pub fn transfer<T>(self, p: *const T) {
        let Some(guests) = crate::execution::Generation::current().map(|g| &g.guest_owners) else {
            return;
        };
        if self == Self::Literal && guests.transfer_literal(p.addr()) {
            return;
        }
        if let Some(owners) = guests.map.get() {
            owners.transfer((self, p.addr()));
        }
    }
}
