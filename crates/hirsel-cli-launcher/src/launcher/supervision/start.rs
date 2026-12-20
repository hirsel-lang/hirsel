use super::{
    Child, ChildNotice, ChildSupervisor, End, Event, Mode, PreparedChild, Process, Refusal,
    RunningChild, Status, Watch, WatchTarget, cgroup, control, pending, spawn, spawn_child,
};
use crate::launcher::{
    Images,
    ready::Readiness,
    session::{Launch, Phase, Selection},
};
use std::io;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};

mod ownership;

pub(in crate::launcher) enum StartCheck {
    Existing(Phase),
    Pending,
    Refused(Refusal),
    Ready(PathBuf),
}

impl ChildSupervisor {
    pub(in crate::launcher) fn start_reserved(
        &mut self,
        poll: &Readiness,
        launch: Launch,
        program: PathBuf,
        notices: &mut Vec<ChildNotice>,
    ) {
        let child = launch.child();
        if let Err(error) = self.inc_active(&child) {
            notices.push(ChildNotice::ClaimReleased(child.clone()));
            notices.push(ChildNotice::Event(Event::Refused(
                child,
                Refusal::Spawn(error.to_string()),
            )));
            return;
        }
        let Mode::Serving(_, serve) = &launch.mode;
        let selection = Selection {
            generation: launch.generation,
            activation: serve.activation,
            assembly: launch.assembly.clone(),
        };
        self.control
            .record(control::Change::Reserved(&child, Some(selection)));
        self.start_queue
            .insert(child.clone(), super::QueuedStart { launch, program });
        let next = self
            .control
            .dispatch(0, control::Input::Schedule(&child, control::Signal::None));
        self.spawn_scheduled(poll, next, notices);
    }

    pub(in crate::launcher) fn check_start(
        &mut self,
        launch: &Launch,
        images: &impl Images,
    ) -> StartCheck {
        let child = launch.child();
        if self.failed_cleanup.contains_key(&child) {
            return StartCheck::Refused(Refusal::Held);
        }
        match self.control.child_phase(&child) {
            None | Some(Some(Phase::Pending)) => return StartCheck::Pending,
            Some(Some(phase)) => return StartCheck::Existing(phase),
            Some(None) => {}
        }
        let refusal = match self.listener(&launch.group) {
            None => Some(Refusal::UnknownGroup),
            Some(listener)
                if listener.stream.is_some() && self.group_live_count(&launch.group) != 0 =>
            {
                Some(Refusal::Held)
            }
            Some(_) => None,
        };
        if let Some(why) = refusal {
            return StartCheck::Refused(why);
        }
        let Ok(assembly) = <[u8; 32]>::try_from(launch.assembly.as_slice()) else {
            return StartCheck::Refused(Refusal::Image("assembly must be 32 bytes".into()));
        };
        let Mode::Serving(_, serve) = &launch.mode;
        match self
            .control
            .dispatch(0, control::Input::Claim(&child, serve.candidate))
        {
            Some(control::Effect::Claimed(true)) => {}
            Some(control::Effect::Claimed(false)) => return StartCheck::Refused(Refusal::Held),
            None => return StartCheck::Pending,
            _ => {
                self.control.invalid("unexpected Store claim decision");
                return StartCheck::Pending;
            }
        }
        match images.resolve(assembly) {
            Ok(program) => StartCheck::Ready(program),
            Err(why) => {
                self.release_claim(&child);
                StartCheck::Refused(Refusal::Image(why))
            }
        }
    }

    pub(in crate::launcher) fn record_refusal(&mut self, child: &Child) {
        self.control.record(control::Change::Refused(child));
    }

    pub(in crate::launcher) fn acknowledge(&mut self, child: &Child) {
        if matches!(self.children.get(child), Some(None)) {
            self.control.record(control::Change::Acknowledged(child));
            self.children.remove(child);
        }
    }

    pub(in crate::launcher) fn release_claim(&mut self, child: &Child) {
        self.control
            .dispatch(0, control::Input::ReleaseClaim(child));
    }

    pub(super) fn start_program(
        &mut self,
        launch: Launch,
        program: &Path,
        pending_signal: Option<i32>,
    ) -> io::Result<(spawn::StartOutcome, PreparedChild)> {
        let Some(binding) = self.listener(&launch.group) else {
            return Err(io::Error::other("serving binding is no longer live"));
        };
        if binding.stream.is_some()
            && (self.group_live_count(&launch.group) != 1 || pending_signal.is_some())
        {
            return Err(io::Error::other(
                "stream listener requires an exclusive live child",
            ));
        }
        let stream = binding
            .stream
            .as_ref()
            .map(|s| s.listener.as_fd().try_clone_to_owned())
            .transpose()?;
        let supervision = self.serving_evidence(&launch, stream.is_some())?;
        let scratch = self.scratch_of(&launch.group);
        spawn_child(
            self.cgroup_root.as_deref(),
            &self.groups,
            &scratch,
            &launch,
            program,
            stream,
            supervision.as_ref(),
        )
    }

    pub(super) fn promote_started(
        &mut self,
        child: Child,
        running: RunningChild,
        watch: Watch,
        prepared: PreparedChild,
        exits: &mut Vec<Child>,
        notices: &mut Vec<ChildNotice>,
    ) {
        if watch.is_exited() {
            exits.push(child.clone());
        }
        self.tokens
            .insert(watch.token(), WatchTarget::ChildExit(child.clone()));
        if let Some(listener) = self.listener_mut(&child.group) {
            listener.reported = false;
        }
        self.children.insert(
            child.clone(),
            Some(Process {
                watch: Some(watch),
                child: Some(running),
                _prepared: prepared,
            }),
        );
        self.control.record(control::Change::Started(&child));
        notices.push(ChildNotice::Event(Event::Launched(child, Phase::Started)));
    }

    pub(in crate::launcher) fn signal(&mut self, child: &Child, signal: i32) {
        if self.deliver_signal(child, signal) && signal == libc::SIGTERM {
            self.ordered_stops.insert(child.clone());
        }
    }

    fn deliver_signal(&mut self, child: &Child, signal: i32) -> bool {
        if let Some(Some(Process {
            child: Some(running),
            ..
        })) = self.children.get(child)
        {
            return running.signal(signal).is_ok() && running.status.is_none();
        }
        if let Some(child) = self.draining.get(child) {
            return child.running.signal(signal).is_ok() && child.running.status.is_none();
        }
        if let Some(entry) = self.pending.get(child) {
            return if let Some(control::Effect::Signal(sig)) = self.control.dispatch_until(
                entry.op,
                control::Input::Signalled(control::Signal::requested(signal)),
                cgroup::drain_deadline(),
            ) {
                let delivered = sig.number();
                entry
                    .spawn
                    .as_ref()
                    .is_none_or(|spawn| spawn.signal(delivered.expect("signal effect")).is_ok())
                    && delivered == Some(signal)
            } else {
                false
            };
        }
        if self.start_queue.contains_key(child) {
            return self
                .control
                .dispatch_until(
                    0,
                    control::Input::SignalQueued(child, control::Signal::requested(signal)),
                    cgroup::drain_deadline(),
                )
                .is_some();
        }
        false
    }

    /// Whether a connection waits on the group's listeners, marking the
    /// arrival as reported so the cold watch does not announce it again.
    fn sample_listener(&mut self, child: &Child) -> bool {
        self.listener_mut(&child.group).is_some_and(|listener| {
            listener.reported = listener.readable();
            listener.reported
        })
    }

    fn finish_end(
        &mut self,
        child: &Child,
        end: End,
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        self.control.record(control::Change::Ended(child, &end));
        self.dec_active(child)?;
        notices.push(ChildNotice::ClaimReleased(child.clone()));
        notices.push(ChildNotice::Event(Event::Ended(child.clone(), end)));
        Ok(())
    }

    pub(super) fn ended(
        &mut self,
        child: &Child,
        status: Status,
        oom_kills: Option<u64>,
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        self.retire_exclusive(child)?;
        self.children.insert(child.clone(), None);
        let end = End {
            status,
            readable: self.sample_listener(child),
            oom_kills,
            ordered_stop: self.ordered_stops.contains(child),
        };
        self.finish_end(child, end, notices)
    }

    pub(super) fn ended_unconfirmed(
        &mut self,
        child: &Child,
        oom_kills: Option<u64>,
        notices: &mut Vec<ChildNotice>,
    ) -> io::Result<()> {
        self.children.insert(child.clone(), None);
        let end = End {
            status: Status::Unconfirmed,
            readable: self.sample_listener(child),
            oom_kills,
            ordered_stop: self.ordered_stops.contains(child),
        };
        self.finish_end(child, end, notices)
    }
}

impl Drop for ChildSupervisor {
    fn drop(&mut self) {
        self.tokens.clear();
        self.start_queue.clear();
        let deadline = cgroup::drain_deadline();
        for (_, mut entry) in self.pending.drain() {
            entry.error_watch.take();
            entry.pidfd_watch.take();
            if let Some(group) = entry.prepared.cgroup.take() {
                pending::Cleanup::pending(group, entry.spawn.take()).teardown(deadline);
            } else if let Some(spawn) = entry.spawn.take() {
                spawn.kill_and_reap();
            }
        }
        for (_, cleanup) in self.failed_cleanup.drain() {
            cleanup.teardown(deadline);
        }
        for (_, entry) in self.draining.drain() {
            drop(entry.watch);
            let _ = entry.running.terminate(deadline);
        }
        for (_, process) in self.children.drain() {
            if let Some(mut process) = process
                && let Some(child) = process.child.take()
            {
                process.watch.take();
                let _ = child.terminate(deadline);
            }
        }
    }
}
