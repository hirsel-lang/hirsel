use super::*;
use std::sync::{
    Barrier,
    atomic::{AtomicU64, Ordering::Relaxed},
};

struct Charge<'a>(&'a AtomicU64, u64);
impl<'a> Charge<'a> {
    fn admit(payer: &'a AtomicU64, bytes: u64) -> Self {
        payer.fetch_add(bytes, Relaxed);
        Self(payer, bytes)
    }
}
impl Drop for Charge<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(self.1, Relaxed);
    }
}

fn value(n: u32) -> [u8; 32] {
    let mut shared = [0x5a; 32];
    shared[..4].copy_from_slice(&n.to_le_bytes());
    shared
}

#[test]
fn last_in_flight_share_keeps_registry_protection() {
    let first_payer = AtomicU64::new(0);
    let second_payer = AtomicU64::new(0);
    let registry = Arc::new(AgreementRegistry::default());
    let a = registry.new_share().unwrap();
    let b = registry.new_share().unwrap();
    let shared = [0x78; 32];
    let first_schedule = Charge::admit(&first_payer, 512);
    assert_eq!(
        a.resolve(Some(Side::Client), &shared, Charge::admit(&first_payer, 48)),
        RegistryVerdict::Accepted
    );
    drop(first_schedule);
    assert_eq!(first_payer.load(Relaxed), 48);
    let refused_schedule = Charge::admit(&second_payer, 512);
    assert_eq!(
        b.resolve(
            Some(Side::Client),
            &shared,
            Charge::admit(&second_payer, 48)
        ),
        RegistryVerdict::Issued
    );
    drop(refused_schedule);
    assert_eq!(first_payer.load(Relaxed), 0);
    assert_eq!(second_payer.load(Relaxed), 0);

    let a = registry.new_share().unwrap();
    let b = registry.new_share().unwrap();
    let ready = Barrier::new(2);
    let (a, b) = std::thread::scope(|scope| {
        let left = scope.spawn(|| {
            let charge = Charge::admit(&first_payer, 48);
            ready.wait();
            a.resolve(Some(Side::Client), &shared, charge)
        });
        let right = scope.spawn(|| {
            let charge = Charge::admit(&second_payer, 48);
            ready.wait();
            b.resolve(Some(Side::Client), &shared, charge)
        });
        (left.join().unwrap(), right.join().unwrap())
    });
    assert_ne!(a, b);
    assert_eq!(first_payer.load(Relaxed), 0);
    assert_eq!(second_payer.load(Relaxed), 0);
}

/// The agreement contract's table, for every ordered pair of uses of one
/// value, by single-use shares and by a borrowed reusable key: an ordinary
/// agreement excludes only schedules, and a schedule excludes ordinary
/// agreements and schedules on its own side.
#[test]
fn equal_values_follow_the_use_table_in_both_orders() {
    use RegistryVerdict::{Accepted, Issued};
    let uses = [None, Some(Side::Client), Some(Side::Server)];
    let table = [
        [Accepted, Issued, Issued],
        [Issued, Issued, Accepted],
        [Issued, Accepted, Issued],
    ];
    for (first, row) in uses.into_iter().zip(table) {
        for (second, expected) in uses.into_iter().zip(row) {
            for borrowed in [false, true] {
                let payer = AtomicU64::new(0);
                let registry = Arc::new(AgreementRegistry::default());
                let key = registry.new_key().unwrap();
                let (a, b) = (registry.new_share().unwrap(), registry.new_share().unwrap());
                let shared = [0x31; 32];
                assert_eq!(
                    a.admit(first, &shared, &mut Some(Charge::admit(&payer, 48))),
                    Accepted
                );
                let verdict = if borrowed && second.is_none() {
                    let (verdict, released) =
                        key.agree(&shared, &mut Some(Charge::admit(&payer, 48)));
                    assert!(released.is_empty(), "an earlier share is outstanding");
                    verdict
                } else {
                    b.admit(second, &shared, &mut Some(Charge::admit(&payer, 48)))
                };
                assert_eq!(verdict, expected, "{first:?} then {second:?}");
                let held = if expected == Accepted { 96 } else { 48 };
                assert_eq!(payer.load(Relaxed), held, "no charge coalesces on equality");
                drop((a, b, key));
                assert_eq!(payer.load(Relaxed), 0);
            }
        }
    }
}

/// A borrowed completion releases its own record when no single-use ticket
/// issued before it is outstanding, while the key stays open; a share issued
/// before the decision, older or younger than the key, holds it.
#[test]
fn borrowed_completion_retires_without_a_drop() {
    let payer = AtomicU64::new(0);
    let registry = Arc::new(AgreementRegistry::default());
    let older = registry.new_share().unwrap();
    let key = registry.new_key().unwrap();
    let younger = registry.new_share().unwrap();
    let (verdict, released) = key.agree(&value(1), &mut Some(Charge::admit(&payer, 48)));
    assert_eq!((verdict, released.len()), (RegistryVerdict::Accepted, 0));
    drop(older);
    assert_eq!(payer.load(Relaxed), 48);
    drop(younger);
    assert_eq!(payer.load(Relaxed), 0);

    let later = registry.new_share().unwrap();
    for n in 2..1002 {
        let (verdict, released) = key.agree(&value(n), &mut Some(Charge::admit(&payer, 48)));
        assert_eq!(verdict, RegistryVerdict::Accepted);
        assert_eq!(
            released.len(),
            0,
            "a share issued before decision {n} is open"
        );
        drop(released);
    }
    drop(later);
    assert_eq!(payer.load(Relaxed), 0);
    for n in 2..1002 {
        let (verdict, released) = key.agree(&value(n), &mut Some(Charge::admit(&payer, 48)));
        assert_eq!((verdict, released.len()), (RegistryVerdict::Accepted, 1));
        drop(released);
        assert_eq!(payer.load(Relaxed), 0);
    }
    drop(key);
}

/// An older reusable key retains another payer's schedule records, which it
/// could still contradict with an ordinary agreement, but never an ordinary
/// record. 1,000 distinct schedules under it hold 48,000 bytes until it ends.
#[test]
fn an_older_key_holds_schedules_and_not_ordinary_records() {
    let (schedules, ordinary) = (AtomicU64::new(0), AtomicU64::new(0));
    let registry = Arc::new(AgreementRegistry::default());
    let key = registry.new_key().unwrap();
    for n in 0..1000 {
        let share = registry.new_share().unwrap();
        let side = Some([Side::Client, Side::Server][n as usize % 2]);
        let charge = Charge::admit(&schedules, 48);
        assert_eq!(
            share.resolve(side, &value(n), charge),
            RegistryVerdict::Accepted
        );
        let share = registry.new_share().unwrap();
        let charge = Charge::admit(&ordinary, 48);
        assert_eq!(
            share.resolve(None, &value(n + 1000), charge),
            RegistryVerdict::Accepted
        );
    }
    assert_eq!(ordinary.load(Relaxed), 0);
    assert_eq!(schedules.load(Relaxed), 48_000);
    let (verdict, released) = key.agree(&value(7), &mut Some(Charge::admit(&ordinary, 48)));
    assert_eq!(verdict, RegistryVerdict::Issued);
    drop(released);
    let released = key.retire();
    assert_eq!(released.len(), 1000);
    drop(released);
    assert_eq!(schedules.load(Relaxed), 0);
}

/// A stalled old share leaves each later lookup and ticket drop a bounded
/// amount of work; its own drop releases every record in admission order
/// across both uses.
#[test]
fn a_stalled_share_bounds_lookup_and_release_work() {
    let registry = Arc::new(AgreementRegistry::default());
    let stalled = registry.new_share().unwrap();
    const N: u32 = 4096;
    for n in 0..N {
        let share = registry.new_share().unwrap();
        let side = [None, Some(Side::Client), Some(Side::Server)][n as usize % 3];
        let before = registry.state.lock().unwrap().visits;
        assert_eq!(
            share.admit(side, &value(n), &mut Some(n)),
            RegistryVerdict::Accepted
        );
        assert_eq!(share.retire(), Vec::<u32>::new());
        let work = registry.state.lock().unwrap().visits - before;
        assert!(work <= 4, "decision {n} and its drop did {work} visits");
    }
    assert_eq!(stalled.retire(), (0..N).collect::<Vec<_>>());
    let state = registry.state.lock().unwrap();
    assert!(state.index.is_empty() && state.ordinary.is_empty() && state.schedules.is_empty());
}
