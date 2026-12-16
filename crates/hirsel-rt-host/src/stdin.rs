//! Direct non-blocking stdin reads with a poll/staging helper fallback. A
//! pending read never borrows bytes from a task's stack across suspension.
#[path = "stdin_direct.rs"]
mod direct;

use crate::{entry, provider::*};
#[cfg(feature = "unit-check")]
pub use direct::stats;
use direct::{DirectRead, ReadMode, classify, read_regular_file, try_direct_nonblock};
use hirsel_rt_kernel::tasks::Outside;
use hirsel_rt_kernel::{
    Context,
    host::sys::{self, Notice},
    provider::*,
};
use std::{
    collections::VecDeque,
    io,
    os::fd::{AsRawFd, OwnedFd, RawFd},
    ptr,
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
    },
};
use zeroize::{Zeroize, Zeroizing};

pub(crate) type Until = Option<(Provider, u64, u64)>;
const CHUNK: usize = 64 * 1024;

pub struct Stream {
    // Retain startup errors, including a closed fd 0, for the first read.
    input: Result<Arc<OwnedFd>, u32>,
    mode: Arc<AtomicU8>,
    #[cfg(feature = "unit-check")]
    stats: Arc<stats::Counters>,
    helper_started: AtomicBool,
    helper: Mutex<Option<hirsel_rt_kernel::installed::Installed<Reader>>>,
    // Taken at the run's first secret read, given back at the run's end.
    secret_terminal: Mutex<Option<SecretTerminal>>,
}

/// The first parked or secret read starts this worker. Its owner closes the
/// queue on run teardown, after any pending secret read has restored the terminal.
struct Reader(Arc<Helper>);

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.changed();
    }
}

struct Helper {
    changed: Notice,
    work: Condvar,
    mode: Arc<AtomicU8>,
    #[cfg(feature = "unit-check")]
    stats: Arc<stats::Counters>,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    closed: bool,
    // The helper is reading for the head of `pending`, outside the lock.
    reading: bool,
    pending: VecDeque<Pending>,
    fragment: Option<Fragment>,
    // Monotonic timestamp when poll() saw input readable for a direct-mode waiter.
    ready_at: Option<u64>,
    // Reused staging buffer for buffered reads; zeroed while idle and wiped on drop.
    staging: Zeroizing<Vec<u8>>,
}

struct Pending {
    token: u64,
    spare: usize,
    /// A secret read owns its editor and wipes it when it leaves the queue.
    secret: Option<crate::stdin_secret::Editor>,
    outside: Outside,
}

struct Fragment {
    owner: u64,
    at: u64,
    // Every read is wiped when consumed or dropped; a secret line must be.
    result: Result<Zeroizing<Vec<u8>>, u32>,
    len: usize,
    offset: usize,
    secret: bool,
}

/// `stdin.read_secret`'s failures, as the helper decides them.
pub(crate) const NOT_TERMINAL: u8 = 1;
pub(crate) const BUSY: u8 = 2;

impl Stream {
    pub fn new(input: io::Result<OwnedFd>) -> Self {
        let input = input.map(Arc::new).map_err(errno);
        let mode = input
            .as_ref()
            .map_or(ReadMode::Buffered, |fd| classify(fd.as_raw_fd()));
        Self::with_mode(input, mode)
    }

    fn with_mode(input: Result<Arc<OwnedFd>, u32>, mode: ReadMode) -> Self {
        Self {
            input,
            mode: Arc::new(AtomicU8::new(mode as u8)),
            #[cfg(feature = "unit-check")]
            stats: Arc::new(stats::Counters::default()),
            helper_started: AtomicBool::new(false),
            helper: Mutex::default(),
            secret_terminal: Mutex::default(),
        }
    }

    #[cfg(feature = "unit-check")]
    pub fn stats(&self) -> stats::Snapshot {
        self.stats.snapshot()
    }

    #[cfg(feature = "unit-check")]
    pub fn new_buffered(input: io::Result<OwnedFd>) -> Self {
        Self::with_mode(input.map(Arc::new).map_err(errno), ReadMode::Buffered)
    }

    fn read_mode(&self) -> ReadMode {
        ReadMode::from_u8(self.mode.load(Ordering::Acquire))
    }

    fn demote_to_buffered(&self) {
        self.mode.store(ReadMode::Buffered as u8, Ordering::Release);
    }

    fn helper(&self) -> Result<Arc<Helper>, u32> {
        let mut helper = self
            .helper
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(helper) = &*helper {
            return Ok(Arc::clone(&helper.0));
        }
        let input = self.input.as_ref().map_err(|&code| code)?;
        let started = Helper::start(
            Arc::clone(input),
            Arc::clone(&self.mode),
            #[cfg(feature = "unit-check")]
            Arc::clone(&self.stats),
        )
        .map_err(errno)?;
        *helper = Some(hirsel_rt_kernel::installed::Installed::new(Reader(
            Arc::clone(&started),
        )));
        self.helper_started.store(true, Ordering::Release);
        Ok(started)
    }

    #[cfg(feature = "unit-check")]
    pub fn has_fragment(&self) -> bool {
        let helper = self
            .helper
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        helper.as_ref().is_some_and(|installed| {
            let state = installed.0.lock();
            state.fragment.is_some() || state.ready_at.is_some()
        })
    }

    #[cfg(feature = "unit-check")]
    pub fn helper_started(&self) -> bool {
        self.helper_started.load(Ordering::Acquire)
    }

    #[cfg(feature = "unit-check")]
    pub fn staging_is_zeroed(&self) -> bool {
        let helper = self
            .helper
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let Some(installed) = helper.as_ref() else {
            return true;
        };
        let state = installed.0.lock();
        if !state.staging.iter().all(|&b| b == 0) {
            return false;
        }
        if let Some(part) = &state.fragment
            && !part.secret
            && let Ok(bytes) = &part.result
        {
            let consumed_zero = bytes
                .get(..part.offset)
                .is_none_or(|prefix| prefix.iter().all(|&b| b == 0));
            let tail_zero = bytes
                .get(part.len..)
                .is_none_or(|tail| tail.iter().all(|&b| b == 0));
            return consumed_zero && tail_zero;
        }
        true
    }
}

impl Stream {
    /// Issues a secret read for `token`: checks the descriptor is a terminal
    /// and no other read is pending, installs the run's handlers, arms the
    /// restore, changes the modes and drops any held read-ahead.
    pub(crate) fn begin_secret(&self, token: u64) -> Result<crate::term_restore::Armed, Outcome> {
        let refuse = |tag| Outcome {
            error: IoError { tag, code: 0 },
            ..Outcome::default()
        };
        let Ok(input) = &self.input else {
            return Err(refuse(NOT_TERMINAL));
        };
        let fd = input.as_raw_fd();
        // SAFETY: a zeroed termios is valid, and the stream owns the descriptor.
        let mut saved: libc::termios = unsafe { std::mem::zeroed() };
        if unsafe { libc::tcgetattr(fd, &mut saved) } != 0 {
            return Err(refuse(NOT_TERMINAL));
        }
        self.demote_to_buffered();
        let helper = self.helper().map_err(other)?;
        let mut state = helper.lock();
        if state.reading || !state.pending.is_empty() {
            return Err(refuse(BUSY));
        }
        self.secret_terminal
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(|| SecretTerminal {
                fd,
                restore: crate::term_restore::release_fd,
                _handlers: Box::new(crate::term_restore::Handlers::install(
                    crate::stop_signals::relayed(),
                )),
            });
        let armed = crate::term_restore::arm(fd, &saved).map_err(|error| match error {
            crate::term_restore::ArmError::Busy => refuse(BUSY),
            crate::term_restore::ArmError::Other(code) => other(code),
        })?;
        state.discard_fragment();
        state.ready_at = None;
        state.pending.push_back(Pending {
            token,
            spare: crate::stdin_secret::LINE_MAX + 2,
            secret: Some(crate::stdin_secret::Editor::new(
                crate::stdin_secret::Keys::of(&saved),
            )),
            outside: Outside::begin(),
        });
        drop(state);
        helper.changed();
        Ok(armed)
    }

    pub(crate) fn take_secret(
        &self,
        token: u64,
        deadline: u64,
        armed: &mut Option<Box<dyn Send>>,
    ) -> Option<Result<Zeroizing<Vec<u8>>, u32>> {
        let helper = self.helper().ok()?;
        let mut state = helper.lock();
        if state.pending.front()?.token != token {
            return None;
        }
        let part = state.fragment.as_ref()?;
        if part.owner != token || !part.secret {
            state.discard_fragment();
            drop(state);
            helper.changed();
            return None;
        }
        if deadline != 0 && part.at > deadline {
            return None;
        }
        let part = state.fragment.take()?;
        if let (Ok(input), Ok(line)) = (&self.input, &part.result)
            && line.last() == Some(&b'\n')
        {
            crate::term_restore::newline(input.as_raw_fd());
        }
        armed.take();
        state.remove(token);
        drop(state);
        helper.changed();
        Some(part.result)
    }

    pub(crate) fn cancel_secret(&self, token: u64, armed: &mut Option<Box<dyn Send>>) {
        if let Ok(helper) = self.helper() {
            let mut state = helper.lock();
            armed.take();
            state.remove(token);
            drop(state);
            helper.changed();
        }
        armed.take();
    }
}

struct SecretTerminal {
    fd: i32,
    restore: fn(i32),
    _handlers: Box<dyn Send>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        if let Some(terminal) = self
            .secret_terminal
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            (terminal.restore)(terminal.fd);
        }
        self.helper
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
    }
}

impl Helper {
    fn start(
        input: Arc<OwnedFd>,
        mode: Arc<AtomicU8>,
        #[cfg(feature = "unit-check")] stats: Arc<stats::Counters>,
    ) -> io::Result<Arc<Self>> {
        let helper = Arc::new(Self {
            changed: Notice::new(true)?,
            work: Condvar::new(),
            mode,
            #[cfg(feature = "unit-check")]
            stats,
            state: Mutex::default(),
        });
        let worker = Arc::clone(&helper);
        std::thread::Builder::new()
            .name("hirsel-stdin".into())
            .stack_size(CHUNK)
            .spawn(move || worker.run(&input))?;
        Ok(helper)
    }

    fn read_mode(&self) -> ReadMode {
        ReadMode::from_u8(self.mode.load(Ordering::Acquire))
    }

    fn changed(&self) {
        self.work.notify_one();
        // A full notice is already readable, so the helper still sees the change.
        let _ = crate::os_net::retry(|| sys::post(self.changed.writer()));
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn run(&self, input: &OwnedFd) {
        // Bind this thread's allocator arena now, not inside a read.
        drop(std::hint::black_box(Box::new(0u8)));
        loop {
            let mut state = self.lock();
            while !state.closed
                && (state.pending.is_empty()
                    || state.fragment.is_some()
                    || state.ready_at.is_some())
            {
                state = self
                    .work
                    .wait(state)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            if state.closed {
                return;
            }
            drop(state);
            let mut fds = [
                libc::pollfd {
                    fd: self.changed.reader(),
                    events: libc::POLLIN,
                    revents: 0,
                },
                libc::pollfd {
                    fd: input.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                },
            ];
            // SAFETY: both owned fds and both writable pollfd rows live through poll.
            let poll =
                crate::os_net::retry(|| unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) as isize });
            if fds[0].revents != 0 {
                // The helper is the notice's only reader.
                let _ = crate::os_net::retry(|| sys::take(self.changed.reader()));
            }
            let mut state = self.lock();
            if state.closed {
                return;
            }
            if state.fragment.is_some() || state.ready_at.is_some() {
                continue;
            }
            let Some(first) = state.pending.front() else {
                continue;
            };
            let (owner, spare, secret) = (first.token, first.spare, first.secret.is_some());
            match poll {
                Err(code) => state.publish_error(owner, code as u32, secret),
                Ok(_) if fds[1].revents == 0 => continue,
                Ok(_) if !secret && self.read_mode() != ReadMode::Buffered => {
                    state.ready_at = Some(hirsel_rt_kernel::tasks::clock::monotonic_ns());
                    state.signal_front();
                }
                Ok(_) => self.read_buffered(input, state, owner, spare, secret),
            }
        }
    }

    fn read_buffered(
        &self,
        input: &OwnedFd,
        mut state: std::sync::MutexGuard<'_, State>,
        owner: u64,
        spare: usize,
        secret: bool,
    ) {
        let want = spare.min(CHUNK);
        let mut bytes = std::mem::take(&mut state.staging);
        // A secret read cannot begin while this read is outside the lock.
        state.reading = true;
        drop(state);
        if bytes.len() < want {
            let need = want - bytes.len();
            #[cfg(feature = "unit-check")]
            if bytes.capacity() < want {
                self.stats.add(stats::STAGING_ALLOCS, 1);
                self.stats.add(stats::STAGING_ALLOC_BYTES, want as u64);
            }
            bytes.reserve_exact(need);
            bytes.resize(want, 0);
        }
        #[cfg(feature = "unit-check")]
        self.stats.add(stats::HELPER_READS, 1);
        let read = crate::os_net::retry(|| unsafe {
            libc::read(input.as_raw_fd(), bytes.as_mut_ptr().cast(), want)
        });
        let mut state = self.lock();
        state.reading = false;
        let at = hirsel_rt_kernel::tasks::clock::monotonic_ns();
        let owned = state
            .pending
            .front()
            .is_some_and(|first| first.token == owner);
        match read {
            Err(libc::EAGAIN) => state.recycle(bytes, 0),
            Err(code) => {
                state.recycle(bytes, 0);
                if owned {
                    state.publish_error(owner, code as u32, secret);
                }
            }
            Ok(n) => {
                let n = n as usize;
                if secret {
                    if !owned {
                        state.recycle(bytes, n);
                        return;
                    }
                    #[expect(
                        clippy::unwrap_used,
                        reason = "an owned secret read is the front one, with its editor"
                    )]
                    let finished = {
                        let first = state.pending.front_mut().unwrap();
                        let editor = first.secret.as_mut().unwrap();
                        (editor.feed)(editor, bytes.get(..n).unwrap_or_default())
                    };
                    state.recycle(bytes, n);
                    if !finished {
                        return;
                    }
                    #[expect(
                        clippy::unwrap_used,
                        reason = "an owned secret read is the front one, with its editor"
                    )]
                    let line = state
                        .pending
                        .front_mut()
                        .unwrap()
                        .secret
                        .take()
                        .unwrap()
                        .into_line();
                    let len = line.len();
                    state.publish_fragment(owner, at, Ok(line), len, true);
                } else if n != 0 || owned {
                    state.publish_fragment(owner, at, Ok(bytes), n, false);
                } else {
                    state.recycle(bytes, 0);
                }
            }
        }
    }
}

impl State {
    fn publish_fragment(
        &mut self,
        owner: u64,
        at: u64,
        result: Result<Zeroizing<Vec<u8>>, u32>,
        len: usize,
        secret: bool,
    ) {
        self.fragment = Some(Fragment {
            owner,
            at,
            result,
            len,
            offset: 0,
            secret,
        });
        self.signal_front();
    }

    fn publish_error(&mut self, owner: u64, code: u32, secret: bool) {
        self.publish_fragment(
            owner,
            hirsel_rt_kernel::tasks::clock::monotonic_ns(),
            Err(code),
            0,
            secret,
        );
    }

    fn recycle(&mut self, mut buf: Zeroizing<Vec<u8>>, used: usize) {
        if let Some(slice) = buf.get_mut(..used) {
            slice.zeroize();
        }
        if buf.len() <= CHUNK && self.staging.capacity() < buf.capacity() {
            self.staging = buf;
        }
    }

    fn discard_fragment(&mut self) {
        if let Some(part) = self.fragment.take()
            && !part.secret
            && let Ok(mut bytes) = part.result
        {
            if let Some(slice) = bytes.get_mut(part.offset..part.len) {
                slice.zeroize();
            }
            self.recycle(bytes, 0);
        }
    }

    fn signal_front(&self) {
        if (self.fragment.is_some() || self.ready_at.is_some())
            && let Some(first) = self.pending.front()
        {
            first.outside.ready(first.token);
        }
    }

    fn remove(&mut self, token: u64) {
        let removed_head = self
            .pending
            .front()
            .is_some_and(|entry| entry.token == token);
        if removed_head {
            self.pending.pop_front();
        } else {
            self.pending.retain(|entry| entry.token != token);
        }
        if self.pending.is_empty() {
            self.ready_at = None;
        }
        if self.fragment.as_ref().is_some_and(|part| {
            part.owner == token && (part.secret || part.result.is_err() || part.len == 0)
        }) {
            self.discard_fragment();
        }
        if removed_head {
            self.signal_front();
        }
    }

    fn deliver(
        &mut self,
        token: u64,
        deadline: u64,
        buffer: &mut Buffer,
        #[cfg(feature = "unit-check")] stats: &stats::Counters,
    ) -> Option<Outcome> {
        if self.pending.front()?.token != token {
            return None;
        }
        let part = self.fragment.as_mut()?;
        if deadline != 0 && part.at > deadline {
            return None;
        }
        let (value, finished) = match &mut part.result {
            Ok(bytes) => {
                let remaining = part.len.saturating_sub(part.offset);
                let n = remaining.min(buffer.capacity - buffer.len);
                if n != 0 {
                    let end = part.offset + n;
                    if let Some(source) = bytes.get_mut(part.offset..end) {
                        // SAFETY: n bytes fit the pinned buffer's spare extent.
                        unsafe {
                            ptr::copy_nonoverlapping(
                                source.as_ptr(),
                                buffer.data.add(buffer.len),
                                n,
                            )
                        };
                        source.zeroize();
                        #[cfg(feature = "unit-check")]
                        stats.add(stats::STAGING_COPIED_BYTES, n as u64);
                    }
                    part.offset = end;
                    buffer.len += n;
                }
                (
                    Outcome {
                        value: n as u64,
                        ..Outcome::default()
                    },
                    part.offset == part.len,
                )
            }
            Err(code) => (other(*code), true),
        };
        if finished {
            self.discard_fragment();
        }
        self.remove(token);
        Some(value)
    }
}

unsafe fn try_ready_direct(
    stream: &Stream,
    state: &mut State,
    token: u64,
    deadline: u64,
    buffer: &mut Buffer,
) -> Option<DirectRead> {
    let mode = stream.read_mode();
    if mode == ReadMode::Buffered
        || !state.pending.front().is_some_and(|p| p.token == token)
        || !state
            .ready_at
            .is_some_and(|at| deadline == 0 || at <= deadline)
    {
        return None;
    }
    let Ok(input) = &stream.input else {
        return None;
    };
    state.ready_at = None;
    // SAFETY: forwarded from step/abort where buffer is pinned.
    let result = unsafe {
        try_direct_nonblock(
            input.as_raw_fd(),
            mode,
            buffer,
            #[cfg(feature = "unit-check")]
            &stream.stats,
        )
    };
    match &result {
        DirectRead::Done(_) => state.remove(token),
        DirectRead::WouldBlock => {}
        DirectRead::Unsupported => stream.demote_to_buffered(),
    }
    Some(result)
}

fn errno(error: io::Error) -> u32 {
    error.raw_os_error().unwrap_or(libc::EIO) as u32
}

pub(crate) fn other(code: u32) -> Outcome {
    Outcome {
        error: IoError { tag: 8, code },
        ..Outcome::default()
    }
}

pub struct ReadRequest {
    pub until: Until,
    pub(crate) deadline: u64,
    operations: &'static Operations,
}

impl ReadRequest {
    pub fn new(until: Until) -> Self {
        Self {
            until,
            deadline: 0,
            operations: &OPERATIONS,
        }
    }
}

pub struct Operations {
    pub(crate) step: unsafe fn(*mut Request, u64, bool) -> Step,
    pub(crate) abort: unsafe fn(*mut Request, u64, u8) -> Outcome,
}

static OPERATIONS: Operations = Operations { step, abort };

pub(crate) unsafe fn operations(request: *const Request) -> &'static Operations {
    // SAFETY: the Stdin adapter pins its request extension through settlement.
    unsafe { (*(*request).path.cast::<ReadRequest>()).operations }
}

fn done(outcome: Outcome) -> Step {
    Step {
        outcome,
        ..Step::default()
    }
}

unsafe fn try_direct_issue(
    stream: &Stream,
    fd: RawFd,
    mode: ReadMode,
    due: hirsel_rt_kernel::provider::deadline::Due,
    buffer: &mut Buffer,
) -> Option<Step> {
    if due == hirsel_rt_kernel::provider::deadline::Due::Passed {
        return Some(done(crate::os_net::signal(6)));
    }
    match unsafe {
        try_direct_nonblock(
            fd,
            mode,
            buffer,
            #[cfg(feature = "unit-check")]
            &stream.stats,
        )
    } {
        DirectRead::Done(outcome) => Some(done(outcome)),
        DirectRead::WouldBlock => None,
        DirectRead::Unsupported => {
            stream.demote_to_buffered();
            None
        }
    }
}

unsafe fn step(request: *mut Request, token: u64, issue: bool) -> Step {
    // SAFETY: the adapter pins ReadRequest and the carrier, and the live OS
    // grant supplies a Stream for this run. The worker never borrows them.
    unsafe {
        let request = &mut *request;
        if request.buffer.len >= request.buffer.capacity {
            return done(Outcome::default());
        }
        let read = &mut *request.path.cast_mut().cast::<ReadRequest>();
        let due =
            hirsel_rt_kernel::provider::deadline::DeadlineSite::Provider.query(read.until, token);
        if issue {
            read.deadline = due.host().unwrap_or(0);
        }
        let stream = &*(request.handle as *const Stream);
        let input = match &stream.input {
            Ok(input) => input,
            Err(code) => return done(other(*code)),
        };
        let mode = stream.read_mode();
        if mode == ReadMode::RegularFile {
            if due == hirsel_rt_kernel::provider::deadline::Due::Passed {
                return done(crate::os_net::signal(6));
            }
            return done(read_regular_file(
                input.as_raw_fd(),
                &mut request.buffer,
                #[cfg(feature = "unit-check")]
                &stream.stats,
            ));
        }
        if issue
            && mode != ReadMode::Buffered
            && !stream.helper_started.load(Ordering::Acquire)
            && let Some(step) =
                try_direct_issue(stream, input.as_raw_fd(), mode, due, &mut request.buffer)
        {
            return step;
        }
        let helper = match stream.helper() {
            Ok(helper) => helper,
            Err(code) => return done(other(code)),
        };
        let mut state = helper.lock();
        let mode = stream.read_mode();
        if issue
            && mode != ReadMode::Buffered
            && state.pending.is_empty()
            && state.fragment.is_none()
            && !state.reading
        {
            state.ready_at = None;
            if let Some(step) =
                try_direct_issue(stream, input.as_raw_fd(), mode, due, &mut request.buffer)
            {
                return step;
            }
        }
        if issue {
            state.pending.push_back(Pending {
                token,
                spare: request.buffer.capacity - request.buffer.len,
                secret: None,
                outside: Outside::begin(),
            });
        }
        let mut outcome = state.deliver(
            token,
            read.deadline,
            &mut request.buffer,
            #[cfg(feature = "unit-check")]
            &stream.stats,
        );
        let mut wake_helper = if issue {
            outcome.is_none() || !state.pending.is_empty()
        } else {
            outcome.is_some() && !state.pending.is_empty()
        };
        if outcome.is_none()
            && !issue
            && let Some(direct) = try_ready_direct(
                stream,
                &mut state,
                token,
                read.deadline,
                &mut request.buffer,
            )
        {
            match direct {
                DirectRead::Done(done_outcome) => {
                    outcome = Some(done_outcome);
                    wake_helper = !state.pending.is_empty();
                }
                DirectRead::WouldBlock | DirectRead::Unsupported => wake_helper = true,
            }
        }
        if outcome.is_none() && due == hirsel_rt_kernel::provider::deadline::Due::Passed {
            state.remove(token);
            outcome = Some(crate::os_net::signal(6));
            wake_helper = true;
        }
        drop(state);
        if wake_helper {
            helper.changed();
        }
        outcome.map_or(
            Step {
                kind: STEP_PENDING,
                deadline_ns: read.deadline,
                ..Step::default()
            },
            done,
        )
    }
}

unsafe fn abort(request: *mut Request, token: u64, reason: u8) -> Outcome {
    // SAFETY: a pending OS read pins its stream and both operands until abort.
    unsafe {
        let request = &mut *request;
        let stream = &*(request.handle as *const Stream);
        #[expect(clippy::unwrap_used, reason = "a pending read's issue made the helper")]
        let helper = stream.helper().unwrap();
        let mut state = helper.lock();
        let outcome = if reason == ABORT_DEADLINE {
            let deadline = (*request.path.cast::<ReadRequest>()).deadline;
            state
                .deliver(
                    token,
                    deadline,
                    &mut request.buffer,
                    #[cfg(feature = "unit-check")]
                    &stream.stats,
                )
                .or_else(|| {
                    match try_ready_direct(stream, &mut state, token, deadline, &mut request.buffer)
                    {
                        Some(DirectRead::Done(outcome)) => Some(outcome),
                        _ => None,
                    }
                })
        } else {
            None
        }
        .unwrap_or_else(|| {
            state.remove(token);
            crate::os_net::signal(if reason == ABORT_CANCEL { 7 } else { 6 })
        });
        drop(state);
        helper.changed();
        outcome
    }
}

/// # Safety
/// The grants belong to the live run and operand is an exclusive, pinned Bytes carrier.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_stdin_read(
    context: *mut Context,
    grant: u64,
    operand: *mut Buffer,
    until_kind: u8,
    clock: u64,
    at: u64,
    site: u64,
) -> Outcome {
    unsafe {
        let mut read = ReadRequest::new(crate::net::deadline(context, until_kind, clock, at));
        let mut request = Request {
            operation: STDIN_READ,
            mode: 0,
            handle: entry::hirsel_core_capability_handle(context, grant),
            path: ptr::from_mut(&mut read).cast(),
            path_len: 0,
            buffer: *operand,
            site,
        };
        let provider = entry::hirsel_core_capability_provider(context, grant);
        let answer = crate::provider::drive(context, provider, &mut request, None);
        (*operand).len = request.buffer.len;
        answer
    }
}
