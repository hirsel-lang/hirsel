use super::calls::{CallRecord, MAX_ENTRIES};
#[path = "dev_history_join.rs"]
mod join;
use crate::eval::desk::{DeskReply, Refusal, decode, encode};
use crate::launcher::session::{DeskBoundary, DeskTarget};
use hirsel_core_ids::hex;
use join::verify;
pub(crate) use join::{CallJoin, EntryIdentity};
use ring::rand::{SecureRandom, SystemRandom};
use std::{
    collections::VecDeque,
    io::{self, Write},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) use crate::launcher::dev::history::{
    Budget, Charge, Frame, History, Ledger, Receipt, Scope, Source,
};

#[path = "dev_history_ingest.rs"]
mod ingest;

pub(crate) struct Block {
    level: u8,
    stamp: u64,
    rows: u64,
    payload: Box<[u8]>,
    _charge: Option<Charge>,
}

pub(crate) struct Collection {
    visibility: u8,
    id: u32,
    counter_id: u32,
    counter: Box<[u8]>,
    first: u64,
    next: u64,
    catalog_key: Box<[u8]>,
    catalog_record: Box<[u8]>,
    desk: Box<[u8]>,
    name: Box<str>,
    blocks: Box<[Arc<Block>]>,
}

/// One complete logical Store state, owning its full ordered directory.
pub(crate) struct Image {
    id: u64,
    source: Source,
    serial: u64,
    branch: u32,
    head: u64,
    wall_ms: u64,
    collections: Box<[Collection]>,
    _charge: Option<Charge>,
}

impl Image {
    pub(crate) fn head(&self) -> u64 {
        self.head
    }

    pub(crate) fn wall_ms(&self) -> u64 {
        self.wall_ms
    }

    /// The worker form: tag 0 blocks of application collections only.
    pub(crate) fn write_resolved(&self, out: &mut impl Write) -> io::Result<()> {
        fn put(out: &mut impl Write, b: &[u8]) -> io::Result<()> {
            out.write_all(&(b.len() as u32).to_le_bytes())?;
            out.write_all(b)
        }
        let visible = || self.collections.iter().filter(|c| c.visibility == 0);
        out.write_all(&self.source.store.0.to_le_bytes())?;
        out.write_all(&self.source.store.1.to_le_bytes())?;
        out.write_all(&self.branch.to_le_bytes())?;
        out.write_all(&self.head.to_le_bytes())?;
        out.write_all(&self.wall_ms.to_le_bytes())?;
        out.write_all(&(visible().count() as u64).to_le_bytes())?;
        for c in visible() {
            out.write_all(&[c.visibility])?;
            out.write_all(&c.id.to_le_bytes())?;
            out.write_all(&c.counter_id.to_le_bytes())?;
            put(out, &c.counter)?;
            out.write_all(&c.first.to_le_bytes())?;
            out.write_all(&c.next.to_le_bytes())?;
            put(out, &c.catalog_key)?;
            put(out, &c.catalog_record)?;
            out.write_all(&c.desk)?;
            out.write_all(&(c.blocks.len() as u64).to_le_bytes())?;
            for b in &c.blocks {
                out.write_all(&[0, b.level])?;
                out.write_all(&b.stamp.to_le_bytes())?;
                out.write_all(&b.rows.to_le_bytes())?;
                put(out, &b.payload)?;
            }
        }
        Ok(())
    }

    pub(crate) fn resolved_len(&self) -> u64 {
        let mut n = 44u64;
        for c in self.collections.iter().filter(|c| c.visibility == 0) {
            n += 37
                + c.counter.len() as u64
                + c.catalog_key.len() as u64
                + c.catalog_record.len() as u64
                + c.desk.len() as u64
                + 8;
            for b in &c.blocks {
                n += 22 + b.payload.len() as u64;
            }
        }
        n
    }
}

const LENGTH: usize = 8;
const IMAGE: u8 = 0;
const RECEIPT: u8 = 1;
const GAP: u8 = 2;
const LEASE: Duration = Duration::from_secs(60);
const AGE: Duration = Duration::from_secs(600);
const PINS_MAX: usize = 8;
const READERS_MAX: usize = 8;
const ARC_HEADER: usize = 2 * size_of::<usize>();

fn nonzero_random() -> u64 {
    let random = SystemRandom::new();
    loop {
        let mut bytes = [0; 8];
        if random.fill(&mut bytes).is_ok() && bytes != [0; 8] {
            return u64::from_le_bytes(bytes);
        }
    }
}

struct Gap {
    id: u64,
    source: Source,
    branch: Option<u32>,
    wall_ms: u64,
}

enum Entry {
    Image(Arc<Image>),
    Gap(Gap),
}

impl Entry {
    fn source(&self) -> Source {
        match self {
            Self::Image(image) => image.source,
            Self::Gap(gap) => gap.source,
        }
    }

    fn id(&self) -> u64 {
        match self {
            Self::Image(image) => image.id,
            Self::Gap(gap) => gap.id,
        }
    }

    fn wall_ms(&self) -> u64 {
        match self {
            Self::Image(image) => image.wall_ms,
            Self::Gap(gap) => gap.wall_ms,
        }
    }
}

/// A verified execution receipt bound to the image its call read.
pub(crate) struct StoredReceipt {
    open: u64,
    connection: u64,
    ordinal: u64,
    image: u64,
    epoch: u64,
    ambiguous: AtomicBool,
    payload: Box<[u8]>,
    _charge: Charge,
}

impl StoredReceipt {
    pub(crate) fn receipt(&self) -> Receipt<'_> {
        Receipt::decode(&self.payload).expect("stored receipts are decoded on capture")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Holder {
    Desk,
    Reader,
}

struct Lease {
    token: u64,
    holder: Holder,
    at: Arc<Image>,
    base: Option<Arc<Image>>,
    ends: Instant,
    dies: Instant,
}

trait Grow {
    type Item;
    fn len(&self) -> usize;
    fn capacity(&self) -> usize;
    fn reserve_exact(&mut self, extra: usize);
}

impl<T> Grow for Vec<T> {
    type Item = T;
    fn len(&self) -> usize {
        Vec::len(self)
    }
    fn capacity(&self) -> usize {
        Vec::capacity(self)
    }
    fn reserve_exact(&mut self, extra: usize) {
        Vec::reserve_exact(self, extra);
    }
}

impl<T> Grow for VecDeque<T> {
    type Item = T;
    fn len(&self) -> usize {
        VecDeque::len(self)
    }
    fn capacity(&self) -> usize {
        VecDeque::capacity(self)
    }
    fn reserve_exact(&mut self, extra: usize) {
        VecDeque::reserve_exact(self, extra);
    }
}

/// A container whose capacity is charged before it grows. The old and new buffers are
/// both charged across the reallocation.
#[derive(Default)]
struct Charged<C> {
    items: C,
    charge: Option<Charge>,
}

impl<C: Grow> Charged<C> {
    fn room(&mut self, budget: &Budget, spare: usize) -> bool {
        if self.items.len() + spare <= self.items.capacity() {
            return true;
        }
        let capacity = (self.items.capacity() * 2)
            .max(self.items.len() + spare)
            .max(8);
        let Some(charge) = budget.reserve((capacity * size_of::<C::Item>()) as u64) else {
            return false;
        };
        self.items.reserve_exact(capacity - self.items.len());
        self.charge = Some(charge);
        true
    }
}

struct Partial {
    length: [u8; LENGTH],
    have: usize,
    body: Option<(Vec<u8>, Charge)>,
    need: usize,
}

struct Open {
    source: Source,
    prefix: (u64, u64, u64),
    expect: u64,
    partial: Option<Partial>,
    last: u64,
    broken: bool,
}

#[derive(Default)]
struct State {
    budget: Option<Budget>,
    members: Vec<(Box<str>, u64)>,
    epoch: u64,
    next_id: u64,
    opens: Charged<Vec<Open>>,
    entries: Charged<VecDeque<Entry>>,
    receipts: Charged<Vec<Arc<StoredReceipt>>>,
    leases: Charged<Vec<Lease>>,
    joins: Charged<VecDeque<(u64, CallJoin)>>,
    claims: Charged<Vec<(u64, u64)>>,
}

/// The session-owned history of complete logical snapshots.
pub(crate) struct DevHistory {
    session: u64,
    member: Box<str>,
    state: Mutex<State>,
}

/// Why a historical read or replay could not be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Refused(pub(crate) String);

impl Refused {
    fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl DevHistory {
    /// The session ledger and the launcher handle sharing its budget, or none when
    /// `timeline_bytes` disables history.
    pub(crate) fn start(timeline_bytes: u64, member: &str) -> Option<(Arc<Self>, History)> {
        if timeline_bytes == 0 {
            return None;
        }
        let ledger = Self::new(member);
        let history = History::new(timeline_bytes, Arc::clone(&ledger) as Arc<dyn Ledger>)?;
        ledger.bind(history.budget().clone());
        Some((ledger, history))
    }

    pub(crate) fn new(member: &str) -> Arc<Self> {
        let session = nonzero_random();
        Arc::new(Self {
            session,
            member: member.into(),
            state: Mutex::new(State {
                epoch: 1,
                next_id: 1,
                ..State::default()
            }),
        })
    }

    /// Charges every retained byte to the launcher's history budget.
    pub(crate) fn bind(&self, budget: Budget) {
        self.lock().budget = Some(budget);
    }

    pub(crate) fn session(&self) -> u64 {
        self.session
    }

    pub(crate) fn catch_up(&self, timeout: Duration) -> bool {
        let now = Instant::now();
        let budget = self.lock().budget.clone();
        budget.is_some_and(|budget| budget.synced(now, now + timeout))
    }

    /// Admits one Runner-issued connection join, refusing any join seen before.
    pub(crate) fn claim(&self, open: u64, connection: u64) -> bool {
        let mut state = self.lock();
        let Some(budget) = state.budget.clone() else {
            return false;
        };
        if open == 0
            || connection == 0
            || state.claims.items.contains(&(open, connection))
            || !state.claims.room(&budget, 1)
        {
            return false;
        }
        state.claims.items.push((open, connection));
        true
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts a new continuity epoch. Captures from earlier epochs stay sealed but are
    /// never selected for the current Store again.
    pub(crate) fn rotate(&self) {
        let mut state = self.lock();
        state.epoch += 1;
        for open in &mut state.opens.items {
            open.broken = true;
            open.partial = None;
        }
    }

    #[cfg(test)]
    pub(crate) fn used(&self) -> Option<u64> {
        self.lock().budget.as_ref().map(Budget::used)
    }

    pub(crate) fn desk(
        &self,
        pin: u64,
        target: DeskTarget,
        frame: &[u8],
        now: Instant,
    ) -> (u64, Vec<u8>) {
        let leased = self
            .lock()
            .desk_lease(self.session, &self.member, pin, target, now);
        match leased {
            Ok((pin, image)) => (pin, answer_wire(&image, frame)),
            Err(refusal) => (
                0,
                encode(&DeskReply::Refused(refusal)).unwrap_or_else(|_| {
                    encode(&DeskReply::Refused(Refusal::Malformed)).unwrap_or_default()
                }),
            ),
        }
    }

    /// Resolves a recorded call to its exact receipt and image and holds a reader lease.
    pub(crate) fn lease_call(
        self: &Arc<Self>,
        record: &CallRecord,
        now: Instant,
    ) -> Result<CallLease, Refused> {
        let mut state = self.lock();
        state.sweep(now);
        let join = state
            .join(record.seq, self.session)
            .ok_or_else(|| Refused::new("this call has no proved history join"))?;
        let receipt = state.receipt(join)?;
        let decoded = receipt.receipt();
        verify(&decoded, join, record)?;
        if receipt.epoch != state.epoch {
            return Err(Refused::new(
                "the Store was restored or reset after this call; its lineage is uncertain",
            ));
        }
        let image = state
            .entries
            .items
            .iter()
            .find_map(|entry| match entry {
                Entry::Image(image) if image.id == receipt.image => Some(Arc::clone(image)),
                _ => None,
            })
            .ok_or_else(|| {
                Refused::new(format!(
                    "the state call #{} read was evicted from dev history",
                    record.seq
                ))
            })?;
        let token = state.lease(Holder::Reader, Arc::clone(&image), None, now)?;
        let epoch = state.epoch;
        drop(state);
        Ok(CallLease {
            history: Arc::clone(self),
            token,
            epoch,
            image,
            receipt: Some(receipt),
        })
    }

    /// Holds a reader lease on the newest captured state of this member's Store.
    pub(crate) fn lease_latest(self: &Arc<Self>, now: Instant) -> Result<CallLease, Refused> {
        let mut state = self.lock();
        state.sweep(now);
        let image = match state.timeline(self.session, &self.member).last() {
            Some(Entry::Image(image)) => Arc::clone(image),
            Some(Entry::Gap(_)) => {
                return Err(Refused::new(
                    "the newest Store state was not captured (dev history has a gap)",
                ));
            }
            None => return Err(Refused::new("dev history holds no Store state yet")),
        };
        let token = state.lease(Holder::Reader, Arc::clone(&image), None, now)?;
        let epoch = state.epoch;
        drop(state);
        Ok(CallLease {
            history: Arc::clone(self),
            token,
            epoch,
            image,
            receipt: None,
        })
    }

    /// Whether a reader lease still holds its state in an unchanged lineage.
    pub(crate) fn holds(&self, lease: &CallLease, now: Instant) -> bool {
        let mut state = self.lock();
        state.sweep(now);
        state.epoch == lease.epoch && state.leases.items.iter().any(|l| l.token == lease.token)
    }

    /// The image a reader lease holds.
    pub(crate) fn leased(&self, token: u64, now: Instant) -> Option<Arc<Image>> {
        let mut state = self.lock();
        state.sweep(now);
        let lease = state
            .leases
            .items
            .iter()
            .find(|lease| lease.token == token && lease.holder == Holder::Reader)?;
        Some(Arc::clone(&lease.at))
    }

    /// The verified head a recorded call read, when its receipt is still held.
    pub(crate) fn bound_head(&self, record: &CallRecord) -> Option<u64> {
        let state = self.lock();
        let join = state.join(record.seq, self.session)?;
        let receipt = state.receipt(join).ok()?;
        let decoded = receipt.receipt();
        verify(&decoded, join, record).ok()?;
        Some(decoded.head)
    }

    fn release(&self, token: u64) {
        let mut state = self.lock();
        state.leases.items.retain(|lease| lease.token != token);
    }
}

/// A reader lease on the exact state a recorded call read. Dropping it releases the reader.
pub(crate) struct CallLease {
    history: Arc<DevHistory>,
    token: u64,
    epoch: u64,
    image: Arc<Image>,
    receipt: Option<Arc<StoredReceipt>>,
}

impl CallLease {
    /// Two independently admitted readers can evaluate together only when
    /// both the captured state and the exact call context are identical.
    pub(super) fn same_read(&self, other: &Self) -> bool {
        self.epoch == other.epoch
            && Arc::ptr_eq(&self.history, &other.history)
            && Arc::ptr_eq(&self.image, &other.image)
            && match (&self.receipt, &other.receipt) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }

    pub(crate) fn token(&self) -> u64 {
        self.token
    }

    pub(crate) fn image(&self) -> &Image {
        &self.image
    }

    pub(crate) fn receipt(&self) -> Option<Receipt<'_>> {
        self.receipt.as_ref().map(|receipt| receipt.receipt())
    }
}

impl Drop for CallLease {
    fn drop(&mut self) {
        self.history.release(self.token);
    }
}

impl State {
    fn sweep(&mut self, now: Instant) {
        self.leases.items.retain(|lease| lease.ends > now);
    }

    fn member(&self, name: &str) -> Option<u64> {
        if let Some((_, id)) = self.members.iter().find(|(n, _)| &**n == name) {
            return Some(*id);
        }
        match self.members.as_slice() {
            [(_, id)] => Some(*id),
            _ => None,
        }
    }

    fn receipt(&self, join: &CallJoin) -> Result<Arc<StoredReceipt>, Refused> {
        let found = self
            .receipts
            .items
            .iter()
            .find(|r| {
                r.open == join.open && r.connection == join.connection && r.ordinal == join.ordinal
            })
            .ok_or_else(|| Refused::new("no execution receipt was captured for this call"))?;
        if found.ambiguous.load(Relaxed) {
            return Err(Refused::new(
                "more than one receipt claims this call; its identity is ambiguous",
            ));
        }
        Ok(Arc::clone(found))
    }

    fn pinned(&self, image: &Arc<Image>) -> bool {
        self.leases.items.iter().any(|lease| {
            Arc::ptr_eq(&lease.at, image)
                || lease.base.as_ref().is_some_and(|b| Arc::ptr_eq(b, image))
        })
    }

    fn evict(&mut self, now: Instant, keep: &[u64]) -> bool {
        self.sweep(now);
        let Some(front) = self.entries.items.front() else {
            return false;
        };
        if let Entry::Image(image) = front
            && (self.pinned(image) || keep.contains(&image.id))
        {
            return false;
        }
        let id = front.id();
        self.entries.items.pop_front();
        self.receipts.items.retain(|receipt| receipt.image != id);
        true
    }

    fn reserve(&mut self, bytes: u64, now: Instant, keep: &[u64]) -> Option<Charge> {
        let budget = self.budget.clone()?;
        loop {
            if let Some(charge) = budget.reserve(bytes) {
                return Some(charge);
            }
            if !self.evict(now, keep) {
                return None;
            }
        }
    }

    fn entry_room(&mut self, now: Instant, keep: &[u64]) -> bool {
        let Some(budget) = self.budget.clone() else {
            return false;
        };
        loop {
            if self.entries.room(&budget, 2) {
                return true;
            }
            if !self.evict(now, keep) {
                return false;
            }
        }
    }

    fn gap(&mut self, source: Source, branch: Option<u32>, wall_ms: u64) {
        let now = Instant::now();
        if !self.entry_room(now, &[]) && self.entries.items.len() == self.entries.items.capacity() {
            return;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.entries.items.push_back(Entry::Gap(Gap {
            id,
            source,
            branch,
            wall_ms,
        }));
    }

    fn lease(
        &mut self,
        holder: Holder,
        at: Arc<Image>,
        base: Option<Arc<Image>>,
        now: Instant,
    ) -> Result<u64, Refused> {
        let most = match holder {
            Holder::Desk => PINS_MAX,
            Holder::Reader => READERS_MAX,
        };
        if self
            .leases
            .items
            .iter()
            .filter(|l| l.holder == holder)
            .count()
            >= most
        {
            return Err(Refused::new("Busy"));
        }
        let budget = self.budget.clone().ok_or(Refused::new("NoData"))?;
        if !self.leases.room(&budget, 1) {
            return Err(Refused::new("Busy"));
        }
        let mut token = 0;
        while token == 0 || self.leases.items.iter().any(|l| l.token == token) {
            token = nonzero_random();
        }
        self.leases.items.push(Lease {
            token,
            holder,
            at,
            base,
            ends: match holder {
                Holder::Desk => now + LEASE,
                Holder::Reader => now + AGE,
            },
            dies: now + AGE,
        });
        Ok(token)
    }

    fn track(&self, session: u64, member: &str) -> Option<(Scope, (u64, u64))> {
        let member = self.member(member)?;
        let scope = Scope {
            session,
            member,
            epoch: self.epoch,
        };
        self.entries
            .items
            .iter()
            .rev()
            .map(Entry::source)
            .find(|source| source.scope == scope)
            .map(|source| (scope, source.store))
    }

    fn timeline(&self, session: u64, member: &str) -> Vec<&Entry> {
        let Some((scope, store)) = self.track(session, member) else {
            return Vec::new();
        };
        self.entries
            .items
            .iter()
            .filter(|e| {
                let source = e.source();
                source.scope == scope
                    && source.store == store
                    && match e {
                        Entry::Image(image) => image.branch == 0,
                        Entry::Gap(gap) => gap.branch.is_none_or(|b| b == 0),
                    }
            })
            .collect()
    }

    fn desk_lease(
        &mut self,
        session: u64,
        member: &str,
        pin: u64,
        target: DeskTarget,
        now: Instant,
    ) -> Result<(u64, Arc<Image>), Refusal> {
        self.sweep(now);
        if pin != 0 {
            let lease = self
                .leases
                .items
                .iter_mut()
                .find(|l| l.token == pin)
                .ok_or(Refusal::SnapshotExpired)?;
            lease.ends = (now + LEASE).min(lease.dies);
            return match target {
                DeskTarget::DiffBase => lease
                    .base
                    .clone()
                    .map(|base| (pin, base))
                    .ok_or(Refusal::Malformed),
                _ => Ok((pin, Arc::clone(&lease.at))),
            };
        }
        let line = self.timeline(session, member);
        let (at, base) = resolve_desk_target(&line, target)?;
        let pin = self
            .lease(Holder::Desk, Arc::clone(&at), base, now)
            .map_err(|_| Refusal::Busy)?;
        Ok((pin, at))
    }
}

fn run_image_worker(input: Vec<u8>) -> Option<Vec<u8>> {
    hirsel_core_eval::validate::run_program(
        "hirsel.dev-history-image.v1",
        include_bytes!(concat!("../dev-history-image.", "ir")),
        include_bytes!(concat!("../dev-history-image.", "digest")),
        input,
    )
    .ok()
}

fn push_framed(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn push_boundary(out: &mut Vec<u8>, b: DeskBoundary) {
    match b {
        DeskBoundary::Latest => out.push(0),
        DeskBoundary::Version(branch, v) => {
            out.push(1);
            out.extend_from_slice(&branch.to_le_bytes());
            out.extend_from_slice(&v.to_le_bytes());
        }
        DeskBoundary::At(branch, ms) => {
            out.push(2);
            out.extend_from_slice(&branch.to_le_bytes());
            out.extend_from_slice(&ms.to_le_bytes());
        }
    }
}

fn resolve_desk_target(
    line: &[&Entry],
    target: DeskTarget,
) -> Result<(Arc<Image>, Option<Arc<Image>>), Refusal> {
    let mut input = vec![0u8];
    input.extend_from_slice(&(line.len() as u64).to_le_bytes());
    for entry in line {
        match entry {
            Entry::Image(img) => {
                input.push(0);
                input.extend_from_slice(&img.id.to_le_bytes());
                input.extend_from_slice(&img.head.to_le_bytes());
                input.extend_from_slice(&img.wall_ms.to_le_bytes());
            }
            Entry::Gap(gap) => {
                input.push(1);
                input.extend_from_slice(&gap.id.to_le_bytes());
                input.extend_from_slice(&0u64.to_le_bytes());
                input.extend_from_slice(&gap.wall_ms.to_le_bytes());
            }
        }
    }
    match target {
        DeskTarget::Latest => input.push(0),
        DeskTarget::Version(branch, v) => {
            input.push(1);
            input.extend_from_slice(&branch.to_le_bytes());
            input.extend_from_slice(&v.to_le_bytes());
        }
        DeskTarget::At(branch, ms) => {
            input.push(2);
            input.extend_from_slice(&branch.to_le_bytes());
            input.extend_from_slice(&ms.to_le_bytes());
        }
        DeskTarget::Diff(from, to) => {
            input.push(3);
            push_boundary(&mut input, from);
            push_boundary(&mut input, to);
        }
        DeskTarget::DiffLast => input.push(4),
        DeskTarget::DiffBase => input.push(5),
    }
    let reply = crate::eval::desk::run(input).map_err(|_| Refusal::Malformed)?;
    let (&status, rest) = reply.split_first().ok_or(Refusal::Malformed)?;
    if status == 1 {
        return Err(decode::<Refusal>(rest).unwrap_or(Refusal::Malformed));
    }
    if status != 0 || rest.len() < 9 {
        return Err(Refusal::Malformed);
    }
    let image_at = |raw: &[u8]| -> Result<Arc<Image>, Refusal> {
        let idx = usize::try_from(u64::from_le_bytes(raw.try_into().unwrap()))
            .map_err(|_| Refusal::Malformed)?;
        match line.get(idx) {
            Some(Entry::Image(img)) => Ok(Arc::clone(img)),
            _ => Err(Refusal::Malformed),
        }
    };
    let at = image_at(&rest[..8])?;
    let base = match (rest[8], rest.get(9..)) {
        (0, Some([])) => None,
        (1, Some(b)) if b.len() == 8 => Some(image_at(b)?),
        _ => return Err(Refusal::Malformed),
    };
    Ok((at, base))
}

fn answer_wire(image: &Image, frame: &[u8]) -> Vec<u8> {
    let mut input = vec![1u8];
    input.extend_from_slice(&image.source.store.0.to_le_bytes());
    input.extend_from_slice(&image.source.store.1.to_le_bytes());
    input.extend_from_slice(&image.head.to_le_bytes());
    input.extend_from_slice(&(image.collections.len() as u64).to_le_bytes());
    for c in &image.collections {
        push_framed(&mut input, c.name.as_bytes());
        push_framed(&mut input, &c.desk);
        input.extend_from_slice(&(c.blocks.len() as u64).to_le_bytes());
        for b in &c.blocks {
            push_framed(&mut input, &b.payload);
        }
    }
    push_framed(&mut input, frame);
    crate::eval::desk::run(input)
        .unwrap_or_else(|_| encode(&DeskReply::Refused(Refusal::Malformed)).unwrap_or_default())
}

fn wall_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}
