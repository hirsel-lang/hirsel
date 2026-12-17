use crate::launcher::spawn::layout::Controller as ControllerSlot;
use crate::operator_cli::{control_bucket::Bootstrap, installed};
use hirsel_core_net::p256_key::{self, HostSigner};
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::{
    above_launch_slots,
    ready::{Readiness, ReadyEvent, WRITE, Watch},
    secret_rights::SecretDelivery,
    spawn, wait_pid,
};
use hirsel_core_net::secret_rights::SecretRight;

#[cfg(test)]
mod laws;

type Error = Box<dyn std::error::Error>;

fn write_keys(dir: &Path, files: &[(&str, &[u8])]) -> io::Result<()> {
    for &(name, bytes) in files {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(dir.join(name))?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    Ok(())
}

pub(super) fn link_identity(dir: &Path) -> Result<(), Error> {
    let start = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    const CERT_SECONDS: u64 = 3650 * 24 * 60 * 60;
    let end = start
        .checked_add(CERT_SECONDS)
        .ok_or("Fleet certificate validity overflow")?;
    let p256 = p256_key::generate_host(&mut [0; p256_key::PUBLIC_LEN])
        .map_err(|error| format!("generating Fleet P-256 key failed: {error:?}"))?;
    let tls_key = HostSigner::load(&p256[..])
        .map_err(|error| format!("loading new Fleet P-256 key failed: {error:?}"))?;
    let cert = tls_key
        .self_signed_certificate("hirsel", start, end)
        .map_err(|error| format!("issuing Fleet certificate failed: {error:?}"))?;
    write_keys(dir, &[("key.der", &p256[..]), ("cert.der", &cert)])?;
    Ok(())
}

fn identity(state: &Path) -> Result<(), Error> {
    let path = state.join("identity");
    let keys = ["key.der", "cert.der", "assign.der", "assign.pub"];
    if path.try_exists()? {
        if keys.iter().all(|k| path.join(k).is_file()) {
            return Ok(());
        }
        return Err("incomplete Fleet identity; restore the host identity from backup".into());
    }
    if state.join("store").try_exists()? {
        return Err(
            "existing controller Store has no identity; restore its identity from backup".into(),
        );
    }
    let tmp = tempfile::Builder::new()
        .prefix(".identity-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(state)?;
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700))?;
    link_identity(tmp.path())?;
    let document = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new())
        .map_err(|_| "generating Fleet assignment key failed")?;
    let pair =
        Ed25519KeyPair::from_pkcs8(document.as_ref()).map_err(|_| "cannot load new Fleet key")?;
    write_keys(
        tmp.path(),
        &[
            ("assign.der", document.as_ref()),
            ("assign.pub", pair.public_key().as_ref()),
        ],
    )?;
    hirsel_durable_publish::durable_publish(tmp.path(), &path)?;
    Ok(())
}

pub(crate) fn prepare_sockets(state: &Path) -> io::Result<()> {
    for name in ["fleet.sock", "placement.sock"] {
        let path = state.join(name);
        match crate::host::connect_socket(state, name) {
            Ok(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::AddrInUse,
                    format!("another controller owns {}", path.display()),
                ));
            }
            Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => fs::remove_file(path)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub(crate) fn controller_lock(state: &Path) -> io::Result<File> {
    let guard = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(state.join("controller.lock"))?;
    guard.try_lock().map_err(|_| {
        io::Error::new(
            io::ErrorKind::AddrInUse,
            "another controller owns the bootstrap lock",
        )
    })?;
    Ok(guard)
}

pub(super) struct Controller {
    state: std::path::PathBuf,
    running: Option<Running>,
    _bootstrap: File,
    vault: crate::sealed_store::Vault,
    clock: crate::host::fleet_clock::ClockBound,
    bucket: Option<Bootstrap>,
    dev: Option<DevRestart>,
    routed: bool,
    /// The ingress end of the controller's route stream until the ingress receives it.
    pub(super) route: Option<UnixStream>,
}

struct DevRestart {
    listen: String,
    backoff: super::bootstrap::RestartBackoff,
    timing: crate::launch_settings::DevTiming,
    phase: ControllerPhase,
}

enum ControllerPhase {
    Ready,
    Due(Instant),
    Opening(Instant),
    Refused(String),
}

struct Running {
    watch: Watch,
    process: Option<spawn::Spawned>,
    dns_right: Option<SecretDelivery>,
    seal: super::control_session::Conn,
    since: Instant,
}

// The controller binds placement only after opening its Store. A socket path
// alone is neither a readiness proof nor permission to replace a listener.
fn placement_ready(state: &Path, pid: libc::pid_t, deadline: Instant) -> io::Result<bool> {
    match crate::host::connect_socket(state, "placement.sock") {
        Ok(stream) if hirsel_host_tools::peer_pid(&stream) == Some(pid) => Ok(true),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::AddrInUse,
            "another controller owns placement.sock",
        )),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound
            ) =>
        {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "Fleet controller failed to open placement.sock before host.dev.ready",
                ));
            }
            Ok(false)
        }
        Err(e) => Err(e),
    }
}

fn permanent(code: Option<i32>) -> bool {
    matches!(code, Some(2 | 64 | 65 | 66 | 78))
        || code == Some(hirsel_rt_kernel::process::NOT_STARTED.into())
}

pub(super) fn command(
    helper: &Path,
    state: &Path,
    listen: &str,
    shared: Option<(&Bootstrap, bool)>,
    local: Option<&super::loopback::Bucket>,
    resolver: &mut hirsel_launch::resolver::Ceiling,
) -> Result<(Command, Vec<SecretRight>), Error> {
    command_with_move_limits(
        helper,
        state,
        listen,
        shared,
        local,
        resolver,
        crate::fleet_settings::move_limits()?,
    )
}

fn command_with_move_limits(
    helper: &Path,
    state: &Path,
    listen: &str,
    shared: Option<(&Bootstrap, bool)>,
    local: Option<&super::loopback::Bucket>,
    resolver: &mut hirsel_launch::resolver::Ceiling,
    move_limits: [Option<u32>; 2],
) -> Result<(Command, Vec<SecretRight>), Error> {
    let mut cmd = crate::child_env::helper_command(helper);
    cmd.arg(listen);
    let mut rights = Vec::new();
    rights.extend(crate::launch_settings::fleet_dns(state, &mut cmd)?);
    cmd.arg(if state.join("sealed/host").try_exists()? {
        hirsel_core_ids::hex::encode(&crate::sealed_store::Vault::at(state).recovery_recipient()?)
    } else {
        String::new()
    });
    for (id, var) in [
        (1, "HIRSEL_FLEET_PLACE_HOST_MAX"),
        (3, "HIRSEL_FLEET_PLACE_BATCH"),
        (4, "HIRSEL_FLEET_CONTROL_HEAD_CLIENTS"),
        (5, "HIRSEL_FLEET_CONTROL_BACKGROUND"),
        (6, "HIRSEL_FLEET_CONTROL_COLD_HEADS_PER_S"),
        (7, "HIRSEL_FLEET_HORIZON_TIME_RESERVE_MS"),
        (2, "HIRSEL_FLEET_PLACE_HOST_RETAINED_MAX"),
    ] {
        cmd.arg(crate::fleet_settings::count(id, var)?.to_string());
    }
    if let Some(local) = local {
        cmd.arg("single");
        rights.extend(local.control_rights(resolver)?);
    } else {
        let (shared, serves_founder) = shared.ok_or("missing external Fleet bucket")?;
        let (fields, worker, writer) = shared.configure(&mut cmd, state, serves_founder)?;
        rights.extend(super::seat::seat_records(
            fields.each_ref().map(String::as_str),
            crate::sealed_store::FLEET_WORKER,
            worker,
            resolver,
        )?);
        rights.push(writer);
    }
    cmd.arg(crate::fleet_settings::count(0, "HIRSEL_FLEET_BUCKET_RECOVER_DAYS")?.to_string());
    let (prefer, max) = crate::fleet_settings::score_thresholds()?;
    cmd.arg(prefer.to_string()).arg(max.to_string());
    cmd.args(move_limits.map(|limit| limit.map_or_else(String::new, |n| n.to_string())));
    Ok((cmd, rights))
}

impl Controller {
    pub(super) fn start(
        poll: &Readiness,
        state: &Path,
        listen: &str,
        serves_founder: bool,
        local: Option<&super::loopback::Bucket>,
        routed: bool,
    ) -> Result<Self, Error> {
        let bootstrap = controller_lock(state)?;
        identity(state)?;
        prepare_sockets(state)?;
        let shared = if local.is_none() {
            Some(Bootstrap::start(state, serves_founder)?)
        } else {
            None
        };
        let (running, route) = Self::launch(
            poll,
            state,
            listen,
            shared.as_ref().map(|b| (b, serves_founder)),
            local,
            routed,
        )?;
        Ok(Self {
            state: state.to_owned(),
            _bootstrap: bootstrap,
            running: Some(running),
            vault: crate::sealed_store::Vault::at(state),
            clock: crate::host::fleet_clock::ClockBound::new(),
            bucket: shared,
            dev: None,
            routed,
            route,
        })
    }

    pub(super) fn supervise_dev(
        &mut self,
        listen: String,
        policy: crate::launch_settings::HostPolicy,
        timing: crate::launch_settings::DevTiming,
    ) {
        self.dev = Some(DevRestart {
            listen,
            backoff: super::bootstrap::RestartBackoff::new(policy),
            timing,
            phase: ControllerPhase::Ready,
        });
    }

    fn launch(
        poll: &Readiness,
        state: &Path,
        listen: &str,
        shared: Option<(&Bootstrap, bool)>,
        local: Option<&super::loopback::Bucket>,
        routed: bool,
    ) -> Result<(Running, Option<UnixStream>), Error> {
        let helper = installed("fleet_control")?;
        let mut services = hirsel_launch::services(&helper)?;
        let (mut cmd, rights) = command(
            &helper,
            state,
            listen,
            shared,
            local,
            &mut services.resolver,
        )?;
        services.designate(&mut cmd)?;
        let (ours, theirs) = UnixStream::pair()?;
        let mut seal = super::control_session::Conn::new(poll, ours)?;
        seal.watch()?;
        let mut slots = vec![
            (
                above_launch_slots(theirs.as_raw_fd())?,
                ControllerSlot::Stdin,
            ),
            (
                above_launch_slots(theirs.as_raw_fd())?,
                ControllerSlot::Stdout,
            ),
            (above_launch_slots(2)?, ControllerSlot::Stderr),
        ];
        if services.resolver.needed() {
            let channel = services.resolver.start(&mut cmd, None)?;
            slots.push((
                above_launch_slots(channel.as_raw_fd())?,
                ControllerSlot::Resolver,
            ));
        }
        let route = if routed {
            let (helper, ingress) = UnixStream::pair()?;
            cmd.env(
                hirsel_core_net::ingress::FLEET_STREAM_ENV,
                std::process::id().to_string(),
            );
            slots.push((
                above_launch_slots(helper.as_raw_fd())?,
                ControllerSlot::Route,
            ));
            Some(ingress)
        } else {
            None
        };
        let dns_right = if rights.is_empty() {
            None
        } else {
            let mut delivery = SecretDelivery::prepare(
                poll,
                &mut cmd,
                &mut slots,
                ControllerSlot::Secrets,
                &rights,
            )?;
            if delivery.send()? {
                None
            } else {
                delivery.watch.set(WRITE)?;
                Some(delivery)
            }
        };
        let process = spawn::start(&cmd, state, slots, None, false)?;
        let watch = poll.watch_exit(&process).inspect_err(|_| {
            let _ = process.signal(libc::SIGKILL);
            let _ = wait_pid(process.pid());
        })?;
        let running = Running {
            watch,
            process: Some(process),
            dns_right,
            seal,
            since: Instant::now(),
        };
        Ok((running, route))
    }

    pub(super) fn available(&self) -> io::Result<()> {
        match self.dev.as_ref().map(|dev| &dev.phase) {
            None | Some(ControllerPhase::Ready) => Ok(()),
            Some(ControllerPhase::Refused(detail)) => Err(io::Error::other(detail.clone())),
            _ => Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "Fleet controller unavailable",
            )),
        }
    }

    pub(super) fn turn(
        &mut self,
        poll: &Readiness,
        events: &[ReadyEvent],
        local: Option<&super::loopback::Bucket>,
    ) -> io::Result<()> {
        if self.running.as_ref().is_some_and(|r| r.watch.fired(events)) {
            let Some(dev) = &mut self.dev else {
                return Err(io::Error::other(
                    "Fleet controller exited; inspect its service log",
                ));
            };
            let running = self.running.take().unwrap();
            self.route = None;
            let ran = running.since.elapsed();
            let status = running.reap()?;
            dev.phase = if permanent(status.code()) {
                let reason =
                    format!("Fleet controller refused startup ({status}); inspect its service log");
                eprintln!("hirsel dev: {reason}");
                ControllerPhase::Refused(reason)
            } else {
                let delay = dev.backoff.delay(ran);
                eprintln!(
                    "hirsel dev: Fleet controller exited ({status}); restarting in {delay:?}"
                );
                // Reap and release the old watches before probing the listeners
                // on the next supervisor poll, even for an immediate restart.
                ControllerPhase::Due(Instant::now() + delay.max(dev.timing.poll))
            };
        }
        if let Some(dev) = &mut self.dev {
            match dev.phase {
                ControllerPhase::Due(due) if Instant::now() >= due => {
                    let start = prepare_sockets(&self.state)
                        .map_err(Error::from)
                        .and_then(|()| {
                            Self::launch(poll, &self.state, &dev.listen, None, local, self.routed)
                        });
                    match start {
                        Ok((running, route)) => {
                            self.route = route;
                            dev.phase = ControllerPhase::Opening(running.since + dev.timing.ready);
                            self.running = Some(running);
                        }
                        Err(error) => {
                            eprintln!("hirsel dev: Fleet controller restart refused: {error}");
                            dev.phase = ControllerPhase::Refused(error.to_string());
                        }
                    }
                }
                ControllerPhase::Opening(deadline) => {
                    let pid = self
                        .running
                        .as_ref()
                        .unwrap()
                        .process
                        .as_ref()
                        .unwrap()
                        .pid();
                    match placement_ready(&self.state, pid, deadline) {
                        Ok(true) => dev.phase = ControllerPhase::Ready,
                        Ok(false) => (),
                        Err(error) => {
                            eprintln!("hirsel dev: {error}");
                            self.running.take();
                            self.route = None;
                            dev.phase = if error.kind() == io::ErrorKind::TimedOut {
                                ControllerPhase::Due(
                                    Instant::now() + dev.backoff.delay(Duration::ZERO),
                                )
                            } else {
                                ControllerPhase::Refused(error.to_string())
                            };
                        }
                    }
                }
                _ => (),
            }
        }
        let Some(running) = &mut self.running else {
            return Ok(());
        };
        if let Some(delivery) = &mut running.dns_right
            && delivery.watch.fired(events)
            && delivery.send()?
        {
            running.dns_right = None;
        }
        if running.seal.watch.fired(events) {
            running.seal.fill();
            if let Some(frame) = running.seal.frame() {
                let envelope = if frame == b"clock lower bound" {
                    self.clock
                        .read()
                        .map(|lower| {
                            let mut reply = b"UTC1".to_vec();
                            reply.extend_from_slice(&lower.to_le_bytes());
                            reply
                        })
                        .unwrap_or_default()
                } else if let Some(raw) = frame.strip_prefix(b"STOR")
                    && raw.len() == 16
                {
                    let hi = u64::from_le_bytes(raw[..8].try_into().unwrap());
                    let lo = u64::from_le_bytes(raw[8..].try_into().unwrap());
                    let bucket = self
                        .bucket
                        .as_mut()
                        .ok_or_else(|| io::Error::other("unexpected external control Store"))?;
                    bucket
                        .pin_store(&self.state, [hi, lo])
                        .map_err(|e| io::Error::other(e.to_string()))?;
                    b"OK".to_vec()
                } else {
                    frame
                        .as_slice()
                        .try_into()
                        .ok()
                        .and_then(|recipient| self.vault.fleet_worker_envelope(recipient).ok())
                        .unwrap_or_default()
                };
                running.seal.output.extend_from_slice(
                    &(u32::try_from(envelope.len()).map_err(io::Error::other)?).to_le_bytes(),
                );
                running.seal.output.extend_from_slice(&envelope);
            }
            running.seal.flush();
            running.seal.watch()?;
        }
        Ok(())
    }
}
impl Running {
    fn reap(mut self) -> io::Result<std::process::ExitStatus> {
        let status = wait_pid(self.process.as_ref().unwrap().pid())?;
        let process = self.process.take();
        drop(self); // Unregister the exit watch before closing the process handle.
        drop(process);
        Ok(status)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(process) = &self.process {
            let _ = process.signal(libc::SIGKILL);
            let _ = wait_pid(process.pid());
        }
    }
}

pub fn serve(state: &Path, listen: &str) -> Result<i32, Error> {
    serve_with(state, listen, false)
}

pub fn serve_founder(state: &Path, listen: &str) -> Result<i32, Error> {
    serve_with(state, listen, true)
}

fn serve_with(state: &Path, listen: &str, serves_founder: bool) -> Result<i32, Error> {
    let poll = Readiness::new()?;
    let mut controller = Controller::start(&poll, state, listen, serves_founder, None, false)?;
    let mut events = [super::ready::ReadyEvent::EMPTY; 8];
    loop {
        let count = poll.wait(None, &mut events)?;
        let events = &events[..count];
        if controller.running.as_ref().unwrap().watch.fired(events) {
            let status = controller.running.take().unwrap().reap()?;
            drop(controller);
            let _ = writeln!(
                hirsel_guard::output::stderr().lock(),
                "Fleet controller exited ({status})"
            );
            return Ok(status.code().filter(|&code| code != 0).unwrap_or(1));
        }
        controller.turn(&poll, events, None)?;
    }
}
