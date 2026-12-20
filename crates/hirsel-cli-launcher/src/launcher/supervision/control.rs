use crate::launcher::ready::{Readiness, ReadyEvent, Watch};
use crate::launcher::session::{
    Child, ChildState, End, MAX_FRAME, Phase, Reader, Selection, Wire, Writer, malformed,
};
use crate::launcher::spawn::layout::Stdio;
use crate::launcher::{above_launch_slots, spawn, wait_pid, wait_pid_until};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ANSWER_BUDGET: Duration = Duration::from_secs(10);
const DEFAULT_TIMEOUT_FLOOR: Duration = Duration::from_secs(9);
const BUFFER_SHRINK_THRESHOLD: usize = 64 * 1024;

pub(super) fn answer_deadline() -> Instant {
    Instant::now() + ANSWER_BUDGET
}

#[derive(Debug)]
pub(in crate::launcher) struct Unanswered;

impl std::fmt::Display for Unanswered {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the launcher supervisor did not answer by its deadline")
    }
}

impl std::error::Error for Unanswered {}

fn unanswered() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, Unanswered)
}

fn is_unanswered(error: &io::Error) -> bool {
    error
        .get_ref()
        .is_some_and(|inner| inner.downcast_ref::<Unanswered>().is_some())
}

#[derive(Clone, Copy)]
pub(super) enum Signal {
    None,
    Term,
    Kill,
}
impl Signal {
    pub(super) fn requested(signal: i32) -> Self {
        match signal {
            libc::SIGKILL => Self::Kill,
            libc::SIGTERM => Self::Term,
            _ => unreachable!("launcher signal"),
        }
    }

    fn decode(tag: u32) -> io::Result<Self> {
        match tag {
            0 => Ok(Self::None),
            1 => Ok(Self::Term),
            2 => Ok(Self::Kill),
            _ => Err(malformed("supervision signal")),
        }
    }

    pub(super) fn number(self) -> Option<i32> {
        match self {
            Self::None => None,
            Self::Term => Some(libc::SIGTERM),
            Self::Kill => Some(libc::SIGKILL),
        }
    }
}

pub(super) enum Change<'a> {
    Reserved(&'a Child, Option<Selection>),
    Started(&'a Child),
    Ended(&'a Child, &'a End),
    Refused(&'a Child),
    Acknowledged(&'a Child),
}

impl Change<'_> {
    fn put(&self, w: &mut Writer) {
        let (tag, child) = match self {
            Self::Reserved(c, _) => (0, c),
            Self::Started(c) => (1, c),
            Self::Ended(c, _) => (2, c),
            Self::Refused(c) => (3, c),
            Self::Acknowledged(c) => (4, c),
        };
        w.u32(tag);
        child.put(w);
        match self {
            Self::Reserved(_, selected) => w.option(selected, |w, v| v.put(w)),
            Self::Ended(_, end) => end.put(w),
            _ => {}
        }
    }
}

/// Supervisor operations, tagged as on the wire. The helper also serves Store
/// opening, Front selection, collection and cutover operations, which this
/// launcher never sends.
pub(super) enum Input<'a> {
    Pending(Signal, bool),
    Signalled(Signal),
    ExitSeen,
    PipeClosed(bool),
    SpawnFailed,
    Hello,
    Record(Change<'a>),
    Snapshot,
    Schedule(&'a Child, Signal),
    SignalQueued(&'a Child, Signal),
    NextStart,
    Claim(&'a Child, Option<u64>),
    ReleaseClaim(&'a Child),
}

pub(super) enum Effect {
    None,
    Signal(Signal),
    Promote,
    DrainUnconfirmed(Signal),
    RefuseSpawn,
    Inventory(Vec<ChildState>),
    Spawn(Child, Signal),
    Claimed(bool),
}

struct ChildMirror {
    phase: Phase,
}

pub(super) struct Control {
    helper: Option<Helper>,
    sequence: u64,
    epoch: Instant,
    fault: Option<io::Error>,
    children: HashMap<Child, ChildMirror>,
}

fn program() -> io::Result<PathBuf> {
    #[cfg(test)]
    if let Some(directory) = std::env::var_os("HIRSEL_TEST_SUPERVISOR") {
        return Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(directory)
            .join("supervisor"));
    }
    crate::operator_cli::installed("supervisor").map_err(|why| io::Error::other(why.to_string()))
}

impl Control {
    pub(super) fn start(poll: &Readiness, cwd: &Path) -> io::Result<Self> {
        let (stream, peer) = UnixStream::pair()?;
        let cmd = spawn::command(program()?);
        let slots = vec![
            (above_launch_slots(peer.as_raw_fd())?, Stdio::Stdin),
            (above_launch_slots(peer.as_raw_fd())?, Stdio::Stdout),
            (above_launch_slots(libc::STDERR_FILENO)?, Stdio::Stderr),
        ];
        let process = spawn::start(&cmd, cwd, slots, None)?;
        drop(peer);
        let watch = poll.watch_exit(&process).inspect_err(|_| {
            let _ = process.signal(libc::SIGKILL);
            let _ = wait_pid(process.pid());
        })?;
        let mut control = Self {
            helper: Some(Helper {
                watch,
                process,
                stream,
                write_timeout: None,
                read_timeout: None,
                read_buf: Vec::with_capacity(512),
                read_pos: 0,
                send_buf: Vec::with_capacity(512),
            }),
            sequence: 0,
            epoch: Instant::now(),
            fault: None,
            children: HashMap::new(),
        };
        if !matches!(
            control.exchange(0, Input::Hello, answer_deadline())?,
            Effect::None
        ) {
            return Err(malformed("unexpected supervisor greeting"));
        }
        Ok(control)
    }

    pub(super) fn check(&mut self, events: &[ReadyEvent]) -> io::Result<()> {
        if let Some(error) = self.fault.take() {
            return Err(error);
        }
        if self
            .helper
            .as_ref()
            .is_some_and(|helper| helper.watch.fired(events))
        {
            return Err(io::Error::other("launcher supervisor ended"));
        }
        Ok(())
    }

    pub(super) fn dispatch(&mut self, op: u64, input: Input<'_>) -> Option<Effect> {
        self.dispatch_until(op, input, answer_deadline())
    }

    pub(super) fn dispatch_until(
        &mut self,
        op: u64,
        input: Input<'_>,
        deadline: Instant,
    ) -> Option<Effect> {
        if self.fault.is_some() {
            return None;
        }
        match self.exchange(op, input, deadline) {
            Ok(effect) => Some(effect),
            Err(error) => {
                self.fault = Some(error);
                None
            }
        }
    }

    pub(super) fn record(&mut self, change: Change<'_>) {
        enum Mirror<'a> {
            Reserved(&'a Child),
            Started(&'a Child),
            Ended(&'a Child, End),
            Refused(&'a Child),
            Acknowledged(&'a Child),
        }
        let mirror = match &change {
            Change::Reserved(child, _) => Mirror::Reserved(child),
            Change::Started(child) => Mirror::Started(child),
            Change::Ended(child, end) => Mirror::Ended(child, (*end).clone()),
            Change::Refused(child) => Mirror::Refused(child),
            Change::Acknowledged(child) => Mirror::Acknowledged(child),
        };
        match self.dispatch(0, Input::Record(change)) {
            Some(Effect::None) => match mirror {
                Mirror::Reserved(child) => {
                    self.children.entry(child.clone()).or_insert(ChildMirror {
                        phase: Phase::Pending,
                    });
                }
                Mirror::Started(child) => {
                    if let Some(row) = self.children.get_mut(child)
                        && row.phase == Phase::Pending
                    {
                        row.phase = Phase::Started;
                    }
                }
                Mirror::Ended(child, end) => {
                    if let Some(row) = self.children.get_mut(child) {
                        row.phase = Phase::Exited(end);
                    }
                }
                Mirror::Refused(child) => {
                    if self
                        .children
                        .get(child)
                        .is_some_and(|row| row.phase == Phase::Pending)
                    {
                        self.children.remove(child);
                    }
                }
                Mirror::Acknowledged(child) => {
                    if self
                        .children
                        .get(child)
                        .is_some_and(|row| matches!(row.phase, Phase::Exited(_)))
                    {
                        self.children.remove(child);
                    }
                }
            },
            Some(_) => {
                self.fault = Some(malformed("unexpected inventory change reply"));
            }
            None => {}
        }
    }

    pub(super) fn child_phase(&self, child: &Child) -> Option<Option<Phase>> {
        if self.fault.is_some() {
            return None;
        }
        Some(self.children.get(child).map(|row| row.phase.clone()))
    }

    pub(super) fn inventory(&mut self) -> Option<Vec<ChildState>> {
        match self.dispatch(0, Input::Snapshot)? {
            Effect::Inventory(rows) => Some(rows),
            _ => {
                self.fault = Some(malformed("unexpected inventory reply"));
                None
            }
        }
    }

    pub(super) fn invalid(&mut self, reason: &'static str) {
        self.fault = Some(malformed(reason));
    }

    pub(super) fn exchange(
        &mut self,
        op: u64,
        input: Input<'_>,
        deadline: Instant,
    ) -> io::Result<Effect> {
        let answer = self.ask(op, input, deadline);
        if let Err(error) = &answer
            && is_unanswered(error)
        {
            self.helper = None;
        }
        answer
    }

    fn ask(&mut self, op: u64, input: Input<'_>, deadline: Instant) -> io::Result<Effect> {
        self.sequence = self
            .sequence
            .checked_add(1)
            .ok_or_else(|| io::Error::other("supervision sequence exhausted"))?;
        let mut w = Writer::default();
        w.u32(2);
        w.u64(self.sequence);
        w.u64(u64::try_from(self.epoch.elapsed().as_nanos()).unwrap_or(u64::MAX));
        w.u32(0);
        Self::put_operation(&mut w, op, input);
        self.send_frame(&w.0, deadline)?;
        let body = self.read_frame(deadline)?;
        let mut r = Reader::new(&body);
        if r.u32()? != 2 || r.u64()? != self.sequence {
            return Err(malformed("supervision reply sequence"));
        }
        let effect = match r.u32()? {
            0 => Effect::None,
            1 => {
                let tag = r.u32()?;
                if r.u64()? != op {
                    return Err(malformed("supervision reply operation"));
                }
                match tag {
                    0 => Effect::Signal(Signal::decode(r.u32()?)?),
                    1 => Effect::Promote,
                    2 => Effect::DrainUnconfirmed(Signal::decode(r.u32()?)?),
                    3 => Effect::RefuseSpawn,
                    5 => Effect::Inventory(
                        (0..r.count(4)?)
                            .map(|_| ChildState::get(&mut r))
                            .collect::<io::Result<_>>()?,
                    ),
                    6 => Effect::Spawn(Child::get(&mut r)?, Signal::decode(r.u32()?)?),
                    12 => Effect::Claimed(r.bool()?),
                    _ => return Err(malformed("supervision effect")),
                }
            }
            _ => return Err(malformed("supervision effects")),
        };
        if !r.finished() {
            return Err(malformed("trailing supervision effect"));
        }
        Ok(effect)
    }
    fn helper(&mut self) -> io::Result<&mut Helper> {
        self.helper.as_mut().ok_or_else(unanswered)
    }

    fn send_frame(&mut self, body: &[u8], deadline: Instant) -> io::Result<()> {
        if body.len() > MAX_FRAME {
            return Err(malformed("supervision request size"));
        }
        let helper = self.helper()?;
        helper.send_buf.clear();
        helper
            .send_buf
            .extend_from_slice(&(body.len() as u32).to_le_bytes());
        helper.send_buf.extend_from_slice(body);
        let mut sent = 0;
        while sent < helper.send_buf.len() {
            helper.set_write_timeout(deadline)?;
            match helper.stream.write(&helper.send_buf[sent..]) {
                Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
                Ok(n) => sent += n,
                Err(error) => return Err(timed_out(error)),
            }
        }
        if helper.send_buf.capacity() > BUFFER_SHRINK_THRESHOLD {
            helper.send_buf.clear();
            helper.send_buf.shrink_to(4096);
        }
        Ok(())
    }

    fn read_frame(&mut self, deadline: Instant) -> io::Result<Vec<u8>> {
        let helper = self.helper()?;
        helper.fill_to(4, deadline)?;
        let size = u32::from_le_bytes(
            helper.read_buf[helper.read_pos..helper.read_pos + 4]
                .try_into()
                .unwrap(),
        ) as usize;
        if size == 0 || size > MAX_FRAME {
            return Err(malformed("supervision reply size"));
        }
        helper.fill_to(4 + size, deadline)?;
        let start = helper.read_pos + 4;
        let body = helper.read_buf[start..start + size].to_vec();
        helper.read_pos = start + size;
        if helper.read_pos == helper.read_buf.len() {
            helper.read_buf.clear();
            helper.read_pos = 0;
            if helper.read_buf.capacity() > BUFFER_SHRINK_THRESHOLD {
                helper.read_buf.shrink_to(4096);
            }
        }
        Ok(body)
    }

    fn put_operation(w: &mut Writer, op: u64, input: Input<'_>) {
        let tag = match input {
            Input::Pending(..) => 0,
            Input::Signalled(_) => 1,
            Input::ExitSeen => 2,
            Input::PipeClosed(_) => 3,
            Input::SpawnFailed => 4,
            Input::Hello => 5,
            Input::Record(_) => 6,
            Input::Snapshot => 8,
            Input::Schedule(..) => 9,
            Input::SignalQueued(..) => 10,
            Input::NextStart => 11,
            Input::Claim(..) => 17,
            Input::ReleaseClaim(_) => 18,
        };
        w.u32(tag);
        if !matches!(input, Input::Hello) {
            w.u64(op);
        }
        match input {
            Input::Pending(signal, early) => {
                w.u32(signal as u32);
                w.bool(early);
            }
            Input::Signalled(signal) => w.u32(signal as u32),
            Input::PipeClosed(early) => w.bool(early),
            Input::Record(change) => change.put(w),
            Input::Claim(child, old) => {
                child.put(w);
                w.option(&old, |w, v| w.u64(*v));
            }
            Input::ReleaseClaim(child) => child.put(w),
            Input::Schedule(child, sig) | Input::SignalQueued(child, sig) => {
                child.put(w);
                w.u32(sig as u32);
            }
            Input::ExitSeen
            | Input::SpawnFailed
            | Input::Hello
            | Input::Snapshot
            | Input::NextStart => {}
        }
    }
}

fn left(deadline: Instant) -> io::Result<Duration> {
    Some(deadline.saturating_duration_since(Instant::now()))
        .filter(|left| !left.is_zero())
        .ok_or_else(unanswered)
}

fn timed_out(error: io::Error) -> io::Error {
    match error.kind() {
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => unanswered(),
        _ => error,
    }
}

struct Helper {
    watch: Watch,
    process: spawn::Spawned,
    stream: UnixStream,
    write_timeout: Option<Duration>,
    read_timeout: Option<Duration>,
    read_buf: Vec<u8>,
    read_pos: usize,
    send_buf: Vec<u8>,
}

impl Helper {
    fn set_write_timeout(&mut self, deadline: Instant) -> io::Result<()> {
        let remaining = left(deadline)?;
        let target = if remaining >= DEFAULT_TIMEOUT_FLOOR {
            ANSWER_BUDGET
        } else {
            remaining
        };
        if self.write_timeout != Some(target) {
            self.stream.set_write_timeout(Some(target))?;
            self.write_timeout = Some(target);
        }
        Ok(())
    }

    fn set_read_timeout(&mut self, deadline: Instant) -> io::Result<()> {
        let remaining = left(deadline)?;
        let target = if remaining >= DEFAULT_TIMEOUT_FLOOR {
            ANSWER_BUDGET
        } else {
            remaining
        };
        if self.read_timeout != Some(target) {
            self.stream.set_read_timeout(Some(target))?;
            self.read_timeout = Some(target);
        }
        Ok(())
    }

    fn fill_to(&mut self, needed: usize, deadline: Instant) -> io::Result<()> {
        if self.read_buf.len() - self.read_pos >= needed {
            return Ok(());
        }
        if self.read_pos > 0 {
            self.read_buf.drain(..self.read_pos);
            self.read_pos = 0;
        }
        let mut chunk = [0u8; 4096];
        while self.read_buf.len() < needed {
            self.set_read_timeout(deadline)?;
            match self.stream.read(&mut chunk) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.read_buf.extend_from_slice(&chunk[..n]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(timed_out(error)),
            }
        }
        Ok(())
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
        let _ = self.process.signal(libc::SIGKILL);
        let _ = wait_pid_until(
            self.process.pid(),
            crate::launcher::cgroup::drain_deadline(),
        );
    }
}
