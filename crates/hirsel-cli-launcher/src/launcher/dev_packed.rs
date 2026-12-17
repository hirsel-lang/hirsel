use super::*;
use crate::launcher::supervision::DevDirs;
use std::collections::BTreeMap;

/// A serving exit and the Store diagnostic captured for this child, if any.
#[derive(Debug)]
pub struct ServingExit {
    pub status: Status,
    pub store_error: Option<String>,
}

/// How the Catalog's serving open ended.
pub enum Packing {
    Ended(ServingExit),
    Ready(PlaceReady),
    Refused(HostReply),
    Unproved(String),
}

enum NoAnswer {
    Ended(ServingExit),
    Refused(String),
    Timeout,
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ended(exit) => write!(out, "place ended: {:?}", exit.status),
            Self::Refused(why) => out.write_str(why),
            Self::Timeout => out.write_str("the place did not answer"),
        }
    }
}

#[path = "dev_stage.rs"]
mod stage;
pub use stage::PackedStage;

/// A start or end of a child the session's Catalog runs that serves no member: a class
/// child, named by its PlaceKey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassChild {
    /// The child started, keeping its Store in `store`.
    Started {
        child: Child,
        store: Option<PathBuf>,
    },
    Ended {
        child: Child,
        status: Status,
        startup_cause: Option<StartupCause>,
    },
}

/// Dev's packed serving (docs/spec/launch.md "Serving executor"): an in-process launcher
/// whose dev Catalog holds one group per App member, named by its exact member key, each on
/// its own persisted Place. One session's members share it. Each member's pack host serves
/// its Place with one resident Runner, in the member's own working directory, and the
/// ingress holds its Front on the member's listener. An edit stages the candidate in that
/// Runner and publishes it, with no process start, link or describe child.
pub struct Packed {
    launcher: Launcher<DevImages>,
    history: BTreeMap<String, history::History>,
    members: BTreeMap<String, Serving>,
    /// Members whose serving child ended while no wait of theirs observed it, with its
    /// status, until [`Packed::reap`] takes it.
    ended: BTreeMap<String, ServingExit>,
    timing: DevTiming,
    state: PathBuf,
    approval: approval::ClassApproval,
    /// The session's member count and the headroom its Catalog started with.
    started: (u64, approval::Headroom),
    _staged: Option<tempfile::TempDir>,
}

/// One member's serving state.
#[derive(Default)]
struct Serving {
    /// The serving child, once a start of it opened.
    child: Option<Child>,
    desk: Option<PackedDesk>,
    history: Option<Box<history::Route>>,
}

impl Packed {
    /// A launcher in `state` for a session of `members` App members, whose ingress is the
    /// platform host at `program`, or the one embedded in this executable. Each member is
    /// added with [`Packed::register`].
    pub fn start(
        compiler: hirsel_core_ids::CompilerIdentity,
        state: &Path,
        members: u64,
        program: Option<&Path>,
        timing: DevTiming,
        session: DevPolicy,
        telemetry: dev_telemetry::Session,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        history::allowed(timing, false)?;
        let (staged, program) = match program {
            Some(program) => (None, std::path::absolute(program)?),
            None => match embedded_host::stage()? {
                Some((directory, program)) => (Some(directory), program),
                None => {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        "the executable has no embedded platform host",
                    )
                    .into());
                }
            },
        };
        let state = private_dir(state.to_path_buf())?;
        let ingress = state.join("ingress");
        std::fs::create_dir_all(ingress.join("catalog"))?;
        let policy = session.host;
        let mut launcher = Launcher::package_dev(compiler, &state, session)?;
        let front = Ingress::new(
            program.clone(),
            ingress,
            None,
            Vec::new(),
            launcher.sinks(),
            WAKE_WAITERS,
            true,
        );
        launcher.supervisor.supervise_ingress(front);
        let pack_host = crate::operator_cli::installed("pack_host")
            .map_err(|error| io::Error::other(error.to_string()))?;
        launcher.supervisor.retired_code_bytes = policy.retired_code_bytes;
        launcher
            .supervisor
            .supervise_dev_pack_host(pack_host, state.clone());
        launcher.supervisor.dev_trace = Some(telemetry);
        let approval = approval::ClassApproval::load(&state)?;
        let headroom = approval.headroom(members)?;
        launcher.start_package_catalog(
            compiler,
            &state,
            program,
            policy,
            timing,
            (members, headroom),
        )?;
        Ok(Self {
            launcher,
            history: BTreeMap::new(),
            members: BTreeMap::new(),
            ended: BTreeMap::new(),
            timing,
            state,
            approval,
            started: (members, headroom),
            _staged: staged,
        })
    }

    pub fn controller_ready(&self) -> io::Result<()> {
        self.launcher
            .controller
            .as_ref()
            .expect("package dev controller")
            .available()
    }

    pub fn retain_first_failure(&mut self, first: FirstChildFailure) {
        self.launcher
            .dev
            .as_mut()
            .expect("package dev Catalog")
            .first_failure = first;
    }

    pub fn set_history(&mut self, member: &str, history: history::History) {
        if self.timing.desk_timeline_bytes != 0 {
            self.history.entry(member.to_owned()).or_insert(history);
        }
    }

    /// Record the developer's explicit approval of `lines` as `member`'s class scope. Only
    /// a developer's confirmation may call this. Returns whether the session must restart
    /// before the Catalog admits the approved children's headroom.
    pub fn approve_classes(
        &mut self,
        member: &str,
        lines: Vec<crate::operator::ClassLine>,
    ) -> io::Result<bool> {
        let (members, started) = self.started;
        let headroom = self.approval.approve(
            &self.state,
            member,
            lines,
            (members, crate::host::host_memory_capacity_bytes()),
        )?;
        Ok(headroom.max_places > started.max_places)
    }

    /// Hand `member`'s checked class lines for image `assembly`, each with its
    /// admitted Places slot, to the Catalog beside the developer's approval. The Catalog
    /// refuses lines beyond that approval before anything starts.
    pub fn classes(
        &mut self,
        member: &str,
        assembly: [u8; 32],
        checked: &[(u32, crate::operator::ClassLine)],
        recipes: &crate::operator_cli::config::DevRecipes,
        stopped: impl Fn() -> bool,
    ) -> io::Result<()> {
        let timing = self.bind_recipes(checked.iter().map(|(_, line)| line), recipes, None)?;
        let approval = &self.approval;
        let request = |id| approval.request(id, member, &assembly, checked);
        self.launcher
            .ask_package_catalog(member, request, timing, &stopped)?;
        Ok(())
    }

    pub fn prepare_classes(
        &mut self,
        member: &str,
        param: Option<&str>,
        checked: &[crate::operator::ClassLine],
        recipes: &crate::operator_cli::config::DevRecipes,
        stopped: impl Fn() -> bool,
    ) -> io::Result<()> {
        self.launcher
            .dev
            .as_mut()
            .expect("package dev Catalog")
            .preparing = true;
        let listener = TcpListener::bind("127.0.0.1:0")?;
        self.launcher
            .register_package_member(member, &listener, self.timing, &stopped)?;
        self.validate_classes(member, param, checked, recipes, stopped)
    }

    pub fn validate_classes(
        &mut self,
        member: &str,
        param: Option<&str>,
        checked: &[crate::operator::ClassLine],
        recipes: &crate::operator_cli::config::DevRecipes,
        stopped: impl Fn() -> bool,
    ) -> io::Result<()> {
        let timing = self.bind_recipes(checked.iter(), recipes, param)?;
        let approved = self.approval.lines(member);
        self.launcher.ask_package_catalog(
            member,
            |id| {
                Event::DevPrepare(
                    id,
                    member.to_owned(),
                    param.map(str::to_owned),
                    checked.to_vec(),
                    approved.to_vec(),
                )
            },
            timing,
            &stopped,
        )?;
        Ok(())
    }

    fn bind_recipes<'a>(
        &self,
        checked: impl Iterator<Item = &'a crate::operator::ClassLine>,
        recipes: &crate::operator_cli::config::DevRecipes,
        prepare: Option<&str>,
    ) -> io::Result<DevTiming> {
        let admission = self
            .launcher
            .admitting
            .as_ref()
            .expect("package dev admission")
            .admission();
        *admission.dev_approval.lock().unwrap() = Some(self.approval.digest());
        let held = admission.dev_recipes.get_or_init(|| recipes.clone());
        let mut timing = self.timing;
        let per_pin = Duration::from_millis(hirsel_config_schema::host_v1::DEFAULT_ADMISSION_MS);
        for line in checked {
            let crate::operator::Code::Pinned(root) = line.code else {
                continue;
            };
            if !held.contains(hirsel_core_ids::ContentHash(root)) {
                return Err(io::Error::other(format!(
                    "Places `{}`: missing dev recipe",
                    line.param
                )));
            }
            if prepare.is_none_or(|param| param == line.param) {
                timing.ready = timing
                    .ready
                    .checked_add(per_pin)
                    .ok_or_else(|| io::Error::other("dev class admission deadline overflow"))?;
            }
        }
        Ok(timing)
    }

    /// Register `member`, whose group serves on `listener` and whose Place runs in `workdir`
    /// with `app_dir` (its `<store>/app`) as its Store directory. Returns the Place the
    /// Catalog persisted for it, which a later session reads back whatever order its
    /// members register in.
    pub fn register(
        &mut self,
        member: &str,
        listener: &TcpListener,
        (workdir, app_dir): (&Path, &Path),
        assets: Option<Arc<DevAssets>>,
        stopped: impl Fn() -> bool,
    ) -> io::Result<u64> {
        self.launcher.supervisor.add_dev_member(
            member,
            DevDirs {
                workdir: workdir.to_owned(),
                store: app_dir.to_owned(),
                assets,
            },
        );
        let place =
            self.launcher
                .register_package_member(member, listener, self.timing, &stopped)?;
        self.members.entry(member.to_owned()).or_default();
        Ok(place)
    }

    /// `member`'s persisted Place, once it registered.
    pub fn place(&self, member: &str) -> Option<u64> {
        self.launcher.dev.as_ref()?.place(member)
    }

    pub fn desk_endpoint(&self, member: &str) -> Option<DeskEndpoint> {
        self.members
            .get(member)?
            .desk
            .as_ref()
            .map(PackedDesk::endpoint)
    }

    fn serving(&mut self, member: &str) -> io::Result<&mut Serving> {
        self.members.get_mut(member).ok_or_else(|| {
            io::Error::other(format!("{member} is not a registered package dev member"))
        })
    }

    /// The member `child` serves, if any.
    fn member_of(&self, child: &Child) -> Option<String> {
        self.members
            .iter()
            .find(|(_, s)| s.child.as_ref() == Some(child))
            .map(|(member, _)| member.clone())
    }

    /// The launcher owns the packed control stream. Route desk replies even
    /// when a stage or publication is waiting for its own answer, and keep each member's
    /// serving end, whichever member's wait turned the launcher.
    fn events(&mut self) -> Vec<Event> {
        let events = self
            .launcher
            .dev
            .as_mut()
            .expect("package dev Catalog")
            .take_events();
        let mut kept = Vec::new();
        for event in events {
            match event {
                Event::Placed(child, HostReply::History(ask, body)) => {
                    if let Some(serving) = self.members.get_mut(&child.group.name)
                        && serving.child.as_ref() == Some(&child)
                        && let Some(route) = &mut serving.history
                    {
                        route.answer(ask, &body);
                    }
                }
                Event::Placed(child, reply @ (HostReply::Staged(..) | HostReply::Published)) => {
                    if let Some(serving) = self.members.get_mut(&child.group.name)
                        && serving.child.as_ref() == Some(&child)
                        && let Some(route) = &mut serving.history
                    {
                        route.replacement(&reply);
                    }
                    kept.push(Event::Placed(child, reply));
                }
                Event::Placed(child, HostReply::Desk(ask, pin, reply, _)) => {
                    if let Some(desk) = self
                        .members
                        .values_mut()
                        .find(|s| s.child.as_ref() == Some(&child))
                        .and_then(|s| s.desk.as_mut())
                    {
                        desk.answer(ask, pin, reply);
                    }
                }
                Event::Placed(child, HostReply::EventMeta(ask, body)) => {
                    if let Some(desk) = self
                        .members
                        .values_mut()
                        .find(|s| s.child.as_ref() == Some(&child))
                        .and_then(|s| s.desk.as_mut())
                    {
                        desk.answer(ask, 0, body);
                    }
                }
                Event::Launched(..) => {}
                Event::Ended(child, end) => {
                    if let Some(member) = self.member_of(&child) {
                        if let Some(mut old) =
                            self.members.insert(member.clone(), Serving::default())
                            && let Some(route) = &mut old.history
                        {
                            route.teardown();
                        }
                        let store_error = self
                            .launcher
                            .supervisor
                            .dev_errors
                            .remove(&member)
                            .filter(|(source, _)| source == &child)
                            .map(|(_, text)| text);
                        self.ended.insert(
                            member,
                            ServingExit {
                                status: end.status,
                                store_error,
                            },
                        );
                    }
                    kept.push(Event::Ended(child, end));
                }
                event => kept.push(event),
            }
        }
        kept
    }

    /// Turn the launcher once without waiting.
    pub fn turn(&mut self) -> io::Result<()> {
        for serving in self.members.values_mut() {
            if let (Some(child), Some(route)) = (&serving.child, &mut serving.history)
                && let Some(command) = route.issue()
            {
                self.launcher.supervisor.send_command(child, &command);
            }
            if let (Some(child), Some(desk)) = (&serving.child, &mut serving.desk) {
                desk.forward(|command| self.launcher.supervisor.send_command(child, command));
            }
        }
        self.launcher.turn(Duration::ZERO)?;
        self.launcher.supervisor.drain_dev_trace();
        self.events();
        Ok(())
    }

    /// Turn once, then take the status `member`'s serving child ended with, once no wait of
    /// its own observed that end, and the class children's starts and ends since the last
    /// reap, in order.
    pub fn reap(&mut self, member: &str) -> io::Result<(Option<ServingExit>, Vec<ClassChild>)> {
        self.turn()?;
        Ok((
            self.ended.remove(member),
            self.launcher
                .dev
                .as_mut()
                .expect("package dev Catalog")
                .take_children(),
        ))
    }

    /// `member`'s serving child's next answer, or why it gave none.
    fn answer(
        &mut self,
        member: &str,
        child: &Child,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<Result<HostReply, NoAnswer>> {
        let deadline = Instant::now() + self.timing.ready;
        while !stopped() && Instant::now() < deadline {
            let mut answer = None;
            for event in self.events() {
                match event {
                    Event::Placed(c, reply)
                        if &c == child
                            && !matches!(
                                reply,
                                HostReply::WriteAck(_)
                                    | HostReply::WakeReport(_)
                                    | HostReply::Owed(_)
                                    | HostReply::Awake(_)
                                    | HostReply::HorizonTimeAsk(_)
                            ) =>
                    {
                        answer.get_or_insert(Ok(reply));
                    }
                    Event::Refused(c, why) if &c == child => {
                        let serving = self.serving(member)?;
                        if serving.history.is_none() {
                            serving.child = None;
                        }
                        answer.get_or_insert_with(|| {
                            Err(NoAnswer::Refused(format!("start refused: {why:?}")))
                        });
                    }
                    Event::Ended(c, _) if &c == child => {
                        if let Some(exit) = self.ended.remove(member) {
                            answer.get_or_insert(Err(NoAnswer::Ended(exit)));
                        }
                    }
                    _ => {}
                }
            }
            if let Some(answer) = answer {
                return Ok(answer);
            }
            let wait = self
                .timing
                .poll
                .min(deadline.saturating_duration_since(Instant::now()));
            self.launcher.wait_turn(Some(wait))?;
        }
        Ok(Err(NoAnswer::Timeout))
    }

    /// Start `image` serving `member` over the Store at `activation` (0 for a new one), and
    /// select it once `validate` accepts its open report.
    pub fn open(
        &mut self,
        member: &str,
        image: Image,
        arguments: &[session::ServiceArg],
        (store, activation): (Option<StoreId>, u64),
        validate: impl FnOnce(&PlaceReady) -> Result<(), Box<dyn std::error::Error>>,
        stopped: impl Fn() -> bool,
    ) -> io::Result<Packing> {
        history::allowed(self.timing, image.recording)?;
        self.stop(member)?;
        let digest = image.digest;
        let packed = image.place().is_some();
        self.launcher.objects.images.insert(member, image);
        let mode = session::Mode::Serving(
            0,
            session::Serve {
                activation,
                idle: 0,
                candidate: None,
                store_id: store,
                witness: None,
                move_envelope: Vec::new(),
                // Each member's Place is its own pool, as the Catalog places it.
                room: session::ServingRoom::Required(if packed {
                    session::ResolvedRoom::Pool(session::PoolId::Static(member.into()))
                } else {
                    session::ResolvedRoom::Process
                }),
                horizon: Vec::new(),
                recipe: None,
                // This is a request. Catalog rejects supplied rights and installs
                // its own CallTables on the approved serving launch. Only those
                // returned rows can authorize a packed Hub supplier.
                hub_bindings: Vec::new(),
                classes: Vec::new(),
            },
        );
        let child = self.launch(member, digest, arguments, mode, &stopped)?;
        let session::Role::Serving(_) = child.role else {
            return Err(io::Error::other("the Catalog approved another launch role"));
        };
        self.serving(member)?.child = Some(child.clone());
        let answer = self.answer(member, &child, &stopped)?;
        let ready = match answer {
            Ok(HostReply::Opened(ready)) => ready,
            Ok(
                reply @ (HostReply::Current(..)
                | HostReply::Refused(_)
                | HostReply::StoreMismatch(..)
                | HostReply::Deposed(..)),
            ) => {
                self.stop(member)?;
                return Ok(Packing::Refused(reply));
            }
            Ok(reply) => {
                self.stop(member)?;
                return Ok(Packing::Unproved(format!(
                    "unexpected open reply: {reply:?}"
                )));
            }
            Err(why) => {
                self.stop(member).map_err(|error| {
                    io::Error::new(error.kind(), format!("{why}. Stopping the Place: {error}"))
                })?;
                return match why {
                    NoAnswer::Ended(exit) => Ok(Packing::Ended(exit)),
                    NoAnswer::Timeout => {
                        Err(io::Error::new(io::ErrorKind::TimedOut, why.to_string()))
                    }
                    NoAnswer::Refused(text) => Ok(Packing::Unproved(text)),
                };
            }
        };
        if let Err(why) = validate(&ready) {
            self.stop(member)?;
            return Ok(Packing::Unproved(why.to_string()));
        }
        if let Err(error) = self.accept_store(member, &child, &ready, &stopped) {
            self.stop(member)?;
            return Err(error);
        }
        self.launcher.objects.images.retain(member, digest);
        Ok(Packing::Ready(ready))
    }

    /// Run `member`'s predecessor install on a dedicated child with a Catalog journal grant.
    pub fn install(
        &mut self,
        member: &str,
        image: Image,
        arguments: &[session::ServiceArg],
        (store, activation, predecessor): (StoreId, u64, [u8; 32]),
        stopped: impl Fn() -> bool,
    ) -> io::Result<Option<HostReply>> {
        self.stop(member)?;
        let digest = image.digest;
        self.launcher.objects.images.insert(member, image);
        let mode = session::Mode::Install(
            0,
            session::InstallKind::Class {
                activation,
                store,
                binding: predecessor.to_vec(),
                candidate: Vec::new(),
                horizon: Vec::new(),
                recipe: None,
            },
            Vec::new(),
        );
        let child = self.launch(member, digest, arguments, mode, &stopped)?;
        self.serving(member)?.child = Some(child.clone());
        let result = self.answer(member, &child, &stopped)?;
        self.stop(member)?;
        match result {
            Ok(reply) => Ok(Some(reply)),
            Err(_) if stopped() => Ok(None),
            Err(why) => Err(io::Error::other(why.to_string())),
        }
    }

    fn launch(
        &mut self,
        member: &str,
        digest: [u8; 32],
        arguments: &[session::ServiceArg],
        mode: session::Mode,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<Child> {
        let key = member.to_owned();
        let child = self
            .launcher
            .ask_package_catalog(
                member,
                |id| {
                    let args = arguments.to_vec();
                    Event::DevLaunch(id, key.clone(), digest.to_vec(), args, mode.clone())
                },
                self.timing,
                stopped,
            )?
            .child
            .ok_or_else(|| io::Error::other("the dev Catalog approved no launch"))?;
        if child.group.name != member {
            return Err(io::Error::other(format!(
                "the dev Catalog launched {member} into group {}",
                child.group.name
            )));
        }
        Ok(child)
    }

    fn accept_store(
        &mut self,
        member: &str,
        child: &Child,
        ready: &PlaceReady,
        stopped: &impl Fn() -> bool,
    ) -> io::Result<()> {
        self.launcher.ask_package_catalog(
            member,
            |id| Event::DevAccept(id, child.clone(), ready.clone()),
            self.timing,
            stopped,
        )?;
        if let Some(history) = self.history.get(member)
            && let Some(mut route) = history.catalogued(member, ready, self.timing)
        {
            if let Some(command) = route.issue() {
                self.launcher.supervisor.send_command(child, &command);
            }
            self.serving(member)?.history = Some(route);
        }
        self.serving(member)?.desk = Some(PackedDesk::new());
        Ok(())
    }

    /// Stage `image` over `member`'s serving Place's `activation`, whose Store holds
    /// `predecessor`. The caller records the verdict before it orders publication.
    pub fn stage(
        &mut self,
        member: &str,
        image: Image,
        (revision, target): (Vec<u8>, String),
        (store, activation, predecessor): (StoreId, u64, [u8; 32]),
        report_install: impl FnOnce(session::InstallRefusal),
        stopped: impl Fn() -> bool,
    ) -> io::Result<PackedStage> {
        history::allowed(self.timing, image.recording)?;
        let child = self
            .serving(member)?
            .child
            .clone()
            .ok_or_else(|| io::Error::other("no packed place serves"))?;
        let digest = image.digest;
        self.launcher.objects.images.insert(member, image);
        let command = HostCommand::Stage {
            generation: [0; 32],
            revision,
            digest: digest.to_vec(),
            target,
            store,
            activation,
            predecessor: predecessor.to_vec(),
            max_pause_ms: self.timing.ready.as_millis() as u64,
        };
        self.launcher.ask_package_catalog(
            member,
            |id| Event::DevEdit(id, child.clone(), command.clone()),
            self.timing,
            &stopped,
        )?;
        let answer = self.answer(member, &child, &stopped)?;
        let result = if self.serving(member)?.child.as_ref() == Some(&child) {
            PackedStage::from_answer(answer.map_err(|why| why.to_string()), report_install)
        } else {
            PackedStage::Unproved("the Place ended during stage".into())
        };
        if !matches!(result, PackedStage::Staged(..) | PackedStage::Unproved(_)) {
            self.launcher.objects.images.remove(member, digest);
        }
        Ok(result)
    }

    /// Stop `member`'s serving child, if one serves, and wait for its end.
    pub fn stop(&mut self, member: &str) -> io::Result<()> {
        let serving = self.serving(member)?;
        serving.desk = None;
        let Some(child) = serving.child.clone() else {
            return Ok(());
        };
        if let Some(route) = &mut serving.history {
            route.drain();
            let deadline = Instant::now() + self.timing.stop_grace;
            while self
                .serving(member)?
                .history
                .as_ref()
                .is_some_and(|r| !r.released())
                && Instant::now() < deadline
            {
                self.turn()?;
                if self.ended.remove(member).is_some() {
                    return Ok(());
                }
                self.launcher.wait_turn(Some(
                    self.timing
                        .poll
                        .min(deadline.saturating_duration_since(Instant::now())),
                ))?;
                self.events();
                if self.ended.remove(member).is_some() {
                    return Ok(());
                }
            }
        }
        self.launcher.handle(Request::Stop(child.clone()));
        let deadline = Instant::now() + self.timing.stop_grace;
        while self.serving(member)?.child.is_some() && Instant::now() < deadline {
            self.turn()?;
            if self.ended.remove(member).is_some() {
                return Ok(());
            }
            self.launcher.wait_turn(Some(self.timing.poll))?;
        }
        if let Some(child) = self.serving(member)?.child.clone() {
            self.launcher.handle(Request::Kill(child.clone()));
            let deadline = Instant::now() + self.timing.stop_grace;
            while Instant::now() < deadline {
                self.launcher.wait_turn(Some(self.timing.poll))?;
                if self
                    .events()
                    .iter()
                    .any(|e| matches!(e, Event::Ended(c, _) if c == &child))
                {
                    self.ended.remove(member);
                    break;
                }
            }
        }
        if self.serving(member)?.child.is_some() {
            return Err(io::Error::other("the serving Place did not end"));
        }
        Ok(())
    }

    pub fn publish(
        &mut self,
        member: &str,
        digest: [u8; 32],
        stopped: impl Fn() -> bool,
    ) -> io::Result<()> {
        let child = self
            .serving(member)?
            .child
            .clone()
            .ok_or_else(|| io::Error::other("no packed place serves"))?;
        self.launcher.ask_package_catalog(
            member,
            |id| Event::DevEdit(id, child.clone(), HostCommand::Published),
            self.timing,
            &stopped,
        )?;
        let deadline = Instant::now() + self.timing.ready;
        loop {
            for event in self.events() {
                match event {
                    Event::Placed(c, HostReply::Published) if c == child => {
                        self.launcher.objects.images.retain(member, digest);
                        return Ok(());
                    }
                    Event::Placed(c, HostReply::Refused(why)) if c == child => {
                        return Err(io::Error::other(why));
                    }
                    Event::Ended(c, end) if c == child => {
                        self.ended.remove(member);
                        return Err(io::Error::other(format!("place ended: {:?}", end.status)));
                    }
                    _ => {}
                }
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if stopped() || left.is_zero() {
                return Err(io::Error::other(
                    "the Place did not acknowledge publication",
                ));
            }
            self.launcher.wait_turn(Some(self.timing.poll.min(left)))?;
        }
    }

    /// The dedicated child or pack host that serves `member`'s Place.
    pub fn pid(&self, member: &str) -> libc::pid_t {
        self.members
            .get(member)
            .and_then(|s| s.child.as_ref())
            .and_then(|child| self.launcher.supervisor.serving_pid(child))
            .unwrap_or(0)
    }
}

impl Drop for Packed {
    fn drop(&mut self) {
        if !self.history.is_empty() {
            while let Some(member) = self
                .members
                .iter()
                .find(|(_, s)| s.child.is_some() && s.history.is_some())
                .map(|(name, _)| name.clone())
            {
                if self.stop(&member).is_err() {
                    break;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "dev_history_laws.rs"]
mod history_laws;
