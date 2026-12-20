use super::*;
impl Payer {
    /// Use the slot that paid for the spawn, even after a handover.
    /// # Safety
    /// The running Unit owns this payer and the spawn reservation pins it.
    pub(crate) unsafe fn helper_pool(self) -> std::sync::Arc<DomainPool> {
        // SAFETY: only the owning Unit calls this while the spawn charge pins the slot.
        unsafe { &mut *self.slot().state().children.get() }
            .get_or_insert_with(Default::default)
            .clone()
    }
    pub fn operations(self) -> &'static dyn super::Operations {
        *self.domain().operations
    }

    #[inline(always)]
    pub(super) fn slot(self) -> &'static Slot {
        // SAFETY: a local handle, structural edge or outstanding bytes pin this slot.
        unsafe { &*self.0.as_ptr() }
    }
    #[inline(always)]
    pub(super) fn domain(self) -> &'static Domain {
        // SAFETY: every occupied slot pins its table's domain.
        unsafe { self.slot().domain.as_ref() }
    }
    #[inline(always)]
    #[allow(clippy::mut_from_ref)] // Live access is sequenced; retired access holds the mailbox.
    pub(super) fn forest(self) -> &'static mut Forest {
        // SAFETY: callers hold the commit, or the retired mailbox mutex.
        unsafe { &mut *self.domain().expanded().forest.get() }
    }
    #[inline(always)]
    pub fn record(self) -> NonNull<LimitRecord> {
        self.0.cast()
    }
    #[inline(always)]
    pub fn record_pointer(self) -> *mut LimitRecord {
        self.record().as_ptr()
    }
    /// # Safety
    /// The complete slot remains live through every use of the returned payer.
    pub unsafe fn from_current(pointer: *mut LimitRecord) -> Self {
        // SAFETY: Slot is repr(C), with the local record at offset zero. Context
        // refreshes this pointer at each limit/finalizer transition.
        Self(unsafe { NonNull::new_unchecked(pointer.cast()) })
    }
    #[inline(always)]
    pub(super) fn local(self) -> *mut LimitRecord {
        self.0.as_ptr().cast()
    }
    #[cfg(any(
        feature = "prof",
        feature = "charge-observation",
        feature = "unit-check"
    ))]
    pub(super) fn observe(self, available: u64) {
        self.domain()
            .operations
            .slot(self.local().addr(), available);
    }
    #[inline(always)]
    pub(super) fn links(self) -> *mut Links {
        self.slot().state().links.get()
    }
    /// # Safety
    /// This payer's domain is already expanded.
    #[inline(always)]
    pub(super) unsafe fn links_expanded(self) -> *mut Links {
        unsafe { self.slot().state_expanded().links.get() }
    }
    #[inline(always)]
    pub fn canonical(self) -> Self {
        if self.domain().compact() {
            return self;
        }
        // SAFETY: domain is expanded and local task exclusively owns routing.
        if unsafe { (*self.links_expanded()).parent.is_none() } {
            self
        } else {
            self.forest().find(self)
        }
    }
    pub(super) fn root(self) -> Self {
        if self.domain().compact() {
            return self;
        }
        self.forest().root(self)
    }

    /// Whether both payers belong to one unit's limit table.
    pub(crate) fn same_domain(self, other: Payer) -> bool {
        std::ptr::eq(self.domain(), other.domain())
    }

    /// The helper reads this after all of its tasks have ended.
    pub(crate) fn run_owned(self) -> u64 {
        self.domain().run_owned.load(Ordering::Relaxed)
    }

    pub fn pin_zero(self) {
        if self.domain().compact() {
            let zeros = &self.domain().zeros;
            zeros.set(zeros.get() + 1);
            return;
        }
        let f = self.forest();
        f.retain(self);
        f.zeros += 1;
    }
    #[inline(always)]
    pub fn refund(self, bytes: u64) {
        if bytes != 0 {
            self.settle(bytes);
        }
    }
    /// A pointer match proves this is the canonical current record. An
    /// expanded same-domain root the running task owns, still pinned, is
    /// credited in place: exactly `settle_local`'s `root == self` arm. The
    /// slow path follows unions and foreign owners, reusing `context` to
    /// avoid TLS lookups on the same domain.
    #[inline(always)]
    pub(crate) fn settle_in(self, context: &crate::Context, bytes: u64) {
        if bytes != 0 {
            let current = context.limit_record();
            if self.0.as_ptr().cast::<LimitRecord>() == current
                || self.owned_root_in(context, current)
            {
                // SAFETY: current is canonical and task-exclusive, or this is
                // a pinned root the running task owns; this block's
                // outstanding bytes prevent reuse of its stored payer slot.
                unsafe {
                    let r = &mut *self.local();
                    #[cfg(any(
                        feature = "prof",
                        feature = "charge-observation",
                        feature = "unit-check"
                    ))]
                    self.observe(r.available);
                    r.refund_block(bytes);
                }
                return;
            }
        }
        self.settle_in_slow(context, bytes);
    }

    /// Whether `self` is a root of `current`'s expanded domain with no union
    /// parent, a structural pin, and the running task as its live owner.
    #[inline(always)]
    fn owned_root_in(self, context: &crate::Context, current: *mut LimitRecord) -> bool {
        // SAFETY: Context keeps its current record's complete slot live.
        let current = unsafe { Self::from_current(current) };
        if self.slot().domain != current.slot().domain || self.domain().compact() {
            return false;
        }
        // SAFETY: the domain is expanded and the running task serializes
        // routing reads in its own domain.
        let links = unsafe { &*self.links_expanded() };
        links.parent.is_none() && links.refs != 0 && links.live.owner == context.running_id()
    }

    #[cold]
    #[inline(never)]
    fn settle_in_slow(self, context: &crate::Context, bytes: u64) {
        if self.same_domain(context.payer()) {
            let task = std::ptr::with_exposed_provenance_mut(context.events);
            // SAFETY: `context.current` is a live handle in this domain, so the
            // calling task is running on its owner Unit and `handles != 0`.
            self.settle_local(bytes, context.running_id(), task);
        } else {
            self.settle(bytes);
        }
    }
    /// A model unit's refund (units_ledger). A model unit's table is
    /// touched only by the unit running on it (its helpers run one at a time
    /// with it, in the checker), so it takes no commit and credits the
    /// payer's root at once. Never zero bytes: a zero-byte charge holds no pin.
    #[inline]
    pub fn unit_refund(self, bytes: u64) {
        debug_assert!(bytes != 0, "a zero-byte unit refund");
        if self.domain().compact() {
            return self.domain().refund_root(bytes);
        }
        // SAFETY: as above; a root that keeps a pin or other bytes is
        // credited in place, as `refund_rooted` does with `root == id`.
        unsafe {
            let links = &*self.links();
            let r = &mut *self.local();
            if links.parent.is_none() && (links.refs != 0 || r.outstanding != bytes) {
                #[cfg(any(
                    feature = "prof",
                    feature = "charge-observation",
                    feature = "unit-check"
                ))]
                self.observe(r.available);
                r.refund_block(bytes);
                return;
            }
        }
        let f = self.forest();
        let root = f.find(self);
        f.refund_rooted(self, root, bytes);
    }
    /// A record's (used, capacity): what its live limit has handed out.
    pub fn usage(self) -> (u64, u64) {
        if self.domain().compact() {
            let capacity = self.domain().initial_capacity();
            return (capacity - unsafe { (*self.local()).available }, capacity);
        }
        let p = self.canonical();
        // SAFETY: the caller's handle or outstanding bytes pin this record.
        unsafe {
            let capacity = (*p.links()).live.capacity;
            (capacity - (*p.local()).available, capacity)
        }
    }
    /// Connection charges settle in their owning unit at the release or take.
    pub fn settle_at_unit(self, bytes: u64) {
        let domain = self.domain();
        if domain.owner == crate::unit::funding_owner() && domain.handles.get() != 0 {
            if domain.compact() {
                domain.refund_root(bytes);
            } else {
                self.forest().refund(self, bytes);
            }
        } else {
            self.settle(bytes);
        }
    }

    /// `settle`, for a counted charge's release (recording.md, "Charges
    /// released by a run-wide count"): a post from another unit marks its
    /// refund `TAKE` counted.
    #[cfg(feature = "record")]
    pub(crate) fn settle_counted(self, bytes: u64) {
        let d = self.domain();
        let (bound_domain, unit_key, current_task) = crate::worker_tls::settle_snapshot();
        let local = bound_domain == self.slot().domain.as_ptr().cast()
            || d.owner == crate::unit::funding_owner_from_key(crate::unit::UnitKey(unit_key));
        if local && d.handles.get() != 0 {
            let running = if current_task.is_null() {
                0
            } else {
                // SAFETY: the executing worker pins its RunningTask through this settle.
                unsafe { (*current_task.cast::<crate::tasks::running::RunningTask>()).id }
            };
            self.settle_local(bytes, running, current_task);
        } else {
            self.remote_refund_counted(bytes);
        }
    }

    #[inline]
    pub fn settle(self, bytes: u64) {
        let d = self.domain();
        let (bound_domain, unit_key, current_task) = crate::worker_tls::settle_snapshot();
        let local = bound_domain == self.slot().domain.as_ptr().cast()
            || d.owner == crate::unit::funding_owner_from_key(crate::unit::UnitKey(unit_key));
        if local && d.handles.get() != 0 {
            let running = if current_task.is_null() {
                0
            } else {
                // SAFETY: the executing worker pins its RunningTask through this settle.
                unsafe { (*current_task.cast::<crate::tasks::running::RunningTask>()).id }
            };
            self.settle_local(bytes, running, current_task);
        } else {
            self.remote_refund(bytes);
        }
    }

    #[inline(always)]
    fn settle_local(self, bytes: u64, running: u64, task: *mut ()) {
        let d = self.domain();
        if d.compact() && d.inbox.owner() == running {
            return d.refund_root(bytes);
        }
        let root = self.canonical();
        // SAFETY: scheduler execution serializes reads of live routing; a
        // compact domain whose owner differs expands here before queueing.
        let live = unsafe { (*root.links()).live };
        #[cfg(feature = "record")]
        let (root, live) = if bytes != 0 && live.owner != running {
            d.operations.before_commit();
            let root = self.canonical();
            // SAFETY: an outstanding charge pins the current route.
            let live = unsafe { (*root.links_expanded()).live };
            (root, live)
        } else {
            (root, live)
        };
        if live.owner != running {
            // SAFETY: a bound or owning caller runs on the owner Unit.
            let publish = || unsafe { &mut *d.remote() }.enqueue(self, bytes, Some(root));
            if bytes == 0 {
                publish();
            } else {
                // SAFETY: `task` is null or the currently executing `tasks::Task`.
                unsafe {
                    d.operations
                        .record_refund_with_task(task, live.owner, bytes)
                };
                publish();
                // SAFETY: `task` is null or the currently executing `tasks::Task`.
                unsafe { d.operations.poll_after_refund_with_task(task) };
            }
            return;
        }
        // SAFETY: this task owns the expanded table; outstanding stays on its
        // original slot.
        if bytes != 0 && root == self && unsafe { (*self.links_expanded()).refs != 0 } {
            let r = unsafe { &mut *self.local() };
            #[cfg(any(
                feature = "prof",
                feature = "charge-observation",
                feature = "unit-check"
            ))]
            self.observe(r.available);
            r.refund_block(bytes);
        } else {
            self.forest().refund_rooted(self, root, bytes);
        }
    }

    pub(crate) fn prepaid(self, bytes: u64) -> Funding {
        let parent = self.canonical();
        let f = self.forest();
        // SAFETY: this reservation draws from the payer's current owner.
        unsafe { (*parent.local()).outstanding -= bytes };
        f.retain(parent);
        let live = f.record(parent).live;
        let payer = f.take(
            self.slot().domain,
            Live {
                capacity: bytes,
                parent: Some(parent),
                ..live
            },
        );
        self.domain().handles.set(self.domain().handles.get() + 1);
        Funding {
            payer: Cell::new(payer),
        }
    }
}
