//! A synthetic third-party provider, `lanterns`, with no Runner or Store
//! facts: a primary `begin` paired with a client producer, a grant-projected
//! `light`, a grant-free `inspect` and a Public `sum`. Expected values are
//! derived by hand from the inventory below.

use hirsel_core_layout::driver_abi::inventory::*;
use hirsel_core_layout::driver_abi::{
    OperationSignature, ParamMode, ProviderAbi, ProviderBinding, ProviderInputDecl,
    ProviderOperationDecl, ProviderProtocolDecl,
};
use hirsel_rt_host::driver_host::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

const PACKED: u64 = 1;
const OFFLINE: u64 = 4;

/// The function `tag`: PROG-9 identity bytes (the version byte, then `tag`)
/// and its revision.
pub(super) fn id(tag: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: vec![hirsel_core_ids::CODE_IDENTITY_VERSION, tag, tag, tag],
        revision: [tag; 32],
    }
}

pub(super) fn ty(tag: u8) -> ClosedType {
    ClosedType(vec![tag])
}

pub(super) const DIR: u8 = 40;
pub(super) const CLOCK: u8 = 41;
pub(super) const SECRET: u8 = 42;
pub(super) const LAMP: u8 = 50;
const SEED: u8 = 51;
pub(super) const PROVIDER_ROOT: [u8; 32] = [0x70; 32];

pub(super) fn slot(function: u8, ordinal: u32, name: &str, t: u8) -> GrantSlot {
    GrantSlot {
        function: id(function),
        ordinal,
        name: name.into(),
        ty: ty(t),
    }
}

/// The launch thunk of `begin` paired with the client `producer`: one
/// identity, a revision per client.
pub(super) fn launch(producer: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: id(THUNK).identity,
        revision: [producer; 32],
    }
}

pub(super) const THUNK: u8 = 70;

/// `begin(dir: Dir, ticks: Clock, lamp: Lamp, take T)` paired with the
/// client's `producer(token: Secret[Bytes]) -> Result[T, E]`.
pub(super) fn inventory(producer: u8) -> DriverInventory {
    let slots = vec![
        slot(1, 0, "dir", DIR),
        slot(1, 1, "ticks", CLOCK),
        slot(1, 2, "lamp", LAMP),
        slot(producer, 0, "token", SECRET),
    ];
    DriverInventory {
        entry: Entry::Hosted {
            key: "begin".into(),
            produce: Some(id(producer)),
        },
        protocol: Some(Protocol {
            provider: "lanterns".into(),
            root: PROVIDER_ROOT,
            version: 1,
            references: vec![InternalReference {
                key: "enlist".into(),
                selector: "client.enlist".into(),
                function: id(30),
            }],
        }),
        exports: vec![
            export("begin", Call::Host, 1),
            export("inspect", Call::Host, 3),
            export("light", Call::Host, 2),
            export("sum", Call::Public, 4),
        ],
        launch: Some(LaunchPlan {
            pair: Some(ProducePair {
                primary: id(1),
                producer: id(producer),
                launch: launch(producer),
                moved: ty(60),
                error: ty(61),
                driver_inputs: 3,
                thunk: slots
                    .iter()
                    .map(|s| HeaderParam {
                        name: s.name.clone(),
                        ty: s.ty.clone(),
                        mode: ParamMode::Plain,
                    })
                    .collect(),
            }),
            grants: GrantBindingPlan {
                slots,
                projections: vec![GrantProjection {
                    key: "light".into(),
                    function: id(2),
                    primary_ordinals: vec![0, 2],
                }],
            },
            roots: {
                let root = |key: &str, slots| RootAbi {
                    key: key.into(),
                    result: ResultLayout {
                        size: 16,
                        align: 8,
                        charge: 16,
                        tag: 0,
                    },
                    slots,
                };
                let dir = SlotAbi::Grant { kind: 0, index: 0 };
                vec![
                    root(
                        "begin",
                        vec![
                            dir,
                            SlotAbi::Grant { kind: 2, index: 0 },
                            SlotAbi::Provider,
                            SlotAbi::Grant { kind: 11, index: 0 },
                        ],
                    ),
                    root("light", vec![dir, SlotAbi::Provider]),
                ]
            },
        }),
        imports: vec![glow(1)],
        projections: ["begin", "inspect", "light"]
            .iter()
            .enumerate()
            .map(|(i, root)| ProjectionDigest {
                root: (*root).into(),
                digest: [i as u8 + 1; 32],
            })
            .collect(),
    }
}

fn export(key: &str, call: Call, tag: u8) -> ExportEntry {
    ExportEntry {
        key: key.into(),
        call,
        function: id(tag),
    }
}

fn glow(abi_revision: u32) -> ProviderImport {
    ProviderImport {
        provider: "lanterns".into(),
        operation: "glow".into(),
        abi_revision,
    }
}

pub(super) fn provider() -> InstalledProvider {
    let input = |key: &str, name: &str, binding, t| InstalledInput {
        decl: ProviderInputDecl {
            key: key.into(),
            module: "lanterns".into(),
            name: name.into(),
            binding,
            abi: ProviderAbi::HandleV1,
        },
        ty: ty(t),
    };
    InstalledProvider {
        provider: "lanterns".into(),
        root: PROVIDER_ROOT,
        protocol: ProviderProtocolDecl {
            version: 1,
            phases: vec!["begin".into(), "inspect".into(), "light".into()],
            resources: vec!["flame".into()],
        },
        operations: vec![ProviderOperationDecl {
            key: "glow".into(),
            module: "lanterns".into(),
            function: "glow".into(),
            signature: OperationSignature {
                generics: vec![],
                params: vec![],
                result: "()".into(),
            },
            authority: vec![],
            origin: "lanterns.private".into(),
            resources: vec!["flame".into()],
            phases: vec!["begin".into(), "light".into()],
            pools: PACKED,
            effects: 0,
            abi_revision: 1,
        }],
        inputs: vec![
            input("lamp", "Lamp", ProviderBinding::Named, LAMP),
            input("seed", "Seed", ProviderBinding::HostOnly, SEED),
        ],
        phases: vec!["begin".into(), "inspect".into(), "light".into()],
        resources: vec!["flame".into()],
    }
}

pub(super) fn host() -> HostTypes {
    HostTypes {
        core: vec![ty(DIR), ty(CLOCK), ty(SECRET)],
    }
}

/// An image serving `roots` of `inventory`, with every function at `base + tag`.
pub(super) fn image(
    inventory: &DriverInventory,
    roots: &[&str],
    base: u64,
    imports: bool,
) -> ImageInventory {
    let mut functions: Vec<FunctionIdentity> = inventory
        .exports
        .iter()
        .map(|e| e.function.clone())
        .collect();
    functions.push(id(30));
    if let Some(pair) = inventory.launch.as_ref().and_then(|l| l.pair.as_ref()) {
        functions.push(pair.launch.clone());
    }
    ImageInventory {
        code: base..base + 0x1000,
        functions: functions
            .into_iter()
            .map(|function| ImageFunction {
                address: base + u64::from(function.identity[1]),
                function,
            })
            .collect(),
        roots: roots.iter().map(|r| (*r).to_owned()).collect(),
        projections: inventory
            .projections
            .iter()
            .filter(|p| roots.contains(&p.root.as_str()))
            .cloned()
            .collect(),
        imports: if imports {
            inventory.imports.clone()
        } else {
            vec![]
        },
        pool: if imports { PACKED } else { OFFLINE },
    }
}

pub(super) const RELEASE: ReleaseId = [7; 32];

pub(super) fn admit_live(inventory: DriverInventory, base: u64) -> Admitted {
    let live = image(&inventory, &["begin", "light"], base, true);
    admit(inventory, RELEASE, RELEASE, provider(), &host(), &live).unwrap()
}

#[test]
fn two_clients_of_one_driver_run_their_own_launch_thunks_concurrently() {
    let a = admit_live(inventory(21), 0x10_000);
    let b = admit_live(inventory(22), 0x20_000);
    // Each client image binds its own thunk at its own image address.
    let thunk = u64::from(THUNK);
    let thunks: [(u64, u64); 2] = [(0x10_000 + thunk, 40), (0x20_000 + thunk, 2)];
    let run = |admitted: &Admitted| {
        let address = admitted.select("begin").unwrap().address;
        let produced = thunks.iter().find(|(a, _)| *a == address).unwrap().1;
        run_launch(&LaunchCell::default(), Pins::new(|| {}), |_| {
            if produced + 2 == 42 { Ok(()) } else { Err(()) }
        })
    };
    let (ra, rb) = std::thread::scope(|s| {
        let ra = s.spawn(|| run(&a));
        let rb = s.spawn(|| run(&b));
        (ra.join().unwrap(), rb.join().unwrap())
    });
    assert_eq!(ra, LaunchOutcome::Finished(Ok(())));
    assert_eq!(rb, LaunchOutcome::Finished(Err(())));
    // Swapping the clients' images refuses before any guest code runs.
    let swapped = image(&inventory(22), &["begin", "light"], 0x20_000, true);
    assert_eq!(
        admit(
            inventory(21),
            RELEASE,
            RELEASE,
            provider(),
            &host(),
            &swapped
        )
        .unwrap_err(),
        AdmitError::Revision(id(THUNK).identity)
    );
}

#[test]
fn host_selects_a_phase_and_acquires_only_its_slots() {
    let inv = inventory(21);
    let both = image(&inv, &["begin", "light"], 0x10_000, true);
    let live = admit(inv.clone(), RELEASE, RELEASE, provider(), &host(), &both).unwrap();
    let names = |key| -> Vec<String> {
        live.select(key)
            .unwrap()
            .slots
            .iter()
            .map(|(s, _)| s.name.clone())
            .collect()
    };
    assert_eq!(names("begin"), ["dir", "ticks", "lamp", "token"]);
    assert_eq!(names("light"), ["dir", "lamp"]);
    assert_eq!(live.select("light").unwrap().address, 0x10_000 + 2);
    assert_eq!(
        live.select("begin").unwrap().address,
        0x10_000 + u64::from(THUNK)
    );
    assert_eq!(
        live.select("sum").unwrap_err(),
        SelectError::NotHost("sum".into())
    );
    assert_eq!(
        live.select("inspect").unwrap_err(),
        SelectError::NotInImage("inspect".into())
    );
    assert_eq!(live.process_entry(), Err(SelectError::HostOnly));

    // The offline image serves the grant-free operation with zero slots.
    let off = image(&inv, &["inspect"], 0x30_000, false);
    let offline = admit(inv, RELEASE, RELEASE, provider(), &host(), &off).unwrap();
    assert!(offline.select("inspect").unwrap().slots.is_empty());
    assert_eq!(
        offline.select("begin").unwrap_err(),
        SelectError::NotInImage("begin".into())
    );
}

#[test]
fn public_selection_admits_public_exports_and_refuses_host_entries() {
    let live = admit_live(inventory(21), 0x10_000);
    let public = live.select_public("sum").unwrap();
    assert_eq!(public.key, "sum");
    assert_eq!(public.address, 0x10_000 + 4);
    assert!(public.slots.is_empty());

    // Symmetric refusal: a public caller cannot invoke any Host export,
    // whether served by this image or not.
    assert_eq!(
        live.select_public("begin").unwrap_err(),
        SelectError::NotPublic("begin".into())
    );
    assert_eq!(
        live.select_public("light").unwrap_err(),
        SelectError::NotPublic("light".into())
    );
    assert_eq!(
        live.select_public("inspect").unwrap_err(),
        SelectError::NotPublic("inspect".into())
    );
    assert_eq!(
        live.select_public("missing").unwrap_err(),
        SelectError::Unknown("missing".into())
    );
    // Symmetric counterpart: Host selection refuses the Public export.
    assert_eq!(
        live.select("sum").unwrap_err(),
        SelectError::NotHost("sum".into())
    );
    assert_eq!(
        live.select("missing").unwrap_err(),
        SelectError::Unknown("missing".into())
    );
}

#[test]
fn absent_serving_secret_stops_the_primary_before_either_call_only() {
    let live = admit_live(inventory(21), 0x10_000);
    let held = Arc::new(AtomicUsize::new(0));
    #[derive(Debug)]
    struct Held(Arc<AtomicUsize>);
    impl Drop for Held {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let mut asked = Vec::new();
    let mut source = |slot: &GrantSlot, _: &InputClass| {
        asked.push(slot.name.clone());
        (slot.ty != ty(SECRET)).then(|| {
            held.fetch_add(1, Ordering::SeqCst);
            Held(held.clone())
        })
    };
    let refused = acquire(&live.select("begin").unwrap(), &mut source).unwrap_err();
    assert_eq!(
        refused,
        NotStarted {
            status: 103,
            parameter: "token".into()
        }
    );
    assert_eq!(held.load(Ordering::SeqCst), 0, "acquired inputs released");
    let light = acquire(&live.select("light").unwrap(), &mut source).unwrap();
    assert_eq!(light.len(), 2);
    drop(light);
    assert_eq!(asked, ["dir", "ticks", "lamp", "token", "dir", "lamp"]);

    let inv = inventory(21);
    let off = image(&inv, &["inspect"], 0x30_000, false);
    let offline = admit(inv, RELEASE, RELEASE, provider(), &host(), &off).unwrap();
    let mut calls = 0;
    let values = acquire(&offline.select("inspect").unwrap(), |_, _| {
        calls += 1;
        None::<()>
    })
    .unwrap();
    assert_eq!((values.len(), calls), (0, 0));
}

#[test]
fn admission_refuses_each_mismatch_before_invocation() {
    let refuse = |inv: DriverInventory,
                  provider: InstalledProvider,
                  roots: &[&str],
                  edit: &dyn Fn(&mut ImageInventory)| {
        let mut img = image(&inv, roots, 0x10_000, true);
        edit(&mut img);
        admit(inv, RELEASE, RELEASE, provider, &host(), &img).unwrap_err()
    };
    let live: &[&str] = &["begin", "light"];
    let none = &|_: &mut ImageInventory| {};
    // Control: the unedited image is admitted.
    let control = image(&inventory(21), live, 0x10_000, true);
    assert!(
        admit(
            inventory(21),
            RELEASE,
            RELEASE,
            provider(),
            &host(),
            &control
        )
        .is_ok()
    );
    assert_eq!(
        admit(
            inventory(21),
            [8; 32],
            RELEASE,
            provider(),
            &host(),
            &control
        )
        .unwrap_err(),
        AdmitError::Release
    );

    let mut other = provider();
    other.protocol.version = 2;
    assert_eq!(
        refuse(inventory(21), other, live, none),
        AdmitError::Protocol
    );
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i.functions[0]
            .function
            .revision =
            [0; 32]),
        AdmitError::Revision(id(1).identity)
    );
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i.functions[0]
            .address = 0),
        AdmitError::Address(id(1).identity)
    );
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i
            .functions
            .retain(|f| f.function != id(30))),
        AdmitError::MissingFunction(id(30).identity)
    );

    // A counterfeit grant: a slot type neither the host nor the provider owns.
    let mut counterfeit = inventory(21);
    retype(&mut counterfeit, 2, 99);
    assert_eq!(
        refuse(counterfeit, provider(), live, none),
        AdmitError::InputOrigin("lamp".into())
    );
    // A HostOnly input in two slots.
    let mut twice = inventory(21);
    retype(&mut twice, 1, SEED);
    retype(&mut twice, 2, SEED);
    assert_eq!(
        refuse(twice, provider(), live, none),
        AdmitError::InputBinding("seed".into())
    );
    // A thunk whose parameter order differs from the bound slots.
    let mut thunk = inventory(21);
    let pair = thunk.launch.as_mut().unwrap().pair.as_mut().unwrap();
    pair.thunk.swap(0, 1);
    assert_eq!(refuse(thunk, provider(), live, none), AdmitError::ThunkAbi);

    // Imports: a revision the provider does not serve, an undeclared import,
    // a combined live and offline image, and the wrong pool.
    let mut revision = inventory(21);
    revision.imports = vec![glow(2)];
    assert_eq!(
        refuse(revision, provider(), live, none),
        AdmitError::Import("lanterns.glow".into())
    );
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i.imports[0]
            .operation =
            "dim".into()),
        AdmitError::Import("lanterns.dim".into())
    );
    assert_eq!(
        refuse(inventory(21), provider(), &["begin", "inspect"], none),
        AdmitError::Mask("lanterns.glow".into())
    );
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i.pool = OFFLINE),
        AdmitError::Mask("lanterns.glow".into())
    );
    // A host that does not serve a root's phase, or withholds a resource class
    // an import acquires.
    let mut unserved = provider();
    unserved.phases.retain(|p| p != "light");
    assert_eq!(
        refuse(inventory(21), unserved, live, none),
        AdmitError::Mask("light".into())
    );
    let mut withheld = provider();
    withheld.resources.clear();
    assert_eq!(
        refuse(inventory(21), withheld, live, none),
        AdmitError::Mask("lanterns.glow".into())
    );
    // A root whose reachability differs from the release, and a Public root.
    assert_eq!(
        refuse(inventory(21), provider(), live, &|i| i.projections[0]
            .digest = [0; 32]),
        AdmitError::Projection("begin".into())
    );
    assert_eq!(
        refuse(inventory(21), provider(), &["sum"], none),
        AdmitError::Projection("sum".into())
    );
}

fn retype(inventory: &mut DriverInventory, ordinal: usize, t: u8) {
    let launch = inventory.launch.as_mut().unwrap();
    launch.grants.slots[ordinal].ty = ty(t);
    launch.pair.as_mut().unwrap().thunk[ordinal].ty = ty(t);
}

fn counted(pins: &Arc<AtomicUsize>) -> Pins {
    let pins = pins.clone();
    Pins::new(move || {
        pins.fetch_add(1, Ordering::SeqCst);
    })
}

#[test]
fn a_stop_before_the_call_skips_the_root() {
    let pins = Arc::new(AtomicUsize::new(0));
    let cell = LaunchCell::default();
    assert_eq!(cell.stop(), StopRoute::Skip);
    let outcome = run_launch(&cell, counted(&pins), |_| -> Result<(), ()> {
        unreachable!("a skipped launch runs no guest code")
    });
    assert_eq!(outcome, LaunchOutcome::Cancelled);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert!(!cell.is_ready());
    assert_eq!(cell.stop(), StopRoute::Finished);

    // A root that panics still releases its pins once and finishes the launch.
    let pins = Arc::new(AtomicUsize::new(0));
    let cell = LaunchCell::default();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        run_launch(&cell, counted(&pins), |_| -> Result<(), ()> {
            panic!("root")
        })
    }));
    assert!(panicked.is_err());
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(cell.stop(), StopRoute::Finished);
}

#[test]
fn a_stop_during_the_call_is_latched_once_for_the_root() {
    let pins = Arc::new(AtomicUsize::new(0));
    let cell = LaunchCell::default();
    let (started, running) = std::sync::mpsc::channel();
    let (taken, delivered) = std::sync::mpsc::channel();
    let outcome = std::thread::scope(|s| {
        let launch = s.spawn(|| {
            run_launch(&cell, counted(&pins), |control| -> Result<(), ()> {
                assert!(control.ready(), "admitted ready transition");
                assert!(!control.ready(), "readiness publishes once");
                started.send(()).unwrap();
                taken.send(control.wait(|| false) == Woke::Stop).unwrap();
                taken.send(control.take_stop()).unwrap();
                Ok(())
            })
        });
        running.recv().unwrap();
        assert_eq!(cell.stop(), StopRoute::Root);
        assert_eq!(cell.stop(), StopRoute::Repeated);
        launch.join().unwrap()
    });
    assert_eq!(outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(delivered.try_iter().collect::<Vec<_>>(), [true, false]);
    assert_eq!(pins.load(Ordering::SeqCst), 1);
    assert_eq!(cell.stop(), StopRoute::Finished);

    // A stop latched before the root's ready transition: readiness is never
    // published, and the root's own error is the start's result.
    let cell = LaunchCell::default();
    let outcome = run_launch(&cell, Pins::new(|| {}), |control| {
        assert_eq!(cell.stop(), StopRoute::Root);
        assert!(!control.ready());
        assert!(control.take_stop());
        Err(7)
    });
    assert_eq!(outcome, LaunchOutcome::Finished(Err(7)));
    assert!(!cell.is_ready());
}

#[test]
fn a_denied_seat_refuses_without_opening_the_directory() {
    #[derive(Default)]
    struct Opener {
        directory: usize,
        seats: Vec<Seat>,
    }
    impl StoreOpener for Opener {
        type Store = ();
        fn directory(&mut self, _: StoreId) {
            self.directory += 1;
        }
        fn seat(&mut self, seat: Seat) {
            self.seats.push(seat);
        }
    }
    let store = StoreId([3; 32]);
    let request = StoreRequest {
        operation: "begin",
        store,
        backing: Backing::Seat,
    };
    let seat = |operation: &str, s: StoreId| Seat {
        operation: operation.into(),
        store: s,
    };
    let mut opener = Opener::default();
    for denied in [
        None,
        Some(seat("light", store)),
        Some(seat("begin", StoreId([4; 32]))),
    ] {
        assert_eq!(
            open_store(request, denied, &mut opener),
            Err(StoreRefusal::NoSeat)
        );
    }
    assert_eq!((opener.directory, opener.seats.len()), (0, 0));
    assert_eq!(
        open_store(request, Some(seat("begin", store)), &mut opener),
        Ok(())
    );
    assert_eq!(opener.seats, [seat("begin", store)]);
    assert_eq!(opener.directory, 0);
}
