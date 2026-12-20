mod budget;
pub(crate) use budget::sites;
pub use budget::{MemoryReservation, ProcessBudget};
use std::sync::{Arc, OnceLock};
mod owners;
pub use owners::Owner;
pub(crate) use owners::{
    allocated, allocator_installed, before_alloc, deallocated, listed, oracle, oracle_on,
    reallocated,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OwnerKind {
    Ledger,
}

static HOST: OnceLock<(Arc<ProcessBudget>, u64)> = OnceLock::new();
pub fn host_budget() -> (&'static Arc<ProcessBudget>, u64) {
    let (budget, cap) = HOST.get_or_init(|| {
        let cap = std::env::var("HIRSEL_MEMORY_LIMIT")
            .ok()
            .and_then(|text| crate::parse_limit(text.as_bytes()))
            .unwrap_or(crate::DEFAULT_LIMIT);
        let limit = cap.saturating_sub(cap / 4);
        (ProcessBudget::host(limit), cap)
    });
    (budget, *cap)
}
