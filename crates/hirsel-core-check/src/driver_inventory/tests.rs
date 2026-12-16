use super::*;
use hirsel_core_ids::ContentHash;

const UNIT: u8 = 0;
const DIR: u8 = 1;
const CLOCK: u8 = 2;
const RANDOM: u8 = 3;
const NET: u8 = 4;
const CONFIG: u8 = 5;
const EXIT: u8 = 6;
const OTHER: u8 = 7;
const PROVIDER_ROOT: [u8; 32] = [0x70; 32];

/// The result place every fixture root writes.
pub(super) const RESULT: ResultLayout = ResultLayout {
    size: 16,
    align: 8,
    charge: 16,
    tag: 0,
};

/// The roots of a plan over fixture types, none of which is a core grant
/// type: every word is a provider word.
pub(super) fn provider_roots(key: &str, grants: &GrantBindingPlan) -> Vec<RootAbi> {
    let root = |key: &str, words: usize| RootAbi {
        key: key.into(),
        result: RESULT,
        slots: vec![SlotAbi::Provider; words],
    };
    (grants.projections.iter())
        .map(|p| root(&p.key, p.primary_ordinals.len()))
        .chain([root(key, grants.slots.len())])
        .collect()
}

fn ty(tag: u8) -> ClosedType {
    ClosedType(vec![tag])
}

fn id(tag: u8) -> FunctionIdentity {
    FunctionIdentity {
        identity: vec![tag; 4],
        revision: [tag; 32],
    }
}

fn param(name: &str, t: u8) -> HeaderParam {
    HeaderParam {
        name: name.into(),
        ty: ty(t),
        mode: ParamMode::Plain,
    }
}

fn take(name: &str, t: u8) -> HeaderParam {
    HeaderParam {
        mode: ParamMode::Take,
        ..param(name, t)
    }
}

fn header(function: u8, params: Vec<HeaderParam>, ok: u8, error: u8) -> FunctionHeader {
    FunctionHeader {
        function: id(function),
        params,
        ok: ty(ok),
        error: ty(error),
    }
}

/// `run(input: Dir, output: Dir, clock: Clock, random: Random, take config: Config)`.
fn primary() -> FunctionHeader {
    header(
        1,
        vec![
            param("input", DIR),
            param("output", DIR),
            param("clock", CLOCK),
            param("random", RANDOM),
            take("config", CONFIG),
        ],
        UNIT,
        EXIT,
    )
}

/// `configure(net: Net, timer: Clock) -> Result[Config, Exit]`.
fn producer() -> FunctionHeader {
    header(
        9,
        vec![param("net", NET), param("timer", CLOCK)],
        CONFIG,
        EXIT,
    )
}

#[test]
fn produce_pair_builds_the_thunk_without_the_moved_value() {
    let pair = produce_pair(&primary(), &producer(), id(20), &ty(UNIT)).unwrap();
    let names: Vec<&str> = pair.thunk.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        ["input", "output", "clock", "random", "net", "timer"]
    );
    assert_eq!(pair.driver_inputs, 4);
    assert_eq!((pair.moved, pair.error), (ty(CONFIG), ty(EXIT)));
}

#[test]
fn produce_pair_refuses_every_mismatch() {
    let cases: [(LaunchError, fn(&mut FunctionHeader, &mut FunctionHeader)); 6] = [
        (LaunchError::SuccessMismatch, |_, p| p.ok = ty(OTHER)),
        (LaunchError::ErrorMismatch, |_, p| p.error = ty(OTHER)),
        (LaunchError::PrimaryResult, |m, _| m.ok = ty(OTHER)),
        (LaunchError::UnpairedProduce, |m, _| {
            m.params.pop();
        }),
        (
            LaunchError::MisplacedTake {
                function: "producer",
                name: "net".into(),
            },
            |_, p| p.params[0].mode = ParamMode::Take,
        ),
        (
            LaunchError::MisplacedTake {
                function: "launch phase",
                name: "input".into(),
            },
            |m, _| m.params[0].mode = ParamMode::Take,
        ),
    ];
    for (expected, change) in cases {
        let (mut m, mut p) = (primary(), producer());
        change(&mut m, &mut p);
        assert_eq!(produce_pair(&m, &p, id(20), &ty(UNIT)), Err(expected));
    }
}

#[test]
fn producer_input_cannot_reuse_a_kind_wide_launch_input_name() {
    // Both declare a Clock named `clock`: one kind-wide grant would otherwise
    // satisfy two inputs through one name.
    let mut clashing = producer();
    clashing.params[1].name = "clock".into();
    let error = grant_binding_plan(&primary(), Some(&clashing), &[]).unwrap_err();
    assert_eq!(
        error,
        LaunchError::DuplicateParameter {
            name: "clock".into()
        }
    );
    assert!(error.to_string().contains("`clock`"));
}

#[test]
fn grant_plan_binds_d_then_p_and_projects_onto_d() {
    let setup = header(
        2,
        vec![param("input", DIR), param("random", RANDOM)],
        UNIT,
        EXIT,
    );
    let plan = grant_binding_plan(&primary(), Some(&producer()), &[("setup", &setup)]).unwrap();
    let slots: Vec<(u8, u32, &str)> = plan
        .slots
        .iter()
        .map(|s| (s.function.identity[0], s.ordinal, s.name.as_str()))
        .collect();
    assert_eq!(
        slots,
        [
            (1, 0, "input"),
            (1, 1, "output"),
            (1, 2, "clock"),
            (1, 3, "random"),
            (9, 0, "net"),
            (9, 1, "timer"),
        ]
    );
    assert_eq!(plan.projections[0].primary_ordinals, [0, 3]);
}

#[test]
fn zero_grant_pair_has_an_empty_plan() {
    let bare = header(1, vec![take("config", CONFIG)], UNIT, EXIT);
    let quiet = header(9, Vec::new(), CONFIG, EXIT);
    let plan = grant_binding_plan(&bare, Some(&quiet), &[]).unwrap();
    assert!(plan.slots.is_empty());
}

#[test]
fn export_grants_must_be_an_ordered_subsequence_of_d() {
    let refused = |params: Vec<HeaderParam>| {
        let export = header(2, params, UNIT, EXIT);
        grant_binding_plan(&primary(), Some(&producer()), &[("setup", &export)]).unwrap_err()
    };
    let at = |name: &str| ("setup".to_owned(), name.to_owned());
    // Swapped directories.
    let (export, name) = at("input");
    assert_eq!(
        refused(vec![param("output", DIR), param("input", DIR)]),
        LaunchError::ProjectionOrder { export, name }
    );
    // Same name, different type.
    let (export, name) = at("clock");
    assert_eq!(
        refused(vec![param("clock", RANDOM)]),
        LaunchError::ProjectionMismatch { export, name }
    );
    // A producer input exists in the flattened thunk but not in D.
    let (export, name) = at("net");
    assert_eq!(
        refused(vec![param("input", DIR), param("net", NET)]),
        LaunchError::ProjectionUnknown { export, name }
    );
    let (export, name) = at("input");
    assert_eq!(
        refused(vec![param("input", DIR), param("input", DIR)]),
        LaunchError::ProjectionOrder { export, name }
    );
    // A final take without produce.
    assert_eq!(
        grant_binding_plan(&primary(), None, &[]),
        Err(LaunchError::UnpairedTake)
    );
}

#[test]
fn offline_root_reaching_a_zero_argument_producer_is_refused() {
    let bare = header(1, vec![take("config", CONFIG)], UNIT, EXIT);
    let quiet = header(9, Vec::new(), CONFIG, EXIT);
    let pair = produce_pair(&bare, &quiet, id(20), &ty(UNIT)).unwrap();
    let launch = [id(1), id(9)];
    let offline = [id(2), id(9)];
    let clean = [id(2)];
    assert_eq!(
        refuse_offline_producer(&pair, "run", [("run", &launch[..]), ("setup", &clean[..])]),
        Ok(())
    );
    assert_eq!(
        refuse_offline_producer(
            &pair,
            "run",
            [("run", &launch[..]), ("setup", &offline[..])]
        ),
        Err(LaunchError::ProducerReachable {
            root: "setup".into()
        })
    );
}

/// A hosted driver built from headers: primary `run`, grant-bearing `setup`,
/// grant-free `describe`.
fn inventory(primary: FunctionHeader, exports_reversed: bool) -> DriverInventory {
    let setup = header(2, vec![param("input", DIR)], UNIT, EXIT);
    let pair = produce_pair(&primary, &producer(), id(20), &ty(UNIT)).unwrap();
    let grants = grant_binding_plan(&primary, Some(&producer()), &[("setup", &setup)]).unwrap();
    let export = |key: &str, function: u8| ExportEntry {
        key: key.into(),
        call: Call::Host,
        function: id(function),
    };
    let mut exports = vec![export("describe", 3), export("run", 1), export("setup", 2)];
    if exports_reversed {
        exports.reverse();
    }
    DriverInventory {
        entry: Entry::Hosted {
            key: "run".into(),
            produce: Some(id(9)),
        },
        protocol: Some(Protocol {
            provider: "host_api".into(),
            root: PROVIDER_ROOT,
            version: 1,
            references: Vec::new(),
        }),
        exports,
        launch: Some(LaunchPlan {
            pair: Some(pair),
            roots: provider_roots("run", &grants),
            grants,
        }),
        imports: Vec::new(),
        projections: Vec::new(),
    }
    .canonical()
    .unwrap()
}

#[test]
fn digest_follows_semantics_not_declaration_order() {
    let base = inventory_digest(&inventory(primary(), false)).unwrap();
    assert_eq!(inventory_digest(&inventory(primary(), true)).unwrap(), base);

    // Swapping two same-kind directories changes which directory each input
    // observes, so it changes the release.
    let mut swapped = primary();
    swapped.params.swap(0, 1);
    assert_ne!(inventory_digest(&inventory(swapped, false)).unwrap(), base);

    let evidence = ContentHash([1; 32]);
    let release = release_identity(base, evidence);
    assert_ne!(release.0, base.0);
    assert_ne!(release_identity(base, ContentHash([2; 32])), release);
}

mod checked_driver {
    use super::*;
    use hirsel_core_ids::DefPath;
    use hirsel_core_ir::Identity;
    use hirsel_pkg::package_content::DriverContent;
    use hirsel_pkg::package_manifest::{Callable, DriverEntry, DriverProtocol};
    use std::collections::{BTreeMap, BTreeSet};

    fn path(full: &str) -> DefPath {
        DefPath::from_full(full).unwrap()
    }

    fn driver_fn(name: &str) -> DefPath {
        path(&format!("acme.example/lamp_driver@1/lamp_driver/{name}"))
    }

    fn client_fn(name: &str) -> DefPath {
        path(&format!("acme.example/lamp_client@1/lamp_client/{name}"))
    }

    /// The hosted driver of [`inventory`] as its check holds it: Host `run`
    /// (primary), `setup` (a phase) and `describe` (grant-free), a Public
    /// `sum`, the client producer `configure` and the references `register`
    /// and `schema`.
    struct Fixture {
        content: DriverContent,
        producer: DefPath,
        launch: DefPath,
        references: BTreeMap<String, DefPath>,
        phases: BTreeSet<String>,
        headers: BTreeMap<DefPath, CheckedHeader>,
        identities: BTreeMap<DefPath, Vec<u8>>,
        addresses: BTreeMap<Identity, ContentHash>,
    }

    /// PROG-9 identity bytes: the version byte 3 and the S text, here of a
    /// function without parameters or result (by hand).
    fn prog9(path: &DefPath) -> Vec<u8> {
        let mut bytes = vec![3];
        bytes.extend_from_slice(format!("{path}()->()").as_bytes());
        bytes
    }

    fn fixture() -> Fixture {
        let callable = |call, name: &str| Callable {
            call,
            path: driver_fn(name),
        };
        let content = DriverContent {
            open_alias: "client".into(),
            entry: DriverEntry::Hosted {
                key: "run".into(),
                produce: Some(vec!["configure".into()]),
            },
            callables: BTreeMap::from([
                ("describe".into(), callable(Call::Host, "describe")),
                ("run".into(), callable(Call::Host, "run")),
                ("setup".into(), callable(Call::Host, "setup")),
                ("sum".into(), callable(Call::Public, "sum")),
            ]),
            protocol: Some(DriverProtocol {
                provider: "host_api".into(),
                version: 1,
                references: BTreeMap::from([
                    ("registration".into(), vec!["register".into()]),
                    ("schema".into(), vec!["schema".into()]),
                ]),
            }),
        };
        let references = BTreeMap::from([
            ("registration".into(), client_fn("register")),
            ("schema".into(), client_fn("schema")),
        ]);
        let checked = |h: FunctionHeader| CheckedHeader {
            params: h.params,
            ok: h.ok,
            error: h.error,
        };
        let headers = BTreeMap::from([
            (driver_fn("run"), checked(primary())),
            (
                driver_fn("setup"),
                checked(header(2, vec![param("input", DIR)], UNIT, EXIT)),
            ),
            (client_fn("configure"), checked(producer())),
        ]);
        let named = [
            driver_fn("run"),
            driver_fn("setup"),
            driver_fn("describe"),
            driver_fn("sum"),
            client_fn("configure"),
            client_fn("register"),
            client_fn("schema"),
            driver_fn("run$launch"),
        ];
        let identities = named
            .iter()
            .map(|path| (path.clone(), prog9(path)))
            .collect();
        let addresses = (named.into_iter().enumerate())
            .map(|(i, path)| (Identity::plain(path), ContentHash([i as u8 + 1; 32])))
            .collect();
        Fixture {
            content,
            producer: client_fn("configure"),
            launch: driver_fn("run$launch"),
            references,
            phases: BTreeSet::from(["setup".into()]),
            headers,
            identities,
            addresses,
        }
    }

    fn build(f: &Fixture) -> Result<DriverInventory, CheckedDriverError> {
        build_with(f, |_| {})
    }

    fn build_with(
        f: &Fixture,
        edit: impl FnOnce(&mut CheckedDriver<'_>),
    ) -> Result<DriverInventory, CheckedDriverError> {
        let identity = |path: &DefPath| f.identities.get(path).cloned();
        let mut driver = CheckedDriver {
            content: &f.content,
            producer: Some(&f.producer),
            launch: Some(&f.launch),
            references: &f.references,
            phases: &f.phases,
            headers: &f.headers,
            unit: &ty(UNIT),
            provider_root: Some(PROVIDER_ROOT),
            identity: &identity,
            addresses: &f.addresses,
            roots: &|_, _| Some(RESULT),
            imports: &[],
            projections: &[],
        };
        edit(&mut driver);
        build_inventory(&driver)
    }

    /// The function's PROG-9 identity bytes, and the revision as
    /// `code.revision` frames it from the code address (by hand).
    fn expected(path: &DefPath, f: &Fixture) -> FunctionIdentity {
        let address = f.addresses[&Identity::plain(path.clone())];
        FunctionIdentity {
            identity: prog9(path),
            revision: ContentHash::of_parts("hirsel.code-revision.v2", [&address.0[..]]).0,
        }
    }

    #[test]
    fn checked_driver_records_exact_identities_and_keeps_calls_and_references_apart() {
        let f = fixture();
        let built = build(&f).unwrap();
        let exports: Vec<_> = (built.exports.iter())
            .map(|e| (e.key.as_str(), e.call, e.function.clone()))
            .collect();
        assert_eq!(
            exports,
            [
                ("describe", Call::Host, expected(&driver_fn("describe"), &f)),
                ("run", Call::Host, expected(&driver_fn("run"), &f)),
                ("setup", Call::Host, expected(&driver_fn("setup"), &f)),
                ("sum", Call::Public, expected(&driver_fn("sum"), &f)),
            ]
        );
        let protocol = built.protocol.as_ref().unwrap();
        assert_eq!(
            protocol.references,
            [
                InternalReference {
                    key: "registration".into(),
                    selector: "client.register".into(),
                    function: expected(&client_fn("register"), &f),
                },
                InternalReference {
                    key: "schema".into(),
                    selector: "client.schema".into(),
                    function: expected(&client_fn("schema"), &f),
                },
            ]
        );
        // A reference is never an export, whatever its function.
        for reference in &protocol.references {
            assert!(built.export(&reference.key).is_none());
            assert!(
                built
                    .exports
                    .iter()
                    .all(|e| e.function != reference.function)
            );
        }
        let configure = expected(&client_fn("configure"), &f);
        assert_eq!(
            built.entry,
            Entry::Hosted {
                key: "run".into(),
                produce: Some(configure.clone()),
            }
        );
        let launch = built.launch.as_ref().unwrap();
        let pair = launch.pair.as_ref().unwrap();
        assert_eq!(
            (&pair.primary, &pair.producer, &pair.launch),
            (
                &expected(&driver_fn("run"), &f),
                &configure,
                &expected(&driver_fn("run$launch"), &f)
            )
        );
        // `setup(input: Dir)` is the phase projected onto the primary's `input`;
        // the grant-free `describe` receives no grants.
        assert_eq!(
            launch.grants.projections,
            [GrantProjection {
                key: "setup".into(),
                function: expected(&driver_fn("setup"), &f),
                primary_ordinals: vec![0],
            }]
        );
    }

    #[test]
    fn a_changed_reference_body_is_a_new_release() {
        let f = fixture();
        let base = inventory_digest(&build(&f).unwrap()).unwrap();
        let mut edited = fixture();
        edited.addresses.insert(
            Identity::plain(client_fn("schema")),
            ContentHash([0xee; 32]),
        );
        assert_ne!(inventory_digest(&build(&edited).unwrap()).unwrap(), base);
    }

    /// Bug: the launch schema zeroed the `schema` reference revision, so an
    /// edit to the client's schema body hot-staged instead of migrating.
    #[test]
    fn launch_schema_changes_on_a_schema_body_edit_and_on_no_other_body_edit() {
        let f = fixture();
        let base = launch_schema(&build(&f).unwrap()).unwrap();
        for path in f.addresses.keys().map(|id| id.definition.clone()) {
            let mut edited = fixture();
            edited
                .addresses
                .insert(Identity::plain(path.clone()), ContentHash([0xee; 32]));
            let inventory = build(&edited).unwrap();
            assert_ne!(
                inventory_digest(&inventory).unwrap(),
                inventory_digest(&build(&f).unwrap()).unwrap(),
                "{path:?} is a release function"
            );
            assert_eq!(
                launch_schema(&inventory).unwrap() != base,
                path == client_fn("schema"),
                "{path:?}"
            );
        }
    }

    #[test]
    fn checked_driver_refuses_unaddressed_functions_and_misplaced_phases() {
        let mut f = fixture();
        f.addresses.remove(&Identity::plain(client_fn("register")));
        assert_eq!(
            build(&f).unwrap_err(),
            CheckedDriverError::Unaddressed(client_fn("register"))
        );
        // A generic or unchecked function has no PROG-9 identity.
        let mut f = fixture();
        f.identities.remove(&client_fn("schema"));
        assert_eq!(
            build(&f).unwrap_err(),
            CheckedDriverError::Unidentified(client_fn("schema"))
        );

        // The check resolves exactly the reference keys the content declares.
        let mut f = fixture();
        f.references.insert("extra".into(), client_fn("schema"));
        assert_eq!(
            build(&f).unwrap_err(),
            CheckedDriverError::Reference("extra".into())
        );
        let mut f = fixture();
        f.references.remove("schema");
        assert_eq!(
            build(&f).unwrap_err(),
            CheckedDriverError::Reference("schema".into())
        );

        // A Public export is never a phase, and the primary is not its own.
        for phase in ["sum", "run", "inspect"] {
            let mut f = fixture();
            f.phases = BTreeSet::from([phase.into()]);
            assert_eq!(
                build(&f).unwrap_err(),
                CheckedDriverError::Phase(phase.into())
            );
        }

        // Without a hosted entry there are no phases.
        let mut f = fixture();
        f.content.entry = DriverEntry::ExportsOnly;
        assert_eq!(
            build_with(&f, |driver| {
                driver.producer = None;
                driver.launch = None;
            })
            .unwrap_err(),
            CheckedDriverError::Phase("setup".into())
        );

        // A producer the entry does not declare.
        let mut f = fixture();
        f.content.entry = DriverEntry::Hosted {
            key: "run".into(),
            produce: None,
        };
        assert_eq!(build(&f).unwrap_err(), CheckedDriverError::Producer);
    }
}

#[test]
fn execution_inputs_cannot_be_projected_offline_or_reused_by_the_producer() {
    for kind in ["Process", "Stderr"] {
        let mut driver = primary();
        let mut resource = param("signal", OTHER);
        resource.ty = ClosedType(format!("core@1/core/{kind}").into_bytes());
        driver.params.insert(0, resource.clone());
        let offline = header(2, vec![resource.clone()], UNIT, EXIT);
        let refused = LaunchError::ExecutionInput {
            name: "signal".into(),
        };
        assert_eq!(
            grant_binding_plan(&driver, Some(&producer()), &[("setup", &offline)]),
            Err(refused.clone())
        );
        resource.name = "client".into();
        let client = header(9, vec![resource], CONFIG, EXIT);
        assert_eq!(
            grant_binding_plan(&driver, Some(&client), &[]),
            Err(refused)
        );
    }
}
