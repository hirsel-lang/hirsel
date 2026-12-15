//! A prepared step's reserve (PACK-14, prepared steps): one funded FAIL-16
//! cause cell and its own isolate frame, admitted once outside service. A
//! step enters with neither allocator calls, frees, locks nor charges, and is
//! refused before invocation only once a caught failure has spent the cell.
//! Depth never refuses: the frame is intrusive, and the step's own bound, like
//! every lexical scope, lives in its caller's frame ([`crate::steps::Bounds`]).
//! Published outer accounts are lock-free.
//!
//! Every row passes the reserve as one word, its address, and charges at most
//! the logical cause cell (`ISOLATE_CELL`, the layout's `CAUSE_CELL`); the
//! reserve record and the step bound's slot are physical only.
use crate::{
    Context,
    causes::{self, Cell, OwnedCell},
    isolate::{self, IsolateCatch, IsolateEnter, Reservation},
};

pub struct Reserve {
    /// The funded cell a failure that uses the current obligation takes.
    /// `None` once spent, until `refill`.
    cell: Option<OwnedCell>,
    frame: Reservation,
}

/// Admit a reserved cause cell: the cell's 32 bytes move from the current
/// limit to a record of their own, as a caught isolate's cell does, so the
/// charge follows the cell wherever it is released.
fn funded(context: &mut Context) -> Result<OwnedCell, u64> {
    context
        .current
        .isolate_reserve()
        .map_err(|capacity| capacity.available)?;
    Ok(causes::ReservedStorage::new_uninit().write(Cell::reserved(context.current.isolate_keep())))
}

/// Whether the innermost open isolate frame is a prepared step's: the
/// literals its entry materializes borrow the image its `Prepared` pins.
pub(crate) fn in_step(context: &Context) -> bool {
    context.scratch.is_some_and(|scratch| {
        // SAFETY: the task's scratch and every frame linked on it are live.
        unsafe { scratch.as_ref().isolates.as_ref() }.is_some_and(|top| top.storage.is_none())
    })
}

/// The reserve a row's word addresses.
/// # Safety
/// `word` came from `hirsel_core_reserve_new` and the reserve is not dropped.
unsafe fn reserve<'a>(word: u64) -> &'a mut Reserve {
    // SAFETY: the caller exclusively owns the live reserve at `word`.
    unsafe { &mut *(word as usize as *mut Reserve) }
}

/// Create a spent reserve outside service and return its word. It charges
/// nothing; the first `hirsel_core_reserve_refill` admits its cell. The task's
/// scratch, which links the step's frame, exists from here on.
/// # Safety
/// `context` is the running task's, which the engine owns exclusively.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_new(context: *mut Context) -> u64 {
    // SAFETY: the engine owns this task context exclusively at every runtime row.
    unsafe { &mut *context }.scratch_mut();
    Box::into_raw(Box::new(Reserve {
        cell: None,
        frame: Reservation::vacant(),
    })) as usize as u64
}

/// Admit a spent reserve's cell outside service. A full reserve is charged
/// nothing. Refusal is a value: the reserve stays spent, nothing is charged,
/// and `available` is the limit's room against the cell's charge.
/// # Safety
/// `context` is the running task's; `word` is a live reserve with no open step.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_refill(
    context: *mut Context,
    word: u64,
) -> IsolateEnter {
    // SAFETY: the caller passes its live context and exclusively owned reserve.
    let (context, reserve) = unsafe { (&mut *context, reserve(word)) };
    if reserve.cell.is_none() {
        match funded(context) {
            Ok(cell) => reserve.cell = Some(cell),
            Err(available) => {
                return IsolateEnter {
                    entered: false,
                    available,
                };
            }
        }
    }
    IsolateEnter {
        entered: true,
        available: 0,
    }
}

/// Open the step's isolate frame. Refused as `{false, 0}`, with nothing
/// changed, exactly when a caught failure spent the cell;
/// `hirsel_core_reserve_refill` restores it outside service. At any depth the
/// step's own bound then opens in place.
/// # Safety
/// `context` is the running task's; `word` is a live reserve with no open step.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_enter(
    context: *mut Context,
    word: u64,
) -> IsolateEnter {
    IsolateEnter {
        // SAFETY: the caller passes its live context and exclusively owned reserve.
        entered: unsafe { enter(&mut *context, word) },
        available: 0,
    }
}

/// # Safety
/// `word` is the task's exclusively owned reserve with no open step.
#[inline(always)]
pub unsafe fn enter(context: &mut Context, word: u64) -> bool {
    // SAFETY: the caller owns the live reserve.
    let reserve = unsafe { reserve(word) };
    if reserve.cell.is_some() {
        debug_assert!(
            context.scratch.is_some(),
            "hirsel_core_reserve_new made the scratch"
        );
        reserve.frame.open(context, None);
        true
    } else {
        false
    }
}

/// Close a returned step. The cell stays in the reserve, still funded.
/// # Safety
/// `word`'s frame is the context's top isolate frame and its body returned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_leave(context: *mut Context, _word: u64) {
    // SAFETY: the producer closes the reserve's own top frame.
    unsafe { leave(&mut *context) }
}

/// # Safety
/// The top frame belongs to the reserve whose body just returned.
#[inline]
pub unsafe fn leave(context: &mut Context) {
    // SAFETY: the caller holds the returned step's open frame.
    let frame = unsafe { isolate::close(context) };
    context.causes = std::mem::take(&mut frame.saved);
}

/// Catch a failed step under FAIL-16. When the body used the current
/// obligation's cell, the reserve's funded cell takes its place and the
/// reserve is spent; otherwise the cell stays. Cancellation passes through.
/// # Safety
/// `word`'s frame is the context's top isolate frame and the failed body's
/// cleanup has completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_catch(
    context: *mut Context,
    word: u64,
) -> IsolateCatch {
    // SAFETY: the handler runs after the body's cleanup; the reserve is live.
    unsafe {
        let context = &mut *context;
        let cell = &mut reserve(word).cell;
        let frame = isolate::close(context);
        isolate::settle(
            context,
            frame,
            |_, _| {
                #[expect(clippy::expect_used, reason = "enter required a funded cell")]
                cell.take().expect("a funded reserve cell")
            },
            |_, _| {},
        )
    }
}

/// Release a reserve outside service: a funded cell's charge returns to the
/// limit that paid it. A cell already handed to a caught failure stays valid
/// until that chain drops. A run stop that abandoned the step with its frame
/// open leaves the frame linked, or unlinked by the context's teardown; either
/// way the reserve releases here.
/// # Safety
/// `context` is the running task's; `word` came from `hirsel_core_reserve_new`
/// and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_reserve_drop(context: *mut Context, word: u64) {
    // SAFETY: the caller transfers its exclusively owned reserve.
    let mut reserve = unsafe { Box::from_raw(word as usize as *mut Reserve) };
    // SAFETY: the caller owns the live context exclusively.
    if let Some(scratch) = unsafe { (*context).scratch_ref_mut() } {
        let target: *mut Reservation = &mut reserve.frame;
        let mut link: *mut *mut Reservation = &mut scratch.isolates;
        // SAFETY: every linked frame is live in its box or reserve.
        unsafe {
            while !(*link).is_null() {
                if *link == target {
                    *link = reserve.frame.below;
                    break;
                }
                link = &mut (**link).below;
            }
        }
    }
    drop(reserve);
}
