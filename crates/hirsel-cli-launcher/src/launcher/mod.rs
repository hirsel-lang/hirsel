pub mod assets;
mod bootstrap;
mod cgroup;
mod cli;
mod control_session;
mod cores_settings;
mod cutovers;
mod flight;
mod front;
pub mod group_dir;
mod handover;
mod hub_calls;
mod ingress;
mod journal;
#[cfg(test)]
mod laws;
mod lifecycle;
mod link;
mod local_bucket;
mod local_opener;
mod package_staging;
pub(crate) mod place_description;
pub mod place_dir;
mod places;
mod ready;
mod reaping;
pub(crate) use reaping::{wait_pid, wait_pid_until};
pub mod sealed;
mod seat;
mod seat_erasure;
mod secret_rights;
pub mod session;
pub mod spawn;
mod stderr_tail;
pub mod store_open;
mod supervision;
#[cfg(test)]
mod supervision_laws;
mod telemetry;
pub mod up;

pub(crate) use cgroup::Lifecycle;

pub fn place_key(name: &str) -> Option<&str> {
    let routable = (1..=128).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~'));
    routable.then_some(name)
}

use control_session::{Conn, ControlSession, PeerPolicy};
use cutovers::Cut;
#[cfg(test)]
use hirsel_core_ids::hex;
use lifecycle::ObjectLifecycle;
use ready::{Readiness, ReadyEvent};
use session::{Attempt, Child, Event, Group, HostCommand, HostReply, Request, Role, Status, Wire};
use std::collections::BTreeSet;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use supervision::Collection;
use supervision::{ChildNotice, ChildSupervisor};

pub fn private_dir(path: PathBuf) -> io::Result<PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::DirBuilder::new().mode(0o700).create(&path) {
        Ok(()) => (),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => (),
        Err(error) => return Err(error),
    }
    let meta = std::fs::symlink_metadata(&path)?;
    if !meta.is_dir() || meta.permissions().mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "host directory must be private",
        ));
    }
    path.canonicalize()
}

pub struct Image {
    sealed: Vec<sealed::Entry>,
    artifact: Artifact,
    services: hirsel_host_tools::launch::Services,
    pub digest: [u8; 32],
    pub assembly: [u8; 32],
    pub recipe: Option<[u8; 32]>,
    pub n_place: u64,
    place: bool,
    recording: bool,
    pub prefix: Vec<String>,
    edge: Option<Arc<EdgeHost>>,
    env: Option<hirsel_core_net::EnvPatterns>,
}

enum Artifact {
    Executable { path: PathBuf, file: ImageFile },
}

pub(crate) struct EdgeHost {
    pub program: PathBuf,
    pub state: PathBuf,
    pub settings: crate::launch_settings::Edge,
    pub certs: Option<crate::launch_settings::CertSettings>,
}

pub const CERTS_ASSEMBLY: [u8; 32] = {
    let mut name = [0; 32];
    let text = b"hirsel certs_host";
    let mut i = 0;
    while i < text.len() {
        name[i] = text[i];
        i += 1;
    }
    name
};

enum ImageFile {
    Verified(File),
    #[cfg(test)]
    Script,
}

pub(crate) trait Images {
    fn dev_image(&self, member: &str, _digest: [u8; 32]) -> Result<Image, String> {
        Err(format!("no local images for dev member {member}"))
    }
    fn resolve(&self, assembly: [u8; 32]) -> Result<Image, String>;
    fn collect(&self, keep: &BTreeSet<[u8; 32]>, checkpoint: &mut dyn FnMut()) -> io::Result<u64>;
}

pub struct Launcher<I> {
    poll: Readiness,
    supervisor: ChildSupervisor,
    pub(super) objects: ObjectLifecycle<I>,
    session: ControlSession,
    hub_calls: hub_calls::HubCalls,
    erasures: seat_erasure::Erasures,
    assets: assets::AssetStager,
    packages: package_staging::PackageStager,
    link: link::Link,
    journal: journal::Journal,
    pub(super) bootstrap: Option<bootstrap::Bootstrap>,
    telemetry: Option<telemetry::Unit>,
    _lock: File,
}

pub fn lock(state: &Path) -> io::Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(state.join("launcher.lock"))?;
    file.try_lock().map_err(|_| {
        io::Error::new(
            io::ErrorKind::WouldBlock,
            "another launcher holds this state directory",
        )
    })?;
    Ok(file)
}

fn readable(fd: RawFd) -> bool {
    let mut record = libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: poll borrows one initialized record and does not wait.
    unsafe { libc::poll(&raw mut record, 1, 0) > 0 && record.revents & libc::POLLIN != 0 }
}

pub fn above_launch_slots(fd: RawFd) -> io::Result<OwnedFd> {
    duplicate_from(fd, hirsel_core_ids::launch::INGRESS_TELEMETRY_SINK_FD + 1)
}

pub(crate) fn duplicate_from(fd: RawFd, minimum: RawFd) -> io::Result<OwnedFd> {
    // SAFETY: fcntl returns a fresh close-on-exec descriptor at or above minimum.
    let raw = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, minimum) };
    if raw < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the descriptor is fresh and owned.
    Ok(unsafe { OwnedFd::from_raw_fd(raw) })
}

impl<I: Images> Launcher<I> {
    #[cfg(test)]
    pub fn new(
        state: &Path,
        lifecycle: Lifecycle,
        open: impl FnOnce() -> io::Result<I>,
    ) -> io::Result<Self> {
        Self::new_with(state, None, lifecycle, open, cgroup::delegated)
    }

    pub(super) fn new_with(
        state: &Path,
        endpoint: Option<&Path>,
        lifecycle: Lifecycle,
        open: impl FnOnce() -> io::Result<I>,
        delegate: impl FnOnce(&Path) -> io::Result<PathBuf>,
    ) -> io::Result<Self> {
        let lock = lock(state)?;
        let default_endpoint = state.join(hirsel_pkg::bundled::OPERATOR_SOCKET);
        let cgroup_root = match lifecycle {
            Lifecycle::Leader => None,
            Lifecycle::Managed if !hirsel_host_tools::CGROUPS => {
                return Err(io::Error::new(
                    io::ErrorKind::Unsupported,
                    "managed launcher requires a delegated cgroup v2 subtree",
                ));
            }
            Lifecycle::Managed => Some(delegate(state)?),
        };
        if let Some(root) = &cgroup_root {
            cgroup::recover(root)?;
            hirsel_host_tools::own_orphans()?;
        }
        let poll = Readiness::new()?;
        let images = open()?;
        let scratch = state.join("scratch");
        private_dir(scratch.clone())?;
        let groups = group_dir::GroupDirs::open(state)?;
        let places = place_dir::PlaceDirs::open(state)?;
        Ok(Self {
            supervisor: ChildSupervisor::new(
                &poll,
                cgroup_root,
                hirsel_rt_host::os::launcher_paths::LauncherPaths {
                    state: state.canonicalize()?,
                    operator: std::path::absolute(endpoint.unwrap_or(&default_endpoint))?,
                },
                scratch,
                groups,
                places,
            )?,
            poll,
            erasures: seat_erasure::Erasures::new(state),
            assets: assets::AssetStager::new(state),
            packages: package_staging::PackageStager::new(state),
            objects: ObjectLifecycle::new(images),
            session: ControlSession::default(),
            hub_calls: Default::default(),
            link: link::Link::new(None, state.to_path_buf()),
            journal: journal::Journal::new(None, state.to_path_buf()),
            bootstrap: None,
            telemetry: None,
            _lock: lock,
        })
    }

    pub fn listen(&mut self, listener: UnixListener) -> io::Result<()> {
        self.session.listen(&self.poll, listener)
    }

    pub fn reserve(&mut self, attempt: Attempt, objects: BTreeSet<[u8; 32]>) {
        self.objects.reserve(attempt, objects);
    }

    #[cfg(test)]
    pub(crate) fn take_events(&mut self) -> Vec<Event> {
        self.session.take_events()
    }

    #[cfg(test)]
    pub(super) fn wait_start_reply(&mut self, child: &Child) -> Event {
        let end = std::time::Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(ev) = self.session.take_start_reply(child) {
                return ev;
            }
            assert!(
                std::time::Instant::now() < end,
                "timed out waiting for start {child:?}"
            );
            self.turn(Duration::from_millis(20)).unwrap();
        }
    }

    pub(crate) fn scratch_of(&self, group: &Group) -> PathBuf {
        self.supervisor.scratch_of(group)
    }

    #[cfg(test)]
    pub(super) fn has_pending_starts(&self) -> bool {
        self.supervisor.has_pending_starts()
    }

    #[cfg(test)]
    pub(super) fn has_cgroup_root(&self) -> bool {
        self.supervisor.has_cgroup_root()
    }

    pub(crate) fn listener_addr(&self, group: &Group) -> Option<std::net::SocketAddr> {
        self.supervisor.listener_addr(group)
    }

    #[cfg(test)]
    pub(super) fn is_child_live(&self, child: &Child) -> bool {
        self.supervisor.is_child_live(child)
    }

    #[cfg(test)]
    pub(super) fn control_fd(&self) -> Option<RawFd> {
        self.session.control_fd()
    }

    fn emit(&mut self, event: Event) {
        self.session.emit(event);
    }

    fn bind_group(&mut self, group: Group, address: &str, stream: &str) {
        let event = self.supervisor.bind(&self.poll, group, address, stream);
        self.emit(event);
    }

    fn apply_notices(&mut self, notices: Vec<ChildNotice>) {
        for notice in notices {
            match notice {
                ChildNotice::Event(Event::ExecutionCustody(..))
                    if !self.authenticated_catalog() =>
                {
                    self.disconnect_custody();
                }
                ChildNotice::Event(event) => {
                    if let Event::Refused(child, _) = &event {
                        self.supervisor.record_refusal(child);
                    }
                    self.emit(event);
                }
                ChildNotice::ClaimReleased(child) => self.supervisor.release_claim(&child),
                ChildNotice::Reply(child, HostReply::CallAnswer(ticket, body)) => {
                    self.hub_answer(child, ticket, body);
                }
                ChildNotice::Reply(_, HostReply::History(..)) => {}
                ChildNotice::Reply(child, reply) => {
                    if let HostReply::MailboxDepth(at, depth) = reply {
                        self.supervisor.record_mailbox_depth(&child, at, depth);
                        continue;
                    }
                    let reply = match reply {
                        HostReply::Rows(body) => {
                            let envelope =
                                Event::Placed(child.clone(), HostReply::Rows(Vec::new()));
                            if body.len()
                                > session::MAX_FRAME.saturating_sub(envelope.encode().len())
                            {
                                HostReply::Refused("Full".into())
                            } else {
                                HostReply::Rows(body)
                            }
                        }
                        other => other,
                    };
                    if let HostReply::Cutover(id, outcome) = reply {
                        self.settle_cut(Cut::Answer(&child, &id, &outcome));
                    } else {
                        if matches!(reply, HostReply::Deposed(..)) {
                            self.supervisor.record_deposed(&child, &reply);
                        } else if matches!(reply, HostReply::Owed(_)) {
                            self.supervisor.record_owed(&child, &reply);
                        } else if (matches!(child.role, Role::StoreControl(_))
                            && matches!(reply, HostReply::Opened(_)))
                            || matches!(
                                reply,
                                HostReply::Current(..)
                                    | HostReply::Refused(_)
                                    | HostReply::StoreMismatch(..)
                            )
                        {
                            self.supervisor.record_answer(&child, &reply);
                        }
                        self.emit(Event::Placed(child, reply));
                    }
                }
                ChildNotice::Exited(child) => {
                    self.hub_exited(&child);
                    self.settle_cut(Cut::Lost(&child));
                }
                ChildNotice::Restart(launch) => {
                    self.supervisor.acknowledge(&launch.child());
                    self.start(launch);
                }
            }
        }
    }

    pub fn handle(&mut self, request: Request) {
        match request {
            Request::Hello => self.hello(),
            Request::CheckCustody(id, opening) => {
                let decision = if self.authenticated_catalog() {
                    self.supervisor.check_custody(&opening)
                } else {
                    None
                };
                self.emit(Event::CustodyChecked(id, decision));
            }
            Request::Bind(group, address, stream) => self.bind_group(group, &address, &stream),
            Request::Close(group) => {
                let ev = self.supervisor.close(group);
                self.emit(ev);
            }
            Request::ReadFrontAsset(id, generation, root, path) => {
                self.read_front_asset(id, &generation, &root, &path)
            }
            Request::BrowserReply(id, expires, body) => self.browser_reply(id, expires, &body),
            Request::CheckSite(ticket, authority, check) => {
                self.check_site(ticket, &authority, &check)
            }
            Request::ReserveFront(id, group, publication, owner, generation) => {
                let route = front::Publication {
                    birth: group.name,
                    incarnation: group.incarnation,
                    publication,
                };
                self.reserve_ingress(id, route, owner, generation);
            }
            Request::WakeFront(id, instance, launch) => self.wake_ingress(id, instance, launch),
            Request::ClassifyFront(id, instance, selection) => {
                self.classify_ingress(id, instance, selection)
            }
            Request::AdmitFront(id, selection) => self.admit_ingress(id, selection),
            Request::UpgradeFront(id, head) => self.upgrade_ingress(id, &head),
            Request::ReleaseFront(id) => self.release_ingress(id),
            Request::OutputFront(id, expires, body) => self.output_ingress(id, expires, &body),
            Request::RegisterFront(group, publication, capacity) => {
                let route = front::Publication {
                    birth: group.name,
                    incarnation: group.incarnation,
                    publication,
                };
                if let Err(error) = self.register_front(route, capacity) {
                    eprintln!("Front inventory registration failed: {error}");
                }
            }
            Request::EndFront(group, publication, operation, grants) => {
                if let Err(error) =
                    self.collect_front_receipts(group, publication, operation, &grants)
                {
                    eprintln!("Front receipts pending: {error}");
                }
            }
            Request::Start(launch) => self.start(launch),
            Request::StartClaim(launch) => self.start_mode(launch, true),
            Request::WarmOverlap(old, new, id) => {
                let mut notices = Vec::new();
                self.supervisor
                    .handover(&self.poll, old, Some(new), id, None, &mut notices);
                self.apply_notices(notices);
            }
            Request::ExportToEscrow(old, id, target) => {
                let version = self
                    .objects
                    .images
                    .resolve(target)
                    .ok()
                    .filter(|image| !image.recording)
                    .and_then(|image| image.services.handover)
                    .map(|(w, t, _)| (w, t));
                let mut notices = Vec::new();
                self.supervisor
                    .handover(&self.poll, old, None, id, version, &mut notices);
                self.apply_notices(notices);
            }
            Request::ClaimEscrow(new, id) => {
                let event = self.supervisor.claim_escrow(new, id);
                self.emit(event);
            }
            Request::SampleWorkloads(conn, children) => {
                let s = children
                    .into_iter()
                    .filter_map(|c| self.supervisor.sample_workload(c))
                    .collect();
                self.emit(Event::WorkloadsSampled(conn, s));
            }
            Request::TailTelemetry(conn, c, cur, max) => {
                if let Some(ev) = self.supervisor.tail_telemetry(conn, c, cur, max) {
                    self.emit(ev);
                }
            }
            Request::SelectServing(c, cut) => self.supervisor.select_serving(&c, cut),
            Request::SuspendServing(c) => self.supervisor.suspend_serving(&c),
            Request::Stop(c) => {
                let sig = match c.role {
                    Role::Install(_) => libc::SIGKILL,
                    _ => libc::SIGTERM,
                };
                self.signal_child(&c, sig);
            }
            Request::Kill(child) => self.signal_child(&child, libc::SIGKILL),
            Request::Acknowledge(child) => self.supervisor.acknowledge(&child),
            Request::Command(child, command) => self.command(child, &command),
            Request::Retire(group) => {
                let mut notices = Vec::new();
                self.supervisor.retire(&group, &mut notices);
                self.apply_notices(notices);
            }
            Request::Release(attempt) => {
                self.assets.cancel(attempt);
                self.packages.cancel(attempt);
                self.collection(Collection::Release(attempt));
            }
            Request::CollectBegin => {
                if self.collection(Collection::Begin) {
                    self.assets.fence();
                    self.emit(Event::Fenced);
                }
            }
            Request::Collect(roots) => self.collect(&roots),
            Request::CutoverAck(child, attempt) => self.settle_cut(Cut::Ack(&child, attempt)),
            Request::CollectAbort => {
                self.collection(Collection::End);
                self.emit(Event::Collected(0));
            }
            Request::EraseSeat(place, generation, seat, claim) => {
                self.erase_seat(place, generation, seat, claim)
            }
            Request::ReadHubBindings(child) => self.read_hub_bindings(child),
            Request::PlacesAnswered(child, n, reply) => {
                let mut notices = Vec::new();
                self.supervisor
                    .places_answered(&child, n, &reply, &mut notices);
                self.apply_notices(notices);
            }
            Request::PlaceFound(key, finding) => self.supervisor.found_place(&key, finding.word()),
            Request::StartLink(listen, node, incarnation, roster) => {
                let routed = self.supervisor.has_ingress();
                let failed =
                    self.link
                        .start(&self.poll, &listen, node, incarnation, &roster, routed);
                self.session.extend(failed);
            }
            Request::EdgeRoutes(table) => self.supervisor.set_edge_routes(table),
            Request::StageAssets(_, attempt, roots, files, _, reuse) => {
                self.stage_assets(attempt, roots, files, reuse)
            }
            Request::StagePackages(attempt, manifest, held) => {
                self.stage_packages(attempt, manifest, held)
            }
            Request::StageAssetsData(attempt, bytes) => self.stage_data(attempt, &bytes),
            Request::StageAssetsEnd(attempt) => self.stage_end(attempt),
            Request::StartJournal(inc, endpoint, region, bucket, prefix) => {
                self.start_journal(inc, endpoint, region, bucket, prefix);
            }
            Request::JournalDecision(transfer, child, reason) => {
                self.journal_decision(transfer, child, reason);
            }
            // The package dev client has moved out of the Rust launcher.
            Request::DevResult(..) => {}
        }
    }

    fn hello(&mut self) {
        self.session.clear_out();
        self.collection(Collection::Reset);
        self.assets.clear();
        self.packages.clear();
        self.hello_journal();
        self.detach_hubs(true);
    }

    fn command(&mut self, child: Child, command: &HostCommand) {
        if matches!(
            command,
            HostCommand::ExecutionPin(_) | HostCommand::ExecutionReceipt(_)
        ) && !self.authenticated_catalog()
        {
            return;
        }
        if matches!(command, HostCommand::History(..)) {
            self.emit(Event::Placed(
                child,
                HostReply::Refused("history requires a private dev open".into()),
            ));
            return;
        }
        if let Some(ask) = hub_calls::Ask::of(command) {
            return self.forward_hub(child, command, ask);
        }
        if let HostCommand::CallCancel(ticket) = command {
            return self.cancel_hub(&child, *ticket);
        }
        let cutover = matches!(command, HostCommand::Cutover(..));
        if cutover && !self.route_cut(&child, command) {
            return;
        }
        if *command == HostCommand::Drain {
            self.supervisor.drain(&child);
        } else if self.supervisor.send_command(&child, command) {
            if cutover {
                self.settle_cut(Cut::Forwarded(&child, command));
            }
        } else if !matches!(
            command,
            HostCommand::StoreAccepted
                | HostCommand::ExecutionPin(_)
                | HostCommand::ExecutionReceipt(_)
        ) {
            // A missing custody exchange leaves only admission pending.
            self.emit(Event::Placed(child, command.missing_endpoint()));
        }
    }

    pub(super) fn wait_turn(&mut self, timeout: Option<Duration>) -> io::Result<()> {
        self.session.prepare_watch(false)?;
        let mut events = [ReadyEvent::EMPTY; 64];
        let timeout = [
            timeout,
            self.bootstrap.as_ref().and_then(|b| b.timeout()),
            self.supervisor.places_timeout(),
            self.supervisor.ingress_timeout(),
            self.supervisor.cleanup_timeout(),
            self.telemetry.as_ref().and_then(telemetry::Unit::timeout),
        ]
        .into_iter()
        .flatten()
        .min();
        self.supervisor.check_control(&[])?;
        let count = self.poll.wait(timeout, &mut events)?;
        let events = &events[..count];
        if let Some(bootstrap) = &mut self.bootstrap {
            bootstrap.turn(&self.poll, events)?;
        }
        self.supervisor.check_control(events)?;
        if self.supervisor.has_exec_observation(events) && self.session.request_ready(events) {
            self.read_requests();
        }
        let mut notices = Vec::new();
        self.supervisor.step(&self.poll, events, &mut notices)?;
        self.apply_notices(notices);
        if let Some(unit) = &mut self.telemetry
            && let Some(event) = unit.turn(&self.poll, events)?
        {
            self.session.emit(event);
        }
        self.session.extend(self.erasures.turn(events));
        self.session.extend(self.link.turn(events));
        self.turn_journal(events)?;
        let policy = self
            .bootstrap
            .as_ref()
            .map_or(PeerPolicy::Any, |b| PeerPolicy::Only(b.pid()));
        if self.session.accept_if_ready(&self.poll, events, policy) {
            self.disconnect_custody();
            self.detach_hubs(false);
            self.collection(Collection::End);
        }
        self.serve_session();
        self.supervisor.offer_route_stream(&mut self.link.route);
        Ok(())
    }
}
