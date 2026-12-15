//! Provider designation lifetime at one host boundary (DRV-6 HandleV1): owner,
//! generation, exact admitted grant, attenuation, teardown, wake and concurrent
//! owners. Fixtures are the `lanterns` provider of the sibling host laws; the
//! `lamp` slot is `begin`'s third parameter.

use super::host_laws::{LAMP, RELEASE, admit_live, host, image, inventory, provider, slot};
use hirsel_core_layout::driver_abi::HandleError;
use hirsel_rt_host::driver_host::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;

const GLOW: u64 = 0b01;
const DIM: u64 = 0b10;

fn lamp_grant(admitted: &Admitted) -> ProviderGrant {
    admitted.provider_grant(&slot(1, 2, "lamp", LAMP)).unwrap()
}

fn stale(error: HandleError) -> Result<(), CustodyError> {
    Err(CustodyError::Handle(error))
}

#[test]
fn a_word_is_refused_outside_the_execution_generation_it_was_issued_to() {
    let admitted = admit_live(inventory(21), 0x10_000);
    let lamp = lamp_grant(&admitted);
    let input = lamp.input().clone();
    let table = ProviderTable::default();
    let a = table.activate(1, &admitted).unwrap();
    let b = table.activate(2, &admitted).unwrap();
    // Same grant, same input type, same operations in both executions.
    let wa = table.supply(a.id(), &lamp, GLOW | DIM).unwrap();
    let wb = table.supply(b.id(), &lamp, GLOW | DIM).unwrap();
    assert_ne!(wa, wb, "live words at one boundary never collide");
    let use_as = |caller: &Live<'_>, word| table.use_word(caller.id(), word, &input, GLOW, |_| ());
    assert_eq!(use_as(&a, wa), Ok(()));
    assert_eq!(use_as(&b, wb), Ok(()));
    assert_eq!(use_as(&b, wa), Err(CustodyError::Owner));
    assert_eq!(use_as(&a, wb), Err(CustodyError::Owner));
    // A zero word and a never-issued index designate nothing.
    for forged in [0, (1 << 32) | 99] {
        assert_eq!(use_as(&a, forged), stale(HandleError::Unknown));
    }
    assert_eq!(
        table.attenuate(b.id(), wa, &input, GLOW),
        Err(CustodyError::Owner)
    );
    assert_eq!(
        table.activate(1, &admitted).err(),
        Some(CustodyError::Live),
        "a live generation is preserved, never bumped"
    );
}

#[test]
fn a_designation_carries_the_exact_admitted_grant_and_nominal_input() {
    let admitted = admit_live(inventory(21), 0x10_000);
    // A Core slot and a slot outside the admission are no provider grant.
    assert_eq!(
        admitted.provider_grant(&slot(1, 0, "dir", 40)).err(),
        Some(CustodyError::Grant)
    );
    assert_eq!(
        admitted.provider_grant(&slot(9, 2, "lamp", LAMP)).err(),
        Some(CustodyError::Grant)
    );
    let lamp = lamp_grant(&admitted);
    assert_eq!(lamp.input(), admitted.provider_input("lamp").unwrap());
    assert_eq!(lamp.slot().ordinal, 2);

    // The same slot of another release's admission is a counterfeit here.
    let other_release = [8; 32];
    let inv = inventory(21);
    let other = admit(
        inv.clone(),
        other_release,
        other_release,
        provider(),
        &host(),
        &image(&inv, &["begin", "light"], 0x10_000, true),
    )
    .unwrap();
    assert_ne!(other_release, RELEASE);
    let table = ProviderTable::default();
    let live = table.activate(1, &admitted).unwrap();
    assert_eq!(
        table.supply(live.id(), &lamp_grant(&other), GLOW),
        Err(CustodyError::Grant)
    );
    assert_eq!(
        table.supply(live.id(), &lamp, 0),
        Err(CustodyError::Operation)
    );

    let word = table.supply(live.id(), &lamp, GLOW).unwrap();
    let seed = admitted.provider_input("seed").unwrap();
    let mut seen = None;
    assert_eq!(
        table.use_word(live.id(), word, seed, GLOW, |_| ()),
        Err(CustodyError::Type)
    );
    assert_eq!(
        table.use_word(live.id(), word, lamp.input(), DIM, |_| ()),
        Err(CustodyError::Operation)
    );
    table
        .use_word(live.id(), word, lamp.input(), GLOW, |d| {
            seen = Some(d.clone())
        })
        .unwrap();
    let seen = seen.unwrap();
    assert_eq!((seen.grant(), seen.owner()), (&lamp, live.id()));
}

#[test]
fn attenuation_only_narrows_and_retires_with_its_generation() {
    let admitted = admit_live(inventory(21), 0x10_000);
    let lamp = lamp_grant(&admitted);
    let input = lamp.input().clone();
    let table = ProviderTable::default();
    let live = table.activate(1, &admitted).unwrap();
    let id = live.id();
    let parent = table.supply(id, &lamp, GLOW | DIM).unwrap();
    let narrow = table.attenuate(id, parent, &input, GLOW).unwrap();
    let owner_and_grant = |word| {
        table
            .use_word(id, word, &input, GLOW, |d| (d.owner(), d.grant().clone()))
            .unwrap()
    };
    assert_eq!(owner_and_grant(narrow), owner_and_grant(parent));
    assert_eq!(
        table.use_word(id, narrow, &input, DIM, |_| ()),
        Err(CustodyError::Operation)
    );
    assert_eq!(
        table.attenuate(id, narrow, &input, GLOW | DIM),
        Err(CustodyError::Operation),
        "attenuation never widens"
    );
    assert_eq!(
        table.attenuate(id, parent, &input, 0),
        Err(CustodyError::Operation)
    );

    drop(live);
    let next = table.activate(1, &admitted).unwrap();
    for word in [parent, narrow] {
        assert_eq!(
            table.use_word(next.id(), word, &input, GLOW, |_| ()),
            stale(HandleError::Stale)
        );
    }
}

#[test]
fn teardown_on_every_launch_exit_retires_words_a_wake_cannot_revive() {
    let admitted = admit_live(inventory(21), 0x10_000);
    let lamp = lamp_grant(&admitted);
    let input = lamp.input().clone();
    let table = ProviderTable::default();

    // The root panics mid-call; unwinding still tears down.
    let leaked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let live = table.activate(1, &admitted).unwrap();
        let word = table.supply(live.id(), &lamp, GLOW).unwrap();
        let first = live.id();
        let cell = LaunchCell::default();
        run_launch(&cell, Pins::new(|| {}), |_| -> Result<(), ()> {
            std::panic::panic_any((first, word))
        });
    }))
    .unwrap_err();
    let (first, word) = *leaked.downcast::<(ExecutionId, u64)>().unwrap();
    assert_eq!(first.generation(), 1);
    assert_eq!(
        table.use_word(first, word, &input, GLOW, |_| ()),
        Err(CustodyError::Retired)
    );

    // The wake is the next generation; the same issue yields a fresh word.
    let woken = table.activate(1, &admitted).unwrap();
    assert_eq!((woken.id().execution(), woken.id().generation()), (1, 2));
    let fresh = table.supply(woken.id(), &lamp, GLOW).unwrap();
    assert_ne!(fresh, word);
    assert_eq!(
        table.use_word(woken.id(), word, &input, GLOW, |_| ()),
        stale(HandleError::Stale)
    );
    assert_eq!(
        table.use_word(woken.id(), fresh, &input, GLOW, |_| ()),
        Ok(())
    );
    assert_eq!(
        table.use_word(first, fresh, &input, GLOW, |_| ()),
        Err(CustodyError::Retired)
    );
}

#[test]
fn retiring_one_owner_waits_for_its_use_and_leaves_the_other_live() {
    let admitted = admit_live(inventory(21), 0x10_000);
    let lamp = lamp_grant(&admitted);
    let input = lamp.input().clone();
    let table = ProviderTable::default();
    let a = table.activate(1, &admitted).unwrap();
    let b = table.activate(2, &admitted).unwrap();
    let (ida, idb) = (a.id(), b.id());
    let wa = table.supply(ida, &lamp, GLOW).unwrap();
    let wb = table.supply(idb, &lamp, GLOW).unwrap();

    let torn = AtomicBool::new(false);
    let (started, inside) = channel();
    let (finish, release) = channel::<()>();
    let (shared, kind) = (&table, &input);
    std::thread::scope(|s| {
        let user = s.spawn(move || {
            shared.use_word(ida, wa, kind, GLOW, |_| {
                started.send(()).unwrap();
                release.recv().unwrap();
            })
        });
        inside.recv().unwrap();
        let teardown = s.spawn(|| {
            drop(a);
            torn.store(true, Ordering::SeqCst);
        });
        // Teardown has begun once A's own words are refused.
        while table.use_word(ida, wa, &input, GLOW, |_| ()).is_ok() {
            std::thread::yield_now();
        }
        // A's teardown waits for A's use in flight; B keeps working meanwhile.
        for _ in 0..64 {
            assert_eq!(table.use_word(idb, wb, &input, GLOW, |_| ()), Ok(()));
        }
        assert!(!torn.load(Ordering::SeqCst), "teardown waits for the use");
        finish.send(()).unwrap();
        assert_eq!(user.join().unwrap(), Ok(()));
        teardown.join().unwrap();
    });
    assert!(torn.load(Ordering::SeqCst));
    assert_eq!(
        table.use_word(ida, wa, &input, GLOW, |_| ()),
        Err(CustodyError::Retired)
    );
    assert_eq!(
        table.use_word(idb, wa, &input, GLOW, |_| ()),
        stale(HandleError::Stale)
    );
    assert_eq!(table.use_word(idb, wb, &input, GLOW, |_| ()), Ok(()));
    drop(b);
}
