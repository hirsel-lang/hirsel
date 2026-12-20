use crate::binding::{Adapters, BoundRow, Storage};
use crate::{
    ActivationError,
    bound_worker::{self, RunError},
};
use hirsel_code::{BindingPublication, BindingSlot, Bindings, Checkout, Loader, Refusal, Worker};
use hirsel_core_ids::module_build::ExportSelection;
use hirsel_mod::{BindingCandidate, ServingRecipe};
use hirsel_rt_host::entry::ExecutionGrants;
use hirsel_rt_host::runner_bindings::{
    RegistrationLease, RowCall, RunnerOperands, ServingFactory, StageRefusal, StagedRegistration,
    candidate::{Owner, Scope, Supplier},
};
use hirsel_rt_kernel::run_stop::{ContainedWorker, Execution};
use std::sync::{Arc, Mutex, Weak};

pub fn serving_launch(
    recipe: &ServingRecipe,
    digest: [u8; 32],
    target: &str,
    n_place: u64,
) -> hirsel_core_ids::launch::Metadata {
    hirsel_core_ids::launch::Metadata::embedded(Some(digest), target, n_place, false)
        .with_launch_identity(Some(recipe.factory.revision.0), true)
}

#[derive(Default)]
pub struct PreparedRoutes(Weak<Routes>);

pub struct PackedImage {
    bindings: Arc<Bindings>,
    identity: ServingIdentity,
    pool: u64,
    routes: Mutex<Vec<Weak<Routes>>>,
}

impl PackedImage {
    pub fn open(
        installer: &hirsel_code::ServingInstaller,
        recipe: &ServingRecipe,
        source: &(impl hirsel_mod::Source + ?Sized),
        assembly_digest: hirsel_core_ids::ContentHash,
    ) -> Result<Self, Refusal> {
        let pool = crate::loader_handle(installer.loader())
            .ok_or(Refusal::Mismatch("unregistered pool"))?;
        let installed = installer.install_place(recipe, source, assembly_digest)?;
        Ok(Self {
            identity: ServingIdentity {
                digest: assembly_digest.0,
                revision: recipe.factory.revision.0,
            },
            bindings: installed.bindings().clone(),
            pool,
            routes: Mutex::default(),
        })
    }

    pub fn live(
        installer: &hirsel_code::ServingInstaller,
        recipe: &ServingRecipe,
        assembly_digest: hirsel_core_ids::ContentHash,
    ) -> Result<Option<Self>, Refusal> {
        let pool = crate::loader_handle(installer.loader())
            .ok_or(Refusal::Mismatch("unregistered pool"))?;
        Ok(installer
            .live_place(recipe, assembly_digest)?
            .map(|installed| Self {
                identity: ServingIdentity {
                    digest: assembly_digest.0,
                    revision: recipe.factory.revision.0,
                },
                bindings: installed.bindings().clone(),
                pool,
                routes: Mutex::default(),
            }))
    }

    pub fn registration(&self) -> &ExportSelection {
        self.bindings.registration()
    }

    pub fn dev_constructor(&self) -> Option<(hirsel_mod::DevBinding, usize)> {
        self.bindings.dev_constructor(self.identity.revision)
    }

    pub fn prestage(&mut self, prepared: &PreparedRoutes, n_place: u64, limit: u64) {
        if let Some(routes) = prepared.0.upgrade()
            && Arc::ptr_eq(&routes.image, &self.bindings)
            && routes.n_place == n_place
            && routes.limit == limit
        {
            self.routes.get_mut().unwrap().push(prepared.0.clone());
        }
    }

    fn routes(&self, entries: Vec<Entry>, n_place: u64, limit: u64) -> Arc<Routes> {
        let mut held = self.routes.lock().unwrap();
        held.retain(|r| r.strong_count() != 0);
        if let Some(routes) = held
            .iter()
            .filter_map(Weak::upgrade)
            .find(|r| r.entries == entries && r.n_place == n_place && r.limit == limit)
        {
            return routes;
        }
        let routes = Arc::new(Routes {
            entries,
            image: self.bindings.clone(),
            n_place,
            limit,
        });
        held.push(Arc::downgrade(&routes));
        routes
    }
}

fn entries(rows: Vec<BoundRow>) -> (Vec<Entry>, Box<[Capture]>) {
    let mut entries = Vec::with_capacity(rows.len());
    let mut captures = Vec::with_capacity(rows.len());
    for row in rows {
        captures.push(Capture {
            address: row.capture,
            declarations: row.declarations,
        });
        entries.push(Entry {
            key: row.key,
            candidate: row.candidate,
            adapters: row.adapters,
            bytes: row.bytes,
            steps: row.steps,
        });
    }
    (entries, captures.into())
}

#[derive(Eq, PartialEq)]
struct Entry {
    pub key: Vec<u8>,
    pub candidate: BindingCandidate,
    pub bytes: u64,
    pub steps: u64,
    pub(super) adapters: Adapters,
}

#[derive(Clone, Copy)]
struct Capture {
    pub(super) address: usize,
    pub(super) declarations: Option<std::num::NonZeroUsize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ServingIdentity {
    digest: [u8; 32],
    revision: [u8; 32],
}

struct Routes {
    entries: Vec<Entry>,
    // Descriptor words in plain captures also borrow the installed image.
    image: Arc<Bindings>,
    n_place: u64,
    limit: u64,
}

impl From<std::io::Error> for PackedError {
    fn from(error: std::io::Error) -> Self {
        Self::Admission(error.kind())
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum PackedError {
    Entry(Refusal),
    Activation(ActivationError),
    Slot(hirsel_code::Stop),
    Worker(RunError),
    Admission(std::io::ErrorKind),
    Draining(u64),
}

impl From<StageRefusal> for PackedError {
    fn from(refusal: StageRefusal) -> Self {
        match refusal {
            StageRefusal::Draining(generation) => Self::Draining(generation),
            StageRefusal::Refused(kind) => Self::Admission(kind),
        }
    }
}

pub struct PackedSlot {
    slot: BindingSlot,
}

struct Activation {
    // The generation's Runner registration, dropped before the table it names.
    lease: Option<RegistrationLease>,
    // A stopped execution reclaims its guest owners before storage drops its image.
    execution: Arc<Execution>,
    storage: Storage,
    // Keep the reservation through the table's final guest release.
    _issuer: Option<Arc<Scope>>,
    limit: u64,
}

impl Activation {
    fn close(&mut self, worker: &mut ContainedWorker) -> Result<(), PackedError> {
        drop(self.lease.take());
        if !self.storage.live || self.execution.is_ended() {
            return Ok(());
        }
        bound_worker::run(worker, &self.execution, self.limit, |ctx| {
            // SAFETY: this instance has exclusive custody during retirement.
            unsafe { self.storage.finish(ctx) }
        })
        .map_err(PackedError::Worker)?
        .map_err(PackedError::Activation)
    }
}

impl Drop for Activation {
    fn drop(&mut self) {
        drop(self.lease.take());
        if self.storage.live && !self.execution.is_ended() {
            let result = ContainedWorker::scope(|worker| self.close(worker));
            if !matches!(result, Ok(Ok(()))) {
                self.execution.request_host_stop();
            }
        }
    }
}

struct FactoryLaunch {
    dev: bool,
    grants: ExecutionGrants,
    reservation: ServingFactory,
}

enum Registration<'a> {
    Serving(ExecutionGrants),
    Replacement(&'a Arc<Execution>, Option<Arc<Scope>>),
}

impl PackedSlot {
    pub fn new(loader: &Loader) -> Self {
        Self {
            slot: BindingSlot::new(loader),
        }
    }

    pub fn stage_serving(
        &self,
        worker: &mut ContainedWorker,
        image: &PackedImage,
        grants: ExecutionGrants,
    ) -> Result<StagedPlace, PackedError> {
        let config = grants.config();
        // SAFETY: grants pins its launch metadata through registration.
        let launch =
            unsafe { config.launch.as_ref() }.ok_or(PackedError::Entry(Refusal::NoEntry))?;
        if image.bindings.serving_factory().is_none()
            || launch.digest() != image.identity.digest
            || launch.revision() != Some(image.identity.revision)
        {
            return Err(PackedError::Entry(Refusal::Mismatch("serving launch")));
        }
        self.register(
            worker,
            0,
            image,
            config.root_limit,
            launch.n_place(),
            Registration::Serving(grants),
        )
    }

    pub fn stage_replacement(
        &self,
        worker: &mut ContainedWorker,
        head: &HeadCheckout,
        image: &PackedImage,
        root_limit: u64,
        n_place: u64,
    ) -> Result<StagedPlace, PackedError> {
        if !self.slot.owns(&head.checkout) {
            return Err(PackedError::Entry(Refusal::Mismatch("resident head slot")));
        }
        self.register(
            worker,
            head.checkout.version(),
            image,
            root_limit,
            n_place,
            Registration::Replacement(&head.execution, None),
        )
    }

    fn register(
        &self,
        worker: &mut ContainedWorker,
        expected: u64,
        image: &PackedImage,
        root_limit: u64,
        n_place: u64,
        registration: Registration<'_>,
    ) -> Result<StagedPlace, PackedError> {
        let binding = self
            .slot
            .stage(expected, &image.bindings)
            .map_err(PackedError::Slot)?;
        let execution = match &registration {
            Registration::Replacement(execution, _) => Arc::clone(execution),
            _ => Arc::new(
                Execution::in_pool(image.pool)
                    .ok_or(PackedError::Slot(hirsel_code::Stop::WrongPool))?,
            ),
        };
        let candidate = match &registration {
            Registration::Replacement(_, scope) => scope.clone(),
            _ => None,
        };
        let serving = match registration {
            Registration::Serving(grants) => {
                let dev = grants
                    .serving_startup()
                    .is_some_and(|startup| startup.has_dev_control());
                if dev && image.dev_constructor().is_none() {
                    return Err(PackedError::Entry(Refusal::Mismatch("development factory")));
                }
                Some(FactoryLaunch {
                    dev,
                    reservation: grants.bind_factory(&execution)?,
                    grants,
                })
            }
            _ => None,
        };
        let mut activation = Activation {
            lease: None,
            execution,
            _issuer: candidate.clone(),
            storage: Storage::new(image.bindings.clone()).map_err(PackedError::Activation)?,
            limit: root_limit,
        };
        let mut rows = Vec::new();
        let result = bound_worker::run(worker, &activation.execution, root_limit, |ctx| {
            // SAFETY: this worker is in the image's pool. All owners stay on its host stack.
            unsafe {
                #[cfg(test)]
                if candidate.is_some() {
                    candidate_laws::INITIALIZED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                activation.storage.initialize(ctx, n_place)?;
                activation.storage.read_rows(ctx, &mut rows)
            }
        })
        .map_err(PackedError::Worker)?
        .map_err(PackedError::Activation);
        if let Err(error) = result {
            activation.close(worker)?;
            return Err(error);
        }
        let (entries, mut captures) = entries(rows);
        let routes = image.routes(entries, n_place, root_limit);
        let mut lease = None;
        if serving.is_none()
            && let Some(transfer) = image.bindings.handoff()
        {
            let directory = ServingDirectory {
                candidate: candidate.clone(),
                routes: routes.clone(),
                captures: std::mem::take(&mut captures),
                table: activation.storage.table() as usize,
                transfer,
            };
            // SAFETY: the stage and its publication hold the table, its image
            // and the lease together, and drop the lease first.
            match unsafe {
                match &candidate {
                    Some(scope) => StagedRegistration::stage_candidate(
                        &activation.execution,
                        Arc::new(directory),
                        scope.clone(),
                    ),
                    None => StagedRegistration::stage(&activation.execution, Arc::new(directory)),
                }
            } {
                Ok(staged) => lease = Some(staged),
                // A head called only by its host has no Runner dispatch to protect.
                Err(StageRefusal::Refused(std::io::ErrorKind::NotFound)) if candidate.is_none() => {
                }
                Err(refusal) => {
                    activation.close(worker)?;
                    return Err(refusal.into());
                }
            }
        }
        let instance = Instance {
            activation: Box::new(activation),
            captures,
        };
        Ok(StagedPlace {
            serving,
            lease,
            binding,
            routes,
            instance,
        })
    }
}

pub struct StagedPlace {
    // Dropped before the instance whose table it names.
    lease: Option<StagedRegistration>,
    binding: BindingPublication,
    routes: Arc<Routes>,
    instance: Instance,
    serving: Option<FactoryLaunch>,
}

impl StagedPlace {
    pub fn registration_handle(&self) -> Option<u64> {
        self.lease.as_ref().map(|lease| lease.0.record.id)
    }

    pub fn digest(&self) -> hirsel_core_ids::ContentHash {
        self.routes.image.image().digest()
    }

    pub fn publish(mut self, worker: &mut ContainedWorker) -> Result<PackedPlace, PackedError> {
        if self.serving.as_ref().is_some_and(|factory| factory.dev) {
            self.instance.install_factory(&self.routes)?;
        }
        let slot = || self.binding.publish().map_err(PackedError::Slot);
        let published = match self.lease.take() {
            Some(staged) => staged
                .publish(slot)
                .map(|(checkout, lease)| (checkout, Some(lease))),
            None => slot().map(|checkout| (checkout, None)),
        };
        let (checkout, lease) = match published {
            Ok(published) => published,
            Err(error) => {
                self.instance.activation.close(worker)?;
                return Err(error);
            }
        };
        if let Some(lease) = lease {
            self.instance.activation.lease = Some(lease);
        }
        Ok(PackedPlace {
            serving: self.serving,
            instance: self.instance,
            routes: self.routes,
            checkout,
        })
    }

    pub fn abandon(mut self, worker: &mut ContainedWorker) -> Result<(), PackedError> {
        drop(self.lease.take());
        self.instance.activation.close(worker)
    }
}

pub struct HeadCheckout {
    routes: Weak<Routes>,
    checkout: Checkout,
    execution: Arc<Execution>,
}

struct Instance {
    activation: Box<Activation>,
    captures: Box<[Capture]>,
}

struct ServingDirectory {
    candidate: Option<Arc<Scope>>,
    routes: Arc<Routes>,
    captures: Box<[Capture]>,
    table: usize,
    transfer: hirsel_code::BindingHandoff,
}

impl hirsel_rt_host::runner_bindings::Installed for ServingDirectory {
    fn handoff(&self) -> (usize, hirsel_core_ids::ContentHash) {
        (self.transfer.descriptor, self.transfer.output)
    }

    unsafe fn take(
        &self,
        ctx: *mut hirsel_rt_kernel::Context,
        out: *mut std::ffi::c_void,
        handle: u64,
    ) -> u8 {
        if let Some(candidate) = &self.candidate {
            // SAFETY: stage_candidate matched the closed output and image before
            // registration. The registration pins this table for the one take.
            return unsafe { candidate.take(ctx, out, self.table as *mut u8, handle) };
        }
        type Handoff = unsafe extern "C" fn(
            *mut hirsel_rt_kernel::Context,
            *mut std::ffi::c_void,
            *mut u8,
            u64,
        ) -> u8;
        let handoff: Handoff = unsafe { std::mem::transmute(self.transfer.entry) };
        // The host supplies this generation’s handle. The transfer keeps capture
        // owners in the table and moves exclusive hooks to their owning tasks.
        unsafe { handoff(ctx, out, self.table as *mut u8, handle) }
    }

    unsafe fn invoke(
        &self,
        execution: &Execution,
        ctx: *mut hirsel_rt_kernel::Context,
        out: *mut std::ffi::c_void,
        slot: u64,
        operands: RunnerOperands,
    ) -> u8 {
        let Some(index) = usize::try_from(slot)
            .ok()
            .filter(|&i| i < self.captures.len())
        else {
            return unsafe { hirsel_rt_host::runner_bindings::no_entry(ctx) };
        };
        // SAFETY: the Runner supplies a live context and this registration
        // pins both the selected adapter and its capture until return.
        if !execution.owns_context(unsafe { &*ctx }) {
            return unsafe { hirsel_rt_host::runner_bindings::no_entry(ctx) };
        }
        let capture = self.captures[index];
        let call = RowCall {
            adapters: &self.routes.entries[index].adapters,
            capture: capture.address,
            declarations: capture.declarations,
        };
        unsafe { call.invoke(ctx, out, operands) }
            .unwrap_or_else(|| unsafe { hirsel_rt_host::runner_bindings::no_entry(ctx) })
    }
}

#[derive(Clone)]
pub struct PlaceStop(Arc<Execution>);

impl PlaceStop {
    pub fn request_host_stop(&self) -> bool {
        self.0.request_host_stop()
    }

    pub fn request_drain(&self, request: &hirsel_rt_host::entry::StopRequest) {
        request.request(&self.0)
    }

    pub fn end_reason(&self) -> Option<hirsel_rt_kernel::run_stop::EndReason> {
        self.0.end_reason()
    }
}

impl Instance {
    fn retired(&self) -> bool {
        self.activation
            .lease
            .as_ref()
            .is_some_and(RegistrationLease::retired)
    }
}

#[derive(Clone)]
pub struct ServedGeneration(Arc<Mutex<Option<Instance>>>);

impl ServedGeneration {
    fn take(&self) -> Option<Instance> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    pub fn retired(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .is_some_and(Instance::retired)
    }

    pub fn reap(&self, worker: &mut ContainedWorker) -> Result<bool, PackedError> {
        let reaped = {
            let mut held = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !held.as_ref().is_some_and(Instance::retired) {
                return Ok(false);
            }
            held.take()
        };
        match reaped {
            Some(mut instance) => instance.activation.close(worker).map(|()| true),
            None => Ok(false),
        }
    }
}

pub struct PackedPlace {
    instance: Instance,
    serving: Option<FactoryLaunch>,
    routes: Arc<Routes>,
    checkout: Checkout,
}

impl PackedPlace {
    pub fn prepared_routes(&self) -> PreparedRoutes {
        PreparedRoutes(Arc::downgrade(&self.routes))
    }

    pub fn version(&self) -> u64 {
        self.checkout.version()
    }

    pub fn head_checkout(&self) -> HeadCheckout {
        HeadCheckout {
            routes: Arc::downgrade(&self.routes),
            checkout: self.checkout.clone(),
            execution: self.instance.activation.execution.clone(),
        }
    }

    pub fn stop_handle(&self) -> PlaceStop {
        PlaceStop(self.instance.activation.execution.clone())
    }

    pub fn retired(&self) -> bool {
        self.instance.retired()
    }

    pub fn execution(&self) -> &Execution {
        &self.instance.activation.execution
    }

    /// Admit the installed factory to a running pool with its Execution's
    /// grants. The retirement callback receives its status after its last Unit
    /// and its registration have retired, and the grants are released then.
    /// Returns the root generation, which the host reaps once its Runner retired
    /// it; the installed image stays until the root retires.
    ///
    /// # Safety
    /// The staged grants must have been opened from the launch plan of the release this
    /// image was installed from. This root and its Units must have exclusive
    /// access to the checkout's Execution from admission through retirement,
    /// except for its stop handle and for a replacement's registration.
    /// [`PackedSlot::stage_replacement`], [`StagedPlace::publish`] and
    /// [`StagedPlace::abandon`] enter the same Execution from the thread that
    /// orders them, which is not one of its Units. That thread holds the
    /// Execution only for the call, and a replacement's launch plan must name
    /// the grants this one was opened with, because the grant table is fixed
    /// when the Execution opens.
    pub unsafe fn serve(
        mut self,
        worker: &mut Worker,
        pool: &hirsel_rt_kernel::units::HostPool,
        ended: impl FnOnce(Result<u8, PackedError>) + Send + 'static,
    ) -> Result<ServedGeneration, PackedError> {
        let entry = self
            .routes
            .image
            .serving_factory()
            .ok_or(PackedError::Entry(Refusal::NoEntry))?;
        let execution = self.instance.activation.execution.clone();
        let checkout = self.checkout.clone();
        worker
            .with_checkout(&checkout, move || {
                let FactoryLaunch {
                    dev,
                    grants,
                    reservation,
                } = self
                    .serving
                    .take()
                    .ok_or(PackedError::Entry(Refusal::NoEntry))?;
                let config = grants.config();
                if dev {
                    let activation = &mut self.instance.activation;
                    let issuer = activation
                        .lease
                        .as_ref()
                        .and_then(|lease| lease.record.issuer())
                        .ok_or(PackedError::Admission(std::io::ErrorKind::PermissionDenied))?;
                    activation._issuer = Some(issuer.clone());
                } else {
                    self.instance.install_factory(&self.routes)?;
                }
                let PackedPlace {
                    instance,
                    routes,
                    checkout,
                    ..
                } = self;
                let factory_slot =
                    BindingSlot::serving(&routes.image).map_err(PackedError::Slot)?;
                reservation.ready(&execution)?;
                let generation = ServedGeneration(Arc::new(Mutex::new(Some(instance))));
                let root = generation.clone();
                let exec_key = std::ptr::from_ref(&*execution) as usize;
                // SAFETY: the loader checked the factory ABI. The retirement callback
                // retains the installed image and every grant through the last Unit.
                let admitted = unsafe {
                    pool.admit_entry(
                        execution,
                        config,
                        std::mem::transmute::<usize, hirsel_rt_kernel::process::Entry>(entry),
                        move |worker, status| {
                            if hirsel_rt_kernel::wake_phases::enabled() {
                                hirsel_rt_kernel::wake_phases::flush_execution(
                                    Some(exec_key),
                                    true,
                                );
                            }
                            let closed = match root.take() {
                                Some(mut instance) => instance.activation.close(worker),
                                None => Ok(()),
                            };
                            let status = closed.and_then(|()| {
                                status.map_err(|end| PackedError::Worker(RunError::Ended(end)))
                            });
                            drop(root);
                            drop((routes, checkout, factory_slot));
                            drop(grants);
                            ended(status);
                        },
                    )
                };
                if admitted.is_ok() && hirsel_rt_kernel::wake_phases::enabled() {
                    hirsel_rt_kernel::wake_phases::record_phase_once(
                        Some(exec_key),
                        "activation_bound",
                    );
                }
                admitted
                    .map(|()| generation)
                    .map_err(|err| PackedError::Admission(err.kind()))
            })
            .map_err(PackedError::Entry)?
            .ok_or(PackedError::Entry(Refusal::NoEntry))?
    }

    pub fn retire(mut self, worker: &mut ContainedWorker) -> Result<(), PackedError> {
        self.instance.activation.close(worker)
    }
}

#[cfg(test)]
mod candidate_laws;

mod candidate;
