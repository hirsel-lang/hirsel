use super::*;
use crate::launcher::spawn::layout::Dev;
use ingress::{Ingress, Notice, WAKE_WAITERS};
use session::{HostCommand, PlaceReady, write_frame};
use std::time::Instant;

use crate::dev_telemetry;
use crate::launch_settings::DevTiming;

use super::store_open::StoreId;

#[cfg(test)]
#[path = "dev_approval.rs"]
mod approval;
#[path = "dev_catalog.rs"]
mod catalog;
pub(super) use catalog::CatalogLink;
pub use catalog::{ClassChild, StartupCause};
#[path = "dev_history.rs"]
pub mod history;
#[cfg(test)]
#[path = "dev_images.rs"]
mod images;
#[cfg(test)]
use images::DevImages;

pub use super::assets::DevAssets;

pub enum Open {
    Ready(Option<DevChild>, Option<PlaceReady>),
    Refused(HostReply),
    Unproved(String),
    FrontRefused(AttachFailure),
}

#[derive(Debug)]
pub enum AttachFailure {
    Capacity { requested: u64, available: u64 },
    Unavailable(&'static str),
}

struct DevEndpoint {
    stream: UnixStream,
    input: Vec<u8>,
    closed: bool,
    history: Option<Box<history::Route>>,
}

impl DevEndpoint {
    fn new(stream: UnixStream) -> io::Result<Self> {
        stream.set_nonblocking(true)?;
        Ok(Self {
            stream,
            input: Vec::new(),
            closed: false,
            history: None,
        })
    }

    fn history_turn(&mut self) {
        while let Some(frame) = self.frame() {
            if let Some(route) = &mut self.history
                && let Ok(HostReply::History(ask, body)) = HostReply::decode(&frame)
            {
                route.answer(ask, &body);
            }
        }
        if !self.closed
            && let Some(command) = self.history.as_mut().and_then(|route| route.issue())
        {
            self.closed = write_frame(&mut self.stream, &command).is_err();
        }
    }

    fn fill(&mut self) {
        let mut buffer = [0; 1 << 16];
        loop {
            match self.stream.read(&mut buffer) {
                Ok(0) => return self.closed = true,
                Ok(n) => self.input.extend_from_slice(&buffer[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => return,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(_) => return self.closed = true,
            }
        }
    }

    fn frame(&mut self) -> Option<Vec<u8>> {
        let size = u32::from_le_bytes(self.input.get(..4)?.try_into().unwrap()) as usize;
        if size > session::MAX_FRAME {
            self.closed = true;
            return None;
        }
        let body = self.input.get(4..4 + size)?.to_vec();
        self.input.drain(..4 + size);
        Some(body)
    }
}

pub struct DevChild {
    timing: DevTiming,
    child: RunningChild,
    endpoint: Option<DevEndpoint>,
    telemetry: Option<dev_telemetry::Reader>,
    front: Option<UnixStream>,
}

enum Role<'a> {
    Plain(&'a TcpListener),
    Serving(&'a Path, RawFd, Option<dev_telemetry::Session>),
}

pub struct DevIngress {
    poll: Readiness,
    ingress: Ingress,
    held: Option<u64>,
    key: Option<String>,
    history: Option<history::History>,
}

impl DevIngress {
    pub fn start(program: Option<&Path>, cwd: &Path, key: Option<&str>) -> io::Result<Self> {
        let program = embedded_host::PlatformHost::resolve(program)?.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "the executable has no embedded platform host",
            )
        })?;
        let cwd = cwd.join("ingress");
        std::fs::create_dir_all(cwd.join("catalog"))?;
        Ok(Self {
            poll: Readiness::new()?,
            ingress: Ingress::new(program, cwd, None, Vec::new(), None, WAKE_WAITERS, true),
            held: None,
            key: key.map(str::to_owned),
            history: None,
        })
    }

    pub fn set_history(&mut self, history: history::History) {
        self.history.get_or_insert(history);
    }

    fn turn(&mut self, wait: Duration) -> io::Result<(bool, Vec<Notice>)> {
        let mut events = [ReadyEvent::EMPTY; 8];
        let wait = self.ingress.timeout().map_or(wait, |due| due.min(wait));
        let count = self.poll.wait(Some(wait), &mut events)?;
        let mut notices = Vec::new();
        let lost = self
            .ingress
            .turn(&self.poll, &events[..count], &mut notices)?;
        let held = self.held.take().filter(|held| {
            !lost
                && !notices.iter().any(|notice| {
                    matches!(notice, Notice::Withdrawn(t) | Notice::Refused(t) | Notice::FrontCapacity(t, ..) | Notice::Ended(t) if t == held)
                })
        });
        self.held = held;
        Ok((lost, notices))
    }

    fn attach(
        &mut self,
        listener: &TcpListener,
        front: UnixStream,
        generation: u64,
        sockets_max: u64,
        deadline: Instant,
        poll: Duration,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<Result<(), AttachFailure>> {
        let (mut sent, mut withdrawing) = (None, false);
        while !stopped() && Instant::now() < deadline {
            let (lost, notices) =
                self.turn(poll.min(deadline.saturating_duration_since(Instant::now())))?;
            if lost {
                (sent, withdrawing) = (None, false);
            }
            for notice in notices {
                match notice {
                    Notice::Attached(transfer) if sent == Some(transfer) => {
                        self.held = sent;
                        return Ok(Ok(()));
                    }
                    Notice::FrontCapacity(transfer, requested, available)
                        if sent == Some(transfer) =>
                    {
                        return Ok(Err(AttachFailure::Capacity {
                            requested,
                            available,
                        }));
                    }
                    Notice::Refused(transfer) | Notice::Ended(transfer)
                        if sent == Some(transfer) =>
                    {
                        return Ok(Err(AttachFailure::Unavailable(
                            "the ingress refused the place's Front",
                        )));
                    }
                    _ => {}
                }
            }
            if sent.is_some() || !self.ingress.ready() {
                continue;
            }
            match self.held {
                Some(_) if withdrawing => {}
                Some(last) => {
                    self.ingress.withdraw(last);
                    withdrawing = true;
                }
                None => {
                    sent = Some(self.ingress.attach(
                        Some(listener),
                        &front,
                        generation,
                        sockets_max,
                        super::ingress::Route::Holder(self.key.as_deref()),
                    )?);
                }
            }
        }
        Ok(Err(AttachFailure::Unavailable(
            "the ingress did not attach the place's Front",
        )))
    }
}

impl DevChild {
    fn drain_telemetry(&mut self) {
        let ended = self.child.status.is_some();
        let result = if ended {
            self.telemetry.take().map(|mut reader| reader.drain(true))
        } else {
            self.telemetry.as_mut().map(|reader| reader.drain(false))
        };
        if let Some(Err(error)) = result {
            self.telemetry = None;
            eprintln!("hirsel dev: telemetry reader stopped: {error}");
        }
    }

    pub fn exited(&mut self) -> io::Result<Option<Status>> {
        if let Some(endpoint) = &mut self.endpoint {
            endpoint.fill();
            endpoint.history_turn();
        }
        if self.child.status.is_none() && self.child.process.exited() {
            self.child.reap_leader()?;
            self.end_history();
        }
        self.drain_telemetry();
        Ok(self.child.status)
    }

    fn end_history(&mut self) {
        if let Some(endpoint) = &mut self.endpoint
            && let Some(mut route) = endpoint.history.take()
        {
            route.teardown();
        }
    }

    fn stop(&mut self) {
        if let Some(endpoint) = &mut self.endpoint
            && let Some(route) = &mut endpoint.history
        {
            route.drain();
            let deadline = Instant::now() + self.timing.stop_grace;
            while !endpoint.closed && Instant::now() < deadline {
                endpoint.fill();
                endpoint.history_turn();
                if endpoint.history.as_ref().is_none_or(|r| r.released()) {
                    break;
                }
                std::thread::sleep(
                    self.timing
                        .poll
                        .min(deadline.saturating_duration_since(Instant::now())),
                );
            }
        }
        let _ = self.child.signal(libc::SIGTERM);
    }
}

impl Drop for DevChild {
    fn drop(&mut self) {
        self.stop();
        let deadline = Instant::now() + self.timing.stop_grace;
        while matches!(self.exited(), Ok(None)) && Instant::now() < deadline {
            std::thread::sleep(
                self.timing
                    .poll
                    .min(deadline.saturating_duration_since(Instant::now())),
            );
        }
        let _ = self.child.signal(libc::SIGKILL);
        if self.child.reap_leader().is_ok() {
            self.end_history();
        }
        self.drain_telemetry();
    }
}

fn spawn_child(
    mut command: Command,
    workdir: &Path,
    role: Role,
    stdout: RawFd,
    timing: DevTiming,
) -> io::Result<DevChild> {
    prepare_environment(&mut command);
    command.env("HIRSEL_HOST_PID", std::process::id().to_string());
    let null = File::open("/dev/null")?;
    let mut slots = vec![
        (above_launch_slots(null.as_raw_fd())?, Dev::Stdin),
        (above_launch_slots(stdout)?, Dev::Stdout),
    ];
    let mut front = None;
    let services = hirsel_host_tools::launch::services(Path::new(command.get_program()))?;
    services.require_unhosted_places()?;
    services.designate(&mut command)?;
    let ceiling = services.resolver;
    match role {
        Role::Plain(listener) => {
            slots.push((above_launch_slots(listener.as_raw_fd())?, Dev::Listener));
            command.env("LISTEN_FDS", "1");
        }
        Role::Serving(_, store, _) => {
            slots.push((above_launch_slots(store)?, Dev::Store));
        }
    }
    let endpoint = if let Role::Serving(scratch, _, _) = &role {
        let (ours, theirs) = UnixStream::pair()?;
        let control = if ceiling.needed() {
            ceiling.start(&mut command, Some(&theirs))?
        } else {
            theirs
        };
        slots.push((above_launch_slots(control.as_raw_fd())?, Dev::Control));
        command
            .env("HIRSEL_CONTROL_FD", "4")
            .env("HIRSEL_SCRATCH", scratch);
        front = Some(spawn::front_session_pair(&mut slots, Dev::Front)?);
        Some(DevEndpoint::new(ours)?)
    } else {
        if ceiling.needed() {
            let control = ceiling.start(&mut command, None)?;
            slots.push((above_launch_slots(control.as_raw_fd())?, Dev::Control));
        }
        None
    };
    let listening = matches!(role, Role::Plain(_));
    let telemetry = if let Role::Serving(_, _, Some(session)) = role {
        dev_telemetry::Reader::attach(session, &mut command, Dev::Telemetry as RawFd)
            .map(|(reader, fd)| {
                slots.push((fd, Dev::Telemetry));
                reader
            })
            .inspect_err(|error| eprintln!("hirsel dev: cannot attach telemetry: {error}"))
            .ok()
    } else {
        None
    };
    let process = spawn::start(&command, workdir, slots, None, listening)?;
    Ok(DevChild {
        timing,
        child: RunningChild {
            process,
            group: None,
            status: None,
            oom_kills: None,
        },
        endpoint,
        front,
        telemetry,
    })
}

pub fn command(
    executable: &Path,
    n_place: u64,
    store: Option<StoreId>,
    generation: Option<u64>,
    predecessor: Option<[u8; 32]>,
    arguments: &[String],
) -> Command {
    let mut command = session(executable);
    command.arg(format!("--hirsel-n-place={n_place}"));
    if let Some(generation) = generation {
        command.arg(format!("--hirsel-generation={generation}"));
    }
    if let Some((hi, lo)) = store {
        command.arg(format!("--hirsel-store-id={hi:016x}{lo:016x}"));
    }
    if let Some(predecessor) = predecessor {
        command.arg(format!(
            "--hirsel-install-predecessor={}",
            hirsel_core_ids::hex::encode(&predecessor)
        ));
    }
    spawn::launch_arguments(&mut command, "--hirsel-dev-store", arguments);
    command
}

pub fn plain(executable: &Path, arguments: &[String]) -> Command {
    let mut command = session(executable);
    command.args(arguments);
    command
}

pub(super) fn session(executable: &Path) -> Command {
    #[expect(
        clippy::disallowed_methods,
        reason = "hirsel dev runs the program in the developer's session, as hirsel run does; spawn_child drops the toolchain's names"
    )]
    let mut command = Command::new(executable);
    command.envs(std::env::vars_os());
    command
}

pub(super) fn prepare_environment(command: &mut Command) {
    strip_launch_environment(command);
    crate::child_env::apply_default_worker_cap(
        command,
        crate::child_env::HELPER_DEFAULT_MAX_WORKERS,
    );
}

pub(super) fn strip_launch_environment(command: &mut Command) {
    let inherited: Vec<_> = command
        .get_envs()
        .filter_map(|(name, value)| value.and(name.to_str()))
        .filter(|name| hirsel_core_net::toolchain_name(name) && !crate::child_env::runtime(name))
        .map(str::to_owned)
        .collect();
    for name in inherited {
        command.env_remove(name);
    }
}

pub fn start_plain(
    command: Command,
    workdir: &Path,
    listener: &TcpListener,
    timing: DevTiming,
) -> io::Result<DevChild> {
    spawn_child(
        command,
        workdir,
        Role::Plain(listener),
        libc::STDERR_FILENO,
        timing,
    )
}

pub fn open(
    command: Command,
    workdir: &Path,
    (ingress, listener, generation): (&mut DevIngress, &TcpListener, u64),
    scratch: &Path,
    store_fd: RawFd,
    validate: impl FnOnce(&PlaceReady) -> Result<(), Box<dyn std::error::Error>>,
    timing: DevTiming,
    telemetry: Option<dev_telemetry::Session>,
    stopped: impl Fn() -> bool,
) -> io::Result<Open> {
    if timing.desk_timeline_bytes != 0 {
        history::allowed(
            timing,
            command.get_envs().any(|(key, value)| {
                value.is_some()
                    && matches!(
                        key.to_str(),
                        Some("HIRSEL_RECORD" | "HIRSEL_RECORD_ID" | "HIRSEL_REPLAY")
                    )
            }),
        )?;
    }
    let mut child = spawn_child(
        command,
        workdir,
        Role::Serving(scratch, store_fd, telemetry),
        libc::STDERR_FILENO,
        timing,
    )?;
    let deadline = Instant::now() + timing.ready;
    while !stopped() && Instant::now() < deadline {
        let (frame, closed) = {
            let endpoint = child.endpoint.as_mut().expect("serving endpoint");
            endpoint.fill();
            (endpoint.frame(), endpoint.closed)
        };
        if let Some(frame) = frame {
            return match HostReply::decode(&frame)? {
                HostReply::Opened(ready) => {
                    let accepted = match ready.accept_with(validate) {
                        Ok(accepted) => accepted,
                        Err(why) => return Ok(Open::Unproved(why.to_string())),
                    };
                    {
                        let endpoint = child.endpoint.as_mut().expect("serving endpoint");
                        endpoint.stream.set_nonblocking(false)?;
                        hirsel_host_tools::socket_option(
                            endpoint.stream.set_write_timeout(Some(
                                timing
                                    .poll
                                    .min(deadline.saturating_duration_since(Instant::now())),
                            )),
                        )?;
                        write_frame(&mut endpoint.stream, &accepted)?;
                        if timing.desk_timeline_bytes != 0
                            && let Some(history) = &ingress.history
                        {
                            endpoint.history = history.open(
                                ingress.key.as_deref().unwrap_or_default(),
                                &ready,
                                timing,
                            );
                            if let Some(command) =
                                endpoint.history.as_mut().and_then(|route| route.issue())
                            {
                                write_frame(&mut endpoint.stream, &command)?;
                            }
                        }
                        endpoint.stream.set_nonblocking(true)?;
                    }
                    let front = child.front.take().expect("serving Front");
                    let poll = timing.poll;
                    if let Err(why) = ingress.attach(
                        listener,
                        front,
                        generation,
                        ready.ingress_sockets,
                        deadline,
                        poll,
                        &stopped,
                    )? {
                        return Ok(Open::FrontRefused(why));
                    }
                    if child.exited()?.is_some() {
                        return Ok(Open::Unproved("place exited after its open reply".into()));
                    }
                    Ok(Open::Ready(Some(child), Some(ready)))
                }
                reply @ (HostReply::Current(..)
                | HostReply::Refused(_)
                | HostReply::StoreMismatch(..)
                | HostReply::Deposed(..)) => Ok(Open::Refused(reply)),
                reply => Ok(Open::Unproved(format!("unexpected open reply: {reply:?}"))),
            };
        }
        if closed {
            return Ok(Open::Unproved("place exited without an open reply".into()));
        }
        std::thread::sleep(
            timing
                .poll
                .min(deadline.saturating_duration_since(Instant::now())),
        );
    }
    Ok(Open::Unproved("place did not send an open reply".into()))
}

#[cfg(test)]
#[path = "dev_packed.rs"]
mod packed;
