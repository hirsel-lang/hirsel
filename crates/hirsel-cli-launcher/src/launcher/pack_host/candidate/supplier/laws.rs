use super::*;
use hirsel_core_driver::native::recipe_build::dev_config::{
    ClosedPlan, GroupFact, MintFact, ProviderNeed, StartupPlan,
};
use hirsel_core_ids::{
    host_op::DIR_READ_ONLY,
    launch::{GrantKind, Metadata, read_only_dir_slot},
};
use hirsel_core_net::{LaunchBinding, LaunchParameter, MaskedGrant};
use hirsel_rt_kernel::{entry::Grant, process::Config};
use std::ptr;

pub(super) fn starter() -> (Policy, Startup, LaunchPlan) {
    let group = |mode: &str, slots| GroupFact {
        mode: mode.into(),
        identities: vec![],
        routes: vec![],
        entries: vec![],
        limits: vec![],
        slots,
    };
    let plan = StartupPlan::Fixed(Box::new(ClosedPlan {
        n_place: 4096,
        max_sessions: 8,
        publisher_bytes: None,
        needs: [
            (1, "Dir", "http_fallback", "read"),
            (3, "Clock", "bind_verifier", "wall_ms"),
            (8, "Stderr", "http_errors", "write"),
        ]
        .map(|(slot, kind, purpose, op)| ProviderNeed {
            slot,
            kind: kind.into(),
            purpose: purpose.into(),
            operations: vec![op.into()],
        })
        .into(),
        wire: Some(GroupFact {
            identities: vec![vec![12]],
            limits: vec![("bind_bytes".into(), 64), ("bind_steps".into(), 32)],
            ..group("DeadlineOnly", vec![])
        }),
        http: Some(group("HTTP", vec![1, 8])),
        bind: Some(MintFact {
            identity: vec![17],
            mint_bytes: 4096,
            mint_steps: 128,
            slots: vec![3],
        }),
        triggers: None,
        attempt: None,
        claim: None,
        members: None,
        hub: None,
        call: None,
    }));
    let module = hirsel_core_ir::text::parse(r#"core v1
type t0 = own "ServeInputs" send { web: cap, clock: cap, errors: cap }
type t1 = own "Option[ServeInputs]" send | None { } | Some { 0: t0 }
type t2 = own "DevSupply[ServeInputs]" send { handle: u64, arm: u64, bytes_max: u64, steps: u64, inputs: t1 }
"#).unwrap();
    let binding = hirsel_mod::DevBinding {
        config: ContentHash([1; 32]),
        constructor: ContentHash([2; 32]),
        table: ContentHash([3; 32]),
        supply: ContentHash([4; 32]),
        output: ContentHash([5; 32]),
    };
    let startup = Startup {
        binding,
        supply: Supply::checked(&module, hirsel_core_ir::TypeId(2), &plan).unwrap(),
        plan,
    };
    let policy = Policy {
        profile: Profile::Bind {
            generation: 7,
            binding,
        },
        ..unit_policy()
    };
    let masked = |kind| LaunchBinding::Masked {
        kind,
        granted: true,
    };
    let mut launch = super::super::laws::plan();
    launch.parameters = [
        LaunchBinding::Dir(Some(".".into())),
        LaunchBinding::Dir(Some(read_only_dir_slot("web").unwrap())),
        masked(MaskedGrant::Net),
        masked(MaskedGrant::Clock),
        masked(MaskedGrant::Random),
        masked(MaskedGrant::Tasks),
        LaunchBinding::Args,
        masked(MaskedGrant::Process),
        masked(MaskedGrant::Stderr),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, binding)| LaunchParameter {
        index: u64::from(i == 1),
        name: format!("parameter{i}"),
        binding,
    })
    .collect();
    (policy, startup, launch)
}

fn check_binding(policy: &Policy, startup: &mut Startup, launch: &LaunchPlan) {
    let binding = startup.binding;
    for hash in 0..5 {
        startup.binding = binding;
        let b = &mut startup.binding;
        [
            &mut b.config,
            &mut b.constructor,
            &mut b.table,
            &mut b.supply,
            &mut b.output,
        ][hash]
            .0[0] ^= 1;
        assert!(policy.check(startup, launch, 4096).is_none());
    }
    startup.binding = binding;
}

#[test]
fn bind_open_requires_the_frozen_identity_and_ordered_read_only_grants() {
    let (policy, mut startup, mut launch) = starter();
    let accepts = |plan: &LaunchPlan| policy.check(&startup, plan, 4096).is_some();
    assert!(accepts(&launch));
    assert!(unit_policy().check(&startup, &launch, 4096).is_none());
    for slot in [1, 3, 8] {
        let mut wrong = launch.clone();
        wrong.parameters[slot].index += 1;
        assert!(!accepts(&wrong));
        let mut missing = launch.clone();
        match &mut missing.parameters[slot].binding {
            LaunchBinding::Dir(path) => *path = None,
            LaunchBinding::Masked { granted, .. } => *granted = false,
            _ => unreachable!(),
        }
        assert!(!accepts(&missing));
    }
    let mut shifted = launch.clone();
    shifted.parameters[0].binding = LaunchBinding::Args;
    assert!(!accepts(&shifted));
    shifted.parameters[1].index = 0;
    assert!(!accepts(&shifted));
    let mut writable = launch.clone();
    writable.parameters[1].binding = LaunchBinding::Dir(Some("web".into()));
    assert!(!accepts(&writable));
    launch.parameters.swap(3, 8);
    assert!(!accepts(&launch));
    launch.parameters.swap(3, 8);
    check_binding(&policy, &mut startup, &launch);
    let StartupPlan::Fixed(plan) = &mut startup.plan else {
        unreachable!()
    };
    plan.needs[0].operations.push("write".into());
    assert!(policy.check(&startup, &launch, 4096).is_none());
    RANDOM_DRAWS.with_borrow(|draws| assert!(draws.is_empty()));
}

unsafe extern "C" fn observe(
    _: *mut Context,
    out: *mut c_void,
    _: *mut u8,
    _: u64,
    input: *mut u8,
) -> u8 {
    // SAFETY: this test supplies an eight-word output and a checked supply.
    unsafe {
        out.cast::<[u64; 8]>()
            .write(input.cast::<[u64; 8]>().read())
    };
    0
}

fn issuer(policy: &Policy, startup: &Startup, plan: &LaunchPlan) -> Issuer {
    let (arm, provider) = policy.check(startup, plan, 4096).unwrap();
    Issuer {
        relay: Arc::default(),
        handle: AtomicU64::new(0),
        entry: Some(observe),
        supply: Some(Prepared {
            supply: startup.supply.clone(),
            arm,
            n_place: 4096,
            input: Arc::new(OnceLock::from(provider.acquire().unwrap())),
        }),
    }
}

fn config(launch: &Metadata) -> Config {
    unsafe extern "C" fn silent(_: *mut u8, _: *const u8, _: usize) {}
    Config {
        root_limit: 1 << 20,
        args: ptr::null(),
        args_len: 0,
        grants: ptr::null(),
        grants_len: 0,
        provider: ptr::null(),
        state: ptr::null_mut(),
        diagnostic: silent,
        describe: None,
        scheduler: Default::default(),
        stop_fd: 2,
        capabilities: ptr::null(),
        capabilities_len: 0,
        close_grants: None,
        launch,
        describe_output: None,
    }
}

fn check_take(issuer: &Issuer, run: &Config, expected: Option<[u64; 8]>) {
    let mut ctx = hirsel_rt_kernel::context::new(1 << 20);
    hirsel_rt_kernel::causes::task_start(&mut ctx).unwrap();
    ctx.run = run;
    let mut out = [0u64; 8];
    // SAFETY: the tables and output live through take. The observer never reads the table.
    let status = unsafe { issuer.take(&mut ctx, (&raw mut out).cast(), ptr::null_mut(), 9) };
    if let Some(expected) = expected {
        assert_eq!(status, 0);
        assert_eq!(out, expected);
    } else {
        assert_eq!(status, 1);
        assert_eq!(out, [0; 8]);
        let message = ctx.causes.iter().next().unwrap().message().unwrap();
        // SAFETY: the live cause owns its message through this comparison.
        let bytes = unsafe { std::slice::from_raw_parts(message.data, message.len as usize) };
        assert_eq!(bytes, b"NoEntry");
    }
}

#[test]
fn take_only_delivers_the_resident_generations_grants_once() {
    let (policy, startup, plan) = starter();
    let issue = || issuer(&policy, &startup, &plan);
    let grant = |kind: GrantKind, handle| Grant {
        kind: kind as u8,
        provider: ptr::null(),
        handle,
        terminal: false,
    };
    let caps = [
        grant(GrantKind::Net, 11),
        grant(GrantKind::Dir, 12),
        grant(GrantKind::Stderr, 13),
        grant(GrantKind::Dir, DIR_READ_ONLY | 14),
        grant(GrantKind::Clock, 15),
    ];
    let web = DIR_READ_ONLY | 4;
    let grants = [2, web, 1, 5, 0, 0, 0, 0, 3];
    let launch = Metadata::source("test", 4096, false).with_serving_generation(7);
    let mut config = config(&launch);
    config.grants = grants.as_ptr();
    config.grants_len = grants.len();
    config.capabilities = caps.as_ptr();
    config.capabilities_len = caps.len();
    let steps = hirsel_core_ids::ComptimeEnvelope::default().steps;
    let expected = startup
        .supply
        .initialize(9, 0, 4096, steps, &[web, 5, 3])
        .unwrap();
    let valid = issue();
    check_take(&valid, &config, Some(expected));
    check_take(&valid, &config, None);
    let stale = Metadata::source("test", 4096, false).with_serving_generation(6);
    config.launch = &stale;
    check_take(&issue(), &config, None);
    config.launch = &launch;
    let mut wrong = grants;
    wrong.swap(3, 8);
    config.grants = wrong.as_ptr();
    check_take(&issue(), &config, None);
    config.grants = grants.as_ptr();
    config.grants_len = 8;
    check_take(&issue(), &config, None);
    config.grants_len = grants.len();
    let mut writable = caps;
    writable[3].handle = 14;
    let mut changed = grants;
    changed[1] = 4;
    config.grants = changed.as_ptr();
    config.capabilities = writable.as_ptr();
    check_take(&issue(), &config, None);
}

pub(super) fn unit_wire() -> Startup {
    use hirsel_core_driver::native::recipe_build::dev_config::EntryFact;
    let (_, starter, _) = starter();
    let StartupPlan::Fixed(mut yes) = starter.plan else {
        unreachable!()
    };
    yes.needs.clear();
    yes.http = None;
    yes.bind.as_mut().unwrap().slots.clear();
    let mut no = yes.clone();
    no.triggers = Some(GroupFact {
        mode: "Triggers".into(),
        entries: vec![EntryFact {
            path: vec![31],
            schema: vec![32],
            granted: true,
            host: None,
        }],
        identities: vec![],
        routes: vec![],
        limits: vec![],
        slots: vec![],
    });
    no.attempt = Some(MintFact {
        identity: vec![33],
        mint_bytes: 4096,
        mint_steps: 128,
        slots: vec![],
    });
    yes.validate().unwrap();
    no.validate().unwrap();
    let plan = StartupPlan::HasArg {
        flag: "inspect".into(),
        yes,
        no,
    };
    let module = hirsel_core_ir::text::parse(
        r#"core v1
type t0 = own "()" send { }
type t1 = own "Option[()]" send | None { } | Some { 0: t0 }
type t2 = own "DevSupply[()]" send { handle: u64, arm: u64, bytes_max: u64, steps: u64, inputs: t1 }
"#,
    )
    .unwrap();
    Startup {
        binding: starter.binding,
        supply: Supply::checked(&module, hirsel_core_ir::TypeId(2), &plan).unwrap(),
        plan,
    }
}

fn wire_launch(args: Vec<String>) -> crate::launcher::session::Launch {
    use crate::launcher::session::{Launch, Mode, tests::serve_fixture};
    Launch {
        group: crate::launcher::laws::group(),
        assembly: vec![],
        args,
        mode: Mode::Serving(7, serve_fixture(1, None)),
        recording: None,
        generation: [42; 32],
        place: None,
        seat: None,
        memory: None,
        net_allowances: None,
        core_allowances: None,
    }
}

#[test]
fn wire_delivers_only_the_selected_unit_arm_once_in_its_serving_generation() {
    let startup = unit_wire();
    let plan = super::super::laws::plan();
    let live = Metadata::source("test", 4096, false).with_serving_generation(7);
    let stale = Metadata::source("test", 4096, false).with_serving_generation(6);
    for (arm, args) in [(0, vec!["inspect".into()]), (1, vec![])] {
        let launch = wire_launch(args);
        let mut policy = policy(&launch, &startup, &plan, 4096).unwrap().unwrap();
        assert_eq!(policy.generation, launch.generation);
        let current = issuer(&policy, &startup, &plan);
        let steps = hirsel_core_ids::ComptimeEnvelope::default().steps;
        let expected = startup.supply.initialize(9, arm, 4096, steps, &[]).unwrap();
        check_take(&current, &config(&live), Some(expected));
        check_take(&current, &config(&live), None);
        check_take(&issuer(&policy, &startup, &plan), &config(&stale), None);
        policy.arguments = if arm == 0 {
            vec![]
        } else {
            vec!["inspect".into()]
        };
        assert!(policy.check(&startup, &plan, 4096).is_none());
    }
    RANDOM_DRAWS.with_borrow(|draws| assert!(draws.is_empty()));
}

fn wire_opening(
    launch: &crate::launcher::session::Launch,
    plan: &LaunchPlan,
    policy: Policy,
    startup: Startup,
) -> Option<Box<Open>> {
    opening(
        launch.child(),
        ContentHash([7; 32]),
        plan.clone(),
        4096,
        policy,
        startup,
        9,
    )
}

#[test]
fn wire_opening_rejects_arm_substitution_with_the_same_provider_requirements() {
    let startup = || {
        let mut startup = unit_wire();
        let StartupPlan::HasArg { yes, no, .. } = &mut startup.plan else {
            panic!("expected two Wire arms")
        };
        yes.clone_from(no);
        yes.wire.as_mut().unwrap().limits[0].1 += 1;
        yes.validate().unwrap();
        startup
    };
    let plan = super::super::laws::plan();
    let launch = wire_launch(vec![]);
    let open = |policy| wire_opening(&launch, &plan, policy, startup());
    let admitted = |launch| policy(launch, &startup(), &plan, 4096).unwrap().unwrap();
    let mut normal = admitted(&launch);
    let mut inspect = admitted(&wire_launch(vec!["inspect".into()]));
    assert!(open(normal.clone()).is_some());
    assert!(open(inspect.clone()).is_some());
    std::mem::swap(&mut normal.arguments, &mut inspect.arguments);
    assert!(open(normal).is_none());
    assert!(open(inspect).is_none());
}

#[test]
fn wire_opening_binds_attempt_permission_even_when_the_arm_is_unchanged() {
    let plan = super::super::laws::plan();
    for (args, paired) in [(vec!["inspect".into()], false), (vec![], true)] {
        let launch = wire_launch(args);
        let open = |policy| wire_opening(&launch, &plan, policy, unit_wire());
        let mut admitted = policy(&launch, &unit_wire(), &plan, 4096).unwrap().unwrap();
        assert!(open(admitted.clone()).is_some());
        let Profile::Wire { attempts, .. } = &mut admitted.profile else {
            panic!("expected a Wire policy")
        };
        assert_eq!(*attempts, paired);
        *attempts = !paired;
        assert!(open(admitted).is_none());
    }
}

#[test]
fn wire_refuses_changed_binding_mixed_arms_wrong_supply_and_fixed_edits() {
    let mut startup = unit_wire();
    let plan = super::super::laws::plan();
    let launch = wire_launch(vec![]);
    let active = policy(&launch, &startup, &plan, 4096).unwrap().unwrap();
    let denied = |candidate: &Startup| active.check(candidate, &plan, 4096).is_none();
    assert!(unit_policy().check(&startup, &plan, 4096).is_none());
    check_binding(&active, &mut startup, &plan);
    let unit = std::mem::replace(&mut startup.supply, starter().1.supply);
    assert!(denied(&startup));
    startup.supply = unit;
    let StartupPlan::HasArg { yes, no, .. } = startup.plan.clone() else {
        unreachable!()
    };
    for arm in [yes, no] {
        startup.plan = StartupPlan::Fixed(arm);
        assert!(denied(&startup));
        assert!(policy(&launch, &startup, &plan, 4096).unwrap().is_none());
    }
    for selected in [true, false] {
        let mut mixed = unit_wire();
        let StartupPlan::HasArg { yes, no, .. } = &mut mixed.plan else {
            unreachable!()
        };
        if selected {
            no.attempt = None;
        } else {
            yes.claim = no.attempt.clone();
        }
        assert!(denied(&mixed));
    }
}
