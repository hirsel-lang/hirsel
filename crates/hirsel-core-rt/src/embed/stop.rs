//! In-process `Process` stop provider for embedded Places (no SIGINT/SIGTERM signal handlers).
use hirsel_rt_host::provider::deliver;
use hirsel_rt_kernel::provider::{Outcome, Provider, Request, STEP_PENDING, Step, Wait};
use hirsel_rt_kernel::run_stop::Execution;
use hirsel_rt_kernel::tasks::Outside;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

#[derive(Default)]
pub(super) struct StopState {
    pub(super) stopped: bool,
    pub(super) tokens: BTreeMap<u64, Outside>,
}

pub(crate) struct EmbedStopProvider {
    pub(super) state: Arc<Mutex<StopState>>,
    provider: Provider,
}

// SAFETY: `provider.state` points to the pinned `Arc<Mutex<StopState>>` inside this struct.
unsafe impl Send for EmbedStopProvider {}
unsafe impl Sync for EmbedStopProvider {}

impl EmbedStopProvider {
    pub(crate) fn new() -> Box<Self> {
        let state = Arc::new(Mutex::new(StopState::default()));
        let ptr = Arc::as_ptr(&state).cast_mut().cast();
        Box::new(Self {
            state,
            provider: Provider {
                state: ptr,
                wait: embed_stop_wait,
                issue: embed_stop_issue,
                resume: embed_stop_issue,
                abort: embed_stop_abort,
                deliver,
            },
        })
    }

    pub(crate) fn provider_ptr(&self) -> *const Provider {
        &self.provider
    }
}

pub(super) fn notify_process_stop(state: &Mutex<StopState>, owner: &Execution) {
    let tokens = {
        let mut state = state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.stopped = true;
        std::mem::take(&mut state.tokens)
    };
    for (token, outside) in tokens {
        hirsel_rt_kernel::readiness::ready_execution(&owner.generation.end, token);
        drop(outside);
    }
}

unsafe extern "C" fn embed_stop_wait(_: *mut u8, _: *mut Request, _: u64) -> Wait {
    Wait::default()
}

unsafe extern "C" fn embed_stop_issue(state: *mut u8, _: *mut Request, token: u64) -> Step {
    // SAFETY: `EmbedStopProvider` pins `Mutex<StopState>` for the whole generation.
    let mut g = unsafe { &*state.cast::<Mutex<StopState>>() }
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if g.stopped {
        Step::default()
    } else {
        g.tokens.entry(token).or_insert_with(Outside::begin);
        Step {
            kind: STEP_PENDING,
            ..Step::default()
        }
    }
}

unsafe extern "C" fn embed_stop_abort(
    state: *mut u8,
    _: *mut Request,
    token: u64,
    _: u8,
) -> Outcome {
    // SAFETY: `EmbedStopProvider` pins `Mutex<StopState>` for the whole generation.
    let removed = unsafe { &*state.cast::<Mutex<StopState>>() }
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .tokens
        .remove(&token);
    drop(removed);
    Outcome::CANCELLED
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;

    #[test]
    fn embed_stop_pending_holds_outside_guard_until_abort() {
        let provider = EmbedStopProvider::new();
        let ptr = provider.provider_ptr();
        // SAFETY: `embed_stop_issue` and `embed_stop_abort` ignore the request pointer.
        let step = unsafe { ((*ptr).issue)((*ptr).state, ptr::null_mut(), 91) };
        assert_eq!(step.kind, STEP_PENDING);
        assert_eq!(
            provider
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .tokens
                .len(),
            1
        );
        // SAFETY: aborting releases the pending token and its `Outside` guard.
        let _ = unsafe { ((*ptr).abort)((*ptr).state, ptr::null_mut(), 91, 0) };
        assert!(
            provider
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .tokens
                .is_empty()
        );
    }
}
