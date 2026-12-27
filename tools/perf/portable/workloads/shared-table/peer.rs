use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Instant;

const SERVICES: u64 = 256;
const SLOTS: usize = 512;
const REQUESTS: u64 = 131072;
const LOOKUPS: u64 = 256;
const QUEUE: usize = 64;

#[derive(Clone, Copy, Default)]
struct Service {
    id: u64,
    endpoint: u64,
    load: u64,
}

struct Snapshot {
    version: u64,
    slots: Vec<Service>,
}

struct Update {
    id: u64,
    load: u64,
}

type Table = RwLock<Arc<Snapshot>>;

fn mix(x: u64) -> u64 {
    let a = x.wrapping_add(0x9e3779b97f4a7c15);
    let b = (a ^ (a >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    let c = (b ^ (b >> 27)).wrapping_mul(0x94d049bb133111eb);
    c ^ (c >> 31)
}

fn service_id(n: u64) -> u64 {
    mix(n) | 1
}

fn slot_of(slots: &[Service], id: u64) -> usize {
    let mut at = (id >> 32) as usize % SLOTS;
    for _ in 0..SLOTS {
        if slots[at].id == id || slots[at].id == 0 {
            return at;
        }
        at = (at + 1) % SLOTS;
    }
    panic!("the table is full")
}

fn registry() -> Vec<Service> {
    let mut slots = vec![Service::default(); SLOTS];
    for n in 0..SERVICES {
        let id = service_id(n);
        let at = slot_of(&slots, id);
        slots[at] = Service { id, endpoint: mix(id), load: 0 };
    }
    slots
}

fn serve(first: u64, step: u64, every: u64, table: Arc<Table>, updates: SyncSender<Update>) -> u64 {
    let (mut sum, mut seen, mut request) = (0u64, 0, first);
    while request < REQUESTS {
        let seed = mix(request);
        {
            let now = table.read().unwrap().clone();
            assert!(now.version >= seen);
            seen = now.version;
            let mut x = seed;
            for _ in 0..LOOKUPS {
                x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let id = service_id((x >> 33) % SERVICES);
                let found = now.slots[slot_of(&now.slots, id)];
                assert!(found.id == id);
                sum = sum.wrapping_add(found.endpoint ^ x);
            }
        }
        if seed % every == 0 {
            let id = service_id((seed >> 33) % SERVICES);
            updates.send(Update { id, load: seed >> 48 }).unwrap();
        }
        request += step;
    }
    sum
}

fn round(n: u64, every: u64) -> (u64, u64) {
    let mut slots = registry();
    let mut version = 1;
    let first = Snapshot { version, slots: slots.clone() };
    let table = Arc::new(RwLock::new(Arc::new(first)));
    let (client, inbox) = sync_channel(QUEUE);
    let workers: Vec<_> = (0..n)
        .map(|first| {
            let (table, client) = (table.clone(), client.clone());
            thread::spawn(move || serve(first, n, every, table, client))
        })
        .collect();
    drop(client);
    for update in inbox {
        let at = slot_of(&slots, update.id);
        slots[at].load += update.load;
        version += 1;
        let next = Arc::new(Snapshot { version, slots: slots.clone() });
        let old = std::mem::replace(&mut *table.write().unwrap(), next);
        drop(old);
    }
    let mut sum = workers.into_iter().fold(0u64, |sum, w| sum.wrapping_add(w.join().unwrap()));
    let last = table.read().unwrap().clone();
    assert!(last.version == version);
    for s in &last.slots {
        sum = sum.wrapping_mul(31).wrapping_add(s.endpoint ^ s.load);
    }
    (sum, version - 1)
}

fn toggle(ctl: &str, ack: &str, command: &str) {
    let mut out = OpenOptions::new().write(true).open(ctl).unwrap();
    let mut answer = OpenOptions::new().read(true).open(ack).unwrap();
    out.write_all(command.as_bytes()).unwrap();
    let mut got = [0; 5];
    answer.read_exact(&mut got).unwrap();
    assert_eq!(&got, b"ack\n\0");
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    assert!(args.len() == 4 || args.len() == 6);
    let n: u64 = args[0].parse().unwrap();
    let every: u64 = args[1].parse().unwrap();
    let rounds: u64 = args[2].parse().unwrap();
    assert!((1..=8).contains(&n));
    if args.len() == 6 {
        toggle(&args[4], &args[5], "enable\n");
    }
    let start = Instant::now();
    let (mut digest, mut updates) = (0u64, 0);
    for _ in 0..rounds {
        let (sum, published) = round(n, every);
        digest = digest.wrapping_mul(31).wrapping_add(sum);
        updates += published;
    }
    let mut ns = start.elapsed().as_nanos();
    if args.len() == 6 {
        toggle(&args[4], &args[5], "disable\n");
    }
    if args[3] == "check" {
        ns = 0;
    }
    println!(
        "{{\"ops\":{},\"updates\":{updates},\"digest\":\"{digest}\",\"kernel_ns\":{ns}}}",
        rounds * REQUESTS
    );
}
