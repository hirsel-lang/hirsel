//! The grants of one Execution that shares its process with others, built from
//! its launch plan. Nothing is read from the process: no argv, environment,
//! working directory, inherited descriptor or signal.
use super::{
    Metadata, OsConfig, OsProcess, OsProvider, Scope, ServingStartup, StopRequest, report_startup,
};
use crate::{
    host::resolver::Resolver,
    runner_bindings::{ServingFactory, bind_prepare_fields},
    secret::rights::{EntryRights, SeatRights},
};
use hirsel_core_ids::launch::{GrantKind, READ_ONLY_DIR_PREFIX};
use hirsel_core_net::{LaunchPlan, RuleView};
use hirsel_rt_kernel::{
    entry::Requirement,
    process::{Config, Entry, View},
    run_stop::{ContainedWorker, EndReason, Execution},
    units::HostPool,
};
use std::{
    io,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::PathBuf,
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum StartupRole {
    Prepare,
    Reader,
    Writer,
    Packed,
    Dev,
}

impl StartupRole {
    pub(super) fn check(
        self,
        launch: &Metadata,
        requirements: &[Requirement],
        places: bool,
    ) -> io::Result<()> {
        if self == Self::Reader
            && (places
                || !launch.classes().is_empty()
                || requirements.iter().any(Requirement::uses_places_stream))
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

impl ServingStartup {
    /// Called by the launcher only for an authorized development open, before
    /// the startup streams are bound to an execution.
    pub fn open_dev_control(&self) -> io::Result<UnixStream> {
        if !matches!(self.role, StartupRole::Packed | StartupRole::Dev)
            || !self.serves_front()
            || self.bound.load(std::sync::atomic::Ordering::Acquire)
        {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (host, guest) = UnixStream::pair()?;
        host.set_nonblocking(true)?;
        guest.set_nonblocking(true)?;
        self.dev_control
            .set(Some(guest.into()).into())
            .map_err(|_| io::ErrorKind::AlreadyExists)?;
        Ok(host)
    }

    pub fn has_dev_control(&self) -> bool {
        self.dev_control.get().is_some()
    }

    pub fn take_dev_control(&self) -> Option<OwnedFd> {
        if !self.bound.load(std::sync::atomic::Ordering::Acquire) {
            return None;
        }
        self.dev_control.get()?.lock().ok()?.take()
    }

    pub(crate) fn dev_control_taken(&self) -> bool {
        self.dev_control
            .get()
            .is_some_and(|fd| fd.lock().is_ok_and(|guest| guest.is_none()))
    }

    pub fn reader(&self) -> bool {
        self.role == StartupRole::Reader
    }

    #[cfg(feature = "unit-check")]
    pub fn new(
        front: std::os::unix::net::UnixStream,
        control: std::os::unix::net::UnixStream,
        scratch: std::num::NonZeroU64,
        metadata: &Metadata,
        relay: Option<(OwnedFd, OwnedFd)>,
    ) -> io::Result<Self> {
        for stream in [&front, &control] {
            stream.peer_addr()?;
            stream.set_nonblocking(true)?;
        }
        Ok(Self::from_slots(
            super::launch_options::HostStreams {
                role: StartupRole::Dev,
                control: control.into(),
                front: Some(front.into()),
                relay: relay.unzip(),
                link_intake: false,
            },
            scratch.get(),
            metadata,
        ))
    }

    /// Splits a local UnixStream pair for a hosted Hub with approved classes so application code
    /// talks to Runner while Runner keeps the upstream launcher stream (9424 §11.3), through
    /// the places relay that carries Tier 1 descriptors to the app's link.
    pub(crate) fn split_hub_places(
        places: Option<OwnedFd>,
        describe_mode: bool,
        host_control: bool,
        host_front: bool,
        launch: &Metadata,
    ) -> io::Result<(Option<OwnedFd>, Option<OwnedFd>, Option<OwnedFd>)> {
        let Some(upstream) = places else {
            return Ok((None, None, None));
        };
        if describe_mode
            || !host_control
            || !host_front
            || launch.classes().is_empty()
            || !launch.has_places()
        {
            return Ok((Some(upstream), None, None));
        }
        let (app_end, runner_end) = crate::host::inherited::hub_places_pair()?;
        runner_end.set_nonblocking(true)?;
        Ok((
            Some(OwnedFd::from(app_end)),
            Some(OwnedFd::from(runner_end)),
            Some(upstream),
        ))
    }
}

/// A dedicated launcher's XDG home for an application with a local Store.
pub const APPLICATION_XDG_HOME: &str = "HIRSEL_APPLICATION_XDG_HOME";

/// What the host gives one Execution in place of a process's surroundings.
pub struct ExecutionScope {
    /// A relative Dir designation resolves in this directory.
    pub workdir: OwnedFd,
    /// The staged asset tree a read-only Dir designation opens in first
    /// ([`crate::os::directory_grant::open_read_only`]).
    pub assets: Option<OwnedFd>,
    pub args: Vec<Vec<u8>>,
    pub launch: Metadata,
    pub stdout: Option<OwnedFd>,
    /// This Execution's own diagnostic stream.
    pub stderr: Option<OwnedFd>,
    pub serving: Option<ServingScope>,
}

/// A served Place's streams and scratch directory.
pub struct ServingScope {
    pub front: UnixStream,
    pub control: UnixStream,
    /// The `places` stream of a Place with a `Places` or `places.Seed` parameter.
    pub places: Option<UnixStream>,
    /// An absolute path.
    pub scratch: PathBuf,
}

/// The candidate's one-shot scope while OLD owns the live Store.
pub struct PrepareScope {
    pub args: Vec<Vec<u8>>,
    pub launch: Metadata,
    pub stdout: OwnedFd,
    pub stderr: OwnedFd,
    pub control: UnixStream,
    pub places: Option<UnixStream>,
    /// The absolute path of the attempt's export.
    pub export: PathBuf,
}

#[derive(Debug)]
pub enum ExecutionRefusal {
    /// The plan grants a kind that only a dedicated process holds.
    Kind(u8),
    /// A Dir designation resolved from a process's environment or descriptors.
    Designation(String),
    /// The grants could not be opened. The scope's Stderr has the lines.
    Startup(io::Error),
}

/// The launch record a plan describes, in the layout the linker emits.
struct Record {
    directories: Vec<View>,
    parameters: Vec<Requirement>,
    names: Vec<View>,
    rules: Vec<RuleView>,
    _rule_text: Vec<Option<String>>,
}

/// Owns the provider, the capability table, the directories and the streams.
/// Keep it until the Execution's last Unit has retired.
pub struct ExecutionGrants {
    process: Box<OsProcess>,
    _record: Box<Record>,
}

// SAFETY: the pointers designate storage this owner pins. Startup is done, and
// the provider's tables are shared across slot threads behind their own locks.
// The packed host never supplies a Cores grant to OsProcess::open.
unsafe impl Send for ExecutionGrants {}

fn view(text: &str) -> View {
    View {
        data: text.as_ptr(),
        len: text.len(),
    }
}

#[path = "entry_driver.rs"]
mod driver;
pub use driver::DriverExecution;

impl ExecutionGrants {
    pub fn open(plan: &LaunchPlan, scope: ExecutionScope) -> Result<Self, ExecutionRefusal> {
        Self::open_serving(
            plan,
            scope,
            None,
            Default::default(),
            None,
            Default::default(),
        )
    }

    /// Open the candidate's grants against the exported snapshot, without a
    /// live Store, resolver, listener or Front.
    pub(crate) fn open_prepare(
        plan: &LaunchPlan,
        prepare: PrepareScope,
        entries: EntryRights,
    ) -> Result<Self, ExecutionRefusal> {
        if plan.directories().next().is_none()
            || !prepare.export.is_absolute()
            || prepare.launch.prepare_fields().is_none()
        {
            return Err(ExecutionRefusal::Startup(
                io::ErrorKind::InvalidInput.into(),
            ));
        }
        Self::open_bound(
            plan,
            Scope {
                entries: Some(entries),
                args: prepare.args,
                isolated_store: Some(prepare.export.clone()),
                control: Some(prepare.control.into()),
                scratch: Some(prepare.export),
                stdout: Some(prepare.stdout),
                stderr: Some(prepare.stderr),
                places: prepare.places.map(OwnedFd::from),
                ..empty_scope(Box::new(prepare.launch))
            },
        )
    }

    /// Opens an installed Place with its launcher's Runner-private seat and resolver, and
    /// the Store directory that takes its first `Dir` grant: the group's directory for a
    /// deployed Place without a seat, the pinned directory for a dev Place.
    pub fn open_serving(
        plan: &LaunchPlan,
        scope: ExecutionScope,
        seat: Option<SeatRights>,
        resolver: Resolver,
        store: Option<OwnedFd>,
        entries: EntryRights,
    ) -> Result<Self, ExecutionRefusal> {
        let (control, front, places, scratch) = match scope.serving {
            Some(serving) => (
                Some(serving.control.into()),
                Some(serving.front.into()),
                serving.places.map(OwnedFd::from),
                Some(serving.scratch),
            ),
            None => (None, None, None, None),
        };
        let xdg_home = store.as_ref().and(scratch.as_ref()).cloned();
        Self::open_bound(
            plan,
            Scope {
                entries: Some(entries),
                args: scope.args,
                inherited_store: store,
                resolver,
                seat: seat.map(|seat| hirsel_rt_kernel::installed::Installed::new(Box::new(seat))),
                accepts_links: plan.accepts_place_links,
                role: StartupRole::Packed,
                control,
                front,
                scratch,
                xdg_home,
                stdout: scope.stdout,
                stderr: scope.stderr,
                places,
                workdir: Some(scope.workdir),
                assets: scope.assets,
                ..empty_scope(Box::new(scope.launch))
            },
        )
    }

    fn open_bound(plan: &LaunchPlan, mut scope: Scope<'_>) -> Result<Self, ExecutionRefusal> {
        if let Some(kind) = plan.process_parameter() {
            return Err(ExecutionRefusal::Kind(kind as u8));
        }
        // Only serving and Prepare carry the Runner control stream. A raw
        // Execution opens its own endpoints without the Front's routing.
        if scope.control.is_some() && plan.process_socket().is_some() {
            return Err(ExecutionRefusal::Kind(GrantKind::Net as u8));
        }
        // As for a dedicated child, a `places` stream comes only to a plan that takes it.
        let places = scope.places.is_some();
        if places && !plan.uses_places_stream() {
            return Err(ExecutionRefusal::Startup(io::Error::new(
                io::ErrorKind::InvalidInput,
                "a places stream, but the plan does not take it",
            )));
        }
        let directories: Vec<String> = plan
            .directories()
            .map(|slot| {
                let path = slot.strip_prefix(READ_ONLY_DIR_PREFIX).unwrap_or(slot);
                if hirsel_core_ids::launch::installed_dir_path(slot).is_some() {
                    return Err(ExecutionRefusal::Designation(slot.to_owned()));
                }
                if scope.xdg_home.is_some() || !path.starts_with('\0') {
                    return Ok(slot.to_owned());
                }
                let Some(Ok(xdg)) = hirsel_core_ids::launch::xdg_slot(path.as_bytes()) else {
                    return Err(ExecutionRefusal::Designation(slot.to_owned()));
                };
                let Some(base) = hirsel_core_ids::launch::XDG_FORMS[xdg.form]
                    .0
                    .strip_prefix("xdg-")
                else {
                    return Err(ExecutionRefusal::Designation(slot.to_owned()));
                };
                let prefix = if path != slot {
                    READ_ONLY_DIR_PREFIX
                } else {
                    ""
                };
                Ok(format!("{prefix}.xdg/{base}/{}", xdg.app))
            })
            .collect::<Result<_, _>>()?;
        let (rules, rule_text): (Vec<_>, Vec<_>) =
            hirsel_core_net::launch_rule_rows(&plan.net_rules, &plan.unix_roots)
                .into_iter()
                .unzip();
        let record = Box::new(Record {
            directories: directories.iter().map(|s| view(s)).collect(),
            parameters: plan
                .parameters
                .iter()
                .map(|parameter| Requirement {
                    kind: parameter.kind() as u8,
                    index: parameter.requirement_index() as usize,
                })
                .collect(),
            names: plan.parameters.iter().map(|p| view(&p.name)).collect(),
            rules,
            _rule_text: rule_text,
        });
        macro_rules! rows {
            ($grants:expr) => {
                $grants
                    .map(|grant| {
                        grant.map_or_else(Default::default, |g| {
                            [
                                g.parameter().to_owned(),
                                g.source().text(),
                                g.policy().text(),
                            ]
                        })
                    })
                    .collect::<Vec<_>>()
            };
        }
        let secret_rows = rows!(plan.secret_grants());
        let cred_rows = rows!(plan.cred_grants());
        let secret_views = grant_views(&secret_rows);
        let cred_views = grant_views(&cred_rows);
        let input = OsConfig {
            secret_grants: secret_views.as_ptr(),
            secret_grants_len: secret_views.len(),
            secret_ops: &crate::secret::hirsel_core_os_secret_ops,
            cred_grants: cred_views.as_ptr(),
            cred_grants_len: cred_views.len(),
            cred_ops: &crate::cred::hirsel_core_os_cred_ops,
            root_limit: plan.root_limit,
            directories: record.directories.as_ptr(),
            directories_len: record.directories.len(),
            grant_mask: plan.grant_mask(),
            stdout_fd: -1,
            stderr_fd: -1,
            parameters: record.parameters.as_ptr(),
            parameters_len: record.parameters.len(),
            net_rules: record.rules.as_ptr(),
            net_rules_len: record.rules.len(),
            target: view(&plan.target),
            directory_ops: if scope.control.is_some() && hirsel_rt_kernel::wake_phases::enabled() {
                &crate::os::TRACED_DIRECTORY
            } else {
                &crate::os::hirsel_core_os_directory_ops
            },
            process_ops: &crate::stop_signals::EXECUTION_PROCESS_OPS,
            socket_activation: if plan.has_kind(GrantKind::Net) || scope.seat.is_some() {
                &crate::os_net::hirsel_core_os_socket_activation
            } else {
                std::ptr::null()
            },
            places_ops: if places {
                &super::startup::hirsel_core_os_places_ops
            } else {
                std::ptr::null()
            },
            ..OsConfig::default()
        };
        let startup = |error: io::Error| ExecutionRefusal::Startup(error);
        for (endpoint, nonblocking) in [
            (&mut scope.front, true),
            (&mut scope.control, true),
            (&mut scope.places, false),
        ] {
            if let Some(fd) = endpoint.take() {
                let stream = UnixStream::from(fd);
                stream.peer_addr().map_err(startup)?;
                if nonblocking {
                    stream.set_nonblocking(true).map_err(startup)?;
                }
                *endpoint = Some(stream.into());
            }
        }
        let report = scope
            .stderr
            .as_ref()
            .map(OwnedFd::try_clone)
            .transpose()
            .map_err(startup)?;
        // SAFETY: `record` and the plan pin every table the launch record names.
        match unsafe { OsProcess::open::<false>(&input, scope, OsProvider::probe_directory) } {
            Ok(process) => Ok(Self {
                process,
                _record: record,
            }),
            Err(error) => {
                let kind = error.kind();
                if let Some(report) = report {
                    // SAFETY: one name per parameter, pinned by the plan.
                    unsafe { report_startup(error, report.as_raw_fd(), record.names.as_ptr()) };
                }
                Err(ExecutionRefusal::Startup(kind.into()))
            }
        }
    }

    /// The root's configuration. Its pointers live as long as this owner.
    pub fn config(&self) -> Config {
        self.process.config
    }

    /// The startup resources to install on the Execution before its root runs.
    pub fn serving_startup(&self) -> Option<Arc<ServingStartup>> {
        self.process
            .host
            .as_ref()
            .map(|(startup, _)| startup.clone())
    }

    /// Reserve the factory before the cold activation runs. The caller publishes
    /// it only after installing the activation from the selected image.
    pub fn bind_factory(
        &self,
        execution: &hirsel_rt_kernel::run_stop::Execution,
    ) -> io::Result<crate::runner_bindings::ServingFactory> {
        use super::ServingExecution as _;
        let startup = self.serving_startup().ok_or(io::ErrorKind::NotFound)?;
        if startup.role != StartupRole::Packed || !startup.serves_front() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        execution.install_serving_startup(startup)?;
        // SAFETY: this owner pins the launch metadata and grants.
        unsafe {
            crate::runner_bindings::ServingFactory::reserve(execution, &self.process.config, false)
        }
    }

    /// Present when the entry takes a Process grant.
    pub fn stop_request(&self) -> Option<StopRequest> {
        self.process._stop.as_ref()?.request()
    }
}

fn grant_views(rows: &[[String; 3]]) -> Vec<[View; 3]> {
    rows.iter()
        .map(|row| row.each_ref().map(|s| view(s)))
        .collect()
}

fn empty_scope(launch: Box<Metadata>) -> Scope<'static> {
    Scope {
        args: Vec::new(),
        skip: 0,
        describe: false,
        install: false,
        isolated_store: None,
        inherited_store: None,
        entries: Some(Default::default()),
        env: None,
        launch,
        listener: None,
        operator: None,
        resolver: Default::default(),
        seat: None,
        role: StartupRole::Prepare,
        accepts_links: false,
        control: None,
        front: None,
        scratch: None,
        xdg_home: None,
        exec: None,
        terminal: [false; 3],
        stdin: None,
        stdout: None,
        stderr: None,
        describe_out: None,
        #[cfg(hirsel_fault_laws)]
        fault_install: None,
        compiler: None,
        places: None,
        workdir: None,
        assets: None,
    }
}

pub type ServingInputs = (
    ExecutionScope,
    Option<SeatRights>,
    Resolver,
    Option<OwnedFd>,
);

pub enum PackScope {
    Serving(Box<ServingInputs>),
    Prepare(Box<PrepareScope>),
}

pub struct PackRun(Arc<Execution>, pub ExecutionGrants, Option<ServingFactory>);

#[unsafe(no_mangle)]
pub extern "C" fn hirsel_core_pack_open(
    plan: &LaunchPlan,
    execution: &Arc<Execution>,
    input: Box<(PackScope, EntryRights)>,
    refusal: &mut Option<ExecutionRefusal>,
) -> Option<Box<PackRun>> {
    use super::ServingExecution as _;
    let (scope, entries) = *input;
    let open = || {
        let startup = ExecutionRefusal::Startup;
        if !execution.is_contained() || execution.is_ended() {
            return Err(startup(io::ErrorKind::PermissionDenied.into()));
        }
        let (grants, factory) = match scope {
            PackScope::Serving(inputs) => {
                let (scope, seat, resolver, store) = *inputs;
                let grants =
                    ExecutionGrants::open_serving(plan, scope, seat, resolver, store, entries)?;
                let factory = grants.bind_factory(execution).map_err(startup)?;
                (grants, Some(factory))
            }
            PackScope::Prepare(input) => {
                bind_prepare_fields(execution, &input.launch).map_err(startup)?;
                let grants = ExecutionGrants::open_prepare(plan, *input, entries)?;
                let host = grants
                    .serving_startup()
                    .ok_or_else(|| startup(io::ErrorKind::NotFound.into()))?;
                execution.install_serving_startup(host).map_err(startup)?;
                (grants, None)
            }
        };
        Ok(Box::new(PackRun(execution.clone(), grants, factory)))
    };
    open().map_err(|why| *refusal = Some(why)).ok()
}

#[unsafe(no_mangle)]
pub extern "C" fn hirsel_core_pack_stop(run: &PackRun, force: bool) -> bool {
    if force {
        return run.0.request_host_stop();
    }
    run.1.stop_request().is_some_and(|stop| {
        stop.request(&run.0);
        true
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn hirsel_core_pack_close(_run: Box<PackRun>) {}

/// # Safety
/// Keep the run, its checked entry pin and cell alive until admission returns
/// and retirement fires. Admit once. The callback cannot wait for this pool.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn hirsel_core_pack_admit(
    pool: &HostPool,
    run: &mut PackRun,
    entry: Entry,
    cell: usize,
    ended: extern "C" fn(usize, u16),
) -> bool {
    if run
        .2
        .take()
        .is_some_and(|factory| factory.ready(&run.0).is_err())
    {
        return false;
    }
    let retire = move |_: &mut ContainedWorker, result| {
        let status = match result {
            Ok(status) => u16::from(status),
            Err(EndReason::HostStop) => 256,
            Err(EndReason::RunStop(_)) => 257,
        };
        ended(cell, status);
    };
    unsafe {
        pool.admit_entry(run.0.clone(), run.1.config(), entry, retire)
            .is_ok()
    }
}
