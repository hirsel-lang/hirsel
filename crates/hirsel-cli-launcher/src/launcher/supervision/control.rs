use crate::launcher::cutovers::{Cut, Decision};
use crate::launcher::ready::{Readiness, ReadyEvent, Watch};
use crate::launcher::session::{
    Child, ChildState, End, Group, HostReply, MAX_FRAME, Phase, PlaceReady, Reader, Role,
    Selection, Wire, Writer, malformed,
};
use crate::launcher::spawn::layout::Stdio;
use crate::launcher::{above_launch_slots, spawn, wait_pid, wait_pid_until};
use rustc_hash::{FxHashMap, FxHashSet};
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
    Answered(&'a Child, &'a HostReply),
}

impl Change<'_> {
    fn put(&self, w: &mut Writer) {
        let (tag, child) = match self {
            Self::Reserved(c, _) => (0, c),
            Self::Started(c) => (1, c),
            Self::Ended(c, _) => (2, c),
            Self::Refused(c) => (3, c),
            Self::Acknowledged(c) => (4, c),
            Self::Answered(c, _) => (5, c),
        };
        w.u32(tag);
        child.put(w);
        match self {
            Self::Reserved(_, selected) => w.option(selected, |w, v| v.put(w)),
            Self::Ended(_, end) => end.put(w),
            Self::Answered(_, answer) => answer.put(w),
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::launcher) enum Collection {
    Begin,
    Release(crate::launcher::session::Attempt),
    Query,
    End,
    Reset,
}

pub(in crate::launcher) enum CollectionDecision {
    Fenced(bool),
    Drop(Vec<crate::launcher::session::Attempt>, bool),
    DropAll,
}

pub(super) enum Input<'a> {
    Pending(Signal, bool),
    Signalled(Signal),
    ExitSeen,
    PipeClosed(bool),
    SpawnFailed,
    Hello,
    Record(Change<'a>),
    #[cfg(test)]
    Inspect(&'a Child),
    Snapshot,
    Schedule(&'a Child, Signal),
    SignalQueued(&'a Child, Signal),
    NextStart,
    SelectFront(&'a Child, u64),
    SuspendFront(&'a Child),
    ClearFront(&'a Group),
    #[cfg(test)]
    SelectedFront(&'a Group),
    Open(Open<'a>),
    Claim(&'a Child, Option<u64>),
    ReleaseClaim(&'a Child),
    Collection(Collection),
    Cut(Cut<'a>),
}

pub(super) enum Open<'a> {
    Expect(&'a Child, &'a super::super::store_open::ServingOpen),
    Ready(&'a Child, &'a PlaceReady),
    Invalidate(&'a Child),
    #[cfg(test)]
    CatalogAccepted(&'a Child),
    Delivered(&'a Child),
    Reopen(&'a Child),
}

impl Open<'_> {
    fn put(&self, w: &mut Writer) {
        let (tag, child) = match self {
            Self::Expect(c, _) => (0, c),
            Self::Ready(c, _) => (1, c),
            Self::Invalidate(c) => (2, c),
            #[cfg(test)]
            Self::CatalogAccepted(c) => (3, c),
            Self::Delivered(c) => (4, c),
            Self::Reopen(c) => (5, c),
        };
        w.u32(tag);
        child.put(w);
        match self {
            Self::Expect(_, expected) => {
                w.option(&expected.version, |w, v| w.u64(*v));
                w.option(&expected.store, |w, (hi, lo)| {
                    w.u64(*hi);
                    w.u64(*lo);
                });
                w.u64(expected.n_place);
            }
            Self::Ready(..) => unreachable!("ready frame travels separately"),
            _ => {}
        }
    }
}

pub(super) enum Effect {
    None,
    Signal(Signal),
    Promote,
    DrainUnconfirmed(Signal),
    RefuseSpawn,
    #[cfg(test)]
    Inspected(Option<ChildState>),
    Inventory(Vec<ChildState>),
    Spawn(Child, Signal),
    ChangedFront(bool),
    #[cfg(test)]
    Selected(Option<u64>),
    OpenChecked(Result<(), String>),
    AcceptStore(Option<u64>),
    Replay(Option<PlaceReady>),
    Claimed(bool),
    CollectionStep(CollectionDecision),
    CutStep(Decision),
}

struct ChildMirror {
    phase: Phase,
    selection: Option<Selection>,
    store_accepted: bool,
}

pub(super) struct Control {
    helper: Option<Helper>,
    sequence: u64,
    epoch: Instant,
    fault: Option<io::Error>,
    children: FxHashMap<Child, ChildMirror>,
    open_proofs: FxHashSet<Child>,
    selected_fronts: FxHashMap<Group, u64>,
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
        let cmd = crate::child_env::command(program()?, crate::child_env::Kind::Helper);
        let slots = vec![
            (above_launch_slots(peer.as_raw_fd())?, Stdio::Stdin),
            (above_launch_slots(peer.as_raw_fd())?, Stdio::Stdout),
            (above_launch_slots(libc::STDERR_FILENO)?, Stdio::Stderr),
        ];
        let process = spawn::start(&cmd, cwd, slots, None, false)?;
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
            children: FxHashMap::default(),
            open_proofs: FxHashSet::default(),
            selected_fronts: FxHashMap::default(),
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
        enum MirrorChange<'a> {
            Reserved(&'a Child, Option<Selection>),
            Started(&'a Child),
            Ended(&'a Child, &'a End),
            Refused(&'a Child),
            Acknowledged(&'a Child),
            Answered,
        }
        let mirror = match &change {
            Change::Reserved(child, selection) => MirrorChange::Reserved(child, selection.clone()),
            Change::Started(child) => MirrorChange::Started(child),
            Change::Ended(child, end) => MirrorChange::Ended(child, end),
            Change::Refused(child) => MirrorChange::Refused(child),
            Change::Acknowledged(child) => MirrorChange::Acknowledged(child),
            Change::Answered(..) => MirrorChange::Answered,
        };
        match self.dispatch(0, Input::Record(change)) {
            Some(Effect::None) => match mirror {
                MirrorChange::Reserved(child, selection) => {
                    self.children.entry(child.clone()).or_insert(ChildMirror {
                        phase: Phase::Pending,
                        selection,
                        store_accepted: false,
                    });
                }
                MirrorChange::Started(child) => {
                    if let Some(row) = self.children.get_mut(child)
                        && row.phase == Phase::Pending
                    {
                        row.phase = Phase::Started;
                    }
                }
                MirrorChange::Ended(child, end) => {
                    self.open_proofs.remove(child);
                    if let Some(row) = self.children.get_mut(child) {
                        row.phase = Phase::Exited(end.clone());
                    }
                }
                MirrorChange::Refused(child) => {
                    if self
                        .children
                        .get(child)
                        .is_some_and(|row| row.phase == Phase::Pending)
                    {
                        self.open_proofs.remove(child);
                        self.children.remove(child);
                    }
                }
                MirrorChange::Acknowledged(child) => {
                    if self
                        .children
                        .get(child)
                        .is_some_and(|row| matches!(row.phase, Phase::Exited(_)))
                    {
                        self.children.remove(child);
                    }
                }
                MirrorChange::Answered => {}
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

    pub(super) fn store_accepted(&self, child: &Child) -> bool {
        self.fault.is_none()
            && self
                .children
                .get(child)
                .is_some_and(|row| row.store_accepted)
    }

    pub(super) fn child_selection(&self, child: &Child) -> Option<&Selection> {
        if self.fault.is_some() {
            return None;
        }
        self.children.get(child)?.selection.as_ref()
    }

    pub(super) fn has_open_proof(&self, child: &Child) -> bool {
        self.fault.is_none() && self.open_proofs.contains(child)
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

    pub(super) fn selected(&self, group: &Group) -> Option<u64> {
        if self.fault.is_some() {
            return None;
        }
        self.selected_fronts.get(group).copied()
    }

    pub(super) fn select_front(&mut self, child: &Child, cut: u64) -> bool {
        let changed = self.change_front(Input::SelectFront(child, cut));
        if changed {
            self.selected_fronts.insert(child.group.clone(), cut);
        }
        changed
    }

    pub(super) fn suspend_front(&mut self, child: &Child) -> bool {
        let changed = self.change_front(Input::SuspendFront(child));
        if changed {
            self.selected_fronts.remove(&child.group);
        }
        changed
    }

    pub(super) fn clear_front(&mut self, group: &Group) {
        match self.dispatch(0, Input::ClearFront(group)) {
            Some(Effect::None) => {
                self.selected_fronts.remove(group);
            }
            Some(_) => self.invalid("unexpected front clear"),
            None => {}
        }
    }

    fn change_front(&mut self, input: Input<'_>) -> bool {
        match self.dispatch(0, input) {
            Some(Effect::ChangedFront(changed)) => changed,
            None => false,
            _ => {
                self.invalid("unexpected front decision");
                false
            }
        }
    }

    pub(super) fn opening(&mut self, action: Open<'_>) -> Option<Effect> {
        enum MirrorOpen {
            Ready(Child),
            Invalidate(Child),
            Delivered(Child),
            None,
        }
        let mirror = match &action {
            Open::Ready(child, _) => MirrorOpen::Ready((*child).clone()),
            Open::Invalidate(child) => MirrorOpen::Invalidate((*child).clone()),
            Open::Delivered(child) => MirrorOpen::Delivered((*child).clone()),
            _ => MirrorOpen::None,
        };
        let effect = self.dispatch(0, Input::Open(action))?;
        match (&mirror, &effect) {
            (MirrorOpen::Ready(child), Effect::OpenChecked(result)) => {
                if let Some(row) = self.children.get_mut(child)
                    && row.phase == Phase::Started
                {
                    row.store_accepted = false;
                }
                self.open_proofs.remove(child);
                if result.is_ok() && matches!(child.role, Role::Serving(_) | Role::Reader(_)) {
                    self.open_proofs.insert(child.clone());
                }
            }
            (MirrorOpen::Invalidate(child), Effect::None) => {
                self.open_proofs.remove(child);
                if let Some(row) = self.children.get_mut(child)
                    && row.phase == Phase::Started
                {
                    row.store_accepted = false;
                }
            }
            (MirrorOpen::Delivered(child), Effect::AcceptStore(allowed)) => {
                self.open_proofs.remove(child);
                if allowed.is_some()
                    && let Some(row) = self.children.get_mut(child)
                    && row.phase == Phase::Started
                {
                    row.store_accepted = true;
                }
            }
            _ => {}
        }
        Some(effect)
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
        let proof = if let Input::Open(Open::Ready(child, ready)) = input {
            w.u32(1);
            w.u64(op);
            child.put(&mut w);
            Some(ready)
        } else {
            w.u32(0);
            Self::put_operation(&mut w, op, input);
            None
        };
        self.send_frame(&w.0, deadline)?;
        if let Some(ready) = proof {
            self.send_frame(&ready.encode(), deadline)?;
        }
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
                    #[cfg(test)]
                    4 => Effect::Inspected(r.option(ChildState::get)?),
                    5 => Effect::Inventory(
                        (0..r.count(4)?)
                            .map(|_| ChildState::get(&mut r))
                            .collect::<io::Result<_>>()?,
                    ),
                    6 => Effect::Spawn(Child::get(&mut r)?, Signal::decode(r.u32()?)?),
                    7 => Effect::ChangedFront(r.bool()?),
                    #[cfg(test)]
                    8 => Effect::Selected(r.option(|r| r.u64())?),
                    9 => Effect::OpenChecked(match r.u32()? {
                        0 => Ok(()),
                        1 => Err(r.string()?),
                        _ => return Err(malformed("expected Store result")),
                    }),
                    10 => Effect::AcceptStore(r.option(|r| r.u64())?),
                    11 => Effect::Replay(if r.bool()? {
                        Some(PlaceReady::decode(&self.read_frame(deadline)?)?)
                    } else {
                        None
                    }),
                    12 => Effect::Claimed(r.bool()?),
                    13 => Effect::CollectionStep(match r.u32()? {
                        0 => CollectionDecision::Fenced(r.bool()?),
                        1 => CollectionDecision::Drop(
                            (0..r.count(16)?)
                                .map(|_| crate::launcher::session::Attempt::get(&mut r))
                                .collect::<io::Result<_>>()?,
                            r.bool()?,
                        ),
                        2 => CollectionDecision::DropAll,
                        _ => return Err(malformed("supervision collection decision")),
                    }),
                    14 => Effect::CutStep(Decision::read(&mut r)?),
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

    #[cfg(test)]
    pub(super) fn pid(&self) -> Option<libc::pid_t> {
        self.helper.as_ref().map(|helper| helper.process.pid())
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
            #[cfg(test)]
            Input::Inspect(_) => 7,
            Input::Snapshot => 8,
            Input::Schedule(..) => 9,
            Input::SignalQueued(..) => 10,
            Input::NextStart => 11,
            Input::SelectFront(..) => 12,
            Input::SuspendFront(_) => 13,
            Input::ClearFront(_) => 14,
            #[cfg(test)]
            Input::SelectedFront(_) => 15,
            Input::Open(_) => 16,
            Input::Claim(..) => 17,
            Input::ReleaseClaim(_) => 18,
            Input::Collection(_) => 19,
            Input::Cut(_) => 20,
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
            Input::Open(action) => action.put(w),
            Input::Claim(child, old) => {
                child.put(w);
                w.option(&old, |w, v| w.u64(*v));
            }
            Input::ReleaseClaim(child) => child.put(w),
            Input::Cut(action) => action.put(w),
            Input::Collection(action) => match action {
                Collection::Begin => w.u32(0),
                Collection::Release(attempt) => {
                    w.u32(1);
                    attempt.put(w);
                }
                Collection::Query => w.u32(2),
                Collection::End => w.u32(3),
                Collection::Reset => w.u32(4),
            },
            #[cfg(test)]
            Input::Inspect(child) => child.put(w),
            Input::SuspendFront(child) => child.put(w),
            Input::SelectFront(child, cut) => {
                child.put(w);
                w.u64(cut);
            }
            Input::ClearFront(group) => group.put(w),
            #[cfg(test)]
            Input::SelectedFront(group) => group.put(w),
            Input::Schedule(child, sig) | Input::SignalQueued(child, sig) => {
                child.put(w);
                w.u32(sig as u32);
            }
            _ => {}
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

impl super::ChildSupervisor {
    pub(in crate::launcher) fn cut(&mut self, action: Cut<'_>) -> Option<Decision> {
        match self.control.dispatch(0, Input::Cut(action))? {
            Effect::CutStep(result) => Some(result),
            _ => {
                self.invalid_cut();
                None
            }
        }
    }

    pub(in crate::launcher) fn invalid_cut(&mut self) {
        self.control.invalid("unexpected cutover decision");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::launcher::session::Status;
    use crate::launcher::store_open::ServingOpen;

    fn assert_in_sync(control: &mut Control, child: &Child) {
        let inspected = match control.dispatch(0, Input::Inspect(child)).unwrap() {
            Effect::Inspected(state) => state,
            _ => panic!("expected Inspected"),
        };
        assert_eq!(
            control.child_phase(child),
            Some(inspected.as_ref().map(|row| row.phase.clone()))
        );
        assert_eq!(
            control.store_accepted(child),
            inspected.as_ref().is_some_and(|row| row.store_accepted)
        );
        assert_eq!(
            control.child_selection(child),
            inspected.as_ref().and_then(|row| row.selection.as_ref())
        );
        let accepted = match control
            .dispatch(0, Input::Open(Open::CatalogAccepted(child)))
            .unwrap()
        {
            Effect::AcceptStore(sockets) => sockets.is_some(),
            _ => panic!("expected AcceptStore"),
        };
        assert_eq!(control.has_open_proof(child), accepted);
        let selected = match control
            .dispatch(0, Input::SelectedFront(&child.group))
            .unwrap()
        {
            Effect::Selected(cut) => cut,
            _ => panic!("expected Selected"),
        };
        assert_eq!(control.selected(&child.group), selected);
    }

    #[test]
    fn control_mirrors_match_supervisor_across_lifecycle() {
        let dir = tempfile::tempdir().unwrap();
        let poll = Readiness::new().unwrap();
        let mut control = Control::start(&poll, dir.path()).unwrap();
        let group = Group {
            name: "mirror@1".into(),
            incarnation: 1,
        };
        let child = Child {
            group: group.clone(),
            role: Role::Serving(1),
        };
        let child2 = Child {
            group: group.clone(),
            role: Role::Serving(2),
        };
        let end = End {
            status: Status::Code(0),
            report: None,
            readable: false,
            oom_kills: None,
            ordered_stop: false,
        };
        let ready = PlaceReady {
            version: 0,
            store_hi: 1,
            store_lo: 2,
            release: vec![0; 32],
            ready_ns: 1,
            ingress_sockets: 4,
            read: Vec::new(),
            describe: Vec::new(),
        };

        assert_in_sync(&mut control, &child);
        control.record(Change::Reserved(&child, None));
        assert_in_sync(&mut control, &child);
        control.record(Change::Refused(&child));
        assert_in_sync(&mut control, &child);

        let selection = Selection::new(7, vec![1; 32], [2; 32]);
        control.record(Change::Reserved(&child, Some(selection)));
        control.record(Change::Started(&child));
        assert_in_sync(&mut control, &child);

        let expected = ServingOpen {
            version: None,
            store: Some((1, 2)),
            n_place: 1024,
        };
        control.opening(Open::Expect(&child, &expected));
        assert!(matches!(
            control.opening(Open::Ready(&child, &ready)),
            Some(Effect::OpenChecked(Ok(())))
        ));
        assert_in_sync(&mut control, &child);
        assert!(matches!(
            control.opening(Open::Reopen(&child)),
            Some(Effect::Replay(Some(replayed))) if replayed.ingress_sockets == 4
        ));
        assert!(matches!(
            control.opening(Open::Delivered(&child)),
            Some(Effect::AcceptStore(Some(4)))
        ));
        assert_in_sync(&mut control, &child);

        assert!(control.select_front(&child, 1));
        assert_in_sync(&mut control, &child);
        assert!(!control.select_front(&child, 2));
        assert_in_sync(&mut control, &child);
        assert!(control.suspend_front(&child));
        assert_in_sync(&mut control, &child);
        assert!(control.select_front(&child2, 2));
        assert_in_sync(&mut control, &child2);
        control.clear_front(&group);
        assert_in_sync(&mut control, &child2);

        control.opening(Open::Invalidate(&child));
        assert_in_sync(&mut control, &child);
        control.record(Change::Ended(&child, &end));
        assert_in_sync(&mut control, &child);
        control.record(Change::Acknowledged(&child));
        assert_in_sync(&mut control, &child);

        control.invalid("injected fault");
        assert_eq!(control.child_phase(&child), None);
        assert!(!control.store_accepted(&child));
        assert_eq!(control.child_selection(&child), None);
        assert!(!control.has_open_proof(&child));
        assert_eq!(control.selected(&group), None);
    }
}
