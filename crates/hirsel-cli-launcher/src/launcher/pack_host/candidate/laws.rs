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

pub(super) fn plan() -> LaunchPlan {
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
    exited: AtomicBool,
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
        assert!(self.observed.exited.load(SeqCst));
        assert!(!self.observed.joined.swap(true, SeqCst));
        self.funds.lock().unwrap().refund_block(self.bytes);
    }
}

#[derive(Clone)]
struct Factory {
    a: Arc<Observed>,
    b: Arc<Observed>,
    funds: Arc<Mutex<LimitRecord>>,
    control: Arc<Mutex<Option<Control>>>,
    refused: Arc<AtomicBool>,
    revision: Arc<AtomicUsize>,
    missing: usize,
}

impl Factory {
    fn new(capacity: u64, missing: usize) -> Self {
        Self {
            a: Arc::default(),
            b: Arc::default(),
            control: Arc::default(),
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
        observed.exited.store(false, SeqCst);
        observed.joined.store(false, SeqCst);
        assert!(!observed.valid.swap(true, SeqCst));
        let done = observed.clone();
        let (stop, closed) = channel();
        let task = std::thread::spawn(move || {
            closed.recv().unwrap();
            assert!(!done.valid.load(SeqCst));
            done.exited.store(true, SeqCst);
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

    fn cache(&self) -> AdmittedCache {
        let source = self.clone();
        AdmittedCache {
            dev: Some(Box::new(move |identity, digest, startup, control| {
                if *identity != child()
                    || digest != A
                    || *startup != plan()
                    || source.refused.load(SeqCst)
                {
                    return None;
                }
                let current = source.worker(A, 31).ok()?;
                *source.control.lock().unwrap() = Some(control);
                Some(Binding {
                    current,
                    source: Box::new(source.clone()),
                })
            })),
            ..AdmittedCache::default()
        }
    }

    fn resident(&self) -> Resident {
        self.cache()
            .open_dev(&child(), A, &plan(), 3, Some(1), |scope| scope.permits(1))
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
    fn authorize(
        &self,
        request: &Request,
        _: &LaunchPlan,
        _: Option<Target<'_>>,
    ) -> Result<Admission, Unstaged> {
        if self.refused.load(SeqCst) {
            return Err(denied());
        }
        let mut request = request.clone();
        match self.missing {
            8 => request.child.group.incarnation += 1,
            9 => request.digest = A,
            10 => request.predecessor += 1,
            11 => request.revision += 1,
            _ => {}
        }
        Ok(Admission {
            owner: self.worker(B, 57)?,
            request,
            wire: self.missing != 1,
            http: self.missing != 2,
            trigger: self.missing != 3,
            attempt: self.missing != 7,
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
    let admission = dev.authorize(&child(), 3, B, &plan(), None)?;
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
    let absent =
        AdmittedCache::default().open_dev(&child(), A, &plan(), 3, Some(1), |_| unreachable!());
    assert_eq!(stage(&absent).err(), Some(denied()));
    for missing in 1..=11 {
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
    for changed in 0..9 {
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
        if changed == 8 {
            identity.role = Role::Serving(2);
        }
        let mut writes = 0;
        let result: Result<u64, Error> = dev.publish(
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
        assert_eq!(
            result.unwrap_err().to_string(),
            if changed == 6 {
                "publication failed"
            } else {
                "candidate authority changed during install"
            }
        );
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

#[test]
fn startup_and_replacement_are_bound_to_their_own_generation() {
    let fixture = Factory::new(88, 0);
    let cache = fixture.cache();
    let mut other = child();
    other.group.incarnation += 1;
    for (who, image, handle) in [
        (&other, A, Some(1)),
        (&child(), B, Some(1)),
        (&child(), A, None),
    ] {
        let dev = cache.open_dev(who, image, &plan(), 3, handle, |_| unreachable!());
        assert_eq!(stage(&dev).err(), Some(denied()));
        fixture.check(88, 0);
    }
    let mut unadmitted = plan();
    unadmitted.accepts_place_links = true;
    let refused = cache.open_dev(&child(), A, &unadmitted, 3, Some(1), |_| unreachable!());
    assert_eq!(stage(&refused).err(), Some(denied()));
    fixture.check(88, 0);
    let mut dev = fixture.resident();
    let a = dev.binding.as_ref().unwrap().current.scope().clone();
    assert!(a.permits(1));
    for (who, predecessor, digest) in [(&other, 3, B), (&child(), 2, B), (&child(), 3, A)] {
        assert_eq!(
            dev.authorize(who, predecessor, digest, &plan(), None).err(),
            Some(denied())
        );
        fixture.check(57, 31);
        assert!(a.permits(1));
    }
    let lease = stage(&dev).unwrap();
    let b = lease.owner.scope().clone();
    fixture.check(0, 88);
    dev.publish(lease, &child(), 3, B, Some(8), || Ok(4))
        .unwrap();
    assert!(!a.permits(1));
    assert!(b.permits(8));
    assert_eq!(stage(&dev).err(), Some(denied()));
    assert_eq!(fixture.b.takes.load(SeqCst), 1);
    fixture.check(31, 57);
    drop(dev);
    assert!(!b.permits(8));
    fixture.check(88, 0);
}

#[test]
fn revocation_and_session_end_fence_a_reservation_before_registration() {
    for close in [false, true] {
        let fixture = Factory::new(88, 0);
        let dev = fixture.resident();
        let admitted = dev.authorize(&child(), 3, B, &plan(), None).unwrap();
        fixture.check(0, 88);
        if close {
            drop(dev);
            fixture.check(31, 57);
        } else {
            fixture.control.lock().unwrap().take().unwrap().revoke();
            assert!(!fixture.a.valid.load(SeqCst));
            assert!(!fixture.b.valid.load(SeqCst));
            fixture.check(0, 88);
            drop(dev);
        }
        assert!(!fixture.a.valid.load(SeqCst));
        assert!(!fixture.b.valid.load(SeqCst));
        assert!(!fixture.b.joined.load(SeqCst));
        assert_eq!(fixture.b.takes.load(SeqCst), 0);
        drop(admitted);
        assert!(fixture.b.joined.load(SeqCst));
        fixture.check(88, 0);
    }
}

#[test]
fn another_session_cannot_stage_or_abandon_a_matching_generation() {
    let first = Factory::new(88, 0);
    let second = Factory::new(88, 0);
    let a = first.resident();
    let mut b = second.resident();
    let foreign = a.authorize(&child(), 3, B, &plan(), None).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    assert_eq!(b.stage(foreign, 8, deadline).err(), Some(denied()));
    first.check(57, 31);
    assert!(!second.a.paused.load(SeqCst));
    let own = stage(&b).unwrap();
    b.abandon(stage(&a).unwrap());
    assert!(second.a.paused.load(SeqCst));
    assert!(second.b.valid.load(SeqCst));
    second.check(0, 88);
    b.publish(own, &child(), 3, B, Some(8), || Ok(4)).unwrap();
    second.check(31, 57);
    drop((a, b));
    first.check(88, 0);
    second.check(88, 0);
}

#[test]
fn expired_policy_or_owner_refuses_before_pausing_or_issuing() {
    for change in 0..4 {
        let fixture = Factory::new(88, 0);
        let dev = fixture.resident();
        let admission = dev.authorize(&child(), 3, B, &plan(), None).unwrap();
        match change {
            0 => fixture.refused.store(true, SeqCst),
            1 => {
                fixture.revision.fetch_add(1, SeqCst);
            }
            2 => admission.owner.scope().revoke(),
            _ => dev.binding.as_ref().unwrap().current.scope().revoke(),
        }
        let deadline = Instant::now() + Duration::from_secs(5);
        assert_eq!(dev.stage(admission, 8, deadline).err(), Some(denied()));
        assert!(!fixture.a.paused.load(SeqCst));
        assert_eq!(fixture.b.takes.load(SeqCst), 0);
        fixture.check(57, 31);
        if change == 3 {
            assert_eq!(stage(&dev).err(), Some(denied()));
        }
        drop(dev);
        fixture.check(88, 0);
    }
}

#[test]
fn foreign_publication_fences_the_actual_pending_owner() {
    let first = Factory::new(88, 0);
    let second = Factory::new(88, 0);
    let a = first.resident();
    let mut b = second.resident();
    let foreign = stage(&a).unwrap();
    let own = stage(&b).unwrap();
    let refused: Result<u64, Error> =
        b.publish(foreign, &child(), 3, B, Some(8), || unreachable!());
    assert_eq!(
        refused.unwrap_err().to_string(),
        "candidate authority changed during install"
    );
    assert!(!first.b.valid.load(SeqCst));
    assert!(!second.a.valid.load(SeqCst));
    assert!(!second.b.valid.load(SeqCst));
    second.check(0, 88);
    drop((a, b, own));
    first.check(88, 0);
    second.check(88, 0);
}

#[test]
fn authorized_startup_restart_requires_unrevoked_current_policy() {
    struct StartupOnlySource {
        base: Factory,
        mutate_during_auth: u8,
    }

    impl Source for StartupOnlySource {
        fn authorize(
            &self,
            _: &Request,
            _: &LaunchPlan,
            _: Option<Target<'_>>,
        ) -> Result<Admission, Unstaged> {
            match self.mutate_during_auth {
                1 => {
                    self.base.revision.fetch_add(1, SeqCst);
                }
                2 => {
                    self.base.refused.store(true, SeqCst);
                }
                3 => {
                    if let Some(control) = self.base.control.lock().unwrap().as_ref() {
                        control.revoke();
                    }
                }
                _ => {}
            }
            Err(Unstaged::StartupRestart(
                "authorized startup-only resource change".into(),
            ))
        }

        fn revision(&self) -> u64 {
            self.base.revision()
        }

        fn authorized(&self, req: &Request) -> bool {
            self.base.authorized(req)
        }
    }

    for mutate in 0..=3 {
        let base = Factory::new(100, 0);
        let source_base = base.clone();
        let cache = AdmittedCache::with_dev_open(Box::new(move |_, digest, _, control| {
            let current = source_base.worker(digest, 31).ok()?;
            *source_base.control.lock().unwrap() = Some(control);
            Some(Binding {
                current,
                source: Box::new(StartupOnlySource {
                    base: source_base.clone(),
                    mutate_during_auth: mutate,
                }),
            })
        }));
        let dev = cache.open_dev(&child(), A, &plan(), 3, Some(1), |scope| scope.permits(1));
        let verdict = dev.authorize(&child(), 3, B, &plan(), None).err();
        if mutate == 0 {
            assert_eq!(
                verdict,
                Some(Unstaged::StartupRestart(
                    "authorized startup-only resource change".into()
                ))
            );
            assert!(base.a.valid.load(SeqCst));
            assert!(!base.a.paused.load(SeqCst));
        } else {
            assert_eq!(verdict, Some(denied()));
        }
        assert_eq!(base.b.takes.load(SeqCst), 0);
        base.check(69, 31);
        drop(dev);
        base.check(100, 0);
    }
}

#[test]
fn unstaged_wire_preserves_startup_restart_distinct_from_refusals() {
    use crate::launcher::pack_host::Notice;
    use crate::launcher::session::Wire;
    for reason in [
        Unstaged::LaunchResources,
        Unstaged::Generation,
        Unstaged::Busy,
        Unstaged::Draining(17),
        Unstaged::Failed("policy denied".into()),
        Unstaged::StartupRestart("authorized startup-only change".into()),
    ] {
        let notice = Notice::Unstaged(child(), reason);
        let encoded = notice.encode();
        assert_eq!(Notice::decode(&encoded).unwrap(), notice);
    }
}

#[test]
fn resident_revoke_fences_and_closes_attached_dev_control_channel() {
    use std::io::Read;
    use std::os::unix::net::UnixStream;
    let fixture = Factory::new(100, 0);
    let dev = fixture.resident();
    let (host, mut guest) = UnixStream::pair().unwrap();
    let channel = super::dev_control::ControlChannel::new(host).unwrap();
    dev.attach_control(channel, || {}).unwrap();
    dev.control.revoke();
    // Host end is closed on revoke, so guest sees EOF immediately.
    let mut buf = [0u8; 1];
    assert_eq!(guest.read(&mut buf).unwrap(), 0);
}

#[test]
fn publication_waits_for_matching_live_but_owner_release_waits_for_retired() {
    use super::super::dev_control::{AckFrame, COMMAND_BYTES, CommandFrame, ControlChannel};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let fixture = Factory::new(100, 0);
    let mut dev = fixture.resident();
    let (host, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let (lost, disconnected) = channel();
    dev.attach_control(ControlChannel::new(host).unwrap(), move || {
        lost.send(()).unwrap()
    })
    .unwrap();
    let ack = |handle, epoch, tag| AckFrame { handle, epoch, tag }.encode();
    let read = |s: &mut UnixStream| {
        let mut bytes = [0; COMMAND_BYTES];
        s.read_exact(&mut bytes).unwrap();
        CommandFrame::decode(&bytes).unwrap()
    };
    peer.write_all(&ack(1, 0, AckTag::Ready)).unwrap();
    let first = read(&mut peer);
    assert_eq!(
        (first.handle, first.epoch, first.tag),
        (1, 1, CommandTag::Activate)
    );
    let relay = dev.control.0.lock().unwrap().channel.clone().unwrap();
    assert_eq!(stage(&dev).err(), Some(Unstaged::Busy));
    peer.write_all(&ack(1, 1, AckTag::Live)).unwrap();
    assert!(relay.wait(1, 1, AckTag::Live, Instant::now() + Duration::from_secs(5)));
    let lease = stage(&dev).unwrap();
    peer.write_all(&ack(8, 0, AckTag::Ready)).unwrap();
    let (finish, allow) = channel();
    let guest = std::thread::spawn(move || {
        let fence = read(&mut peer);
        assert_eq!((fence.handle, fence.tag), (1, CommandTag::Revoke));
        let activate = read(&mut peer);
        assert_eq!((activate.handle, activate.tag), (8, CommandTag::Activate));
        peer.write_all(&ack(8, activate.epoch, AckTag::Retired))
            .unwrap();
        peer.write_all(&ack(8, activate.epoch, AckTag::Live))
            .unwrap();
        allow.recv().unwrap();
        peer.write_all(&ack(1, fence.epoch, AckTag::Retired))
            .unwrap();
        peer
    });
    assert_eq!(
        dev.publish(lease, &child(), 3, B, Some(8), || Ok(4))
            .unwrap(),
        4
    );
    assert!(!fixture.a.valid.load(SeqCst));
    assert!(!fixture.a.joined.load(SeqCst));
    assert!(relay.live(8));
    finish.send(()).unwrap();
    let peer = guest.join().unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    while !fixture.a.joined.load(SeqCst) {
        assert!(Instant::now() < end);
        std::thread::yield_now();
    }
    drop(peer);
    disconnected.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(!fixture.b.valid.load(SeqCst));
    drop(dev);
    fixture.check(100, 0);
}

#[test]
fn checked_open_binds_the_exact_child_and_image_and_settles_on_the_guest_clock() {
    use super::super::dev_control::{AckFrame, COMMAND_BYTES, CommandFrame, ControlChannel};
    use hirsel_code_admission::dev_config::{MintFact, StartupPlan};
    use hirsel_core_driver::native::recipe_build::dev_config::{Startup, Supply};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let module = hirsel_core_ir::text::parse(
        r#"core v1
type t0 = own "()" send { }
type t1 = own "Option[()]" send | None { } | Some { 0: t0 }
type t2 = own "DevSupply[()]" send { handle: u64, arm: u64, bytes_max: u64, steps: u64, inputs: t1 }
"#,
    )
    .unwrap();
    let mut bytes = vec![0; 64];
    bytes[0] = 1;
    bytes[4..12].copy_from_slice(&4096u64.to_le_bytes());
    bytes[12] = 4;
    let startup_plan = StartupPlan::decode(&bytes).unwrap();
    let mut startup = Startup {
        supply: Supply::checked(&module, hirsel_core_ir::TypeId(2), &startup_plan).unwrap(),
        plan: startup_plan,
        binding: hirsel_mod::DevBinding {
            config: A,
            constructor: B,
            table: A,
            supply: B,
            output: A,
        },
    };
    let StartupPlan::Fixed(fixed) = &mut startup.plan else {
        panic!()
    };
    fixed.attempt = Some(MintFact {
        identity: vec![1],
        mint_bytes: 64,
        mint_steps: 1,
        slots: vec![],
    });
    assert!(
        supplier::unit_policy()
            .check(&startup, &plan(), 8192)
            .is_none()
    );
    let StartupPlan::Fixed(fixed) = &mut startup.plan else {
        panic!()
    };
    fixed.attempt = None;
    let open = supplier::opening(
        child(),
        A,
        plan(),
        8192,
        supplier::unit_policy(),
        startup,
        1,
    )
    .unwrap();
    let cache = AdmittedCache::with_dev_open(open);
    let mut other = child();
    other.group.incarnation += 1;
    for (who, digest) in [(other, A), (child(), B)] {
        assert!(
            !cache
                .open_dev(&who, digest, &plan(), 3, Some(1), |_| panic!(
                    "foreign attachment"
                ))
                .is_bound()
        );
    }
    let resident = cache.open_dev(&child(), A, &plan(), 3, Some(1), |scope| {
        scope.matches(A, A)
    });
    assert!(resident.is_bound());
    let (host, mut peer) = UnixStream::pair().unwrap();
    peer.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    resident
        .attach_control(ControlChannel::new(host).unwrap(), || {})
        .unwrap();
    let relay = resident.control.1.get().unwrap();
    let ack = |epoch, tag| {
        AckFrame {
            handle: 1,
            epoch,
            tag,
        }
        .encode()
    };
    let read = |s: &mut UnixStream| {
        let mut bytes = [0; COMMAND_BYTES];
        s.read_exact(&mut bytes).unwrap();
        CommandFrame::decode(&bytes).unwrap()
    };
    peer.write_all(&ack(0, AckTag::Ready)).unwrap();
    assert_eq!(read(&mut peer).tag, CommandTag::Activate);
    peer.write_all(&ack(1, AckTag::Live)).unwrap();
    let end = Instant::now() + Duration::from_secs(5);
    assert!(relay.wait(1, 1, AckTag::Live, end));
    let now = hirsel_host_tools::monotonic_ns().unwrap();
    let guest = std::thread::spawn(move || {
        let pause = read(&mut peer);
        assert_eq!(
            (pause.handle, pause.tag, pause.epoch),
            (1, CommandTag::Pause, 2)
        );
        assert!(pause.deadline_ns > now && pause.deadline_ns <= now + 5_000_000_000);
        peer.write_all(&ack(2, AckTag::Settled)).unwrap();
        assert_eq!(read(&mut peer).tag, CommandTag::Resume);
        peer.write_all(&ack(3, AckTag::Live)).unwrap();
        peer
    });
    let owner = &resident.binding.as_ref().unwrap().current;
    assert!(owner.pause(end));
    owner.resume();
    assert!(relay.wait(1, 3, AckTag::Live, end));
    let _peer = guest.join().unwrap();
}
