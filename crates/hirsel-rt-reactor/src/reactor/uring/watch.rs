use super::{COMPLETION_READY, INTEREST, Uring, WAKE};
use crate::ready::{Event, Ready};
use io_uring::{cqueue, opcode, squeue, types};
use std::{
    collections::{HashMap, VecDeque},
    io,
    os::fd::{AsRawFd, OwnedFd},
    sync::{Arc, MutexGuard},
};

pub(super) const REMOVE: u64 = 1 << 62;

fn is_ring_event(tag: u64) -> bool {
    tag == COMPLETION_READY
}

pub(in crate::reactor) struct Watch {
    pub(in crate::reactor) fd: Arc<OwnedFd>,
    interest: u32,
    id: u64,
}

enum Work {
    Remove(u64),
    Replace(u64, u64),
}

/// Retired poll ids for one tag. A socket removal almost always retires a
/// single poll id, so the common case avoids a per-tag heap allocation.
enum RetiredIds {
    One(u64),
    Many(Vec<u64>),
}

impl RetiredIds {
    fn as_slice(&self) -> &[u64] {
        match self {
            Self::One(id) => std::slice::from_ref(id),
            Self::Many(ids) => ids.as_slice(),
        }
    }

    fn insert(&mut self, id: u64) {
        match self {
            Self::One(existing) if *existing == id => {}
            Self::One(existing) => *self = Self::Many(vec![*existing, id]),
            Self::Many(ids) => {
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
        }
    }

    fn remove(&mut self, id: u64) -> bool {
        match self {
            Self::One(existing) => *existing == id,
            Self::Many(ids) => {
                ids.retain(|&existing| existing != id);
                ids.is_empty()
            }
        }
    }
}

#[derive(Default)]
pub(in crate::reactor) struct Watches {
    live: HashMap<u64, Watch>,
    ids: HashMap<u64, u64>,
    retired: HashMap<u64, RetiredIds>,
    work: VecDeque<Work>,
    rechecks: VecDeque<u64>,
    wake: bool,
    last_dropped: u32,
    next: u64,
    #[cfg(test)]
    pub(in crate::reactor) retried: usize,
}

impl Watches {
    pub(in crate::reactor) fn get(&self, tag: &u64) -> Option<&Watch> {
        self.live.get(tag)
    }

    pub(super) fn is_live_empty(&self) -> bool {
        self.live.is_empty()
    }

    fn id(&mut self, tag: u64) -> io::Result<u64> {
        let id = self.next + 1;
        if id == super::recv::RECV {
            return Err(io::Error::from_raw_os_error(libc::ENOSPC));
        }
        self.next = id;
        self.ids.insert(id, tag);
        Ok(id)
    }

    fn is_current(&self, tag: u64, id: u64) -> bool {
        self.live.get(&tag).is_some_and(|watch| watch.id == id)
    }

    /// Whether `id` is no longer a live watch: either already forgotten or
    /// retired. Returns `(stale, final_completion)` so the caller knows whether
    /// to call `forget(id)` after consuming the CQE.
    pub(super) fn stale_completion(&self, id: u64, flags: u32) -> (bool, bool) {
        match self.ids.get(&id) {
            None => (true, false),
            Some(&tag) if !self.is_current(tag, id) => (true, !cqueue::more(flags)),
            Some(_) => (false, false),
        }
    }

    pub(super) fn forget(&mut self, id: u64) {
        if let Some(tag) = self.ids.remove(&id)
            && let Some(retired) = self.retired.get_mut(&tag)
            && retired.remove(id)
        {
            self.retired.remove(&tag);
        }
    }

    fn retire(&mut self, tag: u64, id: u64) {
        match self.retired.get_mut(&tag) {
            Some(retired) => retired.insert(id),
            None => {
                self.retired.insert(tag, RetiredIds::One(id));
            }
        }
    }

    #[cfg(test)]
    pub(in crate::reactor) fn retained_state(
        &self,
    ) -> (usize, usize, usize, usize, usize, usize, usize) {
        (
            self.live.len(),
            self.ids.len(),
            self.retired.len(),
            self.work.len(),
            self.live.capacity(),
            self.ids.capacity(),
            self.retired.capacity(),
        )
    }

    pub(super) fn maybe_shrink(&mut self) -> bool {
        const SHRINK_FLOOR: usize = 64;
        let mut shrank_empty = false;
        if self.live.capacity() > SHRINK_FLOOR && self.live.len() <= self.live.capacity() / 4 {
            if self.live.is_empty() {
                self.live.shrink_to_fit();
                shrank_empty = true;
            } else {
                self.live.shrink_to(self.live.len().max(16));
            }
        }
        if self.ids.capacity() > SHRINK_FLOOR && self.ids.len() <= self.ids.capacity() / 4 {
            if self.ids.is_empty() {
                self.ids.shrink_to_fit();
                shrank_empty = true;
            } else {
                self.ids.shrink_to(self.ids.len().max(16));
            }
        }
        if self.retired.capacity() > SHRINK_FLOOR
            && self.retired.len() <= self.retired.capacity() / 4
        {
            if self.retired.is_empty() {
                self.retired.shrink_to_fit();
                shrank_empty = true;
            } else {
                self.retired.shrink_to(self.retired.len().max(16));
            }
        }
        if self.work.is_empty() && self.work.capacity() > SHRINK_FLOOR {
            self.work.shrink_to_fit();
            shrank_empty = true;
        }
        if self.rechecks.is_empty() && self.rechecks.capacity() > SHRINK_FLOOR {
            self.rechecks.shrink_to_fit();
            shrank_empty = true;
        }
        shrank_empty
    }

    pub(super) fn removed(&mut self, id: u64, result: i32) -> io::Result<()> {
        let Some(&tag) = self.ids.get(&id) else {
            return Ok(());
        };
        if self.is_current(tag, id) {
            return Ok(());
        }
        if result == 0 || result == -libc::ENOENT {
            self.forget(id);
        } else if result == -libc::EALREADY {
            // The request's task work can post F_MORE and keep the poll live.
            self.work.push_back(Work::Remove(id));
            #[cfg(test)]
            {
                self.retried += 1;
            }
        } else {
            return Err(io::Error::from_raw_os_error(-result));
        }
        Ok(())
    }

    pub(super) fn polled(&mut self, ring: &Uring, cqe: cqueue::Entry) -> io::Result<Option<u64>> {
        let id = cqe.user_data();
        let Some(&tag) = self.ids.get(&id) else {
            return Ok(None);
        };
        if is_ring_event(tag) && cqe.result() > 0 && self.is_current(tag, id) {
            super::super::sys::reset(&self.live[&tag].fd);
        }
        if !cqueue::more(cqe.flags()) {
            if self.is_current(tag, id) {
                let next = self.id(tag)?;
                let watch = self.live.get_mut(&tag).unwrap();
                watch.id = next;
                ring.arm(tag, watch);
            }
            self.forget(id);
        }
        Ok(Some(tag))
    }

    pub(super) fn due(&self) -> bool {
        self.wake || !self.work.is_empty() || !self.rechecks.is_empty()
    }

    pub(super) fn recheck(&mut self, out: &mut [Event]) -> usize {
        let mut n = 0;
        if let Some(event) = out.first_mut()
            && std::mem::take(&mut self.wake)
        {
            *event = Event::new(WAKE, Ready::READABLE);
            n = 1;
        }
        for _ in n..out.len() {
            let Some(tag) = self.rechecks.pop_front() else {
                break;
            };
            if !is_ring_event(tag) && self.live.contains_key(&tag) {
                out[n] = Event::new(tag, Ready::READABLE | Ready::WRITABLE);
                n += 1;
            }
        }
        n
    }

    pub(super) fn recover_if_dropped(&mut self, dropped: u32) {
        if self.last_dropped != dropped {
            self.recover(dropped);
        }
    }

    #[cold]
    fn recover(&mut self, dropped: u32) {
        self.last_dropped = dropped;
        self.wake = true;
        self.work.clear();
        self.work.extend(
            self.retired
                .values()
                .flat_map(|retired| retired.as_slice().iter().copied())
                .map(Work::Remove),
        );
        self.work.extend(
            self.live
                .iter()
                .map(|(&tag, watch)| Work::Replace(tag, watch.id)),
        );
        self.rechecks.clear();
        self.rechecks.extend(self.live.keys().copied());
    }

    pub(in crate::reactor) fn submit_recovery(&mut self, ring: &Uring) -> io::Result<bool> {
        let mut left = ring.plan.sq_entries;
        while let Some(work) = self.work.front() {
            if left == 0 || left == 1 && matches!(work, Work::Replace(..)) {
                break;
            }
            match self.work.pop_front().unwrap() {
                Work::Remove(id) => {
                    if self.ids.contains_key(&id) {
                        ring.push(Uring::poll_remove(id), None);
                        left -= 1;
                    }
                }
                Work::Replace(tag, old) => {
                    if self.is_current(tag, old) {
                        let id = self.id(tag)?;
                        self.retire(tag, old);
                        let watch = self.live.get_mut(&tag).unwrap();
                        watch.id = id;
                        ring.push(Uring::poll_remove(old), None);
                        ring.arm(tag, watch);
                        left -= 2;
                    }
                }
            }
        }
        Ok(self.due())
    }
}

impl Uring {
    pub(in crate::reactor) fn watches(&self) -> MutexGuard<'_, Watches> {
        self.watched.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn arm(&self, tag: u64, watch: &Watch) {
        // Linux removes a poll from an io_uring-signalled eventfd's wait queue.
        // A one-shot CQE makes the owner rearm after draining the eventfd.
        let entry = opcode::PollAdd::new(types::Fd(watch.fd.as_raw_fd()), watch.interest)
            .multi(!is_ring_event(tag))
            .build()
            .user_data(watch.id);
        self.push(entry, Some(watch.fd.clone()));
    }

    fn poll_remove(id: u64) -> squeue::Entry {
        opcode::PollRemove::new(id).build().user_data(id | REMOVE)
    }

    pub(in crate::reactor) fn add(&self, tag: u64, fd: Arc<OwnedFd>) -> io::Result<()> {
        let mut watches = self.watches();
        let id = watches.id(tag)?;
        let interest = if is_ring_event(tag) {
            Ready::READABLE.poll_mask()
        } else {
            INTEREST
        };
        let watch = Watch { fd, interest, id };
        self.arm(tag, &watch);
        let previous = watches.live.insert(tag, watch);
        debug_assert!(previous.is_none());
        Ok(())
    }

    pub(in crate::reactor) fn set_interest(&self, tag: u64, interest: u32) {
        let mut watches = self.watches();
        if let Some(watch) = watches.live.get_mut(&tag)
            && watch.interest != interest
        {
            watch.interest = interest;
            let id = watch.id;
            watches.work.push_back(Work::Replace(tag, id));
        }
    }

    pub(in crate::reactor) fn remove(&self, tag: u64) -> bool {
        let mut watches = self.watches();
        if let Some(watch) = watches.live.remove(&tag) {
            watches.retire(tag, watch.id);
        }
        let Some(retired) = watches.retired.get(&tag) else {
            return false;
        };
        for &id in retired.as_slice() {
            self.push(Self::poll_remove(id), None);
        }
        true
    }

    pub(in crate::reactor) fn recover_watches(&self) {
        let dropped = self.ring.dropped();
        self.watches().recover(dropped);
    }
}
