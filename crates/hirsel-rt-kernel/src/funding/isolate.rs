//! An isolate's cause cell is a frame-like charge on the context's limit until a
//! caught failure keeps it; only then does it become a record of its own.
use super::{Capacity, Cell, Funding, Payer};
/// A FAIL-16 cause cell: an ordinary isolate and a prepared reserve charge the
/// same logical cell.
pub const ISOLATE_CELL: u64 = hirsel_core_layout::charge::CAUSE_CELL;

impl Payer {
    /// Hand a reservation's record over to the scope it leads to, returning the
    /// cell's charge with it. The record is its own root until this handover
    /// and its cell is its only charge, so the charge goes back to the record's
    /// balance and the merge hands it to the live limit together with the unused
    /// bytes (MEM-20), whichever task drops the cell: never to the inbox of the
    /// task that reserved it, which may have ended.
    #[inline(never)]
    fn finish_reserved(self, charge: u64) {
        let d = self.domain();
        let (bound_domain, unit_key, task) = crate::worker_tls::settle_snapshot();
        let local = bound_domain == self.slot().domain.as_ptr().cast()
            || d.owner == crate::unit::funding_owner_from_key(crate::unit::UnitKey(unit_key));
        if local && d.handles.get() != 0 {
            let running = if task.is_null() {
                0
            } else {
                // SAFETY: the worker pins the current task through this lookup.
                unsafe { (*task.cast::<crate::tasks::running::RunningTask>()).id }
            };
            if !self.finish_private_leaf(charge, running) {
                self.finish_reserved_local(charge);
            }
        } else {
            self.remote_finish_reserved(charge);
        }
    }

    /// A private rank-zero leaf loses a union with its live parent, then
    /// immediately loses its only pin. Fold those operations together only
    /// when this task can credit the parent now. A local Unit alone is not
    /// enough: another task's refund must wait for its next event.
    #[inline]
    fn finish_private_leaf(self, charge: u64, running: u64) -> bool {
        // SAFETY: the cell pins its private slot and the lexical edge pins
        // the parent. Both are expanded and this Unit owns their routing.
        unsafe {
            let state = self.slot().state_expanded();
            let leaf = &*state.links.get();
            let Some(parent) = leaf.live.parent else {
                return false;
            };
            let record = &mut *self.local();
            let target = parent.slot().state_expanded();
            let root = &*target.links.get();
            if record.outstanding != charge
                || record.available != 0
                || leaf.parent.is_some()
                || leaf.rank != 0
                || leaf.refs != 1
                || leaf.live.owner != running
                || root.parent.is_some()
                || root.live.owner != running
                || root.refs <= 1
                || state.has_cells.get()
                || (*state.children.get()).is_some()
                // Even with an empty loser, unite follows the winner's queue.
                || !(*state.queue.get()).is_empty()
                || !(*target.queue.get()).is_empty()
            {
                return false;
            }

            // As in merge, a tie raises the parent's rank. Retaining the
            // winner and releasing the new union edge cancel, leaving only
            // the lexical pin to release. Another pin keeps the parent live.
            record.available = charge;
            record.outstanding = 0;
            let available = (*parent.local()).available;
            #[cfg(any(
                feature = "prof",
                feature = "charge-observation",
                feature = "unit-check"
            ))]
            parent.observe(available);
            (*target.links.get()).rank = root.rank.max(1);
            (*parent.local()).available = available.wrapping_add(charge);
            #[cfg(any(
                feature = "prof",
                feature = "charge-observation",
                feature = "unit-check"
            ))]
            parent
                .domain()
                .operations
                .forward(parent.local().addr(), parent.local().addr());
            (*target.links.get()).refs -= 1;
            Funding::recycle_scope(self, leaf.live.inbox);
        }
        true
    }

    pub(super) fn finish_reserved_local(self, charge: u64) {
        // SAFETY: the cell owns this unmerged record; no other handle charges it.
        unsafe {
            let r = &mut *self.local();
            debug_assert!((*self.links()).parent.is_none() && r.outstanding == charge);
            r.available += charge;
            r.outstanding = 0;
        }
        let funding = Funding {
            payer: Cell::new(self),
        };
        // The hand-over merges the record or leaves a prepaid queue pin for
        // the recipient. The reservation cell releases its own pin in either case.
        // SAFETY: this cell owns the private reservation through the handover.
        unsafe { funding.end() };
        funding.payer.get().forest().release(self);
        std::mem::forget(funding);
    }
}

impl Funding {
    /// Reserve an isolate cell: debit it from the context's current limit, as a
    /// frame admission is, without replacing the scope or making a record. The
    /// isolate is LIFO within the activation that holds this scope, so the
    /// charge goes back with `isolate_refund` or becomes a record with
    /// `isolate_keep` while the same logical scope is current.
    #[inline(always)]
    pub(crate) fn isolate_reserve(&mut self) -> Result<(), Capacity> {
        self.debit_scope(ISOLATE_CELL)
    }

    /// Return an unused isolate cell to the current limit. The context's
    /// record is canonical here: a merge that let a nested scope's record lead
    /// moved this scope's balance into it, so the cell comes back to the same
    /// logical limit it left.
    #[inline(always)]
    pub(crate) fn isolate_refund(&self) {
        // SAFETY: the task exclusively owns its live canonical context record.
        unsafe {
            let r = &mut *self.raw_local();
            #[cfg(any(
                feature = "prof",
                feature = "charge-observation",
                feature = "unit-check"
            ))]
            self.payer.get().observe(r.available);
            r.available = r.available.wrapping_add(ISOLATE_CELL);
        }
    }

    /// Give a caught failure's reserved cell a record of its own: a child of
    /// the current limit holding the cell's charge, which may outlive the scope
    /// (a replacement cell lives until the task's Context drops). The record
    /// pins its parent and finishes through `Payer::finish_reserved`, which
    /// merges it back into the live limit whichever task drops the cell.
    pub(crate) fn isolate_keep(&mut self) -> (Payer, fn(Payer, u64)) {
        let parent = self.payer.get();
        // SAFETY: the task owns the canonical record and its domain's forest.
        unsafe {
            let source = (*parent.links()).live;
            let live = super::Live {
                owner: source.owner,
                inbox: source.inbox,
                capacity: ISOLATE_CELL,
                parent: Some(parent),
            };
            let domain = parent.0.as_ref().domain;
            let forest = &mut *domain.as_ref().expanded().forest.get();
            forest.retain(parent);
            let payer = forest.take(domain, live);
            let record = &mut *payer.local();
            record.available = 0;
            record.outstanding = ISOLATE_CELL;
            (payer, Payer::finish_reserved)
        }
    }
}
