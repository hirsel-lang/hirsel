//! `WorldSimNet`-backed members, lent writers, and TX timestamp completions inside `SharedReceive`.
//!
//! Compiled strictly under `#[cfg(feature = "sim-world")]`.
use super::*;
use hirsel_core_net::tcp_options::{RxStamp, TxStamp};
use hirsel_rt_kernel::sim_hooks::{self, SimObjectId, SimSharedSent, SimSharedTaken};
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

pub(super) type SimSets = Rc<RefCell<BTreeSet<u64>>>;

pub(super) struct SimShared {
    set_id: Option<SimObjectId>,
    ordinal: u64,
    sets: SimSets,
}

impl SimShared {
    pub(super) fn new(ordinal: u64, sets: SimSets) -> Self {
        Self {
            set_id: None,
            ordinal,
            sets,
        }
    }

    fn ensure_open(&mut self) -> SimObjectId {
        *self.set_id.get_or_insert_with(|| {
            self.sets.borrow_mut().insert(self.ordinal);
            #[expect(clippy::expect_used, reason = "shared receive is opened by a task")]
            let readies = hirsel_rt_kernel::tasks::run_readies()
                .expect("a shared receive is opened by a task");
            sim_hooks::net_shared_open(&readies)
        })
    }

    pub(super) fn pending(&self) -> bool {
        self.set_id.is_some_and(sim_hooks::net_shared_pending)
    }

    pub(super) fn add_member(
        &mut self,
        sock_id: SimObjectId,
        key: u64,
        credit: Option<u64>,
    ) -> Result<(), IoError> {
        let set_id = self.ensure_open();
        sim_hooks::net_shared_add_member(set_id, sock_id, key, credit)
    }

    pub(super) fn credit(&self, key: u64, credit: u64) {
        if let Some(set_id) = self.set_id {
            sim_hooks::net_shared_credit(set_id, key, credit);
        }
    }

    pub(super) fn remove_member(&self, sock_id: SimObjectId, key: u64) {
        if let Some(set_id) = self.set_id {
            sim_hooks::net_shared_remove_member(set_id, sock_id, key);
        }
    }

    pub(super) fn take(
        &self,
        out: &mut [u8],
        stamped: bool,
    ) -> Option<(SharedTaken, Option<RxStamp>)> {
        let set_id = self.set_id?;
        let taken = sim_hooks::net_shared_take(set_id, out, stamped)?;
        Some(match taken {
            SimSharedTaken::Bytes { key, len, stamp } => (SharedTaken::Bytes { key, len }, stamp),
            SimSharedTaken::Ended { key } => (SharedTaken::Ended { key }, None),
            SimSharedTaken::Failed { key, error } => (
                SharedTaken::Failed {
                    key,
                    errno: pack(Outcome {
                        error,
                        ..Outcome::default()
                    }) as i32,
                },
                None,
            ),
        })
    }

    pub(super) fn add_writer(&mut self, sock_id: SimObjectId, key: u64) -> Result<bool, IoError> {
        let set_id = self.ensure_open();
        sim_hooks::net_shared_add_writer(set_id, sock_id, key)
    }

    pub(super) fn remove_writer(&self, sock_id: SimObjectId, key: u64) {
        if let Some(set_id) = self.set_id {
            sim_hooks::net_shared_remove_writer(set_id, sock_id, key);
        }
    }

    pub(super) fn send(
        &self,
        sock_id: SimObjectId,
        key: u64,
        prefix: &[u8],
        tail: &[u8],
        stamped: bool,
    ) -> SimSharedSent {
        let Some(set_id) = self.set_id else {
            return SimSharedSent::Failed(IoError { tag: 5, code: 0 });
        };
        sim_hooks::net_shared_send(set_id, sock_id, key, prefix, tail, stamped)
    }

    pub(super) fn writable(&self) -> Option<u64> {
        sim_hooks::net_shared_writable(self.set_id?)
    }

    pub(super) fn tx_stamp(&self) -> Option<TxStamp> {
        sim_hooks::net_shared_tx_stamp(self.set_id?)
    }

    pub(super) fn tx_stamps_dropped(&self) -> u64 {
        self.set_id
            .map_or(0, sim_hooks::net_shared_tx_stamps_dropped)
    }

    pub(super) fn close(&mut self) {
        if let Some(set_id) = self.set_id.take() {
            self.sets.borrow_mut().remove(&self.ordinal);
            sim_hooks::net_shared_close(set_id);
        }
    }
}
