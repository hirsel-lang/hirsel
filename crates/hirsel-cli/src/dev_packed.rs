//! Serving a dev Place from dev's own pack host: its module, its open and its
//! staged edits.
use super::*;
use crate::launcher::pack_host::{DevAdmission, DevDriverAdmission, DevModule, driver_release};
use hirsel_core_driver::driver_inventory::{self, DriverReleaseRecipe, Entry};
use std::sync::{Mutex, mpsc};
use std::thread;

/// What dev's pack host made of an announced release root: a Place, or a
/// driver release admitted under its installed provider and approval.
pub(super) enum Admission {
    Place(Result<Box<DevAdmission>, String>),
    Driver(Result<Box<DevDriverAdmission>, String>),
}

/// Why an admitted driver release does not serve: dev's pack host serves
/// Places only.
const DRIVER_SERVING_HOLD: &str =
    "dev serves no admitted driver release yet; only Places are served";

/// How an admitted build serves.
pub(super) enum Serving {
    /// A Place from dev's pack host.
    Packed(Box<DevAdmission>),
    /// A driver release its installed provider and approval vouch for.
    Driver(Box<DevDriverAdmission>),
    /// A Place the pack host refused serves in a process of its own.
    OwnProcess(String),
    /// A host-only driver has no process entry, so a refused driver release
    /// is refused, never rebuilt as an executable.
    Refused(String),
}

impl Admission {
    pub(super) fn check(
        identity: hirsel_core_ids::CompilerIdentity,
        code: PathBuf,
        root: ContentHash,
        frames: Option<&mut hirsel_core_driver::code_admission::DevFrames>,
        inputs: &super::driver::DriverInputs,
    ) -> Self {
        if driver_release(&code, root).is_none() {
            return Self::Place(DevAdmission::check(identity, code, root, frames).map(Box::new));
        }
        let admitted = DevDriverAdmission::check(&code, root, &inputs.authority());
        Self::Driver(admitted.map(Box::new).map_err(super::driver::refusal))
    }

    pub(super) fn serving(self) -> Serving {
        match self {
            Self::Place(Ok(admitted)) => Serving::Packed(admitted),
            Self::Place(Err(why)) => Serving::OwnProcess(why),
            Self::Driver(Ok(admitted)) => Serving::Driver(admitted),
            Self::Driver(Err(why)) => {
                Serving::Refused(format!("the driver release was refused: {why}"))
            }
        }
    }
}

/// A packed Place's or driver release's module, and what a Stage of it names.
pub(super) struct Stageable {
    pub(super) digest: [u8; 32],
    pub(super) revision: Vec<u8>,
    pub(super) target: String,
    pub(super) schema: ContentHash,
    /// The admitted image, until dev's launcher holds it.
    pub(super) host: Option<crate::launcher::Image>,
}

/// A packed image's release identity before its Place reported its Describe.
pub(super) const UNREPORTED: [u8; 32] = [0; 32];

/// A dev session's one Catalog and launcher, shared by every member that serves a packed
/// Place: an App session's in its [`directory::AppHome`], with a Place for each selected
/// Place member; a package session's in its Store, with its one Place. It starts when a
/// member first needs it, and each member registers on its first use.
///
/// The launcher is single-threaded, so one thread owns it for the whole session: members
/// send it work and wait for the answer, one at a time, and every serving child is forked
/// from that same thread.
pub(super) struct Catalog {
    home: Option<Arc<directory::AppHome>>,
    places: u64,
    owner: Mutex<Option<Owner>>,
    pub(super) compiler: Arc<compiler::Slot>,
    pub(super) first_failure: crate::launcher::dev::FirstChildFailure,
}

/// The thread that owns the started Catalog, and its queue.
struct Owner {
    jobs: mpsc::Sender<Job>,
    thread: thread::JoinHandle<()>,
}

type Job = Box<dyn FnOnce(&mut Held) + Send>;

fn catalog_stopped() -> io::Error {
    io::Error::other("the session's Catalog stopped")
}

/// An App member's share of its session: its own dev state root in the App's home, the
/// session's Catalog, and the directory its control socket is keyed by.
pub(super) struct AppMember {
    pub(super) root: PathBuf,
    pub(super) catalog: Arc<Catalog>,
    pub(super) control: PathBuf,
}

impl AppMember {
    /// The shares of an App session's selected Place members, each `(key, package)`, in
    /// order: one Catalog in `home` with a Place for each, and each member's own state root.
    /// A member is found by its package directory, as a package session is, unless another
    /// member serves the same package: then by its own root.
    pub(super) fn allocate(home: &Arc<directory::AppHome>, members: &[(&str, &Path)]) -> Vec<Self> {
        let catalog = Catalog::app(Arc::clone(home), members.len() as u64);
        members
            .iter()
            .map(|&(key, package)| {
                let root = home.member(key);
                let shared = members
                    .iter()
                    .filter(|(_, other)| *other == package)
                    .count()
                    > 1;
                Self {
                    control: if shared {
                        root.clone()
                    } else {
                        package.to_owned()
                    },
                    root,
                    catalog: Arc::clone(&catalog),
                }
            })
            .collect()
    }
}

#[derive(Default)]
struct Held {
    packed: Option<Packed>,
    registered: std::collections::BTreeSet<String>,
}

impl Catalog {
    /// A package session's Catalog, kept in its one member's Store.
    pub(super) fn package() -> Arc<Self> {
        Arc::new(Self {
            home: None,
            places: 1,
            owner: Mutex::default(),
            compiler: Arc::default(),
            first_failure: Default::default(),
        })
    }

    /// An App session's Catalog in `home`, for `places` selected Place members.
    pub(super) fn app(home: Arc<directory::AppHome>, places: u64) -> Arc<Self> {
        Arc::new(Self {
            home: Some(home),
            places,
            owner: Mutex::default(),
            compiler: Arc::default(),
            first_failure: Default::default(),
        })
    }

    pub(super) fn places(&self) -> u64 {
        self.places
    }

    /// The Catalog's state directory, for a member whose dev state is `directory`.
    pub(super) fn state(&self, directory: &directory::Directory) -> PathBuf {
        match &self.home {
            Some(home) => home.catalog(),
            None => directory.store.join("fleet"),
        }
    }

    /// Queue a job on the Catalog thread. It owns every launcher operation even
    /// while a member's compiler is running.
    fn submit<R: Send + 'static>(
        &self,
        start: bool,
        job: impl FnOnce(&mut Held) -> R + Send + 'static,
    ) -> io::Result<Option<mpsc::Receiver<R>>> {
        let jobs = {
            let mut owner = self
                .owner
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if owner.is_none() && start {
                let (jobs, queue) = mpsc::channel::<Job>();
                let thread = thread::Builder::new()
                    .name("hirsel-dev-catalog".into())
                    .spawn(move || {
                        let mut held = Held::default();
                        for job in queue {
                            job(&mut held);
                        }
                    })?;
                *owner = Some(Owner { jobs, thread });
            }
            match owner.as_ref() {
                Some(owner) => owner.jobs.clone(),
                None => return Ok(None),
            }
        };
        let (reply, answer) = mpsc::sync_channel(1);
        let job: Job = Box::new(move |held| {
            let _ = reply.send(job(held));
        });
        if jobs.send(job).is_err() {
            return Ok(None);
        }
        Ok(Some(answer))
    }

    /// `job`'s answer from the Catalog, once some member started it.
    pub(super) fn started<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Packed) -> R + Send + 'static,
    ) -> Option<R> {
        let answer = self.submit(false, move |held| held.packed.as_mut().map(job));
        answer.ok()??.recv().ok()?
    }

    /// Stop the Catalog, its launcher and Fleet, when no other member shares it.
    pub(super) fn close(&self) -> Result<(), Error> {
        if self.places != 1 {
            return Err("the session's other Places share its Catalog".into());
        }
        if let Some(done) = self.submit(false, |held| *held = Held::default())? {
            done.recv()?;
        }
        Ok(())
    }
}

impl Drop for Catalog {
    fn drop(&mut self) {
        let owner = self
            .owner
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take();
        if let Some(Owner { jobs, thread }) = owner {
            drop(jobs);
            let _ = thread.join();
        }
    }
}

impl Stageable {
    /// A driver release's Stage facts: the module digest, the launch thunk's
    /// revision (a pairless entry's primary export, or the inventory digest
    /// of an exports-only driver), and its launch schema, which changes when
    /// an identity, header, grant plan or the client's schema body changes.
    pub(super) fn driver(
        digest: [u8; 32],
        recipe: &DriverReleaseRecipe,
        target: String,
        host: Option<crate::launcher::Image>,
    ) -> Result<Self, String> {
        let inventory = &recipe.inventory;
        let pair = inventory.launch.as_ref().and_then(|l| l.pair.as_ref());
        let revision = match (&inventory.entry, pair) {
            (_, Some(pair)) => pair.launch.revision,
            (Entry::Hosted { key, .. }, None) => {
                (inventory.export(key))
                    .ok_or("the hosted entry names no export")?
                    .function
                    .revision
            }
            (Entry::ExportsOnly, None) => {
                (driver_inventory::inventory_digest(inventory))
                    .map_err(|error| format!("{error:?}"))?
                    .0
                    .0
            }
            (Entry::Process, None) => return Err("a process driver is not staged".into()),
        };
        let schema =
            driver_inventory::launch_schema(inventory).map_err(|error| format!("{error:?}"))?;
        Ok(Self {
            digest,
            revision: revision.to_vec(),
            target,
            schema,
            host,
        })
    }
}

impl Image {
    pub(super) fn read(
        path: &Path,
        options: &Options,
        number: u64,
        root_limit: u64,
        exec: Vec<String>,
    ) -> Result<Self, Error> {
        let mut file = fs::File::open(path)?;
        let services = hirsel_launch::read_services(&file)?;
        let mut exec = if services.exec { exec } else { Vec::new() };
        if !services.compiler && options.app.is_none() && !options.policy.compiler_args.is_empty() {
            return Err("compiler settings require an existing Compiler grant".into());
        }
        let (describe, identity) = if hirsel_launch::is_place(&file) {
            let response = crate::sdk_command::describe_at(
                path,
                options.n_place,
                Duration::from_secs(10),
                Some(&options.workdir),
                &exec,
            )?;
            let (describe, identity) = Describe::read_with_identity(&response)?;
            (Some(Arc::new(describe)), identity)
        } else {
            if !hirsel_launch::is_executable(&file) {
                return Err("missing native launch metadata".into());
            }
            if services.compiler {
                exec.extend_from_slice(&options.policy.compiler_args);
            }
            file.rewind()?;
            let identity = ContentHash::of_stream(
                "hirsel.dev.program.v1",
                file.metadata()?.len(),
                |mut out| io::copy(&mut file, &mut out).map(|_| ()),
            )?;
            (None, identity.0)
        };
        Ok(Self {
            reference: ImageRef {
                number,
                identity,
                root_limit,
                build: None,
            },
            describe,
            packed: None,
            exec,
        })
    }

    pub(super) fn is_place(&self) -> bool {
        self.describe.is_some() || self.packed.is_some()
    }

    pub(super) fn same_executable(&self, candidate: &Self) -> bool {
        match (&self.packed, &candidate.packed) {
            (Some(active), Some(next)) => return active.digest == next.digest,
            (None, None) => {}
            _ => return false,
        }
        match (&self.describe, &candidate.describe) {
            (Some(active), Some(next)) => active.digest == next.digest,
            (None, None) => self.reference.identity == candidate.reference.identity,
            _ => false,
        }
    }
}

impl Image {
    fn module(
        module: DevModule,
        admission: Box<DevAdmission>,
        number: u64,
        root_limit: u64,
    ) -> Result<Self, String> {
        let (image, recipe, target) = module.bind(*admission)?;
        let packed = Stageable {
            digest: image.digest,
            revision: recipe.factory.revision.0.to_vec(),
            target,
            schema: recipe.schema,
            host: Some(image),
        };
        Ok(Self {
            reference: ImageRef {
                number,
                identity: UNREPORTED,
                root_limit,
                build: None,
            },
            describe: None,
            packed: Some(packed),
            exec: Vec::new(),
        })
    }

    /// Why a vouched driver release's module does not serve: its module
    /// refused at binding, or held once admitted.
    fn driver(module: DevModule, admission: DevDriverAdmission) -> String {
        let why = match super::driver::bind(module, admission) {
            Ok(_) => DRIVER_SERVING_HOLD.to_owned(),
            Err(why) => why,
        };
        format!("the driver release was refused: {why}")
    }

    /// Take the Describe a packed Place reported: its release identity and digest.
    pub(super) fn reported(&mut self, describe: &[u8]) -> Result<(), Error> {
        let (describe, identity) = Describe::read_with_identity(describe)?;
        if self.reference.identity != UNREPORTED && self.reference.identity != identity {
            return Err("the Place reported another release identity".into());
        }
        // A packed image has no identity until its Place reports one, so its Describe
        // must name the module dev staged or opened.
        if self
            .packed
            .as_ref()
            .is_some_and(|packed| describe.digest != packed.digest)
        {
            return Err("the Place reported another release".into());
        }
        self.reference.identity = identity;
        self.describe = Some(Arc::new(describe));
        Ok(())
    }
}

pub(super) fn class_slots(
    options: &Options,
    host: &crate::launcher::Image,
) -> Result<Vec<(u32, crate::operator::ClassLine)>, Error> {
    options
        .classes
        .iter()
        .map(|line| match host.places_slot(&line.param) {
            Some(slot) => Ok((slot, line.clone())),
            None => Err(format!(
                "Places `{}`: the Hub's image has no such Places parameter",
                line.param
            )),
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(Into::into)
}

impl<'a> Supervisor<'a> {
    pub(super) fn reap(&mut self) -> Result<(), Error> {
        let (packed_end, children) = self
            .started(|packed, name| packed.reap(name))
            .transpose()?
            .unwrap_or_default();
        control::announce_children(self.options.json, &children)?;
        use crate::launcher::dev::ServingExit;
        let ended = match self.active.as_mut() {
            Some(super::Serving {
                child: Some(child), ..
            }) => child.exited()?.map(|status| ServingExit {
                status,
                store_error: None,
            }),
            Some(super::Serving { child: None, .. }) => packed_end,
            None => None,
        };
        if let Some(exit) = ended {
            let active = self.active.take().expect("exited Place");
            let (store, version) = active.store();
            drop(active.child);
            self.stop_place()?;
            if self.ended(exit, active.image.reference.number)? && !stopped() {
                match self.try_reopen(active.image, store, version)? {
                    Ok(()) => {
                        let pid = self.serving_pid();
                        self.lifecycle("Restarted", serde_json::json!({"pid":pid}))?;
                    }
                    Err(error) => {
                        self.lifecycle("RestartFailed", serde_json::json!({"reason":error}))?
                    }
                }
            }
        }
        Ok(())
    }

    /// Reports a child's exit and returns whether dev restarts it. A startup
    /// refusal (`NOT_STARTED`) answers the session's inputs, so the same image
    /// would be refused again: dev waits for an input edit, whose cycle starts
    /// the Place once more. Any other exit is a crash.
    fn ended(
        &self,
        exit: crate::launcher::dev::ServingExit,
        generation: u64,
    ) -> Result<bool, Error> {
        let status = exit.status;
        let reason = serde_json::json!({"reason": format!("{status:?}")});
        if status == Status::Code(hirsel_rt_kernel::process::NOT_STARTED.into()) {
            self.lifecycle("NotStarted", reason)?;
            return Ok(false);
        }
        let crash = self
            .control
            .crashed(generation, format!("{status:?}"), exit.store_error);
        self.lifecycle("PlaceCrashed", crash)?;
        Ok(true)
    }

    pub(super) fn admit_module(&self, root: ContentHash) -> Admission {
        let mut frames = self.admission.borrow_mut();
        Admission::check(
            self.options.compiler,
            self.directory.code(),
            root,
            (!self.options.no_reload).then_some(&mut *frames),
            &self.options.driver,
        )
    }

    fn reopen_module(&self, path: PathBuf, number: u64, root_limit: u64) -> Result<Image, Error> {
        let module = DevModule::open(path)?;
        match self.admit_module(module.root()).serving() {
            Serving::Packed(admission) => Ok(Image::module(module, admission, number, root_limit)?),
            Serving::Driver(admission) => Err(Image::driver(module, *admission).into()),
            Serving::OwnProcess(why) | Serving::Refused(why) => Err(why.into()),
        }
    }

    pub(super) fn load(&self, number: u64, root_limit: u64) -> Result<Image, Error> {
        let path = self.directory.image(number);
        let file = fs::File::open(&path)?;
        if hirsel_launch::is_place(&file) || hirsel_launch::is_executable(&file) {
            let exec = sources(&self.options.server)
                .map(|inputs| self.options.exec_args(&inputs))
                .unwrap_or_else(|_| self.options.exec.clone());
            return Image::read(&path, self.options, number, root_limit, exec);
        }
        self.reopen_module(path, number, root_limit)
    }

    pub(super) fn host_image(&self, image: &mut Image) -> Result<crate::launcher::Image, Error> {
        let stageable = image.packed.as_mut().expect("packed image");
        if let Some(host) = stageable.host.take() {
            return Ok(host);
        }
        let path = self.directory.image(image.reference.number);
        let mut found =
            self.reopen_module(path, image.reference.number, image.reference.root_limit)?;
        let found = found.packed.take().and_then(|found| found.host);
        found.ok_or_else(|| "the Place module was not admitted".into())
    }

    /// The invoker's `-- ARGS` as the Catalog's text service arguments, in order.
    pub(super) fn service_arguments(&self) -> Vec<crate::launcher::session::ServiceArg> {
        self.options
            .arguments
            .iter()
            .cloned()
            .map(crate::launcher::session::ServiceArg::Text)
            .collect()
    }

    /// `job`'s answer for this member from the session's Catalog, once some member started
    /// it.
    pub(super) fn started<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Packed, &str) -> R + Send + 'static,
    ) -> Option<R> {
        let name = self.options.name.clone();
        self.catalog.started(move |packed| job(packed, &name))
    }

    /// `job`'s answer from the session's Catalog, started and with this member registered
    /// under its name first.
    pub(super) fn packed<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Packed) -> io::Result<R> + Send + 'static,
    ) -> io::Result<R> {
        self.submit_packed(job)?
            .recv()
            .map_err(|_| catalog_stopped())?
    }

    fn submit_packed<R: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Packed) -> io::Result<R> + Send + 'static,
    ) -> io::Result<mpsc::Receiver<io::Result<R>>> {
        self.directory
            .verify_path()
            .map_err(|error| io::Error::other(error.to_string()))?;
        let start = (
            self.options.compiler,
            self.catalog.state(self.directory),
            self.catalog.places,
            self.options.platform_host.clone(),
            (self.options.timing, self.options.policy.clone()),
            self.telemetry.clone(),
        );
        let name = self.options.name.clone();
        let listener = self.listener.try_clone()?;
        let assets = self.options.assets.clone();
        let (workdir, app_dir) = (
            self.options.workdir.clone(),
            self.directory.store.join("app"),
        );
        let history = self.history.clone();
        let first = self.catalog.first_failure.clone();
        let answer = self.catalog.submit(true, move |held| {
            if held.packed.is_none() {
                let (compiler, state, places, program, (timing, policy), telemetry) = start;
                let started = Packed::start(
                    compiler,
                    &state,
                    places,
                    program.as_deref(),
                    timing,
                    policy,
                    telemetry,
                );
                let mut packed = started.map_err(|error| io::Error::other(error.to_string()))?;
                packed.retain_first_failure(first);
                held.packed = Some(packed);
            }
            let packed = held.packed.as_mut().expect("started above");
            if !held.registered.contains(&name) {
                if let Some(history) = history {
                    packed.set_history(&name, history);
                }
                packed.register(&name, &listener, (&workdir, &app_dir), assets, stopped)?;
                held.registered.insert(name);
            }
            job(packed)
        })?;
        answer.ok_or_else(catalog_stopped)
    }

    pub(super) fn check_pins(&self) -> io::Result<Option<mpsc::Receiver<io::Result<()>>>> {
        if self.active.is_some()
            || !self
                .options
                .classes
                .iter()
                .any(|line| matches!(line.code, crate::operator::Code::Pinned(_)))
        {
            return Ok(None);
        }
        let name = self.options.name.clone();
        let checked = self.options.classes.clone();
        let recipes = self.options.recipes.clone();
        self.submit_packed(move |packed| {
            packed.validate_classes(&name, None, &checked, &recipes, stopped)
        })
        .map(Some)
    }

    /// Hand this member's checked class lines to the Catalog, each with its Places slot in
    /// `host`, before `host` opens, stages or installs.
    pub(super) fn classes(&self, host: &crate::launcher::Image) -> Result<(), Error> {
        if self.options.classes.is_empty() {
            return Ok(());
        }
        let checked = class_slots(self.options, host)?;
        let (name, assembly) = (self.options.name.clone(), host.assembly);
        let recipes = self.options.recipes.clone();
        self.packed(move |packed| packed.classes(&name, assembly, &checked, &recipes, stopped))?;
        Ok(())
    }

    fn launch_image(&self, image: &mut Image) -> Result<crate::launcher::Image, Error> {
        if image.packed.is_some() {
            self.host_image(image)
        } else {
            let path = self.directory.image(image.reference.number);
            Ok(crate::launcher::Image::dev_executable(
                &path,
                self.options.n_place,
                image.exec.clone(),
            )?)
        }
    }

    pub(super) fn open_catalogued(
        &mut self,
        image: &mut Image,
        store: Option<StoreId>,
        version: Option<u64>,
    ) -> Result<Open, Error> {
        self.packed(|_| Ok(()))?;
        let host = self.launch_image(image)?;
        self.classes(&host)?;
        let expected = image.reference.identity;
        let n_place = self.options.n_place;
        let check = |version: Option<u64>, store: Option<StoreId>| {
            move |ready: &PlaceReady| -> Result<(), Error> {
                let (_, identity) = Describe::read_with_identity(&ready.describe)?;
                if expected != UNREPORTED && identity != expected {
                    return Err("the Place opened another release".into());
                }
                ready.check_registration(version, store, n_place, identity)
            }
        };
        let arguments = self.service_arguments();
        let open = |host, (store, version): (Option<StoreId>, u64), check| {
            let (name, arguments) = (self.options.name.clone(), arguments.clone());
            self.packed(move |packed| {
                packed.open(&name, host, &arguments, (store, version), check, stopped)
            })
        };
        let mut opened = open(host, (store, version.unwrap_or(0)), check(version, store))?;
        if matches!(opened, Packing::Refused(HostReply::Deposed(..))) && !stopped() {
            // A lost predecessor install may have advanced the Catalog's own claim.
            let host = self.launch_image(image)?;
            opened = open(host, (store, version.unwrap_or(0)), check(version, store))?;
        }
        if version.is_none()
            && let Packing::Refused(HostReply::Current(current, read)) = &opened
            && let Ok(found) = CurrentStore::read(read)
            && store.is_none_or(|store| store == found.id)
            && (expected == UNREPORTED || found.binding == expected)
        {
            let (current, id) = (*current, found.id);
            let host = self.launch_image(image)?;
            let reopened = open(host, (Some(id), current), check(Some(current), Some(id)))?;
            // Keep the first refusal if the probe cannot prove the binding it opened.
            if !matches!(reopened, Packing::Refused(_)) {
                opened = reopened;
            }
        }
        Ok(match opened {
            Packing::Ready(ready) => {
                image.reported(&ready.describe)?;
                Open::Ready(None, Some(ready))
            }
            Packing::Refused(reply) => Open::Refused(reply),
            Packing::Unproved(why) => Open::Unproved(why),
        })
    }

    pub(super) fn stage(
        &mut self,
        mut candidate: Image,
        mut generation: directory::Generation<'a>,
    ) -> Result<(), Error> {
        let active = self.active.as_ref().expect("a packed Place serves");
        let Some(proof) = active.proof.clone() else {
            return Err("the packed Place has no open report".into());
        };
        let old = active.image.reference;
        let store = (proof.store_hi, proof.store_lo);
        let active_schema = active.image.packed.as_ref().expect("packed head").schema;
        let stageable = candidate.packed.as_ref().expect("packed candidate");
        // A resident Runner keeps the schema function and handles of its open Store.
        if stageable.schema != active_schema {
            return self.migrate(
                candidate,
                generation,
                (store, proof.version, old.identity),
                Some(old),
            );
        }
        let facts = (stageable.revision.clone(), stageable.target.clone());
        let digest = stageable.digest;
        let pending = Pending {
            old: Some(old),
            predecessor: old.identity,
            new: candidate.reference,
            store,
            installed: None,
        };
        let host = self.host_image(&mut candidate)?;
        self.classes(&host)?;
        self.locator.pending = Some(pending);
        self.directory.save(&self.locator)?;
        generation.preserve();
        self.current.lock().unwrap().switching(true);
        let control = self.control.clone();
        let name = self.options.name.clone();
        let staged = self.packed(move |packed| {
            packed.stage(
                &name,
                host,
                facts,
                (store, proof.version, old.identity),
                |reason| control.failed(super::control::Cause::InstallRefused { reason }),
                stopped,
            )
        });
        #[cfg_attr(not(hirsel_fault_laws), expect(unused_mut))]
        let mut staged = staged.unwrap_or_else(|error| PackedStage::Unproved(error.to_string()));
        #[cfg(hirsel_fault_laws)]
        hirsel_cli_launcher::fault::stage_reply(&mut staged, (proof.version, &proof.describe))?;
        match staged {
            PackedStage::Staged(version, describe) => {
                if version <= proof.version {
                    return self.recover_stage(pending, "the stage reported another activation");
                }
                if let Err(error) = candidate.reported(&describe) {
                    return self.recover_stage(pending, error);
                }
                let pending = Pending {
                    new: candidate.reference,
                    installed: Some(version),
                    ..pending
                };
                self.locator.pending = Some(pending);
                self.directory.save(&self.locator)?;
                if stopped() {
                    return Ok(());
                }
                let name = self.options.name.clone();
                let published = self.packed(move |packed| packed.publish(&name, digest, stopped));
                if let Err(error) = published {
                    return self.recover_stage(pending, error);
                }
                hirsel_meter::trace::mark("resident published");
                let proof = PlaceReady {
                    version,
                    release: digest.to_vec(),
                    describe,
                    ..proof
                };
                self.serve(candidate, None, Some(proof), None)
            }
            PackedStage::Denied(why) => {
                self.reject_candidate(candidate.reference.number, "stage refused", why)
            }
            PackedStage::Stale => self.reject_candidate(
                candidate.reference.number,
                "stale edit",
                "the serving generation or Store predecessor changed",
            ),
            PackedStage::Busy => self.reject_candidate(
                candidate.reference.number,
                "stage busy",
                "the previous work has not settled within the pause",
            ),
            PackedStage::NeedsRestart(why) => {
                eprintln!("hirsel dev: restarting because {why}. Active sessions may disconnect.");
                self.current.lock().unwrap().switching(false);
                self.migrate(
                    candidate,
                    generation,
                    (store, proof.version, old.identity),
                    Some(old),
                )
            }
            PackedStage::Unproved(why) => self.recover_stage(pending, why),
        }
    }

    pub(super) fn reject_candidate(
        &mut self,
        number: u64,
        reason: &'static str,
        detail: impl std::fmt::Display,
    ) -> Result<(), Error> {
        self.current.lock().unwrap().switching(false);
        self.locator.pending = None;
        self.directory.save(&self.locator)?;
        self.directory.discard(number)?;
        self.broken(reason, detail);
        Ok(())
    }

    fn recover_stage(
        &mut self,
        pending: Pending,
        detail: impl std::fmt::Display,
    ) -> Result<(), Error> {
        self.stop_place()?;
        self.broken("stage outcome uncertain", detail);
        if !stopped() {
            self.recover(pending, None)?;
        }
        Ok(())
    }

    pub(super) fn candidate(
        &mut self,
        number: u64,
        path: &Path,
        program_args: &[String],
        root_limit: u64,
        (mut build, admission): (Option<ContentHash>, Option<Admission>),
        exec: Vec<String>,
    ) -> Result<Image, Error> {
        let file = fs::File::open(path)?;
        let executable = hirsel_launch::is_executable(&file) || hirsel_launch::is_place(&file);
        drop(file);
        if !executable {
            let admission = admission.ok_or("the compiler did not announce the module release")?;
            let module = DevModule::open(path.to_owned())?;
            match admission.serving() {
                Serving::Packed(admission) => {
                    let mut image = Image::module(module, admission, number, root_limit)?;
                    image.reference.build = build;
                    return Ok(image);
                }
                Serving::Driver(admission) => return Err(Image::driver(module, *admission).into()),
                Serving::Refused(why) => return Err(why.into()),
                Serving::OwnProcess(why) => {
                    eprintln!("hirsel dev: the Place serves in its own process: {why}");
                    build = self.compile_executable(program_args)?;
                }
            }
        }
        let mut image = Image::read(path, self.options, number, root_limit, exec)?;
        image.reference.build = build;
        Ok(image)
    }

    pub(super) fn compile_executable(
        &mut self,
        args: &[String],
    ) -> Result<Option<ContentHash>, Error> {
        use compiler::{RequestKind, ResultKind};
        match self.compile(args, RequestKind::Build(None))?.0 {
            ResultKind::Built(key) => Ok(key),
            ResultKind::Failed(Some(diagnostic)) => {
                self.compiler_refused(diagnostic);
                Err("the compiler did not build the executable".into())
            }
            _ => Err("the compiler did not build the executable".into()),
        }
    }
}
