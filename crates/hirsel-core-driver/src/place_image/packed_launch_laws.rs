use super::*;
use dev_config::Startup;

thread_local! {
    pub(super) static HASHES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static PLANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(super) fn check(
    store: &CodeStore,
    release: &VerifiedRelease,
    startup: &Startup,
    listed: ObjectRef,
    budget: u64,
) -> hirsel_core_net::LaunchPlan {
    let compiler = hirsel_compiler_id::IDENTITY;
    let pinned = startup.binding;
    // Independent reads have no shared prefix. Count the actual address
    // derivations for all four lookups on the same admitted release.
    HASHES.set(0);
    PLANS.set(0);
    let recipe = release.recipe();
    let (fresh, annex) = read_serve_entry(store, recipe, budget, &mut Vec::new()).unwrap();
    let launch = retained_launch_plan(recipe, &annex, compiler).unwrap();
    assert_eq!(
        retained_launch_plan(recipe, &annex, compiler).unwrap(),
        launch
    );
    let independent = Startup::from_packed(recipe, &fresh.root, budget, pinned, |address, id| {
        read_member(
            store,
            recipe,
            &fresh.source,
            address,
            id,
            budget,
            &mut Vec::new(),
        )
    })
    .unwrap();
    let before = HASHES.replace(0);
    let independent_plans = PLANS.replace(0);
    let proof = || PackedLaunchProof::read(store, listed, budget, compiler).unwrap();
    let installed = proof();
    let (serving, admitted) = installed.launch().unwrap();
    assert_eq!(serving.root, listed.hash);
    assert_eq!(admitted, launch);
    let supplied = installed.into_startup(&admitted, pinned).unwrap();
    let after = HASHES.get();
    eprintln!(
        "inline member address hashes {before} -> {after}, launch plans {independent_plans} -> {}",
        PLANS.get()
    );
    assert_eq!(independent_plans, 2);
    assert!(after < before && after <= recipe.inline_groups.len());
    assert_eq!(PLANS.get(), 1);
    assert_eq!(supplied.binding, independent.binding);
    assert_eq!(supplied.plan, independent.plan);
    assert_eq!(
        supplied.supply.input_kinds(),
        independent.supply.input_kinds()
    );
    assert_eq!(supplied.binding, pinned);
    assert_eq!(supplied.plan, startup.plan);
    let mut stale = admitted.clone();
    stale.root_limit ^= 1;
    let installed = proof();
    assert_eq!(installed.launch().unwrap().1, admitted);
    assert_eq!(
        installed.into_startup(&stale, pinned).err().as_deref(),
        Some("development launch plan changed"),
    );
    let mut wrong = pinned;
    wrong.constructor.0[0] ^= 1;
    assert!(proof().into_startup(&admitted, wrong).is_err());
    assert!(PackedLaunchProof::read(store, listed, 1, compiler).is_err());
    launch
}
