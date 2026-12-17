use super::*;

/// A row is admitted once. A peer can spend the residual on the first
/// switch, so no later chunk may consult the balance to fund this row.
unsafe fn admit(ctx: &mut Context, count: u64, site: u64) -> Option<u64> {
    flush(ctx);
    if let Some(bound) = ctx.step_bounds.last_mut() {
        let Some(debit) = bound.take(|left| (left >= count).then_some(count)) else {
            // SAFETY: the caller holds the task's active obligation.
            unsafe { refuse(ctx, site) };
            return None;
        };
        #[cfg(feature = "testing")]
        if let Some(obs) = &mut ctx.step_observation {
            obs.steps = obs.steps.saturating_add(debit);
        }
        return Some(debit);
    }
    Some(count)
}

/// Advance work already paid for. No window is outstanding across a switch.
unsafe fn advance(context: *mut Context, count: u64, site: u64, imports: bool) -> bool {
    // SAFETY: the task owns its flushed context until each switch.
    unsafe {
        (*context).step_slice_tail -= count;
        if imports && let Some(credit) = &mut (*context).import_credit {
            *credit -= count;
        }
        if (*context).step_slice_tail == 0 {
            if (*context).execution_ended() {
                crate::run_stop::leave_on_ended();
            }
            (*context).step_slice_tail = SLICE;
            crate::tasks::step_checkpoint();
        }
        if imports && (*context).import_credit == Some(0) {
            (*context).import_credit = Some(INTERVAL);
            return contained_checkpoint(context, site);
        }
    }
    true
}

/// A stage has paid from its own copy. Only its owner's turn is affected.
/// # Safety
/// The owner has regained its context and released all stage temporaries.
pub unsafe fn advance_flow(context: *mut Context, mut count: u128) {
    if count == 0 {
        return;
    }
    // SAFETY: the owner has returned from private execution.
    unsafe {
        flush(&mut *context);
        while count > 0 {
            let part = count.min(u128::from((*context).step_slice_tail)) as u64;
            advance(context, part, 0, false);
            count -= u128::from(part);
        }
        draw(&mut *context);
    }
}

/// The first word is the next exclusive end in logical units. All other
/// words are private. A parked frame can be discarded without unwinding.
#[derive(Default)]
#[repr(C)]
pub struct WorkCursor {
    pub end: u64,
    units: u64,
    quantum: u64,
    site: u64,
    pending: u64,
    left: u64,
}

const _: () = assert!(size_of::<WorkCursor>() == 6 * size_of::<u64>());

fn room(ctx: &Context) -> u64 {
    ctx.step_slice_tail.min(ctx.import_credit.unwrap_or(SLICE))
}

#[cold]
#[inline(never)]
fn check_charge(work: Work, spans: &[u64], charged: u64) {
    work.assert_ceiling(spans, charged);
}

/// Pay a strict hit in place or return the entire charge for admission.
/// Even a zero charge with no window must go through the normal redraw.
#[inline(always)]
fn pay_window(ctx: &mut Context, work: Work, spans: &[u64]) -> Result<(), u64> {
    let count = work.steps_sum(spans);
    let before = ctx.steps;
    if before <= 0 || count >= before as u64 {
        return Err(count);
    }
    ctx.steps -= count as i64;
    if Work::check_ceiling() {
        check_charge(work, spans, (before - ctx.steps) as u64);
    }
    Ok(())
}

// Fixed weight, a semantic early exit or a charge with no local body.
#[inline(never)]
unsafe fn settle_paid(context: *mut Context, mut count: u64, site: u64) -> bool {
    // SAFETY: the owner has returned the window. No borrow spans advance.
    unsafe {
        while count != 0 {
            let n = count.min(room(&*context));
            if !advance(context, n, site, true) {
                return false;
            }
            count -= n;
        }
    }
    true
}

impl WorkCursor {
    #[inline(never)]
    unsafe fn begin_outside_window(
        context: *mut Context,
        work: Work,
        units: u64,
        site: u64,
        count: u64,
    ) -> Option<Self> {
        // SAFETY: this task owns its live obligation until settlement.
        let debit = unsafe { admit(&mut *context, count, site)? };
        if Work::check_ceiling() {
            check_charge(work, &[units], debit);
        }
        let mut cursor = Self {
            end: 0,
            units,
            quantum: work.quantum(),
            site,
            pending: 0,
            left: debit - work.weight,
        };
        // SAFETY: the task holds no live window until the last settlement.
        unsafe {
            if !settle_paid(context, work.weight, site) {
                draw(&mut *context);
                return None;
            }
            cursor.offer(&mut *context);
        }
        Some(cursor)
    }

    fn offer(&mut self, ctx: &mut Context) {
        if self.left == 0 {
            draw(ctx);
            return;
        }
        self.pending = self.left.min(room(ctx));
        self.left -= self.pending;
        self.end = if self.left == 0 {
            self.units
        } else {
            self.end + self.pending * self.quantum
        };
    }

    // Keep split-window advancement out of every specialized leaf loop.
    #[inline(never)]
    unsafe fn next(&mut self, context: *mut Context, finish: bool) -> bool {
        debug_assert_ne!(self.pending, 0);
        // SAFETY: only the task-private cursor and the raw context pointer
        // survive a switch. Advance also checks cancellation after resumption.
        unsafe {
            if !advance(context, self.pending, self.site, true) {
                draw(&mut *context);
                return false;
            }
            self.pending = 0;
            if finish {
                let ok = settle_paid(context, self.left, self.site);
                draw(&mut *context);
                return ok;
            }
            self.offer(&mut *context);
        }
        true
    }
}

/// # Safety
/// Called on the running task stack with its flushed context and a private
/// writable cursor. No other metering or scheduler entry until completion.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_work_begin(
    context: *mut Context,
    cursor: *mut WorkCursor,
    units: u64,
    shift: u64,
    weight: u64,
    site: u64,
) -> u8 {
    let work = Work::from_operands(shift, weight);
    // SAFETY: the task pins the cursor through this call.
    unsafe {
        let row = match pay_window(&mut *context, work, &[units]) {
            Ok(()) => WorkCursor {
                end: units,
                ..WorkCursor::default()
            },
            Err(count) => {
                let Some(row) = WorkCursor::begin_outside_window(context, work, units, site, count)
                else {
                    return 1;
                };
                row
            }
        };
        cursor.write(row);
    }
    0
}

/// # Safety
/// As for begin. Call once after each nonempty span, including the last.
/// A semantic early exit sets finish. Failure always terminates the row.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_work_next(
    context: *mut Context,
    cursor: *mut WorkCursor,
    finish: u64,
) -> u8 {
    // SAFETY: the live cursor belongs exclusively to this task.
    unsafe { u8::from((*cursor).pending != 0 && !(*cursor).next(context, finish != 0)) }
}

/// Rows containing nested charges must restore the normal step window
/// between spans. The next limit depends on the phase after the child.
#[repr(C)]
pub struct NestedWork {
    pub end: u64,
    units: u64,
    shift: u64,
    site: u64,
    settled: u64,
    bulk: u64,
}

const _: () = assert!(size_of::<NestedWork>() == size_of::<WorkCursor>());

/// When the window holds all remaining room, a strict advance would redraw
/// exactly the shortened window. On open the private balance funds the bulk
/// beyond the weight. On progress return the displaced window credit, since
/// the row already paid for those steps. Shared credit must remain visible.
fn advance_window(ctx: &mut Context, count: u64, debit: u64) -> Option<u64> {
    #[cfg(feature = "testing")]
    if ctx.step_observation.is_some() {
        return None;
    }
    let window = window_left(ctx);
    if count >= window || room(ctx) != 0 {
        return None;
    }
    match ctx.step_bounds.last_mut() {
        Some(Bound::Inline { balance, .. }) if !balance.exhausted => {
            balance.left = (balance.left + count).checked_sub(debit)?;
        }
        None => {}
        _ => return None,
    }
    ctx.steps -= count as i64;
    Some(window - count)
}

impl NestedWork {
    /// The caller has returned the window and holds the paid row.
    #[inline(never)]
    unsafe fn advance_flushed(context: *mut Context, count: u64, site: u64) -> Option<u64> {
        // SAFETY: no borrow spans a checkpoint. Restore the window even on cancellation.
        unsafe {
            let ok = settle_paid(context, count, site);
            let available = room(&*context);
            draw(&mut *context);
            ok.then_some(available)
        }
    }

    fn offer(&mut self, available: u64) {
        self.end = self.units.min(
            self.settled
                .saturating_add(available)
                .saturating_mul(1 << self.shift),
        );
    }
}

/// # Safety
/// The running task owns the flushed context and a private writable cursor.
/// Report progress before nested metering and refresh it afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_work_open(
    context: *mut Context,
    cursor: *mut NestedWork,
    units: u64,
    shift: u64,
    weight: u64,
    site: u64,
) -> u8 {
    let work = Work::from_operands(shift, weight);
    // SAFETY: admission ends before advancing the weight on the task stack.
    unsafe {
        let count = work.steps(units);
        let window = advance_window(&mut *context, weight, count);
        let debit = if window.is_some() {
            count
        } else if let Some(paid) = admit(&mut *context, count, site) {
            paid
        } else {
            return 1;
        };
        if Work::check_ceiling() {
            check_charge(work, &[units], debit);
        }
        let Some(available) = window.or_else(|| NestedWork::advance_flushed(context, weight, site))
        else {
            return 1;
        };
        let mut row = NestedWork {
            end: 0,
            units,
            shift: u64::from(work.shift),
            site,
            settled: 0,
            bulk: debit - weight,
        };
        row.offer(available);
        cursor.write(row);
    }
    0
}

/// # Safety
/// As for open. The cumulative completed units never decrease or exceed
/// the last offered end. Finish settles a semantic early result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_work_progress(
    context: *mut Context,
    cursor: *mut NestedWork,
    done: u64,
    finish: u64,
) -> u8 {
    // SAFETY: no context reference spans the checkpoint. The cursor is
    // disjoint from all scheduler and account state.
    unsafe {
        let row = &mut *cursor;
        let reached = if finish != 0 || done == row.units {
            row.bulk
        } else {
            (done >> row.shift).min(row.bulk)
        };
        let count = reached - row.settled;
        let Some(available) = advance_window(&mut *context, count, 0).or_else(|| {
            flush(&mut *context);
            NestedWork::advance_flushed(context, count, row.site)
        }) else {
            return 1;
        };
        row.settled = reached;
        row.offer(available);
    }
    0
}

/// Run each range of logical units before taking its turn.
/// # Safety
/// The running task owns the context. The callback accesses only immutable
/// inputs and private output. No resource needing cleanup may span a switch.
#[inline(always)]
pub unsafe fn run_work(
    context: *mut Context,
    work: Work,
    units: u64,
    site: u64,
    mut run: impl FnMut(std::ops::Range<u64>),
) -> bool {
    // SAFETY: the caller holds no scheduler borrow across the row.
    unsafe {
        let Err(count) = pay_window(&mut *context, work, &[units]) else {
            if units != 0 {
                run(0..units);
            }
            return true;
        };
        run_split_work(context, work, units, site, count, &mut run)
    }
}

// Strict hits keep the leaf operation inline. A split row shares the cursor
// and checkpoint loop across operations and runs the same leaf for each span.
#[inline(never)]
unsafe fn run_split_work(
    context: *mut Context,
    work: Work,
    units: u64,
    site: u64,
    count: u64,
    run: &mut dyn FnMut(std::ops::Range<u64>),
) -> bool {
    // SAFETY: the live cursor is private and no context borrow spans a switch.
    unsafe {
        let Some(mut row) = WorkCursor::begin_outside_window(context, work, units, site, count)
        else {
            return false;
        };
        let mut start = 0;
        while start < row.end {
            run(start..row.end);
            start = row.end;
            if !row.next(context, false) {
                return false;
            }
        }
    }
    true
}

/// Debit a row that has no interruptible body at this call site.
/// # Safety
/// The running task exclusively owns its context.
pub unsafe fn take_work(context: *mut Context, work: Work, units: &[u64], site: u64) -> bool {
    // SAFETY: there is no provider transaction or context borrow at the switch.
    unsafe {
        let Err(count) = pay_window(&mut *context, work, units) else {
            return true;
        };
        let Some(debit) = admit(&mut *context, count, site) else {
            return false;
        };
        if Work::check_ceiling() {
            check_charge(work, units, debit);
        }
        let ok = settle_paid(context, debit, site);
        draw(&mut *context);
        ok
    }
}

/// Admit an extra charge before issue. Provider operations retain their waits.
/// # Safety
/// The running task exclusively owns its context at the charge site.
pub unsafe fn take_charge(context: *mut Context, count: u64, site: u64) -> bool {
    // SAFETY: the caller holds no borrow across the checkpoint.
    unsafe { take_work(context, Work::from_operands(0, 0), &[count], site) }
}
