//! Equal-work timing of the bounded inline decision path's dispatch arms:
//! `decision <arm> <row> <batches> <units> [seed]` and `decision check`.
//!
//! Arms: `bare` (optimized Rust with no host queue or code lifecycle), `native`
//! (optimized Rust through the owner), `direct`, `typed` and `queued` (see `path.rs`).
//! Every owner arm runs the same queue, budgets, neighbors and replacements.
//!
//! Rows, each batch timed whole:
//! - `steady`: `units` units of 16 events, a neighbor every 4 units, then drain;
//! - `swap.warm`: the same after replacing the generation with the other of two held ones;
//! - `swap.cold`: the same after replacing it with a fresh generation, which is loaded;
//! - `boundary.warm` / `boundary.cold`: one replacement and one 1-event unit, so the
//!   batch is the latency from replacement to the first committed decision.
//!
//! Output: `T <ns per batch>...`, `OPS <events per batch>` and `RESULT <checksum>`. The
//! checksum folds the ledger and every outcome, so every arm must print the same one.

mod path;

use path::*;
use std::sync::Arc;
use std::time::Instant;

hirsel_guard::install!();

const LENGTH: usize = 16;
const POOL: usize = 256;

#[derive(Clone, Copy, PartialEq)]
enum Swap {
    None,
    Warm,
    Cold,
}

#[derive(Clone, Copy)]
struct Row {
    swap: Swap,
    units: Option<usize>,
    length: usize,
}

fn row(name: &str) -> Row {
    let (swap, units, length) = match name {
        "steady" => (Swap::None, None, LENGTH),
        "swap.warm" => (Swap::Warm, None, LENGTH),
        "swap.cold" => (Swap::Cold, None, LENGTH),
        "boundary.warm" => (Swap::Warm, Some(1), 1),
        "boundary.cold" => (Swap::Cold, Some(1), 1),
        _ => usage(),
    };
    Row {
        swap,
        units,
        length,
    }
}

const ROWS: [&str; 5] = [
    "steady",
    "swap.warm",
    "swap.cold",
    "boundary.warm",
    "boundary.cold",
];
const ARMS: [&str; 5] = ["bare", "native", "direct", "typed", "queued"];

fn usage() -> ! {
    eprintln!("usage: decision <arm> <row> <batches> <units> [seed] | decision check");
    std::process::exit(2)
}

/// The generation a batch replaces to.
fn generation(row: Row, batch: usize, seed: u64) -> Generation {
    match row.swap {
        Swap::None => GEN_A,
        Swap::Warm => [GEN_B, GEN_A][batch % 2],
        Swap::Cold => Generation {
            op: [Op::Xor, Op::Add][batch % 2],
            salt: seed.rotate_left(32) ^ batch as u64,
            mul: GEN_B.mul,
        },
    }
}

struct Run {
    samples: Vec<u64>,
    ops: usize,
    result: u64,
}

fn mix(h: u64, w: u64) -> u64 {
    (h ^ w).wrapping_mul(0x100_0000_01b3)
}

fn pool(seed: u64, length: usize) -> Vec<(usize, Arc<[u64]>)> {
    let mut stream = Stream(seed);
    (0..POOL)
        .map(|at| (at % TENANTS, stream.unit(length)))
        .collect()
}

fn run_owner<D: Dispatch>(
    dispatch: D,
    loader: hirsel_code::Loader,
    row: Row,
    batches: usize,
    units: usize,
    seed: u64,
) -> Run {
    let mut owner = Owner::new(loader, [u64::MAX; TENANTS], dispatch);
    let units = row.units.unwrap_or(units);
    let pool = pool(seed, row.length);
    let first = GEN_A.module();
    owner.admit(&first);
    owner.replace(GEN_A, &first).expect("the first generation");
    let mut held = vec![owner.active().unwrap().code.clone()];
    if row.swap == Swap::Warm {
        let bytes = GEN_B.module();
        owner.admit(&bytes);
        owner.replace(GEN_B, &bytes).expect("the second generation");
        held.push(owner.active().unwrap().code.clone());
        owner
            .replace(GEN_A, &first)
            .expect("the first generation again");
    }
    let candidates: Vec<(Generation, Vec<u8>)> = (0..batches)
        .map(|batch| {
            let generation = generation(row, batch, seed);
            let bytes = generation.module();
            owner.admit(&bytes);
            (generation, bytes)
        })
        .collect();
    let mut tickets = Vec::with_capacity(2 * units);
    let mut samples = Vec::with_capacity(batches);
    let mut result = 0u64;
    let mut next = 0;
    for (generation, bytes) in &candidates {
        let started = Instant::now();
        if row.swap != Swap::None {
            owner
                .replace(*generation, bytes)
                .expect("an admitted generation");
        }
        for at in 0..units {
            let (tenant, events) = &pool[next % POOL];
            next += 1;
            tickets.push(owner.submit(*tenant, events.clone()));
            if at % 4 == 3 {
                tickets.push(owner.neighbor(next as u64));
            }
        }
        owner.drain();
        samples.push(started.elapsed().as_nanos() as u64);
        for ticket in tickets.drain(..) {
            result = match ticket.outcome() {
                Some(Outcome::Done { version, value }) => mix(mix(result, version), value),
                Some(Outcome::Served { value, .. }) => mix(result, value),
                other => panic!("an unfinished or refused request: {other:?}"),
            };
        }
    }
    drop(held);
    Run {
        samples,
        ops: units * row.length,
        result: mix(result, owner.ledger().digest()),
    }
}

/// The same work in plain Rust: no queue, completion, slot or loader.
fn run_bare(row: Row, batches: usize, units: usize, seed: u64) -> Run {
    let units = row.units.unwrap_or(units);
    let pool = pool(seed, row.length);
    let mut ledger = Ledger::default();
    let mut decisions = Vec::with_capacity(row.length);
    let mut samples = Vec::with_capacity(batches);
    let (mut result, mut next) = (0u64, 0);
    let mut version = if row.swap == Swap::Warm { 3 } else { 1 };
    let mut active = GEN_A;
    for batch in 0..batches {
        let started = Instant::now();
        if row.swap != Swap::None {
            active = generation(row, batch, seed);
            version += 1;
        }
        for at in 0..units {
            let (tenant, events) = &pool[next % POOL];
            next += 1;
            decisions.clear();
            decisions.extend(events.iter().map(|&e| active.decide(e)));
            ledger = ledger
                .after(*tenant, events, &decisions, u64::MAX)
                .expect("no overflow");
            result = mix(mix(result, version), fold(&decisions));
            if at % 4 == 3 {
                result = mix(result, neighbor_value(next as u64));
            }
        }
        samples.push(started.elapsed().as_nanos() as u64);
    }
    Run {
        samples,
        ops: units * row.length,
        result: mix(result, ledger.digest()),
    }
}

fn run(arm: &str, row: Row, batches: usize, units: usize, seed: u64) -> Run {
    match arm {
        "bare" => run_bare(row, batches, units, seed),
        "native" => run_owner(Native, loader(), row, batches, units, seed),
        "direct" => run_owner(Direct, loader(), row, batches, units, seed),
        "typed" => {
            let loader = loader();
            let worker = loader.worker();
            run_owner(Typed(worker), loader, row, batches, units, seed)
        }
        "queued" => run_owner(Queued::new(), loader(), row, batches, units, seed),
        _ => usage(),
    }
}

/// Selftest: every arm gives one checksum per row and seed, a seed replays to the same
/// checksum, and another seed changes it.
fn check() {
    for name in ROWS {
        let row = row(name);
        let results = ARMS.map(|arm| run(arm, row, 6, 32, 1).result);
        assert!(
            results.iter().all(|r| *r == results[0]),
            "{name}: {results:x?}"
        );
        let again = run("typed", row, 6, 32, 1).result;
        let other = run("typed", row, 6, 32, 2).result;
        assert_eq!(again, results[0], "{name}: replay");
        assert_ne!(other, results[0], "{name}: seed");
        println!("check {name} {:016x} ok", results[0]);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("check") {
        return check();
    }
    let [arm, name, batches, units, rest @ ..] = &args[..] else {
        usage()
    };
    let number = |text: &str| text.parse().unwrap_or_else(|_| usage());
    let seed = rest.first().map_or(1, |s| number(s));
    let run = run(
        arm,
        row(name),
        number(batches) as usize,
        number(units) as usize,
        seed,
    );
    let samples: Vec<String> = run.samples.iter().map(u64::to_string).collect();
    println!("T {}", samples.join(" "));
    println!("OPS {}", run.ops);
    println!("RESULT {:016x}", run.result);
}
