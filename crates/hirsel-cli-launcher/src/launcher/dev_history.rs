use super::*;
use std::sync::{
    Condvar, Mutex,
    atomic::{AtomicU64, Ordering::Relaxed},
};

#[path = "dev_history_wire.rs"]
mod wire;
pub use wire::Receipt;
use wire::{Op, Response};

const SERIAL: u64 = 1;
const MAX_CHUNK: u64 = 65536;
pub(in crate::launcher) const MAX_RESPONSE: usize = MAX_CHUNK as usize + 53;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope {
    pub session: u64,
    pub member: u64,
    pub epoch: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub scope: Scope,
    pub store: (u64, u64),
    pub open: u64,
}

pub struct Frame<'a> {
    pub first: u64,
    pub last: u64,
    pub total: u64,
    pub offset: u64,
    pub data: &'a [u8],
}

pub trait Ledger: Send + Sync {
    fn scope(&self, member: &str, store: (u64, u64)) -> Option<Scope>;
    fn frame(&self, source: Source, frame: Frame<'_>, budget: &Budget);
    fn gap(&self, source: Source);
    fn closed(&self, source: Source);
}

struct Account {
    limit: u64,
    used: AtomicU64,
    peak: AtomicU64,
    next_open: AtomicU64,
    routes: Mutex<Vec<(u64, Option<Instant>)>>,
    synced: Condvar,
}

#[derive(Clone)]
pub struct Budget(Arc<Account>);

#[must_use]
pub struct Charge {
    budget: Budget,
    bytes: u64,
}

impl Drop for Charge {
    fn drop(&mut self) {
        self.budget.0.used.fetch_sub(self.bytes, Relaxed);
    }
}

impl Budget {
    pub fn used(&self) -> u64 {
        self.0.used.load(Relaxed)
    }

    pub fn peak(&self) -> u64 {
        self.0.peak.load(Relaxed)
    }

    pub fn reserve(&self, bytes: u64) -> Option<Charge> {
        let old = self
            .0
            .used
            .try_update(Relaxed, Relaxed, |n| {
                n.checked_add(bytes).filter(|sum| *sum <= self.0.limit)
            })
            .ok()?;
        self.0.peak.fetch_max(old + bytes, Relaxed);
        Some(Charge {
            budget: self.clone(),
            bytes,
        })
    }

    pub fn synced(&self, since: Instant, deadline: Instant) -> bool {
        let mut routes = self.0.routes.lock().unwrap_or_else(|p| p.into_inner());
        while !routes
            .iter()
            .all(|(_, at)| at.is_some_and(|at| at >= since))
        {
            let Some(wait) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            routes = self
                .0
                .synced
                .wait_timeout(routes, wait)
                .unwrap_or_else(|p| p.into_inner())
                .0;
        }
        true
    }

    fn mark(&self, open: u64, at: Option<Instant>) {
        let mut routes = self.0.routes.lock().unwrap_or_else(|p| p.into_inner());
        match routes.iter_mut().find(|(o, _)| *o == open) {
            Some(entry) => entry.1 = at,
            None => routes.push((open, at)),
        }
        self.0.synced.notify_all();
    }

    fn unmark(&self, open: u64) {
        let mut routes = self.0.routes.lock().unwrap_or_else(|p| p.into_inner());
        routes.retain(|(o, _)| *o != open);
        self.0.synced.notify_all();
    }
}

#[derive(Clone)]
pub struct History {
    budget: Budget,
    ledger: Arc<dyn Ledger>,
}

pub(super) fn allowed(timing: DevTiming, recording: bool) -> io::Result<()> {
    if timing.desk_timeline_bytes != 0
        && (recording || crate::operator_cli::store_process::is_recording_or_replaying())
    {
        return Err(io::Error::other(
            "dev history cannot record or replay a tape",
        ));
    }
    Ok(())
}

impl History {
    pub fn new(timeline_bytes: u64, ledger: Arc<dyn Ledger>) -> Option<Self> {
        let base = (size_of::<Account>() + 2 * size_of::<usize>()) as u64;
        if timeline_bytes < base || crate::operator_cli::store_process::is_recording_or_replaying()
        {
            return None;
        }
        Some(Self {
            budget: Budget(Arc::new(Account {
                limit: timeline_bytes,
                used: AtomicU64::new(base),
                peak: AtomicU64::new(base),
                next_open: AtomicU64::new(1),
                routes: Mutex::default(),
                synced: Condvar::new(),
            })),
            ledger,
        })
    }

    pub fn budget(&self) -> &Budget {
        &self.budget
    }

    pub(super) fn open(
        &self,
        member: &str,
        ready: &PlaceReady,
        timing: DevTiming,
    ) -> Option<Box<Route>> {
        self.allocate(member, ready, timing, 0)
    }

    pub(super) fn catalogued(
        &self,
        member: &str,
        ready: &PlaceReady,
        timing: DevTiming,
    ) -> Option<Box<Route>> {
        let envelopes =
            4 * (size_of::<HostReply>() + size_of::<ChildNotice>() + size_of::<Event>());
        self.allocate(member, ready, timing, (envelopes + member.len()) as u64)
    }

    fn allocate(
        &self,
        member: &str,
        ready: &PlaceReady,
        timing: DevTiming,
        envelopes: u64,
    ) -> Option<Box<Route>> {
        let account = &self.budget.0;
        if account.limit != timing.desk_timeline_bytes || ready.version == 0 {
            return None;
        }
        let store = (ready.store_hi, ready.store_lo);
        let scope = self.ledger.scope(member, store)?;
        if scope.session == 0 || scope.member == 0 || scope.epoch == 0 {
            return None;
        }
        let open = account
            .next_open
            .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
            .ok()?;
        let available = account.limit - self.budget.used();
        // One in-flight exchange. Include framing, old and grown connection buffers,
        // frame extraction and decode while the remote still owns the sealed bytes.
        let fixed = envelopes + size_of::<Route>() as u64 + 8 * 96;
        let chunk = MAX_CHUNK.min(available.checked_sub(fixed)? / 64);
        let transport = fixed + 8 * chunk;
        let grant = (available - transport) / 2;
        if grant == 0 || chunk == 0 {
            return None;
        }
        let charge = self.budget.reserve(transport + grant)?;
        self.budget.mark(open, None);
        Some(Box::new(Route {
            ledger: self.ledger.clone(),
            source: Source { scope, store, open },
            activation: ready.version,
            staged: None,
            ask: 0,
            grant,
            charge,
            chunk,
            prefix: Prefix::default(),
            through: 0,
            next: Op::Grant,
            pending: None,
            timeout: timing.ready,
            checking_close: false,
            poll: timing.poll,
            due: Instant::now(),
            draining: false,
            sealed: false,
        }))
    }
}

#[derive(Default)]
struct Prefix {
    first: u64,
    last: u64,
    total: u64,
    offset: u64,
}

pub(super) struct Route {
    ledger: Arc<dyn Ledger>,
    source: Source,
    activation: u64,
    staged: Option<u64>,
    ask: u64,
    grant: u64,
    charge: Charge,
    chunk: u64,
    prefix: Prefix,
    through: u64,
    next: Op,
    pending: Option<(Op, Instant)>,
    timeout: Duration,
    checking_close: bool,
    poll: Duration,
    due: Instant,
    draining: bool,
    sealed: bool,
}

impl Route {
    fn fetch_size(&self) -> u64 {
        self.chunk.min(self.prefix.total - self.prefix.offset)
    }

    pub(super) fn issue(&mut self) -> Option<HostCommand> {
        let now = Instant::now();
        if self.sealed || now < self.due {
            return None;
        }
        if let Some((op, sent)) = self.pending {
            if now.duration_since(sent) < self.timeout
                || !matches!(op, Op::Grant | Op::Ack | Op::Close)
            {
                return None;
            }
            self.checking_close = op == Op::Close;
            self.next = Op::Status;
        }
        self.ask = self.ask.checked_add(1)?;
        self.pending = Some((self.next, now));
        Some(self.command(self.next))
    }

    pub(super) fn replacement(&mut self, reply: &HostReply) {
        match reply {
            HostReply::Staged(version, _) => self.staged = Some(*version),
            HostReply::Published => {
                if let Some(version) = self.staged.take() {
                    self.activation = version;
                }
            }
            _ => {}
        }
    }

    pub(super) fn drain(&mut self) {
        self.draining = true;
        self.due = Instant::now();
    }

    pub(super) fn teardown(&mut self) {
        if !self.sealed {
            self.sealed = true;
            self.charge.budget.unmark(self.source.open);
            self.charge.bytes -= self.grant;
            self.charge.budget.0.used.fetch_sub(self.grant, Relaxed);
            self.ledger.closed(self.source);
        }
    }

    pub(super) fn released(&self) -> bool {
        self.sealed
    }

    pub(super) fn answer(&mut self, ask: u64, body: &[u8]) {
        if self.sealed || self.ask != ask {
            return;
        }
        let Some((op, sent)) = self.pending else {
            return;
        };
        let Ok(reply) = Response::read(body) else {
            return;
        };
        let bound = reply.open == self.source.open && reply.serial == SERIAL;
        if reply.status != 0 {
            if !bound && (reply.open != 0 || reply.serial != 0) {
                return;
            }
            if bound && reply.status == 9 && op != Op::Close {
                self.ledger.gap(self.source);
                self.draining = true;
            }
            self.pending = None;
            self.next = if self.draining { Op::Close } else { Op::Status };
            self.due = Instant::now() + self.poll;
            return;
        }
        if !bound {
            return;
        }
        if op == Op::Close || self.checking_close {
            if reply.grant == 0 && reply.total == 0 && reply.data.is_empty() {
                self.teardown();
            } else if self.checking_close && reply.grant == self.grant {
                self.checking_close = false;
                self.pending = None;
                self.next = Op::Close;
            }
            return;
        }
        if reply.grant != self.grant || reply.total > self.grant {
            return;
        }
        if op == Op::Status && self.prefix.total != 0 {
            if !reply.data.is_empty() {
                return;
            }
            if reply.first == self.prefix.first
                && reply.last >= self.prefix.last
                && reply.total >= self.prefix.total
            {
                self.next = if self.prefix.offset == self.prefix.total {
                    Op::Ack
                } else {
                    Op::Fetch
                };
                self.pending = None;
                return;
            }
            if self.prefix.offset != self.prefix.total
                || (reply.total != 0 && reply.first <= self.prefix.last)
            {
                return;
            }
            self.through = self.prefix.last;
            self.prefix = Prefix::default();
        }
        if op == Op::Fetch {
            let prefix = &self.prefix;
            let n = reply.data.len() as u64;
            if reply.first != prefix.first
                || reply.last < prefix.last
                || reply.total < prefix.total
                || n == 0
                || n > self.fetch_size()
            {
                return;
            }
            self.ledger.frame(
                self.source,
                Frame {
                    first: prefix.first,
                    last: prefix.last,
                    total: prefix.total,
                    offset: prefix.offset,
                    data: reply.data,
                },
                &self.charge.budget,
            );
            self.prefix.offset += n;
            self.next = if self.prefix.offset == self.prefix.total {
                Op::Ack
            } else {
                Op::Fetch
            };
        } else if !reply.data.is_empty() {
            return;
        } else if op == Op::Ack {
            self.through = self.prefix.last;
            self.prefix = Prefix::default();
            self.next = if self.draining { Op::Close } else { Op::Status };
        } else if reply.total != 0 {
            if reply.first <= self.through || reply.last < reply.first {
                return;
            }
            self.prefix = Prefix {
                first: reply.first,
                last: reply.last,
                total: reply.total,
                offset: 0,
            };
            self.next = Op::Fetch;
        } else if self.draining && op == Op::Status {
            self.charge.budget.mark(self.source.open, Some(sent));
            self.next = Op::Close;
        } else {
            self.charge.budget.mark(self.source.open, Some(sent));
            self.next = Op::Status;
            if !self.draining {
                self.due = Instant::now() + self.poll;
            }
        }
        self.pending = None;
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        self.charge.budget.unmark(self.source.open);
        // Loss of the endpoint is not proof that the writer has freed its grant.
        if !self.sealed && self.ask != 0 {
            self.charge.bytes -= self.grant;
        }
    }
}
