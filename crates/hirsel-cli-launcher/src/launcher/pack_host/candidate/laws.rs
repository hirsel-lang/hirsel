use super::*;
use crate::launcher::session::{Group, Role};
use hirsel_rt_host::runner_bindings::candidate::Supplier;
use hirsel_rt_kernel::{Context, limit::LimitRecord};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::Duration;

fn child() -> Child {
    Child {
        group: Group {
            name: "sample".into(),
            incarnation: 4,
        },
        role: Role::Serving(1),
    }
}

fn plan() -> LaunchPlan {
    LaunchPlan {
        parameters: vec![],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: 512,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    }
}

const A: ContentHash = ContentHash([11; 32]);
const B: ContentHash = ContentHash([22; 32]);

#[derive(Default)]
struct Observed {
    valid: AtomicBool,
    joined: AtomicBool,
    paused: AtomicBool,
    effects: AtomicUsize,
    takes: AtomicUsize,
}

struct Worker {
    stop: Sender<()>,
    task: Mutex<Option<JoinHandle<()>>>,
    observed: Arc<Observed>,
    funds: Arc<Mutex<LimitRecord>>,
    bytes: u64,
}

// SAFETY: the synthetic issuer never touches guest storage.
unsafe impl Supplier for Worker {
    unsafe fn take(&self, _: *mut Context, _: *mut c_void, _: *mut u8, handle: u64) -> u8 {
        assert_eq!(handle, 8);
        assert_eq!(self.observed.takes.fetch_add(1, SeqCst), 0);
        0
    }

    fn pause(&self, _: Instant) -> bool {
        self.observed.paused.store(true, SeqCst);
        self.observed.effects.load(SeqCst) == 0
    }

    fn resume(&self) {
        assert!(self.observed.valid.load(SeqCst));
        self.observed.paused.store(false, SeqCst);
    }

    fn revoke(&self) {
        assert!(self.observed.valid.swap(false, SeqCst));
        self.stop.send(()).unwrap();
    }

    fn join(&self) {
        self.task.lock().unwrap().take().unwrap().join().unwrap();
        assert!(self.observed.joined.load(SeqCst));
        self.funds.lock().unwrap().refund_block(self.bytes);
    }
}

#[derive(Clone)]
struct Factory {
    a: Arc<Observed>,
    b: Arc<Observed>,
    funds: Arc<Mutex<LimitRecord>>,
    refused: Arc<AtomicBool>,
    revision: Arc<AtomicUsize>,
    missing: usize,
}

impl Factory {
    fn new(capacity: u64, missing: usize) -> Self {
        Self {
            a: Arc::default(),
            b: Arc::default(),
            refused: Arc::default(),
            revision: Arc::default(),
            missing,
            funds: Arc::new(Mutex::new(LimitRecord {
                available: capacity,
                outstanding: 0,
            })),
        }
    }

    fn worker(&self, digest: ContentHash, bytes: u64) -> Result<Owner, Unstaged> {
        self.funds
            .lock()
            .unwrap()
            .debit::<true>(Some(bytes), false)
            .map_err(|_| Unstaged::Failed("capacity".into()))?;
        let observed = if digest == A {
            self.a.clone()
        } else {
            self.b.clone()
        };
        observed.valid.store(true, SeqCst);
        let done = observed.clone();
        let (stop, closed) = channel();
        let task = std::thread::spawn(move || {
            closed.recv().unwrap();
            assert!(!done.valid.load(SeqCst));
            done.joined.store(true, SeqCst);
        });
        Ok(Owner::new(
            Box::new(Worker {
                stop,
                task: Mutex::new(Some(task)),
                observed,
                funds: self.funds.clone(),
                bytes,
            }),
            digest,
            ContentHash([1; 32]),
        ))
    }

    fn resident(&self) -> Resident {
        let source = self.clone();
        let open = move |_: &Child, digest: ContentHash, _: &LaunchPlan, _: Control| {
            Some(Binding {
                current: source.worker(digest, 31).unwrap(),
                source: Box::new(source.clone()),
            })
        };
        Resident::open(&child(), A, &plan(), Some(1), Some(&open), |scope| {
            scope.permits(1)
        })
    }

    fn check(&self, available: u64, outstanding: u64) {
        let funds = self.funds.lock().unwrap();
        assert_eq!(
            (funds.available, funds.outstanding),
            (available, outstanding)
        );
    }
}

impl Source for Factory {
    fn authorize(&self, request: &Request, _: &LaunchPlan) -> Result<Admission, Unstaged> {
        if self.refused.load(SeqCst) {
            return Err(denied());
        }
        let mut request = request.clone();
        match self.missing {
            7 => request.child.group.incarnation += 1,
            8 => request.digest = A,
            9 => request.predecessor += 1,
            10 => request.revision += 1,
            _ => {}
        }
        Ok(Admission {
            owner: self.worker(B, 57)?,
            request,
            wire: self.missing != 1,
            http: self.missing != 2,
            trigger: self.missing != 3,
            bind: self.missing != 4,
            claim: self.missing != 5,
            member: self.missing != 6,
        })
    }

    fn revision(&self) -> u64 {
        self.revision.load(SeqCst) as u64
    }

    fn authorized(&self, _: &Request) -> bool {
        !self.refused.load(SeqCst)
    }
}

fn stage(dev: &Resident) -> Result<Lease, Unstaged> {
    let admission = dev.authorize(&child(), 3, B, &plan())?;
    let lease = dev.stage(admission, 8, Instant::now() + Duration::from_secs(5))?;
    // SAFETY: the test issuer records the handle and consumes no guest slots.
    let status = unsafe {
        lease.owner.scope().take(
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            8,
        )
    };
    assert_eq!(status, 0);
    Ok(lease)
}

#[test]
fn no_binding_unproved_siblings_wrong_identity_and_capacity_refuse_before_take() {
    let absent = Resident::open(&child(), A, &plan(), Some(1), None, |_| unreachable!());
    assert_eq!(stage(&absent).err(), Some(denied()));
    for missing in 1..=10 {
        let fixture = Factory::new(100, missing);
        let dev = fixture.resident();
        assert_eq!(stage(&dev).err(), Some(denied()));
        assert!(fixture.a.valid.load(SeqCst));
        assert_eq!(fixture.b.takes.load(SeqCst), 0);
        assert!(fixture.b.joined.load(SeqCst));
        fixture.check(69, 31);
    }
    let fixture = Factory::new(87, 0);
    let dev = fixture.resident();
    assert_eq!(stage(&dev).err(), Some(Unstaged::Failed("capacity".into())));
    fixture.check(56, 31);
    assert!(!fixture.a.paused.load(SeqCst));
    dev.control.revoke();
    assert!(!fixture.a.valid.load(SeqCst));
    drop(dev);
    fixture.check(87, 0);
}

#[test]
fn abandon_fences_and_joins_only_the_private_issuer_before_refund() {
    let fixture = Factory::new(100, 0);
    let dev = fixture.resident();
    let lease = stage(&dev).unwrap();
    fixture.check(12, 88);
    let b = lease.owner.scope().clone();
    assert!(!b.permits(8));
    assert!(fixture.a.paused.load(SeqCst));
    dev.abandon(lease);
    assert!(fixture.b.joined.load(SeqCst));
    b.revoke();
    assert!(!b.permits(8));
    assert!(fixture.a.valid.load(SeqCst) && !fixture.a.paused.load(SeqCst));
    assert!(!fixture.a.joined.load(SeqCst));
    fixture.check(69, 31);
    drop(dev);
    fixture.check(100, 0);
}

#[test]
fn unsettled_effect_is_busy_and_returns_only_candidate_funds() {
    let fixture = Factory::new(100, 0);
    let dev = fixture.resident();
    fixture.a.effects.store(1, SeqCst);
    assert_eq!(stage(&dev).err(), Some(Unstaged::Busy));
    assert!(!fixture.a.paused.load(SeqCst));
    assert!(fixture.a.valid.load(SeqCst));
    fixture.check(69, 31);
}

#[test]
fn failed_cut_never_reopens_a_or_publishes_stale_b() {
    for changed in 0..8 {
        let fixture = Factory::new(100, 0);
        let mut dev = fixture.resident();
        let lease = stage(&dev).unwrap();
        let mut identity = child();
        if changed == 0 {
            dev.control.revoke();
        }
        if changed == 1 {
            identity.group.incarnation += 1;
        }
        if changed == 2 {
            fixture.refused.store(true, SeqCst);
        }
        if changed == 7 {
            fixture.revision.fetch_add(1, SeqCst);
        }
        let mut writes = 0;
        let result: Result<(), Error> = dev.publish(
            lease,
            &identity,
            if changed == 3 { 4 } else { 3 },
            if changed == 4 { A } else { B },
            Some(if changed == 5 { 9 } else { 8 }),
            || {
                writes += 1;
                Err("publication failed".into())
            },
        );
        assert!(result.is_err());
        assert_eq!(writes, usize::from(changed == 6));
        assert!(!fixture.a.valid.load(SeqCst));
        assert!(!fixture.b.valid.load(SeqCst));
        assert!(fixture.b.joined.load(SeqCst));
        fixture.check(69, 31);
    }
}

#[test]
fn revoke_serializes_with_publication_after_quiescence() {
    let fixture = Factory::new(100, 0);
    let mut dev = fixture.resident();
    let lease = stage(&dev).unwrap();
    let b = lease.owner.scope().clone();
    let control = dev.control.clone();
    let (begin, starting) = channel();
    let (entered, wait) = channel();
    let revoker = std::thread::spawn(move || {
        starting.recv().unwrap();
        assert!(control.0.try_lock().is_err());
        entered.send(()).unwrap();
        control.revoke();
    });
    let installed = dev
        .publish(lease, &child(), 3, B, Some(8), || {
            assert!(fixture.a.paused.load(SeqCst));
            assert_eq!(fixture.a.effects.load(SeqCst), 0);
            assert!(!b.permits(8));
            begin.send(()).unwrap();
            wait.recv().unwrap();
            assert!(fixture.b.valid.load(SeqCst));
            Ok(4)
        })
        .unwrap();
    assert_eq!(installed, 4);
    revoker.join().unwrap();
    assert!(!b.permits(8));
    assert!(fixture.a.joined.load(SeqCst));
    assert!(!fixture.b.valid.load(SeqCst));
    fixture.check(43, 57);
    drop(dev);
    fixture.check(100, 0);
}

#[test]
fn revoked_predecessor_cannot_resume_on_abandon_or_failed_admission() {
    for authorized in [true, false] {
        let fixture = Factory::new(100, 0);
        let dev = fixture.resident();
        fixture.refused.store(!authorized, SeqCst);
        let result = stage(&dev);
        dev.control.revoke();
        if authorized {
            dev.abandon(result.unwrap());
        } else {
            assert_eq!(result.err(), Some(denied()));
        }
        assert!(!fixture.a.valid.load(SeqCst));
        assert_eq!(stage(&dev).err(), Some(denied()));
        fixture.check(69, 31);
    }
}
