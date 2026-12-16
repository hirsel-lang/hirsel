//! A lexical account stays on the task stack until a child needs its identity.
//! A published account is lock-free: its balance and interest are atomics, so a
//! task drawing from an account it shares with a child never waits for it.
use hirsel_core_layout::abi_layout;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

mod bounds;
pub use bounds::{BoundNode, Bounds, Slot};

#[derive(Clone, Copy)]
pub struct Balance {
    budget: u64,
    pub left: u64,
    pub exhausted: bool,
}

impl Balance {
    pub fn new(budget: u64, left: u64) -> Self {
        Self {
            budget,
            left,
            exhausted: false,
        }
    }

    pub fn available(&self) -> u64 {
        if self.exhausted { 0 } else { self.left }
    }
}

pub struct Account {
    id: u64,
    parent: Option<Arc<Account>>,
    budget: u64,
    left: AtomicU64,
    /// Set once a refusal names this account; it lends nothing after.
    exhausted: AtomicBool,
    interest: AtomicU32,
}

impl Account {
    pub fn new(id: u64, balance: Balance, parent: Option<Arc<Account>>) -> Arc<Self> {
        Arc::new(Self {
            id,
            parent,
            budget: balance.budget,
            left: AtomicU64::new(balance.left),
            exhausted: AtomicBool::new(balance.exhausted),
            interest: AtomicU32::new(1),
        })
    }

    pub fn participate(&self) {
        self.interest.fetch_add(1, Ordering::Relaxed);
    }

    fn available(&self) -> u64 {
        if self.exhausted.load(Ordering::Acquire) {
            0
        } else {
            self.left.load(Ordering::Acquire)
        }
    }

    fn credit(&self, steps: u64) {
        self.left.fetch_add(steps, Ordering::AcqRel);
    }

    /// Debit what `amount` chooses from the available balance, atomically
    /// with the balance it chose from.
    fn take(&self, amount: impl Fn(u64) -> Option<u64>) -> Option<u64> {
        let mut left = self.left.load(Ordering::Acquire);
        loop {
            let available = if self.exhausted.load(Ordering::Acquire) {
                0
            } else {
                left
            };
            let take = amount(available)?;
            if take == 0 {
                return Some(0);
            }
            match self.left.compare_exchange_weak(
                left,
                left - take,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(take),
                Err(now) => left = now,
            }
        }
    }
}

pub enum Bound {
    Inline { id: u64, balance: Balance },
    Shared(Arc<Account>),
}

#[inline]
fn push(context: &mut Context, bound: Bound) {
    // SAFETY: a null slot opens the task-level bound.
    unsafe { context.step_bounds.push(bound, std::ptr::null_mut()) };
}

impl Bound {
    pub fn id(&self) -> u64 {
        match self {
            Self::Inline { id, .. } => *id,
            Self::Shared(account) => account.id,
        }
    }

    pub fn available(&self) -> u64 {
        match self {
            Self::Inline { balance, .. } => balance.available(),
            Self::Shared(account) => account.available(),
        }
    }

    pub fn credit(&mut self, steps: u64) {
        match self {
            Self::Inline { balance, .. } => balance.left += steps,
            Self::Shared(account) => account.credit(steps),
        }
    }

    /// Debit what `amount` chooses from the available balance, or nothing
    /// when it declines.
    pub fn take(&mut self, amount: impl Fn(u64) -> Option<u64>) -> Option<u64> {
        match self {
            Self::Inline { balance, .. } => {
                let take = amount(balance.available())?;
                balance.left -= take;
                Some(take)
            }
            Self::Shared(account) => account.take(amount),
        }
    }

    /// Lend nothing more; the account's budget names the refusal.
    pub fn exhaust(&mut self) -> u64 {
        match self {
            Self::Inline { balance, .. } => {
                balance.exhausted = true;
                balance.budget
            }
            Self::Shared(account) => {
                account.exhausted.store(true, Ordering::Release);
                account.budget
            }
        }
    }

    pub fn close(self, window: u64, parent: Option<&mut Self>) {
        match self {
            Self::Inline { balance, .. } => {
                if let Some(parent) = parent {
                    parent.credit(balance.left + window);
                }
            }
            Self::Shared(account) => {
                account.credit(window);
                release(account);
            }
        }
    }
}

/// A child can outlive every lexical scope on this stack. Promote the inline
/// suffix from its funder outwards, giving each new edge one interest. A
/// running parent's prepaid window remains with that fiber until it suspends.
pub fn promote(stack: &mut Bounds) -> Option<Arc<Account>> {
    let shared = stack.iter().position(|b| matches!(b, Bound::Shared(_)));
    let inline = shared.unwrap_or_else(|| stack.iter().count());
    let mut parent = shared.and_then(|depth| match stack.nth_mut(depth) {
        Some(Bound::Shared(account)) => Some(account.clone()),
        _ => None,
    });
    // Every bound inside the innermost shared one is inline.
    for depth in (0..inline).rev() {
        let Some(bound) = stack.nth_mut(depth) else {
            continue;
        };
        let Bound::Inline { id, balance } = *bound else {
            continue;
        };
        if let Some(funder) = &parent {
            funder.participate();
        }
        let account = Account::new(id, balance, parent);
        *bound = Bound::Shared(account.clone());
        parent = Some(account);
    }
    parent
}

/// Drop one interest; the last participant returns the residual once per edge.
pub fn release(mut account: Arc<Account>) {
    loop {
        if account.interest.fetch_sub(1, Ordering::AcqRel) != 1 {
            return;
        }
        // Every participant's credit happened before its interest went.
        let left = account.left.load(Ordering::Acquire);
        let Some(parent) = account.parent.clone() else {
            return;
        };
        parent.credit(left);
        account = parent;
    }
}

pub const SLICE: u64 = abi_layout::STEP_SLICE as u64;
/// The first id no task has taken. Ids are nonzero and never reused in a
/// process: a caught `OutOfTime` names its account by id (`is_active`).
static NEXT: AtomicU64 = AtomicU64::new(1);
/// The ids one task takes from [`NEXT`] at a time.
pub const ID_RANGE: u64 = 64;

/// A task's unspent account ids: `next..end`. A new task holds none and takes
/// its first range at its first `bound steps`, so opening an account writes no
/// line another worker reads.
#[derive(Default)]
pub struct Ids {
    next: u64,
    end: u64,
}

impl Ids {
    pub(crate) fn has_remaining(&self) -> bool {
        self.next != self.end
    }

    pub fn take(&mut self) -> u64 {
        if self.next == self.end {
            self.refill();
        }
        let id = self.next;
        self.next += 1;
        id
    }

    #[cold]
    fn refill(&mut self) {
        self.next = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| {
                id.checked_add(ID_RANGE)
            })
            .unwrap_or_else(|_| crate::run_stop::stop_static(b"StepIds"));
        self.end = self.next + ID_RANGE;
    }
}

/// A native fixture's view of the steps its context spends and its first
/// refusal site.
#[cfg(feature = "testing")]
pub struct Observation {
    pub inject: Option<u64>,
    /// `Context::steps` when the current window was drawn.
    pub window: Option<i64>,
    pub steps: u64,
    pub refusal: Option<u64>,
}

#[cfg(feature = "testing")]
impl Observation {
    pub fn new(inject: Option<u64>) -> Self {
        Self {
            inject,
            window: None,
            steps: 0,
            refusal: None,
        }
    }

    pub fn report(&self, window: i64) -> (u64, Option<u64>) {
        (self.spent(window), self.refusal)
    }

    /// A step that outran its window and was paid by the next draw counts.
    pub fn spent(&self, steps: i64) -> u64 {
        let open = self.window.map_or(0, |start| (start - steps).max(0) as u64);
        self.steps.saturating_add(open)
    }
}

pub fn is_active(context: &crate::Context, id: u64) -> bool {
    context.step_bounds.iter().any(|bound| bound.id() == id)
}

use crate::cause;
use crate::{Context, causes};
use hirsel_core_ids::work_steps::Work;

/// Start observing this context before a native fixture enters its bound.
///
/// # Safety
/// The fixture owns an exclusive live context.
#[cfg(feature = "testing")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_test_step_observe(
    context: *mut Context,
    inject: bool,
    limit: u64,
) {
    unsafe { (*context).step_observation = Some(Observation::new(inject.then_some(limit))) };
}

/// Read the steps and first refusal of a native fixture's context.
///
/// # Safety
/// The fixture owns the live context and a writable refusal-site output.
#[cfg(feature = "testing")]
#[unsafe(no_mangle)]
#[expect(clippy::unwrap_used, reason = "a report follows an observe")]
pub unsafe extern "C" fn hirsel_core_test_step_report(
    context: *const Context,
    refusal: *mut u64,
) -> u64 {
    let context = unsafe { &*context };
    let (steps, first) = context
        .step_observation
        .as_ref()
        .unwrap()
        .report(context.steps);
    unsafe { refusal.write(first.unwrap_or(0)) };
    steps
}

fn window_left(context: &Context) -> u64 {
    context.steps.max(0) as u64
}

/// Change the window, keeping a fixture's observation of what it spent.
#[inline(always)]
fn rewindow(context: &mut Context, change: impl FnOnce(&mut Context)) {
    #[cfg(feature = "testing")]
    if let Some(obs) = &mut context.step_observation {
        obs.steps = obs.spent(context.steps);
        obs.window = None;
    }
    change(context);
    #[cfg(feature = "testing")]
    if let Some(obs) = &mut context.step_observation {
        obs.window = (!context.step_bounds.is_empty()).then_some(context.steps);
    }
}

/// Return the unspent window to the innermost account, keeping slice phase.
fn flush(context: &mut Context) {
    if context.steps < 0 {
        return;
    }
    rewindow(context, |context| {
        let window = window_left(context);
        debug_assert!(
            window <= SLICE && context.step_slice_tail <= SLICE - window,
            "step slice phase invariant violated: tail={} window={} slice={}",
            context.step_slice_tail,
            window,
            SLICE,
        );
        if let Some(current) = context.step_bounds.last_mut() {
            current.credit(window);
        }
        context.step_slice_tail += window;
        if let Some(credit) = &mut context.import_credit {
            *credit += window;
        }
        context.steps = 0;
    });
}

#[inline(never)]
fn draw(context: &mut Context) -> u64 {
    let room = context
        .step_slice_tail
        .min(context.import_credit.unwrap_or(SLICE));
    let window = context.step_bounds.last_mut().map_or(room, |current| {
        current
            .take(|available| Some(available.min(room)))
            .unwrap_or(0)
    });
    if window != 0 {
        rewindow(context, |context| {
            context.step_slice_tail -= window;
            if let Some(credit) = &mut context.import_credit {
                *credit -= window;
            }
            context.steps += window as i64;
        });
    }
    window
}

/// The fiber is leaving the CPU: it holds no credit while it does not run.
#[inline(never)]
pub fn suspend(context: &mut Context) {
    if matches!(context.step_bounds.last(), Some(Bound::Shared(_))) {
        flush(context);
    }
}

/// A private stage's unspent grant, including credit frozen on refusal.
pub fn private_residual(context: &Context) -> u64 {
    match context.step_bounds.last() {
        Some(Bound::Inline { balance, .. }) => balance.left + window_left(context),
        _ => unreachable!("a private flow item cannot share its account"),
    }
}

pub fn remaining(context: &Context) -> Option<u64> {
    context
        .step_bounds
        .last()
        .map(|current| current.available() + window_left(context))
}

/// # Safety
/// The running task owns the context and has flushed its native counter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_remaining(context: *const Context) -> u64 {
    remaining(unsafe { &*context }).unwrap_or(u64::MAX)
}

/// A same-unit child participates in the spawner's innermost account.
pub fn share(child: &mut Context, parent: &mut Context) {
    if let Some(account) = promote(&mut parent.step_bounds) {
        account.participate();
        push(child, Bound::Shared(account));
        child.step_slice_tail = SLICE;
        child.steps = 0;
    }
}

/// A flow stage's private copy of the wiring task's remaining steps (MEM-30).
pub fn copy(stage: &mut Context, parent: &Context) {
    if let Some(left) = remaining(parent) {
        // SAFETY: a null slot opens the stage's task-level bound.
        unsafe { open_inline(stage, left, std::ptr::null_mut()) };
    }
}

/// A helper's grant: floor(R / 2) of the spawner's available R, and the donor
/// account the handle keeps open until it settles.
pub fn grant(context: &mut Context) -> Option<(Arc<Account>, u64)> {
    flush(context);
    let Some(donor) = promote(&mut context.step_bounds) else {
        draw(context);
        return None;
    };
    let grant = donor.take(|available| Some(available / 2)).unwrap_or(0);
    donor.participate();
    draw(context);
    Some((donor, grant))
}

/// A helper's root context starts with its private grant, the account
/// returned to read its residual once the helper's unit is done.
pub(crate) fn install_grant(context: &mut Context, grant: Option<u64>) -> Option<Arc<Account>> {
    let left = grant?;
    let account = Account::new(context.step_ids.take(), Balance::new(left, left), None);
    push(context, Bound::Shared(account.clone()));
    context.step_slice_tail = SLICE;
    context.steps = 0;
    draw(context);
    Some(account)
}

/// A helper root's unused credit once every participant has ended; credit
/// a participant still holds is not returned.
pub(crate) fn residual(root: &Account) -> u64 {
    if root.interest.load(Ordering::Acquire) == 0 {
        root.left.load(Ordering::Acquire)
    } else {
        0
    }
}

/// The owner consumed or abandoned a helper's handle: its residual goes to the
/// donor once, and the handle's interest goes.
pub fn settle(donor: Arc<Account>, residual: u64) {
    donor.credit(residual);
    release(donor);
}

/// A task ended: its interest in each account still on its stack.
pub fn end(context: &mut Context) {
    flush(context);
    while let Some(bound) = context.step_bounds.pop() {
        bound.close(0, context.step_bounds.last_mut());
    }
    draw(context);
}

/// The task's stack is going without its frames returning (a run stop): close
/// every lexical scope linked into it, innermost first, before it is
/// unmapped, so each published account it holds is released. A task-level
/// bound stays with the context.
pub fn abandon(context: &mut Context) {
    if context.step_bounds.top.is_null() {
        return;
    }
    flush(context);
    while !context.step_bounds.top.is_null() {
        #[expect(clippy::expect_used, reason = "a linked scope is open")]
        let bound = context.step_bounds.pop().expect("a linked scope");
        bound.close(0, context.step_bounds.last_mut());
    }
    context.steps = 0;
}

/// Whether two tasks hold a common account.
#[cfg(feature = "record")]
pub(crate) fn shares(a: &Context, b: &Context) -> bool {
    a.step_bounds
        .iter()
        .any(|x| b.step_bounds.iter().any(|y| x.id() == y.id()))
}

pub fn leave(context: &mut Context) {
    #[cfg(feature = "prof")]
    if let Some(left) = remaining(context) {
        crate::mem_prof::step_remaining(left);
        crate::mem_prof::scope_exit(1);
    }
    let window = window_left(context);
    debug_assert!(
        window <= SLICE && context.step_slice_tail <= SLICE - window,
        "step slice phase invariant violated: tail={} window={} slice={}",
        context.step_slice_tail,
        window,
        SLICE,
    );
    rewindow(context, |context| {
        context.step_slice_tail += window;
        if let Some(credit) = &mut context.import_credit {
            *credit += window;
        }
        // The unpublished root has neither a funder nor another participant.
        context.steps = 0;
        if !context.step_bounds.pop_only_inline() {
            #[expect(clippy::expect_used, reason = "the scope being closed is open")]
            let bound = context.step_bounds.pop().expect("an open step scope");
            bound.close(window, context.step_bounds.last_mut());
        }
    });
    draw(context);
}

/// A host's lexical scope at no source site.
///
/// # Safety
/// As [`hirsel_core_step_enter_at`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_enter(
    context: *mut Context,
    bound: *mut u8,
    steps: u64,
) -> bool {
    unsafe { hirsel_core_step_enter_at(context, bound, steps, 0) }
}

/// Opens a lexical scope whose record lives in `bound`, the caller frame's
/// slot; refused (nothing written) when the current bound cannot fund it.
///
/// # Safety
/// The current task owns context exclusively; its native counter is flushed.
/// `bound` is a writable `BOUND_SLOT_BYTES` slot aligned to `BOUND_SLOT_ALIGN`
/// that stays live until the scope's leave or catch row.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_enter_at(
    context: *mut Context,
    bound: *mut u8,
    steps: u64,
    site: u64,
) -> bool {
    // SAFETY: the caller provides its exclusive task context and frame slot.
    unsafe { enter_at(&mut *context, bound, steps, site) }
}

/// # Safety
/// As for [`hirsel_core_step_enter_at`].
#[inline(always)]
pub unsafe fn enter_at(context: &mut Context, bound: *mut u8, steps: u64, _site: u64) -> bool {
    #[cfg(feature = "testing")]
    let steps = context
        .step_observation
        .as_mut()
        .and_then(|obs| obs.inject.take())
        .unwrap_or(steps);
    if !context.step_bounds.is_empty() && !fund_nested(context, steps, _site) {
        return false;
    }
    // SAFETY: the caller's frame provides the slot.
    unsafe { open_inline(context, steps, bound) };
    #[cfg(feature = "prof")]
    crate::mem_prof::scope_enter(1, 0, steps, false);
    true
}

/// Debit the parent before opening the inner account. The outermost entry
/// does not need the shared-account locking or refusal paths.
#[inline(never)]
fn fund_nested(context: &mut Context, steps: u64, _site: u64) -> bool {
    flush(context);
    #[expect(clippy::unwrap_used, reason = "a funded fiber has an account")]
    let current = context.step_bounds.last_mut().unwrap();
    let admitted = current
        .take(|available| (available >= steps).then_some(steps))
        .is_some();
    #[cfg(feature = "prof")]
    crate::mem_prof::step_remaining(current.available());
    if !admitted {
        #[cfg(feature = "testing")]
        if let Some(obs) = &mut context.step_observation {
            obs.refusal.get_or_insert(_site);
        }
        #[cfg(feature = "prof")]
        crate::mem_prof::scope_enter(1, 0, steps, true);
        draw(context);
        return false;
    }
    true
}

/// Opens a step scope and returns the amount reserved.
///
/// # Safety
/// As [`hirsel_core_step_enter_at`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_enter_clamped(
    context: *mut Context,
    bound: *mut u8,
    maximum: u64,
) -> u64 {
    // SAFETY: the caller provides its live exclusive task context.
    let context = unsafe { &mut *context };
    #[cfg(feature = "testing")]
    let maximum = context
        .step_observation
        .as_mut()
        .and_then(|obs| obs.inject.take())
        .unwrap_or(maximum);
    flush(context);
    let steps = context.step_bounds.last_mut().map_or(maximum, |parent| {
        let steps = parent
            .take(|available| Some(maximum.min(available)))
            .unwrap_or(0);
        #[cfg(feature = "prof")]
        crate::mem_prof::step_remaining(parent.available());
        steps
    });
    // SAFETY: the caller's frame provides the slot.
    unsafe { open_inline(context, steps, bound) };
    #[cfg(feature = "prof")]
    crate::mem_prof::scope_enter(1, 0, steps, false);
    steps
}

/// Install the first window directly. Only a published account needs a lock.
///
/// # Safety
/// As [`Bounds::push`].
#[inline(always)]
unsafe fn open_inline(context: &mut Context, steps: u64, slot: *mut u8) {
    if context.step_bounds.is_empty() {
        flush(context);
    }
    let window = steps
        .min(context.step_slice_tail)
        .min(context.import_credit.unwrap_or(SLICE));
    if let Some(credit) = &mut context.import_credit {
        *credit -= window;
    }
    rewindow(context, |context| {
        let id = context.step_ids.take();
        let bound = Bound::Inline {
            id,
            balance: Balance::new(steps, steps - window),
        };
        // SAFETY: as this function's contract.
        unsafe { context.step_bounds.push(bound, slot) };
        context.step_slice_tail -= window;
        context.steps = window as i64;
    });
}

/// # Safety
/// The current task is closing its innermost lexical step scope.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_leave(context: *mut Context) {
    // SAFETY: the caller owns this task and an entered scope.
    leave(unsafe { &mut *context });
}

#[repr(C)]
pub struct StepCatch {
    pub caught: bool,
    pub site: u64,
}

/// # Safety
/// Cleanup finished under the current exhausted scope; its counter is flushed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_catch(context: *mut Context) -> StepCatch {
    // SAFETY: the caller owns this task and an entered scope.
    let context = unsafe { &mut *context };
    #[expect(clippy::expect_used, reason = "catch runs in an entered scope")]
    let id = context.step_bounds.last().expect("an open step scope").id();
    let caught = context.causes.iter().next().is_some()
        && context
            .causes
            .iter()
            .all(|c| c.kind() == cause::OUT_OF_TIME && c.message.len == id);
    let site = context.causes.iter().next().map_or(0, |cause| cause.site);
    if caught {
        let mut chain = std::mem::take(&mut context.causes);
        let obligation = if context.active_resource.is_null() {
            &mut context.primary
        } else {
            // SAFETY: an active resource is the live current finalizer's obligation.
            unsafe { &mut (*context.active_resource).cell }
        };
        if obligation.is_none() {
            #[expect(clippy::expect_used, reason = "a caught chain has a primary")]
            let mut cell = chain.take_first().expect("a caught chain's primary cell");
            // SAFETY: cell is exclusively owned and being recycled into an empty obligation.
            unsafe {
                cell.release_owner();
                cell.set_cause(cause::Cause::default());
            }
            *obligation = Some(cell);
        }
        drop(chain);
    }
    leave(context);
    StepCatch { caught, site }
}

const INTERVAL: u64 = 1024;

/// Keep the native Step fast path. Cap each existing window by the unused
/// callback credit, including when there is no step account.
pub fn enter_import(ctx: &mut Context) {
    flush(ctx);
    ctx.import_credit = Some(INTERVAL);
    draw(ctx);
}

pub fn leave_import(ctx: &mut Context) {
    flush(ctx);
    ctx.import_credit = None;
    draw(ctx);
}

/// Saved step accounting state for a host-isolated unbounded sub-call.
pub struct Isolated {
    steps: i64,
    step_bounds: Bounds,
    step_slice_tail: u64,
    import_credit: Option<u64>,
    #[cfg(feature = "testing")]
    step_observation: Option<Observation>,
}

/// Suspend the task's active step bounds and slice phase for an unbounded
/// host-initiated call, installing a fresh [`SLICE`] window.
pub fn isolate(context: &mut Context) -> Isolated {
    let saved = Isolated {
        steps: context.steps,
        step_bounds: std::mem::take(&mut context.step_bounds),
        step_slice_tail: context.step_slice_tail,
        import_credit: context.import_credit.take(),
        #[cfg(feature = "testing")]
        step_observation: context.step_observation.take(),
    };
    context.steps = SLICE as i64;
    context.step_slice_tail = 0;
    saved
}

impl Isolated {
    /// Restore the task's step bounds and slice phase after the isolated call.
    pub fn restore(self, context: &mut Context) {
        debug_assert!(
            context.step_bounds.is_empty(),
            "isolated step call left open bounds"
        );
        context.steps = self.steps;
        context.step_bounds = self.step_bounds;
        context.step_slice_tail = self.step_slice_tail;
        context.import_credit = self.import_credit;
        #[cfg(feature = "testing")]
        {
            context.step_observation = self.step_observation;
        }
    }
}

/// # Safety
/// The current task owns its context and has settled prior work.
pub unsafe fn contained_checkpoint(context: *mut Context, site: u64) -> bool {
    // SAFETY: this task pins its cause chain and request flag.
    unsafe {
        if (*context).contained_release || !(*context).causes.is_empty() {
            return true;
        }
        crate::tasks::before_commit();
        crate::tasks::check_cancel(context, site) == 0
    }
}

/// Settle a sequence of individual steps, including guest fuel already spent.
/// # Safety
/// `context` is the running task's.
pub unsafe fn take_many(context: *mut Context, mut count: u64, site: u64) -> bool {
    // A charge inside the window leaves it positive, so it ends no slice.
    if count < unsafe { window_left(&*context) } {
        unsafe { (*context).steps -= count as i64 };
        return true;
    }
    while count != 0 {
        let n = count.min(unsafe { window_left(&*context) }.max(1));
        count -= n;
        unsafe {
            (*context).steps -= n as i64;
            if (*context).steps <= 0 && hirsel_core_step_out(context, site) != 0 {
                return false;
            }
        }
    }
    true
}

mod work;
pub use work::{
    NestedWork, WorkCursor, advance_flow, hirsel_core_work_begin, hirsel_core_work_next,
    hirsel_core_work_open, hirsel_core_work_progress, run_work, take_charge, take_work,
};

unsafe fn refuse(ctx: &mut Context, site: u64) {
    #[cfg(feature = "testing")]
    if let Some(obs) = &mut ctx.step_observation {
        obs.refusal.get_or_insert(site);
    }
    #[expect(clippy::unwrap_used, reason = "a refusal has an open scope")]
    let current = ctx.step_bounds.last_mut().unwrap();
    let budget = current.exhaust();
    let id = current.id();
    #[cfg(feature = "prof")]
    crate::mem_prof::step_refused();
    ctx.steps = 0;
    let mut cause = cause::Cause::new(cause::OUT_OF_TIME, site);
    cause.message.data = std::ptr::without_provenance_mut(budget as usize);
    cause.message.len = id;
    // SAFETY: the failed step owns the active obligation's primary cell.
    unsafe { causes::record(ctx, cause) };
}

/// # Safety
/// The current task owns the context and has flushed its native step counter.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_work_steps(
    context: *mut Context,
    units: u64,
    shift: u64,
    weight: u64,
    site: u64,
) -> u8 {
    u8::from(!unsafe { take_work(context, Work::from_operands(shift, weight), &[units], site) })
}

/// # Safety
/// Called immediately after a source Step decremented the flushed window to <= 0.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_step_out(context: *mut Context, site: u64) -> u8 {
    // SAFETY: the engine supplies the exclusively running task's context.
    let ctx = unsafe { &mut *context };
    if ctx.execution_ended() {
        crate::run_stop::leave_on_ended();
    }
    // The window is spent (0) or a step outran it (< 0): end a full slice,
    // then draw for any unpaid step and the rest of the slice.
    // The dispatcher accesses the same context to suspend and resume it.
    while unsafe { (*context).steps } <= 0 {
        // SAFETY: this iteration owns the window until the next switch.
        let ctx = unsafe { &mut *context };
        if ctx.step_slice_tail == 0 {
            ctx.step_slice_tail = SLICE;
            // SAFETY: no context reference spans the switch.
            unsafe { crate::tasks::step_checkpoint() };
            continue;
        }
        if ctx.import_credit == Some(0) && ctx.steps == 0 {
            ctx.import_credit = Some(INTERVAL);
            // SAFETY: after any slice switch, before drawing more steps.
            if !unsafe { contained_checkpoint(context, site) } {
                return 1;
            }
            continue;
        }
        if draw(ctx) != 0 {
            continue;
        }
        if ctx.steps == 0 {
            // Nothing left to lend: the next step is refused here.
            return 0;
        }
        // SAFETY: this task owns its active obligation.
        unsafe { refuse(ctx, site) };
        return 1;
    }
    0
}

#[test]
fn isolated_subcalls_preserve_slice_phase_and_bounds_across_charged_work() {
    let mut ctx = crate::context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let mut slot = Slot::new();
    // SAFETY: `ctx` is exclusively owned and `slot` outlives the scope.
    unsafe {
        assert!(enter_at(&mut ctx, slot.get(), 100, 1));
        assert!(take_many(&mut ctx, 17, 2));
        let steps_before = ctx.steps;
        let tail_before = ctx.step_slice_tail;
        let remaining_before = remaining(&ctx);
        assert_eq!(remaining_before, Some(83));

        // Repeat enough isolated sub-calls with charged work (which flushes
        // `steps` into `step_slice_tail` via `hirsel_core_work_open -> admit
        // -> flush`) to catch any leaked tail or oversized window.
        for _ in 0..8 {
            let saved = isolate(&mut ctx);
            assert!(ctx.step_bounds.is_empty());
            assert_eq!(ctx.steps, SLICE as i64);
            assert_eq!(ctx.step_slice_tail, 0);

            let mut cursor = std::mem::MaybeUninit::<NestedWork>::uninit();
            assert_eq!(
                hirsel_core_work_open(&raw mut ctx, cursor.as_mut_ptr(), 1024, 0, 16, 3),
                0
            );
            let mut cursor = cursor.assume_init();
            assert_eq!(
                hirsel_core_work_progress(&raw mut ctx, &raw mut cursor, 1024, 1),
                0
            );
            assert!(ctx.step_slice_tail <= SLICE);
            assert!(window_left(&ctx) + ctx.step_slice_tail <= SLICE);

            saved.restore(&mut ctx);
            assert_eq!(ctx.steps, steps_before);
            assert_eq!(ctx.step_slice_tail, tail_before);
            assert_eq!(remaining(&ctx), remaining_before);
        }

        leave(&mut ctx);
        assert!(ctx.step_bounds.is_empty());
        assert_eq!(window_left(&ctx) + ctx.step_slice_tail, SLICE - 17);
    }
}

#[test]
fn post_import_checkpoint_defers_release_and_preserves_a_recorded_failure() {
    let mut ctx = crate::context::new(1 << 20);
    causes::task_start(&mut ctx).unwrap();
    let before = ctx.available();
    let primary = ctx.primary.as_ref().unwrap().as_ptr();
    // SAFETY: this test owns a started task and its exclusive cause cell.
    unsafe {
        enter_import(&mut ctx);
        assert!(take_many(&mut ctx, 1, 41));
        ctx.cancel_requested.store(true, Ordering::Release);
        leave_import(&mut ctx);
        assert!(ctx.import_credit.is_none());
        ctx.contained_release = true;
        assert!(contained_checkpoint(&mut ctx, 42));
        assert!(ctx.cancel_requested.load(Ordering::Acquire));
        assert!(ctx.causes.is_empty());
        ctx.contained_release = false;
        assert!(!contained_checkpoint(&mut ctx, 43));
        assert_eq!(ctx.causes.tail_ptr(), primary.cast_const());
        ctx.cancel_requested.store(true, Ordering::Release);
        assert!(contained_checkpoint(&mut ctx, 44));
        assert!(ctx.cancel_requested.load(Ordering::Acquire));
        assert_eq!(
            ctx.causes
                .iter()
                .map(|c| (c.kind(), c.site))
                .collect::<Vec<_>>(),
            [(cause::CANCELLED, 43)]
        );
        assert_eq!(ctx.available(), before);
    }
}
