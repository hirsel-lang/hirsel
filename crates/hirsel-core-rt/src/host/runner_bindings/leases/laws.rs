use super::*;
use hirsel_core_ids::ContentHash;
use hirsel_rt_host::entry::ServingExecution as _;
use hirsel_rt_host::runner_bindings::Installed;
use hirsel_rt_host::runner_bindings::RunnerOperands;
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::run_stop::Execution;
use std::ffi::c_void;
use std::io;
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::ptr::null_mut;
use std::sync::Arc;

struct Table(u8);

impl Installed for Table {
    fn handoff(&self) -> (usize, ContentHash) {
        (0, ContentHash([self.0; 32]))
    }

    unsafe fn take(&self, _: *mut Context, _: *mut c_void, _: u64) -> u8 {
        0
    }

    unsafe fn invoke(
        &self,
        _: &Execution,
        _: *mut Context,
        _: *mut c_void,
        _: u64,
        _: RunnerOperands,
    ) -> u8 {
        unreachable!()
    }
}

fn serves(execution: &Execution, id: u64, table: &Arc<dyn Installed>) -> bool {
    dispatch(execution, id, false).is_some_and(|found| std::ptr::addr_eq(found, Arc::as_ptr(table)))
}

/// A contained serving Execution and the peer ends of its front and control sockets.
fn serving() -> (Arc<Execution>, [UnixStream; 2]) {
    let (front, front_peer) = UnixStream::pair().unwrap();
    let (control, control_peer) = UnixStream::pair().unwrap();
    let execution = Arc::new(Execution::contained());
    execution
        .install_serving_startup(Arc::new(
            hirsel_rt_host::entry::ServingStartup::new(
                front,
                control,
                std::num::NonZeroU64::new(1).unwrap(),
                &hirsel_core_ids::launch::Metadata::source("test", 1, false),
                None,
            )
            .unwrap(),
        ))
        .unwrap();
    (execution, [front_peer, control_peer])
}

/// One current and one staged generation, no dispatch to
/// the candidate before the cut, and an abandoned candidate leaves OLD serving.
#[test]
fn staged_generation_dispatches_only_after_publication() {
    let (execution, _peers) = serving();
    let old: Arc<dyn Installed> = Arc::new(Table(1));
    let new: Arc<dyn Installed> = Arc::new(Table(1));
    let stage = |table: &Arc<dyn Installed>| unsafe {
        StagedRegistration::stage(&execution, table.clone())
    };
    let refusal = |table: &Arc<dyn Installed>| match stage(table).err().unwrap() {
        StageRefusal::Refused(kind) => kind,
        draining => panic!("{draining:?}"),
    };
    let take_next =
        |staged| unsafe { take(&execution, null_mut(), null_mut(), old.handoff(), staged) };
    assert_eq!(refusal(&new), ErrorKind::NotFound);
    let cold = unsafe { RegistrationLease::install(&execution, old.clone()) }.unwrap();
    assert!(
        !serves(&execution, 1, &old),
        "untaken registration dispatched"
    );
    assert_eq!(refusal(&new), ErrorKind::InvalidInput);
    assert_eq!(take_next(false), 0);
    assert!(serves(&execution, 1, &old));
    let other_output: Arc<dyn Installed> = Arc::new(Table(2));
    assert_eq!(refusal(&other_output), ErrorKind::InvalidData);

    let candidate = stage(&new).unwrap();
    assert_eq!(refusal(&new), ErrorKind::WouldBlock);
    assert_eq!(take_next(true), 0);
    assert!(dispatch(&execution, candidate.0.record.id, false).is_none());
    drop(candidate);
    assert!(
        serves(&execution, 1, &old),
        "abandoned candidate disturbed OLD"
    );

    let refused = stage(&new).unwrap();
    let id = refused.0.record.id;
    assert_eq!(take_next(true), 0);
    let cut: io::Result<((), _)> = refused.publish(|| Err(ErrorKind::Other.into()));
    assert!(cut.is_err());
    assert!(serves(&execution, 1, &old) && dispatch(&execution, id, false).is_none());

    let cut: io::Result<((), _)> = stage(&new).unwrap().publish(|| Ok(()));
    assert!(cut.is_err(), "published a candidate Runner never checked");

    let staged = stage(&new).unwrap();
    let id = staged.0.record.id;
    assert_eq!(take_next(true), 0);
    let ((), current) = staged.publish(|| io::Result::Ok(())).unwrap();
    assert!(serves(&execution, id, &new));
    assert!(
        serves(&execution, 1, &old),
        "OLD's draining Units lost dispatch"
    );
    // PACK-17 custody: a handle names its own Execution's generation. An
    // unrelated Execution whose own first registration reuses id 1 neither
    // dispatches these generations nor retires the draining one.
    let (unrelated, _unrelated_peers) = serving();
    let theirs: Arc<dyn Installed> = Arc::new(Table(1));
    let their_cold = unsafe { RegistrationLease::install(&unrelated, theirs.clone()) }.unwrap();
    assert_eq!(
        unsafe { take(&unrelated, null_mut(), null_mut(), theirs.handoff(), false) },
        0
    );
    assert!(
        dispatch(&unrelated, id, false).is_none(),
        "redeemed another generation"
    );
    assert!(serves(&unrelated, 1, &theirs) && !serves(&unrelated, 1, &old));
    retire(&unrelated, 1);
    assert!(!cold.retired() && serves(&execution, 1, &old));
    drop(their_cold);
    assert_eq!(
        stage(&new).err(),
        Some(StageRefusal::Draining(1)),
        "a third generation staged while OLD drains"
    );
    retire(&execution, id);
    assert!(!current.retired(), "retired the serving generation");
    retire(&execution, 1);
    assert!(cold.retired());
    assert!(dispatch(&execution, 1, false).is_none() && serves(&execution, id, &new));
    drop(cold);
    assert!(serves(&execution, id, &new));
    drop(stage(&old).unwrap());
    drop(current);
}

#[test]
fn cold_and_staged_handoffs_cannot_redeem_each_other_or_repeat() {
    let (execution, _peers) = serving();
    let old: Arc<dyn Installed> = Arc::new(Table(3));
    let next: Arc<dyn Installed> = Arc::new(Table(3));
    let _lease = unsafe { RegistrationLease::install(&execution, old.clone()) }.unwrap();
    let attempt = |staged| {
        let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
        hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
        // This fixture's handoff never reads or writes an output.
        unsafe { take(&execution, &mut ctx, null_mut(), old.handoff(), staged) }
    };
    assert_eq!(attempt(true), 1);
    assert_eq!(attempt(false), 0);
    assert_eq!(attempt(false), 1);
    let _candidate = unsafe { StagedRegistration::stage(&execution, next) }.unwrap();
    assert_eq!(attempt(false), 1);
    assert_eq!(attempt(true), 0);
    assert_eq!(attempt(true), 1);
}

#[test]
fn scoped_take_uses_resident_context_and_fences_only_granted_dispatch() {
    use hirsel_rt_host::runner_bindings::candidate::{Owner, Scope, Supplier};
    use std::sync::atomic::{AtomicU64, Ordering::SeqCst};

    struct Adapter(Arc<AtomicU64>);
    // SAFETY: this fixture transfers just the registration handle into a u64.
    unsafe impl Supplier for Adapter {
        unsafe fn take(
            &self,
            ctx: *mut Context,
            out: *mut c_void,
            table: *mut u8,
            handle: u64,
        ) -> u8 {
            assert_eq!(ctx.cast::<u8>(), table);
            assert_eq!(self.0.swap(handle, SeqCst), 0);
            unsafe { out.cast::<u64>().write(handle) };
            0
        }
        fn pause(&self, _: std::time::Instant) -> bool {
            true
        }
        fn resume(&self) {}
        fn revoke(&self) {
            self.0.store(u64::MAX, SeqCst);
        }
        fn join(&self) {
            assert_eq!(self.0.load(SeqCst), u64::MAX);
        }
    }

    struct Directory(Arc<Scope>, usize);
    impl Installed for Directory {
        fn handoff(&self) -> (usize, ContentHash) {
            (99, ContentHash([7; 32]))
        }
        unsafe fn take(&self, ctx: *mut Context, out: *mut c_void, handle: u64) -> u8 {
            unsafe { self.0.take(ctx, out, self.1 as *mut u8, handle) }
        }
        unsafe fn invoke(
            &self,
            _: &Execution,
            _: *mut Context,
            _: *mut c_void,
            _: u64,
            _: RunnerOperands,
        ) -> u8 {
            unreachable!()
        }
    }

    let (execution, _peers) = serving();
    let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
    hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
    let old: Arc<dyn Installed> = Arc::new(Table(7));
    let _cold = unsafe { RegistrationLease::install(&execution, old.clone()) }.unwrap();
    assert_eq!(
        unsafe { take(&execution, &mut ctx, null_mut(), old.handoff(), false) },
        0
    );
    let observed = Arc::new(AtomicU64::new(0));
    let digest = ContentHash([9; 32]);
    let owner = Owner::new(Box::new(Adapter(observed.clone())), digest, old.handoff().1);
    let scope = owner.scope().clone();
    assert!(scope.matches(digest, old.handoff().1));
    assert!(!scope.matches(ContentHash([8; 32]), old.handoff().1));
    assert!(!scope.matches(digest, ContentHash([8; 32])));
    let directory = Directory(scope.clone(), std::ptr::from_mut(&mut ctx).addr());
    let stage = unsafe { StagedRegistration::stage(&execution, Arc::new(directory)) }.unwrap();
    let id = stage.0.record.id;
    assert!(stage.0.record.bind(scope.clone()));
    assert!(owner.bind(id));
    assert!(!owner.bind(id + 1));
    let mut out = 0u64;
    let refused = |witness| {
        let mut task = hirsel_rt_kernel::context::new(1 << 20);
        hirsel_rt_kernel::causes::task_start(&mut task).unwrap();
        let mut untouched = 0u64;
        let status = unsafe {
            take(
                &execution,
                &mut task,
                (&raw mut untouched).cast(),
                witness,
                true,
            )
        };
        assert_eq!(status, 1);
        assert_eq!(untouched, 0);
    };
    refused((0, ContentHash([5; 32])));
    assert_eq!(observed.load(SeqCst), 0);
    assert_eq!(
        unsafe {
            take(
                &execution,
                &mut ctx,
                (&raw mut out).cast(),
                old.handoff(),
                true,
            )
        },
        0
    );
    refused(old.handoff());
    assert_eq!(out, id);
    assert_eq!(observed.load(SeqCst), id);
    assert!(dispatch(&execution, id, true).is_none());
    let ((), _active) = stage.publish(|| io::Result::Ok(())).unwrap();
    assert!(dispatch(&execution, id, true).is_none());
    assert!(owner.publish());
    assert!(dispatch(&execution, id, true).is_some());
    assert!(!scope.permits(id - 1));
    scope.revoke();
    owner.resume();
    assert!(!owner.publish());
    assert!(dispatch(&execution, id, true).is_none());
    assert!(dispatch(&execution, id, false).is_some());
    assert!(serves(&execution, 1, &old));
}
