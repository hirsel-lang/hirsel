use super::ready::{NONE, READ, Readiness, ReadyEvent, WRITE, Watch};
use super::seat::{Credentials, bucket_rights, checkpoint_rights};
use super::secret_rights::SecretDelivery;
use super::session::{Child, End, Event, Launch, Refusal, Seat, Status};
use super::supervision::{ChildProgram, StartCheck};
use super::{above_launch_slots, spawn, wait_pid};
use crate::launcher::spawn::layout::Journal as JournalSlot;
use hirsel_core_net::ingress::{IngressStart, JOURNAL_ENV, journal_designation};
use std::collections::{BTreeMap, VecDeque};
use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, AsRawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;

pub(super) const SOCKET: &str = "fleet-journal.sock";

#[derive(Clone, Debug)]
pub(super) struct Config {
    plan: String,
    op_ms: u64,
    lanes: (u64, u64),
    janitor_share: u64,
}

struct Running {
    incarnation: u64,
    home: Seat,
    process: spawn::Spawned,
    exit: Watch,
    start: IngressStart,
    rights: Watch,
    confirmed: bool,
    secret_delivery: Option<SecretDelivery>,
}

struct WaitingOffer {
    child: Child,
    launch: Launch,
    program: ChildProgram,
    pending_signal: Option<i32>,
}

pub(super) struct SlotStreams {
    pub(super) data: UnixStream,
    pub(super) control: UnixStream,
    pub(super) object: UnixStream,
}

struct InFlightOffer {
    child: Child,
    launch: Launch,
    program: ChildProgram,
    streams: SlotStreams,
    pending_signal: Option<i32>,
}

pub(super) struct GrantedSlot {
    pub(super) launch: Launch,
    pub(super) program: ChildProgram,
    pub(super) streams: SlotStreams,
    pub(super) pending_signal: Option<i32>,
}

pub(super) enum DecisionOutcome {
    Granted(GrantedSlot),
    Refused(Child, String),
    Missing,
}

pub(super) struct Journal {
    program: Option<(PathBuf, Config)>,
    cwd: PathBuf,
    running: Option<Running>,
    next_session: u64,
    next_transfer: u64,
    waiting: VecDeque<WaitingOffer>,
    in_flight: BTreeMap<u64, InFlightOffer>,
    failures: super::seat::BucketLog,
}

pub(super) fn command(program: &std::path::Path) -> io::Result<Command> {
    let mut command = crate::child_env::helper_command(program);
    // SAFETY: getpid has no failure.
    let parent = unsafe { libc::getpid() };
    command.env(JOURNAL_ENV, journal_designation(parent));
    hirsel_host_tools::launch::services(program)?.designate(&mut command)?;
    Ok(command)
}

impl Journal {
    pub(super) fn new(program: Option<(PathBuf, Config)>, cwd: PathBuf) -> Self {
        Self {
            program,
            cwd,
            running: None,
            next_session: 1,
            next_transfer: 1,
            waiting: VecDeque::new(),
            in_flight: BTreeMap::new(),
            failures: super::seat::BucketLog::new("hirsel launcher: journal slots"),
        }
    }

    pub(super) fn enabled(&self) -> bool {
        self.program.is_some()
    }

    pub(super) fn is_pending(&self, child: &Child) -> bool {
        self.waiting.iter().any(|offer| &offer.child == child)
            || self.in_flight.values().any(|offer| &offer.child == child)
    }

    pub(super) fn signal(&mut self, child: &Child, signal: i32) -> bool {
        if let Some(offer) = self.waiting.iter_mut().find(|o| &o.child == child) {
            if signal == libc::SIGKILL || offer.pending_signal.is_none() {
                offer.pending_signal = Some(signal);
            }
            return true;
        }
        if let Some(offer) = self.in_flight.values_mut().find(|o| &o.child == child) {
            if signal == libc::SIGKILL || offer.pending_signal.is_none() {
                offer.pending_signal = Some(signal);
            }
            return true;
        }
        false
    }

    pub(super) fn offered_generations(&self) -> impl Iterator<Item = [u8; 32]> + '_ {
        let waiting = self.waiting.iter().map(|offer| &offer.launch);
        let in_flight = self.in_flight.values().map(|offer| &offer.launch);
        waiting
            .chain(in_flight)
            .map(|launch| launch.generation)
            .filter(|generation| *generation != [0; 32])
    }

    pub(super) fn on_hello(&mut self) -> Vec<Child> {
        let mut released = Vec::new();
        for offer in self.waiting.drain(..) {
            released.push(offer.child);
        }
        for (_, offer) in std::mem::take(&mut self.in_flight) {
            released.push(offer.child);
        }
        self.end();
        released
    }

    pub(super) fn start(
        &mut self,
        poll: &Readiness,
        incarnation: u64,
        seat: Seat,
        bucket: Option<&Credentials>,
    ) -> (Vec<Event>, Vec<Child>) {
        if self
            .running
            .as_ref()
            .is_some_and(|r| r.incarnation == incarnation)
        {
            return (Vec::new(), Vec::new());
        }
        let (mut events, released) = self.fail_pending("journal helper restarted");
        self.end();
        let session = self.next_session;
        self.next_session += 1;
        match self.spawn(poll, incarnation, session, &seat, bucket) {
            Ok(running) => {
                self.running = Some(running);
                events.push(Event::JournalConnected(session));
            }
            Err(error) => {
                eprintln!("hirsel launcher: cannot start fleet_janitor: {error}");
                events.push(Event::JournalEnded(
                    incarnation,
                    End {
                        status: Status::Code(127),
                        report: None,
                        readable: false,
                        oom_kills: None,
                        ordered_stop: false,
                    },
                ));
            }
        }
        (events, released)
    }

    fn spawn(
        &self,
        poll: &Readiness,
        incarnation: u64,
        session: u64,
        seat: &Seat,
        bucket: Option<&Credentials>,
    ) -> io::Result<Running> {
        let (program, config) = self
            .program
            .as_ref()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no installed fleet_janitor"))?;
        let mut catalog = crate::host::connect_socket(&self.cwd, SOCKET)?;
        catalog.write_all(&session.to_le_bytes())?;
        let (mut start, rights) = IngressStart::pair()?;
        let mut command = command(program)?;
        command.args([
            config.plan.clone(),
            config.op_ms.to_string(),
            config.lanes.0.to_string(),
            config.lanes.1.to_string(),
            config.janitor_share.to_string(),
        ]);
        let mut resolver = hirsel_host_tools::launch::resolver::Ceiling::default();
        let mut seat_rights = bucket_rights(seat, bucket, &mut resolver, &self.cwd)?;
        seat_rights.extend(checkpoint_rights(&self.cwd, None)?);
        let null = File::options().read(true).open("/dev/null")?;
        let mut slots = vec![
            (above_launch_slots(null.as_raw_fd())?, JournalSlot::Stdin),
            (
                above_launch_slots(libc::STDOUT_FILENO)?,
                JournalSlot::Stdout,
            ),
            (
                above_launch_slots(libc::STDERR_FILENO)?,
                JournalSlot::Stderr,
            ),
            (above_launch_slots(rights.as_raw_fd())?, JournalSlot::Rights),
            (
                above_launch_slots(catalog.as_raw_fd())?,
                JournalSlot::Control,
            ),
        ];
        if resolver.needed() {
            let channel = resolver.start(&mut command, None)?;
            slots.push((
                above_launch_slots(channel.as_raw_fd())?,
                JournalSlot::Resolver,
            ));
        }
        let mut secret_delivery = SecretDelivery::prepare(
            poll,
            &mut command,
            &mut slots,
            JournalSlot::Secrets,
            &seat_rights,
        )?;
        let process = spawn::start(&command, &self.cwd, slots, None, false)?;
        drop((rights, catalog));
        let prepared = (|| {
            start.challenge(process.pid() as u32)?;
            secret_delivery.watch.set(WRITE)?;
            let exit = poll.watch_exit(&process)?;
            let rights_watch = poll.watch(start.as_raw_fd(), READ)?;
            Ok::<_, io::Error>((exit, rights_watch))
        })();
        match prepared {
            Ok((exit, rights_watch)) => Ok(Running {
                incarnation,
                home: seat.clone(),
                process,
                exit,
                start,
                rights: rights_watch,
                confirmed: false,
                secret_delivery: Some(secret_delivery),
            }),
            Err(error) => {
                let _ = process.signal(libc::SIGKILL);
                let _ = wait_pid(process.pid());
                Err(error)
            }
        }
    }

    pub(super) fn offer(
        &mut self,
        launch: Launch,
        program: ChildProgram,
    ) -> Result<Vec<Event>, String> {
        if self.running.is_none() {
            return Err("journal helper is not running".into());
        }
        let child = launch.child();
        self.waiting.push_back(WaitingOffer {
            child,
            launch,
            program,
            pending_signal: None,
        });
        Ok(self.flush_waiting())
    }

    fn flush_waiting(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let Some(running) = self.running.as_ref().filter(|r| r.confirmed) else {
            return events;
        };
        while let Some(offer) = self.waiting.pop_front() {
            let triple = (|| {
                let (place_data, helper_data) = UnixStream::pair()?;
                let (place_ctrl, helper_ctrl) = UnixStream::pair()?;
                let (place_obj, helper_obj) = UnixStream::pair()?;
                place_data.set_nonblocking(true)?;
                place_ctrl.set_nonblocking(true)?;
                place_obj.set_nonblocking(true)?;
                let transfer = self.next_transfer;
                self.next_transfer += 1;
                running.start.transfer(
                    transfer,
                    &[helper_data.as_fd(), helper_ctrl.as_fd(), helper_obj.as_fd()],
                )?;
                Ok::<_, io::Error>((
                    transfer,
                    SlotStreams {
                        data: place_data,
                        control: place_ctrl,
                        object: place_obj,
                    },
                ))
            })();
            match triple {
                Ok((transfer, streams)) => {
                    let child = offer.child.clone();
                    self.in_flight.insert(
                        transfer,
                        InFlightOffer {
                            child: offer.child,
                            launch: offer.launch,
                            program: offer.program,
                            streams,
                            pending_signal: offer.pending_signal,
                        },
                    );
                    events.push(Event::JournalOffered(transfer, child));
                }
                Err(error) => {
                    if error.kind() == io::ErrorKind::WouldBlock {
                        self.waiting.push_front(offer);
                    } else {
                        self.waiting.push_front(offer);
                    }
                    break;
                }
            }
        }
        events
    }

    /// Sends fork links behind every journal transfer because the helper takes
    /// transfers in order and drops unread older datagrams.
    pub(super) fn offer_fork(&mut self, links: usize) -> io::Result<(Seat, u64, Vec<UnixStream>)> {
        let running = self
            .running
            .as_ref()
            .filter(|r| r.confirmed && self.waiting.is_empty() && self.in_flight.is_empty())
            .ok_or_else(|| io::Error::from(io::ErrorKind::WouldBlock))?;
        let (mut workers, mut helpers) = (Vec::new(), Vec::new());
        for _ in 0..links {
            let (worker, helper) = UnixStream::pair()?;
            workers.push(worker);
            helpers.push(helper);
        }
        let transfer = self.next_transfer;
        let fds: Vec<_> = helpers.iter().map(|h| h.as_fd()).collect();
        running.start.transfer(transfer, &fds)?;
        self.next_transfer += 1;
        Ok((running.home.clone(), transfer, workers))
    }

    pub(super) fn decide(
        &mut self,
        transfer: u64,
        child: &Child,
        reason: Option<String>,
    ) -> DecisionOutcome {
        let Some(offer) = self.in_flight.remove(&transfer) else {
            return DecisionOutcome::Missing;
        };
        if &offer.child != child {
            return DecisionOutcome::Refused(offer.child, "journal decision child mismatch".into());
        }
        if let Some(why) = reason {
            let place = offer.launch.place.map(|(place, _)| place);
            self.failures.failed(&why, place);
            return DecisionOutcome::Refused(offer.child, why);
        }
        if offer.pending_signal == Some(libc::SIGKILL) {
            return DecisionOutcome::Refused(offer.child, "child killed before start".into());
        }
        DecisionOutcome::Granted(GrantedSlot {
            launch: offer.launch,
            program: offer.program,
            streams: offer.streams,
            pending_signal: offer.pending_signal,
        })
    }

    pub(super) fn turn(&mut self, events: &[ReadyEvent]) -> io::Result<(Vec<Event>, Vec<Child>)> {
        self.failures.flush();
        let mut out_events = Vec::new();
        let mut lost = false;
        let mut confirmed_now = false;
        if let Some(running) = &mut self.running {
            if let Some(delivery) = running.secret_delivery.as_mut()
                && delivery.watch.fired(events)
            {
                match delivery.send() {
                    Ok(false) => {}
                    Ok(true) => running.secret_delivery = None,
                    Err(error) => {
                        eprintln!(
                            "hirsel launcher: cannot deliver fleet_janitor secret rights: {error}"
                        );
                        running.secret_delivery = None;
                        lost = true;
                    }
                }
            }
            if !running.confirmed && running.rights.fired(events) {
                match running.start.confirm() {
                    Ok(()) => {
                        running.confirmed = true;
                        running.rights.set(NONE)?;
                        confirmed_now = true;
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                    Err(_) => lost = true,
                }
            }
            lost |= running.exit.fired(events);
        }
        if lost {
            let Running {
                incarnation,
                process,
                exit,
                rights,
                secret_delivery,
                ..
            } = self.running.take().expect("checked above");
            drop((exit, rights, secret_delivery));
            let _ = process.signal(libc::SIGKILL);
            let status = match wait_pid(process.pid()) {
                Ok(status) => match (
                    status.code(),
                    std::os::unix::process::ExitStatusExt::signal(&status),
                ) {
                    (Some(code), _) => Status::Code(code),
                    (None, Some(signal)) => Status::Signal(signal),
                    (None, None) => Status::Code(-1),
                },
                Err(_) => Status::Code(-1),
            };
            let (failed_events, released) = self.fail_pending("journal helper ended");
            out_events.extend(failed_events);
            out_events.push(Event::JournalEnded(
                incarnation,
                End {
                    status,
                    report: None,
                    readable: false,
                    oom_kills: None,
                    ordered_stop: false,
                },
            ));
            return Ok((out_events, released));
        }
        if confirmed_now {
            out_events.extend(self.flush_waiting());
        }
        Ok((out_events, Vec::new()))
    }

    fn fail_pending(&mut self, why: &str) -> (Vec<Event>, Vec<Child>) {
        let mut events = Vec::new();
        let mut released = Vec::new();
        for offer in self.waiting.drain(..) {
            released.push(offer.child.clone());
            events.push(Event::Refused(offer.child, Refusal::Spawn(why.into())));
        }
        for (_, offer) in std::mem::take(&mut self.in_flight) {
            released.push(offer.child.clone());
            events.push(Event::Refused(offer.child, Refusal::Spawn(why.into())));
        }
        (events, released)
    }

    fn end(&mut self) {
        if let Some(running) = self.running.take() {
            drop((running.exit, running.rights, running.secret_delivery));
            let _ = running.process.signal(libc::SIGKILL);
            let _ = wait_pid(running.process.pid());
        }
    }
}

impl Drop for Journal {
    fn drop(&mut self) {
        self.end();
    }
}

impl<I: super::Images> super::Launcher<I> {
    pub(super) fn signal_child(&mut self, child: &Child, sig: i32) {
        if !self.journal.signal(child, sig) {
            self.supervisor.signal(child, sig);
        }
    }

    pub(super) fn start(&mut self, launch: Launch) {
        self.start_mode(launch, false);
    }

    pub(super) fn start_mode(&mut self, launch: Launch, claim: bool) {
        let child = launch.child();
        child.wake_mark("launcher_start_received");
        if claim && !super::handover::allowed(&launch) {
            return self.emit(Event::Refused(child, Refusal::Mismatch));
        }
        if self.journal.is_pending(&child) {
            return;
        }
        let program = match self
            .supervisor
            .check_start(&launch, &mut self.objects.images)
        {
            StartCheck::Existing(phase, install_reply) => {
                self.emit(Event::Launched(child.clone(), phase));
                if let Some(reply) = install_reply {
                    self.emit(Event::Placed(child, reply));
                }
                return;
            }
            StartCheck::Pending => return,
            StartCheck::Refused(why) => return self.emit(Event::Refused(child, why)),
            StartCheck::Ready(ChildProgram::Application(image, _)) if claim => {
                if image.services.handover.is_none() || image.place().is_some() {
                    self.supervisor.release_claim(&child);
                    return self.emit(Event::Refused(
                        child,
                        Refusal::Image(
                            "live handover requires an unrecorded dedicated Handover launch".into(),
                        ),
                    ));
                }
                ChildProgram::Application(image, true)
            }
            StartCheck::Ready(program) => program,
        };
        child.wake_mark("launcher_start_checked");
        if let Some((launch, program)) = self.offer_journal(launch, program) {
            let mut notices = Vec::new();
            self.supervisor
                .start_reserved(&self.poll, launch, program, None, None, &mut notices);
            self.apply_notices(notices);
        }
    }

    fn offer_journal(
        &mut self,
        launch: Launch,
        program: ChildProgram,
    ) -> Option<(Launch, ChildProgram)> {
        if !self.journal.enabled()
            || launch.recording.is_some()
            || !matches!(
                &launch.mode,
                super::session::Mode::Serving(..)
                    | super::session::Mode::StoreControl(..)
                    | super::session::Mode::Install(..)
            )
            || launch.seat.is_none()
        {
            return Some((launch, program));
        }
        let child = launch.child();
        match self.journal.offer(launch, program) {
            Ok(events) => self.session.extend(events),
            Err(why) => {
                self.supervisor.release_claim(&child);
                self.emit(Event::Refused(child, Refusal::Spawn(why)));
            }
        }
        None
    }

    pub(super) fn hello_journal(&mut self) {
        for child in self.journal.on_hello() {
            self.supervisor.release_claim(&child);
        }
    }

    pub(super) fn start_journal(
        &mut self,
        incarnation: u64,
        endpoint: String,
        region: String,
        bucket: String,
        prefix: String,
    ) {
        let seat = Seat {
            endpoint,
            region,
            bucket,
            prefix,
        };
        let (events, released) = self.journal.start(
            &self.poll,
            incarnation,
            seat,
            self.supervisor.bucket.as_ref(),
        );
        for child in released {
            self.supervisor.release_claim(&child);
        }
        self.journal_changed(&events);
        self.session.extend(events);
    }

    fn journal_changed(&mut self, events: &[Event]) {
        if events
            .iter()
            .any(|e| matches!(e, Event::JournalEnded(..) | Event::JournalConnected(_)))
        {
            self.end_fork_offer();
        }
    }

    pub(super) fn journal_decision(&mut self, transfer: u64, child: Child, reason: Option<String>) {
        match self.journal.decide(transfer, &child, reason) {
            DecisionOutcome::Granted(slot) => {
                let mut notices = Vec::new();
                self.supervisor.start_reserved(
                    &self.poll,
                    slot.launch,
                    slot.program,
                    Some(slot.streams),
                    slot.pending_signal,
                    &mut notices,
                );
                self.apply_notices(notices);
            }
            DecisionOutcome::Refused(child, why) => {
                self.supervisor.release_claim(&child);
                self.emit(Event::Refused(child, Refusal::Spawn(why)));
            }
            DecisionOutcome::Missing => {}
        }
    }

    pub(super) fn turn_journal(&mut self, events: &[ReadyEvent]) -> io::Result<()> {
        let (journal_events, journal_released) = self.journal.turn(events)?;
        for child in journal_released {
            self.supervisor.release_claim(&child);
        }
        self.journal_changed(&journal_events);
        self.session.extend(journal_events);
        Ok(())
    }
}
