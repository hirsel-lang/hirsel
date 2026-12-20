use std::panic::Location;
use std::sync::{Arc, Mutex, MutexGuard};

pub struct ProcessBudget {
    limit: u64,
    ledger: Mutex<Ledger>,
}

#[derive(Default)]
struct Ledger {
    reserved: u64,
    largest: u64,
    owner_largest: u64,
    peak: u64,
    owned: u64,
    peak_owned: u64,
    snapped: u64,
}

pub(crate) struct BudgetReport {
    pub reserved: u64,
    pub limit: u64,
    pub peak: u64,
    pub peak_owned: u64,
    pub largest: u64,
    pub owner_largest: u64,
}

impl ProcessBudget {
    pub(crate) fn host(limit: u64) -> Arc<Self> {
        Arc::new(Self {
            limit,
            ledger: Mutex::new(Ledger::default()),
        })
    }
    fn ledger(&self) -> MutexGuard<'_, Ledger> {
        self.ledger.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub(super) fn retain_owner(&self, bytes: u64) -> bool {
        let mut ledger = self.ledger();
        if bytes > self.limit.saturating_sub(ledger.reserved) {
            return false;
        }
        ledger.reserved += bytes;
        ledger.largest = ledger.largest.max(bytes);
        ledger.owner_largest = ledger.owner_largest.max(bytes);
        ledger.owned += bytes;
        Self::grew(&mut ledger);
        true
    }
    pub(super) fn release_owner(&self, bytes: u64) {
        let mut ledger = self.ledger();
        ledger.reserved = ledger
            .reserved
            .checked_sub(bytes)
            .expect("admitted owner releases its own bytes");
        ledger.owned = ledger
            .owned
            .checked_sub(bytes)
            .expect("named owner charge underflow");
    }
    fn grew(ledger: &mut Ledger) {
        if ledger.reserved <= ledger.peak {
            return;
        }
        ledger.peak = ledger.reserved;
        ledger.peak_owned = ledger.owned;
        if ledger.reserved >= ledger.snapped.saturating_add(sites::STEP) {
            ledger.snapped = ledger.reserved;
            sites::snapshot();
        }
    }
    /// Nonblocking: reject a new source snapshot instead of multiplying caps
    /// or waiting while holding another snapshot's allowance.
    #[track_caller]
    pub fn reserve(self: &Arc<Self>, bytes: u64) -> std::io::Result<MemoryReservation> {
        let site = Location::caller();
        let mut ledger = self.ledger();
        if bytes > self.limit.saturating_sub(ledger.reserved) {
            let used = ledger.reserved;
            // Formatting can allocate/free. Keep the allocator's ownership
            // table out of this budget lock's lifetime.
            drop(ledger);
            return Err(std::io::Error::other(format!(
                "process query allowance exhausted: {bytes} bytes requested with {used} of {} reserved",
                self.limit
            )));
        }
        ledger.reserved += bytes;
        ledger.largest = ledger.largest.max(bytes);
        sites::add(site, bytes);
        Self::grew(&mut ledger);
        Ok(MemoryReservation {
            budget: self.clone(),
            bytes,
            site,
        })
    }
    #[cfg(test)]
    pub(crate) fn free(&self) -> u64 {
        self.limit.saturating_sub(self.ledger().reserved)
    }
    pub(crate) fn report(&self) -> BudgetReport {
        let ledger = self.ledger();
        BudgetReport {
            peak: ledger.peak,
            peak_owned: ledger.peak_owned,
            reserved: ledger.reserved,
            limit: self.limit,
            largest: ledger.largest,
            owner_largest: ledger.owner_largest,
        }
    }
}

pub struct MemoryReservation {
    budget: Arc<ProcessBudget>,
    bytes: u64,
    site: &'static Location<'static>,
}

impl Drop for MemoryReservation {
    fn drop(&mut self) {
        let bytes = self.bytes;
        if bytes == 0 {
            return;
        }
        let mut ledger = self.budget.ledger();
        ledger.reserved -= bytes;
        sites::sub(self.site, bytes);
    }
}

pub(crate) mod sites {
    use std::panic::Location;
    use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering::Relaxed};
    pub(super) const STEP: u64 = 1 << 20;
    const SLOTS: usize = 1024;
    static KEYS: [AtomicPtr<Location<'static>>; SLOTS] =
        [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];
    static LIVE: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
    static OWN_PEAK: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
    static AT_PEAK: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
    fn slot(site: &'static Location<'static>) -> Option<usize> {
        let key = site as *const Location<'static> as *mut Location<'static>;
        let start = (key as usize >> 3) % SLOTS;
        (0..SLOTS).map(|n| (start + n) % SLOTS).find(|&at| {
            match KEYS[at].compare_exchange(std::ptr::null_mut(), key, Relaxed, Relaxed) {
                Ok(_) => true,
                Err(held) => held == key,
            }
        })
    }
    pub(super) fn add(site: &'static Location<'static>, bytes: u64) {
        if let Some(at) = slot(site).filter(|_| bytes != 0) {
            let live = LIVE[at].fetch_add(bytes, Relaxed) + bytes;
            OWN_PEAK[at].fetch_max(live, Relaxed);
        }
    }
    pub(super) fn sub(site: &'static Location<'static>, bytes: u64) {
        if let Some(at) = slot(site).filter(|_| bytes != 0) {
            LIVE[at].fetch_sub(bytes, Relaxed);
        }
    }
    pub(super) fn snapshot() {
        for at in 0..SLOTS {
            AT_PEAK[at].store(LIVE[at].load(Relaxed), Relaxed);
        }
    }
    pub fn each(floor: u64, mut visit: impl FnMut(&'static Location<'static>, u64, u64)) {
        for at in 0..SLOTS {
            let key = KEYS[at].load(Relaxed);
            let own = OWN_PEAK[at].load(Relaxed);
            if !key.is_null() && own >= floor {
                // SAFETY: keys are only ever `&'static Location` pointers.
                visit(unsafe { &*key }, AT_PEAK[at].load(Relaxed), own);
            }
        }
    }
}
