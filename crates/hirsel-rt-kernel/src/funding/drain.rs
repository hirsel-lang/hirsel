use super::{Domain, Funding, Inbox, Payer};
use std::ptr::NonNull;
use std::sync::atomic::Ordering;

#[derive(Clone, Copy)]
pub(super) struct Binding {
    pub(super) domain: NonNull<Domain>,
    pub(super) inbox: NonNull<Inbox>,
}

impl Binding {
    #[inline(always)]
    pub(super) fn from_raw((domain, inbox): (*const (), *const ())) -> Option<Self> {
        Some(Self {
            domain: NonNull::new(domain.cast_mut().cast())?,
            inbox: NonNull::new(inbox.cast_mut().cast())?,
        })
    }

    #[inline(always)]
    pub(super) fn into_raw(binding: Option<Self>) -> (*const (), *const ()) {
        match binding {
            Some(b) => (b.domain.as_ptr().cast(), b.inbox.as_ptr().cast()),
            None => (std::ptr::null(), std::ptr::null()),
        }
    }
}

/// # Safety
/// The suspended dispatch owner must keep its funding domain pinned across the callback.
pub unsafe fn preserve_binding<R>(run: impl FnOnce() -> R) -> R {
    struct Restore(Option<Binding>);
    impl Drop for Restore {
        fn drop(&mut self) {
            Funding::unbind();
            let (domain, inbox) = Binding::into_raw(self.0);
            crate::worker_tls::set_bound(domain, inbox);
        }
    }
    // The saved binding keeps its existing pin until it is restored.
    let _restore = Restore(Binding::from_raw(crate::worker_tls::take_bound()));
    run()
}

#[inline(always)]
pub fn check_unbound() {
    if !crate::worker_tls::bound_domain_here().is_null() {
        crate::run_stop::raise(crate::run_stop::Stop::from_static(b"UntiedParkBound"));
    }
}

impl Funding {
    #[inline(always)]
    pub(super) fn bind_inbox(domain: NonNull<Domain>, inbox: NonNull<Inbox>) {
        let Some((prev_domain, prev_inbox)) = crate::worker_tls::swap_bound_if_different(
            domain.as_ptr().cast(),
            inbox.as_ptr().cast(),
        ) else {
            return;
        };
        // Pin until unbind, including while a hand-over moves the last record.
        // SAFETY: the live record pins its inbox through this dispatch binding.
        unsafe { inbox.as_ref().retain() };
        if let Some(old) = Binding::from_raw((prev_domain, prev_inbox)) {
            // SAFETY: the old binding held the inbox pin until this replacement.
            unsafe { old.inbox.as_ref().release(old.domain.as_ref()) };
        }
    }

    #[inline(always)]
    pub fn bind(&self) {
        let payer = self.payer.get();
        let domain = payer.slot().domain;
        // SAFETY: every occupied slot pins its table's domain.
        let d = unsafe { domain.as_ref() };
        let inbox = if d.compact() {
            NonNull::from(&d.inbox)
        } else {
            // SAFETY: domain is expanded and local task exclusively owns routing.
            let canonical = if unsafe { (*payer.links_expanded()).parent.is_none() } {
                payer
            } else {
                payer.forest().find(payer)
            };
            unsafe { (*canonical.links_expanded()).live.inbox }
        };
        Self::bind_inbox(domain, inbox);
    }

    pub fn unbind() {
        if let Some(binding) = Binding::from_raw(crate::worker_tls::take_bound()) {
            // SAFETY: the task that owns this binding remains pinned until unbind.
            unsafe { binding.inbox.as_ref().release(binding.domain.as_ref()) };
        }
    }

    /// Whether `drain` would fold anything for this thread's owner: its bound
    /// inbox or the mailbox, or else the domain's word.
    #[inline(always)]
    pub fn pending(&self) -> bool {
        let domain = self.payer.get().slot().domain;
        // SAFETY: the current Funding and dispatch binding pin their state.
        unsafe {
            let d = domain.as_ref();
            if !d.pending.load(Ordering::Acquire) {
                return false;
            }
            match Binding::from_raw(crate::worker_tls::bound())
                .filter(|binding| binding.domain == domain)
            {
                Some(binding) => d.bound_pending(binding.inbox.as_ref()),
                None => true,
            }
        }
    }

    #[inline(always)]
    pub fn task_owner(&self, owner: u64) {
        let payer = self.payer.get();
        let domain = payer.domain();
        if domain.compact() {
            if domain.inbox.owner() == owner {
                return;
            }
            let _ = self.task_owner_slow(payer, owner);
            return;
        }
        // SAFETY: expanded domain; running owner exclusively owns routing links.
        let links = unsafe { &*payer.links_expanded() };
        if links.parent.is_none() && links.live.owner == owner {
            return;
        }
        let _ = self.task_owner_slow(payer, owner);
    }

    /// Update `task_owner` and bind this funding's inbox in one lookup of the
    /// live limit record (hot path of `causes::finalizer_begin`).
    #[inline(always)]
    pub(crate) fn task_owner_and_bind(&self, owner: u64) {
        let payer = self.payer.get();
        let domain = payer.slot().domain;
        // SAFETY: every occupied slot pins its table's domain.
        let d = unsafe { domain.as_ref() };
        if !d.compact() {
            // SAFETY: expanded domain; running owner exclusively owns routing links.
            let links = unsafe { &*payer.links_expanded() };
            if links.parent.is_none() && links.live.owner == owner {
                Self::bind_inbox(domain, links.live.inbox);
                return;
            }
            let inbox = self.task_owner_slow(payer, owner);
            Self::bind_inbox(domain, inbox);
            return;
        }
        if d.inbox.owner() == owner {
            Self::bind_inbox(domain, NonNull::from(&d.inbox));
            return;
        }
        let inbox = self.task_owner_slow(payer, owner);
        Self::bind_inbox(domain, inbox);
    }

    #[cold]
    #[inline(never)]
    fn task_owner_slow(&self, payer: Payer, owner: u64) -> NonNull<Inbox> {
        let payer = payer.canonical();
        if payer.domain().compact() && payer.domain().inbox.owner() == owner {
            return NonNull::from(&payer.domain().inbox);
        }
        let old = payer.forest().record(payer).live;
        if old.owner != owner {
            let domain = payer.domain();
            // SAFETY: Funding methods run on the owner Unit.
            let remote = unsafe { &mut *domain.remote() };
            remote.reap(domain);
            let inbox = remote.inbox(owner);
            // SAFETY: the replacing live record takes over this inbox pin.
            unsafe { inbox.as_ref().retain() };
            let live = &mut payer.forest().record_mut(payer).live;
            live.owner = owner;
            live.inbox = inbox;
            // SAFETY: the map retains the previous inbox until the next reap.
            unsafe { old.inbox.as_ref().release(domain) };
            remote.relink(payer.0, old.inbox);
            inbox
        } else {
            old.inbox
        }
    }

    /// Apply only the running owner's ordered refunds. No admission.
    #[inline(always)]
    pub fn drain(&self) {
        if self.pending() {
            self.drain_notified();
        } else {
            #[cfg(feature = "record")]
            self.replay_drains();
        }
    }
    /// The drain of a task's bind before it resumes: a scheduler pump.
    pub fn drain_at_bind(&self) {
        #[cfg(feature = "record")]
        crate::recording::group::at_bind(|| self.drain());
        #[cfg(not(feature = "record"))]
        self.drain();
    }
    /// A mailbox drain inside an operation: a take-point position.
    pub fn drain_in_operation(&self) {
        #[cfg(feature = "record")]
        crate::recording::group::Group::reach(crate::tasks::running::current_group());
        self.drain();
    }
    /// Owner-event delivery only. Routing and folding share the domain mutex.
    /// A union may move the current representative.
    #[cold]
    pub fn drain_notified(&self) {
        self.drain_pending();
        #[cfg(feature = "record")]
        self.replay_drains();
        self.normalize();
    }
    #[cfg(feature = "record")]
    fn replay_drains(&self) {
        // Only a replay whose next frame may be due has a refund or a
        // retirement to take here.
        if crate::tasks::running::current_group().is_some_and(|group| group.due()) {
            self.replay_refunds();
            self.replay_retirements();
        }
    }
    #[cfg(feature = "record")]
    fn replay_refunds(&self) {
        if let Some(group) = crate::tasks::running::current_group() {
            group.replay_credits(&mut |credit| self.apply_replayed_refund(credit));
        }
    }
    #[cfg(feature = "record")]
    fn replay_retirements(&self) {
        if let Some(group) = crate::tasks::running::current_group() {
            // SAFETY: this running handle pins its current record through delivery.
            unsafe { group.replay_retirements(std::ptr::NonNull::new_unchecked(self.raw_local())) };
        }
    }
}
