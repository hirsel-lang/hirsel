use std::sync::{Arc, Mutex, MutexGuard};

pub(crate) struct ProcessBudget {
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
    pub(crate) fn retain_owner(&self, bytes: u64) -> bool {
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
