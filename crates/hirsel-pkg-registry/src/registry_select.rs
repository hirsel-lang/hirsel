mod minimum_selection;
mod supplied;
use crate::origin::Origin;
use crate::package_content::{Binding, Id, Library, Root};
use crate::package_manifest::{SourceLocation, name::Version};
use crate::package_resolve::{MinimumBound, MinimumBounds, Resolution};
use crate::package_sources::Libraries;
use crate::package_sources::{Entry, PackageSources};
use crate::package_workspace::{Edge, Workspace};
use crate::registry_verify::Release;
use crate::registry_verify::notes::Checkpoint;
use crate::registry_verify::status::{Disposition, Status, StatusReplay};
use hirsel_core_ids::hirsel_version::Core;
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

type Failure = Box<dyn std::error::Error>;

#[derive(Debug)]
pub struct NoEligible {
    name: String,
    blocked: Option<String>,
}

impl NoEligible {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            blocked: None,
        }
    }
}

impl std::fmt::Display for NoEligible {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}: no eligible registry release", self.name)?;
        match &self.blocked {
            Some(blocked) => write!(f, "\n{blocked}"),
            None => Ok(()),
        }
    }
}
impl std::error::Error for NoEligible {}

pub enum Request<'a> {
    Add(&'a dyn Fn(u64, &Version, u64) -> Failure),
    Update(&'a Origin, Root, &'a str),
}

pub struct Query {
    pub name: String,
    pub major: Option<u32>,
    pub exact: Option<Version>,
}

impl Query {
    pub fn parse(text: &str) -> Result<Option<Self>, Failure> {
        let (name, suffix) = text
            .split_once('@')
            .map_or((text, None), |(n, v)| (n, Some(v)));
        if !crate::package_manifest::name::scoped(name) {
            return Ok(None);
        }
        let (major, exact) = match suffix {
            None => (None, None),
            Some(v) if !v.contains('.') => {
                let major = v.parse::<u32>()?;
                if major.to_string() != v {
                    return Err("invalid registry major".into());
                }
                (Some(major), None)
            }
            Some(v) => {
                let version = Version::parse(v).ok_or("expected an exact registry version")?;
                (Some(version.major), Some(version))
            }
        };
        Ok(Some(Self {
            name: name.to_owned(),
            major,
            exact,
        }))
    }
}

type Pins = BTreeMap<(Origin, String), BTreeSet<(Version, Root)>>;

struct LogState {
    release: Checkpoint,
    statuses: std::sync::Arc<StatusReplay>,
}
struct Candidate {
    leaf: Release,
    covering: u64,
}

#[derive(Default)]
pub struct Constraints(BTreeMap<Id, Vec<(Id, Binding)>>);

impl Constraints {
    pub fn from_graph(
        workspace: &Workspace,
        libs: &Libraries,
        mutable: impl Fn(&Id, &str) -> bool,
    ) -> Self {
        let mut edges = BTreeMap::<Id, Vec<(Id, Binding)>>::new();
        for (member_id, member) in &workspace.members {
            for (alias, id) in workspace.linked_aliases(member, true) {
                if !mutable(member_id, alias)
                    && let Edge::Published(root, _) = &member.edges[id]
                {
                    edges
                        .entry(id.clone())
                        .or_default()
                        .push((member_id.clone(), Binding::Exact(*root)));
                }
            }
        }
        for lib in libs.values() {
            for (id, binding) in lib.content.bindings.values() {
                if binding.root().is_some() {
                    edges
                        .entry(id.clone())
                        .or_default()
                        .push((lib.content.id.clone(), *binding));
                }
            }
        }
        Self(edges)
    }

    pub fn accepts(&self, id: &Id, root: Root, version: &Version) -> bool {
        self.0.get(id).is_none_or(|edges| {
            edges
                .iter()
                .all(|(_, binding)| binding.accepts(root, version))
        })
    }

    pub fn blocking_exact(&self, id: &Id, root: Root) -> Option<String> {
        let (binder, pin) = self
            .0
            .get(id)?
            .iter()
            .filter_map(|(binder, binding)| match binding {
                Binding::Exact(pin) if *pin != root => Some((binder, *pin)),
                _ => None,
            })
            .min()?;
        Some(crate::package_resolve::exact_pin(
            &[binder.clone(), id.clone()],
            pin,
        ))
    }
}

#[derive(Clone, Serialize)]
pub struct HeldRelease {
    id: String,
    selected: String,
    held: String,
    requires: String,
    declared_by: Option<String>,
    #[serde(skip)]
    bound: MinimumBound,
    #[serde(skip)]
    required: Core,
}

fn bound_owner(bound: &MinimumBound) -> String {
    bound
        .member
        .as_ref()
        .map_or_else(|| "the running toolchain".into(), ToString::to_string)
}

fn minimum_edit(bound: &MinimumBound, required: Core) -> String {
    let upgrade = hirsel_pkg::installed::running_version().is_ok_and(|v| !v.satisfies(required));
    let remedy = hirsel_core_ids::hirsel_version::minimum_remedy();
    match &bound.manifest {
        Some(path) => {
            let mut text = format!("set min_hirsel: \"{required}\" in {}", path.display());
            if upgrade {
                text.push_str(&format!("\n  then {remedy}"));
            }
            text
        }
        None => format!("use a compiler with Hirsel {required} or later; {remedy}"),
    }
}

impl HeldRelease {
    /// Include the contextual minimum and remedy only in terminal reports.
    pub fn report_fields(&self) -> impl Serialize + '_ {
        (
            &self.id,
            &self.selected,
            &self.held,
            &self.requires,
            bound_owner(&self.bound),
            self.bound.minimum.to_string(),
            minimum_edit(&self.bound, self.required),
        )
    }
}

pub struct Registry {
    held: BTreeMap<(Id, Root), HeldRelease>,
    store: PackageSources,
    now: u64,
    logs: BTreeMap<Origin, LogState>,
    names: BTreeMap<String, BTreeMap<Version, Candidate>>,
    denied: BTreeSet<Root>,
    proved: Pins,
    objects: BTreeMap<Origin, BTreeMap<String, Vec<u8>>>,
}

#[derive(Default, Clone)]
pub struct YoungTrials(BTreeMap<Root, YoungRelease>);

#[derive(Clone)]
pub struct RetiredRelease {
    pub alias: String,
    pub previous: Version,
    pub reason: String,
    pub message: String,
    pub wait_seconds: u64,
    pub only_replacement: Option<(Version, u64)>,
}

#[derive(Clone)]
struct YoungRelease {
    reason: RetiredRelease,
    encoded: bytes::Bytes,
}

impl YoungRelease {
    fn library(&self) -> Result<Library, Failure> {
        Ok(Library {
            content: crate::package_content::Content::decode_as(&self.encoded, false)?,
            encoded: self.encoded.clone(),
        })
    }
}

impl YoungTrials {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn reason(self) -> Option<RetiredRelease> {
        self.0.into_values().next().map(|release| release.reason)
    }

    pub fn library(&self, root: Root) -> Result<Option<Library>, Failure> {
        self.0.get(&root).map(YoungRelease::library).transpose()
    }

    pub fn inputs(&self) -> Result<Libraries, Failure> {
        self.0
            .iter()
            .map(|(root, release)| Ok((*root, release.library()?)))
            .collect()
    }
}

pub enum Selection {
    Eligible(Selected),
    YoungOnly {
        trial: Selected,
        reason: RetiredRelease,
    },
}

impl Selection {
    pub fn for_trial(
        self,
        store: &PackageSources,
        young: &mut YoungTrials,
    ) -> Result<Selected, Failure> {
        match self {
            Self::Eligible(choice) => {
                store
                    .cache
                    .install_entry(choice.root, &choice.library.encoded)?;
                Ok(choice)
            }
            Self::YoungOnly { trial, reason } => {
                young.0.entry(trial.root).or_insert_with(|| YoungRelease {
                    reason,
                    encoded: trial.library.encoded.clone(),
                });
                Ok(trial)
            }
        }
    }
}

pub struct Selected {
    pub root: Root,
    pub library: Library,
    pub origin: Origin,
}

impl Registry {
    pub fn store(&self) -> &PackageSources {
        &self.store
    }

    pub fn new(store: &PackageSources) -> Result<Self, Failure> {
        let now = crate::registry_fetch::now().map_err(boxed)?;
        Ok(Self::at(store, now))
    }

    fn at(store: &PackageSources, now: u64) -> Self {
        Self {
            objects: Default::default(),
            held: BTreeMap::new(),
            store: store.clone(),
            now,
            logs: BTreeMap::new(),
            names: BTreeMap::new(),
            denied: BTreeSet::new(),
            proved: Pins::new(),
        }
    }

    pub fn heads(&self) -> impl Iterator<Item = (&Origin, &Checkpoint, Option<&Checkpoint>)> {
        self.logs
            .iter()
            .map(|(origin, state)| (origin, &state.release, state.statuses.checkpoint()))
    }

    pub fn open(&mut self, name: &str, pin: Option<&Origin>) -> Result<Origin, Failure> {
        self.open_logs(name, pin, true)
    }

    fn open_logs(
        &mut self,
        name: &str,
        pin: Option<&Origin>,
        selecting: bool,
    ) -> Result<Origin, Failure> {
        let client = self.store.registry().package(name, pin)?;
        let origin = client.route().origin().clone();
        if self.store.content().is_some() && (selecting || !self.logs.contains_key(&origin)) {
            return Err(format!(
                "{name}: required registry policy evidence unavailable for {origin}"
            )
            .into());
        }
        if !self.logs.contains_key(&origin) {
            let accepted = std::sync::OnceLock::new();
            let load = || accepted.get_or_init(|| client.release_head(self.now, selecting));
            let checkpoint = || {
                load()
                    .as_ref()
                    .cloned()
                    .map_err(|error| error.to_string().into())
            };
            let cached = self.store.transport.is_offline();
            let hints = || {
                let bytes = client.hint_bytes(name, cached)?;
                client.check_hints(&checkpoint()?, name, cached, bytes)
            };
            let workers = self.store.registry().routes()?.policy.workers;
            let status = || {
                self.store
                    .registry()
                    .status_for(&client, self.now, Some(&checkpoint))
            };
            let (statuses, candidates) = if workers == 1 {
                let _ = load();
                (status(), selecting.then(hints))
            } else {
                std::thread::scope(|scope| {
                    let release = scope.spawn(load);
                    let candidates = (selecting && workers >= 3).then(|| scope.spawn(hints));
                    let statuses = status();
                    let _ = release.join().expect("release checkpoint worker");
                    let candidates = match candidates {
                        Some(job) => Some(job.join().expect("release hint worker")),
                        None => selecting.then(hints),
                    };
                    (statuses, candidates)
                })
            };
            // Return the authoritative read's typed error even if a parallel
            // status or hint read also failed while consulting the checkpoint.
            let release = accepted
                .into_inner()
                .expect("release checkpoint read")
                .map_err(boxed)?;
            if release.is_preview() && self.store.transport.is_offline() {
                return Err(
                    "--offline cannot verify checkpoint freshness for preview (quorum 0)".into(),
                );
            }
            let statuses = statuses.map_err(boxed)?;
            if let Some(rows) = candidates {
                self.names
                    .insert(name.into(), Self::versions(rows.map_err(boxed)?));
            }
            for leaf in client.cached_releases(&release).map_err(boxed)? {
                self.proved
                    .entry((origin.clone(), leaf.id().name.clone()))
                    .or_default()
                    .insert((leaf.version().clone(), leaf.root()));
            }
            self.logs
                .insert(origin.clone(), LogState { release, statuses });
        }
        Ok(origin)
    }

    fn candidates(&mut self, name: &str, origin: &Origin) -> Result<(), Failure> {
        if !self.names.contains_key(name) {
            let client = self.store.registry().package(name, Some(origin))?;
            let rows = client
                .verified_hints(&self.logs[origin].release, name)
                .map_err(boxed)?;
            self.names.insert(name.into(), Self::versions(rows));
        }
        Ok(())
    }

    fn versions(rows: Vec<(crate::registry_fetch::Hint, Release)>) -> BTreeMap<Version, Candidate> {
        rows.into_iter()
            .map(|(hint, leaf)| {
                (
                    hint.version,
                    Candidate {
                        leaf,
                        covering: hint.covering_size,
                    },
                )
            })
            .collect()
    }

    pub fn deny(&mut self, root: Root) -> bool {
        self.denied.insert(root)
    }

    pub fn add_candidate(
        &mut self,
        query: &Query,
        libs: &Libraries,
        alias: &str,
        shared: bool,
        workspace: &Workspace,
        cooldown: impl Fn(u64, &Version, u64) -> Failure,
    ) -> Result<Selected, Failure> {
        let constraints = Constraints::from_graph(workspace, libs, |id, a| {
            a == alias
                && (workspace.member.as_ref() == Some(id)
                    || (shared
                        && matches!(
                            workspace.members[id].package.dependencies.get(a),
                            Some(crate::package_manifest::Dependency::Inherited)
                        )))
        });
        let bounds = MinimumBounds::for_workspace(workspace, libs);
        let prospective = workspace
            .members
            .iter()
            .filter(|(id, member)| {
                workspace.member.as_ref() == Some(*id)
                    || shared
                        && matches!(
                            member.package.dependencies.get(alias),
                            Some(crate::package_manifest::Dependency::Inherited),
                        )
            })
            .filter_map(|(id, _)| bounds.get(id))
            .min();
        let running = MinimumBound::running()?;
        let mut blocked = None;
        let selection = self.select(
            query,
            Request::Add(&cooldown),
            |id| {
                bounds
                    .get(id)
                    .into_iter()
                    .chain(prospective)
                    .min()
                    .or(running.as_ref())
            },
            |root, version| {
                let id = Id {
                    name: query.name.clone(),
                    major: version.major,
                };
                let accepts = constraints.accepts(&id, root, version);
                if !accepts && blocked.is_none() {
                    blocked = constraints.blocking_exact(&id, root).map(|pin| {
                        format!(
                            "{id} {version} {root} is blocked because {pin}\nto move every binding of {id}, run: hirsel update {}@{version}",
                            id.name
                        )
                    });
                }
                accepts
            },
        );
        let selection = match selection {
            Err(error) => match error.downcast::<NoEligible>() {
                Ok(mut refusal) => {
                    refusal.blocked = blocked;
                    return Err(refusal);
                }
                Err(error) => return Err(error),
            },
            Ok(selection) => selection,
        };
        match selection {
            Selection::Eligible(selected) => Ok(selected),
            Selection::YoungOnly { .. } => Err(NoEligible::new(&query.name).into()),
        }
    }

    pub fn release_facts(
        &self,
        name: &str,
        origin: &Origin,
        root: Root,
    ) -> Result<ReleaseFacts, Failure> {
        let candidate = self
            .names
            .get(name)
            .and_then(|versions| versions.values().find(|c| c.leaf.root() == root))
            .ok_or_else(|| format!("{name} {root} lacks verified release inclusion"))?;
        let client = self.store.registry().package(name, Some(origin))?;
        let published = client
            .publication_time(&candidate.leaf, Some(candidate.covering), self.now)
            .map_err(boxed)?;
        let head = &self.logs[origin].release;
        let scope = name.rsplit_once('/').map_or(name, |(scope, _)| scope);
        Ok(ReleaseFacts {
            release: candidate.leaf.index(),
            age: self
                .now
                .checked_sub(published)
                .ok_or("registry publication is in the future")?,
            wait: self.store.registry().routes()?.policy.age,
            witnesses: client.route().witnesses().to_vec(),
            scope: scope.to_owned(),
            binding: client.scope_binding(head, scope).map_err(boxed)?,
            finding: self.finding(origin, root)?,
        })
    }

    pub fn finding(&self, origin: &Origin, root: Root) -> Result<Finding, Failure> {
        let log = &self.logs[origin];
        Finding::new(log.release.is_preview(), log.statuses.state(root))
    }

    fn verify_pins(&self, pins: &Pins, workers: usize) -> Result<(), Failure> {
        let mut checks = Vec::new();
        for (key @ (origin, name), required) in pins {
            if self
                .proved
                .get(key)
                .is_some_and(|known| required.is_subset(known))
            {
                continue;
            }
            if self.store.content().is_some() {
                let objects = self.objects.get(origin).ok_or("missing registry proof")?;
                for (version, root) in required {
                    let release = self.logs[origin]
                        .release
                        .release_by_root(*root, |path| supplied::read(objects, "log", path))?;
                    if release.time() > self.now {
                        return Err("registry publication is in the future".into());
                    }
                    if release.id().name != *name
                        || release.version() != version
                        || self
                            .store
                            .content()
                            .and_then(|pins| pins.get(root))
                            .is_none_or(|pin| pin.content.min_hirsel != release.min_hirsel())
                    {
                        return Err(crate::registry_verify::Error::ReleaseClaim.into());
                    }
                }
            } else if let Some(versions) = self.names.get(name) {
                if required.iter().any(|(version, root)| {
                    versions.get(version).is_none_or(|c| c.leaf.root() != *root)
                }) {
                    return Err(format!(
                        "{name} lacks verified release inclusion for its pinned version and root"
                    )
                    .into());
                }
            } else {
                checks.push((
                    self.store.registry().package(name, Some(origin))?,
                    &self.logs[origin].release,
                    name,
                    required,
                ));
            }
        }
        for batch in checks.chunks(workers) {
            std::thread::scope(|scope| {
                batch
                    .iter()
                    .map(|(client, head, name, required)| {
                        scope.spawn(|| client.verify_pins(head, name, required))
                    })
                    .collect::<Vec<_>>()
                    .into_iter()
                    .try_for_each(|job| {
                        job.join()
                            .expect("registry inclusion worker")
                            .map_err(boxed)
                    })
            })?;
        }
        Ok(())
    }

    pub fn resolve_add(
        &mut self,
        entries: Libraries,
        named_roots: impl IntoIterator<Item = Root>,
        overlay: Workspace,
        fetched: &mut BTreeSet<String>,
    ) -> Result<Resolution, Failure> {
        let mut pins = Pins::new();
        for lib in named_roots
            .into_iter()
            .filter_map(|root| entries.get(&root))
        {
            for (id, binding) in lib.content.bindings.values() {
                if let Binding::Floor {
                    tested,
                    minor,
                    patch,
                } = binding
                {
                    let client = self.store.registry().package(&id.name, None)?;
                    let origin = client.route().origin();
                    if self.logs.contains_key(origin) {
                        let version = Version {
                            major: id.major,
                            minor: *minor,
                            patch: *patch,
                            pre: String::new(),
                        };
                        pins.entry((origin.clone(), id.name.clone()))
                            .or_default()
                            .insert((version, *tested));
                    }
                }
            }
        }
        pins.retain(|key, required| {
            !self
                .proved
                .get(key)
                .is_some_and(|known| required.is_subset(known))
        });
        let resolve = |store| Resolution::resolve_cached(overlay, store, false, entries, fetched);
        if pins.is_empty() {
            return resolve(self.store.clone());
        }
        let workers = self.store.registry().routes()?.policy.workers;
        if workers == 1 {
            self.verify_pins(&pins, 1)?;
            for (key, checked) in pins {
                self.proved.entry(key).or_default().extend(checked);
            }
            return resolve(self.store.clone());
        }
        let hint_workers = pins.len().min((workers / 3).max(1));
        let store = self.store.with_frame_workers(workers - hint_workers);
        let (trial, proof) = std::thread::scope(|scope| {
            let proof = scope.spawn(|| {
                self.verify_pins(&pins, hint_workers)
                    .map_err(|e| e.to_string())
            });
            let trial = resolve(store);
            (trial, proof.join().expect("registry floor proof worker"))
        });
        let trial = trial?;
        proof?;
        for (key, checked) in pins {
            self.proved.entry(key).or_default().extend(checked);
        }
        Ok(trial)
    }

    pub fn graph(
        &mut self,
        res: &Resolution,
        selected: Option<&Id>,
    ) -> Result<BTreeMap<Id, Finding>, Failure> {
        let roots: BTreeSet<_> = res
            .workspace
            .members
            .iter()
            .filter(|(id, member)| !member.supplied() && selected.is_none_or(|root| root == *id))
            .map(|(id, _)| id)
            .collect();
        let work = roots.iter().map(|&id| (id.clone(), None, false)).collect();
        self.walk(res, work, &roots)
    }

    pub fn graph_of(
        &mut self,
        res: &Resolution,
        id: &Id,
        origin: &Origin,
    ) -> Result<BTreeMap<Id, Finding>, Failure> {
        self.walk(
            res,
            vec![(id.clone(), Some(origin.clone()), true)],
            &BTreeSet::new(),
        )
    }

    fn walk(
        &mut self,
        res: &Resolution,
        mut work: Vec<(Id, Option<Origin>, bool)>,
        test_roots: &BTreeSet<&Id>,
    ) -> Result<BTreeMap<Id, Finding>, Failure> {
        let source = |id: &Id, declared: Option<&SourceLocation>| {
            let source = res
                .workspace
                .selections
                .get(id)
                .and_then(|(_, s)| s.as_ref())
                .or(declared);
            match source {
                Some(SourceLocation::Registry(origin)) => Some(origin.clone()),
                _ => None,
            }
        };
        let mut pins = Pins::new();
        let mut seen = BTreeSet::new();
        let mut result = BTreeMap::new();
        while let Some((id, carrier, logged)) = work.pop() {
            if !seen.insert((id.clone(), carrier.clone(), logged)) {
                continue;
            }
            if let Some(member) = res.workspace.members.get(&id) {
                if self.store.content().is_some()
                    && let Some(driver) = &member.package.driver
                    && let crate::package_manifest::DriverTarget::Published(child, _, locator) =
                        &driver.target
                {
                    work.push((child.clone(), source(child, locator.as_ref()), true));
                }
                for (_, child) in res
                    .workspace
                    .linked_aliases(member, test_roots.contains(&id))
                {
                    match &member.edges[child] {
                        Edge::Toolchain => {}
                        Edge::Member => work.push((child.clone(), None, false)),
                        Edge::Published(_, locator) => {
                            work.push((child.clone(), source(child, locator.as_ref()), true))
                        }
                    }
                }
                continue;
            }
            let Some(root) = res.published.get(&id).copied() else {
                continue;
            };
            let lib = &res.libraries[&root];
            if let Some(origin) = &carrier {
                if logged {
                    self.open_logs(&id.name, Some(origin), false)?;
                    pins.entry((origin.clone(), id.name.clone()))
                        .or_default()
                        .insert((lib.content.version.clone(), root));
                }
                let finding = self.finding(origin, root)?;
                result
                    .entry(id.clone())
                    .or_insert_with(Vec::new)
                    .push(finding);
            }
            for (child, binding) in lib.content.bindings.values() {
                if binding.root().is_none() {
                    continue;
                }
                if let Binding::Floor {
                    tested,
                    minor,
                    patch,
                } = binding
                    && carrier.is_some()
                {
                    let origin = self.open_logs(&child.name, None, false)?;
                    let floor = Version {
                        major: child.major,
                        minor: *minor,
                        patch: *patch,
                        pre: String::new(),
                    };
                    pins.entry((origin.clone(), child.name.clone()))
                        .or_default()
                        .insert((floor, *tested));
                    work.push((child.clone(), Some(origin), true));
                } else if let Some(explicit) = source(child, None) {
                    work.push((child.clone(), Some(explicit), true));
                } else {
                    work.push((child.clone(), carrier.clone(), false));
                }
            }
        }
        self.verify_pins(&pins, self.store.registry().routes()?.policy.workers)?;
        Ok(result
            .into_iter()
            .map(|(k, v)| (k, Finding::merge(v)))
            .collect())
    }
}

fn boxed(e: Box<dyn std::error::Error + Send + Sync>) -> Failure {
    e
}

pub struct ReleaseFacts {
    pub release: u64,
    pub age: u64,
    pub wait: u64,
    pub witnesses: Vec<String>,
    pub scope: String,
    pub binding: Option<crate::registry_verify::ScopeBinding>,
    pub finding: Finding,
}

#[derive(Default, Serialize)]
pub struct Finding {
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub trust: Option<&'static str>,
    pub advisories: BTreeMap<String, Value>,
}
impl Finding {
    fn new(preview: bool, state: Option<&Status>) -> Result<Self, Failure> {
        let (status, reason, message) = match state.map(|s| &s.disposition) {
            None | Some(Disposition::Active) => ("active", None, None),
            Some(Disposition::Retired { reason, message }) => {
                ("retired", Some(reason.clone()), Some(message.clone()))
            }
            Some(Disposition::TakenDown { reason, message }) => {
                ("taken-down", Some(reason.clone()), Some(message.clone()))
            }
        };
        let mut advisories = BTreeMap::new();
        for (id, bytes) in state.into_iter().flat_map(|s| &s.advisories) {
            advisories.insert(id.clone(), serde_json::from_slice(bytes)?);
        }
        Ok(Self {
            status,
            reason,
            message,
            trust: preview
                .then_some("single-operator signed-log wipeable preview (quorum 0), unwitnessed"),
            advisories,
        })
    }

    fn merge(items: Vec<Self>) -> Self {
        let mut merged = Self {
            status: "active",
            ..Default::default()
        };
        for item in items {
            merged.trust = merged.trust.or(item.trust);
            if item.status != "active" && merged.status != "taken-down" {
                merged.status = item.status;
                merged.reason = item.reason;
                merged.message = item.message;
            }
            merged.advisories.extend(item.advisories);
        }
        merged
    }
}

pub fn require_active(findings: &BTreeMap<Id, Finding>) -> Result<(), Failure> {
    let inactive: Vec<_> = findings
        .iter()
        .filter(|(_, finding)| finding.status != "active")
        .map(|(id, finding)| {
            format!(
                "{id} is {} ({}: {})",
                finding.status,
                finding.reason.as_deref().unwrap_or_default(),
                finding.message.as_deref().unwrap_or_default()
            )
        })
        .collect();
    if inactive.is_empty() {
        Ok(())
    } else {
        Err(inactive.join("\n").into())
    }
}
