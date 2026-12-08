//! One `HIRSEL_PLACES` attachment, shared by every designation of the run. Management
//! frames keep one request on the wire and are answered in order. Calls are numbered
//! `09`/`0a` issues, at most the installed window of them unanswered, each answered by its
//! own `80` frame in any order. A cancelled or locally expired call keeps its id, and its
//! place in the window, until that answer arrives.
use super::{Answer, Completion, REPLY_LIMIT, UNAVAILABLE};
use hirsel_core_ids::launch::exchange::{self, Exchange, Message};
use std::{
    collections::{HashMap, VecDeque},
    io::{Read, Write},
    num::NonZeroU64,
    os::unix::net::UnixStream,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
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
    fn finish(self, answer: Answer) {
        let mut state = self
            .completion
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(outside) = state.0.take() {
            state.1 = Some(answer);
            outside.complete(self.token);
        }
    }
}

/// One numbered call, from issue to its answer.
struct Flight {
    waiter: Option<Waiter>,
    end: Instant,
    /// Whether any byte of the issue may have reached the peer.
    sent: bool,
}

struct Job {
    frame: Vec<u8>,
    waiter: Waiter,
}

struct State {
    open: bool,
    /// Framed numbered issues (with their id) and cancels, in write order.
    sending: VecDeque<(Option<NonZeroU64>, Vec<u8>)>,
    management: VecDeque<Job>,
    /// The management request on the wire.
    awaiting: Option<Job>,
    last_id: u64,
    flights: HashMap<u64, Flight>,
}

pub(super) struct Link {
    state: Mutex<State>,
    ready: Condvar,
    window: usize,
}

/// A numbered issue before its id is minted.
pub(super) struct Issue<'a> {
    pub(super) slot: u64,
    pub(super) timeout_ms: u32,
    pub(super) target: exchange::Target<'a>,
    pub(super) argument: &'a [u8],
    pub(super) end: Instant,
}

impl Link {
    /// Take the stream: one thread writes, one reads and routes answers.
    pub(super) fn start(
        stream: UnixStream,
        window: exchange::SourceWindow,
    ) -> std::io::Result<Arc<Self>> {
        let reader = stream.try_clone()?;
        let link = Arc::new(Self {
            state: Mutex::new(State {
                open: true,
                sending: VecDeque::new(),
                management: VecDeque::new(),
                awaiting: None,
                last_id: 0,
                flights: HashMap::new(),
            }),
            ready: Condvar::new(),
            window: window.get() as usize,
        });
        let writer = link.clone();
        std::thread::Builder::new()
            .name("hirsel-places".into())
            .spawn(move || writer.write_loop(stream))?;
        let routes = link.clone();
        if let Err(e) = std::thread::Builder::new()
            .name("hirsel-places-read".into())
            .spawn(move || routes.read_loop(reader))
        {
            link.close();
            return Err(e);
        }
        Ok(link)
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Queue a management request, answered after every earlier one.
    pub(super) fn manage(&self, frame: Vec<u8>, waiter: Waiter) -> Result<(), u8> {
        let mut state = self.lock();
        if !state.open {
            return Err(UNAVAILABLE);
        }
        state.management.push_back(Job { frame, waiter });
        self.ready.notify_all();
        Ok(())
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
        let frame = Exchange {
            id,
            message: Message::Issue {
                slot: issue.slot,
                timeout_ms: issue.timeout_ms,
                target: issue.target,
                argument: issue.argument,
            },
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
            },
        );
        state.sending.push_back((Some(id), frame));
        self.ready.notify_all();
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

    /// Answer every waiter whose cutoff passed: `Deadline` when its issue never left,
    /// `InDoubt` when it may have.
    fn sweep(state: &mut State, now: Instant) {
        let mut unsent = Vec::new();
        for (&id, flight) in &mut state.flights {
            if flight.end > now {
                continue;
            }
            if let Some(waiter) = flight.waiter.take() {
                if flight.sent {
                    waiter.finish((IN_DOUBT, Vec::new()));
                } else {
                    unsent.push(id);
                    waiter.finish((DEADLINE, Vec::new()));
                }
            }
        }
        for id in unsent {
            state.flights.remove(&id);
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
            Self::sweep(&mut state, now);
            if let Some((id, frame)) = state.sending.pop_front() {
                if let Some(flight) = id.and_then(|id| state.flights.get_mut(&id.get())) {
                    flight.sent = true;
                }
                return Some(frame);
            }
            if state.awaiting.is_none()
                && let Some(job) = state.management.pop_front()
            {
                let mut frame = Vec::with_capacity(8 + job.frame.len());
                frame.extend((job.frame.len() as u64).to_le_bytes());
                frame.extend_from_slice(&job.frame);
                state.awaiting = Some(job);
                return Some(frame);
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

    fn read_loop(&self, mut stream: UnixStream) {
        while self.read_one(&mut stream).is_ok() {}
        self.close();
        let _ = stream.shutdown(std::net::Shutdown::Both);
    }

    fn read_one(&self, stream: &mut UnixStream) -> std::io::Result<()> {
        let bad = || std::io::Error::from(std::io::ErrorKind::InvalidData);
        let mut word = [0; 8];
        stream.read_exact(&mut word)?;
        let len = u64::from_le_bytes(word);
        if len == 0 || len > REPLY_LIMIT {
            return Err(bad());
        }
        let mut op = [0];
        stream.read_exact(&mut op)?;
        if op[0] == exchange::ANSWER
            && exchange::max_body(op[0]).is_some_and(|max| len > max as u64)
        {
            return Err(bad());
        }
        let mut body = vec![0; len as usize];
        body[0] = op[0];
        stream.read_exact(&mut body[1..])?;
        if op[0] == exchange::ANSWER {
            let Some(Exchange {
                id,
                message: Message::Answer(reply),
            }) = Exchange::decode(&body)
            else {
                return Err(bad());
            };
            self.answered(id, reply).ok_or_else(bad)
        } else {
            self.managed(body).ok_or_else(bad)
        }
    }

    /// Route answer `id`. An answer to an id that is not in flight, or to an issue that
    /// never left, breaks the stream; a refused entry stays for `close` to answer under the
    /// same lock that stops the writer.
    fn answered(&self, id: NonZeroU64, reply: &[u8]) -> Option<()> {
        let mut state = self.lock();
        if !state.flights.get(&id.get())?.sent {
            return None;
        }
        let flight = state.flights.remove(&id.get())?;
        if let Some(waiter) = flight.waiter {
            waiter.finish((reply[0], reply[1..].to_vec()));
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

    /// The stream is gone: management waiters hear `Unavailable`, a call that never left
    /// hears `Unavailable` and one that may have left hears `InDoubt`.
    pub(super) fn close(&self) {
        let mut state = self.lock();
        state.open = false;
        state.sending.clear();
        let jobs: Vec<Job> = state
            .awaiting
            .take()
            .into_iter()
            .chain(state.management.drain(..))
            .collect();
        for job in jobs {
            job.waiter.finish((UNAVAILABLE, Vec::new()));
        }
        for (_, flight) in state.flights.drain() {
            if let Some(waiter) = flight.waiter {
                let tag = if flight.sent { IN_DOUBT } else { UNAVAILABLE };
                waiter.finish((tag, Vec::new()));
            }
        }
        self.ready.notify_all();
    }
}
