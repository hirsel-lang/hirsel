//! A bounded inline decision path over typed replaceable code.
//!
//! One [`Owner`] holds the loader, the decision slot and the committed [`Ledger`]. A unit
//! of work is an immutable list of event words from one tenant. Each turn takes queued
//! units in order up to [`QUOTA`] events, has every event decided by the active code
//! generation, commits each unit's effect on the ledger whole or not at all, and then
//! serves one waiting neighbor. Decision code is loaded under a mask that admits no
//! runtime row, so it can read only its argument and its own data: it has no I/O.
//!
//! The four [`Dispatch`] arms do equal work and differ only in how a unit reaches its
//! decisions: natively in Rust ([`Native`]), through the pinned entry of the active
//! [`Code`] ([`Direct`]), through a [`Worker`] dispatch on the decision [`Slot`]
//! ([`Typed`]), or through a queue to a decider thread that holds the unit's own
//! generation pin ([`Queued`]).

#![allow(dead_code)]

use hirsel_code::{Code, Config, Loader, Refusal, Signature, Slot, Stop, TARGET, Worker};
use hirsel_core_ids::ContentHash;
use hirsel_mod::{Backend, Entry, Fixup, Header, Kind, Mask, Module, NO_DESCRIPTOR, Span};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, OnceLock};

/// Decision events a turn runs before a waiting neighbor is served, and the most
/// events one unit may hold.
pub const QUOTA: usize = 64;
pub const TENANTS: usize = 4;
pub const ACCOUNTS: usize = 16;
/// A decision's effect is its top 24 bits.
const SHIFT: u32 = 40;

/// The decision entry's callable type.
#[derive(Clone, Copy)]
#[repr(transparent)]
pub struct Decide(pub unsafe extern "C" fn(u64) -> u64);
// SAFETY: every decision entry takes one word and returns one word.
unsafe impl Signature for Decide {
    const DIGEST: ContentHash = ContentHash([0x5d; 32]);
}

/// The entry identity every decision generation replaces.
pub const DECIDE: ContentHash = ContentHash([0xd5; 32]);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Op {
    Xor,
    Add,
}

/// One synthetic decision generation: `(event op salt) * mul`, wrapping.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Generation {
    pub op: Op,
    pub salt: u64,
    pub mul: u64,
}

impl Generation {
    /// The decision, computed natively. It is the oracle for loaded code and the
    /// optimized Rust arm.
    #[inline(always)]
    pub fn decide(self, event: u64) -> u64 {
        match self.op {
            Op::Xor => event ^ self.salt,
            Op::Add => event.wrapping_add(self.salt),
        }
        .wrapping_mul(self.mul)
    }

    /// The generation's module: its op is in the text and its constants in the data.
    pub fn image(self) -> hirsel_mod::Image {
        let (text, text_fixups) = text(self.op);
        let data = [self.salt.to_le_bytes(), self.mul.to_le_bytes()].concat();
        let mut coreir = [0u8; 32];
        coreir[..8].copy_from_slice(&self.salt.to_le_bytes());
        coreir[8..16].copy_from_slice(&self.mul.to_le_bytes());
        coreir[16] = self.op as u8;
        hirsel_mod::Image {
            header: Header {
                target: TARGET,
                backend: Backend::Cranelift,
                policy: 0,
                abi: hirsel_mod::abi(),
                compiler: ContentHash([2; 32]),
                coreir: ContentHash(coreir),
                text_align: 64,
                data_align: 64,
                density: hirsel_mod::Density::Packed,
            },
            spans: vec![Span {
                start: 0,
                length: text.len() as u32,
            }],
            names: vec!["decide".into()],
            text,
            data,
            imports: vec![],
            text_fixups,
            data_fixups: vec![],
            entries: vec![Entry {
                role: hirsel_mod::EntryRole::Callable,
                identity: DECIDE,
                signature: Decide::DIGEST,
                text: 0,
                descriptor: NO_DESCRIPTOR,
                waits: false,
            }],
            cfi: vec![],
            sites: vec![],
        }
    }

    pub fn module(self) -> Vec<u8> {
        self.image().encode()
    }
}

fn data_fixup(site: u32, kind: Kind, bias: u8, word: usize) -> Fixup {
    // The loader puts the import slots before the module's data.
    let addend = (hirsel_mod::SLOTS + 8 * word) as i64;
    Fixup {
        site,
        kind,
        bias,
        addend,
    }
}

#[cfg(target_arch = "x86_64")]
fn text(op: Op) -> (Vec<u8>, Vec<Fixup>) {
    let combine = match op {
        Op::Xor => 0x33,
        Op::Add => 0x03,
    };
    #[rustfmt::skip]
    let text = vec![
        0x48, 0x89, 0xf8,                   // 0: mov rax, rdi
        0x48, combine, 0x05, 0, 0, 0, 0,    // 3: xor|add rax, [rip + salt]
        0x48, 0x0f, 0xaf, 0x05, 0, 0, 0, 0, // 10: imul rax, [rip + mul]
        0xc3,                               // 18: ret
    ];
    let fixups = vec![
        data_fixup(6, Kind::Rel32Data, 4, 0),
        data_fixup(14, Kind::Rel32Data, 4, 1),
    ];
    (text, fixups)
}

#[cfg(target_arch = "aarch64")]
fn text(op: Op) -> (Vec<u8>, Vec<Fixup>) {
    let combine = match op {
        Op::Xor => 0xca10_0000, // eor x0, x0, x16
        Op::Add => 0x8b10_0000, // add x0, x0, x16
    };
    let words: [u32; 7] = [
        0x9000_0010, // 0: adrp x16, salt
        0xf940_0210, // 4: ldr x16, [x16, low 12]
        combine,     // 8
        0x9000_0011, // 12: adrp x17, mul
        0xf940_0231, // 16: ldr x17, [x17, low 12]
        0x9b11_7c00, // 20: mul x0, x0, x17
        0xd65f_03c0, // 24: ret
    ];
    let fixups = vec![
        data_fixup(0, Kind::PageData, 0, 0),
        data_fixup(4, Kind::Low12LoadData, 0, 0),
        data_fixup(12, Kind::PageData, 0, 1),
        data_fixup(16, Kind::Low12LoadData, 0, 1),
    ];
    (
        words.iter().flat_map(|word| word.to_le_bytes()).collect(),
        fixups,
    )
}

/// A loader for decision code: no runtime row is admitted, so loaded decisions have
/// no authority beyond their argument and their own data.
pub fn loader() -> Loader {
    Loader::new(Config {
        abi: hirsel_mod::abi(),
        policy: 0,
        mask: Mask::of(&[]),
        band_bytes: 16 << 20,
        installed_bytes: 4 << 20,
        retired_bytes: 64 << 20,
        batch: Config::BATCH,
        row: Box::new(|_| None),
        prelinked: &[],
        cause_data: None,
    })
    .expect("a host that publishes code")
}

pub fn account(event: u64) -> usize {
    event as usize & (ACCOUNTS - 1)
}

pub fn effect(decision: u64) -> u64 {
    decision >> SHIFT
}

/// The committed state. A unit changes it only as a whole.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Ledger {
    pub balances: [u64; ACCOUNTS],
    pub total: u64,
    /// Events each tenant has been charged for.
    pub charged: [u64; TENANTS],
}

impl Ledger {
    /// The ledger after `tenant`'s unit with these decisions, or why it cannot be.
    pub fn after(
        &self,
        tenant: usize,
        events: &[u64],
        decisions: &[u64],
        limit: u64,
    ) -> Result<Self, Why> {
        let mut next = *self;
        let charged = next.charged[tenant].checked_add(events.len() as u64);
        next.charged[tenant] = charged.filter(|c| *c <= limit).ok_or(Why::Budget)?;
        for (at, (&event, &decision)) in events.iter().zip(decisions).enumerate() {
            let x = effect(decision);
            let overflow = Why::Overflow(at as u32);
            let balance = &mut next.balances[account(event)];
            *balance = balance.checked_add(x).ok_or(overflow)?;
            next.total = next.total.checked_add(x).ok_or(overflow)?;
        }
        Ok(next)
    }

    pub fn digest(&self) -> u64 {
        let words = self
            .balances
            .iter()
            .chain([&self.total])
            .chain(&self.charged);
        words.fold(0xcbf2_9ce4_8422_2325, |h, w| {
            (h ^ w).wrapping_mul(0x100_0000_01b3)
        })
    }
}

/// Why a unit or a neighbor was not done.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Why {
    /// Applying the effect of the unit's event at this index would overflow.
    Overflow(u32),
    /// The tenant's charge would pass its limit.
    Budget,
    /// The unit is empty or longer than [`QUOTA`].
    Length,
    Tenant,
    /// No decision generation is active.
    NoCode,
    /// The owner closed before the unit ran.
    Closed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Outcome {
    /// The unit committed under the generation `version` activated; `value` folds its
    /// decisions.
    Done {
        version: u64,
        value: u64,
    },
    /// A neighbor ran after `waited` decision events had run since it was queued.
    Served {
        waited: u64,
        value: u64,
    },
    Cancelled,
    Refused(Why),
}

const PENDING: u8 = 0;
const CLAIMED: u8 = 1;
const CANCELLED: u8 = 2;

/// One request's single completion. Cancellation and the owner's claim race on
/// `state`; whichever wins decides the one outcome.
#[derive(Default)]
struct Completion {
    state: AtomicU8,
    outcome: OnceLock<Outcome>,
}

impl Completion {
    fn claim(&self) -> bool {
        let claimed =
            self.state
                .compare_exchange(PENDING, CLAIMED, Ordering::AcqRel, Ordering::Acquire);
        claimed.is_ok()
    }

    fn finish(&self, outcome: Outcome) {
        assert_eq!(self.state.load(Ordering::Acquire), CLAIMED);
        assert!(self.outcome.set(outcome).is_ok(), "a second completion");
    }
}

/// The submitter's side of a request.
#[derive(Clone)]
pub struct Ticket(Arc<Completion>);

impl Ticket {
    fn refused(why: Why) -> Self {
        let ticket = Self(Arc::default());
        assert!(ticket.0.claim());
        ticket.0.finish(Outcome::Refused(why));
        ticket
    }

    /// Cancel the request unless the owner has already taken it. The return value says
    /// whether this cancellation is the request's outcome.
    pub fn cancel(&self) -> bool {
        let won = self
            .0
            .state
            .compare_exchange(PENDING, CANCELLED, Ordering::AcqRel, Ordering::Acquire)
            .is_ok();
        if won {
            assert!(self.0.outcome.set(Outcome::Cancelled).is_ok());
        }
        won
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.0.outcome.get().copied()
    }
}

pub struct Unit {
    tenant: usize,
    events: Arc<[u64]>,
    completion: Arc<Completion>,
}

impl Unit {
    pub fn events(&self) -> &[u64] {
        &self.events
    }
}

struct Neighbor {
    work: u64,
    queued_at: u64,
    completion: Arc<Completion>,
}

/// Neighboring work: a fixed native computation that needs only its turn.
pub fn neighbor_value(work: u64) -> u64 {
    work.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(17)
}

/// The fold of a unit's decisions that its outcome reports.
pub fn fold(decisions: &[u64]) -> u64 {
    decisions.iter().fold(0, |h: u64, d| h.rotate_left(5) ^ d)
}

/// The activated generation.
pub struct Active {
    pub version: u64,
    pub code: Code<Decide>,
    pub generation: Generation,
    pub slot: Slot<Decide>,
}

/// How a turn's units reach their decisions.
pub trait Dispatch {
    /// Append the decision of every event of `units`, in order, to `out`.
    fn decide(&mut self, active: &Active, units: &[Unit], out: &mut Vec<u64>) -> Result<(), Why>;
}

/// Optimized Rust: the active generation's decision, inlined.
pub struct Native;

impl Dispatch for Native {
    fn decide(&mut self, active: &Active, units: &[Unit], out: &mut Vec<u64>) -> Result<(), Why> {
        let generation = active.generation;
        for unit in units {
            match generation.op {
                Op::Xor => out.extend(
                    unit.events
                        .iter()
                        .map(|&e| (e ^ generation.salt).wrapping_mul(generation.mul)),
                ),
                Op::Add => out.extend(
                    unit.events
                        .iter()
                        .map(|&e| e.wrapping_add(generation.salt).wrapping_mul(generation.mul)),
                ),
            }
        }
        Ok(())
    }
}

fn call_all(entry: Decide, events: &[u64], out: &mut Vec<u64>) {
    // SAFETY: the entry has `Decide`'s checked signature and its caller holds the
    // generation's count through the calls.
    out.extend(events.iter().map(|&e| unsafe { (entry.0)(e) }));
}

/// Static dispatch: each unit calls the pinned entry of the active `Code`.
pub struct Direct;

impl Dispatch for Direct {
    fn decide(&mut self, active: &Active, units: &[Unit], out: &mut Vec<u64>) -> Result<(), Why> {
        for unit in units {
            active
                .code
                .with_entry(|entry| call_all(entry, &unit.events, out));
        }
        Ok(())
    }
}

/// Typed slot dispatch: each unit is one `Worker` dispatch on the decision slot.
pub struct Typed(pub Worker);

impl Dispatch for Typed {
    fn decide(&mut self, active: &Active, units: &[Unit], out: &mut Vec<u64>) -> Result<(), Why> {
        for unit in units {
            let called = self.0.dispatch(&active.slot, |entry| {
                call_all(entry, &unit.events, out);
            });
            called.ok_or(Why::NoCode)?;
        }
        Ok(())
    }
}

/// One queued unit and the generation pin it was selected under.
pub struct Job {
    pub events: Option<Arc<[u64]>>,
    pub code: Option<Code<Decide>>,
    pub out: Vec<u64>,
}

/// The decider thread's loop: decide each job under the pin it carries.
pub fn decider(jobs: Receiver<Box<Job>>, done: SyncSender<Box<Job>>) {
    while let Ok(mut job) = jobs.recv() {
        let mut out = std::mem::take(&mut job.out);
        out.clear();
        if let (Some(events), Some(code)) = (&job.events, &job.code) {
            code.with_entry(|entry| call_all(entry, events, &mut out));
        }
        job.out = out;
        if done.send(job).is_err() {
            return;
        }
    }
}

/// Queued dispatch: units go through a bounded queue to a decider thread, each with
/// its own pin on the generation it was selected under, and come back in order.
pub struct Queued {
    jobs: Option<SyncSender<Box<Job>>>,
    done: Receiver<Box<Job>>,
    pool: Vec<Box<Job>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Queued {
    pub fn new() -> Self {
        let (jobs, inbox) = sync_channel(QUOTA);
        let (outbox, done) = sync_channel(QUOTA);
        let thread = std::thread::spawn(move || decider(inbox, outbox));
        let pool = (0..QUOTA)
            .map(|_| {
                Box::new(Job {
                    events: None,
                    code: None,
                    out: Vec::with_capacity(QUOTA),
                })
            })
            .collect();
        Self {
            jobs: Some(jobs),
            done,
            pool,
            thread: Some(thread),
        }
    }

    /// Queue one unit under `code`.
    pub fn send(&mut self, events: &Arc<[u64]>, code: &Code<Decide>) {
        let mut job = self.pool.pop().expect("at most QUOTA jobs in flight");
        job.events = Some(events.clone());
        job.code = Some(code.clone());
        self.jobs
            .as_ref()
            .unwrap()
            .send(job)
            .expect("the decider runs");
    }

    /// Take the next decided unit's decisions, releasing its pin.
    pub fn receive(&mut self, out: &mut Vec<u64>) {
        let mut job = self.done.recv().expect("the decider runs");
        out.extend_from_slice(&job.out);
        job.events = None;
        job.code = None;
        self.pool.push(job);
    }
}

impl Default for Queued {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Queued {
    fn drop(&mut self) {
        drop(self.jobs.take());
        if let Some(thread) = self.thread.take() {
            thread.join().expect("the decider exits");
        }
    }
}

impl Dispatch for Queued {
    fn decide(&mut self, active: &Active, units: &[Unit], out: &mut Vec<u64>) -> Result<(), Why> {
        for unit in units {
            self.send(&unit.events, &active.code);
        }
        for _ in units {
            self.receive(out);
        }
        Ok(())
    }
}

/// Why a replacement changed nothing.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Replace {
    Refused(Refusal),
    Stopped(Stop),
}

/// What one turn did.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Turn {
    /// Decision events run.
    pub events: usize,
    /// Units taken from the queue, cancelled ones included.
    pub units: usize,
    pub served: bool,
}

/// The single owner of a decision slot, its ledger and its queues.
pub struct Owner<D> {
    loader: Loader,
    slot: Slot<Decide>,
    active: Option<Active>,
    ledger: Ledger,
    limits: [u64; TENANTS],
    units: VecDeque<Unit>,
    neighbors: VecDeque<Neighbor>,
    /// Decision events run since the owner started.
    executed: u64,
    selected: Vec<Unit>,
    out: Vec<u64>,
    dispatch: D,
}

impl<D: Dispatch> Owner<D> {
    pub fn new(loader: Loader, limits: [u64; TENANTS], dispatch: D) -> Self {
        Self {
            slot: loader.slot(),
            loader,
            active: None,
            ledger: Ledger::default(),
            limits,
            units: VecDeque::new(),
            neighbors: VecDeque::new(),
            executed: 0,
            selected: Vec::with_capacity(QUOTA),
            out: Vec::with_capacity(QUOTA),
            dispatch,
        }
    }

    pub fn loader(&self) -> &Loader {
        &self.loader
    }

    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    pub fn dispatch(&mut self) -> &mut D {
        &mut self.dispatch
    }

    /// Set the committed ledger directly, as a host restoring a checkpoint would.
    pub fn restore(&mut self, ledger: Ledger) {
        self.ledger = ledger;
    }

    pub fn active(&self) -> Option<&Active> {
        self.active.as_ref()
    }

    /// The host's trust policy admits `bytes` as its module key's code.
    pub fn admit(&self, bytes: &[u8]) {
        if let Ok(module) = Module::parse(bytes) {
            self.loader
                .admit(module.header.key(), hirsel_mod::digest(bytes));
        }
    }

    /// Load `bytes` and make its decision entry the active generation, which every
    /// unit selected after this decides with. `generation` is what the bytes compute,
    /// for the native arm. A refusal changes nothing.
    pub fn replace(&mut self, generation: Generation, bytes: &[u8]) -> Result<u64, Replace> {
        let code = (self.loader)
            .load::<Decide>(bytes, &DECIDE, true)
            .map_err(Replace::Refused)?;
        let expected = self.active.as_ref().map_or(0, |active| active.version);
        let version = (self.slot)
            .activate(expected, code.clone())
            .map_err(Replace::Stopped)?;
        self.active = Some(Active {
            version,
            code,
            generation,
            slot: self.slot.clone(),
        });
        Ok(version)
    }

    /// Queue a unit of `tenant`'s events, or refuse it at once.
    pub fn submit(&mut self, tenant: usize, events: Arc<[u64]>) -> Ticket {
        if tenant >= TENANTS {
            return Ticket::refused(Why::Tenant);
        }
        if events.is_empty() || events.len() > QUOTA {
            return Ticket::refused(Why::Length);
        }
        let completion = Arc::new(Completion::default());
        let ticket = Ticket(completion.clone());
        self.units.push_back(Unit {
            tenant,
            events,
            completion,
        });
        ticket
    }

    /// Queue neighboring work.
    pub fn neighbor(&mut self, work: u64) -> Ticket {
        let completion = Arc::new(Completion::default());
        let ticket = Ticket(completion.clone());
        self.neighbors.push_back(Neighbor {
            work,
            queued_at: self.executed,
            completion,
        });
        ticket
    }

    pub fn queued(&self) -> (usize, usize) {
        (self.units.len(), self.neighbors.len())
    }

    /// Run queued units up to [`QUOTA`] events, then serve one neighbor.
    pub fn turn(&mut self) -> Turn {
        let mut turn = Turn::default();
        let mut pending = [0u64; TENANTS];
        while let Some(front) = self.units.front() {
            let length = front.events.len();
            if turn.events + length > QUOTA {
                break;
            }
            let unit = self.units.pop_front().unwrap();
            turn.units += 1;
            if !unit.completion.claim() {
                continue;
            }
            let charge = self.ledger.charged[unit.tenant] + pending[unit.tenant];
            if charge + length as u64 > self.limits[unit.tenant] {
                unit.completion.finish(Outcome::Refused(Why::Budget));
                continue;
            }
            pending[unit.tenant] += length as u64;
            turn.events += length;
            self.selected.push(unit);
        }
        self.out.clear();
        let decided = match &self.active {
            Some(active) => self.dispatch.decide(active, &self.selected, &mut self.out),
            None => Err(Why::NoCode),
        };
        let version = self.active.as_ref().map_or(0, |active| active.version);
        let mut at = 0;
        for unit in self.selected.drain(..) {
            let outcome = match decided {
                Ok(()) => {
                    let decisions = &self.out[at..at + unit.events.len()];
                    at += unit.events.len();
                    let limit = self.limits[unit.tenant];
                    match self
                        .ledger
                        .after(unit.tenant, &unit.events, decisions, limit)
                    {
                        Ok(next) => {
                            self.ledger = next;
                            Outcome::Done {
                                version,
                                value: fold(decisions),
                            }
                        }
                        Err(why) => Outcome::Refused(why),
                    }
                }
                Err(why) => Outcome::Refused(why),
            };
            unit.completion.finish(outcome);
        }
        self.executed += turn.events as u64;
        if let Some(neighbor) = self.neighbors.pop_front()
            && neighbor.completion.claim()
        {
            neighbor.completion.finish(Outcome::Served {
                waited: self.executed - neighbor.queued_at,
                value: neighbor_value(neighbor.work),
            });
            turn.served = true;
        }
        turn
    }

    /// Run turns until both queues are empty.
    pub fn drain(&mut self) {
        while self.units.len() + self.neighbors.len() > 0 {
            self.turn();
        }
    }
}

impl<D> Drop for Owner<D> {
    fn drop(&mut self) {
        let units = self.units.drain(..).map(|unit| unit.completion);
        let neighbors = self.neighbors.drain(..).map(|neighbor| neighbor.completion);
        for completion in units.chain(neighbors) {
            if completion.claim() {
                completion.finish(Outcome::Refused(Why::Closed));
            }
        }
    }
}

/// A deterministic word stream for synthetic events.
pub struct Stream(pub u64);

impl Stream {
    pub fn next(&mut self) -> u64 {
        // splitmix64
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// A unit of `length` events.
    pub fn unit(&mut self, length: usize) -> Arc<[u64]> {
        (0..length).map(|_| self.next()).collect()
    }
}

pub const GEN_A: Generation = Generation {
    op: Op::Xor,
    salt: 0x243f_6a88_85a3_08d3,
    mul: 0x9e37_79b9_7f4a_7c15,
};

pub const GEN_B: Generation = Generation {
    op: Op::Add,
    salt: 0x1319_8a2e_0370_7344,
    mul: 0xc2b2_ae3d_27d4_eb4f,
};
