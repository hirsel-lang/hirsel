use crate::{
    Context,
    causes::{self, Causes, Cell, OwnedCell},
};
/// An open isolate frame on its task's intrusive isolate stack. An ordinary
/// isolate's frame is a recycled box holding its cell; a prepared step's frame
/// lives in its [`crate::reserve::Reserve`], so entering never grows a stack.
pub(crate) struct Reservation {
    pub(crate) below: *mut Reservation,
    /// An ordinary isolate's reserved cell, debited from the context's current
    /// limit (`Funding::isolate_reserve`) until it returns or catches. A
    /// prepared frame has none: its reserve holds an already-funded cell.
    pub(crate) storage: Option<causes::ReservedStorage>,
    pub(crate) saved: Causes,
    pub(crate) obligation: *mut causes::Resource,
    pub(crate) used: bool,
    /// The stack limit at entry, restored when the isolate returns or catches
    /// (FAIL-17: it takes back the cleanup margin a `Stack` refusal released).
    pub(crate) stack_limit: usize,
}

impl Reservation {
    pub(crate) const fn vacant() -> Self {
        Self {
            below: std::ptr::null_mut(),
            storage: None,
            saved: Causes::new(),
            obligation: std::ptr::null_mut(),
            used: false,
            stack_limit: 0,
        }
    }

    /// Open this frame on top of `context`'s isolate stack, moving the live
    /// chain aside.
    pub(crate) fn open(&mut self, context: &mut Context, storage: Option<causes::ReservedStorage>) {
        self.storage = storage;
        self.saved = std::mem::take(&mut context.causes);
        self.obligation = context.active_resource;
        self.used = false;
        self.stack_limit = context.stack_limit;
        let scratch = context.scratch_mut();
        self.below = scratch.isolates;
        scratch.isolates = self;
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct IsolateEnter {
    pub entered: bool,
    pub available: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct IsolateCatch {
    pub causes: *mut causes::Cell,
    pub status: u8,
}

fn release_unused(context: &mut Context, storage: causes::ReservedStorage) {
    context.current.isolate_refund();
    context
        .scratch_mut()
        .spare_isolate_cell
        .get_or_insert(storage);
}

/// Unlink the top frame and restore the stack limit it saved.
/// # Safety
/// The context has an open isolate frame.
pub(crate) unsafe fn close(context: &mut Context) -> &'static mut Reservation {
    let scratch = context.scratch_mut();
    // SAFETY: the producer pairs every close with an open frame, which stays
    // live in its box or reserve until it is recycled or reopened.
    let frame = unsafe { &mut *scratch.isolates };
    scratch.isolates = frame.below;
    crate::stack::restore(context, frame.stack_limit);
    frame
}

/// The shared FAIL-16 settlement of a failed body. `install` supplies the
/// replacement obligation cell when the body used the current one; otherwise
/// `unused` settles the frame's own cell.
pub(crate) fn settle(
    context: &mut Context,
    frame: &mut Reservation,
    install: impl FnOnce(&mut Context, &mut Reservation) -> OwnedCell,
    unused: impl FnOnce(&mut Context, &mut Reservation),
) -> IsolateCatch {
    let caught = std::mem::take(&mut context.causes);
    let cancelled = caught.iter().next().is_some_and(|cause| {
        cause.kind() == crate::cause::CANCELLED
            || (cause.kind() == crate::cause::OUT_OF_TIME
                && crate::steps::is_active(context, cause.message.len))
    });
    if cancelled {
        unused(context, frame);
        let mut restored = std::mem::take(&mut frame.saved);
        restored.append_chain(caught);
        context.causes = restored;
        return IsolateCatch {
            causes: std::ptr::null_mut(),
            status: 1,
        };
    }

    if caught.iter().any(|c| std::ptr::eq(c, context.root_refusal)) {
        context.root_refusal = std::ptr::null();
    }
    if frame.used {
        let cell = install(context, frame);
        if context.active_resource.is_null() {
            context.primary = Some(cell);
        } else {
            // SAFETY: an active resource is the live current finalizer's obligation.
            unsafe { (*context.active_resource).cell = Some(cell) };
        }
    } else {
        unused(context, frame);
    }
    context.causes = std::mem::take(&mut frame.saved);
    IsolateCatch {
        causes: caught.into_raw(),
        status: 0,
    }
}

/// Return an ordinary frame's box to its task's free list.
fn recycle(context: &mut Context, frame: &mut Reservation) {
    let scratch = context.scratch_mut();
    frame.below = scratch.free_isolates;
    scratch.free_isolates = frame;
}

/// Reserve the isolate's cause cell. Refusal is a value and leaves the context
/// and cause chain unchanged.
/// # Safety
/// `context` is the running task's, which the engine owns exclusively through the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_isolate_enter(context: *mut Context) -> IsolateEnter {
    // SAFETY: the engine owns this task context exclusively at every runtime row.
    unsafe {
        let context = &mut *context;
        if let Err(capacity) = context.current.isolate_reserve() {
            return IsolateEnter {
                entered: false,
                available: capacity.available,
            };
        }
        let scratch = context.scratch_mut();
        let storage = scratch
            .spare_isolate_cell
            .take()
            .unwrap_or_else(causes::ReservedStorage::new_uninit);
        let frame = if scratch.free_isolates.is_null() {
            Box::leak(Box::new(Reservation::vacant()))
        } else {
            let frame = &mut *scratch.free_isolates;
            scratch.free_isolates = frame.below;
            frame
        };
        frame.open(context, Some(storage));
        IsolateEnter {
            entered: true,
            available: 0,
        }
    }
}

/// Leave a returned isolate. Its unused reserved cell is refunded before the
/// scope is handed back to its parent and its saved chain is restored.
/// # Safety
/// `context` is the running task's. Its top isolate reservation came from
/// `hirsel_core_isolate_enter`, and that body returned normally.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_isolate_leave(context: *mut Context) {
    // SAFETY: the producer closes the top reservation only on a normal body return.
    unsafe {
        let context = &mut *context;
        let frame = close(context);
        #[expect(clippy::expect_used, reason = "an ordinary frame holds its cell")]
        release_unused(
            context,
            frame.storage.take().expect("ordinary isolate cell"),
        );
        context.causes = std::mem::take(&mut frame.saved);
        recycle(context, frame);
    }
}

/// Catch a failed isolate body and transfer its reservation cell according to
/// FAIL-16. Cancellation is passed through with the saved chain prepended.
/// # Safety
/// `context` is the running task's. Its top isolate reservation came from
/// `hirsel_core_isolate_enter`, and the failed body's cleanup has completed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_isolate_catch(context: *mut Context) -> IsolateCatch {
    // SAFETY: the handler is entered only after the body's cleanup completed.
    unsafe {
        let context = &mut *context;
        let frame = close(context);
        let caught = settle(
            context,
            frame,
            |context, frame| {
                #[expect(clippy::expect_used, reason = "an ordinary frame holds its cell")]
                let storage = frame.storage.take().expect("ordinary isolate cell");
                storage.write(Cell::reserved(context.current.isolate_keep()))
            },
            |context, frame| {
                #[expect(clippy::expect_used, reason = "an ordinary frame holds its cell")]
                release_unused(
                    context,
                    frame.storage.take().expect("ordinary isolate cell"),
                );
            },
        );
        recycle(context, frame);
        caught
    }
}

/// Transfer the cells of a delivered failure, including their original funding.
/// # Safety
/// The caller owns the running context and transfers its entire live cause chain.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_fail_causes(context: *mut Context, head: *mut Cell) -> u8 {
    // SAFETY: the consuming runtime row moves the head out of the Causes holder.
    unsafe { (*context).causes.append_chain(Causes::from_raw(head)) };
    1
}
