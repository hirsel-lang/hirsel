//! Lock-free queue operations on a Unit's arrival `Port`.
use super::{Arrival, ArrivalRef, Body, Chain, ConnCore, DEAD, FORWARD, Port, WAITING, marker};
use std::{collections::VecDeque, ptr, sync::atomic::Ordering};

impl Port {
    #[inline(always)]
    pub(super) fn publish_arrival_direct(&self, a: ArrivalRef, owner_takes: bool) {
        let a = a.into_raw();
        // A parked publisher can see the same head address after a pop and
        // reuse. Links follow the live node at that address.
        a.expose_provenance();
        // An empty port is the common ready handoff. Try the publish
        // directly so a sender does not first ask for a shared copy.
        let mut h = ptr::null_mut();
        loop {
            if h == FORWARD {
                // SAFETY: `fwd` is stored before FORWARD and never changes after.
                let f = unsafe { &*self.fwd.load(Ordering::Acquire) };
                // SAFETY: publish still owns the node.
                let a = unsafe { ArrivalRef::from_raw(a) };
                if a.body.forwarded() {
                    f.publish_arrival_direct(a, false);
                }
                return;
            }
            if h == DEAD {
                // SAFETY: as above.
                drop(unsafe { ArrivalRef::from_raw(a) });
                return;
            }
            // SAFETY: `a` is not yet visible to any other thread.
            unsafe {
                (*a).next = if h == WAITING {
                    ptr::null_mut()
                } else {
                    ptr::with_exposed_provenance_mut(h.addr())
                };
            }
            match self
                .head
                .compare_exchange(h, a, Ordering::AcqRel, Ordering::Acquire)
            {
                Ok(_) => {
                    if h == WAITING {
                        let sender = crate::unit::current_key();
                        if sender != crate::unit::UnitKey::NONE
                            && sender.0 != self.last_waker.load(Ordering::Relaxed)
                        {
                            self.last_waker.store(sender.0, Ordering::Release);
                        }
                        if let Some(wake) = self.wake.bound() {
                            let takes_here = owner_takes
                                && sender != crate::unit::UnitKey::NONE
                                && sender == wake.unit_key();
                            wake.publish_port_ready(takes_here);
                        }
                    }
                    return;
                }
                Err(x) => h = x,
            }
        }
    }

    /// Take and rearm in one exchange when the only published arrival is an
    /// item for this inbox. A racing publication takes the normal drain path.
    pub(super) fn take_single_item(&self, c: *const ConnCore) -> Option<ArrivalRef> {
        let head = self.head.load(Ordering::Acquire);
        if marker(head) {
            return None;
        }
        // SAFETY: only this port's owner removes published nodes. A
        // publisher can prepend a node but cannot change the visible head.
        if unsafe {
            !(*head).next.is_null() || !matches!((*head).body, Body::Item(conn, _) if conn == c)
        } {
            return None;
        }
        self.head
            .compare_exchange(head, WAITING, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        // SAFETY: the successful exchange detached this one node.
        Some(unsafe { ArrivalRef::from_raw(head) })
    }

    /// Take every published arrival, oldest first: one swap, and the stack
    /// is reversed in place.
    pub(super) fn drain(&self) -> Chain {
        let h = self.head.load(Ordering::Acquire);
        if h.is_null() || marker(h) {
            return Chain(ptr::null_mut());
        }
        let mut p = self.head.swap(ptr::null_mut(), Ordering::Acquire);
        // SAFETY: the head belongs to this taker after the swap.
        if unsafe { (*p).next.is_null() } {
            return Chain(p);
        }
        let mut prev = ptr::null_mut();
        while !p.is_null() {
            // SAFETY: the taker owns every detached node after the swap.
            unsafe {
                let next = (*p).next;
                (*p).next = prev;
                prev = p;
                p = next;
            }
        }
        Chain(prev)
    }

    /// Install a marker, returning what was published before it.
    pub(super) fn close_with(&self, m: *mut Arrival, into: &mut VecDeque<ArrivalRef>) {
        let mut p = self.head.swap(m, Ordering::AcqRel);
        if marker(p) {
            return;
        }
        let mut list = Vec::new();
        while !p.is_null() {
            // SAFETY: as in `drain`.
            let a = unsafe { ArrivalRef::from_raw(p) };
            p = a.next;
            list.push(a);
        }
        into.extend(list.into_iter().rev());
    }

    /// Arm the port before parking. False if something is already published.
    pub fn arm(&self) -> bool {
        let head = self.head.load(Ordering::Acquire);
        if head == WAITING {
            return true;
        }
        if !head.is_null() {
            return false;
        }
        match self.head.compare_exchange(
            ptr::null_mut(),
            WAITING,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => true,
            Err(current) => current == WAITING,
        }
    }

    /// Disarm after a wake or a timeout; true if nothing was published.
    pub(crate) fn disarm(&self) -> bool {
        self.head
            .compare_exchange(
                WAITING,
                ptr::null_mut(),
                Ordering::AcqRel,
                Ordering::Acquire,
            )
            .is_ok()
    }

    pub(super) fn drop_inbox(&mut self) {
        let mut rest = VecDeque::new();
        self.close_with(DEAD, &mut rest);
        self.release_parent();
    }
}
