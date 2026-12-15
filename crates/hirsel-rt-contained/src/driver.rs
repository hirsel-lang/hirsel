//! All scheduling, charging and callback execution occurs on the task.
//! The short-lived host stack is used solely to poll the engine.
use super::{Charges, Context, State, host, steps};
use hirsel_core_contained::continuation::{Exchange, GuestMemory, Host, Owner, Stop};

impl Owner for State {
    type Charges = Charges;
    fn charges(&mut self) -> &mut Charges {
        &mut self.charges
    }
    fn exchange(&self) -> &Exchange {
        &self.exchange
    }
}

pub(super) struct Guard(*mut Context);
impl Guard {
    /// # Safety
    /// The active task pins its context until the guard is dropped.
    pub unsafe fn enter(context: *mut Context, release: bool, site: u64) -> Result<Self, Stop> {
        // SAFETY: the guard belongs to this task alone.
        unsafe {
            if (*context).contained_active {
                return Err(Stop::Boundary(b"contained trap: reentrant guest call"));
            }
            (*context).contained_active = true;
            (*context).contained_release = release;
            let guard = Self(context);
            if !steps::contained_checkpoint(context, site) {
                return Err(Stop::Recorded);
            }
            Ok(guard)
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // SAFETY: enter pins the context through this exit.
        unsafe {
            (*self.0).contained_active = false;
            (*self.0).contained_release = false;
        }
    }
}

pub(super) type Invoke<'a> =
    dyn FnMut(*mut Context, usize, u32, GuestMemory<'_>) -> Result<u32, Stop> + 'a;

pub(super) struct Task<'a> {
    pub context: *mut Context,
    pub site: u64,
    pub callback: Option<&'a mut Invoke<'a>>,
}

impl<'a> Host for Task<'a> {
    type Charges = Charges;

    unsafe fn scoped<F, R>(&mut self, frame: F, run: impl FnOnce(&mut Self, *mut F) -> R) -> R {
        // SAFETY: drive owns the single invocation and pins every operand.
        unsafe {
            hirsel_rt_kernel::foreign::contained::scoped(self.context, frame, |p| run(self, p))
        }
    }

    fn admit(&mut self, bytes: u64) -> impl FnOnce(&mut Charges) -> bool {
        // SAFETY: the poll returned Pending. No Store or charge-list borrow
        // spans the refusal event, which may dispatch another task.
        #[cfg(test)]
        unsafe {
            let local = 0u8;
            let (_, floor, top) = (*hirsel_rt_kernel::tasks::current_task())
                .stack
                .as_ref()
                .unwrap()
                .bounds();
            assert!((floor..top).contains(&(&raw const local).addr()));
        }
        let payer = unsafe { (*self.context).current.payer() };
        let result = payer.admit(Some(bytes));
        move |charges| match result {
            Ok(()) => {
                match charges.held.last_mut() {
                    Some((last, held)) if *last == payer => *held += bytes,
                    _ => charges.held.push((payer, bytes)),
                }
                true
            }
            Err(capacity) => {
                charges.refused = Some(capacity);
                false
            }
        }
    }

    fn on_stack<R>(&self, f: impl FnOnce() -> R) -> R {
        // SAFETY: only the synchronous poll of this entry runs here.
        unsafe {
            host(
                #[cfg(feature = "prof")]
                self.site,
                f,
            )
        }
    }
    fn access_poll(&self) -> impl Fn(&mut dyn FnMut()) + use<'a> {
        let owner = self.context;
        #[cfg(feature = "prof")]
        let site = self.site;
        move |poll| {
            if hirsel_rt_kernel::tasks::current_context() != owner {
                return;
            }
            // SAFETY: only the current task polls its parked import.
            unsafe {
                host(
                    #[cfg(feature = "prof")]
                    site,
                    poll,
                )
            };
        }
    }

    fn remaining(&self) -> Option<u64> {
        // SAFETY: the guard keeps the context live.
        steps::remaining(unsafe { &*self.context })
    }
    fn debit(&mut self, n: u64) -> Result<(), Stop> {
        // SAFETY: the engine has returned the task stack.
        unsafe { steps::take_many(self.context, n, self.site) }
            .then_some(())
            .ok_or(Stop::Recorded)
    }
    fn checkpoint(&mut self) -> Result<(), Stop> {
        // SAFETY: prior work settled on the current task.
        unsafe { steps::contained_checkpoint(self.context, self.site) }
            .then_some(())
            .ok_or(Stop::Recorded)
    }
    fn dispatch(&mut self, slot: usize, word: u32, bytes: GuestMemory<'_>) -> Result<u32, Stop> {
        let callback = self
            .callback
            .as_mut()
            .ok_or(Stop::Boundary(b"contained trap: host import"))?;
        // SAFETY: only the task has the flushed step window and access token.
        unsafe {
            steps::enter_import(&mut *self.context);
            let result = if steps::take_many(self.context, 1, self.site) {
                callback(self.context, slot, word, bytes)
            } else {
                Err(Stop::Recorded)
            };
            steps::leave_import(&mut *self.context);
            result
        }
    }
}

#[cfg(all(test, not(feature = "prof")))]
#[test]
fn parked_import_poll_carries_only_the_owner_pointer() {
    let owner = Task {
        context: std::ptr::null_mut(),
        site: 37,
        callback: None,
    };
    assert_eq!(
        std::mem::size_of_val(&owner.access_poll()),
        size_of::<*mut Context>()
    );
}
