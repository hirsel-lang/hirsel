use super::*;
use hirsel_core_ids::{ContentHash, launch::Metadata};
use hirsel_core_net::LaunchPlan;
use hirsel_mod::{DevBinding, EntryRole, Fixup, Kind};
use hirsel_rt_host::entry::{ExecutionScope, ServingScope};
use hirsel_rt_host::runner_bindings::leases;
use hirsel_rt_kernel::Context;
use std::ffi::c_void;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::time::Instant;

pub(super) static INITIALIZED: AtomicUsize = AtomicUsize::new(0);
const LIMIT: u64 = 16 << 20;
const DEV: DevBinding = DevBinding {
    config: ContentHash([8; 32]),
    constructor: ContentHash([6; 32]),
    table: ContentHash([9; 32]),
    supply: ContentHash([10; 32]),
    output: ContentHash([11; 32]),
};

fn module(name: &str) -> hirsel_mod::Image {
    let mut image = hirsel_mod::Image {
        header: hirsel_mod::Header {
            target: hirsel_code::TARGET,
            backend: hirsel_mod::Backend::Cranelift,
            policy: 0,
            abi: hirsel_mod::abi(),
            compiler: ContentHash([1; 32]),
            coreir: ContentHash([2; 32]),
            text_align: 64,
            data_align: 64,
            density: hirsel_mod::Density::Packed,
        },
        spans: vec![],
        names: vec![],
        text: vec![],
        data: vec![],
        imports: vec![hirsel_mod::row("hirsel_core_installed_bindings").unwrap()],
        text_fixups: vec![],
        data_fixups: vec![],
        cfi: vec![],
        sites: vec![],
        entries: vec![],
    };
    for (role, label) in [
        (EntryRole::Activation, hirsel_mod::ACTIVATOR),
        (EntryRole::ServingFactory, "factory"),
        (EntryRole::ClassInstall, hirsel_mod::CLASS_INSTALL),
        (EntryRole::Prepare, hirsel_mod::PREPARE),
        (EntryRole::LocalCallable, "handoff"),
        (EntryRole::LocalCallable, "dev"),
    ] {
        let text = image.text.len() as u32;
        let descriptor = (hirsel_mod::SLOTS + image.data.len()) as u32;
        let mut identity = vec![hirsel_core_ids::CODE_IDENTITY_VERSION];
        identity.extend_from_slice(format!("pkg@1/main/{name}()").as_bytes());
        let revision = (hirsel_mod::DESCRIPTOR + identity.len()).next_multiple_of(8);
        for word in [0, identity.len(), revision] {
            image.data.extend_from_slice(&(word as u64).to_le_bytes());
        }
        image.data.extend_from_slice(&identity);
        image.data.resize(image.data.len().next_multiple_of(8), 0);
        image.data.extend_from_slice(&32u64.to_le_bytes());
        image.data.extend_from_slice(&[42; 32]);
        image.data_fixups.push(Fixup {
            site: descriptor,
            kind: Kind::Rel64Text,
            bias: 0,
            addend: i64::from(text),
        });
        let id = (image.entries.len() + 1) as u8;
        image.entries.push(hirsel_mod::Entry {
            role,
            identity: ContentHash([id; 32]),
            signature: ContentHash::default(),
            text,
            descriptor,
            waits: false,
        });
        image.names.push(label.into());
        #[cfg(target_arch = "x86_64")]
        image.text.extend_from_slice(&[0x31, 0xc0, 0xc3]);
        #[cfg(target_arch = "aarch64")]
        image
            .text
            .extend_from_slice(&[0x52800000u32, 0xd65f03c0].map(u32::to_le_bytes).concat());
        image.spans.push(hirsel_mod::Span {
            start: text,
            length: image.text.len() as u32 - text,
        });
    }
    image
        .append_bindings(
            &mut [],
            hirsel_mod::BindingTable {
                fact: 0,
                key: 0,
                release: 0,
                schema: None,
                size: 8,
                align: 8,
                handoff: Some(hirsel_mod::Handoff {
                    descriptor: image.entries[4].descriptor,
                    output: DEV.output,
                    dev: Some(DEV),
                }),
            },
        )
        .unwrap();
    image
}

fn install(installer: &hirsel_code::ServingInstaller, name: &str) -> PackedImage {
    let bytes = module(name).encode();
    let digest = hirsel_mod::digest(&bytes);
    let installed = installer.install(&bytes, digest).unwrap();
    PackedImage {
        bindings: Arc::new(installed.bindings(&bytes).unwrap().unwrap()),
        pool: crate::loader_handle(installer.loader()).unwrap(),
        identity: ServingIdentity {
            digest: digest.0,
            revision: [42; 32],
        },
        routes: Mutex::default(),
    }
}

#[test]
fn private_constructor_requires_the_exact_local_descriptor() {
    let mut waits = module("register");
    waits.entries[5].waits = true;
    assert_eq!(
        hirsel_mod::Module::parse(&waits.encode()).unwrap_err(),
        hirsel_mod::Malformed::Entries
    );
    for case in 0..4 {
        let mut image = module("register");
        match case {
            0 => image.entries[5].identity = ContentHash([7; 32]),
            1 => image.data_fixups[5].addend = 0,
            2 => image.header.policy = hirsel_mod::RECORDING,
            _ => image.entries[5].descriptor = image.entries[4].descriptor,
        }
        assert_eq!(
            hirsel_mod::Module::parse(&image.encode()).unwrap_err(),
            hirsel_mod::Malformed::Bindings
        );
    }
}

#[derive(Default)]
struct Events {
    takes: AtomicUsize,
    revoked: AtomicBool,
    joined: AtomicBool,
    refunds: AtomicUsize,
    full: AtomicUsize,
    cut: Mutex<()>,
}

struct Issuer {
    events: Arc<Events>,
    funds: hirsel_rt_kernel::limit::LimitRecord,
    wake: SyncSender<()>,
    task: Mutex<Option<std::thread::JoinHandle<()>>>,
    release: SyncSender<()>,
}

impl Events {
    fn issuer(self: &Arc<Self>) -> Box<dyn Supplier> {
        let (wake, control) = sync_channel(1);
        wake.try_send(()).unwrap();
        let (release, start) = sync_channel(1);
        let guest = self.clone();
        let task = std::thread::spawn(move || {
            start.recv().unwrap();
            control.recv().unwrap();
            assert!(guest.revoked.load(SeqCst));
        });
        let mut funds = hirsel_rt_kernel::limit::LimitRecord {
            available: 64,
            outstanding: 0,
        };
        funds.debit::<true>(Some(64), false).unwrap();
        Box::new(Issuer {
            funds,
            events: self.clone(),
            wake,
            task: Mutex::new(Some(task)),
            release,
        })
    }
}

impl Issuer {
    fn notify(&self) {
        assert!(matches!(
            self.wake.try_send(()),
            Err(TrySendError::Full(()))
        ));
        self.events.full.fetch_add(1, SeqCst);
    }
}

// SAFETY: the law's only closed output is the registration handle.
unsafe impl Supplier for Issuer {
    unsafe fn take(&self, _: *mut Context, out: *mut c_void, _: *mut u8, handle: u64) -> u8 {
        assert_eq!(self.events.takes.fetch_add(1, SeqCst), 0);
        unsafe { out.cast::<u64>().write(handle) };
        0
    }

    fn pause(&self, _: Instant) -> bool {
        assert!(self.events.cut.try_lock().is_ok());
        true
    }

    fn resume(&self) {
        self.notify();
    }

    fn revoke(&self) {
        assert!(!self.events.revoked.swap(true, SeqCst));
        self.notify();
    }

    fn join(&self) {
        assert!(self.events.cut.try_lock().is_ok());
        self.release.send(()).unwrap();
        self.task.lock().unwrap().take().unwrap().join().unwrap();
        assert!(!self.events.joined.swap(true, SeqCst));
    }
}

impl Drop for Issuer {
    fn drop(&mut self) {
        assert!(self.events.joined.load(SeqCst));
        assert_eq!((self.funds.available, self.funds.outstanding), (0, 64));
        self.funds.refund_block(64);
        assert_eq!((self.funds.available, self.funds.outstanding), (64, 0));
        assert_eq!(self.events.refunds.fetch_add(1, SeqCst), 0);
    }
}

fn grants(image: &PackedImage) -> ExecutionGrants {
    let dir = tempfile::tempdir().unwrap();
    let plan = LaunchPlan {
        parameters: vec![],
        net_rules: vec![],
        unix_roots: Default::default(),
        env_patterns: None,
        root_limit: LIMIT,
        place_allowance: None,
        accepts_place_links: false,
        target: "test".into(),
    };
    ExecutionGrants::open(
        &plan,
        ExecutionScope {
            workdir: std::fs::File::open(dir.path()).unwrap().into(),
            assets: None,
            args: vec![],
            launch: Metadata::embedded(Some(image.identity.digest), "test", LIMIT, false)
                .with_launch_identity(Some(image.identity.revision), true),
            stdout: None,
            stderr: None,
            serving: Some(ServingScope {
                front: UnixStream::pair().unwrap().0,
                control: UnixStream::pair().unwrap().0,
                places: None,
                scratch: dir.path().to_owned(),
            }),
        },
    )
    .unwrap()
}

fn take(head: &HeadCheckout, witness: (usize, ContentHash), staged: bool) -> (u8, u64) {
    let mut ctx = hirsel_rt_kernel::context::new(LIMIT);
    hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
    let mut out = 0u64;
    let status = unsafe {
        leases::take(
            &head.execution,
            &mut ctx,
            (&raw mut out).cast(),
            witness,
            staged,
        )
    };
    (status, out)
}

#[test]
fn candidate_checks_before_initialization_and_retires_after_last_use() {
    ContainedWorker::scope(|worker| {
        let installer = crate::start_serving(crate::config(
            0,
            hirsel_mod::Mask::PROVIDER,
            16 << 20,
            1 << 20,
            1 << 20,
        ))
        .unwrap();
        let image = install(installer, "register");
        let other = install(installer, "elsewhere");
        let slot = PackedSlot::new(installer.loader());
        let grants = grants(&image);
        let startup = grants.serving_startup().unwrap();
        let _host = startup.open_dev_control().unwrap();
        let cold = slot.stage_serving(worker, &image, grants).unwrap().publish(worker).unwrap();
        let head = cold.head_checkout();
        let execution = head.execution.clone();
        let handle = head.registration_handle().unwrap();
        let transfer = image.bindings.handoff().unwrap();
        let witness = (transfer.descriptor, transfer.output);
        let a = Arc::<Events>::default();
        let current = Owner::new(a.issuer(), image.bindings.image().digest(), DEV.output);
        assert!(current.open(handle));
        assert!(head.bind_current(current.scope().clone()));
        assert_eq!(take(&head, witness, false), (0, 0));
        let missing = Arc::<Events>::default();
        assert!(
            head.candidate_owner(&image, LIMIT, DEV, missing.issuer())
                .is_err()
        );
        let _guest = startup.take_dev_control().unwrap();
        let wrong = ContentHash([80; 32]);
        let mut wrong_revision = install(installer, "register");
        wrong_revision.identity.revision = [30; 32];
        let mut wrong_digest = install(installer, "register");
        wrong_digest.identity.digest = [31; 32];
        for (binding, target, budget) in [
            (DevBinding { config: wrong, ..DEV }, &image, LIMIT),
            (DevBinding { constructor: wrong, ..DEV }, &image, LIMIT),
            (DevBinding { table: wrong, ..DEV }, &image, LIMIT),
            (DevBinding { supply: wrong, ..DEV }, &image, LIMIT),
            (DevBinding { output: wrong, ..DEV }, &image, LIMIT),
            (DEV, &wrong_revision, LIMIT),
            (DEV, &wrong_digest, LIMIT),
            (DEV, &other, LIMIT),
            (DEV, &image, LIMIT+1),
        ] {
            let refused = Arc::<Events>::default();
            assert!(matches!(
                head.candidate_owner(target, budget, binding, refused.issuer()),
                Err(PackedError::Entry(Refusal::Mismatch("candidate scope")))
            ));
            assert_eq!(refused.takes.load(SeqCst), 0);
            assert_eq!(refused.refunds.load(SeqCst), 1);
        }
        let stage = |worker: &mut ContainedWorker,
                     head: &HeadCheckout,
                     image: &PackedImage,
                     scope: &Arc<Scope>| {
            slot.stage_candidate(worker, head, image, LIMIT, LIMIT, scope.clone())
        };
        let b = Arc::<Events>::default();
        let owner = head
            .candidate_owner(&image, LIMIT, DEV, b.issuer())
            .unwrap();
        let foreign = HeadCheckout {
            checkout: head.checkout.clone(),
            routes: head.routes.clone(),
            execution: Arc::new(Execution::in_pool(image.pool).unwrap()),
        };
        let unbound = install(installer, "register");
        for (resident, target) in [(&foreign, &image), (&head, &other), (&head, &unbound)] {
            assert!(matches!(
                stage(worker, resident, target, owner.scope()),
                Err(PackedError::Entry(Refusal::Mismatch("candidate scope")))
            ));
        }
        let cancelled = Arc::<Events>::default();
        let pending = head
            .candidate_owner(&image, LIMIT, DEV, cancelled.issuer())
            .unwrap();
        {
            let _cut = cancelled.cut.lock().unwrap();
            pending.scope().revoke();
            pending.scope().revoke();
        }
        assert!(stage(worker, &head, &image, pending.scope()).is_err());
        drop(pending);
        assert_eq!(cancelled.refunds.load(SeqCst), 1);
        assert_eq!(cancelled.takes.load(SeqCst), 0);
        assert_eq!(INITIALIZED.load(SeqCst), 0);
        // Aborting after a successful take must fence the armed handle and
        // keep its reservation pinned until the abandoned table is finished.
        let aborted = Arc::<Events>::default();
        let pending = head.candidate_owner(&image, LIMIT, DEV, aborted.issuer()).unwrap();
        let armed = stage(worker, &head, &image, pending.scope()).unwrap();
        let old = armed.registration_handle().unwrap();
        assert!(pending.bind(old));
        assert!(current.pause(Instant::now()));
        assert_eq!(take(&head, witness, true), (0, old));
        assert!(pending.armed(old));
        {
            let _cut = aborted.cut.lock().unwrap();
            pending.scope().revoke();
            assert!(!pending.publish());
            current.resume();
        }
        drop(pending);
        assert!(aborted.joined.load(SeqCst));
        assert_eq!(aborted.refunds.load(SeqCst), 0);
        armed.abandon(worker).unwrap();
        assert_eq!(aborted.refunds.load(SeqCst), 1);
        assert!(leases::dispatch(&execution, old, true).is_none());
        assert!(leases::dispatch(&execution, handle, true).is_some());
        let stale = Arc::<Events>::default();
        let previous = head
            .candidate_owner(&image, LIMIT, DEV, stale.issuer())
            .unwrap();
        let place = stage(worker, &head, &image, owner.scope()).unwrap();
        let id = place.registration_handle().unwrap();
        let other_pending = Arc::<Events>::default();
        let extra = head.candidate_owner(&image, LIMIT, DEV, other_pending.issuer()).unwrap();
        assert!(matches!(stage(worker, &head, &image, extra.scope()), Err(PackedError::Admission(std::io::ErrorKind::WouldBlock))));
        drop(extra);
        assert_eq!(other_pending.refunds.load(SeqCst), 1);
        assert!(!owner.bind(id + 1));
        assert!(owner.bind(id));
        assert!(!owner.bind(id));
        assert!(stage(worker, &head, &image, owner.scope()).is_err());
        assert_eq!(take(&head, (witness.0, wrong), true), (1, 0));
        assert_eq!(b.takes.load(SeqCst), 0);
        assert!(current.pause(Instant::now()));
        {
            let _cut = a.cut.lock().unwrap();
            current.resume();
        }
        assert!(current.pause(Instant::now()));
        assert_eq!(take(&head, witness, true), (0, id));
        assert_eq!(take(&head, witness, true), (1, 0));
        assert_eq!(b.takes.load(SeqCst), 1);
        let live = {
            let _cut = a.cut.lock().unwrap();
            let live = place.publish(worker).unwrap();
            assert!(owner.publish());
            current.scope().revoke();
            assert!(leases::dispatch(&execution, handle, true).is_none());
            assert!(leases::dispatch(&execution, id, true).is_some());
            live
        };
        assert_eq!(a.full.load(SeqCst), 3);
        drop(current);
        assert!(a.joined.load(SeqCst));
        assert_eq!(a.refunds.load(SeqCst), 0);
        let draining = Arc::<Events>::default();
        let next = live.head_checkout();
        let extra = next.candidate_owner(&image, LIMIT, DEV, draining.issuer()).unwrap();
        assert!(matches!(stage(worker, &next, &image, extra.scope()), Err(PackedError::Draining(old)) if old == handle));
        drop(extra);
        leases::retire(&execution, handle);
        cold.retire(worker).unwrap();
        assert_eq!(a.refunds.load(SeqCst), 1);
        assert!(stage(worker, &head, &image, previous.scope()).is_err());
        assert!(stage(worker, &live.head_checkout(), &image, previous.scope()).is_err());
        drop(previous);
        assert_eq!(stale.refunds.load(SeqCst), 1);
        assert_eq!(INITIALIZED.load(SeqCst), 2);
        drop(owner);
        assert!(leases::dispatch(&execution, id, true).is_none());
        assert!(b.joined.load(SeqCst));
        assert_eq!(b.refunds.load(SeqCst), 0);
        live.retire(worker).unwrap();
        assert_eq!(b.refunds.load(SeqCst), 1);
    })
    .unwrap();
}
