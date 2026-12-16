//! Laws of the launcher's driver boundary: every start goes through
//! [`DriverBoundary::launch`] with the `lanterns` fixtures of the sibling host
//! laws, and a recording guest counts every guest call.

use super::boundary::*;
use super::host_laws::{host, image, inventory, provider};
use super::linked_laws::link;
use super::{ReleaseRefusal, ServedRoots, release_of};
use hirsel_core_ids::ContentHash;
use hirsel_core_layout::driver_abi::HandleError;
use hirsel_core_layout::driver_abi::inventory::DriverInventory;
use hirsel_core_layout::driver_abi::inventory::GrantSlot;
use hirsel_rt_host::driver_host::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) const EVIDENCE: ContentHash = ContentHash([5; 32]);
const GLOW: u64 = 0b01;

/// The operator's record for the client whose producer is `producer`.
pub(super) fn approval(producer: u8) -> Approval {
    Approval(release_of(&inventory(producer), EVIDENCE).unwrap())
}

/// Encoded inventory, the linked module and the digest its delivery records,
/// and the roots it serves.
pub(super) struct Delivered {
    pub(super) bytes: Vec<u8>,
    pub(super) host: HostTypes,
    pub(super) module: Vec<u8>,
    pub(super) digest: ContentHash,
    pub(super) served: ServedRoots,
}

impl Delivered {
    /// The release `inventory` with the image `image` linked as a module.
    pub(super) fn linked(inventory: &DriverInventory, image: &ImageInventory) -> Self {
        let module = link(image);
        Self {
            bytes: inventory.encode().unwrap(),
            host: host(),
            digest: hirsel_mod::digest(&module),
            module,
            served: ServedRoots {
                roots: image.roots.clone(),
                projections: image.projections.clone(),
                imports: image.imports.clone(),
            },
        }
    }
}

/// The client `producer`, every function at its tag in the image's text.
pub(super) fn delivered(producer: u8) -> Delivered {
    let inv = inventory(producer);
    Delivered::linked(&inv, &image(&inv, &["begin", "light"], 0, true))
}

pub(super) fn start<'a>(
    execution: u64,
    d: &'a Delivered,
    evidence: ContentHash,
    approval: Approval,
    invocation: Invocation<'a>,
) -> Start<'a> {
    Start {
        execution,
        image: DriverImage {
            inventory: &d.bytes,
            evidence,
            provider: provider(),
            host: &d.host,
            linked: LinkedImage {
                module: &d.module,
                digest: d.digest,
                served: d.served.clone(),
                pool: 1,
            },
        },
        approval,
        invocation,
    }
}

/// The root's extra work, given the `lamp` word acquired for this start.
type Body = Box<dyn FnMut(&Session<'_>, u64)>;

/// Records every guest call. Provider slots are supplied a `GLOW` word; Core
/// slots a placeholder; `absent` names a slot whose source is missing.
#[derive(Default)]
pub(super) struct Guest {
    absent: Option<&'static str>,
    pub(super) calls: Vec<String>,
    lamp: Option<u64>,
    pub(super) target: Option<(String, u64)>,
    inputs: usize,
    body: Option<Body>,
}

impl DriverGuest for Guest {
    type Input = u64;
    type Error = ();

    fn input(&mut self, slot: &GrantSlot, class: &InputClass, s: &Supply<'_>) -> Option<u64> {
        self.calls.push(format!("input {}", slot.name));
        if self.absent == Some(slot.name.as_str()) {
            return None;
        }
        match class {
            InputClass::Core | InputClass::Execution(_) => Some(0),
            InputClass::Provider { .. } => {
                let word = s.designate(GLOW).unwrap();
                self.lamp = Some(word);
                Some(word)
            }
        }
    }

    fn run(
        &mut self,
        target: Target<'_>,
        inputs: Vec<u64>,
        s: &Session<'_>,
        _: &RootControl<'_>,
    ) -> Result<(), ()> {
        self.calls.push("run".into());
        if let Target::Export { key, address } = target {
            self.target = Some((key.to_owned(), address));
        }
        self.inputs = inputs.len();
        if let Some(body) = &mut self.body {
            body(s, self.lamp.expect("begin acquires lamp"));
        }
        Ok(())
    }
}

fn counted_pins(released: &Arc<AtomicUsize>) -> Pins {
    let released = released.clone();
    Pins::new(move || {
        released.fetch_add(1, Ordering::SeqCst);
    })
}

#[test]
fn an_approved_release_is_admitted_and_its_selected_phase_dispatched() {
    let boundary = DriverBoundary::default();
    let d = delivered(21);
    let released = Arc::new(AtomicUsize::new(0));
    let mut guest = Guest::default();
    let launched = boundary
        .launch(
            start(1, &d, EVIDENCE, approval(21), Invocation::Host("begin")),
            &LaunchCell::default(),
            counted_pins(&released),
            &mut guest,
        )
        .unwrap();
    assert_eq!(launched.outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(launched.execution.generation(), 1);
    assert_eq!(
        guest.calls,
        [
            "input dir",
            "input ticks",
            "input lamp",
            "input token",
            "run"
        ]
    );
    // The paired `begin` runs as its launch thunk, at the thunk's tag past
    // the image base, with every slot of the thunk.
    assert_eq!(
        guest.target,
        Some(("begin".to_owned(), u64::from(super::host_laws::THUNK)))
    );
    assert_eq!(guest.inputs, 4);
    assert_eq!(released.load(Ordering::SeqCst), 1);

    // The projected `light` takes only `dir` and `lamp`, without the producer.
    let mut guest = Guest::default();
    let launched = boundary
        .launch(
            start(2, &d, EVIDENCE, approval(21), Invocation::Host("light")),
            &LaunchCell::default(),
            Pins::new(|| {}),
            &mut guest,
        )
        .unwrap();
    assert_eq!(launched.outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(guest.calls, ["input dir", "input lamp", "run"]);
    assert_eq!(guest.target, Some(("light".to_owned(), 2)));
    assert_eq!(guest.inputs, 2);
}

#[test]
fn an_unapproved_or_tampered_release_never_reaches_guest_code() {
    let boundary = DriverBoundary::default();
    let d21 = delivered(21);
    let d22 = delivered(22);
    let mut malformed = delivered(21);
    malformed.bytes.truncate(4);
    let release = || ReleaseRefusal::Admit(AdmitError::Release);
    let cases: [(&Delivered, ContentHash, Approval, ReleaseRefusal); 4] = [
        // The operator approved another release.
        (&d21, EVIDENCE, Approval([9; 32]), release()),
        // Another installation of the provider under the approved inventory.
        (&d21, ContentHash([6; 32]), approval(21), release()),
        // A rebuilt client image whose inventory is not the approved one.
        (&d22, EVIDENCE, approval(21), release()),
        (
            &malformed,
            EVIDENCE,
            approval(21),
            ReleaseRefusal::Inventory(String::new()),
        ),
    ];
    for (d, evidence, approved, expected) in cases {
        let released = Arc::new(AtomicUsize::new(0));
        let mut guest = Guest::default();
        let refused = boundary
            .launch(
                start(1, d, evidence, approved, Invocation::Host("begin")),
                &LaunchCell::default(),
                counted_pins(&released),
                &mut guest,
            )
            .unwrap_err();
        match (refused, expected) {
            (
                LaunchRefusal::Release(ReleaseRefusal::Inventory(_)),
                ReleaseRefusal::Inventory(_),
            ) => {}
            (refused, expected) => assert_eq!(refused, LaunchRefusal::Release(expected)),
        }
        assert!(guest.calls.is_empty(), "{:?}", guest.calls);
        assert_eq!(released.load(Ordering::SeqCst), 1, "pins released once");
    }
    // No refused start activated the execution: its first launch is generation 1.
    let launched = boundary
        .launch(
            start(1, &d21, EVIDENCE, approval(21), Invocation::Host("begin")),
            &LaunchCell::default(),
            Pins::new(|| {}),
            &mut Guest::default(),
        )
        .unwrap();
    assert_eq!(launched.execution.generation(), 1);
}

#[test]
fn the_boundary_runs_host_exports_only_for_the_host_and_keeps_public_closed() {
    let boundary = DriverBoundary::default();
    let d = delivered(21);
    let refusals = [
        (
            Invocation::Host("sum"),
            LaunchRefusal::Select(SelectError::NotHost("sum".into())),
        ),
        (
            Invocation::Public("begin"),
            LaunchRefusal::Select(SelectError::NotPublic("begin".into())),
        ),
        // A Public export a public caller names is still refused: admission is closed.
        (Invocation::Public("sum"), LaunchRefusal::PublicClosed),
        (
            Invocation::Process,
            LaunchRefusal::Select(SelectError::HostOnly),
        ),
        (
            Invocation::Host("inspect"),
            LaunchRefusal::Select(SelectError::NotInImage("inspect".into())),
        ),
    ];
    for (invocation, expected) in refusals {
        let mut guest = Guest::default();
        let refused = boundary
            .launch(
                start(1, &d, EVIDENCE, approval(21), invocation),
                &LaunchCell::default(),
                Pins::new(|| {}),
                &mut guest,
            )
            .unwrap_err();
        assert_eq!(refused, expected, "{invocation:?}");
        assert!(guest.calls.is_empty(), "{invocation:?}");
    }
    // An absent serving secret stops the primary before either call.
    let mut guest = Guest {
        absent: Some("token"),
        ..Guest::default()
    };
    let refused = boundary
        .launch(
            start(1, &d, EVIDENCE, approval(21), Invocation::Host("begin")),
            &LaunchCell::default(),
            Pins::new(|| {}),
            &mut guest,
        )
        .unwrap_err();
    assert_eq!(
        refused,
        LaunchRefusal::NotStarted(NotStarted {
            status: 103,
            parameter: "token".into()
        })
    );
    assert_eq!(
        guest.calls,
        ["input dir", "input ticks", "input lamp", "input token"]
    );
}

/// Launch `begin` as `execution` with `body` in the root.
fn run(
    boundary: &DriverBoundary,
    execution: u64,
    cell: &LaunchCell,
    body: impl FnMut(&Session<'_>, u64) + 'static,
) -> (Launched<()>, Option<u64>) {
    let d = delivered(21);
    let mut guest = Guest {
        body: Some(Box::new(body)),
        ..Guest::default()
    };
    let launched = boundary
        .launch(
            start(
                execution,
                &d,
                EVIDENCE,
                approval(21),
                Invocation::Host("begin"),
            ),
            cell,
            Pins::new(|| {}),
            &mut guest,
        )
        .unwrap();
    (launched, guest.lamp)
}

#[test]
fn every_launch_exit_retires_its_generation_and_guests_cannot_probe_other_owners() {
    let boundary = DriverBoundary::default();
    let (first, word) = run(&boundary, 7, &LaunchCell::default(), |_, _| ());
    let word = word.unwrap();
    assert_eq!(first.outcome, LaunchOutcome::Finished(Ok(())));
    assert_eq!(first.execution.generation(), 1);

    // The wake is generation 2; the pre-teardown word stays dead in it, and a
    // live word of another execution reads as unknown, not as another owner's.
    let (second, own) = run(&boundary, 7, &LaunchCell::default(), move |s, _| {
        assert_eq!(
            s.use_word(word, "lamp", GLOW, |_| ()),
            Err(CustodyError::Handle(HandleError::Stale))
        );
    });
    assert_eq!(second.execution.generation(), 2);
    let own = own.unwrap();
    assert_ne!(own, word);

    let boundary = Arc::new(boundary);
    let outer = boundary.clone();
    let (third, _) = run(&outer, 7, &LaunchCell::default(), {
        let inner = boundary.clone();
        move |outer_session, outer_word| {
            // The generation is live across the root: its own word is usable.
            assert_eq!(
                outer_session.use_word(outer_word, "lamp", GLOW, |_| ()),
                Ok(())
            );
            let (other, _) = run(&inner, 8, &LaunchCell::default(), move |s, _| {
                assert_eq!(
                    s.use_word(outer_word, "lamp", GLOW, |_| ()),
                    Err(CustodyError::Handle(HandleError::Unknown))
                );
                assert_eq!(
                    s.attenuate(outer_word, "lamp", GLOW),
                    Err(CustodyError::Handle(HandleError::Unknown))
                );
            });
            assert_eq!(other.execution.generation(), 1);
        }
    });
    assert_eq!(third.execution.generation(), 3);

    // A stop before the call cancels the launch and still retires it.
    let cell = LaunchCell::default();
    assert_eq!(cell.stop(), StopRoute::Skip);
    let (stopped, _) = run(&boundary, 7, &cell, |_, _| panic!("no root after a stop"));
    assert_eq!(stopped.outcome, LaunchOutcome::Cancelled);
    assert_eq!(stopped.execution.generation(), 4);

    // A panicking root unwinds through the boundary and retires it too.
    let panicked = catch_unwind(AssertUnwindSafe(|| {
        run(&boundary, 7, &LaunchCell::default(), |_, _| {
            panic!("guest panic")
        })
    }));
    assert!(panicked.is_err());
    let (woken, _) = run(&boundary, 7, &LaunchCell::default(), |_, _| ());
    assert_eq!(woken.execution.generation(), 6);
}

mod checked_release {
    use super::super::host_laws::{CLOCK, DIR, LAMP, SECRET, ty};
    use super::*;
    use hirsel_core_driver::driver_inventory::{
        CheckedDriver, CheckedHeader, DriverInventory, FunctionIdentity, HeaderParam, ParamMode,
        build_inventory,
    };
    use hirsel_core_ids::DefPath;
    use hirsel_core_ir::Identity;
    use hirsel_core_layout::driver_abi::inventory::Call;
    use hirsel_pkg::package_content::DriverContent;
    use hirsel_pkg::package_manifest::{Callable, DriverEntry, DriverProtocol};
    use std::collections::{BTreeMap, BTreeSet};

    fn driver_fn(name: &str) -> DefPath {
        DefPath::from_full(&format!(
            "acme.example/lantern_driver@1/lantern_driver/{name}"
        ))
        .unwrap()
    }

    fn client_fn(name: &str) -> DefPath {
        DefPath::from_full(&format!(
            "acme.example/lantern_client@1/lantern_client/{name}"
        ))
        .unwrap()
    }

    fn param(name: &str, t: u8, mode: ParamMode) -> HeaderParam {
        HeaderParam {
            name: name.into(),
            ty: ty(t),
            mode,
        }
    }

    /// The `lanterns` driver of the host laws as its check holds it: Host
    /// `begin` (primary), `light` (a phase) and `inspect`, a Public `sum`, the
    /// client producer `configure` and the reference `enlist`.
    fn checked_inventory() -> DriverInventory {
        let callable = |call, name: &str| Callable {
            call,
            path: driver_fn(name),
        };
        let content = DriverContent {
            open_alias: "client".into(),
            entry: DriverEntry::Hosted {
                key: "begin".into(),
                produce: Some(vec!["configure".into()]),
            },
            callables: BTreeMap::from([
                ("begin".into(), callable(Call::Host, "begin")),
                ("inspect".into(), callable(Call::Host, "inspect")),
                ("light".into(), callable(Call::Host, "light")),
                ("sum".into(), callable(Call::Public, "sum")),
            ]),
            protocol: Some(DriverProtocol {
                provider: "lanterns".into(),
                version: 1,
                references: BTreeMap::from([("enlist".into(), vec!["enlist".into()])]),
            }),
        };
        let header = |params, ok| CheckedHeader {
            params,
            ok: ty(ok),
            error: ty(61),
        };
        let plain = ParamMode::Plain;
        let headers = BTreeMap::from([
            (
                driver_fn("begin"),
                header(
                    vec![
                        param("dir", DIR, plain),
                        param("ticks", CLOCK, plain),
                        param("lamp", LAMP, plain),
                        param("config", 60, ParamMode::Take),
                    ],
                    62,
                ),
            ),
            (
                driver_fn("light"),
                header(
                    vec![param("dir", DIR, plain), param("lamp", LAMP, plain)],
                    62,
                ),
            ),
            (
                client_fn("configure"),
                header(vec![param("token", SECRET, plain)], 60),
            ),
        ]);
        let addresses = functions()
            .into_iter()
            .enumerate()
            .map(|(i, path)| (Identity::plain(path), code_address(i)))
            .collect();
        let fixture = super::super::host_laws::inventory(21);
        build_inventory(&CheckedDriver {
            content: &content,
            producer: Some(&client_fn("configure")),
            launch: Some(&driver_fn("begin$launch")),
            references: &BTreeMap::from([("enlist".into(), client_fn("enlist"))]),
            phases: &BTreeSet::from(["light".into()]),
            headers: &headers,
            unit: &ty(62),
            provider_root: Some(super::super::host_laws::PROVIDER_ROOT),
            identity: &|path| functions().contains(path).then(|| prog9(path)),
            addresses: &addresses,
            roots: &|_, _| {
                Some(hirsel_core_layout::driver_abi::inventory::ResultLayout {
                    size: 16,
                    align: 8,
                    charge: 16,
                    tag: 0,
                })
            },
            imports: &fixture.imports,
            projections: &fixture.projections,
        })
        .unwrap()
    }

    /// Every function the release names, in image order.
    fn functions() -> Vec<DefPath> {
        vec![
            driver_fn("begin"),
            driver_fn("inspect"),
            driver_fn("light"),
            driver_fn("sum"),
            client_fn("configure"),
            client_fn("enlist"),
            driver_fn("begin$launch"),
        ]
    }

    /// Where the image's text places the first function.
    const BASE: u64 = 0x10;

    /// The image-local address of `path`: its position in [`functions`] past
    /// [`BASE`].
    fn address(path: &DefPath) -> u64 {
        BASE + functions().iter().position(|p| p == path).unwrap() as u64
    }

    /// The PROG-9 identity bytes of the function at `path`: the version byte 3
    /// and an S text of a function without parameters or result (by hand).
    fn prog9(path: &DefPath) -> Vec<u8> {
        let mut bytes = vec![3];
        bytes.extend_from_slice(format!("{path}()->()").as_bytes());
        bytes
    }

    /// The code address the release records for the function at `index`.
    fn code_address(index: usize) -> ContentHash {
        ContentHash([index as u8 + 1; 32])
    }

    /// The linked image of the release: each function's descriptor carries its
    /// PROG-9 identity bytes and the revision `code.revision` frames from its
    /// code address (by hand) and names the function's own text, serving
    /// `begin` and `light`.
    fn delivered(inventory: &DriverInventory) -> Delivered {
        let image_function = |(index, path): (usize, &DefPath)| ImageFunction {
            function: FunctionIdentity {
                identity: prog9(path),
                revision: ContentHash::of_parts(
                    "hirsel.code-revision.v2",
                    [&code_address(index).0[..]],
                )
                .0,
            },
            address: address(path),
        };
        let roots = ["begin", "light"];
        Delivered::linked(
            inventory,
            &ImageInventory {
                code: 0..0x1000,
                functions: functions().iter().enumerate().map(image_function).collect(),
                roots: roots.iter().map(|r| (*r).to_owned()).collect(),
                projections: (inventory.projections.iter())
                    .filter(|p| roots.contains(&p.root.as_str()))
                    .cloned()
                    .collect(),
                imports: inventory.imports.clone(),
                pool: 1,
            },
        )
    }

    #[test]
    fn a_release_built_from_the_checked_driver_runs_host_phases_and_keeps_public_closed() {
        let built = checked_inventory();
        let d = delivered(&built);
        let approved = Approval(release_of(&built, EVIDENCE).unwrap());
        let boundary = DriverBoundary::default();

        let mut guest = Guest::default();
        let launched = boundary
            .launch(
                start(1, &d, EVIDENCE, approved, Invocation::Host("begin")),
                &LaunchCell::default(),
                Pins::new(|| {}),
                &mut guest,
            )
            .unwrap();
        assert_eq!(launched.outcome, LaunchOutcome::Finished(Ok(())));
        assert_eq!(
            guest.calls,
            [
                "input dir",
                "input ticks",
                "input lamp",
                "input token",
                "run"
            ]
        );
        assert_eq!(
            guest.target,
            Some(("begin".to_owned(), address(&driver_fn("begin$launch"))))
        );

        let mut guest = Guest::default();
        boundary
            .launch(
                start(2, &d, EVIDENCE, approved, Invocation::Host("light")),
                &LaunchCell::default(),
                Pins::new(|| {}),
                &mut guest,
            )
            .unwrap();
        assert_eq!(guest.calls, ["input dir", "input lamp", "run"]);

        let refusals = [
            // A Host entry is never a public callable.
            (
                Invocation::Public("begin"),
                LaunchRefusal::Select(SelectError::NotPublic("begin".into())),
            ),
            (
                Invocation::Public("inspect"),
                LaunchRefusal::Select(SelectError::NotPublic("inspect".into())),
            ),
            // A protocol reference is not callable by any route.
            (
                Invocation::Public("enlist"),
                LaunchRefusal::Select(SelectError::Unknown("enlist".into())),
            ),
            (
                Invocation::Host("enlist"),
                LaunchRefusal::Select(SelectError::Unknown("enlist".into())),
            ),
            // Nor is the client producer, outside the primary's launch thunk.
            (
                Invocation::Public("configure"),
                LaunchRefusal::Select(SelectError::Unknown("configure".into())),
            ),
            (Invocation::Public("sum"), LaunchRefusal::PublicClosed),
            (
                Invocation::Host("sum"),
                LaunchRefusal::Select(SelectError::NotHost("sum".into())),
            ),
            (
                Invocation::Process,
                LaunchRefusal::Select(SelectError::HostOnly),
            ),
        ];
        for (invocation, expected) in refusals {
            let mut guest = Guest::default();
            let refused = boundary
                .launch(
                    start(3, &d, EVIDENCE, approved, invocation),
                    &LaunchCell::default(),
                    Pins::new(|| {}),
                    &mut guest,
                )
                .unwrap_err();
            assert_eq!(refused, expected, "{invocation:?}");
            assert!(guest.calls.is_empty(), "{invocation:?}");
        }
    }
}
