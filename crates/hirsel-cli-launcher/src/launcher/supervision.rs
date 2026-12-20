use super::ready::{CHANGE, READ, Readiness, ReadyEvent, Watch};
use super::session::{Child, ChildState, End, Event, Group, Launch, Mode, Refusal, Status};
use super::spawn::{PreparedChild, RunningChild, spawn_child};
use super::{cgroup, spawn};
use hirsel_core_ids::hex;
use listening::Listening;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::PathBuf;
use std::time::Instant;

mod control;
#[cfg(test)]
mod fixtures;
mod listening;
mod pending;
mod start;
pub(super) use start::StartCheck;

pub(super) enum ChildNotice {
    Event(Event),
    ClaimReleased(Child),
}

enum WatchTarget {
    Listener(Group),
    ChildExit(Child),
    ExecPipe(Child),
    PendingExit(Child),
}

struct Process {
    watch: Option<Watch>,
    child: Option<RunningChild>,
    _prepared: PreparedChild,
}

struct PendingChild {
    error_watch: Option<Watch>,
    pidfd_watch: Option<Watch>,
    spawn: Option<spawn::PendingSpawn>,
    prepared: PreparedChild,
    op: u64,
}

struct Unconfirmed {
    group_watch: bool,
    watch: Watch,
    running: RunningChild,
    _prepared: PreparedChild,
}

struct QueuedStart {
    launch: Launch,
    program: PathBuf,
}

pub(super) struct ChildSupervisor {
    control: control::Control,
    draining: HashMap<Child, Unconfirmed>,
    failed_cleanup: HashMap<Child, pending::Cleanup>,
    cleanup_at: Option<Instant>,
    cgroup_root: Option<PathBuf>,
    state: PathBuf,
    scratch: PathBuf,
    groups: super::group_dir::GroupDirs,
    listeners: HashMap<Box<str>, Listening>,
    /// Started children, kept after they end until the catalog acknowledges.
    children: HashMap<Child, Option<Process>>,
    pending: HashMap<Child, PendingChild>,
    start_queue: HashMap<Child, QueuedStart>,
    ordered_stops: BTreeSet<Child>,
    group_live: HashMap<Group, usize>,
    tokens: HashMap<u64, WatchTarget>,
    already_exited: Vec<Child>,
}

impl ChildSupervisor {
    pub(super) fn new(
        poll: &Readiness,
        cgroup_root: Option<PathBuf>,
        state: PathBuf,
        scratch: PathBuf,
        groups: super::group_dir::GroupDirs,
    ) -> io::Result<Self> {
        Ok(Self {
            control: control::Control::start(poll, &scratch)?,
            draining: HashMap::new(),
            failed_cleanup: HashMap::new(),
            cleanup_at: None,
            cgroup_root,
            state,
            scratch,
            groups,
            listeners: HashMap::new(),
            children: HashMap::new(),
            pending: HashMap::new(),
            start_queue: HashMap::new(),
            ordered_stops: BTreeSet::new(),
            group_live: HashMap::new(),
            tokens: HashMap::new(),
            already_exited: Vec::new(),
        })
    }

    pub(super) fn check_control(&mut self, events: &[ReadyEvent]) -> io::Result<()> {
        self.control.check(events)
    }

    fn scratch_of(&self, group: &Group) -> PathBuf {
        self.scratch.join(format!(
            "{}-{}",
            hex::encode(group.name.as_bytes()),
            group.incarnation
        ))
    }

    fn group_live_count(&self, group: &Group) -> usize {
        self.group_live.get(group).copied().unwrap_or(0)
    }

    fn sync_listener_watch(&mut self, group: &Group) -> io::Result<()> {
        let serving = self.group_live_count(group) > 0;
        if let Some(listener) = self.listener_mut(group) {
            listener.arm_if_cold(serving)?;
        }
        Ok(())
    }

    fn inc_active(&mut self, child: &Child) -> io::Result<()> {
        *self.group_live.entry(child.group.clone()).or_insert(0) += 1;
        self.sync_listener_watch(&child.group)
    }

    fn dec_active(&mut self, child: &Child) -> io::Result<()> {
        self.ordered_stops.remove(child);
        if let Some(count) = self.group_live.get_mut(&child.group) {
            *count -= 1;
            if *count == 0 {
                self.group_live.remove(&child.group);
            }
        }
        self.sync_listener_watch(&child.group)
    }

    pub(super) fn close(&mut self, group: Group) -> Event {
        if self.listener(&group).is_some()
            && let Some(listener) = self.listeners.remove(group.name.as_str())
        {
            for socket in listener.sockets() {
                self.tokens.remove(&socket.watch.token());
            }
        }
        Event::Closed(group)
    }

    fn fail_active_start(
        &mut self,
        child: &Child,
        refusal: Refusal,
        notices: &mut Vec<ChildNotice>,
    ) {
        let _ = self.dec_active(child);
        notices.push(ChildNotice::ClaimReleased(child.clone()));
        notices.push(ChildNotice::Event(Event::Refused(child.clone(), refusal)));
    }

    fn begin_spawn(
        &mut self,
        poll: &Readiness,
        mut launch: Launch,
        program: PathBuf,
        pending_signal: Option<i32>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let child = launch.child();
        if self.listener(&launch.group).is_none() {
            return self.fail_active_start(&child, Refusal::UnknownGroup, notices);
        }
        if let Some(address) = self.listener_addr(&launch.group) {
            for arg in &mut launch.args {
                if arg == "{origin}" {
                    *arg = format!("http://{address}");
                }
            }
        }
        match self.start_program(launch, &program, pending_signal) {
            Ok((spawn::StartOutcome::Started(spawned), prepared)) => {
                self.finish_started_sync(poll, child, spawned, prepared, pending_signal, notices);
            }
            Ok((spawn::StartOutcome::Pending(pending_spawn), prepared)) => {
                self.install_pending(
                    poll,
                    child,
                    pending_spawn,
                    prepared,
                    pending_signal,
                    notices,
                );
            }
            Err(error) => {
                self.fail_active_start(&child, Refusal::Spawn(error.to_string()), notices);
            }
        }
    }

    fn finish_started_sync(
        &mut self,
        poll: &Readiness,
        child: Child,
        spawned: spawn::Spawned,
        mut prepared: PreparedChild,
        pending_signal: Option<i32>,
        notices: &mut Vec<ChildNotice>,
    ) {
        let running = RunningChild {
            process: spawned,
            group: prepared.cgroup.take(),
            status: None,
            oom_kills: None,
        };
        let watch = match poll.watch_exit(&running.process) {
            Ok(watch) => watch,
            Err(error) => return self.refuse_started(&child, error, running, notices),
        };
        if let Some(signal) = pending_signal {
            let _ = running.signal(signal);
        }
        let mut exits = Vec::new();
        self.promote_started(child, running, watch, prepared, &mut exits, notices);
        self.already_exited.extend(exits);
    }

    fn spawn_scheduled(
        &mut self,
        poll: &Readiness,
        effect: Option<control::Effect>,
        notices: &mut Vec<ChildNotice>,
    ) -> bool {
        let (child, signal) = match effect {
            Some(control::Effect::Spawn(child, signal)) => (child, signal),
            Some(control::Effect::None) | None => return false,
            _ => {
                self.control.invalid("unexpected spawn effect");
                return false;
            }
        };
        let Some(queued) = self.start_queue.remove(&child) else {
            self.control
                .invalid("supervisor scheduled an unknown launch");
            return false;
        };
        self.begin_spawn(
            poll,
            queued.launch,
            queued.program,
            signal.number(),
            notices,
        );
        true
    }

    fn pump_start_queue(&mut self, poll: &Readiness, notices: &mut Vec<ChildNotice>) {
        while !self.start_queue.is_empty() {
            let next = self.control.dispatch(0, control::Input::NextStart);
            if !self.spawn_scheduled(poll, next, notices) {
                break;
            }
        }
    }

    pub(super) fn inventory_for_hello(&mut self) -> Option<(Vec<ChildState>, Vec<Group>)> {
        let children = self.control.inventory()?;
        let mut cold = Vec::new();
        for (name, listener) in &mut self.listeners {
            if listener.sockets().next().is_none() {
                continue;
            }
            let group = Group {
                name: name.to_string(),
                incarnation: listener.incarnation,
            };
            let serving = self.group_live.get(&group).copied().unwrap_or(0) > 0;
            if !serving && listener.readable() {
                listener.reported = true;
                listener.disarm();
                cold.push(group);
            }
        }
        Some((children, cold))
    }

    pub(super) fn step(
        &mut self,
        poll: &Readiness,
        events: &[ReadyEvent],
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        let mut exec_ready = Vec::new();
        let mut pending_exited = Vec::new();
        let mut exits = std::mem::take(&mut self.already_exited);
        let mut arrivals = Vec::new();

        for event in events {
            match self.tokens.get(&event.token()) {
                Some(WatchTarget::ExecPipe(child)) => exec_ready.push(child.clone()),
                Some(WatchTarget::PendingExit(child)) => pending_exited.push(child.clone()),
                Some(WatchTarget::ChildExit(child)) => exits.push(child.clone()),
                Some(WatchTarget::Listener(group)) => arrivals.push(group.clone()),
                None => {}
            }
        }

        for child in &exec_ready {
            let exit_fired = pending_exited.contains(child);
            self.poll_pending_exec(child, exit_fired, &mut exits, notices)?;
        }
        for child in &pending_exited {
            if self.pending.contains_key(child) {
                self.poll_pending_exec(child, true, &mut exits, notices)?;
            }
        }
        if !exec_ready.is_empty() || !pending_exited.is_empty() {
            self.pump_start_queue(poll, notices);
        }

        for child in exits {
            if self.draining.contains_key(&child) {
                self.complete_unconfirmed(poll, &child, notices)?;
            } else {
                self.complete_child_exit(poll, &child, notices)?;
            }
        }

        for group in arrivals {
            let serving = self.group_live_count(&group) > 0;
            let arrived = self.listener_mut(&group).is_some_and(|listener| {
                if !listener.reported && !serving && listener.readable() {
                    listener.reported = true;
                    listener.disarm();
                    true
                } else {
                    false
                }
            });
            if arrived {
                notices.push(ChildNotice::Event(Event::Arrived(group)));
            }
        }
        self.retry_failed_cleanup(notices)
    }

    fn complete_child_exit(
        &mut self,
        poll: &Readiness,
        child: &Child,
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        let Some(Some(process)) = self.children.get_mut(child) else {
            return Ok(());
        };
        if let Some(watch) = process.watch.take() {
            self.tokens.remove(&watch.token());
        }
        let running = process.child.as_mut().expect("a live child");
        running.reap_leader()?;
        if let Some(group) = &running.group
            && !group.empty()?
        {
            let watch = poll.watch(group.event_fd(), CHANGE)?;
            self.tokens
                .insert(watch.token(), WatchTarget::ChildExit(child.clone()));
            process.watch = Some(watch);
            return Ok(());
        }
        let oom_kills = running.oom_kills;
        let status = process.child.take().expect("a live child").finish()?;
        self.ended(child, status, oom_kills, notices)
    }
}
