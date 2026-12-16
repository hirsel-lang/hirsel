//! One `HIRSEL_PLACES` attachment, shared by every designation of the run. Management
//! frames keep one request on the wire and are answered in order. Calls are numbered
//! `09`/`0a` issues, at most the installed window of them unanswered, each answered by its
//! own `80` frame in any order. A cancelled or locally expired call keeps its id, and its
//! place in the window, until that answer arrives.
//!
//! A `0c` link open is numbered like a call. Its `80` answer may carry one descriptor,
//! and the launcher's `81` offers of inbound links may too; every read takes descriptors,
//! and one on any other frame breaks the stream. On a split Hub pair the Runner relays
//! answers as bytes, so a Tier 1 carrier is claimed from the pair's relay instead.
use super::{Answer, Completion, REPLY_LIMIT, UNAVAILABLE};
use hirsel_core_ids::launch::exchange::{self, Exchange, LinkKind, LinkSource, Message};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    num::NonZeroU64,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    sync::{
        Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};

const BUSY: u8 = 10;
const DEADLINE: u8 = 20;
const IN_DOUBT: u8 = 24;

/// Who hears an answer: the issuing task's completion and its token.
pub(super) struct Waiter {
    pub(super) completion: Arc<Completion>,
    pub(super) token: u64,
}

impl Waiter {
    /// Whether the issuing task is still waiting for this answer.
    pub(super) fn is_armed(&self) -> bool {
        self.completion
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .is_some()
    }

    pub(super) fn finish(self, answer: Answer) {
        self.finish_carrying(answer, None);
    }

    /// Answer with the descriptor that rode on the answer; a waiter that stopped waiting
    /// closes it. Returns whether the answer was delivered to a live waiter.
    fn finish_carrying(self, answer: Answer, carried: Option<OwnedFd>) -> bool {
        let mut state = self
            .completion
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(outside) = state.0.take() {
            state.1 = Some(answer);
            *self
                .completion
                .1
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = carried;
            outside.complete(self.token);
            true
        } else {
            false
        }
    }
}

/// The source the launcher stamped on an offer.
#[derive(Clone, Copy)]
pub(super) enum Source {
    Hub,
    Child([u8; 41]),
    Host,
}

/// A Tier 0 token on an unaccepted offer. Dropping it before [`Self::claim`] notifies any
/// waiting opener (or records abandonment) so it hears `Gone` immediately.
pub(super) struct OfferedToken {
    token: Option<[u8; 16]>,
}

impl OfferedToken {
    pub(super) fn new(token: [u8; 16]) -> Self {
        Self { token: Some(token) }
    }

    pub(super) fn claim(mut self) -> [u8; 16] {
        #[expect(clippy::unwrap_used, reason = "claim consumes OfferedToken once")]
        self.token.take().unwrap()
    }
}

impl Drop for OfferedToken {
    fn drop(&mut self) {
        if let Some(token) = self.token.take() {
            super::carrier::abandon(token);
        }
    }
}

/// How an offered link reaches this run.
pub(super) enum Carried {
    Token(OfferedToken),
    Socket(OwnedFd),
}

/// An inbound link the launcher offered and no accept has taken yet.
pub(super) struct Offered {
    pub(super) kind: LinkKind,
    pub(super) registration: u64,
    pub(super) source: Source,
    pub(super) carried: Carried,
}

/// What an accept finds.
pub(super) enum Accepted {
    Offer(Offered),
    Closed,
    Parked,
    Busy,
}

/// One numbered call, from issue to its answer.
struct Flight {
    waiter: Option<Waiter>,
    end: Instant,
    /// Whether any byte of the issue may have reached the peer.
    sent: bool,
    /// A `0c`, whose answer `valid_link_reply` checks and which may carry a descriptor.
    link: bool,
}

struct Job {
    frame: Vec<u8>,
    waiter: Waiter,
}

struct State {
    open: bool,
    /// Unstarted stream held while dormant; promoted to reader/writer threads on
    /// first outbound traffic or inbound socket readiness.
    dormant: Option<UnixStream>,
    /// Framed numbered issues (with their id) and cancels, in write order.
    sending: VecDeque<(Option<NonZeroU64>, Vec<u8>)>,
    management: VecDeque<Job>,
    /// The management request on the wire.
    awaiting: Option<Job>,
    last_id: u64,
    flights: HashMap<u64, Flight>,
    /// Offers no accept has taken, oldest first, at most `SourceWindow::DEFAULT`.
    offers: VecDeque<Offered>,
    /// The one accept parked on an empty offer queue; it is woken, never handed one.
    acceptor: Option<Waiter>,
    last_offer: u64,
}

pub(super) struct Link {
    self_weak: Weak<Self>,
    watch_id: u64,
    state: Mutex<State>,
    ready: Condvar,
    window: usize,
    /// The split Hub pair whose relay holds this link's Tier 1 carriers.
    relay: Option<u64>,
}

static NEXT_WATCH_ID: AtomicU64 = AtomicU64::new(1);

/// A numbered issue before its id is minted: a call or a link open.
pub(super) struct Issue<'a> {
    pub(super) message: Message<'a>,
    pub(super) end: Instant,
}

impl Link {
    /// Take the stream: keep dormant on the shared watcher until outbound traffic
    /// or inbound socket readiness promotes it to dedicated reader/writer threads.
    pub(super) fn start(
        stream: UnixStream,
        window: exchange::SourceWindow,
        relay: Option<u64>,
    ) -> std::io::Result<Arc<Self>> {
        let watch_id = NEXT_WATCH_ID.fetch_add(1, Ordering::Relaxed);
        let fd = stream.as_raw_fd();
        let link = Arc::new_cyclic(|weak| Self {
            self_weak: weak.clone(),
            watch_id,
            state: Mutex::new(State {
                open: true,
                dormant: Some(stream),
                sending: VecDeque::new(),
                management: VecDeque::new(),
                awaiting: None,
                last_id: 0,
                flights: HashMap::new(),
                offers: VecDeque::new(),
                acceptor: None,
                last_offer: 0,
            }),
            ready: Condvar::new(),
            window: window.get() as usize,
            relay,
        });
        let weak = Arc::downgrade(&link);
        if crate::host::places_watch::register(watch_id, fd, move || {
            if let Some(link) = weak.upgrade() {
                link.activate_if_dormant();
            }
        }) {
            return Ok(link);
        }
        let stream = link
            .lock()
            .dormant
            .take()
            .ok_or_else(|| std::io::Error::other("dormant stream missing"))?;
        link.spawn_io(stream)?;
        Ok(link)
    }

    fn spawn_io(self: &Arc<Self>, stream: UnixStream) -> std::io::Result<()> {
        let reader = stream.try_clone()?;
        let writer = self.clone();
        std::thread::Builder::new()
            .name("hirsel-places".into())
            .spawn(move || writer.write_loop(stream))?;
        let routes = self.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("hirsel-places-read".into())
            .spawn(move || routes.read_loop(reader))
        {
            self.close();
            return Err(e);
        }
        Ok(())
    }

    fn activate_taken(&self, stream: UnixStream) {
        crate::host::places_watch::unregister(self.watch_id);
        let Some(link) = self.self_weak.upgrade() else {
            let _ = stream.shutdown(std::net::Shutdown::Both);
            return;
        };
        if link.spawn_io(stream).is_err() {
            link.close();
        }
    }

    fn activate_if_dormant(self: &Arc<Self>) {
        let dormant = {
            let mut state = self.lock();
            if !state.open {
                None
            } else {
                state.dormant.take()
            }
        };
        if let Some(stream) = dormant {
            if self.spawn_io(stream).is_err() {
                self.close();
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue a management request, answered after every earlier one.
    pub(super) fn manage(&self, frame: Vec<u8>, waiter: Waiter) -> Result<(), u8> {
        let dormant = {
            let mut state = self.lock();
            if !state.open {
                return Err(UNAVAILABLE);
            }
            state.management.push_back(Job { frame, waiter });
            self.ready.notify_all();
            state.dormant.take()
        };
        if let Some(stream) = dormant {
            self.activate_taken(stream);
        }
        Ok(())
    }

    /// Withdraw an unsent management request whose caller stopped waiting. A request
    /// already on the wire (`awaiting`) stays there until its reply drains so management
    /// framing stays ordered.
    pub(super) fn cancel_management(&self, completion: &Arc<Completion>) {
        let mut state = self.lock();
        state
            .management
            .retain(|job| !Arc::ptr_eq(&job.waiter.completion, completion));
    }

    /// Mint the next id and queue the issue, or refuse it without writing anything.
    pub(super) fn issue(&self, issue: Issue<'_>, waiter: Waiter) -> Result<NonZeroU64, u8> {
        let mut state = self.lock();
        if !state.open {
            return Err(UNAVAILABLE);
        }
        if state.flights.len() >= self.window {
            return Err(BUSY);
        }
        let id = state
            .last_id
            .checked_add(1)
            .and_then(NonZeroU64::new)
            .ok_or(UNAVAILABLE)?;
        let link = matches!(issue.message, Message::Link { .. });
        let frame = Exchange {
            id,
            message: issue.message,
        }
        .encode()
        .ok_or(22u8)?;
        state.last_id = id.get();
        state.flights.insert(
            id.get(),
            Flight {
                waiter: Some(waiter),
                end: issue.end,
                sent: false,
                link,
            },
        );
        if link && let Some(pair) = self.relay {
            super::carrier::relay_expect(pair, id.get());
        }
        state.sending.push_back((Some(id), frame));
        self.ready.notify_all();
        let dormant = state.dormant.take();
        drop(state);
        if let Some(stream) = dormant {
            self.activate_taken(stream);
        }
        Ok(id)
    }

    /// The caller stopped waiting. An unsent issue is withdrawn; a sent one is cancelled
    /// and keeps its window place until its answer.
    pub(super) fn cancel(&self, id: NonZeroU64) {
        let mut state = self.lock();
        let Some(flight) = state.flights.get_mut(&id.get()) else {
            return;
        };
        flight.waiter = None;
        if flight.link
            && let Some(pair) = self.relay
        {
            super::carrier::relay_release(pair, Some(id.get()));
        }
        if !flight.sent {
            state.flights.remove(&id.get());
            state.sending.retain(|(issued, _)| *issued != Some(id));
            return;
        }
        if !state.open {
            return;
        }
        #[expect(clippy::unwrap_used, reason = "a cancel is a canonical frame")]
        let frame = Exchange {
            id,
            message: Message::Cancel,
        }
        .encode()
        .unwrap();
        state.sending.push_front((None, frame));
        self.ready.notify_all();
    }

    /// Take the oldest offer, or park `waiter` until one arrives: `Busy` while another
    /// accept waits, `Closed` once the stream is gone.
    pub(super) fn accept(&self, waiter: impl FnOnce() -> Waiter) -> Accepted {
        let mut state = self.lock();
        if let Some(offer) = state.offers.pop_front() {
            return Accepted::Offer(offer);
        }
        if !state.open {
            return Accepted::Closed;
        }
        if state.acceptor.is_some() {
            return Accepted::Busy;
        }
        state.acceptor = Some(waiter());
        Accepted::Parked
    }

    /// The accept parked on `completion` stopped waiting.
    pub(super) fn unpark_accept(&self, completion: &Arc<Completion>) {
        let mut state = self.lock();
        if state
            .acceptor
            .as_ref()
            .is_some_and(|w| Arc::ptr_eq(&w.completion, completion))
        {
            state.acceptor = None;
        }
    }

    /// Answer every waiter whose cutoff passed: `Deadline` when its issue never left or
    /// is a link open, which has no effect, and `InDoubt` when a call may have left.
    fn sweep(state: &mut State, now: Instant, relay: Option<u64>) {
        let mut unsent = Vec::new();
        for (&id, flight) in &mut state.flights {
            if flight.end > now {
                continue;
            }
            if let Some(waiter) = flight.waiter.take() {
                if flight.sent && !flight.link {
                    waiter.finish((IN_DOUBT, Vec::new()));
                } else {
                    unsent.push(id);
                    waiter.finish((DEADLINE, Vec::new()));
                }
            }
        }
        for id in unsent {
            if let Some(flight) = state.flights.remove(&id)
                && flight.link
                && let Some(pair) = relay
            {
                super::carrier::relay_release(pair, Some(id));
            }
            state
                .sending
                .retain(|(issued, _)| issued.is_none_or(|i| i.get() != id));
        }
    }

    fn next_frame(&self) -> Option<Vec<u8>> {
        let mut state = self.lock();
        loop {
            if !state.open {
                return None;
            }
            let now = Instant::now();
            Self::sweep(&mut state, now, self.relay);
            if let Some((id, frame)) = state.sending.pop_front() {
                if let Some(flight) = id.and_then(|id| state.flights.get_mut(&id.get())) {
                    flight.sent = true;
                }
                return Some(frame);
            }
            if state.awaiting.is_none() {
                while let Some(job) = state.management.pop_front() {
                    if !job.waiter.is_armed() {
                        continue;
                    }
                    let mut frame = Vec::with_capacity(8 + job.frame.len());
                    frame.extend((job.frame.len() as u64).to_le_bytes());
                    frame.extend_from_slice(&job.frame);
                    state.awaiting = Some(job);
                    return Some(frame);
                }
            }
            let next = state
                .flights
                .values()
                .filter(|f| f.waiter.is_some())
                .map(|f| f.end)
                .min();
            state = match next {
                Some(end) => {
                    self.ready
                        .wait_timeout(state, end.saturating_duration_since(now))
                        .unwrap_or_else(PoisonError::into_inner)
                        .0
                }
                None => self
                    .ready
                    .wait(state)
                    .unwrap_or_else(PoisonError::into_inner),
            };
        }
    }

    fn write_loop(&self, mut stream: UnixStream) {
        while let Some(frame) = self.next_frame() {
            if stream.write_all(&frame).is_err() {
                break;
            }
        }
        self.close();
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }

    fn read_loop(&self, stream: UnixStream) {
        let mut reader = Rights {
            stream,
            fds: Vec::new(),
        };
        while self.read_one(&mut reader).is_some() {}
        self.close();
        let _ = reader.stream.shutdown(std::net::Shutdown::Both);
    }

    /// One frame and the descriptors that rode on it. None breaks the stream.
    fn read_one(&self, reader: &mut Rights) -> Option<()> {
        let mut word = [0; 8];
        reader.read_exact(&mut word)?;
        let len = u64::from_le_bytes(word);
        if len == 0 || len > REPLY_LIMIT {
            return None;
        }
        let mut op = [0];
        reader.read_exact(&mut op)?;
        if matches!(op[0], exchange::ANSWER | exchange::OFFER)
            && exchange::max_body(op[0]).is_some_and(|max| len > max as u64)
        {
            return None;
        }
        let mut body = vec![0; len as usize];
        body[0] = op[0];
        reader.read_exact(&mut body[1..])?;
        let mut fds = std::mem::take(&mut reader.fds);
        if fds.len() > 1 {
            return None;
        }
        let fd = fds.pop();
        match op[0] {
            exchange::ANSWER => {
                let Some(Exchange {
                    id,
                    message: Message::Answer(reply),
                }) = Exchange::decode(&body)
                else {
                    return None;
                };
                self.answered(id, reply, fd)
            }
            exchange::OFFER => {
                let Some(Exchange {
                    id,
                    message:
                        Message::Offer {
                            kind,
                            carrier,
                            registration,
                            source,
                        },
                }) = Exchange::decode(&body)
                else {
                    return None;
                };
                let carried = match (carrier, fd) {
                    (exchange::Carrier::Tier0(token), None) => {
                        Carried::Token(OfferedToken::new(token))
                    }
                    (exchange::Carrier::Tier1, Some(fd)) => Carried::Socket(fd),
                    _ => return None,
                };
                let source = match source {
                    LinkSource::Hub => Source::Hub,
                    LinkSource::Child(birth) => Source::Child(*birth),
                    LinkSource::Host => Source::Host,
                };
                self.offered(
                    id,
                    Offered {
                        kind,
                        registration,
                        source,
                        carried,
                    },
                )
            }
            _ if fd.is_some() => None,
            _ => self.managed(body),
        }
    }

    /// Queue an offer for the next accept. Offer ids rise; an offer past the queue bound
    /// is dropped outside the lock, closing its carrier or abandoning its Tier 0 token.
    fn offered(&self, id: NonZeroU64, offer: Offered) -> Option<()> {
        let mut dropped = None;
        {
            let mut state = self.lock();
            if id.get() <= state.last_offer {
                return None;
            }
            state.last_offer = id.get();
            if state.offers.len() < exchange::SourceWindow::DEFAULT.get() as usize {
                state.offers.push_back(offer);
                if let Some(acceptor) = state.acceptor.take() {
                    acceptor.finish((0, Vec::new()));
                }
            } else {
                dropped = Some(offer);
            }
        }
        drop(dropped);
        Some(())
    }

    /// Route answer `id`. An answer to an id that is not in flight, or to an issue that
    /// never left, breaks the stream; a refused entry stays for `close` to answer under the
    /// same lock that stops the writer. A link answer must be `valid_link_reply` and carry
    /// one descriptor exactly when it is Tier 1; any other answer carries none.
    fn answered(&self, id: NonZeroU64, reply: &[u8], fd: Option<OwnedFd>) -> Option<()> {
        let abandoned = {
            let mut state = self.lock();
            let flight = state.flights.get(&id.get())?;
            if !flight.sent {
                return None;
            }
            let tier1 = matches!(reply, [0, 2, ..]);
            if flight.link && !exchange::valid_link_reply(reply) || !flight.link && fd.is_some() {
                return None;
            }
            let fd = match self.relay {
                Some(pair) if flight.link => {
                    if fd.is_some() {
                        return None;
                    }
                    let claimed = super::carrier::relay_claim(pair, id.get());
                    match (claimed, reply) {
                        (Some((parked, fd)), [0, 2, registration @ ..])
                            if registration == parked.to_le_bytes() =>
                        {
                            Some(fd)
                        }
                        // A carrier for a cancelled flight closes; a live waiter must get one.
                        _ if tier1 && flight.waiter.is_some() => return None,
                        _ => None,
                    }
                }
                _ if flight.link && tier1 != fd.is_some() => return None,
                _ => fd,
            };
            let flight = state.flights.remove(&id.get())?;
            let delivered = flight
                .waiter
                .is_some_and(|w| w.finish_carrying((reply[0], reply[1..].to_vec()), fd));
            if flight.link
                && !delivered
                && let [0, 1, rest @ ..] = reply
                && rest.len() == 24
            {
                rest[8..].try_into().ok()
            } else {
                None
            }
        };
        if let Some(token) = abandoned {
            super::carrier::abandon(token);
        }
        Some(())
    }

    /// A malformed reply breaks the stream and leaves its job for `close`.
    fn managed(&self, mut reply: Vec<u8>) -> Option<()> {
        let mut state = self.lock();
        let request = state.awaiting.as_ref()?.frame.first().copied();
        let tag = reply.remove(0);
        if !super::valid_management_reply(request, tag, &reply) {
            return None;
        }
        let job = state.awaiting.take()?;
        job.waiter.finish((tag, reply));
        self.ready.notify_all();
        Some(())
    }

    /// A guarded intent handed to the writer may already have committed.
    pub(super) fn close(&self) {
        let dormant = {
            let mut state = self.lock();
            state.open = false;
            let dormant = state.dormant.take();
            if let Some(pair) = self.relay {
                super::carrier::relay_release(pair, None);
            }
            state.sending.clear();
            if let Some(acceptor) = state.acceptor.take() {
                acceptor.finish((0, Vec::new()));
            }
            if let Some(job) = state.awaiting.take() {
                let tag = match job.frame.first() {
                    Some(&op) if super::guarded_intent(op) => super::INTENT_IN_DOUBT,
                    _ => UNAVAILABLE,
                };
                job.waiter.finish((tag, Vec::new()));
            }
            for job in state.management.drain(..) {
                job.waiter.finish((UNAVAILABLE, Vec::new()));
            }
            for (_, flight) in state.flights.drain() {
                if let Some(waiter) = flight.waiter {
                    let tag = if flight.sent && !flight.link {
                        IN_DOUBT
                    } else {
                        UNAVAILABLE
                    };
                    waiter.finish((tag, Vec::new()));
                }
            }
            self.ready.notify_all();
            dormant
        };
        if let Some(stream) = dormant {
            crate::host::places_watch::unregister(self.watch_id);
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        if let Some(stream) = self
            .state
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner)
            .dormant
            .take()
        {
            crate::host::places_watch::unregister(self.watch_id);
            let _ = stream.shutdown(std::net::Shutdown::Both);
        }
    }
}

/// The read half of a stream: bytes through `recvmsg`, gathering every descriptor that
/// rides on them until the frame they belong to is complete.
pub(super) struct Rights {
    pub(super) stream: UnixStream,
    pub(super) fds: Vec<OwnedFd>,
}

impl Rights {
    pub(super) fn read_exact(&mut self, mut buf: &mut [u8]) -> Option<()> {
        while !buf.is_empty() {
            let n = self.receive(buf)?;
            buf = &mut buf[n..];
        }
        Some(())
    }

    /// One read and its descriptors. End of stream, an error, a truncated control
    /// message or a second descriptor on one frame all break the stream.
    pub(super) fn receive(&mut self, buf: &mut [u8]) -> Option<usize> {
        crate::host::link_rights::receive(&self.stream, buf, &mut self.fds)
    }
}
