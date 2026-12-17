mod admitted;
mod candidate;
mod dev_control;
pub mod front;
#[cfg(test)]
mod front_law;
pub use admitted::dev_pack_service_refusal;
mod describe;
mod notices;
pub use describe::{inspect_admitted_place, inspect_packed_place};
use notices::Board;
#[cfg(test)]
use notices::NoticesStalled;
mod prepare;
pub use prepare::run_packed_prepare;
#[cfg(test)]
mod open_place_law;
#[cfg(test)]
mod prepare_law;
#[cfg(test)]
pub(super) mod retirement_law;
mod wire;
pub(super) use wire::{Notice, Order, Stage, Start, Unstaged};
mod workspace;
use workspace::Hold;
pub(super) use workspace::Overdue;
pub use workspace::WorkspaceSettings;
pub(super) use workspace::{SeatWorkspace, WorkspacePool};

use super::session::{Child, Launch, Mode, Reader, Status, Wire, Writer, malformed};
use crate::fd_message::read_message;
#[cfg(test)]
use crate::fd_message::write_message;
use hirsel_core_driver::code_admission::{
    NativeSemantics, VerifiedRelease, admit_local_serving, limits::local_admission_limits,
};
use hirsel_core_driver::code_store::CodeStore;
use hirsel_core_driver::native::recipe_build::ServingExecutor;
use hirsel_core_driver::{native::Link, native::NativeOptions};
use hirsel_core_ids::ContentHash;
use hirsel_core_ir::release_recipe::ObjectRef;
use hirsel_core_net::LaunchPlan;
use hirsel_pack::packed_place::{
    HeadCheckout, PackedError, PackedImage, PackedPlace, PackedSlot, PlaceStop, PreparedRoutes,
    ServedGeneration, StagedPlace, serving_launch,
};
use hirsel_rt_host::entry::{ExecutionGrants, ExecutionScope, ServingScope, StopRequest};
use hirsel_rt_host::{
    host::resolver::Resolver,
    secret::rights::{EntryRights, SeatRights},
};
use hirsel_rt_kernel::run_stop::ContainedWorker;
use hirsel_rt_kernel::units::HostPool;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io;
use std::os::fd::{FromRawFd, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

impl super::Image {
    pub fn copy(&self) -> Option<Self> {
        let artifact = match &self.artifact {
            super::Artifact::Packed(place) => super::Artifact::Packed(super::PackedRelease {
                code: place.code.clone(),
                root: place.root,
                decoded_bytes: place.decoded_bytes,
                module: place.module.clone(),
            }),
            super::Artifact::Executable {
                path,
                file: super::ImageFile::Verified(file),
            } => super::Artifact::Executable {
                path: path.clone(),
                file: super::ImageFile::Verified(file.try_clone().ok()?),
            },
            _ => return None,
        };
        Some(Self {
            sealed: self.sealed.clone(),
            artifact,
            services: self.services.clone(),
            digest: self.digest,
            assembly: self.assembly,
            recipe: self.recipe,
            n_place: self.n_place,
            place: self.place,
            recording: self.recording,
            prefix: self.prefix.clone(),
            edge: self.edge.clone(),
            env: self.env.clone(),
        })
    }
}

mod dev_module;
pub use dev_module::{
    DevAdmission, DevDriverAdmission, DevDriverRefusal, DevModule, driver_release,
};

pub(super) const ORDER_FD: RawFd = 3;

enum Phase {
    Starting(Option<Status>),
    Serving {
        control: Option<candidate::Control>,
        stop: PlaceStop,
        drain: Option<StopRequest>,
        workspace: Option<Arc<Hold>>,
    },
}

fn stop_place(board: &mut Board, child: &Child, kill: bool) {
    let Some(Phase::Serving {
        control,
        stop,
        drain,
        workspace,
    }) = board.places.get(child)
    else {
        return;
    };
    if let Some(control) = control {
        control.revoke();
    }
    if let Some(hold) = workspace {
        hold.close();
    }
    match drain {
        Some(drain) if !kill => stop.request_drain(drain),
        None if !kill => board.tell(Notice::Drain(child.clone())),
        _ => {
            stop.request_host_stop();
        }
    }
}

fn watch_holds(board: std::sync::Weak<Mutex<Board>>, hold: std::time::Duration) {
    let tick = (hold / 4).clamp(
        std::time::Duration::from_millis(10),
        std::time::Duration::from_secs(1),
    );
    while let Some(board) = board.upgrade() {
        let mut board = board.lock().unwrap();
        let now = std::time::Instant::now();
        let due: Vec<(Child, Overdue)> = board
            .places
            .iter()
            .filter_map(|(child, phase)| match phase {
                Phase::Serving {
                    workspace: Some(held),
                    ..
                } => Some((child.clone(), held.overdue(now, hold)?)),
                _ => None,
            })
            .collect();
        for (child, overdue) in due {
            stop_place(&mut board, &child, overdue == Overdue::Kill);
        }
        drop(board);
        std::thread::sleep(tick);
    }
}

type Error = Box<dyn std::error::Error + Send + Sync>;

fn null() -> io::Result<OwnedFd> {
    Ok(File::options().write(true).open("/dev/null")?.into())
}

fn program_arguments(launch: &Launch, activation: u64) -> Vec<Vec<u8>> {
    std::iter::once(format!("--hirsel-activation={activation}"))
        .chain(launch.args.iter().cloned())
        .map(String::into_bytes)
        .collect()
}

struct Replacement {
    lease: Option<candidate::Lease>,
    place: StagedPlace,
    plan: LaunchPlan,
}

struct Held {
    generation: [u8; 32],
    staged: Option<Replacement>,
    dev: Option<candidate::Resident>,
    root: ServedGeneration,
    root_reaped: bool,
    published: Vec<PackedPlace>,
    head: HeadCheckout,
    plan: LaunchPlan,
    slot: PackedSlot,
    execution: usize,
    tail_source: u64,
}

impl Held {
    fn reap(&mut self, runtime: &mut ContainedWorker) -> bool {
        if !self.root_reaped && self.root.reap(runtime).unwrap_or(false) {
            self.root_reaped = true;
        }
        for place in self.published.extract_if(.., |place| place.retired()) {
            let _ = place.retire(runtime);
        }
        !self.root_reaped || !self.published.is_empty()
    }
}

pub(super) use admitted::admit_packed;

#[derive(Default)]
struct AdmittedCache {
    dev: Option<Box<candidate::Open>>,
    releases: admitted::AdmittedCache,
    prepared: PreparedRoutes,
}

struct Host<'a> {
    compiler: hirsel_core_ids::CompilerIdentity,
    pool: &'a HostPool,
    workspace: Arc<WorkspacePool>,
    installer: &'static hirsel_code::ServingInstaller,
    board: Arc<Mutex<Board>>,
    places: BTreeMap<Child, Held>,
    reapable: BTreeSet<Child>,
    admitted: AdmittedCache,
}

impl Host<'_> {
    fn install(
        &mut self,
        code: &std::path::Path,
        root: hirsel_core_ir::release_recipe::ObjectRef,
        decoded_bytes: u64,
        module: &std::path::Path,
        digest: ContentHash,
    ) -> Result<(LaunchPlan, hirsel_mod::ServingRecipe, PackedImage, bool), Error> {
        let admitted =
            self.admitted
                .releases
                .get_or_load(self.compiler, code, root, decoded_bytes)?;
        let install = |refusal| format!("install: {refusal:?}");
        let (image, live) =
            match PackedImage::live(self.installer, &admitted.recipe, digest).map_err(install)? {
                Some(image) => (image, true),
                None => {
                    let file = File::open(module)?;
                    let image = PackedImage::open(self.installer, &admitted.recipe, &file, digest)
                        .map_err(install)?;
                    (image, false)
                }
            };
        Ok((admitted.plan.clone(), admitted.recipe.clone(), image, live))
    }

    #[expect(clippy::too_many_arguments, reason = "packed Place start rights")]
    fn start(
        &mut self,
        runtime: &mut ContainedWorker,
        start: Start,
        control: OwnedFd,
        front: OwnedFd,
        workdir: OwnedFd,
        stderr: OwnedFd,
        places: Option<OwnedFd>,
        seat: Option<SeatRights>,
        entries: EntryRights,
        resolver: Resolver,
        assets: Option<OwnedFd>,
        store: Option<OwnedFd>,
    ) -> Result<(), Error> {
        let child = start.launch.child();
        let Mode::Serving(generation, serve) = &start.launch.mode else {
            return Err("a pack host serves only a serving launch".into());
        };
        if let Some(why) = crate::operator::process_allowance(
            start.launch.core_allowances.as_ref(),
            start.launch.net_allowances.as_ref(),
        ) {
            return Err(why.into());
        }
        let mut trace = hirsel_rt_kernel::wake_phases::PackedStart::begin();
        let (plan, recipe, mut image, live) = self.install(
            &start.code,
            start.root,
            start.decoded_bytes,
            &start.module,
            ContentHash(start.digest),
        )?;
        if let Some(trace) = &mut trace {
            trace.adopted(live);
        }
        let launch = serving_launch(&recipe, start.digest, &plan.target, start.n_place)
            .with_caller_birth(
                matches!(serve.room, super::session::ServingRoom::Required(_))
                    .then(|| child.group.name.clone()),
            )
            .with_wake(serve.idle)
            .with_serving_generation(*generation)
            .with_asset_generation(
                assets
                    .as_ref()
                    .map(|_| start.launch.generation)
                    .filter(|g| *g != [0; 32]),
            )
            .with_store_id(serve.store_id)
            .with_witness(serve.witness)
            .with_move_envelope(serve.move_envelope.clone())
            .with_retention(
                start
                    .launch
                    .mode
                    .retention_delivery(&start.launch.generation),
            )
            .with_hub_binding_bytes(serve.hub_bindings.clone())
            .with_classes(
                serve
                    .classes
                    .iter()
                    .filter_map(|c| {
                        <[u8; 5]>::try_from(c.tag.as_slice()).ok().map(|tag| {
                            hirsel_core_ids::launch::LaunchClass {
                                param: c.param,
                                tag,
                                bound: c.bound,
                                fence: c.fence.clone(),
                                key_bytes: c.key_bytes,
                                seed_bytes: c.seed_bytes,
                                front_origin: c.front_origin.clone(),
                                name: c.name.clone(),
                                incarnation: c.incarnation,
                                room: c.room.launch_room(),
                                tenant: c.tenant.clone(),
                                hub: c.hub.clone(),
                            }
                        })
                    })
                    .collect(),
            );
        let startup = if start.dev && image.dev_constructor().is_some() {
            if start.launch.recording.is_some() {
                return Err("recording cannot open development control".into());
            }
            Some(candidate::supplier::startup(
                self.compiler,
                &start.code,
                start.root,
                start.decoded_bytes,
                &image,
                &plan,
            )?)
        } else {
            None
        };
        let scope = ExecutionScope {
            workdir,
            assets,
            args: program_arguments(&start.launch, serve.activation),
            launch,
            stdout: Some(null()?),
            stderr: Some(stderr),
            serving: Some(ServingScope {
                front: UnixStream::from(front),
                control: UnixStream::from(control),
                places: places.map(UnixStream::from),
                scratch: start.scratch,
            }),
        };
        let mut seat = seat;
        let hold = if start.journal {
            let workspace =
                SeatWorkspace::new(self.workspace.clone(), &start.launch, plan.root_limit);
            let hold = workspace.hold();
            seat.as_mut()
                .ok_or("a streamed seat without its rights")?
                .attach_workspace(Box::new(workspace))?;
            Some(hold)
        } else {
            None
        };
        let grants = ExecutionGrants::open_serving(&plan, scope, seat, resolver, store, entries)
            .map_err(|refusal| format!("grants: {refusal:?}"))?;
        let dev_control = if let Some(startup) = startup {
            if let Some(policy) =
                candidate::supplier::policy(&start.launch, &startup, &plan, start.n_place)?
            {
                let stream = grants
                    .serving_startup()
                    .ok_or("development startup lacks a serving startup grant")?
                    .open_dev_control()
                    .map_err(|error| format!("dev control: {error}"))?;
                Some((dev_control::ControlChannel::new(stream)?, startup, policy))
            } else {
                None
            }
        } else {
            None
        };
        let drain = grants.stop_request();
        let loader = self.installer.loader();
        let slot = PackedSlot::new(loader);
        image.prestage(&self.admitted.prepared, start.n_place, plan.root_limit);
        if let Some(trace) = &mut trace {
            trace.staging();
        }
        let staged = slot
            .stage_serving(runtime, &image, grants)
            .map_err(|error| format!("publish: {error:?}"))?;
        if let Some(trace) = &mut trace {
            trace.publishing();
        }
        let place = staged
            .publish(runtime)
            .map_err(|error| format!("publish: {error:?}"))?;
        self.admitted.prepared = place.prepared_routes();
        let execution_addr = std::ptr::from_ref(place.execution()).addr();
        if let Some(trace) = trace {
            let group = &child.group.name;
            trace.published(execution_addr, group, *generation, serve.store_id);
        }
        let head = place.head_checkout();
        let stop = place.stop_handle();
        let dev = if let Some((channel, startup, policy)) = dev_control {
            let handle = head
                .registration_handle()
                .ok_or("missing initial issuer registration")?;
            self.admitted.dev = candidate::supplier::opening(
                child.clone(),
                ContentHash(start.digest),
                plan.clone(),
                start.n_place,
                policy,
                startup,
                handle,
            );
            let resident = self.admitted.open_dev(
                &child,
                ContentHash(start.digest),
                &plan,
                head.version(),
                head.registration_handle(),
                |scope| head.bind_current(scope),
            );
            self.admitted.dev = None;
            let on_disconnect = stop.clone();
            resident.attach_control(channel, move || {
                on_disconnect.request_host_stop();
            })?;
            if !resident.is_bound() {
                return Err("development issuer refused initial registration binding".into());
            }
            Some(resident)
        } else if start.dev {
            Some(self.admitted.open_dev(
                &child,
                ContentHash(start.digest),
                &plan,
                head.version(),
                None,
                |_| false,
            ))
        } else {
            None
        };
        self.board
            .lock()
            .unwrap()
            .places
            .insert(child.clone(), Phase::Starting(None));
        let (board, ended) = (self.board.clone(), child.clone());
        // SAFETY: the grants come from the plan of the release this image was
        // assembled from. Apart from its stop handle, only this thread enters
        // its Execution besides the Place's own Units: to stage, publish or
        // abandon a replacement, between two order reads.
        let served = unsafe {
            place.serve(runtime, &mut loader.worker(), self.pool, move |result| {
                let status = match result {
                    Ok(code) => Status::Code(code.into()),
                    Err(_) => Status::Signal(libc::SIGKILL),
                };
                let mut board = board.lock().unwrap();
                match board.places.get_mut(&ended) {
                    Some(Phase::Starting(early)) => *early = Some(status),
                    _ => {
                        if let Some(removed) = board.places.remove(&ended) {
                            if let Phase::Serving {
                                control: Some(control),
                                ..
                            } = removed
                            {
                                control.revoke();
                            }
                            board.ended.push(ended.clone());
                        }
                        board.tell(Notice::Ended(ended, status));
                        board.notify_reap();
                    }
                }
            })
        };
        let mut board = self.board.lock().unwrap();
        let early = match board.places.remove(&child) {
            Some(Phase::Starting(early)) => early,
            _ => None,
        };
        let root = served.map_err(|error| format!("serve: {error:?}"))?;
        board.tell(Notice::Started(child.clone()));
        match early {
            Some(status) => board.tell(Notice::Ended(child, status)),
            None => {
                board.places.insert(
                    child.clone(),
                    Phase::Serving {
                        control: dev.as_ref().map(|resident| resident.control.clone()),
                        stop,
                        drain,
                        workspace: hold,
                    },
                );
                static NEXT_TAIL_SOURCE: std::sync::atomic::AtomicU64 =
                    std::sync::atomic::AtomicU64::new(1);
                let held = Held {
                    generation: start.launch.generation,
                    staged: None,
                    dev,
                    root,
                    root_reaped: false,
                    published: Vec::new(),
                    head,
                    plan,
                    slot,
                    execution: execution_addr,
                    tail_source: NEXT_TAIL_SOURCE
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                };
                self.places.insert(child, held);
            }
        }
        Ok(())
    }

    fn stage(&mut self, runtime: &mut ContainedWorker, stage: &Stage) -> Result<(), Unstaged> {
        let began = std::time::Instant::now();
        let failed = |error: Error| Unstaged::Failed(error.to_string());
        if !self.places.contains_key(&stage.child) {
            return Err(failed("the pack host does not serve this Place".into()));
        }
        let (plan, _recipe, image, _live) = self
            .install(
                &stage.code,
                stage.root,
                stage.decoded_bytes,
                &stage.module,
                ContentHash(stage.digest),
            )
            .map_err(failed)?;
        let held = self.places.get_mut(&stage.child).expect("checked above");
        admitted::check_launch(held.generation, stage.generation, &held.plan, &plan)?;
        let refusal = |error| match error {
            PackedError::Draining(handle) => Unstaged::Draining(handle),
            PackedError::Slot(hirsel_code::Stop::Capacity) => Unstaged::Failed(format!(
                "stage: Capacity ({})",
                crate::launch_settings::MODULE_RETIRED.key,
            )),
            error => Unstaged::Failed(format!("stage: {error:?}")),
        };
        let (place, lease) = match (&held.dev, stage.dev_pause_ms) {
            (None, None) => {
                Self::abandon(runtime, held).map_err(failed)?;
                let place = held
                    .slot
                    .stage_replacement(runtime, &held.head, &image, plan.root_limit, stage.n_place)
                    .map_err(refusal)?;
                (place, None)
            }
            (Some(dev), Some(ms)) => {
                if held.staged.is_some() {
                    return Err(Unstaged::Busy);
                }
                let deadline = began
                    .checked_add(std::time::Duration::from_millis(ms))
                    .ok_or(Unstaged::Busy)?;
                let startup = candidate::supplier::startup(
                    self.compiler,
                    &stage.code,
                    stage.root,
                    stage.decoded_bytes,
                    &image,
                    &plan,
                )
                .map_err(failed)?;
                if std::time::Instant::now() >= deadline {
                    return Err(Unstaged::Busy);
                }
                let admission = dev.authorize(
                    &stage.child,
                    held.head.version(),
                    ContentHash(stage.digest),
                    &plan,
                    Some(candidate::supplier::Target {
                        generation: stage.generation,
                        head: &held.head,
                        image: &image,
                        n_place: stage.n_place,
                        startup,
                    }),
                )?;
                let place = held
                    .slot
                    .stage_candidate(
                        runtime,
                        &held.head,
                        &image,
                        plan.root_limit,
                        stage.n_place,
                        admission.owner.scope().clone(),
                    )
                    .map_err(refusal)?;
                let Some(handle) = place.registration_handle() else {
                    let _ = place.abandon(runtime);
                    return Err(Unstaged::LaunchResources);
                };
                let lease = match dev.stage(admission, handle, deadline) {
                    Ok(lease) => lease,
                    Err(why) => {
                        let _ = place.abandon(runtime);
                        return Err(why);
                    }
                };
                (place, Some(lease))
            }
            _ => return Err(Unstaged::LaunchResources),
        };
        held.staged = Some(Replacement { lease, place, plan });
        Ok(())
    }

    fn abandon(runtime: &mut ContainedWorker, held: &mut Held) -> Result<(), Error> {
        if let Some(candidate) = held.staged.take() {
            if let Some(lease) = candidate.lease {
                held.dev
                    .as_ref()
                    .expect("development candidate")
                    .abandon(lease);
            }
            candidate
                .place
                .abandon(runtime)
                .map_err(|error| format!("abandon: {error:?}"))?;
        }
        Ok(())
    }

    fn publish(&mut self, runtime: &mut ContainedWorker, child: &Child) -> Result<(), Error> {
        let held = self
            .places
            .get_mut(child)
            .ok_or("the pack host does not serve this Place")?;
        let Replacement { lease, place, plan } =
            held.staged.take().ok_or("no replacement is staged")?;
        let predecessor = held.head.version();
        let digest = place.digest();
        let handle = place.registration_handle();
        let development = lease.is_some();
        let publish = || -> Result<u64, Error> {
            let place = place
                .publish(runtime)
                .map_err(|error| format!("publish: {error:?}"))?;
            held.head = place.head_checkout();
            held.published.push(place);
            if development {
                held.plan = plan;
            }
            Ok(held.head.version())
        };
        let result = if let Some(lease) = lease {
            let dev = held.dev.as_mut().expect("development candidate");
            if let Err(error) = dev.publish(lease, child, predecessor, digest, handle, publish) {
                self.stop(child, true);
                return Err(error);
            }
            Ok(())
        } else {
            publish().map(drop)
        };
        if result.is_ok() {
            self.reapable.insert(child.clone());
        }
        result
    }

    fn stop(&self, child: &Child, kill: bool) {
        stop_place(&mut self.board.lock().unwrap(), child, kill);
    }

    fn reap_places(&mut self, runtime: &mut ContainedWorker) -> bool {
        let ended: Vec<Held> = {
            let mut board = self.board.lock().unwrap();
            if board.ended.is_empty() {
                Vec::new()
            } else {
                let gone = std::mem::take(&mut board.ended);
                gone.into_iter()
                    .filter(|c| !board.places.contains_key(c))
                    .filter_map(|c| {
                        self.reapable.remove(&c);
                        self.places.remove(&c)
                    })
                    .collect()
            }
        };
        let reaped = !ended.is_empty();
        drop(ended);
        if !self.reapable.is_empty() {
            let places = &mut self.places;
            self.reapable
                .retain(|child| places.get_mut(child).is_some_and(|held| held.reap(runtime)));
        }
        reaped
    }

    fn orders(
        &mut self,
        runtime: &mut ContainedWorker,
        mut orders: UnixStream,
        room: &super::session::PoolId,
    ) -> io::Result<()> {
        const COLLECT_IDLE: std::time::Duration = std::time::Duration::from_millis(500);
        const COLLECT_MAX_DEFER: std::time::Duration = std::time::Duration::from_secs(2);
        let mut legs = front::Legs::default();
        let mut reap_rx = self.board.lock().unwrap().take_reap_rx();
        let mut dirty_since: Option<std::time::Instant> = None;
        loop {
            self.board.lock().unwrap().check()?;
            if self.reap_places(runtime) {
                dirty_since.get_or_insert_with(std::time::Instant::now);
            }
            if let Some(rx) = reap_rx.as_mut() {
                let timeout = if dirty_since.is_some() { 500 } else { -1 };
                let polled = notices::poll_orders(&orders, rx, timeout)?;
                if polled.reap_woken && self.reap_places(runtime) {
                    dirty_since.get_or_insert_with(std::time::Instant::now);
                }
                if !polled.order_ready {
                    // Trap retired text while idle so the next install starts without it.
                    let _ = self.installer.loader().reclaim();
                    if dirty_since.is_some_and(|since| {
                        polled.timed_out || since.elapsed() >= COLLECT_MAX_DEFER
                    }) {
                        crate::packed_writer::release_process_memory();
                        dirty_since = None;
                    }
                    continue;
                }
            }
            let (bytes, rights) = match read_message(&mut orders) {
                Ok(message) => message,
                Err(error) => {
                    self.board.lock().unwrap().check()?;
                    if error.kind() == io::ErrorKind::UnexpectedEof {
                        return Ok(());
                    }
                    return Err(error);
                }
            };
            match Order::decode(&bytes)? {
                Order::Front(owner, action) => {
                    let serving = self.places.contains_key(&owner.child());
                    legs.apply(owner, action, rights, serving);
                }
                Order::Start(start) => {
                    let child = start.launch.child();
                    if !matches!(&start.launch.mode, Mode::Serving(_, serve) if serve.room.pool().as_ref() == Some(room))
                    {
                        self.board.lock().unwrap().tell(Notice::Refused(
                            child,
                            "start outside the locked Room".into(),
                        ));
                        continue;
                    }
                    let mut rights = rights.into_iter();
                    let absent = || malformed("pack host start rights");
                    let control = rights.next().ok_or_else(absent)?;
                    let front = rights.next().ok_or_else(absent)?;
                    let workdir = rights.next().ok_or_else(absent)?;
                    let stderr = rights.next().ok_or_else(absent)?;
                    let places = start
                        .places
                        .then(|| rights.next().ok_or_else(absent))
                        .transpose()?;
                    let has_secret_rights = matches!(&start.launch.mode, Mode::Serving(..))
                        && start.launch.seat.is_some();
                    if has_secret_rights != start.journal {
                        return Err(absent());
                    }
                    let entry_pipe = (has_secret_rights || start.entry_rights)
                        .then(|| rights.next().ok_or_else(absent))
                        .transpose()?;
                    let journal = start
                        .journal
                        .then(|| {
                            Ok::<_, io::Error>((
                                rights.next().ok_or_else(absent)?,
                                rights.next().ok_or_else(absent)?,
                                rights.next().ok_or_else(absent)?,
                            ))
                        })
                        .transpose()?;
                    let assets = start
                        .assets
                        .then(|| rights.next().ok_or_else(absent))
                        .transpose()?;
                    let store = start
                        .store
                        .then(|| rights.next().ok_or_else(absent))
                        .transpose()?;
                    let resolver = match start.resolver {
                        None => Resolver::default(),
                        Some(instance) => {
                            Resolver::launcher(hirsel_core_net::resolver::Client::new(
                                UnixStream::from(rights.next().ok_or_else(absent)?),
                                instance,
                            ))
                        }
                    };
                    if rights.next().is_some() {
                        return Err(absent());
                    }
                    let started = entry_pipe
                        .map(|pipe| EntryRights::receive(pipe, has_secret_rights))
                        .transpose()
                        .map(Option::unwrap_or_default)
                        .and_then(|(entries, mut seat)| {
                            if let Some((data, control, object)) = journal {
                                seat.as_mut()
                                    .ok_or_else(absent)?
                                    .attach_journal(data, control, object)?;
                            }
                            Ok((entries, seat))
                        })
                        .map_err(Error::from)
                        .and_then(|(entries, seat)| {
                            self.start(
                                runtime, *start, control, front, workdir, stderr, places, seat,
                                entries, resolver, assets, store,
                            )
                        });
                    if let Err(error) = started {
                        let mut board = self.board.lock().unwrap();
                        board.tell(Notice::Refused(child, error.to_string()));
                    }
                    dirty_since.get_or_insert_with(std::time::Instant::now);
                }
                Order::Stop(child) => self.stop(&child, false),
                Order::Kill(child) => self.stop(&child, true),
                Order::Stage(stage) => {
                    let notice = match self.stage(runtime, &stage) {
                        Ok(()) => Notice::Staged(stage.child),
                        Err(why) => Notice::Unstaged(stage.child, why),
                    };
                    self.board.lock().unwrap().tell(notice);
                    dirty_since.get_or_insert_with(std::time::Instant::now);
                }
                Order::Publish(child) => {
                    let notice = match self.publish(runtime, &child) {
                        Ok(()) => Notice::Published(child),
                        Err(error) => Notice::Unstaged(child, Unstaged::Failed(error.to_string())),
                    };
                    self.board.lock().unwrap().tell(notice);
                    dirty_since.get_or_insert_with(std::time::Instant::now);
                }
                Order::Abandon(child) => {
                    if let Some(held) = self.places.get_mut(&child)
                        && let Err(error) = Self::abandon(runtime, held)
                    {
                        let why = Unstaged::Failed(error.to_string());
                        self.board
                            .lock()
                            .unwrap()
                            .tell(Notice::Unstaged(child, why));
                    }
                }
                Order::Tail(req_id, child, cursor, max_bytes) => {
                    let outcome = self.tail_place(&child, &cursor, max_bytes as usize);
                    self.board
                        .lock()
                        .unwrap()
                        .tell(Notice::Tailed(req_id, outcome));
                }
            }
            if dirty_since.is_some_and(|since| {
                let elapsed = since.elapsed();
                elapsed >= COLLECT_MAX_DEFER
                    || (elapsed >= COLLECT_IDLE && !notices::order_pending(&orders))
            }) {
                self.reap_places(runtime);
                crate::packed_writer::release_process_memory();
                dirty_since = None;
            }
        }
    }
}

/// # Safety
/// Call only at single-threaded process startup, with any telemetry descriptor
/// transferred by the launcher and still unowned in this process.
#[doc(hidden)]
pub unsafe fn run_worker(
    compiler: hirsel_core_ids::CompilerIdentity,
    workspace: WorkspaceSettings,
    room: &str,
    retired_code_bytes: u64,
) -> i32 {
    let Some(room) = super::session::PoolId::from_argument(room) else {
        eprintln!("hirsel pack host: invalid pool");
        return 1;
    };
    // SAFETY: fcntl duplicates an open descriptor without taking ownership.
    let order_fd = unsafe { libc::fcntl(ORDER_FD, libc::F_DUPFD_CLOEXEC, 0) };
    if order_fd < 0 {
        eprintln!("hirsel pack host: missing launcher order stream");
        return 1;
    }
    // SAFETY: fcntl returned a newly owned descriptor.
    let orders = UnixStream::from(unsafe { OwnedFd::from_raw_fd(order_fd) });
    if let Err(error) = orders.peer_addr() {
        eprintln!("hirsel pack host: invalid launcher order stream: {error}");
        return 1;
    }
    // SAFETY: the worker has started no thread yet.
    if let Err(error) = unsafe { hirsel_rt_kernel::telemetry::bootstrap() } {
        eprintln!("hirsel pack host: {error}");
        return 1;
    }
    let workers = hirsel_rt_kernel::units::resolve_workers(0, 0);
    let served = HostPool::scope(workers, POOL_BYTES, |pool| {
        let installer =
            start_installer(retired_code_bytes).map_err(|refused| format!("{refused:?}"))?;
        let notices = orders.try_clone().and_then(Board::new);
        let board = Arc::new(Mutex::new(notices.map_err(|e| e.to_string())?));
        let watched = Arc::downgrade(&board);
        let hold = std::time::Duration::from_millis(workspace.hold_ms);
        std::thread::Builder::new()
            .name("hirsel-pack-holds".into())
            .spawn(move || watch_holds(watched, hold))
            .map_err(|error| error.to_string())?;
        let mut host = Host {
            compiler,
            pool,
            workspace: WorkspacePool::new(workspace),
            installer,
            board,
            places: BTreeMap::new(),
            reapable: BTreeSet::new(),
            admitted: AdmittedCache::default(),
        };
        ContainedWorker::scope(|runtime| host.orders(runtime, orders, &room))
            .map_err(|stop| format!("{stop:?}"))?
            .map_err(|error| error.to_string())
    });
    match served.and_then(std::convert::identity) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("hirsel pack host: {error}");
            70
        }
    }
}

const POOL_BYTES: u64 = 256 << 20;
const BAND_BYTES: usize = 1 << 30;
const INSTALLED_BYTES: u64 = 1 << 30;

fn start_installer(
    retired_code_bytes: u64,
) -> Result<&'static hirsel_code::ServingInstaller, hirsel_pack::Refused> {
    hirsel_pack::start_serving(hirsel_pack::config(
        0,
        hirsel_mod::Mask::PROVIDER,
        BAND_BYTES,
        INSTALLED_BYTES,
        retired_code_bytes,
    ))
}

#[doc(hidden)]
pub fn parse_retired_code_bytes(arg: &std::ffi::OsStr) -> Option<u64> {
    crate::launch_settings::MODULE_RETIRED
        .parse(arg.to_str()?)
        .ok()
}
