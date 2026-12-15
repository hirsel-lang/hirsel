//! Laws of the production hosted guest: a start goes through
//! [`DriverBoundary::launch`] into a real host pool and calls a real PACK-15
//! root of the selected arity, and the launch cell and the stop route observe
//! what the root published.

use super::boundary::*;
use super::boundary_laws::{Delivered, EVIDENCE, approval, delivered, start};
use super::host_laws::THUNK;
use super::pooled::{AbiError, Grants, Opened, PoolError, PoolGuest};
use super::{AdmittedDriver, ReleaseRefusal};
use hirsel_core_ids::host_op::DIR_READ_ONLY;
use hirsel_core_ids::launch::GrantKind;
use hirsel_core_layout::driver_abi::inventory::{GrantSlot, ResultLayout, RootAbi, SlotAbi};
use hirsel_rt_host::driver_host::{
    AdmitError, CustodyError, InputClass, LaunchCell, LaunchOutcome, Pins, RootControl, StopRoute,
};
use hirsel_rt_kernel::Context;
use hirsel_rt_kernel::entry::Grant;
use hirsel_rt_kernel::process::Config;
use hirsel_rt_kernel::run_stop::{Execution, current_execution};
use hirsel_rt_kernel::tasks::SchedulerProvider;
use hirsel_rt_kernel::units::HostPool;
use std::process::Command;
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const CHILD: &str = "HIRSEL_POOLED_GUEST_LAW";
const GLOW: u64 = 0b01;

/// A 16-byte place whose tag is its second word, so a reader of byte 0
/// would see `Ok` for every result.
const RESULT: ResultLayout = ResultLayout {
    size: 16,
    align: 8,
    charge: 16,
    tag: 8,
};

#[derive(Clone, Copy)]
pub(super) enum Reply {
    Ok,
    Error,
    Status(u8),
}

pub(super) type Body = Box<dyn FnOnce(&Probe) -> Reply + Send>;

/// What a root body sees of its own start.
pub(super) struct Probe {
    cell: Arc<LaunchCell>,
    opened: Opened,
    stops: Arc<AtomicUsize>,
}

struct Pending {
    body: Body,
    probe: Probe,
    called: Arc<Mutex<Option<Called>>>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Called {
    pub(super) words: Vec<u64>,
    zeroed: bool,
}

/// Bodies of admitted roots, by the address of their Execution.
static PENDING: Mutex<Vec<(usize, Pending)>> = Mutex::new(Vec::new());

fn take(execution: usize) -> Option<Pending> {
    let mut pending = PENDING.lock().unwrap();
    let at = pending.iter().position(|(owner, _)| *owner == execution)?;
    Some(pending.swap_remove(at).1)
}

/// # Safety
/// `place` is the root's 16-byte result place.
unsafe fn enter(place: *mut u8, words: Vec<u64>) -> u8 {
    let execution = current_execution().map(|e| ptr::from_ref(e).addr());
    let Some(pending) = execution.and_then(take) else {
        return 77;
    };
    // SAFETY: the guest allocated the place for this call.
    let place = unsafe { std::slice::from_raw_parts_mut(place, RESULT.size as usize) };
    *pending.called.lock().unwrap() = Some(Called {
        words,
        zeroed: place.iter().all(|byte| *byte == 0),
    });
    match (pending.body)(&pending.probe) {
        Reply::Ok => 0,
        Reply::Error => {
            place[RESULT.tag as usize] = 1;
            0
        }
        Reply::Status(status) => status,
    }
}

unsafe extern "C" fn light_root(_: *mut Context, place: *mut u8, dir: u64, lamp: u64) -> u8 {
    // SAFETY: as `enter`.
    unsafe { enter(place, vec![dir, lamp]) }
}

unsafe extern "C" fn begin_root(
    _: *mut Context,
    place: *mut u8,
    dir: u64,
    ticks: u64,
    lamp: u64,
    token: u64,
) -> u8 {
    // SAFETY: as `enter`.
    unsafe { enter(place, vec![dir, ticks, lamp, token]) }
}

/// The root of `key` and its address in the image's text.
fn root(key: &str) -> (usize, u64) {
    match key {
        "begin" => (begin_root as usize, u64::from(THUNK)),
        _ => (light_root as usize, 2),
    }
}

fn grant(kind: GrantKind, index: u32) -> SlotAbi {
    SlotAbi::Grant {
        kind: kind as u8,
        index,
    }
}

/// The compiled shapes: `begin` takes a Dir, a Clock, the provider word and
/// the producer's `token`.
fn roots(light: Vec<SlotAbi>, token: SlotAbi) -> Vec<RootAbi> {
    let shape = |key: &str, slots| RootAbi {
        key: key.to_owned(),
        result: RESULT,
        slots,
    };
    vec![
        shape(
            "begin",
            vec![
                grant(GrantKind::Dir, 0),
                grant(GrantKind::Clock, 0),
                SlotAbi::Provider,
                token,
            ],
        ),
        shape("light", light),
    ]
}

fn shapes() -> Vec<RootAbi> {
    roots(
        vec![grant(GrantKind::Dir, 0), SlotAbi::Provider],
        grant(GrantKind::Random, 0),
    )
}

/// The root's configuration grants a read-only Dir, a Clock and a Random, so
/// by the entry rule its Dir word is `1 | DIR_READ_ONLY`, its Clock `2` and
/// its Random `3`.
fn capabilities() -> Vec<Grant> {
    [
        (GrantKind::Dir, DIR_READ_ONLY),
        (GrantKind::Clock, 0),
        (GrantKind::Random, 0),
    ]
    .map(|(kind, handle)| Grant {
        kind: kind as u8,
        provider: ptr::null(),
        handle,
        terminal: false,
    })
    .into()
}

unsafe extern "C" fn report(_: *mut u8, _: *const u8, _: usize) {}

fn until(what: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !what() {
        if Instant::now() > deadline {
            return false;
        }
        std::thread::yield_now();
    }
    true
}

type During<'d> = Box<dyn FnOnce(&Session<'_>, u64) + Send + 'd>;

/// The production guest, recording the provider word it designated and
/// running `during` beside the root while the generation is live.
struct Witness<'p, 'd> {
    guest: PoolGuest<'p>,
    word: Option<u64>,
    during: Option<During<'d>>,
}

impl DriverGuest for Witness<'_, '_> {
    type Input = Option<u64>;
    type Error = PoolError;

    fn input(
        &mut self,
        slot: &GrantSlot,
        class: &InputClass,
        supply: &Supply<'_>,
    ) -> Option<Option<u64>> {
        let input = self.guest.input(slot, class, supply);
        if let Some(Some(word)) = input {
            self.word = Some(word);
        }
        input
    }

    fn run(
        &mut self,
        target: Target<'_>,
        inputs: Vec<Option<u64>>,
        session: &Session<'_>,
        control: &RootControl<'_>,
    ) -> Result<(), PoolError> {
        let guest = &mut self.guest;
        let Some(during) = self.during.take() else {
            return guest.run(target, inputs, session, control);
        };
        let word = self.word.expect("a provider word");
        std::thread::scope(|s| {
            let beside = s.spawn(move || during(session, word));
            let ran = guest.run(target, inputs, session, control);
            beside.join().unwrap();
            ran
        })
    }
}

pub(super) struct Case<'a> {
    pool: &'a HostPool,
    boundary: &'a DriverBoundary,
    delivered: &'a Delivered,
    /// Start this admitted release in place of `delivered`.
    pub(super) admitted: Option<&'a AdmittedDriver>,
    execution: u64,
    key: &'a str,
    approval: Approval,
    shapes: Vec<RootAbi>,
    cell: Arc<LaunchCell>,
    stops: Arc<AtomicUsize>,
    during: Option<During<'a>>,
}

pub(super) struct Run {
    pub(super) outcome: LaunchOutcome<PoolError>,
    ready: bool,
    stops: usize,
    pub(super) word: Option<u64>,
    pub(super) called: Option<Called>,
}

impl<'a> Case<'a> {
    pub(super) fn new(
        pool: &'a HostPool,
        boundary: &'a DriverBoundary,
        delivered: &'a Delivered,
        execution: u64,
        key: &'a str,
    ) -> Self {
        Self {
            pool,
            boundary,
            delivered,
            admitted: None,
            execution,
            key,
            approval: approval(21),
            shapes: shapes(),
            cell: Arc::default(),
            stops: Arc::default(),
            during: None,
        }
    }

    pub(super) fn run(self, body: Body) -> Result<Run, LaunchRefusal> {
        let capabilities = capabilities();
        let config = Config {
            launch: ptr::null(),
            describe_output: None,
            root_limit: 2 << 20,
            args: ptr::null(),
            args_len: 0,
            grants: ptr::null(),
            grants_len: 0,
            provider: ptr::null(),
            state: ptr::null_mut(),
            diagnostic: report,
            describe: None,
            scheduler: SchedulerProvider::default(),
            stop_fd: 2,
            capabilities: capabilities.as_ptr(),
            capabilities_len: capabilities.len(),
            close_grants: None,
        };
        let execution = Arc::new(Execution::contained());
        let owner = Arc::as_ptr(&execution).addr();
        let (code, address) = root(self.key);
        let counted = self.stops.clone();
        let (guest, opened) = PoolGuest::new(
            self.pool,
            execution,
            Grants {
                config,
                held: Box::new(()),
            },
            code - address as usize,
            self.shapes,
            GLOW,
            self.cell.clone(),
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
            },
        );
        let called = Arc::new(Mutex::new(None));
        PENDING.lock().unwrap().push((
            owner,
            Pending {
                body,
                probe: Probe {
                    cell: self.cell.clone(),
                    opened,
                    stops: self.stops.clone(),
                },
                called: called.clone(),
            },
        ));
        let mut witness = Witness {
            guest,
            word: None,
            during: self.during,
        };
        let invocation = Invocation::Host(self.key);
        let start = match self.admitted {
            Some(admitted) => admitted.start(self.execution, invocation),
            None => start(
                self.execution,
                self.delivered,
                EVIDENCE,
                self.approval,
                invocation,
            ),
        };
        let launched = self
            .boundary
            .launch(start, &self.cell, Pins::new(|| {}), &mut witness);
        drop(take(owner));
        let called = called.lock().unwrap().take();
        launched.map(|launched| Run {
            outcome: launched.outcome,
            ready: self.cell.is_ready(),
            stops: self.stops.load(Ordering::SeqCst),
            word: witness.word,
            called,
        })
    }
}

fn hosted(pool: &HostPool) {
    let d = delivered(21);
    let boundary = DriverBoundary::default();
    let case = |execution, key| Case::new(pool, &boundary, &d, execution, key);
    let dir = 1 | DIR_READ_ONLY;

    // Runner's Opened is the only ready transition, and the guest owns the
    // launch until the root retires.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    let opened = case(1, "light")
        .run(Box::new(move |p| {
            let mut log = log.lock().unwrap();
            log.push(p.cell.is_ready());
            p.opened.signal();
            log.push(until(|| p.cell.is_ready()));
            Reply::Ok
        }))
        .unwrap();
    assert_eq!(*seen.lock().unwrap(), [false, true]);
    assert_eq!(opened.outcome, LaunchOutcome::Finished(Ok(())));
    assert!(opened.ready);

    // A projected export takes only its own slots, at its own root, in a
    // zeroed place: its Dir resolved from the configuration, then its word.
    assert_eq!(
        opened.called,
        Some(Called {
            words: vec![dir, opened.word.unwrap()],
            zeroed: true,
        })
    );

    // A root that exits without Opened never published readiness.
    let early = case(2, "light").run(Box::new(|_| Reply::Ok)).unwrap();
    assert_eq!(early.outcome, LaunchOutcome::Finished(Ok(())));
    assert!(!early.ready);

    // A stop during the call reaches the Execution once; a later Opened
    // cannot publish readiness.
    let routes = Arc::new(Mutex::new(Vec::new()));
    let log = routes.clone();
    let stopped = case(3, "light")
        .run(Box::new(move |p| {
            let mut log = log.lock().unwrap();
            log.push(p.cell.stop());
            assert!(until(|| p.stops.load(Ordering::SeqCst) == 1));
            log.push(p.cell.stop());
            p.opened.signal();
            Reply::Ok
        }))
        .unwrap();
    assert_eq!(
        *routes.lock().unwrap(),
        [StopRoute::Root, StopRoute::Repeated]
    );
    assert_eq!(stopped.stops, 1);
    assert!(!stopped.ready);
    assert_eq!(stopped.outcome, LaunchOutcome::Finished(Ok(())));

    // A failed run is the start's failure, as the pool reports it.
    let failed = case(4, "light")
        .run(Box::new(|_| Reply::Status(9)))
        .unwrap();
    assert!(matches!(
        failed.outcome,
        LaunchOutcome::Finished(Err(PoolError::Status(status))) if status != 0
    ));
    assert!(!failed.ready);

    // A root's own Error, read at the layout's tag, is not a run failure.
    let errored = case(5, "light").run(Box::new(|_| Reply::Error)).unwrap();
    assert_eq!(
        errored.outcome,
        LaunchOutcome::Finished(Err(PoolError::Error))
    );

    // A paired primary runs as its launch thunk, with every slot in thunk
    // order: the primary's `dir`, `ticks` and `lamp`, then the producer's
    // `token`.
    let paired = case(6, "begin").run(Box::new(|_| Reply::Ok)).unwrap();
    assert_eq!(paired.outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(
        paired.called.unwrap().words,
        [dir, 2, paired.word.unwrap(), 3]
    );

    // A core grant the configuration lacks stops the start before the root.
    let mut missing = case(7, "begin");
    missing.shapes = roots(
        vec![grant(GrantKind::Dir, 0), SlotAbi::Provider],
        grant(GrantKind::Random, 1),
    );
    let missing = missing.run(Box::new(|_| Reply::Ok)).unwrap();
    assert_eq!(
        missing.outcome,
        LaunchOutcome::Finished(Err(PoolError::Grant(3)))
    );
    assert_eq!(missing.called, None);

    // A shape that disagrees with the selected slots never reaches the pool.
    let mut mismatched = case(8, "light");
    mismatched.shapes = roots(
        vec![SlotAbi::Provider, SlotAbi::Provider],
        SlotAbi::Provider,
    );
    let mismatched = mismatched.run(Box::new(|_| Reply::Ok)).unwrap();
    assert_eq!(
        mismatched.outcome,
        LaunchOutcome::Finished(Err(PoolError::Abi(AbiError::Slot(0))))
    );
    assert_eq!(mismatched.called, None);
}

/// A replacement that is refused or fails leaves the live generation serving
/// (DRV-4): its word stays usable, its readiness stays published and no stop
/// reaches it.
fn retained(pool: &HostPool) {
    let d = &delivered(21);
    let boundary = &DriverBoundary::default();
    let release = Arc::new(AtomicBool::new(false));
    let mut old = Case::new(pool, boundary, d, 10, "light");
    let cell = old.cell.clone();
    let stops = old.stops.clone();
    let parked = release.clone();
    old.during = Some(Box::new(move |session, word| {
        assert!(until(|| cell.is_ready()));
        let same = Case::new(pool, boundary, d, 10, "light").run(Box::new(|_| Reply::Ok));
        assert_eq!(same.err(), Some(LaunchRefusal::Custody(CustodyError::Live)));
        let mut unapproved = Case::new(pool, boundary, d, 11, "light");
        unapproved.approval = Approval([9; 32]);
        assert_eq!(
            unapproved.run(Box::new(|_| Reply::Ok)).err(),
            Some(LaunchRefusal::Release(ReleaseRefusal::Admit(
                AdmitError::Release
            )))
        );
        let staged = Case::new(pool, boundary, d, 11, "light")
            .run(Box::new(|_| Reply::Status(9)))
            .unwrap();
        assert!(matches!(
            staged.outcome,
            LaunchOutcome::Finished(Err(PoolError::Status(_)))
        ));
        assert!(!staged.ready);
        assert_eq!(session.use_word(word, "lamp", GLOW, |_| ()), Ok(()));
        assert!(cell.is_ready());
        assert_eq!(stops.load(Ordering::SeqCst), 0);
        release.store(true, Ordering::SeqCst);
    }));
    let old = old
        .run(Box::new(move |p| {
            p.opened.signal();
            assert!(until(|| parked.load(Ordering::SeqCst)));
            Reply::Ok
        }))
        .unwrap();
    assert_eq!(old.outcome, LaunchOutcome::Finished(Ok(())));
    assert!(old.ready);
    assert_eq!(old.stops, 0);
}

/// An untied pool is process-global: each law owns a process. `law` is the
/// test's path inside the crate.
pub(super) fn in_child(law: &str, body: fn(&HostPool)) {
    if std::env::var_os(CHILD).is_some() {
        HostPool::scope(2, 64 << 20, body).unwrap();
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", law, "--nocapture"])
        .env(CHILD, "1")
        .output()
        .unwrap();
    assert!(
        output.status.success() && String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "{output:?}"
    );
}

#[test]
fn a_hosted_start_is_ready_only_on_opened_and_hands_a_late_stop_to_its_execution() {
    in_child(
        "driver_release::pooled_laws::a_hosted_start_is_ready_only_on_opened_and_hands_a_late_stop_to_its_execution",
        hosted,
    );
}

#[test]
fn a_refused_or_failed_replacement_leaves_the_live_generation_serving() {
    in_child(
        "driver_release::pooled_laws::a_refused_or_failed_replacement_leaves_the_live_generation_serving",
        retained,
    );
}
