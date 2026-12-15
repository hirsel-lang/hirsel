//! Laws of the bounded inline decision path (`examples/decision`).

#[path = "../examples/decision/path.rs"]
mod path;

use hirsel_code::Refusal;
use hirsel_core_ids::ContentHash;
use path::*;
use std::sync::Arc;

hirsel_guard::install!();

/// Every arm, each on its own loader.
fn owners(limits: [u64; TENANTS]) -> (Owner<Native>, Owner<Direct>, Owner<Typed>, Owner<Queued>) {
    let typed = loader();
    let worker = typed.worker();
    (
        Owner::new(loader(), limits, Native),
        Owner::new(loader(), limits, Direct),
        Owner::new(typed, limits, Typed(worker)),
        Owner::new(loader(), limits, Queued::new()),
    )
}

/// Apply `$body` to each arm's owner in turn.
macro_rules! each {
    ($owners:expr, |$owner:ident| $body:expr) => {{
        let (a, b, c, d) = &mut $owners;
        [
            {
                let $owner = &mut *a;
                $body
            },
            {
                let $owner = &mut *b;
                $body
            },
            {
                let $owner = &mut *c;
                $body
            },
            {
                let $owner = &mut *d;
                $body
            },
        ]
    }};
}

fn activate<D: Dispatch>(owner: &mut Owner<D>, generation: Generation) -> u64 {
    let bytes = generation.module();
    owner.admit(&bytes);
    owner
        .replace(generation, &bytes)
        .expect("an admitted generation")
}

/// A naive model of the owner: one ticket list, units in a `Vec`, the ledger as plain
/// arrays.
#[derive(Default)]
struct Model {
    active: Option<(u64, Generation)>,
    versions: u64,
    balances: [u64; ACCOUNTS],
    total: u64,
    charged: [u64; TENANTS],
    limits: [u64; TENANTS],
    units: Vec<(usize, usize, Vec<u64>)>,
    neighbors: Vec<(usize, u64, u64)>,
    executed: u64,
    outcomes: Vec<Option<Outcome>>,
}

impl Model {
    fn ticket(&mut self, outcome: Option<Outcome>) -> usize {
        self.outcomes.push(outcome);
        self.outcomes.len() - 1
    }

    fn submit(&mut self, tenant: usize, events: &[u64]) -> usize {
        if tenant >= TENANTS {
            return self.ticket(Some(Outcome::Refused(Why::Tenant)));
        }
        if events.is_empty() || events.len() > 64 {
            return self.ticket(Some(Outcome::Refused(Why::Length)));
        }
        let id = self.ticket(None);
        self.units.push((id, tenant, events.to_vec()));
        id
    }

    fn neighbor(&mut self, work: u64) -> usize {
        let id = self.ticket(None);
        self.neighbors.push((id, work, self.executed));
        id
    }

    fn cancel(&mut self, id: usize) -> bool {
        let pending = self.outcomes[id].is_none();
        if pending {
            self.outcomes[id] = Some(Outcome::Cancelled);
        }
        pending
    }

    fn replace(&mut self, generation: Generation) {
        self.versions += 1;
        self.active = Some((self.versions, generation));
    }

    fn unit(&mut self, tenant: usize, events: &[u64]) -> Outcome {
        let Some((version, generation)) = self.active else {
            return Outcome::Refused(Why::NoCode);
        };
        let (mut balances, mut total, mut charged) = (self.balances, self.total, self.charged);
        charged[tenant] += events.len() as u64;
        let mut value = 0u64;
        for (at, event) in events.iter().enumerate() {
            let decision = generation.decide(*event);
            value = value.rotate_left(5) ^ decision;
            let x = decision >> 40;
            let account = (*event % 16) as usize;
            match (balances[account].checked_add(x), total.checked_add(x)) {
                (Some(b), Some(t)) => (balances[account], total) = (b, t),
                _ => return Outcome::Refused(Why::Overflow(at as u32)),
            }
        }
        (self.balances, self.total, self.charged) = (balances, total, charged);
        Outcome::Done { version, value }
    }

    fn turn(&mut self) -> Turn {
        let mut turn = Turn::default();
        let mut chosen = vec![];
        let mut pending = [0u64; TENANTS];
        while let Some((_, _, events)) = self.units.first() {
            if turn.events + events.len() > 64 {
                break;
            }
            let (id, tenant, events) = self.units.remove(0);
            turn.units += 1;
            if self.outcomes[id].is_some() {
                continue;
            }
            if self.charged[tenant] + pending[tenant] + events.len() as u64 > self.limits[tenant] {
                self.outcomes[id] = Some(Outcome::Refused(Why::Budget));
                continue;
            }
            pending[tenant] += events.len() as u64;
            turn.events += events.len();
            chosen.push((id, tenant, events));
        }
        for (id, tenant, events) in chosen {
            self.outcomes[id] = Some(self.unit(tenant, &events));
        }
        self.executed += turn.events as u64;
        if !self.neighbors.is_empty() {
            let (id, work, queued_at) = self.neighbors.remove(0);
            if self.outcomes[id].is_none() {
                let value = work.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17);
                let waited = self.executed - queued_at;
                self.outcomes[id] = Some(Outcome::Served { waited, value });
                turn.served = true;
            }
        }
        turn
    }

    fn close(&mut self) {
        let ids = self.units.drain(..).map(|unit| unit.0);
        for id in ids.chain(self.neighbors.drain(..).map(|neighbor| neighbor.0)) {
            self.outcomes[id].get_or_insert(Outcome::Refused(Why::Closed));
        }
    }

    fn ledger(&self) -> Ledger {
        Ledger {
            balances: self.balances,
            total: self.total,
            charged: self.charged,
        }
    }
}

/// Seeded operation sequences drive every arm and the model in lockstep: submission,
/// refusal, neighbors, cancellation, replacement (good and refused bytes), ledgers near
/// overflow, budgets, turns and close. Every outcome and ledger must match the model's.
#[test]
fn every_arm_matches_the_naive_model_over_seeded_operations() {
    for seed in 0..48u64 {
        let mut stream = Stream(seed);
        let limits = std::array::from_fn(|t| [40, 64, 65, 400][t] + stream.below(3) * (seed % 2));
        let mut model = Model {
            limits,
            ..Model::default()
        };
        let mut owners = owners(limits);
        let mut tickets: Vec<[Ticket; 4]> = vec![];
        let check = |model: &Model, tickets: &[[Ticket; 4]], at: &str| {
            for (id, arms) in tickets.iter().enumerate() {
                for ticket in arms {
                    assert_eq!(
                        ticket.outcome(),
                        model.outcomes[id],
                        "seed {seed} {at} ticket {id}"
                    );
                }
            }
        };
        for step in 0..160 {
            let at = format!("step {step}");
            match stream.below(16) {
                0..=5 => {
                    let tenant = stream.below(TENANTS as u64 + 1) as usize;
                    let length = match stream.below(8) {
                        0 => [0, 1, 63, 64, 65][stream.below(5) as usize],
                        _ => 1 + stream.below(24) as usize,
                    };
                    let events = stream.unit(length);
                    model.submit(tenant, &events);
                    tickets.push(each!(owners, |o| o.submit(tenant, events.clone())));
                }
                6 => {
                    let work = stream.next();
                    model.neighbor(work);
                    tickets.push(each!(owners, |o| o.neighbor(work)));
                }
                7 if !tickets.is_empty() => {
                    let id = stream.below(tickets.len() as u64) as usize;
                    let won = model.cancel(id);
                    assert!(
                        tickets[id].iter().all(|t| t.cancel() == won),
                        "seed {seed} {at}"
                    );
                }
                8 => {
                    // Admission persists, so a refused candidate is always a fresh one.
                    let admitted = stream.below(4) != 0;
                    let generation = match stream.below(3) {
                        0 if admitted => GEN_A,
                        1 if admitted => GEN_B,
                        _ => Generation {
                            op: [Op::Xor, Op::Add][stream.below(2) as usize],
                            salt: stream.next(),
                            mul: stream.next() | 1,
                        },
                    };
                    let bytes = generation.module();
                    if admitted {
                        model.replace(generation);
                    }
                    let results = each!(owners, |o| {
                        if admitted {
                            o.admit(&bytes);
                        }
                        o.replace(generation, &bytes).ok()
                    });
                    let version = model.active.filter(|_| admitted).map(|a| a.0);
                    assert!(results.iter().all(|r| *r == version), "seed {seed} {at}");
                }
                9 => {
                    let account = stream.below(ACCOUNTS as u64) as usize;
                    let headroom = stream.below(1 << 25);
                    model.balances[account] = u64::MAX - headroom;
                    let ledger = model.ledger();
                    each!(owners, |o| o.restore(ledger));
                }
                _ => {
                    let turn = model.turn();
                    let turns = each!(owners, |o| o.turn());
                    assert!(turns.iter().all(|t| *t == turn), "seed {seed} {at}");
                }
            }
            let ledgers = each!(owners, |o| *o.ledger());
            assert_eq!(ledgers, [model.ledger(); 4], "seed {seed} {at}");
            check(&model, &tickets, &at);
        }
        model.close();
        drop(owners);
        check(&model, &tickets, "close");
        assert!(model.outcomes.iter().all(Option::is_some));
    }
}

#[test]
fn loaded_generations_compute_their_oracle_and_replacement_takes_the_next_unit() {
    let mut owners = owners([u64::MAX; TENANTS]);
    let mut stream = Stream(7);
    let events = stream.unit(QUOTA);
    for (generation, version) in [(GEN_A, 1), (GEN_B, 2), (GEN_A, 3)] {
        assert_eq!(each!(owners, |o| activate(o, generation)), [version; 4]);
        let tickets = each!(owners, |o| o.submit(0, events.clone()));
        each!(owners, |o| o.turn());
        let value = fold(
            &events
                .iter()
                .map(|&e| generation.decide(e))
                .collect::<Vec<_>>(),
        );
        for ticket in tickets {
            assert_eq!(ticket.outcome(), Some(Outcome::Done { version, value }));
        }
    }
    let raw = owners.1.active().unwrap().code.clone();
    for _ in 0..1000 {
        let event = stream.next();
        // SAFETY: `raw` holds the generation's count through the call.
        let got = raw.with_entry(|entry| unsafe { (entry.0)(event) });
        assert_eq!(got, GEN_A.decide(event));
    }
}

/// Loaded decision code has no runtime row at all: a candidate importing even a pure row
/// is refused, as are candidates the trust policy has not admitted, malformed bytes and
/// entries of another signature or identity. A refusal leaves the serving generation,
/// its version and the ledger as they were.
#[test]
fn a_refused_replacement_changes_nothing() {
    let mut owners = owners([u64::MAX; TENANTS]);
    each!(owners, |o| activate(o, GEN_A));
    let mut stream = Stream(11);
    let events = stream.unit(8);
    each!(owners, |o| o.submit(1, events.clone()));
    each!(owners, |o| o.turn());
    let before = *owners.0.ledger();

    let with = |edit: &dyn Fn(&mut hirsel_mod::Image)| {
        let mut image = GEN_B.image();
        edit(&mut image);
        image.encode()
    };
    let alloc = hirsel_mod::row("hirsel_core_alloc").unwrap();
    let net = hirsel_mod::row("hirsel_core_net_permits_connect").unwrap();
    let good = GEN_B.module();
    let quarantined = Generation { salt: 3, ..GEN_B }.module();
    let cases: Vec<(&str, Vec<u8>, bool, Refusal)> = vec![
        (
            "pure import",
            with(&|i| i.imports = vec![alloc]),
            true,
            Refusal::Import(alloc),
        ),
        (
            "net import",
            with(&|i| i.imports = vec![net]),
            true,
            Refusal::Import(net),
        ),
        ("not admitted", good.clone(), false, Refusal::NotAdmitted),
        (
            "other signature",
            with(&|i| i.entries[0].signature = ContentHash([1; 32])),
            true,
            Refusal::NoEntry,
        ),
        (
            "other identity",
            with(&|i| i.entries[0].identity = ContentHash([2; 32])),
            true,
            Refusal::NoEntry,
        ),
        (
            "waits",
            with(&|i| i.entries[0].waits = true),
            true,
            Refusal::NoEntry,
        ),
        (
            "other abi",
            with(&|i| i.header.abi = ContentHash([3; 32])),
            true,
            Refusal::Mismatch("abi"),
        ),
        (
            "quarantined",
            quarantined.clone(),
            true,
            Refusal::Quarantined,
        ),
    ];
    for (what, bytes, admit, refusal) in cases {
        let results = each!(owners, |o| {
            if what == "quarantined" {
                o.loader().quarantine(hirsel_mod::digest(&bytes));
            }
            if admit {
                o.admit(&bytes);
            }
            let installed = o.loader().installed();
            let result = o.replace(GEN_B, &bytes);
            assert_eq!(o.loader().installed(), installed, "{what}");
            result
        });
        for result in results {
            assert_eq!(result, Err(Replace::Refused(refusal.clone())), "{what}");
        }
        let truncated = &good[..good.len() / 2];
        let results = each!(owners, |o| o.replace(GEN_B, truncated));
        assert!(
            results
                .iter()
                .all(|r| matches!(r, Err(Replace::Refused(Refusal::Malformed(_)))))
        );
        assert_eq!(
            each!(owners, |o| o.active().unwrap().version),
            [1; 4],
            "{what}"
        );
        assert_eq!(each!(owners, |o| *o.ledger()), [before; 4], "{what}");
    }
    let tickets = each!(owners, |o| o.submit(1, events.clone()));
    each!(owners, |o| o.turn());
    let value = fold(&events.iter().map(|&e| GEN_A.decide(e)).collect::<Vec<_>>());
    for ticket in tickets {
        assert_eq!(ticket.outcome(), Some(Outcome::Done { version: 1, value }));
    }
}

/// A unit whose effect overflows at `(T, T + 1)` of an account's headroom commits or is
/// refused whole: the refused unit changes no balance, total or charge, and a later unit
/// commits on the unchanged ledger.
#[test]
fn an_overflowing_unit_leaves_ledger_and_charges_intact() {
    let mut stream = Stream(3);
    let events = stream.unit(5);
    let last = events[4];
    let effect_last = effect(GEN_A.decide(last));
    let mut used_before = 0u64;
    for &e in &events[..4] {
        if account(e) == account(last) {
            used_before += effect(GEN_A.decide(e));
        }
    }
    assert!(effect_last > 0);
    let fit = u64::MAX - used_before - effect_last;
    for (start, overflows) in [(fit, false), (fit + 1, true)] {
        let mut owners = owners([u64::MAX; TENANTS]);
        each!(owners, |o| activate(o, GEN_A));
        let mut ledger = Ledger::default();
        ledger.balances[account(last)] = start;
        each!(owners, |o| o.restore(ledger));
        let tickets = each!(owners, |o| o.submit(2, events.clone()));
        each!(owners, |o| o.turn());
        for ticket in tickets {
            match ticket.outcome().unwrap() {
                Outcome::Refused(Why::Overflow(4)) => assert!(overflows),
                Outcome::Done { .. } => assert!(!overflows),
                other => panic!("{other:?}"),
            }
        }
        if overflows {
            assert_eq!(each!(owners, |o| *o.ledger()), [ledger; 4]);
            let other = ((account(last) + 1) % ACCOUNTS) as u64;
            let small: Arc<[u64]> = Arc::from([other]);
            each!(owners, |o| o.submit(2, Arc::clone(&small)));
            each!(owners, |o| o.turn());
            let mut after = ledger;
            after.charged[2] = 1;
            after.balances[other as usize] += effect(GEN_A.decide(other));
            after.total += effect(GEN_A.decide(other));
            assert_eq!(each!(owners, |o| *o.ledger()), [after; 4]);
        }
    }
}

/// A tenant's charge reaches its limit exactly and no further, units of one turn count
/// against it together, and one tenant's exhaustion never refuses another's unit.
#[test]
fn charges_stop_at_each_tenants_limit_and_stay_isolated() {
    let mut owners = owners([10, 10, 0, 0]);
    each!(owners, |o| activate(o, GEN_A));
    let unit = |n: u64| -> Arc<[u64]> { (0..n).collect() };
    let tickets = each!(owners, |o| [
        o.submit(0, unit(6)),
        o.submit(0, unit(5)),
        o.submit(1, unit(10)),
        o.submit(0, unit(4)),
        o.submit(2, unit(1)),
    ]);
    each!(owners, |o| o.turn());
    for arm in tickets {
        let got = arm
            .each_ref()
            .map(|t| matches!(t.outcome(), Some(Outcome::Done { .. })));
        assert_eq!(got, [true, false, true, true, false]);
        assert_eq!(arm[1].outcome(), Some(Outcome::Refused(Why::Budget)));
    }
    assert_eq!(each!(owners, |o| o.ledger().charged), [[10, 10, 0, 0]; 4]);
}

/// A unit holds 1 to `QUOTA` events. A turn runs units while their events fit in
/// `QUOTA`, so a neighbor at the head waits at most `QUOTA` decision events.
#[test]
fn a_turn_runs_at_most_quota_events_before_its_neighbor() {
    let mut owners = owners([u64::MAX; TENANTS]);
    each!(owners, |o| activate(o, GEN_B));
    let unit = |n: usize| -> Arc<[u64]> { (0..n as u64).collect() };
    for (length, refused) in [(0, true), (1, false), (QUOTA, false), (QUOTA + 1, true)] {
        let tickets = each!(owners, |o| o.submit(0, unit(length)));
        let length_refused = tickets.map(|t| t.outcome() == Some(Outcome::Refused(Why::Length)));
        assert_eq!(length_refused, [refused; 4], "{length}");
        each!(owners, |o| o.drain());
    }
    for (split, together) in [((32, 32), true), ((32, 33), false)] {
        let turns = each!(owners, |o| {
            o.submit(0, unit(split.0));
            o.submit(0, unit(split.1));
            let neighbor = o.neighbor(5);
            let turn = o.turn();
            let waited = match neighbor.outcome() {
                Some(Outcome::Served { waited, .. }) => waited,
                other => panic!("{other:?}"),
            };
            o.drain();
            (turn, waited)
        });
        let events = if together { 64 } else { 32 };
        for (turn, waited) in turns {
            assert_eq!(turn.events, events, "{split:?}");
            assert_eq!(waited, events as u64, "{split:?}");
            assert!(turn.served);
        }
    }
}

/// Owner threads run every arm while another thread cancels a random subset of the
/// queued units. Each request has exactly one outcome, a cancellation wins exactly when
/// its outcome is `Cancelled`, and the ledger is the oracle's fold of the done units.
#[test]
fn cancellation_races_end_each_request_exactly_once() {
    fn race<D: Dispatch + Send + 'static>(mut owner: Owner<D>, seed: u64) {
        activate(&mut owner, GEN_B);
        let mut stream = Stream(seed);
        let units: Vec<(usize, Arc<[u64]>)> = (0..400)
            .map(|_| {
                let length = 1 + stream.below(QUOTA as u64) as usize;
                (stream.below(TENANTS as u64) as usize, stream.unit(length))
            })
            .collect();
        let tickets: Vec<Ticket> = units
            .iter()
            .map(|(t, e)| owner.submit(*t, e.clone()))
            .collect();
        let canceller = {
            let tickets = tickets.clone();
            std::thread::spawn(move || {
                let mut stream = Stream(seed ^ 0x55);
                let mut won = vec![false; tickets.len()];
                for _ in 0..200 {
                    let at = stream.below(tickets.len() as u64) as usize;
                    won[at] |= tickets[at].cancel();
                    std::thread::yield_now();
                }
                won
            })
        };
        let owner = std::thread::spawn(move || {
            owner.drain();
            owner
        })
        .join()
        .unwrap();
        let won = canceller.join().unwrap();
        let mut expected = Ledger::default();
        for ((at, ticket), (tenant, events)) in tickets.iter().enumerate().zip(&units) {
            let outcome = ticket.outcome().expect("one outcome");
            assert_eq!(
                won[at],
                outcome == Outcome::Cancelled,
                "seed {seed} unit {at}"
            );
            assert!(!ticket.cancel());
            if let Outcome::Done { version, value } = outcome {
                let decisions: Vec<u64> = events.iter().map(|&e| GEN_B.decide(e)).collect();
                assert_eq!((version, value), (1, fold(&decisions)));
                for (&e, &d) in events.iter().zip(&decisions) {
                    expected.balances[(e % 16) as usize] += d >> 40;
                    expected.total += d >> 40;
                }
                expected.charged[*tenant] += events.len() as u64;
            } else {
                assert_eq!(outcome, Outcome::Cancelled, "seed {seed} unit {at}");
            }
        }
        assert_eq!(*owner.ledger(), expected, "seed {seed}");
    }
    for seed in 0..6 {
        let typed = loader();
        let worker = typed.worker();
        race(Owner::new(loader(), [u64::MAX; TENANTS], Native), seed);
        race(Owner::new(loader(), [u64::MAX; TENANTS], Direct), seed);
        race(Owner::new(typed, [u64::MAX; TENANTS], Typed(worker)), seed);
        race(
            Owner::new(loader(), [u64::MAX; TENANTS], Queued::new()),
            seed,
        );
    }
}

#[test]
fn closing_the_owner_ends_every_queued_request_once() {
    let mut owner = Owner::new(loader(), [u64::MAX; TENANTS], Direct);
    let a = owner.submit(0, Arc::from([1u64, 2]));
    let b = owner.submit(0, Arc::from([3u64]));
    let n = owner.neighbor(9);
    assert!(b.cancel());
    drop(owner);
    assert_eq!(a.outcome(), Some(Outcome::Refused(Why::Closed)));
    assert_eq!(b.outcome(), Some(Outcome::Cancelled));
    assert_eq!(n.outcome(), Some(Outcome::Refused(Why::Closed)));
    assert!(!a.cancel() && !b.cancel() && !n.cancel());
}

/// Load filler generations until the slab has had the chance to reuse freed text.
fn churn<D: Dispatch>(owner: &mut Owner<D>, salt: u64) {
    for at in 0..64 {
        let filler = Generation {
            salt: salt + at,
            ..GEN_B
        };
        activate(owner, filler);
    }
    owner.loader().reclaim().unwrap();
}

/// A unit queued under one generation is decided by it even after the owner activates
/// newer generations, drops every other handle to the old one and the loader reclaims
/// and reuses retired code.
#[test]
fn a_queued_unit_keeps_its_generation_through_replacement() {
    let mut owner = Owner::new(loader(), [u64::MAX; TENANTS], Direct);
    activate(&mut owner, GEN_A);
    let mut queue = Queued::new();
    let events = Stream(5).unit(QUOTA);
    let code = owner.active().unwrap().code.clone();
    queue.send(&events, &code);
    drop(code);
    churn(&mut owner, 1 << 32);
    let mut out = vec![];
    queue.receive(&mut out);
    let oracle: Vec<u64> = events.iter().map(|&e| GEN_A.decide(e)).collect();
    assert_eq!(out, oracle);
    owner.loader().reclaim().unwrap();
    assert_eq!(owner.loader().unrevoked(), 0);
}

/// A typed slot dispatch keeps the generation current at its start through the call,
/// while replacement, retirement and reuse happen inside it.
#[test]
fn a_slot_dispatch_keeps_its_generation_through_replacement() {
    let mut owner = Owner::new(loader(), [u64::MAX; TENANTS], Direct);
    activate(&mut owner, GEN_A);
    let slot = owner.active().unwrap().slot.clone();
    let mut worker = owner.loader().worker();
    let events = Stream(6).unit(QUOTA);
    let out = worker
        .dispatch(&slot, |entry| {
            churn(&mut owner, 1 << 33);
            // SAFETY: the worker pins the generation through `dispatch`.
            events
                .iter()
                .map(|&e| unsafe { (entry.0)(e) })
                .collect::<Vec<_>>()
        })
        .unwrap();
    assert_eq!(
        out,
        events.iter().map(|&e| GEN_A.decide(e)).collect::<Vec<_>>()
    );
    let next = worker.dispatch(&slot, |entry| unsafe { (entry.0)(events[0]) });
    let last = owner.active().unwrap().generation;
    assert_eq!(next, Some(last.decide(events[0])));
}
